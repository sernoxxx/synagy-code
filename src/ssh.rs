//! Keys for SSH that stay in the vault. A session finds a socket in `SSH_AUTH_SOCK`, as from any ssh-agent: it says which
//! keys there are, and the vault signs with them after the user said yes. What the agent of the desktop has goes on working
//! through the same socket.

use crate::safe::Kind;
use crate::vault::Vault;
#[cfg(unix)]
use crate::os;
use crate::{keeper, procs};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use ring::signature::{self as sig, KeyPair};
use serde_json::json;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use zeroize::Zeroizing;

type Bytes = Zeroizing<Vec<u8>>;

enum Key {
    Ed(sig::Ed25519KeyPair),
    Ec(sig::EcdsaKeyPair, &'static str, Vec<u8>),
    Rsa(sig::RsaKeyPair),
}

#[derive(Debug, PartialEq)]
pub enum Bad {
    /// It has a password of its own.
    Locked,
    /// Not a key, or one of a kind that is not known here.
    Unknown,
}

// ── How SSH writes things down ──

fn put(out: &mut Vec<u8>, b: &[u8]) {
    out.extend((b.len() as u32).to_be_bytes());
    out.extend(b);
}
/// A number, without zeros in front, and with one if it would look negative.
fn put_number(out: &mut Vec<u8>, b: &[u8]) {
    let b = &b[b.iter().position(|b| *b != 0).unwrap_or(b.len())..];
    let pad = b.first().is_some_and(|b| *b > 127);
    out.extend(((b.len() + pad as usize) as u32).to_be_bytes());
    out.extend(pad.then_some(0));
    out.extend(b);
}
fn take<'a>(b: &mut &'a [u8]) -> Option<&'a [u8]> {
    let n = u32::from_be_bytes(b.get(..4)?.try_into().ok()?) as usize;
    let out = b.get(4..4usize.checked_add(n)?)?;
    *b = &b[4 + n..];
    Some(out)
}
fn bare(b: &[u8]) -> &[u8] {
    &b[b.iter().position(|b| *b != 0).unwrap_or(b.len())..]
}

/// `a` modulo `m - 1`. The file of an RSA key leaves two such numbers out.
fn modulo(a: &[u8], m: &[u8]) -> Bytes {
    let mut m = Zeroizing::new(bare(m).to_vec());
    // It is a prime, so it is odd.
    if let Some(l) = m.last_mut() {
        *l -= 1;
    }
    m.insert(0, 0);
    let mut r = Zeroizing::new(vec![0u8; m.len()]);
    for bit in a.iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1)) {
        let mut carry = bit;
        for b in r.iter_mut().rev() {
            let next = *b >> 7;
            *b = *b << 1 | carry;
            carry = next;
        }
        if r[..] >= m[..] {
            let mut borrow = 0i16;
            for (x, y) in r.iter_mut().zip(m.iter()).rev() {
                let d = *x as i16 - *y as i16 - borrow;
                borrow = (d < 0) as i16;
                *x = (d & 255) as u8;
            }
        }
    }
    r
}

/// A new key. It never was anywhere else.
pub fn fresh() -> Zeroizing<String> {
    let seed = Zeroizing::new(crate::vault::random::<32>());
    Zeroizing::new(format!("ed25519:{}", B64.encode(&seed[..])))
}

