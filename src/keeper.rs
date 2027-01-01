//! Keeps the vault while it is open. This is a process of its own, which no other program may look into. It hears two sides.
//! The window has the only line on which the vault is opened, filled and asked for a yes. Programs come over a socket, and
//! can only ask for what the user then allows. Nothing here ever says a key back to the window, so there is no button that
//! shows one.
//!
//! The phone is only needed once. On Linux the window stays the same process when it becomes a newer version, so the next
//! process of the vault gets what is open right from this one. When the window is closed, this one rests as long as the
//! server runs: the next window has a process of its own, and that one gets it once the user has typed the password. Anybody
//! can say that they are the window, so without the password there is nothing.

use crate::broker::{self, Broker, Run, Swap};
use crate::guard::{self, Line};
use crate::os::{self, Both, Listener, Stream};
use crate::find::{self, Found};
use crate::known::{self, usual};
use crate::safe::{host, Kind};
use crate::vault::{self, random, Before, Item, Key, Text, Vault};
use crate::{secret, server, ssh};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const HELP: &str = "scode vault: programs use the keys of the user, without having them

Usage: scode vault                                What is in it, without the values
       scode vault run [--server <KEY>=<NAME>]... <KEY>... -- <COMMAND>
                                                  Runs a command that may use them. A key that has no server yet needs
                                                  --server the first time, and the user confirms it
       scode vault add <KEY> [--server <NAME>] [--about <TEXT>]
                                                  Asks the user for a key, and puts it into the vault
       scode vault import [<FOLDER or FILE>...] [--server <KEY>=<NAME>]...
                                                  Finds the keys that the user has in files such as .env, and lets the
                                                  user take them over. You hear their names, never a value

With run, <VARIABLE>=<KEY> gives the command a key under another name. The command finds each key in its environment. For a key of an API that is only a stand-in: the real one takes its place
on the way to the server that it belongs to, in the head or the address of a request over https. So send it there as
usual, and to no other server. Printing it, or writing it into a file, is of no use. Passwords are real.

The user says yes in the window, once for the whole session. Ends with 1 if not, and with 3 if nobody can answer.";

/// What somebody who waits here is told.
enum Word {
    Yes { stay: bool, value: Text },
    /// The names of the keys that the user took over, of those left behind because nobody knows their server, and of those
    /// that came along without one.
    Took(Vec<String>, Vec<String>, Vec<String>),
    No,
    /// The window does not show that session.
    Nobody,
    /// Another process has the vault now, so ask that one.
    Again,
    /// The program says that it is done, or it is gone.
    Over,
    Gone,
}
struct Wait {
    to: Sender<Word>,
    /// It waits for a level to be opened: the deep one, or the normal one.
    open: Option<bool>,
    what: Value,
}
/// The page for the phone. It is good for one time.
struct Page {
    path: String,
    word: String,
    connect: bool,
    ask: String,
    words: Value,
    got: bool,
    /// The device is connected. Holds what was there before it.
    done: Option<Before>,
    since: Instant,
}
/// What was found in the files of the user.
struct Hoard {
    n: u64,
    l: Vec<Found>,
    /// What the user took over since then, its name in the vault, and whether it is there without a server.
    took: Vec<(usize, String, bool)>,
    /// Everything of it that is in the vault, once the user is done with choosing.
    kept: HashMap<usize, String>,
    taken: bool,
    /// The files in which that still stands.
    files: Vec<PathBuf>,
    seen: Vec<String>,
    /// The program that wanted it, if it was one.
    to: Option<Sender<Word>>,
}
impl Hoard {
    /// The program that waits hears what the user took over.
    fn report(&mut self) {
        let Some(to) = self.to.take() else { return };
        let mut open: Vec<String> = self.l.iter().enumerate().filter(|(n, f)| f.kind.is_none() && !self.took.iter().any(|t| t.0 == *n)).map(|(_, f)| f.name.clone()).collect();
        open.dedup();
        let names: Vec<String> = self.took.iter().map(|t| t.1.clone()).collect();
        let bare = self.took.iter().filter(|t| t.2).map(|t| t.1.clone()).collect();
        let _ = to.send(if names.is_empty() { Word::No } else { Word::Took(names, open, bare) });
    }
}
/// What Synagy Code itself may use. It has stand-ins too, as long as the window is there, like every program that runs.
struct Lent {
    of: Vec<(String, Item)>,
    word: String,
    run: Arc<Run>,
    said: Value,
}
struct Keeper {
    /// Nothing once the window is closed, or has a newer process.
    line: Option<Line>,
    at: PathBuf,
    /// Another process has the vault now. This one only stays for programs that still run with a key from it.
    moved: bool,
    /// Those that had the vault before, as long as they stay. They end when they are let go.
    elders: HashMap<u64, Both>,
    normal: Option<Key>,
    deep: Option<Key>,
    /// What a session may use until the vault is locked: session and entry.
    granted: HashSet<(String, String)>,
    waits: HashMap<u64, Wait>,
    count: u64,
    broker: Option<(Broker, PathBuf)>,
    lent: Option<Lent>,
    page: Option<Page>,
    page_port: u16,
    ca: PathBuf,
    found: Option<Hoard>,
}
static K: OnceLock<Mutex<Keeper>> = OnceLock::new();
static MOVES: AtomicBool = AtomicBool::new(false);
/// How many programs are here right now.
static HERE: AtomicUsize = AtomicUsize::new(0);
/// Another one when something of the vault changed, see `build.rs`.
pub const CODE: &str = env!("VAULT_CODE");
fn keeper() -> MutexGuard<'static, Keeper> {
    K.get().expect("it runs").lock().unwrap_or_else(|e| e.into_inner())
}

fn place(set: Option<&str>) -> PathBuf {
    server::socket(set).with_extension("vault")
}

/// The process itself.
pub fn run(args: &[String]) -> i32 {
    let Some((hear, line)) = guard::shut(args) else { return 1 };
    let set = args.first().map(String::as_str).filter(|s| !s.is_empty());
    let at = place(set);
    let ca = at.with_extension(format!("{}.ca.pem", std::process::id()));
    let k = Keeper { line: Some(line), at: at.clone(), moved: false, elders: HashMap::new(), normal: None, deep: None, granted: HashSet::new(), waits: HashMap::new(), count: 0, broker: None, lent: None, page: None, page_port: 0, ca, found: None };
    let _ = K.set(Mutex::new(k));
    if let Some(dir) = at.parent() {
        let _ = std::fs::create_dir_all(dir).and_then(|_| os::only_mine(dir));
    }
    // What the window had said already when the process before this one ended.
    #[allow(unused_mut)]
    let mut rest = vec![];
    {
        let mut k = keeper();
        let first = args.get(1).is_none_or(|a| a != "next");
        if first {
            k.tidy();
        }
        // Whoever comes from now on waits until it is clear what is open.
        listen(&at);
        #[cfg(target_os = "linux")]
        if !first {
            let mut will = Text::default();
            if let Some(link) = guard::before().ok().map(Both::new).filter(|l| BufReader::new(l.clone()).read_line(&mut will).is_ok()) {
                rest = k.inherit(&will);
                k.after(link);
            }
            k.show_found(false);
        }
        k.state();
    }
    let mut hear = BufReader::new(std::io::Cursor::new(rest).chain(hear));
    loop {
        let mut l = Text::default();
        if !hear.read_line(&mut l).is_ok_and(|n| n > 0) {
            break;
        }
        // A new place for the next line, because a key can have been in this one.
        if hear.buffer().is_empty() {
            hear = BufReader::new(hear.into_inner());
        }
        let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
        #[cfg(target_os = "linux")]
        if v["do"] == "renew" {
            match next(v["program"].as_str().unwrap_or_default(), set, hear.buffer()) {
                Ok(link) => {
                    drop(hear);
                    elder(link);
                }
                Err(e) => {
                    eprintln!("scode: the vault of the new version did not start: {e}");
                    keeper().tell(json!({"renewed": false}));
                }
            }
            continue;
        }
        window(&v);
    }
    // The window is closed.
    drop(hear);
    rests(set);
    quit()
}

