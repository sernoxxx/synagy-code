//! The way to the server that the agents live in: asking it things, following what changes, and live terminals.

use crate::os::{self, Both, Stream};
use crate::parts::Place;
use crate::server;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Idle,
    Working,
    Blocked,
    Done,
    #[default]
    #[serde(other)]
    Unknown,
}

/// A session as the server knows it.
#[derive(Clone, Debug, Deserialize, Serialize, Default, PartialEq)]
#[serde(default)]
pub struct Pane {
    pub id: String,
    /// The folder it stands in now.
    pub cwd: String,
    /// What the program in it calls itself.
    pub title: String,
    pub agent: Option<String>,
    /// The name of an agent of the user's own.
    pub own: Option<String>,
    pub status: Status,
}

/// What a new session starts with.
pub enum Start {
    Shell,
    /// The program of a known agent.
    Kind(&'static str),
    /// The same, with a key from the vault: its variable, or which key goes into it.
    Keyed(&'static str, String),
    Own { name: String, command: String },
}

pub enum Msg {
    Panes(Vec<Pane>),
    Offline(String),
    /// Text of a small session, with colours.
    Text(String, String),
    /// A frame of a live terminal: session, generation, size, bytes.
    Frame(String, u64, usize, usize, Vec<u8>),
    /// Where a live terminal stands in what it keeps. Comes before its frame.
    Place(String, u64, Place),
    Ended(String, u64),
    /// A program asks the user something, and it is gone or has its answer.
    Request(Box<crate::request::Request>),
    RequestGone(u64),
    /// The vault has something to say.
    Vault(Value),
    /// Everything that agents have running, by session.
    Runs(Vec<(String, Vec<crate::runs::Run>)>),
    /// The model and effort of a session.
    Used(String, crate::models::Used),
    /// Something was picked in a session of Claude Code, to be remembered for new ones.
    Picked(String, crate::last::Last),
    /// How full the memory of a session is, if its agent tells.
    Full(String, Option<crate::context::Full>),
    /// The agent of a session has begun another conversation, or gone back to one.
    Anew(String),
    /// A change of the model is over, whether it worked or not.
    Settled(String),
    /// An agent said which models it has.
    Models,
    Limits(crate::limits::Source, Result<Vec<crate::limits::Limit>, crate::limits::Problem>),
    Picture(PathBuf, u32, u32, Vec<u8>),
    NoPicture(PathBuf),
    /// About the pictures behind the sessions.
    Wall(crate::walls::News),
    Attach(PathBuf),
    /// A picture that was being made: its number, and the file or what went wrong.
    Made(u64, Result<PathBuf, String>),
    /// What was said: its number, and the text or what went wrong.
    /// Live partial transcript of a local voice recording while still listening.
    HeardPart(u64, String),
    Heard(u64, Result<String, crate::voice::Fail>),
    /// Somebody speaks a language that has to be loaded first: the number of the recording, the language, and megabytes.
    Learns(u64, crate::lang::Lang, u64),
    /// A message that was to be rewritten: its number, and the new version or what went wrong.
    Boosted(u64, Result<crate::boost::Out, String>),
    /// Percent of the local speech model that is here.
    Loading(u8),
    /// The end of that download. None when the user stopped it.
    Installed(Option<Result<(), String>>),
    Folder(String),
    Created(String),
    /// The agents that are installed now, by their place in the list.
    Agents(Vec<usize>),
    /// Whether there is a new version of this program, and where.
    News(Option<crate::update::News>),
    /// Percent of the new version that is built.
    Building(u8),
    /// The new version is installed and starts, or what went wrong.
    Built(Result<(), String>),
    Note(String),
    /// Something for the visual check, by the number of what it belongs to.
    Check(u64, crate::check::News),
    /// Something from the browser of the break, by its number.
    Break(u64, crate::web::News),
    /// A notification was clicked: its session, and what lets this window come to the front.
    Open(String, String),
}

pub type Send = Arc<dyn Fn(Msg) + std::marker::Send + Sync>;

/// The server of this program, which the agents live in. See `server.rs`.
#[derive(Clone)]
pub struct Host {
    pub session: Option<String>,
    socket: PathBuf,
    /// How many orders are on their way to an agent.
    way: Arc<AtomicUsize>,
}

/// An order on its way. The program must not change into a new version before it has arrived.
pub struct Way(Arc<AtomicUsize>);
impl Drop for Way {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Relaxed);
    }
}

impl Host {
    pub fn new(session: Option<String>) -> Self {
        let socket = server::socket(session.as_deref());
        Self { session, socket, way: Arc::default() }
    }

    pub fn way(&self) -> Way {
        self.way.fetch_add(1, Relaxed);
        Way(self.way.clone())
    }
    pub fn quiet(&self) -> bool {
        self.way.load(Relaxed) == 0
    }