fn read(t: &str) -> Result<Key, Bad> {
    let t = t.trim();
    if let Some(s) = t.strip_prefix("ed25519:") {
        let seed = Zeroizing::new(B64.decode(s).map_err(|_| Bad::Unknown)?);
        return sig::Ed25519KeyPair::from_seed_unchecked(&seed).map(Key::Ed).map_err(|_| Bad::Unknown);
    }
    let mut lines = t.lines().map(str::trim);
    let kind = lines.next().and_then(|l| l.strip_prefix("-----BEGIN ")?.strip_suffix("-----")).ok_or(Bad::Unknown)?;
    let body: Zeroizing<String> = Zeroizing::new(lines.take_while(|l| !l.starts_with("-----")).collect());
    if body.contains("ENCRYPTED") || kind.contains("ENCRYPTED") {
        return Err(Bad::Locked);
    }
    let b = Zeroizing::new(B64.decode(body.as_bytes()).map_err(|_| Bad::Unknown)?);
    match kind {
        "OPENSSH PRIVATE KEY" => opened(&b),
        "RSA PRIVATE KEY" => sig::RsaKeyPair::from_der(&b).map(Key::Rsa).map_err(|_| Bad::Unknown),
        "PRIVATE KEY" => sig::RsaKeyPair::from_pkcs8(&b).map(Key::Rsa).map_err(|_| Bad::Unknown),
        _ => Err(Bad::Unknown),
    }
}
fn opened(b: &[u8]) -> Result<Key, Bad> {
    let mut b = b.strip_prefix(b"openssh-key-v1\0").ok_or(Bad::Unknown)?;
    let b = &mut b;
    let part = |b: &mut &[u8]| take(b).map(|p| Zeroizing::new(p.to_vec())).ok_or(Bad::Unknown);
    let cipher = part(b)?;
    let (_, _) = (part(b)?, part(b)?);
    if cipher[..] != *b"none" {
        return Err(Bad::Locked);
    }
    // How many there are. Only one was ever written.
    *b = b.get(4..).ok_or(Bad::Unknown)?;
    part(b)?;
    let inside = part(b)?;
    let mut p = inside.get(8..).filter(|_| inside[..4] == inside[4..8]).ok_or(Bad::Unknown)?;
    let p = &mut p;
    let name = part(p)?;
    match &name[..] {
        b"ssh-ed25519" => {
            let public = part(p)?;
            let both = part(p)?;
            sig::Ed25519KeyPair::from_seed_and_public_key(both.get(..32).ok_or(Bad::Unknown)?, &public).map(Key::Ed).map_err(|_| Bad::Unknown)
        }
        b"ssh-rsa" => {
            let [n, e, d, qi, r, q] = [part(p)?, part(p)?, part(p)?, part(p)?, part(p)?, part(p)?];
            let (dp, dq) = (modulo(&d, &r), modulo(&d, &q));
            let public_key = sig::RsaPublicKeyComponents { n: bare(&n), e: bare(&e) };
            let c = ring::rsa::KeyPairComponents { public_key, d: bare(&d), p: bare(&r), q: bare(&q), dP: bare(&dp), dQ: bare(&dq), qInv: bare(&qi) };
            sig::RsaKeyPair::from_components(&c).map(Key::Rsa).map_err(|_| Bad::Unknown)
        }
        b"ecdsa-sha2-nistp256" | b"ecdsa-sha2-nistp384" => {
            let small = name.ends_with(b"256");
            let (alg, curve, len) = if small { (&sig::ECDSA_P256_SHA256_FIXED_SIGNING, "nistp256", 32) } else { (&sig::ECDSA_P384_SHA384_FIXED_SIGNING, "nistp384", 48) };
            let (_, public, d) = (part(p)?, part(p)?, part(p)?);
            let d = bare(&d);
            let d = Zeroizing::new([&vec![0; len - d.len().min(len)][..], d].concat());
            sig::EcdsaKeyPair::from_private_key_and_public_key(alg, &d, &public, &ring::rand::SystemRandom::new()).map(|k| Key::Ec(k, curve, public.to_vec())).map_err(|_| Bad::Unknown)
        }
        _ => Err(Bad::Unknown),
    }
}