/// Programs come here.
fn listen(at: &Path) -> bool {
    let _ = std::fs::remove_file(at);
    let l = match Listener::bind(at) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("scode: {}: {e}", at.display());
            return false;
        }
    };
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            HERE.fetch_add(1, Relaxed);
            std::thread::spawn(move || {
                let heir = comes(c);
                HERE.fetch_sub(1, Relaxed);
                if let Some(link) = heir {
                    elder(link);
                }
                over();
            });
        }
    });
    true
}

// ── Who comes after ──

/// Where the next process finds this one while no window is there.
fn resting(at: &Path) -> PathBuf {
    at.with_extension("rests.vault")
}

/// The window is a newer version now, so its process of the vault takes the place of this one. Comes back with the line to it.
#[cfg(target_os = "linux")]
fn next(program: &str, set: Option<&str>, rest: &[u8]) -> std::io::Result<Line> {
    let mut k = keeper();
    let line = k.line.as_ref().ok_or(std::io::ErrorKind::NotConnected)?;
    let mut link = guard::next(program, set.unwrap_or_default(), line)?;
    writeln!(link, "{}", *k.will(rest))?;
    k.give_up();
    Ok(link)
}

/// Without a window. Sessions go on without one, so what is open stays, and so do the programs that run with a key.
fn rests(set: Option<&str>) {
    let at = {
        let mut k = keeper();
        (k.line, k.page) = (None, None);
        k.unlend();
        k.leave();
        let l: Vec<u64> = k.waits.keys().copied().collect();
        l.into_iter().for_each(|n| k.answer(n, Word::Nobody));
        if k.normal.is_none() {
            return;
        }
        resting(&k.at)
    };
    if listen(&at) {
        server::over(set);
    }
}

/// The next process is here, or a program that would like to be it. So it hears nothing before it has shown that it knows
/// the normal key, which only the password opens. Returns the line to it once it has everything.
fn heir(v: &Value, line: &mut Both, read: &mut impl BufRead) -> Option<()> {
    let normal = {
        let k = keeper();
        k.normal.clone().filter(|_| k.line.is_none())?
    };
    match v["rests"].as_str()? {
        "deep" => {
            let _ = writeln!(line, "{}", json!({"deep": keeper().deep.is_some()}));
            None
        }
        "lock" => quit(),
        "next" => {
            let n = vault::hex(&random::<16>());
            writeln!(line, "{}", json!({"n": n})).ok()?;
            let mut l = String::new();
            read.read_line(&mut l).ok()?;
            let v: Value = serde_json::from_str(&l).ok()?;
            vault::told(&normal, &n, v["proof"].as_str()?).filter(|t| t.as_str() == "next")?;
            let mut k = keeper();
            // Somebody else may have been faster.
            k.normal.as_ref()?;
            let _ = std::fs::remove_file(resting(&k.at));
            writeln!(line, "{}", json!({"will": vault::tell(&normal, &n, &k.will(&[]))})).ok()?;
            k.give_up();
            Some(())
        }
        _ => None,
    }
}

/// Stays as long as programs run with a key from here, and the process that has the vault now does not let go.
fn elder(mut link: impl Read) -> ! {
    over();
    let _ = std::io::copy(&mut link, &mut std::io::sink());
    quit()
}
/// Ends if nothing is left to stay for.
fn over() {
    let nothing = {
        let k = keeper();
        k.moved && k.elders.is_empty() && HERE.load(Relaxed) == 0
    };
    if nothing {
        quit();
    }
}
fn quit() -> ! {
    let k = keeper();
    let _ = std::fs::remove_file(&k.ca);
    let _ = std::fs::remove_dir_all(k.ca.with_extension("curl"));
    if k.line.is_none() && !k.moved && k.normal.is_some() {
        let _ = std::fs::remove_file(resting(&k.at));
    }
    std::process::exit(0)
}

impl Keeper {
    /// What the next process has to know. Later versions read it too, so what stands here stays as it is.
    fn will(&self, rest: &[u8]) -> Text {
        let [normal, deep] = [&self.normal, &self.deep].map(|k| k.as_ref().map(vault::whole));
        Text::new(json!({"normal": normal.as_deref(), "deep": deep.as_deref(), "granted": self.granted, "rest": B64.encode(rest)}).to_string())
    }
    fn inherit(&mut self, will: &str) -> Vec<u8> {
        let v: Value = serde_json::from_str(will).unwrap_or_default();
        let key = |k: &str| v[k].as_str().and_then(vault::again);
        self.normal = self.normal.take().or_else(|| key("normal"));
        self.deep = self.deep.take().or_else(|| key("deep"));
        self.granted.extend(serde_json::from_value::<Vec<(String, String)>>(v["granted"].clone()).unwrap_or_default());
        B64.decode(v["rest"].as_str().unwrap_or_default()).unwrap_or_default()
    }
    /// The one before stays for its programs, as long as this one does not let go.
    fn after(&mut self, link: Both) {
        self.count += 1;
        let (n, mut read) = (self.count, link.clone());
        self.elders.insert(n, link);
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut read, &mut std::io::sink());
            keeper().elders.remove(&n);
            over();
        });
    }
    /// Another process has everything now.
    fn give_up(&mut self) {
        self.moved = true;
        (self.normal, self.deep, self.page) = (None, None, None);
        self.granted.clear();
        self.unlend();
        if let Some(to) = self.found.take().and_then(|h| h.to) {
            let _ = to.send(Word::Again);
        }
        let l: Vec<u64> = self.waits.keys().copied().collect();
        l.into_iter().for_each(|n| self.answer(n, Word::Again));
        self.line = None;
    }
    /// Says something to the process that an earlier window has left, if there is one.
    fn call(&self, what: &str) -> Option<(Value, BufReader<Both>)> {
        let s = Stream::connect(resting(&self.at)).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
        let mut s = BufReader::new(Both::new(s));
        writeln!(s.get_mut(), "{}", json!({"rests": what})).ok()?;
        let mut l = String::new();
        s.read_line(&mut l).ok()?;
        Some((serde_json::from_str(&l).unwrap_or_default(), s))
    }
    /// Whether the password is enough for both levels, because the phone has opened the deep one already.
    fn known(&self) -> bool {
        self.normal.is_none() && self.call("deep").is_some_and(|c| c.0["deep"] == true)
    }
    /// The user is here, so what an earlier window had opened is open again.
    fn wake(&mut self) -> Option<()> {
        let normal = self.normal.clone()?;
        let (v, mut s) = self.call("next")?;
        let n = v["n"].as_str()?;
        writeln!(s.get_mut(), "{}", json!({"proof": vault::tell(&normal, n, "next")})).ok()?;
        let mut l = String::new();
        s.read_line(&mut l).ok()?;
        let v: Value = serde_json::from_str(&l).ok()?;
        self.inherit(&*vault::told(&normal, n, v["will"].as_str()?)?);
        s.get_ref().set_read_timeout(None).ok()?;
        self.after(s.into_inner());
        Some(())
    }
    /// Certificates of processes that did not come to their end, such as when the computer was switched off.
    fn tidy(&self) {
        if Stream::connect(&self.at).is_ok() || self.call("deep").is_some() {
            return;
        }
        let Some((dir, name)) = self.at.parent().zip(self.at.file_stem().and_then(|n| n.to_str())) else { return };
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()) {
            let of = |n: &str| n.strip_prefix(name).is_some_and(|r| r.starts_with('.') && (r.ends_with(".ca.pem") || r.ends_with(".ca.curl")));
            if f.file_name().and_then(|n| n.to_str()).is_some_and(of) {
                let _ = if f.is_dir() { std::fs::remove_dir_all(f) } else { std::fs::remove_file(f) };
            }
        }
    }
}

// ── The window ──

