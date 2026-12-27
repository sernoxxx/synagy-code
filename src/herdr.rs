//! Everything herdr: finding its socket, asking it things, following what changes, and live terminals.

use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Default)]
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

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Pane {
    pub pane_id: String,
    pub workspace_id: String,
    pub tab_id: String,
    pub cwd: Option<String>,
    pub foreground_cwd: Option<String>,
    pub label: Option<String>,
    pub agent: Option<String>,
    pub title: Option<String>,
    pub terminal_title_stripped: Option<String>,
    pub agent_status: Status,
    pub tokens: HashMap<String, String>,
}

/// The mark that a session runs an agent of the user's own. herdr keeps it when this window is closed.
pub const OWN: &str = "synagy_agent";
const US: &str = "synagy-code";

/// What a new session starts with.
pub enum Start {
    Shell,
    /// An agent that herdr knows.
    Kind(&'static str),
    Own { name: String, command: String },
}

/// Sessions with own agents: id, name of the agent, and whether herdr recognised the program itself.
pub type Owned = Arc<Mutex<Vec<(String, String, bool)>>>;

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct Space {
    workspace_id: String,
    number: u32,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct Tab {
    tab_id: String,
    number: u32,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Snapshot {
    panes: Vec<Pane>,
    tabs: Vec<Tab>,
    workspaces: Vec<Space>,
}

pub enum Msg {
    Panes(Vec<Pane>),
    Offline(String),
    /// Text of a small session, with colours.
    Text(String, String),
    /// A frame of a live terminal: pane, generation, size, whole screen, bytes.
    Frame(String, u64, usize, usize, bool, Vec<u8>),
    Ended(String, u64),
    /// Everything that agents have running, by session.
    Runs(Vec<(String, Vec<crate::runs::Run>)>),
    /// The model and effort of a session.
    Used(String, crate::models::Used),
    /// A change of the model is over, whether it worked or not.
    Settled(String),
    /// An agent said which models it has.
    Models,
    Limits(crate::limits::Source, Result<Vec<crate::limits::Limit>, crate::limits::Problem>),
    Picture(PathBuf, u32, u32, Vec<u8>),
    NoPicture(PathBuf),
    Attach(PathBuf),
    /// A picture that was being made: its number, and the file or what went wrong.
    Made(u64, Result<PathBuf, String>),
    /// What was said: its number, and the text or what went wrong.
    Heard(u64, Result<String, crate::voice::Fail>),
    /// A message that was to be rewritten: its number, and the new version or what went wrong.
    Boosted(u64, Result<crate::boost::Out, String>),
    /// Percent of the local speech model that is here.
    Loading(u8),
    /// The end of that download. None when the user stopped it.
    Installed(Option<Result<(), String>>),
    Folder(String),
    Created(String),
    /// Whether there is a new version of this program, and where.
    News(Option<crate::update::News>),
    /// Percent of the new version that is built.
    Building(u8),
    /// The new version is installed and starts, or what went wrong.
    Built(Result<(), String>),
    Note(String),
}

pub type Send = Arc<dyn Fn(Msg) + std::marker::Send + Sync>;

#[derive(Clone)]
pub struct Herdr {
    pub bin: String,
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

/// Starts a program so that nothing of ours takes it along: with a session, a parent and, under systemd, a scope of its own.
const APART: &str = r#"systemd-run --user --scope -q true 2>/dev/null && set -- systemd-run --user --scope --collect -q "$@"
if command -v setsid >/dev/null; then setsid -f "$@"; else "$@" & fi"#;

impl Herdr {
    pub fn new(session: Option<String>) -> Self {
        let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| crate::config::home().join(".config")).join("herdr");
        let socket = match &session {
            Some(s) if s != "default" => base.join("sessions").join(s).join("herdr.sock"),
            _ => std::env::var_os("HERDR_SOCKET_PATH").map(PathBuf::from).unwrap_or_else(|| base.join("herdr.sock")),
        };
        let bin = std::env::var("HERDR_BIN_PATH").ok().filter(|b| std::path::Path::new(b).is_file()).unwrap_or_else(|| crate::config::find("herdr").map_or("herdr".into(), |p| p.to_string_lossy().into()));
        Self { bin, session, socket, way: Arc::default() }
    }

    fn command(&self) -> Command {
        let mut c = Command::new(&self.bin);
        for k in ["HERDR_PANE_ID", "HERDR_TAB_ID", "HERDR_WORKSPACE_ID"] {
            c.env_remove(k);
        }
        if let Some(s) = &self.session {
            c.args(["--session", s]);
        }
        c
    }

    pub fn way(&self) -> Way {
        self.way.fetch_add(1, Relaxed);
        Way(self.way.clone())
    }
    pub fn quiet(&self) -> bool {
        self.way.load(Relaxed) == 0
    }

    /// Starts the herdr server when none is running. The agents live in it, so it must not end together with
    /// this window or with the terminal that this window was started from.
    pub fn ensure(&self) -> Result<(), String> {
        if UnixStream::connect(&self.socket).is_ok() {
            return Ok(());
        }
        if !std::path::Path::new(&self.bin).is_file() {
            return Err("missing".into());
        }
        let server = self.command();
        let mut c = Command::new("sh");
        c.args(["-c", APART, "sh"]).arg(server.get_program()).args(server.get_args()).arg("server");
        for (k, _) in server.get_envs() {
            c.env_remove(k);
        }
        let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(80));
            if UnixStream::connect(&self.socket).is_ok() {
                return Ok(());
            }
        }
        Err("silent".into())
    }

    pub fn ask(&self, method: &str, params: Value) -> Result<Value, String> {
        self.ask_for(method, params, 5)
    }

    fn ask_for(&self, method: &str, params: Value, secs: u64) -> Result<Value, String> {
        let mut s = UnixStream::connect(&self.socket).map_err(|e| e.to_string())?;
        s.set_read_timeout(Some(Duration::from_secs(secs))).ok();
        writeln!(s, "{}", json!({"id": "scode", "method": method, "params": params})).map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
        let mut v: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        match v.get("error") {
            Some(e) => Err(e["message"].as_str().unwrap_or("error").to_string()),
            None => Ok(v["result"].take()),
        }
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

    pub fn panes(&self) -> Result<Vec<Pane>, String> {
        let mut v = self.ask("session.snapshot", json!({}))?;
        let s: Snapshot = serde_json::from_value(v["snapshot"].take()).map_err(|e| e.to_string())?;
        let space: HashMap<&str, u32> = s.workspaces.iter().map(|w| (w.workspace_id.as_str(), w.number)).collect();
        let tab: HashMap<&str, u32> = s.tabs.iter().map(|t| (t.tab_id.as_str(), t.number)).collect();
        let mut p = s.panes.clone();
        p.sort_by_key(|p| (space.get(p.workspace_id.as_str()).copied(), tab.get(p.tab_id.as_str()).copied()));
        Ok(p)
    }

    /// Follows the list of sessions: on every event, and once in a while in case one was missed.
    pub fn watch(&self, send: Send) {
        let h = self.clone();
        std::thread::spawn(move || loop {
            if let Err(e) = h.ensure() {
                send(Msg::Offline(e));
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }
            let Ok(mut s) = UnixStream::connect(&h.socket) else { continue };
            let kinds = ["pane.created", "pane.updated", "pane.closed", "pane.exited", "pane.moved", "pane.agent_detected", "workspace.reordered", "workspace.moved", "tab.moved"];
            let subs: Vec<Value> = kinds.iter().map(|k| json!({"type": k})).collect();
            let _ = writeln!(s, "{}", json!({"id": "watch", "method": "events.subscribe", "params": {"subscriptions": subs}}));
            s.set_read_timeout(Some(Duration::from_millis(700))).ok();
            let mut r = BufReader::new(s);
            let mut line = String::new();
            loop {
                match h.panes() {
                    Ok(p) => send(Msg::Panes(p)),
                    Err(_) => break,
                }
                line.clear();
                match r.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => std::thread::sleep(Duration::from_millis(30)),
                    Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    Err(_) => break,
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
                    let got = h.ask("pane.read", json!({"pane_id": id, "source": "recent_unwrapped", "lines": 90, "format": "ansi", "strip_ansi": false}));
                    let text = got.ok().and_then(|v| v["read"]["text"].as_str().map(String::from)).unwrap_or_default();
                    if last.get(&id).is_none_or(|l| l.1 != text) {
                        send(Msg::Text(id.clone(), text.clone()));
                    }
                    last.insert(id, (Instant::now(), text));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    }

    /// Opens a new session: beside others in the same folder if there are any, otherwise in a workspace of its own.
    pub fn create(&self, send: &Send, cwd: String, workspace: Option<String>, what: Start) {
        let (h, send, way) = (self.clone(), send.clone(), self.way());
        std::thread::spawn(move || {
            let _way = way;
            let made = match workspace {
                Some(w) => h.ask("tab.create", json!({"workspace_id": w, "cwd": cwd, "focus": false})),
                None => h.ask("workspace.create", json!({"cwd": cwd, "focus": false})),
            };
            let id = match made.as_ref().map(|v| v["root_pane"]["pane_id"].as_str()) {
                Ok(Some(id)) => id.to_string(),
                Ok(None) => return,
                Err(e) => return send(Msg::Note(e.clone())),
            };
            send(Msg::Created(id.clone()));
            // The shell needs a moment before it takes a command.
            let wait = || std::thread::sleep(Duration::from_millis(350));
            let r = match what {
                Start::Shell => return,
                Start::Kind(k) => {
                    let stamp = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() % 100_000);
                    wait();
                    h.ask_for("agent.start", json!({"name": format!("{k}-{stamp}"), "kind": k, "pane_id": id}), 40)
                }
                Start::Own { name, command } => {
                    wait();
                    h.ask("pane.send_input", json!({"pane_id": id, "text": command, "keys": ["enter"]})).and_then(|_| h.ask("pane.report_metadata", json!({"pane_id": id, "source": US, "tokens": {OWN: name}})))
                }
            };
            if let Err(e) = r {
                send(Msg::Note(e));
            }
        });
    }

    /// Tells herdr what own agents do, as far as it does not see that itself: an agent works while its screen
    /// changes, and it is gone when only the shell is left.
    pub fn tend(&self, list: Owned) {
        struct One {
            since: Instant,
            screen: String,
            changed: Option<Instant>,
            told: Option<&'static str>,
        }
        let h = self.clone();
        std::thread::spawn(move || {
            let mut known: HashMap<String, One> = HashMap::new();
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let now = list.lock().unwrap().clone();
                known.retain(|id, _| now.iter().any(|n| n.0 == *id));
                for (id, name, seen) in now {
                    let one = known.entry(id.clone()).or_insert_with(|| One { since: Instant::now(), screen: String::new(), changed: None, told: None });
                    let Ok(v) = h.ask("pane.process_info", json!({"pane_id": id})) else { continue };
                    let p = &v["process_info"];
                    if p["shell_pid"].is_null() || p["foreground_process_group_id"].is_null() {
                        continue;
                    }
                    if p["foreground_process_group_id"] == p["shell_pid"] {
                        if one.since.elapsed() > Duration::from_secs(6) {
                            let _ = h.ask("pane.release_agent", json!({"pane_id": id, "source": US, "agent": name}));
                            let _ = h.ask("pane.report_metadata", json!({"pane_id": id, "source": US, "tokens": {OWN: null}}));
                        }
                        continue;
                    }
                    // herdr gets a moment to recognise the program: then it knows more than its screen tells.
                    if seen || one.since.elapsed() < Duration::from_secs(3) {
                        continue;
                    }
                    let Ok(v) = h.ask("pane.read", json!({"pane_id": id, "source": "visible"})) else { continue };
                    let text = v["read"]["text"].as_str().unwrap_or("");
                    if text != one.screen {
                        // What stands there at the first look is not work.
                        one.changed = one.told.map(|_| Instant::now());
                        one.screen = text.into();
                    }
                    let state = if one.changed.is_some_and(|c| c.elapsed() < Duration::from_millis(2500)) { "working" } else { "idle" };
                    if one.told != Some(state) && h.ask("pane.report_agent", json!({"pane_id": id, "source": US, "agent": name, "state": state})).is_ok() {
                        one.told = Some(state);
                    }
                }
            }
        });
    }
}

/// A live terminal: a small herdr process that streams frames and takes keys.
pub struct Live {
    child: Option<Child>,
    input: Option<ChildStdin>,
    pub size: (usize, usize),
}

impl Live {
    pub fn open(h: &Herdr, id: &str, gen: u64, size: (usize, usize), send: Send) -> std::io::Result<Self> {
        let mut child = h
            .command()
            .args(["terminal", "session", "control", id, "--takeover", "--cols", &size.0.to_string(), "--rows", &size.1.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let out = child.stdout.take().expect("piped");
        let input = child.stdin.take();
        let id = id.to_string();
        std::thread::spawn(move || {
            #[derive(Deserialize)]
            struct Line {
                #[serde(default)]
                bytes: String,
                #[serde(default)]
                width: usize,
                #[serde(default)]
                height: usize,
                #[serde(default)]
                full: bool,
            }
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                let Ok(f) = serde_json::from_str::<Line>(&l) else { continue };
                if let Ok(b) = base64::engine::general_purpose::STANDARD.decode(&f.bytes) {
                    if f.width > 0 {
                        send(Msg::Frame(id.clone(), gen, f.width, f.height, f.full, b));
                    }
                }
            }
            send(Msg::Ended(id, gen));
        });
        Ok(Self { child: Some(child), input, size })
    }
    fn send(&mut self, v: Value) {
        if let Some(i) = &mut self.input {
            let _ = writeln!(i, "{v}");
        }
    }
    pub fn keys(&mut self, bytes: &[u8]) {
        self.send(json!({"type": "terminal.input", "bytes": base64::engine::general_purpose::STANDARD.encode(bytes)}));
    }
    pub fn resize(&mut self, cols: usize, rows: usize) {
        if self.size != (cols, rows) {
            self.size = (cols, rows);
            self.send(json!({"type": "terminal.resize", "cols": cols, "rows": rows}));
        }
    }
    pub fn scroll(&mut self, up: bool, lines: u16, col: u16, row: u16) {
        self.send(json!({"type": "terminal.scroll", "direction": if up { "up" } else { "down" }, "lines": lines, "column": col, "row": row}));
    }
}

impl Live {
    /// Closing its input lets herdr detach cleanly. What it returns waits for the end of the process.
    pub fn end(&mut self) -> impl FnOnce() + std::marker::Send + 'static {
        self.input.take();
        let c = self.child.take();
        move || {
            let Some(mut c) = c else { return };
            for _ in 0..200 {
                if matches!(c.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        std::thread::spawn(self.end());
    }
}