impl Key {
    fn name(&self) -> String {
        match self {
            Key::Ed(_) => "ssh-ed25519".into(),
            Key::Ec(_, curve, _) => format!("ecdsa-sha2-{curve}"),
            Key::Rsa(_) => "ssh-rsa".into(),
        }
    }
    fn public(&self) -> Vec<u8> {
        let mut out = vec![];
        put(&mut out, self.name().as_bytes());
        match self {
            Key::Ed(k) => put(&mut out, k.public_key().as_ref()),
            Key::Ec(_, curve, public) => {
                put(&mut out, curve.as_bytes());
                put(&mut out, public);
            }
            Key::Rsa(k) => {
                let c: sig::RsaPublicKeyComponents<Vec<u8>> = k.public().into();
                put_number(&mut out, &c.e);
                put_number(&mut out, &c.n);
            }
        }
        out
    }
    fn sign(&self, data: &[u8], flags: u32) -> Option<Vec<u8>> {
        let rng = ring::rand::SystemRandom::new();
        let (name, s) = match self {
            Key::Ed(k) => (self.name(), k.sign(data).as_ref().to_vec()),
            Key::Ec(k, ..) => {
                let s = k.sign(&rng, data).ok()?;
                let (r, s) = s.as_ref().split_at(s.as_ref().len() / 2);
                let mut out = vec![];
                put_number(&mut out, r);
                put_number(&mut out, s);
                (self.name(), out)
            }
            Key::Rsa(k) => {
                // Without either of them somebody wants SHA-1, which is broken.
                let (name, pad): (_, &'static dyn sig::RsaEncoding) = if flags & 4 != 0 { ("rsa-sha2-512", &sig::RSA_PKCS1_SHA512) } else if flags & 2 != 0 { ("rsa-sha2-256", &sig::RSA_PKCS1_SHA256) } else { return None };
                let mut out = vec![0; k.public().modulus_len()];
                k.sign(pad, &rng, data, &mut out).ok()?;
                (name.into(), out)
            }
        };
        let mut out = vec![];
        put(&mut out, name.as_bytes());
        put(&mut out, &s);
        Some(out)
    }
}

/// The public half of a key, as it stands on a server.
pub fn public(t: &str) -> Result<String, Bad> {
    let k = read(t)?;
    Ok(format!("{} {}", k.name(), B64.encode(k.public())))
}
pub fn sign(t: &str, data: &[u8], flags: u32) -> Option<Vec<u8>> {
    read(t).ok()?.sign(data, flags)
}

// ── The socket in the sessions ──

/// The agent that there was before.
static BEFORE: Mutex<Option<PathBuf>> = Mutex::new(None);
/// The shells that sessions begin with, and which session it is.
static SHELLS: Mutex<Vec<(i32, String)>> = Mutex::new(vec![]);

/// Where a new session finds the keys, or nothing if there are none in the vault. Then all stays as it is.
pub fn socket(set: Option<&str>, before: Option<&String>) -> Option<PathBuf> {
    static OPEN: Mutex<Option<PathBuf>> = Mutex::new(None);
    let v = Vault::load().ok()??;
    if !v.items.iter().any(|i| i.kind == Kind::Ssh) {
        return None;
    }
    let before = before.map(PathBuf::from);
    // The one that comes with Windows is always at the same place. One that is no pipe is for programs that could not reach
    // ours.
    #[cfg(windows)]
    let before = Some(before.unwrap_or(r"\\.\pipe\openssh-ssh-agent".into()));
    if cfg!(windows) && before.as_ref().is_some_and(|b| !b.to_string_lossy().starts_with(r"\\.\pipe\")) {
        return None;
    }
    let mut open = OPEN.lock().unwrap();
    if open.is_none() {
        *open = Some(listen(set)?);
    }
    let at = open.clone()?;
    if let Some(b) = before.filter(|b| !ours(b, &at)) {
        *BEFORE.lock().unwrap() = Some(b);
    }
    Some(at)
}
/// As in a window that was started from a session.
fn ours(b: &Path, at: &Path) -> bool {
    if cfg!(windows) { b.to_string_lossy().starts_with(PIPE) } else { b.parent() == at.parent() }
}
/// Remembers which session this shell belongs to.
pub fn shell(pid: i32, session: &str) {
    let mut l = SHELLS.lock().unwrap();
    l.retain(|s| s.0 != pid);
    l.push((pid, session.into()));
}

/// What the names of our pipes begin with on Windows.
const PIPE: &str = r"\\.\pipe\synagy-code-";
#[cfg(unix)]
fn listen(set: Option<&str>) -> Option<PathBuf> {
    let at = crate::server::socket(set).with_extension("ssh");
    let _ = std::fs::remove_file(&at);
    let l = os::Listener::bind(&at).ok()?;
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            std::thread::spawn(move || serve(&s, caller(&s)));
        }
    });
    Some(at)
}
/// On Windows ssh talks to an agent over a pipe with a name. This one nobody can guess, so nobody can take it first.
#[cfg(windows)]
fn listen(_: Option<&str>) -> Option<PathBuf> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES};
    let at = format!("{PIPE}{}", crate::vault::hex(&crate::vault::random::<16>()));
    let name: Vec<u16> = at.encode_utf16().chain([0]).collect();
    let who = crate::guard::only("GA")? as usize;
    let next = move || {
        let who = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: who as _, bInheritHandle: 0 };
        let h = unsafe { CreateNamedPipeW(name.as_ptr(), PIPE_ACCESS_DUPLEX, PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, 1 << 16, 1 << 16, 0, &who) };
        (h != INVALID_HANDLE_VALUE).then(|| unsafe { Wire::from_raw_handle(h) })
    };
    let mut free = next()?;
    std::thread::spawn(move || loop {
        let came = unsafe { ConnectNamedPipe(free.as_raw_handle(), std::ptr::null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED };
        // There is always one that the next program can go to.
        let Some(more) = next() else { return };
        let s = std::mem::replace(&mut free, more);
        if came {
            std::thread::spawn(move || {
                let mut pid = 0;
                unsafe { GetNamedPipeClientProcessId(s.as_raw_handle(), &mut pid) };
                serve(&s, pid as i32)
            });
        }
    });
    Some(at.into())
}