impl Keeper {
    fn tell(&mut self, v: Value) {
        if let Some(l) = &mut self.line {
            let _ = writeln!(l, "{v}");
        }
    }
    fn say(&mut self, what: &str) {
        self.tell(json!({"say": what}));
    }
    fn kept(&mut self) {
        self.say("kept");
        self.state();
    }
    /// What the window shows. No secret is in it.
    fn state(&mut self) {
        let v = match Vault::load() {
            Ok(v) => v,
            Err(e) => return self.tell(json!({"code": CODE, "state": {"there": true, "broken": e}})),
        };
        let items: Vec<Value> = v.iter().flat_map(|v| &v.items).map(|i| json!({"id": i.id, "name": i.name, "kind": i.kind, "hosts": i.hosts, "public": i.public, "uses": i.uses})).collect();
        let lent = self.lend(v.as_ref()).unwrap_or_else(|e| {
            self.say(&e.to_string());
            Value::Null
        });
        let known = self.known();
        self.tell(json!({"code": CODE, "renews": cfg!(target_os = "linux"), "lent": lent, "state": {"there": v.is_some(), "phone": v.is_some_and(|v| v.has_deep()), "normal": self.normal.is_some(), "deep": self.deep.is_some(), "known": known, "items": items}}));
    }
    /// Brings what the window may use up to date, and returns what it has to know for that.
    fn lend(&mut self, v: Option<&Vault>) -> std::io::Result<Value> {
        let of: Vec<(String, Item)> = v.iter().flat_map(|v| &v.items).flat_map(|i| i.uses.iter().filter(|u| !u.contains(':')).map(|u| (u.clone(), i.clone()))).collect();
        if self.lent.as_ref().is_some_and(|l| l.of != of || !l.run.alive.load(Relaxed)) {
            self.unlend();
        }
        if let (None, Some(k), Some(v), false) = (&self.lent, self.deep.clone(), v, of.is_empty()) {
            let (mut keys, mut swaps) = (serde_json::Map::new(), vec![]);
            for (to, i) in &of {
                let Some(real) = v.value(&k, i) else { continue };
                let shown = broker::stand_in(&real);
                keys.insert(to.clone(), json!(shown));
                swaps.push(Swap { shown, real, hosts: i.hosts.clone() });
            }
            let (port, ca, runs) = self.broker()?;
            let word = vault::hex(&random::<16>());
            let run = Arc::new(Run { swaps, alive: AtomicBool::new(true), came: AtomicBool::new(false) });
            runs.lock().unwrap().insert(word.clone(), run.clone());
            let said = json!({"proxy": format!("http://vault:{word}@127.0.0.1:{port}"), "ca": ca, "keys": keys});
            self.lent = Some(Lent { of, word, run, said });
        }
        Ok(self.lent.as_ref().map_or(Value::Null, |l| l.said.clone()))
    }
    fn unlend(&mut self) {
        if let Some(l) = self.lent.take() {
            l.run.alive.store(false, Relaxed);
            if let Some((b, _)) = &self.broker {
                b.runs.lock().unwrap().remove(&l.word);
            }
        }
    }
    /// Where programs reach their servers from, and the certificates they need for that.
    fn broker(&mut self) -> std::io::Result<(u16, PathBuf, Running)> {
        if self.broker.is_none() {
            let roots = broker::trusted();
            let b = Broker::new(&roots)?;
            let all: String = roots.iter().map(|c| broker::pem(c)).chain([b.pem.clone()]).collect();
            let _ = std::fs::remove_file(&self.ca);
            os::private().open(&self.ca)?.write_all(all.as_bytes())?;
            self.broker = Some((b, self.ca.clone()));
        }
        let (b, ca) = self.broker.as_ref().expect("it was just made");
        Ok((b.port, ca.clone(), b.runs.clone()))
    }
    fn key(&self, deep: bool) -> Option<Key> {
        if deep { self.deep.clone() } else { self.normal.clone() }
    }
    /// The names and values in the vault, of the levels that are open.
    fn had(&self, v: &Vault) -> Vec<(String, Text)> {
        v.items.iter().filter_map(|i| Some((i.name.clone(), v.value(&self.key(i.kind.deep())?, i)?))).collect()
    }
    /// What was found, without the values.
    fn show_found(&mut self, show: bool) {
        let v = self.found.as_ref().map(|h| {
            let near = |p: &Path| p.strip_prefix(os::home()).map_or(p.display().to_string(), |r| Path::new("~").join(r).display().to_string());
            let f = Vault::load().ok().flatten();
            let had: Vec<(String, Text)> = f.iter().flat_map(|f| self.had(f)).collect();
            let l: Vec<Value> = h.l.iter().enumerate().map(|(n, f)| json!({"n": n, "name": f.name, "kind": f.kind, "hosts": f.hosts, "at": f.files.iter().map(|p| near(p)).collect::<Vec<_>>(), "on": f.on && f.kind.is_some(), "there": had.iter().any(|i| i.1 == f.value)})).collect();
            let files: Vec<Value> = h.files.iter().map(|p| json!({"at": near(p), "whole": find::is_export(p)})).collect();
            json!({"id": h.n, "items": l, "taken": h.taken, "count": h.kept.len(), "files": files, "seen": h.seen})
        });
        self.tell(json!({"found": v, "show": show}));
    }
    /// Forgets it. A program that still waits hears that nothing came of it.
    fn leave(&mut self) {
        if let Some(mut h) = self.found.take() {
            h.report();
            self.show_found(false);
        }
    }
    fn answer(&mut self, n: u64, w: Word) {
        if let Some(w0) = self.waits.remove(&n) {
            let _ = w0.to.send(w);
            self.tell(json!({"gone": n}));
        }
    }
    /// The session may use them from now on, and so may what asked for the same in the meantime.
    fn grant(&mut self, session: &str, items: &[Item]) {
        self.granted.extend(items.iter().map(|i| (session.to_string(), i.id.clone())));
        let has = |id: &Value| id.as_str().is_some_and(|id| self.granted.contains(&(session.into(), id.into())));
        let l: Vec<u64> = self.waits.iter().filter(|w| w.1.what["session"] == session && w.1.what["ids"].as_array().is_some_and(|l| l.iter().all(has))).map(|w| *w.0).collect();
        for n in l {
            self.answer(n, Word::Yes { stay: false, value: Text::default() });
        }
    }
    /// Something was opened, and those who waited for it go on.
    fn opened(&mut self, normal: Key, deep: Option<Key>) {
        self.normal = Some(normal);
        if deep.is_some() {
            self.deep = deep;
        }
        self.wake();
        // Whoever was only asked for the password goes on too, and asks for the phone if that is still needed.
        let l: Vec<u64> = self.waits.iter().filter(|w| w.1.open.is_some_and(|d| self.key(d).is_some() || w.1.what["deep"] == false)).map(|w| *w.0).collect();
        for n in l {
            self.answer(n, Word::Yes { stay: false, value: Text::default() });
        }
        self.state();
        if self.found.is_some() {
            self.show_found(false);
        }
    }
    /// Everything ends, also what runs with a key right now.
    fn lock(&mut self) {
        (self.normal, self.deep) = (None, None);
        self.granted.clear();
        self.leave();
        if let Some((b, _)) = &self.broker {
            for (_, r) in b.runs.lock().unwrap().drain() {
                r.alive.store(false, Relaxed);
            }
        }
        for e in self.elders.values() {
            let _ = e.shutdown(std::net::Shutdown::Both);
        }
        // Comes back once that one is gone.
        self.call("lock");
        self.state();
    }
    fn page(&mut self, connect: bool, words: Value) -> Result<(), String> {
        if self.page_port == 0 {
            let l = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
            self.page_port = l.local_addr().map_err(|e| e.to_string())?.port();
            std::thread::spawn(move || {
                for c in l.incoming().flatten() {
                    std::thread::spawn(move || page(c));
                }
            });
        }
        let ask = Vault::load()?.ok_or("There is no vault")?.devices().0;
        let path = vault::hex(&random::<16>());
        self.tell(json!({"open": format!("http://localhost:{}/{path}", self.page_port)}));
        self.page = Some(Page { path, word: vault::hex(&random::<16>()), connect, ask, words, got: false, done: None, since: Instant::now() });
        Ok(())
    }
}

