//! The vault in the window: its page in the settings, and the cards of programs that want something from it. The keys are
//! in a process of their own, see `keeper.rs`. From here they only ever go there, and none comes back.

use crate::app::{Act, App, Card};
use crate::forms::{Choice, Question, Space};
use crate::guard::{self, Hear, Line};
use crate::host::{Msg, Send};
use crate::icons;
use crate::lang::T;
use crate::os::browse;
use crate::request::Request;
use crate::settings::{Field, Page};
use crate::gfx::{mix, rgb};
use crate::known::{self, usual};
use crate::spring::Rect;
use crate::theme::{self, veil};
use crate::view::{blue, item, t1, t2, t3, tx, Row, RED};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Only ever leaves for its own servers. A program gets something else in its place.
    Api,
    /// Signs in the vault, and never leaves.
    Ssh,
    /// The program needs the real one.
    Password,
}
impl Kind {
    pub fn deep(self) -> bool {
        self == Kind::Api
    }
}

/// What the window knows of an entry.
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub hosts: Vec<String>,
    pub public: String,
    /// What it is for: a service of Synagy Code, or an agent.
    #[serde(default)]
    pub uses: Vec<String>,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct State {
    /// Whether there is a vault, and whether a phone opens its deep level.
    pub there: bool,
    phone: bool,
    /// The levels that are open.
    normal: bool,
    deep: bool,
    /// The phone has opened it already since the sessions run, so the password is enough for both.
    known: bool,
    items: Vec<Entry>,
    broken: Option<String>,
}

/// What the vault gave to this window: a stand-in for each service, and the way on which it becomes the key.
#[derive(Clone, Default, Deserialize, PartialEq)]
struct Lent {
    proxy: String,
    ca: PathBuf,
    keys: HashMap<String, String>,
}
static LENT: Mutex<Option<Lent>> = Mutex::new(None);
fn has_lent() -> std::sync::MutexGuard<'static, Option<Lent>> {
    LENT.lock().unwrap_or_else(|e| e.into_inner())
}
/// Keeps it, and says for which services something changed.
fn lend(v: &Value) -> Vec<String> {
    let new = Lent::deserialize(v).ok();
    let mut now = has_lent();
    let of = |l: &Option<Lent>, k: &str| l.as_ref().and_then(|l| l.keys.get(k).cloned());
    let mut l: Vec<String> = now.iter().chain(&new).flat_map(|l| l.keys.keys().cloned()).filter(|k| of(&now, k) != of(&new, k)).collect();
    l.sort();
    l.dedup();
    *now = new;
    l
}
/// The stand-in for the key of a service, if the vault gives one.
pub fn lent(id: &str) -> Option<String> {
    has_lent().as_ref()?.keys.get(id).cloned()
}
/// What curl has to hear first (`-K -`) when it asks a service with its key. One from the vault goes the way on which the
/// stand-in becomes the key. That way stands in no variable, because other programs can read those.
pub fn way(id: &str) -> String {
    has_lent().as_ref().filter(|l| l.keys.contains_key(id)).map_or(String::new(), |l| {
        let own = if cfg!(windows) { "ssl-revoke-best-effort\n" } else { "" };
        format!("proxy = \"{}\"\ncacert = \"{}\"\n{own}", l.proxy, l.ca.display().to_string().replace('\\', "\\\\").replace('"', "\\\""))
    })
}

/// The agents that start with a key from the vault, and its variable.
static KEYED: Mutex<Vec<(&str, &str)>> = Mutex::new(vec![]);
pub fn variable(agent: &str) -> Option<&'static str> {
    KEYED.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|k| k.0 == agent).map(|k| k.1)
}

/// What stands at the end of a key.
#[derive(Clone, Copy, PartialEq)]
pub enum End {
    /// Says yes to it.
    Yes,
    /// Takes it out again.
    Out,
    /// Shows the others, or hides them.
    More(bool),
}

/// What goes on as soon as the deep level is open.
enum Then {
    Take(Vec<usize>),
    Use(String, String),
}

/// A key that lies in a file of the user. The value never comes here.
#[derive(Clone, Deserialize)]
struct Find {
    n: usize,
    name: String,
    /// Nothing as long as nobody knows its server.
    kind: Option<Kind>,
    /// Only a proposal if there is no kind.
    hosts: Vec<String>,
    at: Vec<String>,
    on: bool,
    /// The vault has it already.
    there: bool,
    /// The user says what it is for, and can say something else later.
    #[serde(default)]
    asked: bool,
    /// A password for a website, which agents hardly need.
    #[serde(default)]
    web: bool,
}
impl Find {
    /// Whether it goes to the deep level.
    fn api(&self) -> bool {
        !matches!(self.kind, Some(Kind::Ssh | Kind::Password))
    }
}
#[derive(Clone, Deserialize)]
struct Old {
    at: String,
    /// An export, which goes as a whole.
    whole: bool,
}
#[derive(Clone, Deserialize)]
struct Finds {
    id: u64,
    items: Vec<Find>,
    taken: bool,
    count: usize,
    files: Vec<Old>,
    seen: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Slot {
    Password,
    Again,
    Code,
    Name,
    Host,
    Value,
}
impl Slot {
    /// Only dots are shown for it, and it cannot be copied.
    pub fn hidden(self) -> bool {
        matches!(self, Slot::Password | Slot::Again | Slot::Value)
    }
}
#[derive(Clone, PartialEq, Debug)]
pub enum Nook {
    New(Kind),
    One(String),
    Code,
    Password,
    /// What was found in files, and one of it.
    Found,
    Find(usize),
}
#[derive(Clone, PartialEq, Debug)]
pub enum Do {
    Create,
    Open,
    Code,
    /// To open the vault, or to connect one more.
    Phone(bool),
    Lock,
    Password,
    Put(Kind),
    /// A key for SSH: a new one, the one in the clipboard, or a file.
    New,
    Paste,
    File(PathBuf),
    Drop(String),
    Public(String),
    Hint,
    /// Look for keys in files, put one into the vault or take it out again, say what it is, and take over everything.
    Search,
    In(usize),
    Out(usize),
    Is(usize, Kind),
    All,
    Done,
    /// Take the values out of an old file.
    Clean(usize),
    Leave,
    /// What this key is for from now on: a service or an agent, and the key. No key means none from the vault.
    Use(String, String),
    /// Show which other keys there are for it.
    Others(String),
    /// The page, from the lock beside the sessions.
    Show,
}

/// What a card of the vault wants.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Want {
    Password,
    Phone,
    Value,
    Leave,
}