/// What ssh and an agent talk over.
#[cfg(unix)]
type Wire = os::Stream;
#[cfg(windows)]
type Wire = std::fs::File;

fn hear(mut s: &Wire) -> Option<Vec<u8>> {
    let mut n = [0; 4];
    s.read_exact(&mut n).ok()?;
    let n = u32::from_be_bytes(n) as usize;
    let mut b = vec![0; (1..=256 * 1024).contains(&n).then_some(n)?];
    s.read_exact(&mut b).ok()?;
    Some(b)
}
fn tell(mut s: &Wire, b: &[u8]) -> Option<()> {
    let mut out = vec![];
    put(&mut out, b);
    s.write_all(&out).ok()
}
const FAILED: [u8; 1] = [5];

fn serve(s: &Wire, pid: i32) -> Option<()> {
    let (session, line) = (session(pid).unwrap_or_default(), procs::args(pid).join(" "));
    let before = BEFORE.lock().unwrap().clone();
    #[cfg(unix)]
    let before = before.and_then(|p| Wire::connect(p).ok());
    #[cfg(windows)]
    let before = before.and_then(|p| std::fs::OpenOptions::new().read(true).write(true).open(p).ok());
    let pass = |b: &[u8]| before.as_ref().and_then(|a| tell(a, b).and_then(|_| hear(a)));
    while let Some(b) = hear(s) {
        // The public half stands in the file for all to read: what a key is called, and what it is.
        let mine = || -> Vec<(String, String)> {
            let l = Vault::load().ok().flatten().map(|v| v.items).unwrap_or_default();
            l.into_iter().filter(|i| i.kind == Kind::Ssh).filter_map(|i| Some((i.public.split(' ').nth(1)?.to_string(), i.name))).collect()
        };
        let out = match b[0] {
            // Which keys there are.
            11 => {
                let mut l: Vec<(Vec<u8>, String)> = mine().into_iter().filter_map(|(k, n)| Some((B64.decode(k).ok()?, n))).collect();
                if let Some(o) = pass(&b).filter(|o| o.len() > 4 && o[0] == 12) {
                    let mut o = &o[5..];
                    while let (Some(k), Some(n)) = (take(&mut o), take(&mut o)) {
                        l.push((k.into(), String::from_utf8_lossy(n).into()));
                    }
                }
                let mut out = vec![12];
                out.extend((l.len() as u32).to_be_bytes());
                for (k, n) in l {
                    put(&mut out, &k);
                    put(&mut out, n.as_bytes());
                }
                out
            }
            // Sign something with one of them.
            13 => {
                let mut r = &b[1..];
                let (key, data) = (take(&mut r)?, take(&mut r)?);
                let flags = r.get(..4).map_or(0, |f| u32::from_be_bytes([f[0], f[1], f[2], f[3]]));
                let key = B64.encode(key);
                if mine().iter().any(|k| k.0 == key) {
                    let v = keeper::ask(&json!({"session": session, "sign": key, "data": B64.encode(data), "flags": flags, "line": line.trim()}));
                    v["signed"].as_str().and_then(|s| B64.decode(s).ok()).map_or(FAILED.into(), |s| {
                        let mut out = vec![14];
                        put(&mut out, &s);
                        out
                    })
                } else {
                    pass(&b).unwrap_or(FAILED.into())
                }
            }
            _ => pass(&b).unwrap_or(FAILED.into()),
        };
        tell(s, &out)?;
    }
    Some(())
}