/// Changes the file, as it is now: another window may have written into it.
fn change<T>(f: impl FnOnce(&mut Vault) -> T) -> Result<T, String> {
    let mut v = Vault::load()?.ok_or("There is no vault")?;
    let out = f(&mut v);
    v.save()?;
    Ok(out)
}

fn window(v: &Value) {
    let t = |k: &str| v[k].as_str().unwrap_or_default();
    let done = match t("do") {
        "new" => match Vault::load() {
            Ok(None) => {
                let (new, k) = Vault::new(t("password"));
                new.save().map(|_| keeper().opened(k, None))
            }
            Ok(_) => Ok(()),
            Err(e) => Err(e),
        },
        // From the settings, or from the card of a program.
        "open" => {
            let k = Vault::load().map(|f| f.and_then(|f| if t("code").is_empty() { f.open(t("password")).map(|n| (n, None)) } else { f.open_code(t("code")).map(|(n, d)| (n, Some(d))) }));
            k.map(|k| match k {
                Some((n, d)) => keeper().opened(n, d),
                None => keeper().say(if t("code").is_empty() { "wrong" } else { "wrong_code" }),
            })
        }
        "password" => {
            let k = keeper().normal.clone();
            k.map_or(Ok(()), |k| change(|f| f.set_password(&k, t("password"))).map(|_| keeper().say("kept")))
        }
        "phone" => keeper().page(v["connect"] == true, v["words"].clone()),
        // Another version of the window takes over. One that knows no vault would keep it open without a word, so it ends.
        "move" => {
            MOVES.store(true, Relaxed);
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(30));
                if MOVES.load(Relaxed) {
                    quit();
                }
            });
            Ok(())
        }
        // It is here, and knows nothing of what was asked.
        "state" => {
            MOVES.store(false, Relaxed);
            let mut k = keeper();
            k.state();
            k.show_found(false);
            let l: Vec<Value> = k.waits.values().map(|w| w.what.clone()).collect();
            l.into_iter().for_each(|w| k.tell(json!({"ask": w})));
            Ok(())
        }
        "lock" => {
            keeper().lock();
            Ok(())
        }
        "put" => serde_json::from_value(v["kind"].clone()).map_err(|e| e.to_string()).and_then(|kind| {
            let hosts = v["hosts"].as_array().into_iter().flatten().filter_map(|h| host(h.as_str()?)).collect();
            keep(t("name"), kind, hosts, t("value"))
        }),
        "hosts" => {
            let hosts: Vec<String> = v["hosts"].as_array().into_iter().flatten().filter_map(|h| host(h.as_str()?)).collect();
            bind(t("id"), hosts)
        }
        "use" => lend(t("for"), t("id")),
        "find" => {
            std::thread::spawn(|| search(&[], &Value::Null, None));
            Ok(())
        }
        "take" => take(v),
        "out" => out(v["n"].as_u64().unwrap_or(u64::MAX) as usize),
        "done" => done(),
        "clean" => clean(v["file"].as_u64().unwrap_or(0) as usize),
        "leave" => {
            keeper().leave();
            Ok(())
        }
        "drop" => change(|f| f.items.retain(|i| i.id != t("id"))).map(|_| keeper().state()),
        "answer" => {
            let n = v["n"].as_u64().unwrap_or(0);
            let w = if v["nobody"] == true { Word::Nobody } else if v["yes"] == true { Word::Yes { stay: v["stay"] == true, value: Text::new(t("value").into()) } } else { Word::No };
            keeper().answer(n, w);
            Ok(())
        }
        _ => Ok(()),
    };
    if let Err(e) = done {
        keeper().say(&e);
    }
}

/// Says which servers a key of an API may go to.
fn bind(id: &str, hosts: Vec<String>) -> Result<(), String> {
    let k = keeper().deep.clone();
    k.filter(|_| !hosts.is_empty()).map_or(Ok(()), |k| {
        change(|f| {
            let i = f.items.iter().find(|i| i.id == id && i.kind == Kind::Api)?.clone();
            let value = f.value(&k, &i)?;
            f.put(&k, &i.name, i.kind, hosts, i.public, &value);
            Some(())
        })
        .map(|_| keeper().kept())
    })
}

/// Says what Synagy Code or an agent may use a key for from now on. Only the window can say it, so it comes from the user.
fn lend(to: &str, id: &str) -> Result<(), String> {
    let k = keeper().deep.clone().ok_or("locked")?;
    let v = Vault::load()?.ok_or("There is no vault")?;
    if let Some(l) = v.items.iter().find(|i| i.id == id && i.hosts.is_empty()).and_then(|i| known::usual(&i.name)) {
        bind(id, l)?;
    }
    change(|f| f.lend(&k, to, id))?;
    keeper().state();
    Ok(())
}

/// Puts something into the vault. Its level has to be open.
fn keep(name: &str, kind: Kind, hosts: Vec<String>, value: &str) -> Result<(), String> {
    let Some(k) = keeper().key(kind.deep()) else { return Err("locked".into()) };
    if !vault::named(name, kind) || kind == Kind::Api && hosts.is_empty() {
        return Err("name".into());
    }
    let mut value = Text::new(value.trim_matches(['\r', '\n', ' ']).into());
    let mut public = String::new();
    if kind == Kind::Ssh {
        if value.is_empty() {
            value = ssh::fresh();
        }
        public = ssh::public(&value).map_err(|e| if e == ssh::Bad::Locked { "key_locked" } else { "key_unknown" })?;
    } else if value.is_empty() || kind == Kind::Api && (value.len() < 6 || !value.bytes().all(|b| (33..127).contains(&b))) {
        return Err("key_unknown".into());
    }
    change(|f| f.put(&k, name, kind, hosts, public, &value))?;
    keeper().kept();
    Ok(())
}

// ── What the user has in files ──

/// Looks for it, and shows it in the window. `guess` has servers that a program proposes.
fn search(places: &[PathBuf], guess: &Value, to: Option<Sender<Word>>) {
    let show = to.is_some();
    let n = {
        let mut k = keeper();
        k.leave();
        k.count += 1;
        k.tell(json!({"finding": true, "show": show}));
        k.count
    };
    let mut l = find::all(places);
    for f in l.iter_mut().filter(|f| f.kind.is_none()) {
        if let Some(h) = guess[&f.name].as_str().and_then(host) {
            f.hosts = vec![h];
        }
    }
    let mut k = keeper();
    // It may have been locked meanwhile, or somebody searches once more.
    if k.normal.is_none() || k.count != n && k.found.is_some() {
        to.map(|t| t.send(Word::No));
        return k.show_found(false);
    }
    k.found = Some(Hoard { n, l, took: vec![], kept: HashMap::new(), taken: false, files: vec![], seen: vec![], to });
    k.show_found(false);
}

/// A name that is still free. The folder says best which of two it is.
fn free(l: &[Item], f: &Found) -> String {
    let had = |n: &str| l.iter().any(|i| i.name == n);
    let dir = f.files.first().and_then(|p| p.parent()?.file_name()).map(|d| find::as_name(&d.to_string_lossy()));
    let more = dir.map(|d| format!("{}_{d}", f.name)).into_iter().chain((2..).map(|i| format!("{}_{i}", f.name)));
    std::iter::once(f.name.clone()).chain(more).find(|n| !had(n)).unwrap_or_default()
}