#[derive(Default)]
pub struct Safe {
    line: Option<Line>,
    pub state: State,
    typed: HashMap<Slot, String>,
    finding: bool,
    /// It is from the version before, and the next one is on its way.
    old: bool,
    found: Option<Finds>,
    /// What waits for the deep level, and since when.
    then: Option<(Then, f64)>,
    /// Which list of other keys is open.
    pub others: String,
    /// An agent was just started with this key, and the sessions that were. The user has said yes to it already.
    starts: Option<(String, f64)>,
    begun: HashMap<String, String>,
    /// The old file of which the user has clicked once that its values shall go.
    sure: Option<usize>,
    /// How far the list was scrolled when one of it was opened.
    pub scroll: f32,
}

const HINT: &str = "Keys and passwords are in the vault of Synagy Code. `scode vault` lists their names. Run a command that needs one with `scode vault run <NAME> -- <COMMAND>`: it finds the key in its environment, and the user is asked first. Never ask for a key in the chat. If one is missing, `scode vault add <NAME> --server <HOST>` asks the user for it, and `scode vault import` finds those that the user has in files. Keys for SSH work by themselves.";

/// A name of a server as it can stand beside a key, with a port if that is not the usual one.
pub fn host(t: &str) -> Option<String> {
    let t = t.trim().to_lowercase();
    let t = t.strip_prefix("https://").unwrap_or(&t);
    let t = t.split('/').next().unwrap_or_default().trim_end_matches('.');
    let (name, port) = t.split_once(':').unwrap_or((t, "443"));
    let ok = !name.is_empty() && name.len() < 254 && !name.starts_with(['.', '-']) && name.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c)) && (name.contains('.') || name == "localhost");
    let port: u16 = port.parse().ok().filter(|p| *p > 0)?;
    ok.then(|| if port == 443 { name.into() } else { format!("{name}:{port}") })
}
/// Several of them, if all are good.
fn hosts(t: &str) -> Option<Vec<String>> {
    t.split([',', ' ']).filter(|h| !h.is_empty()).map(host).collect::<Option<Vec<_>>>().filter(|l| !l.is_empty())
}

/// Keys that lie in the usual folder, open for every program.
fn files() -> Vec<PathBuf> {
    let l = std::fs::read_dir(crate::os::home().join(".ssh")).into_iter().flatten().flatten().map(|f| f.path());
    let mut l: Vec<_> = l.filter(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() < 20_000)).filter(|p| std::fs::read(p).is_ok_and(|t| t.starts_with(b"-----BEGIN ") && t.windows(12).any(|w| w == b"PRIVATE KEY-"))).collect();
    l.sort();
    l
}

impl Safe {
    /// Starts what keeps the vault, or takes it over from the version before.
    pub fn new(session: Option<&str>, send: Send) -> Self {
        let Some((hear, line)) = connect(session) else { return Self::default() };
        std::thread::spawn(move || {
            for l in BufReader::new(hear).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str(&l) {
                    send(Msg::Vault(v));
                }
            }
            send(Msg::Vault(json!({"over": true})));
        });
        Self { line: Some(line), ..Self::default() }
    }
    /// The sessions are known now, so what waits for an answer finds its place.
    pub fn catch_up(&self) {
        self.tell(json!({"do": "state"}));
    }
    fn tell(&self, v: Value) {
        if let Some(mut l) = self.line.as_ref() {
            let _ = writeln!(l, "{v}");
        }
    }
    /// The process of the vault is still the one of the version before, and does not know all that this window asks for. So
    /// it starts the one of this version, and gives it what is open. If it `cannot`, it is let go, and a new one begins.
    #[cfg(target_os = "linux")]
    fn renew(&mut self, cannot: bool) {
        if cannot {
            let _ = self.line.as_ref().map(|l| l.shutdown(std::net::Shutdown::Both));
        } else if !self.old {
            // Not the installed file, because that can be another one by now.
            self.tell(json!({"do": "renew", "program": format!("/proc/{}/exe", std::process::id())}));
        }
        self.old = true;
    }
    /// On Linux the next version is the same process, so the line stays, and the vault stays open.
    #[cfg(target_os = "linux")]
    pub fn hand_over(&self) {
        use std::os::fd::AsRawFd;
        if let Some(fd) = self.line.as_ref().map(|l| l.as_raw_fd()) {
            self.tell(json!({"do": "move"}));
            unsafe { libc::fcntl(fd, libc::F_SETFD, 0) };
            std::env::set_var(LINE, fd.to_string());
        }
    }
    /// What was found, and shall go into the vault.
    fn found(&self) -> impl Iterator<Item = &Find> {
        self.found.iter().flat_map(|f| &f.items)
    }
    pub fn text(&self, s: Slot) -> String {
        self.typed.get(&s).cloned().unwrap_or_default()
    }
    pub fn type_in(&mut self, s: Slot, t: String) {
        self.typed.insert(s, t);
    }
}
#[cfg(target_os = "linux")]
const LINE: &str = "SCODE_VAULT";
fn connect(session: Option<&str>) -> Option<(Hear, Line)> {
    #[cfg(target_os = "linux")]
    if let Some(fd) = std::env::var(LINE).ok().and_then(|f| f.parse().ok()) {
        use std::os::fd::FromRawFd;
        std::env::remove_var(LINE);
        unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
        let line = unsafe { Line::from_raw_fd(fd) };
        return Some((line.try_clone().ok()?, line));
    }
    guard::start(session.unwrap_or_default()).inspect_err(|e| eprintln!("scode: the vault did not start: {e}")).ok()
}

/// Whether a question of the vault is only about using what is in the normal level.
fn soft(v: &Value) -> bool {
    v["deep"] == false && matches!(v["what"].as_str(), Some("use" | "sign"))
}

/// Numbers of the vault's own, so that they do not meet those of other programs.
const OURS: u64 = 1 << 63;