    /// Starts the server when none is running. The agents live in it, so it must not end together with this window or
    /// with the terminal that this window was started from.
    pub fn ensure(&self) -> Result<(), String> {
        if let Ok(v) = self.ask("hello", json!({})) {
            // One from before an update makes room as soon as nobody lives in it.
            if v["version"] == crate::update::MINE || self.ask("retire", json!({})).is_err() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        let mut c = os::command(crate::update::program());
        c.arg("server");
        if let Some(s) = &self.session {
            c.args(["--session", s]);
        }
        os::apart(&c);
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(80));
            if Stream::connect(&self.socket).is_ok() {
                return Ok(());
            }
        }
        Err("silent".into())
    }

    pub fn ask(&self, method: &str, params: Value) -> Result<Value, String> {
        let mut s = Stream::connect(&self.socket).map_err(|e| e.to_string())?;
        s.set_read_timeout(Some(Duration::from_secs(8))).ok();
        writeln!(s, "{}", json!({"method": method, "params": params})).map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
        let mut v: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        match v["error"].as_str() {
            Some(e) => Err(e.into()),
            None => Ok(v["result"].take()),
        }
    }

    /// The sessions as they are right now.
    pub fn list(&self) -> Result<Vec<Pane>, String> {
        let mut s = Stream::connect(&self.socket).map_err(|e| e.to_string())?;
        s.set_read_timeout(Some(Duration::from_secs(8))).ok();
        writeln!(s, "{}", json!({"method": "watch"})).map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
        serde_json::from_str(&line).map_err(|e| e.to_string())
    }

    /// Runs a request without waiting for it; a failure is reported to the window.
    pub fn tell(&self, send: &Send, method: &'static str, params: Value) {
        let (h, send, way) = (self.clone(), send.clone(), self.way());
        std::thread::spawn(move || {
            let _way = way;
            if let Err(e) = h.ask(method, params) {
                send(Msg::Note(e));
            }
        });
    }

    /// The text that a session shows.
    pub fn screen(&self, id: &str) -> String {
        self.ask("screen", json!({"id": id})).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
    }
    /// The processes that stand in front in a session, the agent itself first.
    pub fn front(&self, id: &str) -> Option<Vec<i32>> {
        serde_json::from_value(self.ask("front", json!({"id": id})).ok()?).ok()
    }

    /// Follows the list of sessions.
    pub fn watch(&self, send: Send) {
        let h = self.clone();
        std::thread::spawn(move || loop {
            if let Err(e) = h.ensure() {
                send(Msg::Offline(e));
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }
            if let Ok(mut s) = Stream::connect(&h.socket) {
                let _ = writeln!(s, "{}", json!({"method": "watch"}));
                for l in BufReader::new(s).lines().map_while(Result::ok) {
                    if let Ok(p) = serde_json::from_str(&l) {
                        send(Msg::Panes(p));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(400));
        });
    }

    /// Reads the text of small sessions again and again: busy ones often, quiet ones rarely.
    pub fn read_small(&self, list: Arc<Mutex<Vec<(String, bool)>>>, send: Send) {
        let h = self.clone();
        std::thread::spawn(move || {
            let mut last: HashMap<String, (Instant, String)> = HashMap::new();
            loop {
                let now = list.lock().unwrap().clone();
                last.retain(|k, _| now.iter().any(|n| n.0 == *k));
                for (id, busy) in now {
                    let wait = if busy { 300 } else { 2000 };
                    if last.get(&id).is_some_and(|l| l.0.elapsed() < Duration::from_millis(wait)) {
                        continue;
                    }
                    let got = h.ask("recent", json!({"id": id, "lines": 90}));
                    let text = got.ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
                    if last.get(&id).is_none_or(|l| l.1 != text) {
                        send(Msg::Text(id.clone(), text.clone()));
                    }
                    last.insert(id, (Instant::now(), text));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    }

    /// Opens a new session. `with` is a known agent, and what its command gets in addition.
    pub fn create(&self, send: &Send, cwd: String, what: Start, with: Option<(&'static str, String)>) {
        let (h, send, way) = (self.clone(), send.clone(), self.way());
        std::thread::spawn(move || {
            let _way = way;
            let (own, bare) = match what {
                Start::Shell => (None, None),
                Start::Kind(program) => (None, Some(reach(program))),
                // PowerShell only waits for the smaller program, and only the first word of a line needs a sign for a path.
                Start::Keyed(program, key) => {
                    let me = reach(if cfg!(windows) { "syc" } else { "scode" });
                    let own = alone(program).map_or(String::new(), |a| format!(" {a}"));
                    (None, Some(format!("{me} vault run {key} -- {}{own}", reach(program).trim_start_matches("& "))))
                }
                Start::Own { name, command } => (Some(name), Some(command)),
            };
            // A server from before an update only knows `run`.
            let run = bare.as_ref().map(|b| crate::server::join(b, with.as_ref().map_or("", |w| &w.1)));
            // The variables of this window, not those that the server was started with some days ago.
            let env: HashMap<String, String> = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect();
            match h.ask("create", json!({"cwd": cwd, "own": own, "run": run, "bare": bare, "with": with, "env": env})) {
                Ok(v) => send(Msg::Created(v.as_str().unwrap_or("").into())),
                Err(e) => send(Msg::Note(e)),
            }
        });
    }
}

/// OpenCode 2 has a service in the background that asks the models, and that one would not know the key.
pub fn alone(program: &str) -> Option<&'static str> {
    let version = || crate::limits::run({ let mut c = crate::limits::program(program); c.arg("--version"); c }, "", 10).unwrap_or_default();
    (program == "opencode" && second(&version())).then_some("--standalone")
}
/// Whether this is version 2 or newer: "opencode v2.2.5", or only "1.4.0".
fn second(t: &str) -> bool {
    let n = t.split_whitespace().last().unwrap_or_default().trim_start_matches('v').split('.').next().and_then(|n| n.parse::<u32>().ok());
    n.is_some_and(|n| n > 1)
}

/// How a shell finds this program: by its name, or by its whole path if PATH does not lead there.
fn reach(program: &str) -> String {
    let ends: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    let known = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| ends.iter().any(|e| d.join(format!("{program}{e}")).is_file()));
    match crate::config::find(program).filter(|_| !known) {
        // The shell of a Mac brings a longer PATH of its own.
        Some(p) if !cfg!(target_os = "macos") => if cfg!(windows) { format!("& '{}'", p.display()) } else { format!("'{}'", p.display()) },
        _ => crate::os::typed(program),
    }
}

/// A live terminal: its frames come over one connection, and the keys go back over the same one.
pub struct Live {
    line: Option<Both>,
    pub size: (usize, usize),
}

impl Live {
    pub fn open(h: &Host, id: &str, gen: u64, size: (usize, usize), send: Send) -> std::io::Result<Self> {
        let mut line = Both::new(Stream::connect(&h.socket)?);
        writeln!(line, "{}", json!({"method": "attach", "params": {"id": id, "cols": size.0, "rows": size.1, "parts": true}}))?;
        let mut from = BufReader::new(line.clone());
        let id = id.to_string();
        std::thread::spawn(move || {
            let mut head = String::new();
            loop {
                head.clear();
                // Its size, how many bytes follow, and then these. A newer server also says where it stands, and
                // sends the parts behind it.
                if !matches!(from.read_line(&mut head), Ok(1..)) {
                    break;
                }
                let n: Vec<usize> = head.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                let (&[w, h, len] | &[w, h, len, ..]) = &n[..] else { break };
                let mut b = vec![0; len];
                if from.read_exact(&mut b).is_err() {
                    break;
                }
                if let [_, _, _, above, up, more] = n[..] {
                    let mut p = vec![0; more];
                    if from.read_exact(&mut p).is_err() {
                        break;
                    }
                    send(Msg::Place(id.clone(), gen, Place { above, up, parts: serde_json::from_slice(&p).ok() }));
                }
                send(Msg::Frame(id.clone(), gen, w, h, b));
            }
            send(Msg::Ended(id, gen));
        });
        Ok(Self { line: Some(line), size })
    }
    fn send(&mut self, v: Value) {
        if let Some(l) = &mut self.line {
            let _ = writeln!(l, "{v}");
        }
    }
    pub fn keys(&mut self, bytes: &[u8]) {
        self.send(json!({"keys": base64::engine::general_purpose::STANDARD.encode(bytes)}));
    }
    pub fn resize(&mut self, cols: usize, rows: usize) {
        if self.size != (cols, rows) {
            self.size = (cols, rows);
            self.send(json!({"size": [cols, rows]}));
        }
    }
    pub fn scroll(&mut self, up: bool, lines: u16, col: u16, row: u16) {
        self.send(json!({"scroll": if up { lines as i32 } else { -(lines as i32) }, "at": [col, row]}));
    }
    /// Goes to a line of what the terminal keeps.
    pub fn seek(&mut self, line: usize) {
        self.send(json!({"to": line}));
    }
    pub fn end(&mut self) {
        if let Some(l) = self.line.take() {
            let _ = l.shutdown(std::net::Shutdown::Both);
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_second_version() {
        assert_eq!(["opencode v2.2.5\n", "3.0", "1.4.0", "opencode v1.18.2", "", "no"].map(second), [true, true, false, false, false, false]);
    }
}