/// Puts what the user chose into the vault.
fn take(v: &Value) -> Result<(), String> {
    let mut k = keeper();
    let keys = [k.key(false), k.key(true)];
    let Some(h) = k.found.as_mut().filter(|h| !h.taken) else { return Ok(()) };
    let mut l = vec![];
    for i in v["items"].as_array().into_iter().flatten() {
        let n = i["n"].as_u64().unwrap_or(u64::MAX) as usize;
        let Some(f) = h.l.get(n) else { continue };
        let kind = if f.kind == Some(Kind::Ssh) { Kind::Ssh } else { serde_json::from_value(i["kind"].clone()).ok().filter(|k| *k != Kind::Ssh).ok_or("name")? };
        let hosts: Vec<String> = i["hosts"].as_array().into_iter().flatten().filter_map(|h| host(h.as_str()?)).filter(|_| kind == Kind::Api).collect();
        // Without a server it goes nowhere, until the user says which one it is for.
        let bad = i["hosts"].as_array().is_some_and(|l| l.len() > hosts.len());
        if !vault::named(&f.name, kind) || kind == Kind::Api && (bad || !f.value.bytes().all(|b| (33..127).contains(&b))) {
            return Err("name".into());
        }
        let key = keys[kind.deep() as usize].as_ref().ok_or("locked")?;
        let public = if kind == Kind::Ssh { ssh::public(&f.value).map_err(|_| "key_unknown")? } else { String::new() };
        l.push((n, f, kind, hosts, public, key));
    }
    let names = change(|v| {
        l.iter()
            .map(|(n, f, kind, hosts, public, key)| {
                let same = v.items.iter().find(|i| i.kind == *kind && v.value(key, i).is_some_and(|t| t == f.value)).map(|i| i.name.clone());
                let name = same.unwrap_or_else(|| {
                    let name = free(&v.items, f);
                    v.put(key, &name, *kind, hosts.clone(), public.clone(), &f.value);
                    name
                });
                (*n, name)
            })
            .collect::<Vec<_>>()
    })?;
    let v = Vault::load()?.ok_or("There is no vault")?;
    for (n, name) in names {
        let bare = v.items.iter().any(|i| i.name == name && i.kind == Kind::Api && i.hosts.is_empty());
        h.took.retain(|t| t.0 != n);
        h.took.push((n, name, bare));
    }
    // Nothing is left to choose.
    let had = k.had(&v);
    let h = k.found.as_mut().expect("it was there");
    if h.l.iter().all(|f| had.iter().any(|i| i.1 == f.value)) {
        h.report();
    }
    k.kept();
    k.show_found(false);
    Ok(())
}

/// Takes one of them out of the vault again.
fn out(n: usize) -> Result<(), String> {
    let mut k = keeper();
    let v = Vault::load()?.ok_or("There is no vault")?;
    let had = k.had(&v);
    let Some(h) = k.found.as_mut().filter(|h| !h.taken) else { return Ok(()) };
    let Some(f) = h.l.get(n) else { return Ok(()) };
    let names: Vec<&String> = had.iter().filter(|i| i.1 == f.value).map(|i| &i.0).collect();
    if names.is_empty() {
        return Err("locked".into());
    }
    change(|v| v.items.retain(|i| !names.contains(&&i.name)))?;
    h.took.retain(|t| !names.contains(&&t.1));
    k.state();
    k.show_found(false);
    Ok(())
}

/// The user has chosen. Now it is about the old files, and about what others have seen.
fn done() -> Result<(), String> {
    let mut k = keeper();
    let v = Vault::load()?.ok_or("There is no vault")?;
    // Those that were in the vault before count too: their files can go as well.
    let had = k.had(&v);
    let Some(h) = k.found.as_mut().filter(|h| !h.taken) else { return Ok(()) };
    h.kept = h.l.iter().enumerate().filter_map(|(n, f)| Some((n, had.iter().find(|i| i.1 == f.value)?.0.clone()))).collect();
    h.files = h.l.iter().enumerate().filter(|(n, f)| h.kept.contains_key(n) && f.kind != Some(Kind::Ssh)).flat_map(|(_, f)| f.files.clone()).collect();
    h.files.sort();
    h.files.dedup();
    h.taken = true;
    h.report();
    let (id, l) = (h.n, h.took.iter().filter_map(|t| Some((t.1.clone(), h.l.get(t.0)?.value.clone()))).collect::<Vec<_>>());
    k.show_found(false);
    drop(k);
    std::thread::spawn(move || {
        let seen = find::seen(&l);
        let mut k = keeper();
        if let Some(h) = k.found.as_mut().filter(|h| h.n == id && !seen.is_empty()) {
            h.seen = seen;
            k.show_found(false);
        }
    });
    Ok(())
}

/// Takes what is in the vault out of an old file. What cannot be read from the vault this very moment stays where it is.
fn clean(n: usize) -> Result<(), String> {
    let mut k = keeper();
    let keys = [k.key(false), k.key(true)];
    let Some((p, h)) = k.found.as_ref().and_then(|h| Some((h.files.get(n)?.clone(), h))) else { return Ok(()) };
    let v = Vault::load()?.ok_or("There is no vault")?;
    let sure = |n: &usize, name: &String| {
        let i = v.items.iter().find(|i| i.name == *name)?;
        v.value(keys[i.kind.deep() as usize].as_ref()?, i).filter(|t| *t == h.l[*n].value)
    };
    let all: Vec<_> = h.kept.iter().filter(|(n, _)| h.l[**n].files.contains(&p)).collect();
    let kept: Vec<(Text, String)> = all.iter().filter_map(|(n, name)| Some((sure(n, name)?, name.to_string()))).collect();
    if kept.is_empty() || kept.len() < all.len() {
        return Err("locked".into());
    }
    let whole = find::clean(&p, &kept).map_err(|e| format!("{}: {e}", p.display()))?;
    if let Some(h) = k.found.as_mut().filter(|_| whole) {
        h.files.remove(n);
    }
    k.show_found(false);
    if !whole {
        k.say("left");
    }
    Ok(())
}

// ── Programs ──

/// Somebody at the other end of the socket, and what comes from there or from the window.
struct Caller {
    line: Both,
    to: Sender<Word>,
    from: Receiver<Word>,
    v: Value,
}
impl Drop for Caller {
    /// Whoever waits for another word hears that none comes.
    fn drop(&mut self) {
        let _ = self.line.shutdown(std::net::Shutdown::Both);
    }
}
impl Caller {
    fn text(&self, k: &str) -> String {
        self.v[k].as_str().unwrap_or_default().into()
    }
    fn reply(&mut self, v: Value) {
        let _ = writeln!(self.line, "{v}");
    }
    /// Asks the user, on a card in the session of the program.
    fn ask(&mut self, open: Option<bool>, mut what: Value) -> Word {
        let n = {
            let mut k = keeper();
            if k.line.is_none() {
                return if k.moved { Word::Again } else { Word::Nobody };
            }
            k.count += 1;
            let n = k.count;
            (what["n"], what["session"], what["line"]) = (json!(n), self.v["session"].clone(), self.v["line"].clone());
            k.tell(json!({"ask": what}));
            k.waits.insert(n, Wait { to: self.to.clone(), open, what });
            n
        };
        let w = self.from.recv().unwrap_or(Word::Gone);
        if matches!(w, Word::Gone | Word::Over) {
            let mut k = keeper();
            k.waits.remove(&n);
            k.tell(json!({"gone": n}));
        }
        w
    }
    /// The answer if it was no yes.
    fn refused(&mut self, w: Word) {
        match w {
            Word::Nobody => self.reply(json!({"nobody": "other"})),
            Word::Again => self.reply(json!({"again": true})),
            Word::No => self.reply(json!({"no": true})),
            _ => {}
        }
    }
    /// Has a level opened if it is not. Returns its key.
    fn key(&mut self, deep: bool) -> Option<Key> {
        loop {
            if let Some(k) = keeper().key(deep) {
                return Some(k);
            }
            let known = deep && keeper().known();
            match self.ask(Some(deep), json!({"what": "open", "deep": deep && !known})) {
                Word::Yes { .. } => {}
                w => {
                    self.refused(w);
                    return None;
                }
            }
        }
    }
    /// Whether the user lets this session use them, now or since before.
    fn allowed(&mut self, what: &str, items: &[Item]) -> bool {
        let s = self.text("session");
        let open: Vec<&Item> = items.iter().filter(|i| !keeper().granted.contains(&(s.clone(), i.id.clone()))).collect();
        if open.is_empty() {
            return true;
        }
        let hosts: Vec<&String> = open.iter().flat_map(|i| &i.hosts).collect();
        let names: Vec<&String> = open.iter().map(|i| &i.name).collect();
        let ids: Vec<&String> = open.iter().map(|i| &i.id).collect();
        let real = open.iter().any(|i| i.kind == Kind::Password);
        let deep = open.iter().any(|i| i.kind.deep());
        match self.ask(None, json!({"what": what, "names": names, "ids": ids, "hosts": hosts, "real": real, "deep": deep})) {
            Word::Yes { stay, .. } => {
                if stay {
                    keeper().grant(&s, items);
                }
                true
            }
            w => {
                self.refused(w);
                false
            }
        }
    }
    fn error(&mut self, t: String) {
        self.reply(json!({"error": t}));
    }
}