impl App {
    /// Something from the vault.
    pub fn vault_said(&mut self, v: Value) {
        if v["over"] == true {
            // It was stopped, so it begins anew, locked.
            let l: Vec<u64> = self.sessions.iter().flat_map(|s| &s.requests).filter(|r| r.n & OURS != 0).map(|r| r.n).collect();
            l.into_iter().for_each(|n| self.request_gone(n));
            let again = self.safe.state.there || self.safe.old;
            self.safe = Safe { begun: std::mem::take(&mut self.safe.begun), ..Safe::default() };
            self.lent(&Value::Null);
            if again && self.now - self.safe_at > 5.0 {
                self.safe_at = self.now;
                self.safe = Safe::new(self.host.session.as_deref(), self.send.clone());
            }
        } else if let Ok(s) = State::deserialize(&v["state"]) {
            self.safe.state = s;
            #[cfg(target_os = "linux")]
            if v["code"] == crate::keeper::CODE {
                self.safe.old = false;
            } else {
                self.safe.renew(v["renews"] != true);
            }
            if self.safe.state.deep {
                match self.safe.then.take().filter(|t| self.now - t.1 < 300.0).map(|t| t.0) {
                    Some(Then::Take(l)) => {
                        self.vault_take(l);
                        self.vault_page(Some(Nook::Found));
                    }
                    Some(Then::Use(to, id)) => self.vault_do(Do::Use(to, id)),
                    None => {}
                }
            }
            self.lent(&v["lent"]);
            self.agents_have_keys();
        } else if v["renewed"] == false {
            #[cfg(target_os = "linux")]
            self.safe.renew(true);
        } else if v["finding"] == true {
            (self.safe.finding, self.safe.found) = (true, None);
            self.show_found(&v);
        } else if !v["found"].is_null() || v["show"].is_boolean() {
            let mut new = Finds::deserialize(&v["found"]).ok();
            for f in new.iter_mut().flat_map(|f| &mut f.items) {
                (f.asked, f.web) = (f.kind.is_none(), f.kind.is_some() && !f.on);
            }
            // What the user chose already stays.
            if let (Some(new), Some(old)) = (&mut new, self.safe.found.take()) {
                if new.id == old.id {
                    for (n, o) in new.items.iter_mut().zip(old.items) {
                        (n.kind, n.hosts, n.on) = (o.kind, o.hosts, o.on);
                    }
                }
            }
            (self.safe.finding, self.safe.found, self.safe.sure) = (false, new, None);
            self.show_found(&v);
        } else if let Some(url) = v["open"].as_str() {
            browse(url);
        } else if let Some(n) = v["gone"].as_u64() {
            self.request_gone(n | OURS);
        } else if v["ask"].is_object() {
            self.vault_asks(&v["ask"]);
        } else if let Some(t) = v["say"].as_str() {
            match t {
                "wrong" | "wrong_code" => {
                    for r in self.sessions.iter_mut().flat_map(|s| &mut s.requests).filter(|r| r.want == Some(Want::Password)) {
                        r.typed.clear();
                    }
                    self.say(T::vault_wrong, 4.0);
                    // Once more, at the same place.
                    if self.card == Some(crate::app::Card::Settings) && self.form.tab == crate::settings::Tab::Vault && self.form.page.is_none() {
                        let code = t == "wrong_code";
                        if code {
                            self.vault_page(Some(Nook::Code));
                        }
                        self.edit_field(Field::Vault(if code { Slot::Code } else { Slot::Password }));
                    }
                }
                "kept" => self.say(T::vault_kept, 3.0),
                "twice" => self.say(T::vault_twice, 10.0),
                "key_locked" => self.say(T::vault_key_locked, 8.0),
                "key_unknown" | "name" => self.say(T::vault_bad, 5.0),
                "locked" => self.say(T::vault_ask, 4.0),
                "left" => self.say(T::vault_left, 8.0),
                e => self.note = Some((e.into(), self.now + 8.0)),
            }
        }
        self.wake();
    }

    /// A program asked for it, and the user said yes, so the page is there without another click.
    fn show_found(&mut self, v: &Value) {
        if v["show"] == true {
            self.open(crate::app::Card::Settings);
            self.set(Act::Tab(crate::settings::Tab::Vault));
            self.vault_page(Some(Nook::Found));
        }
    }

    fn vault_asks(&mut self, v: &Value) {
        let l = self.lang;
        let all = |k: &str| v[k].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
        let (names, hosts, real) = (all("names"), all("hosts"), v["real"] == true);
        let clean = |t: &str| t.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string();
        let mut about = vec![clean(v["line"].as_str().unwrap_or_default())];
        about.extend(v["about"].as_array().into_iter().flatten().filter_map(Value::as_str).map(clean));
        if !hosts.is_empty() {
            about.push(l.t(T::vault_only).replace("{}", &hosts));
        }
        if real {
            about.push(l.t(T::vault_real).into());
        }
        about.retain(|a| !a.is_empty());
        // The user started this agent with this key, so there is nothing to ask.
        if v["what"] == "use" && !real && self.safe.begun.get(v["session"].as_str().unwrap_or_default()) == Some(&names) {
            return self.safe.tell(json!({"do": "answer", "n": v["n"], "yes": true, "stay": true}));
        }
        // Only for this once, because the user can turn it off.
        if self.cfg.vault_auto && soft(v) && self.session(v["session"].as_str().unwrap_or_default()).is_some() {
            return self.safe.tell(json!({"do": "answer", "n": v["n"], "yes": true}));
        }
        let (want, ask, words) = match v["what"].as_str() {
            Some("open") if v["deep"] == true => (Want::Phone, T::vault_ask, vec![T::vault_phone, T::no]),
            Some("open") => (Want::Password, T::vault_ask, vec![]),
            Some("value") => (Want::Value, T::secret_ask, vec![]),
            Some("import") => (Want::Leave, T::vault_find_ask, vec![T::vault_find, T::no]),
            Some("server") => (Want::Leave, T::vault_is_for, vec![T::yes, T::no]),
            what => (Want::Leave, if what == Some("sign") { T::vault_sign } else { T::vault_use }, vec![T::vault_stay, T::no]),
        };
        // The name of the program only stands below what it wants. For the password it is of no use there.
        let list: Vec<Choice> = words.iter().enumerate().map(|(i, t)| Choice { n: i as u8 + 1, text: l.t(*t).into(), ..Default::default() }).collect();
        let ask = if want == Want::Value { names } else { l.t(ask).replacen("{}", &names, 1).replacen("{}", &hosts, 1) };
        let q = Question::new(ask, about, list, matches!(want, Want::Password | Want::Value).then_some(Space::Secret));
        let Some(line) = self.safe.line.as_ref().and_then(|l| l.try_clone().ok()) else { return };
        self.requested(Request::of_vault(v["n"].as_u64().unwrap_or(0) | OURS, v["session"].as_str().unwrap_or_default().into(), q, want, Box::new(line)));
    }
    /// A click on a card of the vault. Returns whether the card stays until the vault says more.
    pub fn vault_answer(&mut self, r: &mut Request, n: u8) -> bool {
        let k = r.n & !OURS;
        let v = match r.want {
            Some(Want::Phone) if n == 1 => {
                self.vault_phone(false);
                return true;
            }
            Some(Want::Password) => {
                self.safe.tell(json!({"do": "open", "password": r.typed}));
                r.typed.clear();
                return true;
            }
            Some(Want::Value) => json!({"do": "answer", "n": k, "yes": true, "value": r.typed}),
            _ => {
                let yes = n < r.q.list.len() as u8;
                json!({"do": "answer", "n": k, "yes": yes, "stay": yes})
            }
        };
        if r.want == Some(Want::Value) {
            self.forget_copied(&r.typed.clone());
        }
        self.safe.tell(v);
        false
    }
    /// A secret that lies in the clipboard can be read by every program, and now it is in the vault.
    fn forget_copied(&mut self, t: &str) {
        if !t.is_empty() && self.clip_text().trim() == t.trim() {
            self.clip_clear();
        }
    }
    fn vault_phone(&mut self, connect: bool) {
        let l = self.lang;
        if !connect && self.safe.state.known {
            // Once was enough.
            self.open(crate::app::Card::Settings);
            self.set(Act::Tab(crate::settings::Tab::Vault));
            self.vault_page(None);
            return self.edit_field(Field::Vault(Slot::Password));
        }
        let words: Value = [
            ("title", T::phone_title), ("text", T::phone_text), ("go", T::phone_go), ("done", T::phone_done), ("close", T::phone_close),
            ("cannot", T::phone_cannot), ("code", T::phone_code), ("code_text", T::phone_code_text), ("print", T::phone_print), ("twice", T::vault_twice),
        ].iter().map(|(k, t)| (k.to_string(), json!(l.t(*t)))).collect::<serde_json::Map<_, _>>().into();
        self.safe.tell(json!({"do": "phone", "connect": connect, "words": words}));
    }

