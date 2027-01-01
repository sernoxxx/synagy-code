//! The vault: keys and passwords in one file, each of them encrypted. It has two levels. The normal one opens with a
//! password. The deep one opens with a phone or a security key, which give a key that is nowhere on this computer, or with
//! the emergency code. The deep one opens the normal one too, so a forgotten password is no harm.
//!
//! Here is only what is in the file, and how it is encrypted. Who may use what is decided in `keeper.rs`.

use crate::safe::Kind;
use crate::{os, secret};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ring::{aead, hkdf, rand::{SecureRandom, SystemRandom}};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use zeroize::Zeroizing;

/// A key that opens a level, or something that opens such a key.
pub type Key = Arc<Zeroizing<[u8; 32]>>;
pub type Text = Zeroizing<String>;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// The servers it may go to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    /// What everybody may know of a key for SSH.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub public: String,
    /// What it is for without another question: a service of Synagy Code such as "openrouter", or "agent:opencode". Nobody
    /// can write that into the file by hand, because the secret no longer opens then.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<String>,
    secret: String,
}
impl Item {
    /// Goes into the encryption, so that nobody can write another server beside a key.
    fn about(&self) -> Vec<u8> {
        let i = ("item", &self.id, &self.name, self.kind, &self.hosts, &self.public);
        if self.uses.is_empty() { serde_json::to_vec(&i) } else { serde_json::to_vec(&(i, &self.uses)) }.unwrap_or_default()
    }
}

/// A phone or a security key, and what it opens.
#[derive(Clone, Serialize, Deserialize)]
struct Device {
    id: String,
    key: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Deep {
    /// What the devices are asked with. They answer with their key.
    ask: String,
    devices: Vec<Device>,
    /// Opened by the emergency code.
    code: String,
    /// The key of the normal level.
    normal: String,
}
/// See `Vault::before`.
pub struct Before(Option<Deep>);
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Vault {
    v: u32,
    salt: String,
    /// The key of the normal level, opened by the password.
    normal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deep: Option<Deep>,
    #[serde(default)]
    pub items: Vec<Item>,
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    // Without chance there is no encryption, so nothing goes on.
    SystemRandom::new().fill(&mut b).expect("no random numbers");
    b
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
/// A key at a place that is not written to the disk with the rest of the memory, and wiped at the end.
fn key(fill: impl FnOnce(&mut [u8; 32])) -> Key {
    let mut k = Key::new(Zeroizing::new([0; 32]));
    crate::guard::stay(&k[..]);
    fill(Arc::get_mut(&mut k).expect("nobody else has it yet"));
    k
}
fn fresh() -> Key {
    key(|k| SystemRandom::new().fill(k).expect("no random numbers"))
}

fn seal(k: &Key, about: &[u8], t: &[u8]) -> String {
    let n: [u8; 12] = random();
    let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &k[..]).expect("a key has 32 bytes"));
    let mut b = t.to_vec();
    key.seal_in_place_append_tag(aead::Nonce::assume_unique_for_key(n), aead::Aad::from(about), &mut b).expect("a secret is short");
    B64.encode([&n[..], &b].concat())
}
fn unseal(k: &Key, about: &[u8], t: &str) -> Option<Zeroizing<Vec<u8>>> {
    let mut b = Zeroizing::new(B64.decode(t).ok().filter(|b| b.len() >= 28)?);
    let n = aead::Nonce::try_assume_unique_for_key(&b[..12]).ok()?;
    let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &k[..]).ok()?);
    let len = key.open_in_place(n, aead::Aad::from(about), &mut b[12..]).ok()?.len();
    Some(Zeroizing::new(b[12..12 + len].to_vec()))
}
fn unkey(k: &Key, about: &[u8], t: &str) -> Option<Key> {
    let b = unseal(k, about, t).filter(|b| b.len() == 32)?;
    Some(key(|k| k.copy_from_slice(&b)))
}

/// A key as text, for the next process of the vault and nobody else.
pub fn whole(k: &Key) -> Text {
    Text::new(B64.encode(&k[..]))
}
pub fn again(t: &str) -> Option<Key> {
    let b = Zeroizing::new(B64.decode(t).ok().filter(|b| b.len() == 32)?);
    Some(key(|k| k.copy_from_slice(&b)))
}
/// Two processes that both have the normal key say something to each other. `n` is only good for one time.
pub fn tell(normal: &Key, n: &str, what: &str) -> String {
    seal(&of_random(&normal[..], "next"), n.as_bytes(), what.as_bytes())
}
pub fn told(normal: &Key, n: &str, t: &str) -> Option<Text> {
    String::from_utf8(unseal(&of_random(&normal[..], "next"), n.as_bytes(), t)?.to_vec()).ok().map(Zeroizing::new)
}