/// Somebody is at the socket. Returns the line if it was the next process, and has everything now.
fn comes(line: Stream) -> Option<Both> {
    let mut line = Both::new(line);
    let mut read = BufReader::new(line.clone().take(2_000_000));
    let mut t = String::new();
    read.read_line(&mut t).ok()?;
    let v: Value = serde_json::from_str(&t).ok()?;
    if v["rests"].is_string() {
        return heir(&v, &mut line, &mut read).map(|_| line);
    }
    if keeper().moved {
        let _ = writeln!(line, "{}", json!({"again": true}));
        return None;
    }
    program(line, read, v);
    None
}

fn program(line: Both, mut read: impl BufRead + Send + 'static, v: Value) {
    let mut t = String::new();
    let (to, from) = channel();
    let tell = to.clone();
    std::thread::spawn(move || {
        while read.read_line(&mut t).is_ok_and(|n| n > 0) {
            let _ = tell.send(Word::Over);
        }
        let _ = tell.send(Word::Gone);
    });
    let mut c = Caller { line, to, from, v };
    let f = match Vault::load() {
        Ok(Some(f)) => f,
        Ok(None) => return c.error("There is no vault yet. The user makes one in the settings of Synagy Code, under Vault".into()),
        Err(e) => return c.error(e),
    };
    if c.v["run"].is_array() {
        start_run(&mut c, &f);
    } else if c.v["sign"].is_string() {
        let public = c.text("sign");
        let Some(i) = f.items.iter().find(|i| i.kind == Kind::Ssh && i.public.split(' ').nth(1) == Some(&public)).cloned() else { return c.error("There is no such key".into()) };
        let Some(k) = c.key(false).filter(|_| c.allowed("sign", std::slice::from_ref(&i))) else { return };
        let data = B64.decode(c.text("data")).unwrap_or_default();
        let s = f.value(&k, &i).and_then(|t| ssh::sign(&t, &data, c.v["flags"].as_u64().unwrap_or(0) as u32));
        c.reply(s.map_or(json!({"error": "It cannot sign this"}), |s| json!({"signed": B64.encode(s)})));
    } else if c.v["add"].is_string() {
        add(&mut c, &f);
    } else if c.v["import"].is_array() {
        import(&mut c);
    } else {
        let k = keeper();
        let l: Vec<Value> = f.items.iter().map(|i| json!({"name": i.name, "kind": i.kind, "hosts": i.hosts, "open": k.key(i.kind.deep()).is_some()})).collect();
        drop(k);
        c.reply(json!({"items": l}));
    }
}

fn start_run(c: &mut Caller, f: &Vault) {
    let (mut items, mut vars) = (vec![], vec![]);
    for n in c.v["run"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let (var, n) = n.split_once('=').unwrap_or((n, n));
        if !secret::valid(var) {
            return c.error(format!("{var:?} cannot be the name of a variable"));
        }
        let Some(i) = f.items.iter().find(|i| i.name == n) else { return c.error(format!("{n} is not in the vault. `scode vault` says what is, and `scode vault add {n}` asks the user for it")) };
        if i.kind == Kind::Ssh {
            return c.error(format!("{n} is a key for SSH. Sessions use those by themselves, so run ssh or git as usual"));
        }
        let to = c.v["server"][n].as_str().and_then(host);
        if i.kind == Kind::Api && i.hosts.is_empty() && to.is_none() {
            return c.error(format!("{n} has no server yet. Find out in the code where it goes, and name it this once: scode vault run --server {n}=<NAME> {n} -- <COMMAND>. The user confirms it"));
        }
        if to.is_some_and(|h| !i.hosts.is_empty() && !i.hosts.contains(&h)) {
            return c.error(format!("{n} is for {}. If it shall be for another server, the user changes that in the settings of Synagy Code, under Vault", i.hosts.join(", ")));
        }
        items.push(i.clone());
        vars.push(var.to_string());
    }
    // The deep level opens the normal one too, so nobody has to open both.
    let mut levels: Vec<bool> = items.iter().map(|i| i.kind.deep()).collect();
    levels.sort_by_key(|d| !d);
    for d in levels {
        if c.key(d).is_none() {
            return;
        }
    }
    // Whoever says which server one is for allows this command too.
    let mut bound: Vec<String> = vec![];
    for i in items.iter().filter(|i| i.kind == Kind::Api && i.hosts.is_empty()) {
        if bound.contains(&i.id) {
            continue;
        }
        let to = c.v["server"][&i.name].as_str().and_then(host).unwrap_or_default();
        match c.ask(None, json!({"what": "server", "names": [i.name], "hosts": [to]})) {
            Word::Yes { .. } => {}
            w => return c.refused(w),
        }
        if let Err(e) = bind(&i.id, vec![to]) {
            return c.error(e);
        }
        keeper().grant(&c.text("session"), std::slice::from_ref(i));
        bound.push(i.id.clone());
    }
    // The file is another one now.
    let new = Vault::load().ok().flatten();
    let f = new.as_ref().unwrap_or(f);
    for i in &mut items {
        f.items.iter().find(|n| n.id == i.id).inspect(|n| *i = (*n).clone());
    }
    let rest: Vec<Item> = items.iter().filter(|i| !bound.contains(&i.id)).cloned().collect();
    if !c.allowed("use", &rest) {
        return;
    }
    let (mut env, mut swaps) = (serde_json::Map::new(), vec![]);
    for (i, var) in items.iter().zip(vars) {
        // The answer may have taken a while, and the vault can be locked by now.
        let Some(real) = c.key(i.kind.deep()).and_then(|k| f.value(&k, i)) else { return c.error(format!("{} cannot be read. The file of the vault was changed", i.name)) };
        if i.kind == Kind::Password {
            env.insert(var, json!(*real));
            continue;
        }
        let shown = broker::stand_in(&real);
        env.insert(var, json!(shown));
        swaps.push(Swap { shown, real, hosts: i.hosts.clone() });
    }
    if swaps.is_empty() {
        return c.reply(json!({"env": env}));
    }
    let word = vault::hex(&random::<16>());
    let run = Arc::new(Run { swaps, alive: AtomicBool::new(true), came: AtomicBool::new(false) });
    let made = keeper().broker();
    let (port, ca, runs) = match made {
        Ok(b) => b,
        Err(e) => return c.error(e.to_string()),
    };
    runs.lock().unwrap().insert(word.clone(), run.clone());
    c.reply(json!({"env": env, "proxy": format!("http://vault:{word}@127.0.0.1:{port}"), "ca": ca}));
    // As long as the program runs.
    let _ = c.from.recv();
    runs.lock().unwrap().remove(&word);
    run.alive.store(false, Relaxed);
    c.reply(json!({"came": run.came.load(Relaxed)}));
}

type Running = Arc<Mutex<HashMap<String, Arc<Run>>>>;