    // ── In the settings ──

    pub fn vault_do(&mut self, d: Do) {
        let s = &self.safe;
        let text = |k: Slot| s.text(k);
        match d {
            Do::Create | Do::Password => {
                if text(Slot::Password).chars().count() < 8 || text(Slot::Password) != text(Slot::Again) {
                    return self.say(T::vault_short, 6.0);
                }
                s.tell(json!({"do": if d == Do::Create { "new" } else { "password" }, "password": text(Slot::Password)}));
                self.vault_page(None);
            }
            Do::Open if !text(Slot::Password).is_empty() => {
                s.tell(json!({"do": "open", "password": text(Slot::Password)}));
                self.vault_page(None);
            }
            Do::Code if !text(Slot::Code).is_empty() => {
                s.tell(json!({"do": "open", "code": text(Slot::Code)}));
                self.vault_page(None);
            }
            Do::Open | Do::Code => {}
            Do::Phone(connect) => self.vault_phone(connect),
            Do::Lock => s.tell(json!({"do": "lock"})),
            Do::Others(to) => self.safe.others = if self.safe.others == to { String::new() } else { to },
            Do::Use(to, id) => {
                self.safe.others.clear();
                if !self.safe.state.deep {
                    self.safe.then = Some((Then::Use(to, id), self.now));
                    return self.vault_phone(!self.safe.state.phone);
                }
                self.safe.tell(json!({"do": "use", "for": to, "id": id}));
            }
            Do::Put(kind) => {
                let one = if let Some(Page::Vault(Nook::One(id))) = &self.form.page { s.state.items.iter().find(|i| i.id == *id) } else { None };
                let name = one.map_or(text(Slot::Name).trim().to_string(), |i| i.name.clone());
                if one.is_some() && text(Slot::Value).trim().is_empty() {
                    // Only the servers are others, or nothing is.
                    if self.vault_hosts() {
                        self.vault_page(None);
                    }
                    return;
                }
                let typed = text(Slot::Host);
                let l = hosts(&if typed.trim().is_empty() { usual(&name).unwrap_or_default().join(" ") } else { typed });
                let value = text(Slot::Value);
                if !crate::secret::valid(&name) || value.trim().is_empty() || kind == Kind::Api && l.is_none() {
                    return self.say(T::vault_bad, 5.0);
                }
                s.tell(json!({"do": "put", "name": name, "kind": kind, "hosts": l.unwrap_or_default(), "value": value}));
                self.forget_copied(&value);
                self.vault_page(None);
            }
            Do::New | Do::Paste | Do::File(_) => {
                let own = text(Slot::Name).trim().to_string();
                let (name, value) = match &d {
                    Do::Paste => ("ssh".into(), self.clip_text()),
                    Do::File(p) => (p.file_name().map_or(String::new(), |n| n.to_string_lossy().into()), std::fs::read_to_string(p).unwrap_or_default()),
                    _ => ("ssh".to_string(), String::new()),
                };
                if d == Do::Paste && value.trim().is_empty() {
                    return self.say(T::key_none, 4.0);
                }
                let mut name = if own.is_empty() { name } else { own };
                // A second one does not take the place of the first.
                let had = |n: &str| self.safe.state.items.iter().any(|i| i.name == n);
                if had(&name) {
                    name = (2..).map(|k| format!("{name} {k}")).find(|n| !had(n)).unwrap_or_default();
                }
                self.safe.tell(json!({"do": "put", "name": name, "kind": Kind::Ssh, "value": value}));
                if d == Do::Paste {
                    self.forget_copied(&value);
                }
                self.vault_page(None);
            }
            Do::Drop(_) if !self.form.sure => self.form.sure = true,
            Do::Drop(id) => {
                s.tell(json!({"do": "drop", "id": id}));
                self.vault_page(None);
            }
            Do::Public(t) => self.copy(t),
            Do::Hint => self.copy(crate::os::named(HINT)),
            Do::Search => {
                s.tell(json!({"do": "find"}));
                (self.safe.finding, self.safe.found, self.safe.then) = (true, None, None);
                self.vault_page(Some(Nook::Found));
            }
            Do::In(n) => self.vault_take(vec![n]),
            Do::All => {
                let l = s.found().map(|f| f.n).collect();
                self.vault_take(l);
            }
            Do::Out(n) => s.tell(json!({"do": "out", "n": n})),
            Do::Is(n, kind) => {
                let l = hosts(&text(Slot::Host));
                if kind == Kind::Api && l.is_none() {
                    return self.say(T::vault_bad, 5.0);
                }
                if let Some(f) = self.safe.found.as_mut().and_then(|f| f.items.get_mut(n)) {
                    f.kind = Some(kind);
                    f.hosts = l.filter(|_| kind == Kind::Api).unwrap_or_default();
                }
                self.vault_page(Some(Nook::Found));
                self.vault_take(vec![n]);
            }
            Do::Clean(n) if s.sure != Some(n) => self.safe.sure = Some(n),
            Do::Clean(n) => {
                s.tell(json!({"do": "clean", "file": n}));
                self.safe.sure = None;
            }
            Do::Done => s.tell(json!({"do": "done"})),
            Do::Leave => {
                s.tell(json!({"do": "leave"}));
                (self.safe.found, self.safe.then) = (None, None);
                self.vault_page(None);
            }
            Do::Show => {
                self.open(crate::app::Card::Settings);
                self.set(Act::Tab(crate::settings::Tab::Vault));
            }
        }
    }
    fn vault_page(&mut self, n: Option<Nook>) {
        self.set(Act::Page(n.map(Page::Vault)));
    }
    /// Enter in one of its fields does what the button below them does.
    pub fn vault_enter(&mut self) {
        let d = match &self.form.page {
            Some(Page::Vault(Nook::New(Kind::Ssh))) => return,
            Some(Page::Vault(Nook::New(k))) => Do::Put(*k),
            Some(Page::Vault(Nook::One(id))) => match self.safe.state.items.iter().find(|i| i.id == *id).map(|i| i.kind) {
                Some(k) => Do::Put(k),
                None => return,
            },
            Some(Page::Vault(Nook::Code)) => Do::Code,
            Some(Page::Vault(Nook::Password)) => Do::Password,
            Some(Page::Vault(Nook::Find(n))) => Do::Is(*n, Kind::Api),
            Some(Page::Vault(Nook::Found)) => return,
            _ if self.safe.state.there => Do::Open,
            _ => Do::Create,
        };
        self.vault_do(d);
    }
    /// Keeps the servers of a key if they were changed. False if they cannot be right.
    fn vault_hosts(&mut self) -> bool {
        let Some(Page::Vault(Nook::One(id))) = &self.form.page else { return true };
        let Some(old) = self.safe.state.items.iter().find(|i| i.id == *id && i.kind == Kind::Api) else { return true };
        match hosts(&self.safe.text(Slot::Host)) {
            Some(l) if l != old.hosts => self.safe.tell(json!({"do": "hosts", "id": id, "hosts": l})),
            Some(_) => {}
            None if old.hosts.is_empty() && self.safe.text(Slot::Host).trim().is_empty() => {}
            None => {
                self.say(T::vault_bad, 5.0);
                return false;
            }
        }
        true
    }
    /// Puts some of what was found into the vault. For keys of APIs the deep level is opened first.
    fn vault_take(&mut self, l: Vec<usize>) {
        let s = &self.safe;
        let l: Vec<&Find> = s.found().filter(|f| !f.there && l.contains(&f.n)).collect();
        if !s.state.deep && l.iter().any(|f| f.api()) {
            self.safe.then = Some((Then::Take(l.iter().map(|f| f.n).collect()), self.now));
            return self.vault_phone(!self.safe.state.phone);
        }
        // What nobody has confirmed yet does not count as the server of a key.
        let l: Vec<Value> = l.iter().map(|f| json!({"n": f.n, "kind": f.kind.unwrap_or(Kind::Api), "hosts": if f.kind == Some(Kind::Api) { f.hosts.as_slice() } else { &[] }})).collect();
        s.tell(json!({"do": "take", "items": l}));
    }
    /// One key, and the field at its end.
    pub fn key_row(&mut self, r: Rect, text: &str, sub: &str, end: End, act: Act, side: Act) {
        let k = if act == Act::Nothing { 0.0 } else { self.warm(&act) };
        self.b.boxed(r, 16.0, veil(0.08 * k));
        let (x, room) = (r.x + 44.0, r.w - 44.0 - 62.0);
        self.icon(r.x + 23.0, r.cy(), icons::KEY, 17.0, 1.9, mix(t2(), t1(), k));
        let t = self.t.fit(&self.b, text, room, 15.0, 600);
        self.txt(x, r.cy() - 9.0, &t, 15.0, 600, mix(tx(), t1(), k));
        let t = self.t.fit(&self.b, sub, room, 13.0, 420);
        self.txt(x, r.cy() + 10.0, &t, 13.0, 420, t3());
        self.hot(r, act);
        let k = self.warm(&side);
        let b = Rect::new(r.right() - 46.0, r.cy() - 17.0, 34.0, 34.0);
        let (ink, fill) = match end {
            End::Yes => (blue(), theme::glow(theme::ACCENT, 0.25)),
            End::Out => (RED, rgb(0xff5148, 0.2)),
            End::More(_) => (veil(0.12), veil(0.1)),
        };
        let icon = match end {
            End::Yes => icons::CHECK,
            End::Out => icons::X,
            End::More(open) => if open { icons::UP } else { icons::DOWN },
        };
        self.b.framed(b, 11.0, mix(veil(0.03), fill, k), mix(veil(0.12), ink, k), 1.0);
        self.icon(b.cx(), b.cy(), icon, 15.0, 2.2, mix(t2(), if end == End::Out { RED } else { t1() }, k));
        // A finger or a hasty click beside the field still means the field.
        self.hot(Rect::new(r.right() - 56.0, r.y, 56.0, r.h), side);
    }