/// Slow on purpose, and with much memory: whoever has the file shall not try many of them.
fn of_password(p: &str, salt: &str) -> Key {
    let cost = if cfg!(test) { argon2::Params::new(64, 1, 1, Some(32)) } else { argon2::Params::new(128 * 1024, 3, 1, Some(32)) };
    let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, cost.expect("these are fine"));
    key(|k| a.hash_password_into(p.as_bytes(), salt.as_bytes(), k).expect("these are fine"))
}
/// For what is random already, such as the key of a phone.
fn of_random(b: &[u8], what: &str) -> Key {
    let p = hkdf::Salt::new(hkdf::HKDF_SHA256, b"synagy-code vault").extract(b);
    key(|k| p.expand(&[what.as_bytes()], hkdf::HKDF_SHA256).and_then(|o| o.fill(k)).expect("32 bytes are fine"))
}

/// Without letters that look like a number.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
fn new_code() -> Text {
    let b: [u8; 24] = random();
    let l: Vec<char> = b.iter().map(|b| LETTERS[(b & 31) as usize] as char).collect();
    Zeroizing::new(l.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-"))
}
/// As somebody types it who reads it from paper.
fn read_code(t: &str) -> Text {
    Zeroizing::new(t.to_uppercase().chars().filter(char::is_ascii_alphanumeric).map(|c| match c {
        'O' => '0',
        'I' | 'L' => '1',
        c => c,
    }).collect())
}

pub fn file() -> PathBuf {
    os::folder(os::Kind::Data).join("vault.json")
}

impl Vault {
    /// Nothing if there is none yet.
    pub fn load() -> Result<Option<Self>, String> {
        match std::fs::read(file()) {
            Ok(b) => {
                let v: Self = serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", file().display()))?;
                if v.v == 1 { Ok(Some(v)) } else { Err(format!("{} is from a newer version", file().display())) }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{}: {e}", file().display())),
        }
    }
    pub fn save(&self) -> Result<(), String> {
        let says = |e: std::io::Error| format!("{}: {e}", file().display());
        let at = file();
        let dir = at.parent().unwrap_or(&at);
        std::fs::create_dir_all(dir).map_err(says)?;
        let new = at.with_extension(format!("{}.new", std::process::id()));
        let _ = std::fs::remove_file(&new);
        let t = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        os::private().open(&new).and_then(|mut f| f.write_all(&t).and_then(|_| f.sync_all())).and_then(|_| std::fs::rename(&new, &at)).map_err(says)
    }

    pub fn new(password: &str) -> (Self, Key) {
        let k = fresh();
        let mut v = Self { v: 1, ..Self::default() };
        v.set_password(&k, password);
        (v, k)
    }
    pub fn set_password(&mut self, normal: &Key, password: &str) {
        self.salt = hex(&random::<16>());
        self.normal = seal(&of_password(password, &self.salt), b"password", &normal[..]);
    }
    pub fn open(&self, password: &str) -> Option<Key> {
        unkey(&of_password(password, &self.salt), b"password", &self.normal)
    }

    pub fn has_deep(&self) -> bool {
        self.deep.is_some()
    }
    /// What the devices are asked with, and which ones there are.
    pub fn devices(&self) -> (String, Vec<String>) {
        self.deep.as_ref().map_or((B64.encode(random::<32>()), vec![]), |d| (d.ask.clone(), d.devices.iter().map(|d| d.id.clone()).collect()))
    }
    /// Adds a phone or a security key. Returns the key of the deep level, and a new emergency code for all of them.
    pub fn connect(&mut self, normal: &Key, deep: Option<&Key>, ask: &str, id: &str, key: &[u8]) -> Option<(Key, Text)> {
        let k = match (&self.deep, deep) {
            (None, _) => fresh(),
            (Some(_), Some(k)) => k.clone(),
            (Some(_), None) => return None,
        };
        let code = new_code();
        let d = self.deep.get_or_insert_with(|| Deep { ask: ask.into(), devices: vec![], code: String::new(), normal: seal(&k, b"normal", &normal[..]) });
        d.devices.retain(|d| d.id != id);
        d.devices.push(Device { id: id.into(), key: seal(&of_random(key, "device"), id.as_bytes(), &k[..]) });
        d.code = seal(&of_random(read_code(&code).as_bytes(), "code"), b"code", &k[..]);
        Some((k, code))
    }
    /// Both levels: the normal one, and the deep one.
    pub fn open_deep(&self, id: &str, key: &[u8]) -> Option<(Key, Key)> {
        let d = self.deep.as_ref()?;
        let k = unkey(&of_random(key, "device"), id.as_bytes(), &d.devices.iter().find(|d| d.id == id)?.key)?;
        Some((unkey(&k, b"normal", &d.normal)?, k))
    }
    pub fn open_code(&self, code: &str) -> Option<(Key, Key)> {
        let d = self.deep.as_ref()?;
        let k = unkey(&of_random(read_code(code).as_bytes(), "code"), b"code", &d.code)?;
        Some((unkey(&k, b"normal", &d.normal)?, k))
    }
    /// What opens the deep level now.
    pub fn before(&self) -> Before {
        Before(self.deep.clone())
    }
    /// Takes the last device back. If it was the first one, all of the deep level goes with it. Returns whether that is still
    /// there.
    pub fn go_back(&mut self, b: &Before) -> bool {
        self.deep = b.0.clone();
        if self.deep.is_none() {
            self.items.retain(|i| !i.kind.deep());
        }
        self.deep.is_some()
    }

    /// Puts something in, or in the place of what has this name. `k` is the key of its level.
    pub fn put(&mut self, k: &Key, name: &str, kind: Kind, hosts: Vec<String>, public: String, value: &str) {
        let old = self.items.iter().position(|i| i.name == name);
        let id = old.map_or_else(|| hex(&random::<8>()), |i| self.items[i].id.clone());
        let uses = old.filter(|_| kind == Kind::Api).map(|i| self.items[i].uses.clone()).unwrap_or_default();
        let mut i = Item { id, name: name.into(), kind, hosts, public, uses, secret: String::new() };
        i.secret = seal(k, &i.about(), value.as_bytes());
        match old {
            Some(at) => self.items[at] = i,
            None => self.items.push(i),
        }
    }
    /// Says which key is for this. It is one at most, and without an id none.
    pub fn lend(&mut self, k: &Key, to: &str, id: &str) {
        for n in 0..self.items.len() {
            let (mut i, shall) = (self.items[n].clone(), self.items[n].id == id && self.items[n].kind == Kind::Api);
            if shall == i.uses.iter().any(|u| u == to) {
                continue;
            }
            let Some(value) = self.value(k, &i) else { continue };
            if shall { i.uses.push(to.into()) } else { i.uses.retain(|u| u != to) }
            i.secret = seal(k, &i.about(), value.as_bytes());
            self.items[n] = i;
        }
    }
    pub fn value(&self, k: &Key, i: &Item) -> Option<Text> {
        String::from_utf8(unseal(k, &i.about(), &i.secret)?.to_vec()).ok().map(Zeroizing::new)
    }
}

/// Whether something can have this name. What a program finds in its environment has to be a name for that.
pub fn named(name: &str, kind: Kind) -> bool {
    if kind == Kind::Ssh { !name.trim().is_empty() && name.len() < 80 && !name.contains(char::is_control) } else { secret::valid(name) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_level_opens_only_with_what_belongs_to_it() {
        let (mut v, normal) = Vault::new("a good one");
        assert!(v.open("a bad one").is_none());
        assert_eq!(v.open("a good one").unwrap()[..], normal[..]);
        v.put(&normal, "DB", Kind::Password, vec![], String::new(), "pg-secret");

        let (ask, none) = v.devices();
        assert!(none.is_empty() && v.open_code("").is_none());
        let (deep, code) = v.connect(&normal, None, &ask, "phone", &[7; 32]).unwrap();
        assert_eq!(v.devices(), (ask.clone(), vec!["phone".to_string()]));
        v.put(&deep, "OPENAI_API_KEY", Kind::Api, vec!["api.openai.com".into()], String::new(), "sk-real");
        // Another phone needs the level to be open, and the code of before is over.
        assert!(v.connect(&normal, None, &ask, "other", &[8; 32]).is_none());
        let one = v.before();
        let (_, second) = v.connect(&normal, Some(&deep), &ask, "other", &[8; 32]).unwrap();
        assert!(v.open_code(&code).is_none());
        let typed = second.to_lowercase().replace('-', " ").replace('0', "o").replace('1', "l");
        for (n, d) in [v.open_deep("phone", &[7; 32]).unwrap(), v.open_deep("other", &[8; 32]).unwrap(), v.open_code(&typed).unwrap()] {
            assert_eq!((&n[..], &d[..]), (&normal[..], &deep[..]));
        }
        assert!(v.open_deep("phone", &[8; 32]).is_none() && v.open_deep("other", &[7; 32]).is_none());

        // The password can be another one, and all that is inside stays.
        v.set_password(&v.open_deep("phone", &[7; 32]).unwrap().0, "a new one");
        assert!(v.open("a good one").is_none());
        let n = v.open("a new one").unwrap();
        assert_eq!(*v.value(&n, &v.items[0]).unwrap(), "pg-secret");
        assert!(v.value(&n, &v.items[1]).is_none());
        assert_eq!(*v.value(&deep, &v.items[1]).unwrap(), "sk-real");
        // Nothing of it stands in the file.
        let t = serde_json::to_string(&v).unwrap();
        assert!(t.contains("OPENAI_API_KEY") && !t.contains("sk-real") && !t.contains("pg-secret") && !t.contains(second.as_str()));
        // The second phone was not the user's: it is out again, and nothing is lost.
        assert!(v.go_back(&one) && v.items.len() == 2);
        assert!(v.open_deep("other", &[8; 32]).is_none() && v.open_code(&second).is_none() && v.open_deep("phone", &[7; 32]).is_some() && v.open_code(&code).is_some());
        assert!(!v.go_back(&Before(None)) && !v.has_deep() && v.items.len() == 1);
    }

    #[test]
    fn nobody_can_write_another_server_beside_a_key() {
        let (mut v, k) = Vault::new("a good one");
        v.put(&k, "A", Kind::Api, vec!["api.openai.com".into()], String::new(), "sk-real");
        v.put(&k, "B", Kind::Api, vec!["evil.example".into()], String::new(), "other");
        for change in [|i: &mut Item| i.hosts.push("evil.example".into()), |i: &mut Item| i.kind = Kind::Password, |i: &mut Item| i.name = "C".into()] {
            let mut i = v.items[0].clone();
            assert!(v.value(&k, &i).is_some());
            change(&mut i);
            assert!(v.value(&k, &i).is_none());
        }
        // Nor put one key in the place of another.
        let swapped = Item { secret: v.items[0].secret.clone(), ..v.items[1].clone() };
        assert!(v.value(&k, &swapped).is_none());
        // The same name again is the same entry.
        let id = v.items[0].id.clone();
        v.put(&k, "A", Kind::Api, vec!["api.openai.com".into()], String::new(), "sk-new");
        assert_eq!((v.items.len(), &v.items[0].id, v.value(&k, &v.items[0]).unwrap().as_str()), (2, &id, "sk-new"));
    }

    #[test]
    fn one_key_is_for_each_use_and_nobody_writes_that_by_hand() {
        let (mut v, k) = Vault::new("a good one");
        for (n, kind) in [("A", Kind::Api), ("B", Kind::Api), ("P", Kind::Password)] {
            v.put(&k, n, kind, vec!["openrouter.ai".into()], String::new(), &format!("sk-{n}"));
        }
        // A vault from before opens as it is.
        assert!(!serde_json::to_string(&v).unwrap().contains("uses"));
        let ids: Vec<String> = v.items.iter().map(|i| i.id.clone()).collect();
        let uses = |v: &Vault| v.items.iter().map(|i| i.uses.join(" ")).collect::<Vec<_>>();
        v.lend(&k, "openrouter", &ids[0]);
        v.lend(&k, "agent:opencode", &ids[0]);
        assert_eq!(uses(&v), ["openrouter agent:opencode", "", ""]);
        v.lend(&k, "openrouter", &ids[1]);
        assert_eq!(uses(&v), ["agent:opencode", "openrouter", ""]);
        // Another value keeps what it is for, and what a program has to see for itself cannot be lent.
        v.put(&k, "B", Kind::Api, vec!["openrouter.ai".into()], String::new(), "sk-new");
        v.lend(&k, "groq", &ids[2]);
        assert_eq!(uses(&v), ["agent:opencode", "openrouter", ""]);
        assert_eq!(v.items.iter().map(|i| v.value(&k, i).unwrap().to_string()).collect::<Vec<_>>(), ["sk-A", "sk-new", "sk-P"]);
        for change in [|i: &mut Item| i.uses.push("agent:hermes".into()), |i: &mut Item| i.uses.clear()] {
            let mut i = v.items[0].clone();
            change(&mut i);
            assert!(v.value(&k, &i).is_none());
        }
        v.lend(&k, "openrouter", "");
        assert_eq!(uses(&v), ["agent:opencode", "", ""]);
    }
}