fn add(c: &mut Caller, f: &Vault) {
    let name = c.text("add");
    // Whoever only reads the name on the card shall not send a key to somewhere else.
    let old = f.items.iter().find(|i| i.name == name && i.kind != Kind::Ssh);
    if old.is_some_and(|i| i.kind == Kind::Api && i.hosts.is_empty()) {
        return c.error(format!("{name} is in the vault already, only without a server. Name it with the first use: scode vault run --server {name}=<NAME> {name} -- <COMMAND>"));
    }
    let known = old.map_or_else(|| usual(&name), |i| Some(i.hosts.clone()));
    let hosts = match (host(&c.text("host")), known) {
        (Some(h), Some(k)) if !k.contains(&h) => {
            let to = if k.is_empty() { "a password".into() } else { format!("for {}", k.join(", ")) };
            return c.error(format!("{name} is {to}. If it shall be for {h}, the user changes that in the settings of Synagy Code, under Vault"));
        }
        (_, Some(k)) => k,
        (h, None) => h.into_iter().collect(),
    };
    // Without a server it can only be a password, and the program has it for real.
    let kind = if hosts.is_empty() { Kind::Password } else { Kind::Api };
    if !vault::named(&name, kind) {
        return c.error(format!("{name:?} cannot be the name of a key. It has only letters, digits and _"));
    }
    if kind.deep() && !f.has_deep() {
        return c.error("Keys of an API need the deep level. The user connects a phone or a security key for it in the settings of Synagy Code, under Vault".into());
    }
    if c.key(kind.deep()).is_none() {
        return;
    }
    let about = c.v["about"].clone();
    match c.ask(None, json!({"what": "value", "names": [name], "hosts": hosts, "real": kind == Kind::Password, "about": about})) {
        Word::Yes { value, .. } => match keep(&name, kind, hosts, &value) {
            Ok(()) => c.reply(json!({"saved": true})),
            Err(e) => {
                keeper().say(&e);
                c.error("What the user typed cannot be such a key".into());
            }
        },
        w => c.refused(w),
    }
}

/// The user looks at what was found, and takes over what they like. The program hears the names of that.
fn import(c: &mut Caller) {
    let places: Vec<PathBuf> = c.v["import"].as_array().into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).collect();
    if c.key(false).is_none() {
        return;
    }
    match c.ask(None, json!({"what": "import", "about": c.v["import"]})) {
        Word::Yes { .. } => {}
        w => return c.refused(w),
    }
    search(&places, &c.v["guess"], Some(c.to.clone()));
    match c.from.recv() {
        Ok(Word::Took(names, open, bare)) => c.reply(json!({"names": names, "open": open, "bare": bare})),
        Ok(w) => c.refused(w),
        Err(_) => {}
    }
}

// ── The page for the phone ──

fn page(c: TcpStream) -> Option<()> {
    c.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    let mut read = BufReader::new((&c).take(64 * 1024));
    let (mut first, mut l) = (String::new(), String::new());
    read.read_line(&mut first).ok()?;
    let (mut host, mut len) = (String::new(), 0);
    while read.read_line(&mut l).ok()? > 2 {
        match l.split_once(':').map(|(k, v)| (k.to_lowercase(), v.trim())) {
            Some((k, v)) if k == "host" => host = v.into(),
            Some((k, v)) if k == "content-length" => len = v.parse().ok()?,
            _ => {}
        }
        l.clear();
    }
    let mut body = Text::default();
    read.take(len).read_to_string(&mut body).ok()?;
    let mut parts = first.split(' ');
    let (method, path) = (parts.next()?, parts.next()?.trim_start_matches('/'));
    let mut k = keeper();
    let right = host == format!("localhost:{}", k.page_port) && k.page.as_ref().is_some_and(|p| p.path == path && (p.done.is_some() || p.since.elapsed() < Duration::from_secs(600)));
    let nonce = vault::hex(&random::<16>());
    let (kind, out) = match method {
        _ if !right => ("text/plain", "Synagy Vault\n".to_string()),
        "GET" => ("text/html; charset=utf-8", k.show_page(&nonce)),
        "POST" => ("application/json", k.phone(&serde_json::from_str(&body).unwrap_or_default()).to_string()),
        _ => return None,
    };
    drop(k);
    write!(&c, "HTTP/1.1 {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; style-src 'nonce-{nonce}'; script-src 'nonce-{nonce}'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'\r\nConnection: close\r\n\r\n{out}", if right { "200 OK" } else { "404 Not Found" }, out.len()).ok()
}
impl Keeper {
    fn show_page(&mut self, nonce: &str) -> String {
        let Some(p) = self.page.as_mut() else { return String::new() };
        let mut d = p.words.clone();
        if std::mem::replace(&mut p.got, true) {
            // Other programs can see its address. If one of them was faster than the browser of the user, whatever it did
            // counts for nothing.
            let bad = p.done.take();
            self.page = None;
            if let Some(b) = bad {
                if !change(|f| f.go_back(&b)).unwrap_or(false) {
                    self.deep = None;
                }
            }
            self.say("twice");
            self.state();
            return format!("<!doctype html><meta charset=utf-8><title>Synagy Vault</title><p>{}", d["twice"].as_str().unwrap_or_default().replace('<', "&lt;"));
        }
        let ids = Vault::load().ok().flatten().map(|v| v.devices().1).unwrap_or_default();
        (d["ask"], d["ids"], d["word"], d["connect"]) = (json!(p.ask), json!(ids), json!(p.word), json!(p.connect));
        include_str!("../assets/vault.html").replace("{{NONCE}}", nonce).replace("{{DATA}}", &d.to_string().replace('<', "\\u003c"))
    }
    /// The phone has answered with its key.
    fn phone(&mut self, v: &Value) -> Value {
        let no = json!({"no": true});
        let Some(p) = self.page.as_mut().filter(|p| p.got && p.done.is_none() && v["word"] == p.word.as_str()) else { return no };
        let (Some(id), Some(key)) = (v["id"].as_str().filter(|i| i.len() < 2000), v["key"].as_str().and_then(|k| B64.decode(k).ok()).map(zeroize::Zeroizing::new).filter(|k| k.len() == 32)) else { return no };
        if !p.connect {
            let Some((n, d)) = Vault::load().ok().flatten().and_then(|f| f.open_deep(id, &key)) else { return no };
            self.page = None;
            self.opened(n, Some(d));
            return json!({"ok": true});
        }
        let Some(normal) = self.normal.clone() else { return no };
        let (ask, deep) = (p.ask.clone(), self.deep.clone());
        let Ok((before, Some((d, code)))) = change(|f| (f.before(), f.connect(&normal, deep.as_ref(), &ask, id, &key))) else { return no };
        if let Some(p) = self.page.as_mut() {
            p.done = Some(before);
        }
        self.opened(normal, Some(d));
        json!({"code": *code})
    }
}

// ── The commands ──

/// Asks the vault of the window that shows this session.
fn call(v: &Value) -> Option<(Value, Stream)> {
    // While another process takes it over, it says to come again.
    for _ in 0..100 {
        match reach(v) {
            Some((a, _)) if a["again"] == true => std::thread::sleep(Duration::from_millis(50)),
            a => return a,
        }
    }
    None
}
fn reach(v: &Value) -> Option<(Value, Stream)> {
    let files = server::socket(None).parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|f| f.path());
    for at in files.filter(|p| p.extension().is_some_and(|e| e == "vault")) {
        let Ok(mut s) = Stream::connect(&at) else { continue };
        let mut line = String::new();
        if writeln!(s, "{v}").is_err() || s.try_clone().and_then(|c| BufReader::new(c).read_line(&mut line)).is_err() {
            continue;
        }
        let v: Value = serde_json::from_str(&line).unwrap_or_default();
        if v["nobody"].is_null() {
            return Some((v, s));
        }
    }
    None
}
pub fn ask(v: &Value) -> Value {
    call(v).map(|c| c.0).unwrap_or_default()
}

fn print(t: &str) {
    let _ = writeln!(std::io::stdout(), "{}", os::named(t));
}
fn end(n: i32, t: &str) -> i32 {
    eprintln!("scode: {}", os::named(t));
    n
}

const SERVER: &str = "--server needs a key and its server, such as SHOP_API_KEY=api.example.com";
/// What stands after `--server`.
fn its_server(t: Option<&String>) -> Option<(String, Value)> {
    let (k, h) = t?.split_once('=')?;
    Some((k.into(), json!(host(h)?)))
}