    // ── What a key is for ──

    /// The keys in the vault that fit one of these variables, the most likely one first, and the variable of each.
    fn keys_for(&self, vars: &[&'static str]) -> Vec<(&Entry, &'static str)> {
        let mut l: Vec<(&Entry, &'static str, usize)> = vec![];
        for (at, var) in vars.iter().enumerate() {
            let hosts = known::usual(var).unwrap_or_default();
            for i in self.safe.state.items.iter().filter(|i| i.kind == Kind::Api) {
                let of = if i.hosts.is_empty() { known::usual(&i.name).unwrap_or_default() } else { i.hosts.clone() };
                if of.iter().any(|h| hosts.contains(h)) && !l.iter().any(|o| o.0.id == i.id) {
                    l.push((i, var, at * 3 + if i.name == *var { 0 } else if i.name.starts_with(var) { 1 } else { 2 }));
                }
            }
        }
        l.sort_by_key(|k| k.2);
        l.into_iter().map(|k| (k.0, k.1)).collect()
    }
    /// The key from the vault for a service or an agent, or one that could be it if that is wanted. Nothing if there is none.
    pub fn vault_key_rows(&self, to: &str, vars: &[&'static str], want: bool) -> Vec<Row> {
        let l = self.lang;
        let all = self.keys_for(vars);
        let used = self.safe.state.items.iter().find(|i| i.uses.iter().any(|u| u == to));
        let Some(one) = used.or(all.first().filter(|_| want).map(|k| k.0)) else { return vec![] };
        let others = Act::Vault(Do::Others(to.into()));
        let open = self.safe.others == to;
        // An agent gets it when it starts, and then the vault is opened if it is not.
        let shut = used.is_some() && !to.contains(':') && lent(to).is_none();
        let mut v = vec![match used {
            Some(i) => Row::Key { text: i.name.clone(), sub: l.t(if shut { T::vault_shut } else { T::vault_used }).into(), end: End::More(open), act: if shut { Act::Vault(Do::Phone(false)) } else { others.clone() }, side: others },
            None => Row::Key { text: one.name.clone(), sub: l.t(T::vault_fits).into(), end: End::Yes, act: if all.len() > 1 { others } else { Act::Vault(Do::Use(to.into(), one.id.clone())) }, side: Act::Vault(Do::Use(to.into(), one.id.clone())) },
        }];
        if open {
            v.extend(all.iter().map(|(i, _)| Row::Item { icon: None, logo: Some(" "), text: i.name.clone(), sub: String::new(), right: String::new(), tick: used.is_some_and(|u| u.id == i.id), act: Act::Vault(Do::Use(to.into(), i.id.clone())) }));
            if used.is_some() {
                v.push(item(icons::X, l.t(T::vault_unused), Act::Vault(Do::Use(to.into(), String::new()))));
            }
        }
        v
    }
    /// The name of the key that is used for this.
    pub fn vault_key(&self, to: &str) -> Option<String> {
        self.safe.state.items.iter().find(|i| i.uses.iter().any(|u| u == to)).map(|i| i.name.clone())
    }
    /// The key that this agent starts with, as `scode vault run` wants it. Also remembers that the user is starting it.
    pub fn starts_with(&mut self, agent: &str) -> Option<String> {
        let name = self.vault_key(&format!("agent:{agent}"));
        self.safe.starts = name.clone().map(|n| (n, self.now));
        let (name, var) = (name?, variable(agent)?);
        Some(if name == var { name } else { format!("{var}={name}") })
    }
    /// Other keys mean other models, so the lists of those agents are asked for once more.
    fn agents_have_keys(&self) {
        let to = |a: &'static str| {
            let name = self.vault_key(&format!("agent:{a}"))?;
            self.keys_for(known::wanted(a)).iter().find(|k| k.0.name == name).map(|k| (a, k.1))
        };
        let new: Vec<_> = known::KEYED.into_iter().filter_map(to).collect();
        let mut now = KEYED.lock().unwrap_or_else(|e| e.into_inner());
        let mut lists = self.models.lock().unwrap_or_else(|e| e.into_inner());
        for (a, _) in new.iter().chain(now.iter()).filter(|k| !(new.contains(k) && now.contains(k))) {
            lists.remove(*a);
        }
        *now = new;
    }
    /// The session that was just made is the one of that agent.
    pub fn has_started(&mut self, session: &str) {
        if let Some((name, _)) = self.safe.starts.take().filter(|s| self.now - s.1 < 20.0) {
            self.safe.begun.insert(session.into(), name);
        }
    }
    /// The vault gave a key for something of ours, or took it back.
    fn lent(&mut self, v: &Value) {
        for id in lend(v) {
            self.key_is_new(&id);
            // Whoever came here to choose a service for speech has done so.
            let asked = matches!(&self.form.page, Some(Page::Key(k)) if *k == id) || matches!(&self.card, Some(Card::Key(k)) if *k == id);
            if asked && lent(&id).is_some() {
                self.use_voice(&id);
            }
        }
    }
    /// Whoever leaves a page leaves nothing behind in its fields.
    pub fn vault_forget(&mut self) {
        self.safe.typed.clear();
        if let (Some(Page::Vault(Nook::Find(n))), Some(f)) = (&self.form.page, &self.safe.found) {
            let l = f.items.get(*n).map(|f| f.hosts.join(", ")).unwrap_or_default();
            self.safe.typed.insert(Slot::Host, l);
        }
        if let Some(Page::Vault(Nook::One(id))) = &self.form.page {
            if let Some(i) = self.safe.state.items.iter().find(|i| i.id == *id) {
                self.safe.typed.insert(Slot::Host, i.hosts.join(", "));
            }
        }
    }

    pub fn vault_title(&self, n: &Nook) -> String {
        match n {
            Nook::New(k) => self.lang.t(match k { Kind::Api => T::vault_api, Kind::Ssh => T::vault_ssh, Kind::Password => T::vault_pass }).into(),
            Nook::One(id) => self.safe.state.items.iter().find(|i| i.id == *id).map_or(String::new(), |i| i.name.clone()),
            Nook::Code => self.lang.t(T::vault_code).into(),
            Nook::Password => self.lang.t(T::vault_change).into(),
            Nook::Found => self.lang.t(T::vault_import).into(),
            Nook::Find(n) => self.safe.found.as_ref().and_then(|f| f.items.get(*n)).map_or(String::new(), |f| f.name.clone()),
        }
    }
    fn vault_input(&self, text: T, s: Slot, hint: &str) -> Row {
        Row::Input { text: self.lang.t(text).into(), f: Field::Vault(s), hint: hint.into() }
    }
    fn vault_twice(&self) -> [Row; 2] {
        [self.vault_input(T::vault_password, Slot::Password, ""), self.vault_input(T::vault_again, Slot::Again, "")]
    }

    fn found_rows(&self) -> Vec<Row> {
        let (l, s) = (self.lang, &self.safe);
        let note = |t: T| Row::Note(l.t(t).into());
        let leave = |t: T| item(if t == T::done { icons::CHECK } else { icons::X }, l.t(t), Act::Vault(Do::Leave));
        let again = item(icons::FIND, l.t(T::vault_find), Act::Vault(Do::Search));
        if s.finding {
            return vec![note(T::vault_finding)];
        }
        let Some(f) = &s.found else { return vec![note(T::vault_import_why), again] };
        if f.taken {
            let mut v = vec![Row::Note(l.t(T::vault_took).replace("{}", &f.count.to_string()))];
            if !f.seen.is_empty() {
                v.push(Row::Note(l.t(T::vault_seen).replace("{}", &f.seen.join(", "))));
            }
            if s.state.items.iter().any(|i| i.kind == Kind::Api && i.hosts.is_empty()) {
                v.push(note(T::vault_later));
            }
            if !f.files.is_empty() {
                v.extend([Row::Title(l.t(T::vault_old).into()), note(T::vault_old_why)]);
                v.extend(f.files.iter().enumerate().map(|(i, o)| {
                    let t = if s.sure == Some(i) { l.t(T::remove_sure).into() } else { l.t(if o.whole { T::vault_delete } else { T::vault_clean }).replace("{}", &o.at) };
                    item(icons::X, &t, Act::Vault(Do::Clean(i)))
                }));
            }
            v.extend([Row::Title(String::new()), leave(T::done)]);
            return v;
        }
        if f.items.is_empty() {
            return vec![note(T::vault_none), again];
        }
        let place = |f: &Find| match f.at.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [one, more @ ..] => format!("{one} +{}", more.len()),
        };
        let mut v = vec![note(T::vault_import_what)];
        let left = s.found().filter(|f| !f.there).count();
        // It stays in its place when nothing is left, so that the list does not move below the mouse.
        v.push(match left {
            0 => item(icons::LOCK, &l.t(T::vault_took).replace("{}", &f.items.len().to_string()), Act::Nothing),
            _ => item(icons::CHECK, &l.t(T::vault_all).replace("{}", &left.to_string()), Act::Vault(Do::All)),
        });
        // The keys of APIs go to the deep level. It opens by itself when one of them is clicked on.
        if !s.state.deep && s.found().any(|f| !f.there && f.api()) {
            v.push(note(T::vault_deep_why));
            v.push(item(icons::PHONE, l.t(if s.state.phone { T::vault_phone } else { T::vault_connect }), Act::Vault(Do::Phone(!s.state.phone))));
            if s.state.phone {
                v.push(item(icons::KEY, l.t(T::vault_code), Act::Page(Some(Page::Vault(Nook::Code)))));
            }
        }
        v.push(if left < f.items.len() { item(icons::NEXT, l.t(T::done), Act::Vault(Do::Done)) } else { leave(T::vault_leave) });
        v.push(Row::Title(String::new()));
        let row = |f: &Find| {
            let to = match f.kind {
                _ if f.there => l.t(T::vault_in).to_string(),
                Some(Kind::Ssh) => "SSH".into(),
                Some(Kind::Password) => l.t(T::vault_password).to_string(),
                None if !f.hosts.is_empty() => format!("{}?", f.hosts.join(", ")),
                _ => f.hosts.join(", "),
            };
            let act = match f.there {
                true => Act::Nothing,
                _ if f.asked => Act::Page(Some(Page::Vault(Nook::Find(f.n)))),
                _ => Act::Vault(Do::In(f.n)),
            };
            let sub = [to, place(f)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
            Row::Key { text: f.name.clone(), sub, end: if f.there { End::Out } else { End::Yes }, act, side: Act::Vault(if f.there { Do::Out(f.n) } else { Do::In(f.n) }) }
        };
        v.extend(f.items.iter().filter(|f| !f.asked && !f.web).map(row));
        if f.items.iter().any(|f| f.asked) {
            v.extend([Row::Title(l.t(T::vault_no_host).into()), note(T::vault_later)]);
            v.extend(f.items.iter().filter(|f| f.asked).map(row));
        }
        if f.items.iter().any(|f| f.web) {
            v.push(Row::Title(l.t(T::vault_web).into()));
            v.extend(f.items.iter().filter(|f| f.web).map(row));
        }
        v
    }

    pub fn vault_page_rows(&self, n: &Nook) -> Vec<Row> {
        let l = self.lang;
        let save = |k: Kind| item(icons::CHECK, l.t(T::secret_save), Act::Vault(Do::Put(k)));
        match n {
            Nook::New(k @ (Kind::Api | Kind::Password)) => {
                let api = *k == Kind::Api;
                let mut v = vec![self.vault_input(T::name, Slot::Name, if api { "OPENAI_API_KEY" } else { "DATABASE_PASSWORD" })];
                if api {
                    v.push(self.vault_input(T::vault_host, Slot::Host, &usual(&self.safe.text(Slot::Name)).map_or("api.example.com".into(), |l| l.join(", "))));
                }
                v.push(self.vault_input(if api { T::vault_key } else { T::vault_password }, Slot::Value, l.t(T::secret_type)));
                if !api {
                    v.push(Row::Note(l.t(T::vault_real).into()));
                }
                v.extend([Row::Title(String::new()), save(*k)]);
                v
            }
            Nook::New(Kind::Ssh) => {
                let mut v = vec![self.vault_input(T::name, Slot::Name, "ssh"), item(icons::PLUS, l.t(T::ssh_new), Act::Vault(Do::New)), item(icons::CLIP, l.t(T::key_paste), Act::Vault(Do::Paste))];
                let files = files();
                if !files.is_empty() {
                    v.extend([Row::Title("~/.ssh".into()), Row::Note(l.t(T::ssh_stays).into())]);
                    v.extend(files.into_iter().map(|p| item(icons::KEY, &p.file_name().map_or(String::new(), |n| n.to_string_lossy().into()), Act::Vault(Do::File(p.clone())))));
                }
                v
            }
            Nook::One(id) => {
                let s = &self.safe.state;
                let Some(i) = s.items.iter().find(|i| i.id == *id) else { return vec![] };
                let mut v = vec![];
                if if i.kind.deep() { s.deep } else { s.normal } {
                    if i.kind == Kind::Api {
                        v.push(self.vault_input(T::vault_host, Slot::Host, ""));
                    }
                    if i.kind != Kind::Ssh {
                        v.extend([self.vault_input(T::vault_new, Slot::Value, l.t(T::secret_type)), save(i.kind)]);
                    }
                } else {
                    v.push(Row::Note(l.t(T::vault_ask).into()));
                }
                if i.kind == Kind::Ssh {
                    v.push(item(icons::COMPARE, l.t(T::ssh_copy), Act::Vault(Do::Public(format!("{} {}", i.public, i.name.replace(' ', "-"))))));
                }
                v.extend([Row::Title(String::new()), item(icons::X, l.t(if self.form.sure { T::remove_sure } else { T::vault_drop }), Act::Vault(Do::Drop(id.clone())))]);
                v
            }
            Nook::Found => self.found_rows(),
            Nook::Find(n) => {
                let Some(f) = self.safe.found.as_ref().and_then(|f| f.items.get(*n)) else { return vec![] };
                let mut v = vec![Row::Note(f.at.join("\n")), self.vault_input(T::vault_host, Slot::Host, "api.example.com")];
                if !f.hosts.is_empty() && f.kind.is_none() {
                    v.push(Row::Note(l.t(T::vault_guess).into()));
                }
                v.push(item(icons::CHECK, l.t(T::vault_choose), Act::Vault(Do::Is(*n, Kind::Api))));
                v.extend([Row::Title(String::new()), item(icons::KEY, l.t(T::vault_is_pass), Act::Vault(Do::Is(*n, Kind::Password))), Row::Note(l.t(T::vault_real).into())]);
                v
            }
            Nook::Code => vec![self.vault_input(T::vault_code, Slot::Code, "ABCD-1234-…"), item(icons::LOCK, l.t(T::vault_open), Act::Vault(Do::Code))],
            Nook::Password => {
                let mut v: Vec<Row> = self.vault_twice().into();
                v.push(item(icons::CHECK, l.t(T::secret_save), Act::Vault(Do::Password)));
                v
            }
        }
    }

    pub fn vault_rows(&self) -> Vec<Row> {
        let (l, s) = (self.lang, &self.safe.state);
        if let Some(e) = &s.broken {
            return vec![Row::Note(e.clone())];
        }
        if !s.there {
            let mut v = vec![Row::Note(l.t(T::vault_why).into())];
            v.extend(self.vault_twice());
            v.push(item(icons::LOCK, l.t(T::vault_make), Act::Vault(Do::Create)));
            return v;
        }
        let list = |deep: bool| s.items.iter().filter(move |i| i.kind.deep() == deep).map(|i| Row::Go {
            text: i.name.clone(),
            logo: None,
            value: if i.kind == Kind::Ssh { "SSH".into() } else if i.kind == Kind::Api && i.hosts.is_empty() { l.t(T::vault_no_host).into() } else { i.hosts.join(", ") },
            page: Page::Vault(Nook::One(i.id.clone())),
        });
        let add = |t: T, k: Kind| item(icons::PLUS, l.t(t), Act::Page(Some(Page::Vault(Nook::New(k)))));
        let phone = |t: T, connect: bool| item(icons::PHONE, l.t(t), Act::Vault(Do::Phone(connect)));

        let mut v = vec![Row::Title(l.t(T::vault_normal).into())];
        if !s.normal {
            v.extend([self.vault_input(T::vault_password, Slot::Password, ""), item(icons::LOCK, l.t(T::vault_open), Act::Vault(Do::Open))]);
        }
        v.extend(list(false));
        if s.normal {
            v.extend([add(T::vault_ssh, Kind::Ssh), add(T::vault_pass, Kind::Password)]);
        }
        v.push(Row::Switch { logo: None, text: l.t(T::vault_auto).into(), on: self.cfg.vault_auto, act: Act::Toggle(crate::settings::Toggle::Vault) });
        v.push(Row::Title(l.t(T::vault_deep).into()));
        if !s.phone {
            v.push(Row::Note(l.t(T::vault_deep_why).into()));
            if s.normal {
                v.push(phone(T::vault_connect, true));
            }
        } else if !s.deep && !s.known {
            v.extend([phone(T::vault_phone, false), item(icons::KEY, l.t(T::vault_code), Act::Page(Some(Page::Vault(Nook::Code))))]);
        }
        v.extend(list(true));
        if s.deep {
            v.push(add(T::vault_api, Kind::Api));
        }
        v.push(Row::Title(String::new()));
        if s.normal {
            v.push(item(icons::FIND, l.t(T::vault_import), Act::Page(Some(Page::Vault(Nook::Found)))));
        }
        if s.normal || s.deep || s.known {
            v.push(item(icons::LOCK, l.t(T::vault_lock), Act::Vault(Do::Lock)));
        }
        if s.deep {
            v.push(phone(T::vault_connect, true));
        }
        if s.normal {
            v.push(item(icons::PEN, l.t(T::vault_change), Act::Page(Some(Page::Vault(Nook::Password)))));
        }
        v.push(item(icons::COMPARE, l.t(T::vault_hint), Act::Vault(Do::Hint)));
        v
    }
    /// The lock beside the sessions, if there is a vault: its picture, and whether something is open.
    pub fn vault_lock(&self) -> Option<&'static str> {
        let s = &self.safe.state;
        s.there.then_some(if s.normal || s.deep { icons::UNLOCKED } else { icons::LOCK })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_normal_level_is_used_without_a_question() {
        assert!(soft(&json!({"what": "use", "deep": false, "real": true})) && soft(&json!({"what": "sign", "deep": false})));
        assert!(!soft(&json!({"what": "use", "deep": true})) && !soft(&json!({"what": "use"})));
        // To open it, to type a key, to look for keys or to say where one goes is up to the user.
        for what in ["open", "value", "import", "server"] {
            assert!(!soft(&json!({"what": what, "deep": false})), "{what}");
        }
    }

    #[test]
    fn a_service_is_asked_through_the_vault() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        // curl looks for the file before it does anything else.
        let ca = std::env::temp_dir().join(format!("scode way {}.pem", std::process::id()));
        std::fs::write(&ca, "").unwrap();
        let v = |keys: Value| json!({"proxy": format!("http://vault:word@{}", l.local_addr().unwrap()), "ca": ca, "keys": keys});
        assert_eq!(lend(&v(json!({"a-test": "sk-SYNAGYVAULT1"}))), ["a-test"]);
        assert!(lent("a-test").is_some() && lent("b-test").is_none() && way("b-test").is_empty());
        let mut c = std::process::Command::new("curl").args(["-sS", "-m", "20", "-K", "-", "https://api.example.com/v1"]).stdin(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().unwrap();
        c.stdin.take().unwrap().write_all(way("a-test").as_bytes()).unwrap();
        let (mut s, _) = l.accept().unwrap();
        let mut b = [0; 1000];
        let n = s.read(&mut b).unwrap();
        let t = String::from_utf8_lossy(&b[..n]).to_string();
        assert!(t.starts_with("CONNECT api.example.com:443 ") && t.contains("Proxy-Authorization: Basic dmF1bHQ6d29yZA=="), "{t}");
        drop(s);
        assert!(!c.wait().unwrap().success());
        std::fs::remove_file(&ca).unwrap();
        assert_eq!(lend(&Value::Null), ["a-test"]);
        assert!(way("a-test").is_empty());
    }
    #[test]
    fn servers_are_read_as_people_write_them() {
        assert_eq!(host(" https://API.openai.com/v1/ ").as_deref(), Some("api.openai.com"));
        assert_eq!(host("db.example.com:8443").as_deref(), Some("db.example.com:8443"));
        assert_eq!(host("localhost:9000").as_deref(), Some("localhost:9000"));
        for bad in ["", "openai", "*.openai.com", "a b.com", "a.com:0", "a.com:x", "user@a.com"] {
            assert_eq!(host(bad), None, "{bad}");
        }
        assert_eq!(hosts("a.com, b.com:8443").unwrap(), ["a.com", "b.com:8443"]);
        assert!(hosts("a.com, b").is_none() && hosts("  ").is_none());
    }
}