/// The program at the other end.
#[cfg(unix)]
fn caller(s: &Wire) -> i32 {
    use std::os::fd::AsRawFd;
    #[cfg(target_os = "linux")]
    let (mut c, level, what) = (libc::ucred { pid: 0, uid: 0, gid: 0 }, libc::SOL_SOCKET, libc::SO_PEERCRED);
    #[cfg(target_os = "macos")]
    let (mut c, level, what) = (0, libc::SOL_LOCAL, libc::LOCAL_PEERPID);
    let mut n = size_of_val(&c) as u32;
    unsafe { libc::getsockopt(s.as_raw_fd(), level, what, (&raw mut c).cast(), &mut n) };
    #[cfg(target_os = "linux")]
    return c.pid;
    #[cfg(target_os = "macos")]
    c
}
/// The session that a program runs in: its own variables say so, or those of what started it. Where a system keeps them to
/// itself, the shell of the session does.
fn session(pid: i32) -> Option<String> {
    if let Some(s) = procs::env(pid, "SYNAGY_CODE_SESSION") {
        return Some(s);
    }
    let (all, mut p) = (procs::table(), pid);
    for _ in 0..64 {
        if let Some(s) = SHELLS.lock().unwrap().iter().find(|s| s.0 == p) {
            return Some(s.1.clone());
        }
        p = all.get(&p)?.parent;
        if let Some(s) = procs::env(p, "SYNAGY_CODE_SESSION") {
            return Some(s);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether what ssh-keygen made can sign here, and ssh-keygen thinks that it was that key.
    #[test]
    fn keys_of_openssh_sign_here() {
        let dir = std::env::temp_dir().join(format!("scode-ssh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let gen = |a: &[&str]| std::process::Command::new("ssh-keygen").args(a).current_dir(&dir).output();
        for (kind, bits, flags) in [("ed25519", "256", 0), ("rsa", "2048", 4), ("rsa", "3072", 2), ("ecdsa", "256", 0), ("ecdsa", "384", 0)] {
            let _ = std::fs::remove_file(dir.join("k"));
            let Ok(o) = gen(&["-q", "-t", kind, "-b", bits, "-N", "", "-f", "k"]) else { return };
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            let t = std::fs::read_to_string(dir.join("k")).unwrap();
            let public = public(&t).unwrap();
            assert!(std::fs::read_to_string(dir.join("k.pub")).unwrap().starts_with(&public), "{kind}");
            check(&dir, &t, &public, flags);
            assert!(kind != "rsa" || sign(&t, b"x", 0).is_none());
        }
        let own = fresh();
        check(&dir, &own, &public(&own).unwrap(), 0);
        let _ = std::fs::remove_file(dir.join("k"));
        gen(&["-q", "-t", "ed25519", "-N", "secret", "-f", "k"]).unwrap();
        assert_eq!(public(&std::fs::read_to_string(dir.join("k")).unwrap()), Err(Bad::Locked));
        assert_eq!(public("hello"), Err(Bad::Unknown));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// ssh-keygen only checks what is signed for a purpose, so this puts it into that form.
    fn check(dir: &Path, key: &str, public: &str, flags: u32) {
        let sum = ring::digest::digest(&ring::digest::SHA512, b"hello");
        let mut what = b"SSHSIG".to_vec();
        for p in [&b"test"[..], b"", b"sha512", sum.as_ref()] {
            put(&mut what, p);
        }
        let mut out = b"SSHSIG\0\0\0\x01".to_vec();
        for p in [&B64.decode(public.split(' ').nth(1).unwrap()).unwrap()[..], b"test", b"", b"sha512", &sign(key, &what, flags).unwrap()] {
            put(&mut out, p);
        }
        std::fs::write(dir.join("sig"), format!("-----BEGIN SSH SIGNATURE-----\n{}\n-----END SSH SIGNATURE-----\n", B64.encode(out))).unwrap();
        std::fs::write(dir.join("who"), format!("me {public}\n")).unwrap();
        std::fs::write(dir.join("text"), "hello").unwrap();
        let text = std::fs::File::open(dir.join("text")).unwrap();
        let o = std::process::Command::new("ssh-keygen").args(["-Y", "verify", "-f", "who", "-I", "me", "-n", "test", "-s", "sig"]).current_dir(dir).stdin(text).output().unwrap();
        assert!(o.status.success(), "{public}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    }
}