/// `scode vault`. Returns what the program ends with.
pub fn command(args: &[String]) -> i32 {
    let session = std::env::var("SYNAGY_CODE_SESSION").unwrap_or_default();
    let nobody = "No window of Synagy Code shows this session, so nobody can open the vault";
    match args.first().map(String::as_str) {
        None | Some("list") => {
            let l = match Vault::load() {
                Ok(v) => v.map(|v| v.items).unwrap_or_default(),
                Err(e) => return end(1, &e),
            };
            for i in &l {
                let what = match i.kind {
                    Kind::Api if i.hosts.is_empty() => format!("no server yet, so the first time: scode vault run --server {0}=<NAME> {0} -- <COMMAND>", i.name),
                    Kind::Api => format!("for {}", i.hosts.join(", ")),
                    Kind::Ssh => "for SSH, used by itself".into(),
                    Kind::Password => "a password".into(),
                };
                print(&format!("{}  ({what})", i.name));
            }
            if l.is_empty() {
                print("The vault is empty");
            }
            0
        }
        Some("run") => {
            let Some(cut) = args.iter().position(|a| a == "--").filter(|c| *c > 1 && args.len() > c + 1) else { return end(2, HELP) };
            let (mut keys, mut server, line) = (vec![], serde_json::Map::new(), &args[cut + 1..]);
            let mut it = args[1..cut].iter();
            while let Some(a) = it.next() {
                if a == "--server" {
                    let Some((k, h)) = its_server(it.next()) else { return end(2, SERVER) };
                    server.insert(k, h);
                } else {
                    keys.push(a);
                }
            }
            if keys.is_empty() {
                return end(2, HELP);
            }
            let Some((v, s)) = call(&json!({"session": session, "run": keys, "server": server, "line": line.join(" ")})) else { return end(3, nobody) };
            if let Some(e) = v["error"].as_str() {
                return end(1, e);
            }
            let Some(env) = v["env"].as_object() else { return end(1, if v["no"] == true { "The user does not allow it" } else { "The vault was closed" }) };
            with(line, env, &v, s)
        }
        Some("add") => {
            let (mut name, mut server, mut about) = (None, String::new(), vec![]);
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--server" => server = it.next().cloned().unwrap_or_default(),
                    "--about" => about.extend(it.next().cloned()),
                    a if !a.starts_with('-') && name.is_none() => name = Some(a),
                    _ => return end(2, HELP),
                }
            }
            let Some(name) = name else { return end(2, HELP) };
            if !server.is_empty() && host(&server).is_none() {
                return end(2, &format!("{server:?} is no name of a server. It is one such as api.example.com, without a star"));
            }
            match call(&json!({"session": session, "add": name, "host": server, "about": about, "line": ""})).map(|c| c.0) {
                None => end(3, nobody),
                Some(v) if v["saved"] == true => {
                    print(&format!("{name} is in the vault now. Use it with: scode vault run {name} -- <COMMAND>"));
                    0
                }
                Some(v) => end(1, v["error"].as_str().unwrap_or("The user does not want to give it")),
            }
        }
        Some("import") => {
            let (mut places, mut guess) = (vec![], serde_json::Map::new());
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                if a == "--server" {
                    let Some((k, h)) = its_server(it.next()) else { return end(2, SERVER) };
                    guess.insert(k, h);
                } else if a.starts_with('-') {
                    return end(2, HELP);
                } else {
                    let Ok(p) = std::path::absolute(a).and_then(|p| std::fs::metadata(&p).map(|_| p)) else { return end(2, &format!("There is no {a}")) };
                    places.push(p);
                }
            }
            let Some((v, _)) = call(&json!({"session": session, "import": places, "guess": guess, "line": ""})) else { return end(3, nobody) };
            let all = |k: &str| v[k].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
            if !v["names"].is_array() {
                return end(1, v["error"].as_str().unwrap_or("The user took nothing over"));
            }
            print(&format!("In the vault now: {}", Some(all("names")).filter(|n| !n.is_empty()).unwrap_or("nothing new".into())));
            print("Use one with: scode vault run <KEY> -- <COMMAND>");
            if !all("bare").is_empty() {
                print(&format!("These have no server yet: {}\nFind out in the code where each one goes, and name it with the first use: scode vault run --server <KEY>=<NAME> <KEY> -- <COMMAND>. The user confirms it.", all("bare")));
            }
            if !all("open").is_empty() {
                print(&format!("Nobody knows the server of: {}\nFind out in the code where each one goes, and call this again with --server <KEY>=<NAME> for each. The user confirms it.", all("open")));
            }
            0
        }
        Some("-h" | "--help") => {
            print(HELP);
            0
        }
        _ => end(2, HELP),
    }
}

/// A folder with settings for the curl of Windows, which looks at none of the variables. Those of the user still count.
fn curl(ca: &Path) -> Option<PathBuf> {
    let own = ["CURL_HOME", "HOME", "USERPROFILE", "APPDATA"].iter().filter_map(std::env::var_os).flat_map(|d| [".curlrc", "_curlrc"].map(|f| Path::new(&d).join(f))).find(|f| f.is_file());
    let mut t = String::new();
    for (k, f) in own.iter().map(|f| ("config", f.as_path())).chain([("cacert", ca)]) {
        t += &format!("{k} = \"{}\"\n", f.to_str()?.replace('\\', "/"));
    }
    let dir = ca.with_extension("curl");
    let _ = std::fs::create_dir(&dir);
    std::fs::write(dir.join(".curlrc"), t + "ssl-revoke-best-effort\n").ok()?;
    Some(dir)
}

/// Runs a command with what the vault gave for it, and stays as long as it runs.
fn with(line: &[String], env: &serde_json::Map<String, Value>, v: &Value, mut s: Stream) -> i32 {
    let mut c = os::along(&line[0]);
    c.args(&line[1..]);
    for (k, v) in env {
        c.env(k, v.as_str().unwrap_or_default());
    }
    if let (Some(proxy), Some(ca)) = (v["proxy"].as_str(), v["ca"].as_str()) {
        for k in ["HTTPS_PROXY", "https_proxy"] {
            c.env(k, proxy);
        }
        // Each of them looks somewhere else for the certificates it trusts.
        for k in ["SSL_CERT_FILE", "CURL_CA_BUNDLE", "REQUESTS_CA_BUNDLE", "NODE_EXTRA_CA_CERTS", "GIT_SSL_CAINFO", "AWS_CA_BUNDLE", "DENO_CERT", "CARGO_HTTP_CAINFO"] {
            c.env(k, ca);
        }
        c.env("NODE_USE_ENV_PROXY", "1");
        // git would keep the word for this way among the passwords of the user.
        let mut git = vec![(format!("credential.http://{}.helper", proxy.rsplit('@').next().unwrap_or_default()), "")];
        if cfg!(windows) {
            // What takes the certificates of Windows has to be told twice, and nobody can ask whether ours still holds.
            git.extend([("http.schannelUseSSLCAInfo".into(), "true"), ("http.schannelCheckRevoke".into(), "best-effort")]);
            if let Some(dir) = curl(Path::new(ca)) {
                c.env("CURL_HOME", dir);
            }
        }
        let n = std::env::var("GIT_CONFIG_COUNT").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        for (i, (k, v)) in git.iter().enumerate() {
            c.env(format!("GIT_CONFIG_KEY_{}", n + i), k).env(format!("GIT_CONFIG_VALUE_{}", n + i), v);
        }
        c.env("GIT_CONFIG_COUNT", (n + git.len()).to_string());
    }
    let code = match os::stay_with(c) {
        Ok(n) => n,
        Err(e) => return end(127, &format!("{}: {e}", line[0])),
    };
    let mut t = String::new();
    let _ = writeln!(s, "over").and_then(|_| BufReader::new(s).read_line(&mut t));
    if code != 0 && serde_json::from_str::<Value>(&t).is_ok_and(|v| v["came"] == false) {
        eprintln!("scode: This never went to a server through the vault, so it only had the stand-in. Some programs do not look at HTTPS_PROXY");
    }
    code
}
