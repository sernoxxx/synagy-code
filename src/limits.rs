//! Usage limits: how much of a plan is used, and when it starts again.
//!
//! Claude Code, Codex, Antigravity, Grok and others are asked themselves, so their sign-in stays with them. OpenRouter,
//! z.ai, Kimi and others are asked with a key. For everything else a command of the user's choice prints one line per service:
//!
//!   Claude 5h 17% (3h02) · Week 16% (Sat 01:00)
//!   OpenRouter $18.82

use crate::config::{self, Config};
use crate::host::{Msg, Send};
use crate::lang::{Lang, T};
use crate::os;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub enum When {
    Unknown,
    Text(String),
    /// Seconds since 1970.
    At(i64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub label: String,
    /// Percent used.
    pub used: u32,
    pub again: When,
    /// Length of the reset window in seconds, when known.
    pub window: Option<i64>,
}

impl Bar {
    /// Where ideal linear usage stands in the current reset window (0.0 at start, 1.0 at reset).
    pub fn pace(&self, now: i64) -> Option<f32> {
        let window = self.window.filter(|&w| w > 0)?;
        let left = self.again.left(now)?;
        if left <= 0 || left > window + window / 10 {
            return None;
        }
        Some(((window - left) as f32 / window as f32).clamp(0.0, 1.0))
    }

    /// Where this ends if it goes on as it did since the window began. None while it is too early to tell.
    pub fn outlook(&self, now: i64) -> Option<Outlook> {
        let (over, used) = (self.pace(now)?, self.used as f32);
        if over < 0.1 || self.used >= 100 {
            return None;
        }
        let end = used / over;
        if end > 100.0 {
            let gone = over * self.window? as f32;
            return Some(Outlook::Until(now + (gone * (100.0 - used) / used) as i64));
        }
        Some(if end >= 90.0 { Outlook::Fits } else { Outlook::Spare((100.0 - end).round() as u32) })
    }
}

/// What becomes of a limit at this pace.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outlook {
    /// Used up at this time, before it starts again.
    Until(i64),
    /// It lasts, and there is little left over.
    Fits,
    /// So many percent will be left over.
    Spare(u32),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Limit {
    pub name: String,
    pub bars: Vec<Bar>,
    pub money: Option<String>,
    /// The money is not what is left, but what was used this month.
    pub spent: bool,
}

impl Limit {
    pub fn logo(&self) -> Option<&'static str> {
        crate::icons::logo(&self.name.to_lowercase().replace(' ', "-"))
    }
    /// The bar to say something about: the one that is used up first, or else the one with the longest window.
    pub fn outlook(&self, now: i64) -> Option<(&Bar, Outlook)> {
        let all = || self.bars.iter().filter_map(|b| Some((b, b.outlook(now)?)));
        let first = all().filter_map(|(b, o)| if let Outlook::Until(at) = o { Some((at, b, o)) } else { None }).min_by_key(|x| x.0);
        first.map(|(_, b, o)| (b, o)).or_else(|| all().max_by_key(|(b, _)| b.window))
    }
    pub fn tightest(&self) -> u32 {
        self.bars.iter().map(|b| b.used).max().unwrap_or(0)
    }
    /// The percentage to show in the bar: highest ("") or a chosen window ("5h" or "week"), falling back when absent.
    pub fn shown(&self, which: &str) -> u32 {
        let pick = match which {
            "5h" => self
                .bars
                .iter()
                .find(|b| b.label.eq_ignore_ascii_case("5h") || b.window == Some(5 * 3600))
                .or_else(|| self.bars.iter().filter(|b| b.window.is_some_and(|w| w < 86400)).min_by_key(|b| b.window)),
            "week" => self
                .bars
                .iter()
                .find(|b| b.label.eq_ignore_ascii_case("week"))
                .or_else(|| self.bars.iter().find(|b| b.window == Some(7 * 86400))),
            _ => None,
        };
        pick.map_or_else(|| self.tightest(), |b| b.used)
    }
}

/// Subscriptions stay on the left in their order, credit balances follow, and OpenRouter always stands at the far right.
pub fn sort(list: &mut [Limit]) {
    list.sort_by_key(|l| {
        if l.name.eq_ignore_ascii_case("openrouter") {
            2u8
        } else if l.bars.is_empty() && l.money.is_some() {
            1
        } else {
            0
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
pub enum Needs {
    /// The agent's own program, signed in.
    Program(&'static str),
    /// A key: its variable, and the page where one gets it.
    Key(&'static str, &'static str),
}

pub struct Service {
    pub id: &'static str,
    pub name: &'static str,
    pub needs: Needs,
    /// Minutes between two looks.
    every: u64,
}

pub const SERVICES: [Service; 18] = [
    // Claude Code takes seconds to start, so it is asked less often.
    Service { id: "claude", name: "Claude", needs: Needs::Program("claude"), every: 10 },
    Service { id: "codex", name: "Codex", needs: Needs::Program("codex"), every: 3 },
    Service { id: "gemini", name: "Gemini", needs: Needs::Program("agy"), every: 3 },
    // This is Cursor too: its program has become that of Grok.
    Service { id: "grok", name: "Grok", needs: Needs::Program("grok"), every: 5 },
    // GitHub's own program, because that of Copilot does not tell it.
    Service { id: "copilot", name: "Copilot", needs: Needs::Program("gh"), every: 5 },
    Service { id: "opencode", name: "OpenCode", needs: Needs::Key("OPENCODE_API_KEY", "https://opencode.ai/auth"), every: 5 },
    Service { id: "hermes", name: "Hermes", needs: Needs::Program("hermes"), every: 5 },
    Service { id: "kilo", name: "Kilo", needs: Needs::Program("kilo"), every: 5 },
    Service { id: "amp", name: "Amp", needs: Needs::Program("amp"), every: 5 },
    Service { id: "auggie", name: "Auggie", needs: Needs::Program("auggie"), every: 5 },
    Service { id: "cline", name: "Cline", needs: Needs::Key("CLINE_API_KEY", "https://app.cline.bot"), every: 5 },
    Service { id: "command-code", name: "Command Code", needs: Needs::Key("COMMAND_CODE_API_KEY", "https://commandcode.ai"), every: 5 },
    Service { id: "droid", name: "Droid", needs: Needs::Key("FACTORY_API_KEY", "https://app.factory.ai/settings/api-keys"), every: 5 },
    Service { id: "kiro", name: "Kiro", needs: Needs::Program("kiro-cli"), every: 10 },
    Service { id: "muse", name: "Muse", needs: Needs::Program("muse"), every: 5 },
    Service { id: "openrouter", name: "OpenRouter", needs: Needs::Key("OPENROUTER_API_KEY", "https://openrouter.ai/keys"), every: 5 },
    Service { id: "zai", name: "z.ai", needs: Needs::Key("Z_AI_API_KEY", "https://z.ai/manage-apikey/apikey-list"), every: 5 },
    Service { id: "kimi", name: "Kimi", needs: Needs::Key("KIMI_CODE_API_KEY", "https://www.kimi.com/code/console"), every: 5 },
];

pub fn service(id: &str) -> Option<&'static Service> {
    SERVICES.iter().find(|s| s.id == id)
}

impl Service {
    /// Whether the program or the key is there.
    pub fn ready(&self) -> bool {
        match self.needs {
            Needs::Program(p) => config::find(p).is_some() || (self.id == "grok" && config::find("cursor-agent").is_some()),
            Needs::Key(env, _) => config::key(self.id, env).is_some(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// The program or the key is missing.
    Missing,
    /// Not signed in, or the key was refused.
    Refused,
    Says(String),
}

// ── Following them ──

/// What is to be looked at: the command for all, services, and commands of own agents as (name, command).
#[derive(Clone, PartialEq, Default)]
pub struct Plan {
    pub all: String,
    pub services: Vec<&'static str>,
    pub own: Vec<(String, String)>,
}

/// Where a limit comes from. This is also the order in which they are shown.
#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Source {
    All,
    Service(usize),
    Own(String),
}

impl Plan {
    pub fn of(c: &Config) -> Self {
        let wanted = |id: &str| c.subscriptions.iter().any(|s| s == id) || c.agents.iter().any(|a| a.limits == id);
        Self {
            all: c.limits_command.trim().into(),
            services: SERVICES.iter().map(|s| s.id).filter(|id| wanted(id)).collect(),
            own: c.agents.iter().filter(|a| a.limits == "command" && !a.limits_command.trim().is_empty()).map(|a| (a.name.clone(), a.limits_command.trim().into())).collect(),
        }
    }
    fn sources(&self) -> Vec<(Source, String, u64)> {
        let mut v = vec![];
        if !self.all.is_empty() {
            v.push((Source::All, self.all.clone(), 30));
        }
        v.extend(SERVICES.iter().enumerate().filter(|s| self.services.contains(&s.1.id)).map(|(i, s)| (Source::Service(i), String::new(), s.every * 60)));
        v.extend(self.own.iter().map(|(n, c)| (Source::Own(n.clone()), c.clone(), 60)));
        v
    }
}

pub enum Order {
    Plan(Plan),
    /// Someone is looking at them: ask those again that are older than a minute.
    Look,
    /// Something about this one changed, for example its key.
    Again(&'static str),
}

pub fn watch(send: Send) -> Sender<Order> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        learn_zone();
        let mut plan = Plan::default();
        // For each source: when it was asked, and with which command.
        let mut asked: HashMap<Source, (Instant, String)> = HashMap::new();
        let busy: Arc<Mutex<HashSet<Source>>> = Arc::default();
        loop {
            let mut soon = Duration::from_secs(3600);
            for (s, command, every) in plan.sources() {
                let age = asked.get(&s).filter(|a| a.1 == command).map(|a| a.0.elapsed());
                let every = Duration::from_secs(every);
                match age.filter(|a| *a < every) {
                    Some(a) => soon = soon.min(every - a),
                    None => {
                        soon = soon.min(every);
                        if busy.lock().unwrap().insert(s.clone()) {
                            asked.insert(s.clone(), (Instant::now(), command.clone()));
                            let (send, busy) = (send.clone(), busy.clone());
                            std::thread::spawn(move || {
                                let r = look(&s, &command);
                                busy.lock().unwrap().remove(&s);
                                send(Msg::Limits(s, r));
                            });
                        } else {
                            soon = soon.min(Duration::from_secs(2));
                        }
                    }
                }
            }
            match rx.recv_timeout(soon) {
                Ok(Order::Plan(p)) => {
                    let known: HashSet<Source> = p.sources().into_iter().map(|s| s.0).collect();
                    asked.retain(|s, _| known.contains(s));
                    plan = p;
                }
                Ok(Order::Look) => asked.retain(|_, a| a.0.elapsed() < Duration::from_secs(60)),
                Ok(Order::Again(id)) => asked.retain(|s, _| !matches!(s, Source::Service(i) if SERVICES[*i].id == id)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    tx
}

fn look(s: &Source, command: &str) -> Result<Vec<Limit>, Problem> {
    match s {
        Source::All => run(shell(command), "", 60).map(|t| parse(&t)),
        Source::Own(name) => {
            let t = run(shell(command), "", 60)?;
            let l = own(name, &t);
            if l.bars.is_empty() && l.money.is_none() { Err(Problem::Says(String::new())) } else { Ok(vec![l]) }
        }
        Source::Service(i) => {
            let s = &SERVICES[*i];
            if !s.ready() {
                return Err(Problem::Missing);
            }
            let mut l = match s.id {
                "claude" => claude(&run(ask_claude(), "", 60)?),
                "codex" => codex(&ask_codex("account/rateLimits/read")?),
                "gemini" => gemini(&read(&run(ask_agy(), "", 40)?)?),
                "grok" => grok(&read(&run(ask(if config::find("grok").is_some() { "grok" } else { "cursor-agent" }, &["usage", "--json"]), "", 40)?)?),
                "copilot" => copilot(&read(&run(ask("gh", &["api", "copilot_internal/user"]), "", 30)?)?),
                "opencode" => windows(&get(s, "https://opencode.ai/zen/go/v1/usage", "Bearer ")?["usage"], &[("rolling", "5h"), ("weekly", "Week"), ("monthly", "Month")], "percent"),
                "hermes" => hermes(&read(&run(ask("hermes", &["usage", "--json"]), "", 40)?)?),
                "kilo" => kilo(&read(&run(ask("kilo", &["profile", "--json"]), "", 40)?)?),
                "amp" => amp(&run(ask("amp", &["usage"]), "", 40)?),
                "auggie" => auggie(&run(ask("auggie", &["account", "status"]), "", 40)?),
                "cline" => cline(&get(s, "https://api.cline.bot/api/v1/users/me/plan/usage-limits", "Bearer ")?),
                "command-code" => command_code(&get(s, "https://api.commandcode.ai/alpha/billing/credits", "Bearer ")?),
                "droid" => windows(&get(s, "https://api.factory.ai/api/billing/limits", "Bearer ")?["limits"]["standard"], &[("fiveHour", "5h"), ("weekly", "Week"), ("monthly", "Month")], "usedPercent"),
                "kiro" => kiro(&run(ask("kiro-cli", &["chat", "--no-interactive", "/usage"]), "", 40)?),
                "muse" => muse(&read(&run(ask("muse", &["usage", "--json"]), "", 40)?)?),
                // Only a key for managing the account may see its credit. Any other one knows about itself.
                "openrouter" => match get(s, "https://openrouter.ai/api/v1/credits", "Bearer ") {
                    Err(Problem::Refused) => openrouter_key(&get(s, "https://openrouter.ai/api/v1/key", "Bearer ")?),
                    v => openrouter(&v?),
                },
                // Its documentation does not mention this address, and tools disagree about the header.
                "zai" => {
                    let u = "https://api.z.ai/api/monitor/usage/quota/limit";
                    zai(&get(s, u, "Bearer ").or_else(|e| if e == Problem::Refused { get(s, u, "") } else { Err(e) })?)
                }
                _ => kimi(&get(s, "https://api.kimi.com/coding/v1/usages", "Bearer ")?),
            };
            l.name = s.name.into();
            if l.bars.is_empty() && l.money.is_none() { Err(Problem::Refused) } else { Ok(vec![l]) }
        }
    }
}

// ── Asking ──

pub fn program(name: &str) -> Command {
    let mut c = os::command(config::find(name).unwrap_or_else(|| name.into()));
    // Not in the folder of a project: agents look around where they are started.
    c.current_dir(std::env::temp_dir());
    c
}
fn shell(command: &str) -> Command {
    let mut c = os::shell(command);
    c.current_dir(config::home());
    c
}
/// A program that tells its limits by itself. It shall neither colour them nor sign in or renew itself for that.
fn ask(name: &str, args: &[&str]) -> Command {
    let mut c = program(name);
    c.args(args).envs([("NO_COLOR", "1"), ("MUSE_LOGIN", "0"), ("MUSE_NO_AUTO_UPDATE", "1")]);
    c
}
/// Claude Code prints its own usage page, without a question to the model and without leaving a session behind.
fn ask_claude() -> Command {
    let mut c = program("claude");
    c.args(["-p", "/usage", "--no-session-persistence", "--setting-sources=", "--strict-mcp-config"]);
    c
}
fn ask_agy() -> Command {
    let mut c = program("agy");
    c.args(["--log-file", os::NOWHERE, "usage", "--json"]);
    c
}

/// Ends a program that takes too long.
fn wait(mut c: Child, secs: u64) -> bool {
    let from = Instant::now();
    loop {
        match c.try_wait() {
            Ok(Some(s)) => return s.success(),
            Ok(None) if from.elapsed() < Duration::from_secs(secs) => std::thread::sleep(Duration::from_millis(40)),
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                return false;
            }
        }
    }
}

pub fn run(c: Command, input: &str, secs: u64) -> Result<String, Problem> {
    let (ok, text) = finish(c, input, secs)?;
    if ok || !text.trim().is_empty() { Ok(text) } else { Err(Problem::Refused) }
}
/// Runs a program to its end: whether it says that all went well, and what it printed.
pub fn finish(mut c: Command, input: &str, secs: u64) -> Result<(bool, String), Problem> {
    let mut c = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| Problem::Missing)?;
    if let Some(mut i) = c.stdin.take() {
        let _ = i.write_all(input.as_bytes());
    }
    let out = c.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut b = vec![];
        if let Some(mut o) = out {
            let _ = o.read_to_end(&mut b);
        }
        String::from_utf8_lossy(&b).into_owned()
    });
    let ok = wait(c, secs);
    // A program that was stopped may have left children that still hold the pipe.
    if !ok && !reader.is_finished() {
        std::thread::sleep(Duration::from_millis(200));
        if !reader.is_finished() {
            return Err(Problem::Says(String::new()));
        }
    }
    Ok((ok, reader.join().unwrap_or_default()))
}

fn read(t: &str) -> Result<Value, Problem> {
    serde_json::from_str(t).map_err(|_| Problem::Refused)
}

/// The key goes in through a pipe, so that it never shows up in the list of processes.
fn get(s: &Service, url: &str, word: &str) -> Result<Value, Problem> {
    let Needs::Key(env, _) = s.needs else { return Err(Problem::Missing) };
    let key = config::key(s.id, env).ok_or(Problem::Missing)?;
    let mut c = os::command("curl");
    c.args(["-sS", "-m", "20", "-K", "-", "-H", "Accept: application/json", "-w", "\n%{http_code}", url]);
    let t = run(c, &format!("{}header = \"Authorization: {word}{key}\"\n", crate::safe::way(s.id)), 30)?;
    let (body, code) = t.rsplit_once('\n').unwrap_or((&t, ""));
    match code {
        "200" => read(body),
        "401" | "403" => Err(Problem::Refused),
        _ => Err(Problem::Says(format!("HTTP {code}"))),
    }
}

/// Codex answers over its app server: one request per line.
pub fn ask_codex(what: &str) -> Result<Value, Problem> {
    let me = json!({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "synagy-code", "title": "Synagy Code", "version": crate::update::MINE}}});
    lines("codex", &["app-server"], &me, Some(&format!("{}\n{}", json!({"method": "initialized"}), json!({"id": 2, "method": what, "params": {}}))))
}
/// Grok (and Cursor, which uses the same program) tells its models as soon as an editor says hello.
pub fn ask_grok() -> Result<Value, Problem> {
    let bin = if config::find("grok").is_some() { "grok" } else { "cursor-agent" };
    lines(bin, &["agent", "stdio"], &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": 1, "clientCapabilities": {}}}), None)
}

/// Says `first` to a program, with the id 1, and `then`, with the id 2, once that is answered. The last answer counts.
fn lines(name: &str, args: &[&str], first: &Value, then: Option<&str>) -> Result<Value, Problem> {
    let mut c = program(name).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| Problem::Missing)?;
    let (Some(mut i), Some(o)) = (c.stdin.take(), c.stdout.take()) else { return Err(Problem::Missing) };
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for l in BufReader::new(o).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                return;
            }
        }
    });
    let _ = writeln!(i, "{first}");
    let until = Instant::now() + Duration::from_secs(25);
    let mut r = Err(Problem::Says(String::new()));
    while let Ok(l) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
        let v: Value = serde_json::from_str(&l).unwrap_or_default();
        if let Some(t) = then.filter(|_| v["id"] == 1) {
            let _ = writeln!(i, "{t}");
        } else if v["id"] == 1 || v["id"] == 2 {
            r = if v["error"].is_null() { Ok(v["result"].clone()) } else { Err(Problem::Refused) };
            break;
        }
    }
    drop(i);
    wait(c, 2);
    r
}

// ── Reading the answers ──

fn percent(v: f64) -> u32 {
    v.round().clamp(0.0, 999.0) as u32
}
fn bar(label: &str, used: f64, again: When) -> Bar {
    Bar { label: label.into(), used: percent(used), again, window: window_of(label) }
}
/// Length of a reset window in seconds, derived from a label such as "5h", "Week", "Month" or "2d".
fn window_of(label: &str) -> Option<i64> {
    let l = label.trim().to_lowercase();
    match l.as_str() {
        "week" | "woche" | "weekly" => return Some(7 * 86400),
        "month" | "monat" | "monthly" => return Some(30 * 86400),
        "day" | "tag" | "daily" => return Some(86400),
        _ => {}
    }
    let mut chars = l.chars();
    let unit = chars.next_back()?;
    let n: i64 = chars.as_str().parse().ok().filter(|&n| n > 0)?;
    match unit {
        'd' => Some(n * 86400),
        'h' => Some(n * 3600),
        'm' => Some(n * 60),
        _ => None,
    }
}
/// "5h", "Week", or a number of days.
fn span(minutes: i64) -> String {
    match minutes {
        10080 => "Week".into(),
        m if m >= 1440 => format!("{}d", m / 1440),
        m if m >= 60 => format!("{}h", m / 60),
        m => format!("{m}m"),
    }
}

/// Lines such as "Current week (all models): 20% used · day 2 of 7 · resets Jan 2, 2027, 1am (Europe/Berlin)".
fn claude(t: &str) -> Limit {
    let mut l = Limit::default();
    for line in t.lines() {
        let Some((label, rest)) = line.split_once(':').filter(|l| l.0.starts_with("Current ")) else { continue };
        let Some(b) = sentence(rest) else { continue };
        let (label, window) = match label {
            "Current session" => ("5h".to_string(), Some(5 * 3600)),
            "Current week (all models)" => ("Week".to_string(), Some(7 * 86400)),
            // A limit for one model only matters once that model is used.
            _ if b.used == 0 => continue,
            _ => {
                let name = label.rsplit_once('(').map_or(label, |p| p.1).trim_end_matches(')').to_string();
                let window = if label.starts_with("Current week") { Some(7 * 86400) } else { window_of(&name) };
                (name, window)
            }
        };
        l.bars.push(Bar { label, window, ..b });
    }
    l
}

/// "20% used, resets Jan 2, 1am" or "80% left": the label stays empty.
fn sentence(t: &str) -> Option<Bar> {
    let (before, after) = t.split_once('%')?;
    let n: f64 = before.split_whitespace().next_back()?.replace(',', ".").parse().ok()?;
    let word = after.trim_start().to_lowercase();
    let left = ["left", "remaining", "available"].iter().any(|w| word.starts_with(w));
    if !left && !word.starts_with("used") {
        return None;
    }
    let again = after.split_once("resets ").map_or(When::Unknown, |r| date(r.1.trim(), now()));
    Some(bar("", if left { 100.0 - n } else { n }, again))
}

fn codex(v: &Value) -> Limit {
    let r = &v["rateLimits"];
    let bars = ["primary", "secondary"].iter().filter_map(|k| {
        let w = &r[*k];
        let mins = w["windowDurationMins"].as_i64()?;
        Some(Bar { window: Some(mins * 60), ..bar(&span(mins), w["usedPercent"].as_f64()?, w["resetsAt"].as_i64().map_or(When::Unknown, When::At)) })
    });
    Limit { bars: bars.collect(), ..Default::default() }
}

fn gemini(v: &Value) -> Limit {
    let mut l = Limit::default();
    for g in v["command"]["data"]["groups"].as_array().into_iter().flatten().filter(|g| g["name"].as_str().is_some_and(|n| n.starts_with("Gemini"))) {
        for b in g["buckets"].as_array().into_iter().flatten() {
            if let Some(left) = b["remaining_fraction"].as_f64() {
                let w = b["window"].as_str().unwrap_or("");
                l.bars.push(bar(if w == "weekly" { "Week" } else { w }, 100.0 * (1.0 - left), iso(&b["reset_time"])));
            }
        }
    }
    l.bars.sort_by_key(|b| b.label == "Week");
    l
}

/// Windows that stand side by side under their names, each with the percentage in `used` and when it starts again.
fn windows(v: &Value, names: &[(&str, &str)], used: &str) -> Limit {
    let bars = names.iter().filter_map(|(key, label)| {
        let w = &v[*key];
        Some(bar(label, w[used].as_f64()?, w["secondsRemaining"].as_i64().map_or_else(|| iso(&w["resetsAt"]), |s| When::At(now() + s))))
    });
    Limit { bars: bars.collect(), ..Default::default() }
}

fn grok(v: &Value) -> Limit {
    let label = match v["period"].as_str() {
        Some("monthly") => "Month",
        Some("daily") => "Day",
        _ => "Week",
    };
    Limit { bars: v["usedPercent"].as_f64().map(|p| bar(label, p, iso(&v["resetsAt"]))).into_iter().collect(), ..Default::default() }
}

/// What a plan does not limit, or does not have at all, gets no bar.
fn copilot(v: &Value) -> Limit {
    let again = v["quota_reset_date"].as_str().map_or(When::Unknown, |d| iso(&json!(format!("{}T00:00:00Z", d.get(..10).unwrap_or(d)))));
    let bars = [("premium_interactions", "Month"), ("chat", "Chat")].iter().filter_map(|(key, label)| {
        let q = &v["quota_snapshots"][*key];
        let limited = q["unlimited"] != true && q["entitlement"].as_f64().is_some_and(|n| n > 0.0);
        Some(Bar { window: Some(30 * 86400), ..bar(label, 100.0 - q["percent_remaining"].as_f64().filter(|_| limited)?, again.clone()) })
    });
    Limit { bars: bars.collect(), ..Default::default() }
}

/// Hermes tells those of the service it works with, such as "Session" and "Weekly" of Codex.
fn hermes(v: &Value) -> Limit {
    let bars = v["windows"].as_array().into_iter().flatten().filter_map(|w| {
        let label = match w["label"].as_str()? {
            "Session" | "Current session" => "5h",
            "Weekly" | "Current week" => "Week",
            l => l,
        };
        Some(bar(label, w["used_percent"].as_f64()?, iso(&w["resets_at"])))
    });
    let details = v["details"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let money = details.filter(|d| d.to_lowercase().contains("balance")).find_map(|d| found(r"\$[\d,.]*\d", d).map(|m| m[0].clone()));
    Limit { bars: bars.collect(), money, ..Default::default() }
}

fn kilo(v: &Value) -> Limit {
    Limit { money: v["balance"].as_f64().map(|m| format!("${m:.2}")), ..Default::default() }
}

fn cline(v: &Value) -> Limit {
    let bars = v["data"]["limits"].as_array().into_iter().flatten().filter_map(|w| {
        let label = match w["type"].as_str()? {
            "five_hour" => "5h",
            "weekly" => "Week",
            "monthly" => "Month",
            _ => return None,
        };
        Some(bar(label, w["percentUsed"].as_f64()?, iso(&w["resetsAt"])))
    });
    Limit { bars: bars.collect(), ..Default::default() }
}

fn command_code(v: &Value) -> Limit {
    let c = &v["credits"];
    let all = if v["windowLimits"].is_object() { &v["windowLimits"] } else { &c["windowLimits"] };
    let bars = [("fiveHour", "5h"), ("weekly", "Week")].iter().filter_map(|(key, label)| {
        let w = &all[*key];
        let cap = w["cap"].as_f64().filter(|n| *n > 0.0)?;
        let again = w["resetAt"].as_i64().map_or_else(|| iso(&w["resetAt"]), |t| When::At(t / 1000));
        Some(bar(label, 100.0 * w["used"].as_f64().unwrap_or(0.0) / cap, again))
    });
    let left = c["monthlyCredits"].as_f64().map(|m| format!("${:.2}", m + c["purchasedCredits"].as_f64().unwrap_or(0.0)));
    Limit { bars: bars.collect(), money: left, ..Default::default() }
}

fn muse(v: &Value) -> Limit {
    let bars = ["window", "weekly"].iter().filter_map(|k| {
        let w = &v["allowance"][*k];
        let label = if *k == "weekly" { "Week".into() } else { span(w["windowDurationMins"].as_i64().unwrap_or(300)) };
        Some(bar(&label, w["usedPercent"].as_f64()?, w["resetsAtMs"].as_f64().map_or(When::Unknown, |t| When::At(t as i64 / 1000))))
    });
    Limit { bars: bars.collect(), ..Default::default() }
}

/// What a pattern and its groups find in a text. A group that is not there is empty.
fn found(pattern: &str, t: &str) -> Option<Vec<String>> {
    let c = regex::Regex::new(pattern).ok()?.captures(t)?;
    Some(c.iter().map(|g| g.map_or(String::new(), |g| g.as_str().into())).collect())
}
/// "1,234.5"
fn amount(t: &str) -> Option<f64> {
    t.replace(',', "").parse().ok()
}
/// A text without its colours.
fn bare(t: &str) -> String {
    regex::Regex::new(r"\x1b\[[0-9;?]*[A-Za-z]").map_or(t.into(), |r| r.replace_all(t, "").into_owned())
}

/// "Amp Free: 42% remaining today", "Amp Free: $9.90/$10 remaining", "Amp Megawatt Tier: agent usage $18.57 of $20 remaining
/// (93%), … resets upon renewal in 12 days" and "Individual credits: $20 remaining".
fn amp(t: &str) -> Limit {
    const N: &str = r"\$?([\d,]+(?:\.\d+)?)";
    let t = bare(t).replace("**", "");
    let mut l = Limit::default();
    for line in t.lines().map(str::trim) {
        let used = || {
            let of = found(&format!(r"{N}\s*(?:/|of)\s*{N}\s+remaining"), line).and_then(|m| Some(100.0 * (1.0 - amount(&m[1])? / amount(&m[2]).filter(|n| *n > 0.0)?)));
            of.or_else(|| found(r"([\d.]+)\s*%\s+(?:other usage|remaining)", line).and_then(|m| Some(100.0 - amount(&m[1])?)))
        };
        if line.starts_with("Amp Free:") {
            l.bars.extend(used().map(|u| bar("Day", u, When::Unknown)));
        } else if line.starts_with("Individual credits:") {
            l.money = found(&format!("{N} remaining"), line).and_then(|m| Some(format!("${:.2}", amount(&m[1])?)));
        } else if line.contains(" Tier:") || line.contains("Subscription") {
            let days = found(r"renewal in (\d+) days?", line).and_then(|m| m[1].parse::<i64>().ok());
            l.bars.extend(used().map(|u| bar("Month", u, days.map_or(When::Unknown, |d| When::At(now() + d * 86400)))));
        }
    }
    l
}

/// "319,054 credits remaining", "450,000 credits / month" and "9 days remaining in this billing cycle (ends 6/9/2026)".
/// Older ones say "11,657 remaining · 953,170 / 964,827 credits used".
fn auggie(t: &str) -> Limit {
    let t = bare(t);
    let n = |p: &str| found(p, &t).and_then(|m| amount(&m[1]));
    let left = n(r"([\d,]+)\s+(?:credits\s+)?remaining\s+·").or_else(|| n(r"([\d,]+)\s+credits\s+remaining"));
    let all = n(r"/\s*([\d,]+)\s+credits used").or_else(|| n(r"([\d,]+)\s+credits\s*/\s*month")).filter(|n| *n > 0.0);
    let again = found(r"ends\s+(\d+)/(\d+)/(\d{4})", &t).and_then(|m| Some(When::At(days(m[3].parse().ok()?, m[1].parse().ok()?, m[2].parse().ok()?) * 86400)));
    Limit { bars: left.zip(all).map(|(l, a)| bar("Month", (100.0 * (1.0 - l / a)).max(0.0), again.unwrap_or(When::Unknown))).into_iter().collect(), ..Default::default() }
}

/// "Estimated Usage | resets on 2026-06-01 | KIRO FREE" and "Credits (12.50 of 50 covered in plan)".
fn kiro(t: &str) -> Limit {
    let t = bare(t);
    let used = found(r"\(([\d.,]+) of ([\d.,]+) covered", &t).and_then(|m| Some(100.0 * amount(&m[1])? / amount(&m[2]).filter(|n| *n > 0.0)?));
    let again = found(r"resets on (\d{4}-\d{2}-\d{2})", &t).map_or(When::Unknown, |m| iso(&json!(format!("{}T00:00:00Z", m[1]))));
    Limit { bars: used.map(|u| bar("Month", u, again)).into_iter().collect(), ..Default::default() }
}

fn openrouter(v: &Value) -> Limit {
    let d = &v["data"];
    let left = d["total_credits"].as_f64().zip(d["total_usage"].as_f64()).map(|(a, b)| format!("${:.2}", a - b));
    Limit { money: left, ..Default::default() }
}
/// What is left of the limit of this key. If it has none, what it used, with a minus so that nobody takes it for credit.
fn openrouter_key(v: &Value) -> Limit {
    let d = &v["data"];
    let (left, used) = (d["limit_remaining"].as_f64(), d["usage_monthly"].as_f64());
    let money = left.map(|m| format!("${m:.2}")).or(used.map(|m| format!("−${m:.2}")));
    Limit { money, spent: left.is_none(), ..Default::default() }
}

fn zai(v: &Value) -> Limit {
    let all = v["data"]["limits"].as_array().cloned().unwrap_or_default();
    let of = |kinds: &[&str]| -> Vec<Value> { all.iter().filter(|l| l["type"].as_str().is_some_and(|t| kinds.contains(&t))).cloned().collect() };
    let again = |l: &Value| l["nextResetTime"].as_i64().filter(|t| *t > 0).map_or(When::Unknown, |t| When::At(t / 1000));
    // The first window is the short one. Units: 3 hours, 5 months, 6 weeks.
    let mut bars: Vec<Bar> = of(&["TOKENS_LIMIT", "CREDIT_LIMIT"])
        .iter()
        .filter_map(|l| {
            let n = l["number"].as_i64().unwrap_or(1);
            let (label, window) = match l["unit"].as_i64() {
                Some(3) => (format!("{n}h"), Some(n * 3600)),
                Some(5) => ("Month".into(), Some(n * 30 * 86400)),
                Some(6) => ("Week".into(), Some(n * 7 * 86400)),
                _ => (String::new(), None),
            };
            Some(Bar { window, ..bar(&label, l["percentage"].as_f64()?, again(l)) })
        })
        .collect();
    bars.extend(of(&["TIME_LIMIT"]).iter().filter_map(|l| l["percentage"].as_f64().filter(|p| *p > 0.0).map(|p| bar("Tools", p, again(l)))));
    Limit { bars, ..Default::default() }
}

fn kimi(v: &Value) -> Limit {
    let mut l = Limit::default();
    for (key, label) in [("limit_5h", "5h"), ("limit_7d", "Week"), ("limit_month_total", "Month")] {
        let p = &v["usages"][key];
        if let Some(r) = p["used_ratio"].as_f64() {
            l.bars.push(bar(label, r * 100.0, iso(&p["reset_time"])));
        }
    }
    // The older answer counts requests.
    let count = |d: &Value, k: &str| d[k].as_f64().or_else(|| d[k].as_str()?.parse().ok());
    let u = &v["usage"];
    if let (true, Some(all)) = (l.bars.is_empty(), count(u, "limit").filter(|n| *n > 0.0)) {
        let used = count(u, "used").or_else(|| Some(all - count(u, "remaining")?));
        if let Some(n) = used {
            let again = ["resetTime", "resetAt", "reset_time", "reset_at"].iter().map(|k| iso(&u[*k])).find(|w| *w != When::Unknown);
            l.bars.push(bar("Week", 100.0 * n / all, again.unwrap_or(When::Unknown)));
        }
    }
    l
}

/// The command for all: the first word of a line is the name, every percentage a bar, an amount stands for itself.
pub fn parse(text: &str) -> Vec<Limit> {
    text.lines()
        .filter_map(|l| {
            let (name, rest) = l.trim().split_once(' ')?;
            let mut lim = Limit { name: name.trim_end_matches(':').into(), ..Default::default() };
            parts(rest, &mut lim);
            (!lim.bars.is_empty() || lim.money.is_some()).then_some(lim)
        })
        .collect()
}

/// The command of one agent: the same lines without a name, or sentences as agents print them.
fn own(name: &str, text: &str) -> Limit {
    let mut lim = Limit { name: name.into(), ..Default::default() };
    for l in text.lines().map(str::trim) {
        let l = l.get(..name.len()).filter(|p| p.eq_ignore_ascii_case(name)).map_or(l, |_| l[name.len()..].trim_start_matches([':', ' ']));
        match sentence(l) {
            Some(b) => {
                let before = l.split('%').next().unwrap_or("");
                let label = before.trim_end().rsplit_once([' ', ':']).map_or("", |p| p.0).trim().trim_end_matches(':');
                lim.bars.push(Bar { label: label.into(), window: window_of(label), ..b });
            }
            None => parts(l, &mut lim),
        }
    }
    lim
}

fn parts(rest: &str, lim: &mut Limit) {
    for part in rest.split(['·', '|']) {
        let part = part.trim();
        if let Some((before, after)) = part.split_once('%') {
            let mut w: Vec<&str> = before.split_whitespace().collect();
            let Some(p) = w.pop().and_then(|n| n.replace(',', ".").parse::<f64>().ok()) else { continue };
            let when = after.trim().trim_matches(['(', ')']).to_string();
            // The window has these words in its own language.
            let label = match w.join(" ") {
                l if ["Woche", "Weekly", "week"].contains(&l.as_str()) => "Week".into(),
                l if ["Monat", "Monthly", "month"].contains(&l.as_str()) => "Month".into(),
                l => l,
            };
            lim.bars.push(bar(&label, p, if when.is_empty() { When::Unknown } else { When::Text(when) }));
        } else if lim.money.is_none() && part.contains(['$', '€']) {
            lim.money = part.split_whitespace().find(|w| w.contains(['$', '€'])).map(String::from);
        }
    }
}

// ── Time ──

/// Seconds that the clock here is ahead of UTC.
static ZONE: AtomicI64 = AtomicI64::new(0);

fn learn_zone() {
    ZONE.store(os::zone(), Relaxed);
}
pub fn now() -> i64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() as i64)
}

/// Days since 1970 of a date.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
fn year(t: i64) -> i64 {
    (1970..).find(|y| days(y + 1, 1, 1) * 86400 > t).unwrap_or(1970)
}

/// "2027-01-02T21:52:13Z"
fn iso(v: &Value) -> When {
    let read = || {
        let t = v.as_str()?;
        let n = |a: usize, b: usize| t.get(a..b)?.parse::<i64>().ok();
        let at = days(n(0, 4)?, n(5, 7)?, n(8, 10)?) * 86400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19).unwrap_or(0);
        let zone = t.get(19..).and_then(|z| z.rfind(['+', '-']).map(|i| &z[i..]));
        let off = zone.and_then(|z| Some((z.get(1..3)?.parse::<i64>().ok()? * 60 + z.get(4..6)?.parse::<i64>().ok()?) * if z.starts_with('-') { -60 } else { 60 })).unwrap_or(0);
        Some(at - off)
    };
    read().map_or(When::Unknown, When::At)
}

/// "Dec 27, 2:40am (Europe/Berlin)", "Jan 2, 2027, 1am" or "4:20am", in the time of this computer.
fn date(t: &str, now: i64) -> When {
    let t = t.split('(').next().unwrap_or(t).trim();
    let clock = |w: &str| -> Option<(i64, i64)> {
        let w = w.to_lowercase();
        let meridiem = w.ends_with("am") || w.ends_with("pm");
        if !meridiem && !w.contains(':') {
            return None;
        }
        let late = w.ends_with("pm");
        let s = w.trim_end_matches(['a', 'p', 'm']);
        let (h, min) = s.split_once(':').unwrap_or((s, "0"));
        let (h, min): (i64, i64) = (h.parse().ok()?, min.parse().ok()?);
        if !(0..=59).contains(&min) || (meridiem && !(1..=12).contains(&h)) || (!meridiem && !(0..=23).contains(&h)) {
            return None;
        }
        let h = if meridiem { h % 12 + if late { 12 } else { 0 } } else { h };
        Some((h, min))
    };
    let read = || {
        let zone = ZONE.load(Relaxed);
        let mut p = t.split([' ', ',']).filter(|w| !w.is_empty());
        let first = p.next()?;
        if let Some(m) = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"].iter().position(|m| first.to_lowercase().starts_with(m)) {
            let m = m as i64 + 1;
            let d: i64 = p.next()?.parse().ok()?;
            let mut w = p.next()?;
            let mut y = None;
            if let Some(n) = w.parse::<i64>().ok().filter(|n| *n > 1970) {
                (y, w) = (Some(n), p.next()?);
            }
            let (h, min) = clock(w)?;
            let at = |y: i64| days(y, m, d) * 86400 + h * 3600 + min * 60 - zone;
            let here = year(now + zone);
            // Without a year it is the next such day, so in December "Jan 2" belongs to the year after.
            return Some(y.map_or_else(|| if at(here) < now - 86400 { at(here + 1) } else { at(here) }, at));
        }
        if p.next().is_none() {
            let (h, min) = clock(first)?;
            let day_start = (now + zone).div_euclid(86400) * 86400 - zone;
            let at = day_start + h * 3600 + min * 60;
            return Some(if at <= now { at + 86400 } else { at });
        }
        None
    };
    read().map_or_else(|| When::Text(t.into()), When::At)
}

/// Parses a compact remaining duration such as "3h02", "45m" or "1h 30m" into seconds.
fn duration(t: &str) -> Option<i64> {
    let s = t.trim().to_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Some((h, m)) = s.split_once('h') {
        if !m.is_empty() && m.chars().all(|c| c.is_ascii_digit()) {
            let (h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
            return Some(h * 3600 + m * 60);
        }
    }
    let mut total = 0i64;
    let mut any = false;
    for part in s.split_whitespace() {
        let mut chars = part.chars();
        let unit = chars.next_back()?;
        let n: i64 = chars.as_str().parse().ok()?;
        total += match unit {
            'd' => n * 86400,
            'h' => n * 3600,
            'm' => n * 60,
            _ => return None,
        };
        any = true;
    }
    any.then_some(total)
}

/// In English and German, from the day on which 1970 began.
impl When {
    /// Seconds left until reset, when known.
    pub fn left(&self, now: i64) -> Option<i64> {
        match self {
            When::Unknown => None,
            When::At(at) => Some(at - now),
            When::Text(t) => duration(t),
        }
    }

    /// "2h10" within a day, "Sat 01:00" after that.
    pub fn show(&self, now: i64, l: Lang) -> String {
        let at = match self {
            When::Unknown => return String::new(),
            // A command of the user may name the day in another language than the window.
            When::Text(t) => {
                let day = t.split_once(' ').and_then(|(d, rest)| {
                    let i = Lang::all().find_map(|l| (0..7).find(|i| l.day(*i) == d))?;
                    Some(format!("{} {rest}", l.day(i)))
                });
                return day.unwrap_or_else(|| t.clone());
            }
            When::At(t) => *t,
        };
        let left = at - now;
        if left <= 0 {
            return String::new();
        }
        if left < 86400 {
            return format!("{}h{:02}", left / 3600, left / 60 % 60);
        }
        clock(at, l, true)
    }
}

/// "Sat 01:00", or only "01:00". Rounded up to the minute, because some clocks say 00:59:59.
fn clock(at: i64, l: Lang, day: bool) -> String {
    let here = (at + 30).div_euclid(60) * 60 + ZONE.load(Relaxed);
    let time = format!("{:02}:{:02}", here.div_euclid(3600).rem_euclid(24), here.div_euclid(60).rem_euclid(60));
    if day { format!("{} {time}", l.day(here.div_euclid(86400).rem_euclid(7) as usize)) } else { time }
}

impl Outlook {
    /// In words.
    pub fn show(&self, now: i64, l: Lang) -> String {
        match self {
            // What lies within the next hours needs no day.
            Outlook::Until(at) => l.t(T::pace_until).replacen("{}", &clock(*at, l, at - now >= 12 * 3600), 1),
            Outlook::Fits => l.t(T::pace_fits).into(),
            Outlook::Spare(p) => l.t(T::pace_spare).replacen("{}", &p.to_string(), 1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> When {
        When::Text(t.into())
    }

    #[test]
    fn lines() {
        let l = parse("Claude 5h 17% (3h02) · Woche 16% (Sa 01:00)\nOpenRouter $18.82 · heute $0.10\nnothing here");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].bars, [bar("5h", 17.0, text("3h02")), bar("Week", 16.0, text("Sa 01:00"))]);
        assert_eq!((l[0].bars[1].again.show(0, Lang::En), l[0].bars[1].again.show(0, Lang::De)), ("Sat 01:00".into(), "Sa 01:00".into()));
        assert_eq!((text("Sun 02:27").show(0, Lang::De), text("in 3 days").show(0, Lang::En)), ("So 02:27".into(), "in 3 days".into()));
        assert_eq!(l[1].money.as_deref(), Some("$18.82"));
    }

    #[test]
    fn own_command() {
        assert_eq!(own("GLM", "GLM 5h 12% (1h00) · Week 40%").bars, [bar("5h", 12.0, text("1h00")), bar("Week", 40.0, When::Unknown)]);
        assert_eq!(own("Amp", "Free tier: 80% left").bars, [bar("Free tier", 20.0, When::Unknown)]);
        assert_eq!(own("Größe", "gr").bars, []);
        assert_eq!(own("X", "Balance: $4.20").money.as_deref(), Some("$4.20"));
    }

    #[test]
    fn claude_prints_sentences() {
        let l = claude("You are using your subscription\n\nCurrent session: 43% used · 4h 45m of 5h · resets Dec 27, 2:40am (Europe/Berlin)\nCurrent week (all models): 20% used · day 2 of 7 · resets Jan 2, 2027, 1am (Europe/Berlin)\nCurrent week (Fable): 0% used · resets Jan 2, 2027, 1am (Europe/Berlin)\n\n  82%  Start fresh when you switch tasks");
        assert_eq!(l.bars.iter().map(|b| (b.label.as_str(), b.used)).collect::<Vec<_>>(), [("5h", 43), ("Week", 20)]);
        assert_eq!(l.bars[1].again, When::At(days(2027, 1, 2) * 86400 + 3600));
    }

    #[test]
    fn dates() {
        let now = days(2026, 12, 27) * 86400 + 3600;
        assert_eq!(date("Dec 27, 2:40am (Europe/Berlin)", now), When::At(days(2026, 12, 27) * 86400 + 2 * 3600 + 40 * 60));
        assert_eq!(date("Jan 2, 12pm", now), When::At(days(2027, 1, 2) * 86400 + 12 * 3600));
        assert_eq!(date("soon", now), text("soon"));
        assert_eq!(iso(&json!("2027-01-02T21:52:13Z")), When::At(days(2027, 1, 2) * 86400 + 21 * 3600 + 52 * 60 + 13));
        assert_eq!(iso(&json!("2027-01-02T01:00:00.5+01:00")), When::At(days(2027, 1, 2) * 86400));
        assert_eq!(When::At(now + 7800).show(now, Lang::En), "2h10");
        assert_eq!(When::At(days(2027, 1, 2) * 86400 - 1).show(now, Lang::De), "Sa 00:00");
        assert_eq!(When::At(now - 5).show(now, Lang::En), "");
    }

    #[test]
    fn services() {
        let c = codex(&json!({"rateLimits": {"primary": {"usedPercent": 7, "windowDurationMins": 300, "resetsAt": 1798352703}, "secondary": {"usedPercent": 31, "windowDurationMins": 10080, "resetsAt": 1798939503}}}));
        assert_eq!(c.bars, [bar("5h", 7.0, When::At(1798352703)), bar("Week", 31.0, When::At(1798939503))]);
        assert_eq!(codex(&json!({"rateLimits": {"primary": null}})).bars, []);

        let g = gemini(&json!({"command": {"data": {"groups": [
            {"name": "Gemini Models", "buckets": [{"window": "weekly", "remaining_fraction": 0.9, "reset_time": "2027-01-02T00:00:00Z"}, {"window": "5h", "remaining_fraction": 0.98, "reset_time": ""}]},
            {"name": "Claude and GPT models", "buckets": [{"window": "5h", "remaining_fraction": 0.1}]}]}}}));
        assert_eq!(g.bars, [bar("5h", 2.0, When::Unknown), bar("Week", 10.0, When::At(days(2027, 1, 2) * 86400))]);

        assert_eq!(openrouter(&json!({"data": {"total_credits": 50.0, "total_usage": 31.24}})).money.as_deref(), Some("$18.76"));
        let key = |v: Value| openrouter_key(&json!({"data": v}));
        assert_eq!(key(json!({"limit": 100, "limit_remaining": 74.5, "usage_monthly": 25.5})), Limit { money: Some("$74.50".into()), ..Default::default() });
        assert_eq!(key(json!({"limit": null, "limit_remaining": null, "usage_monthly": 3.2})), Limit { money: Some("−$3.20".into()), spent: true, ..Default::default() });

        let z = zai(&json!({"data": {"limits": [{"type": "TOKENS_LIMIT", "unit": 3, "number": 5, "percentage": 42}, {"type": "TOKENS_LIMIT", "unit": 6, "number": 1, "percentage": 9, "nextResetTime": 1779792169974i64}, {"type": "TIME_LIMIT", "unit": 5, "number": 1, "percentage": 0}]}}));
        assert_eq!(z.bars, [bar("5h", 42.0, When::Unknown), bar("Week", 9.0, When::At(1779792169))]);

        let k = kimi(&json!({"usages": {"limit_5h": {"used_ratio": 0.25, "reset_time": "2027-01-02T00:00:00Z"}, "limit_7d": {"used_ratio": 0.5}}}));
        assert_eq!(k.bars, [bar("5h", 25.0, When::At(days(2027, 1, 2) * 86400)), bar("Week", 50.0, When::Unknown)]);
        assert_eq!(kimi(&json!({"usage": {"limit": "200", "remaining": "150"}})).bars, [bar("Week", 25.0, When::Unknown)]);
    }

    #[test]
    fn agents_tell_their_limits() {
        let at = |y, m, d| When::At(days(y, m, d) * 86400);
        let g = grok(&json!({"status": "ok", "plan": "Premium", "period": "weekly", "usedPercent": 12.6, "resetsAt": "2027-01-09T00:00:00Z"}));
        assert_eq!(g.bars, [bar("Week", 13.0, at(2027, 1, 9))]);
        assert_eq!(grok(&json!({"status": "error"})), Limit::default());

        // A free plan has no premium requests, and what has no limit gets no bar.
        let quota = |all: u32, left: f64, free: bool| json!({"entitlement": all, "percent_remaining": left, "unlimited": free});
        let c = |p: Value, chat: Value| copilot(&json!({"quota_reset_date": "2027-02-01", "quota_snapshots": {"premium_interactions": p, "chat": chat}})).bars;
        assert_eq!(c(quota(0, 0.0, false), quota(200, 75.0, false)), [Bar { window: Some(30 * 86400), ..bar("Chat", 25.0, at(2027, 2, 1)) }]);
        assert_eq!(c(quota(300, 90.0, false), quota(0, 100.0, true)), [bar("Month", 10.0, at(2027, 2, 1))]);

        let h = hermes(&json!({"windows": [{"label": "Session", "used_percent": 7.0, "resets_at": "2027-01-02T00:00:00+00:00"}, {"label": "Opus week", "used_percent": null}], "details": ["Credits balance: $1,018.20"]}));
        assert_eq!((h.bars, h.money.as_deref()), (vec![bar("5h", 7.0, at(2027, 1, 2))], Some("$1,018.20")));
        assert_eq!(kilo(&json!({"team": "Personal", "balance": 4.5})).money.as_deref(), Some("$4.50"));

        let three = [("rolling", "5h"), ("weekly", "Week"), ("monthly", "Month")];
        let o = windows(&json!({"rolling": {"percent": 22, "resetsAt": "2027-01-02T00:00:00.000Z"}, "weekly": {"percent": 44}}), &three, "percent");
        assert_eq!(o.bars, [bar("5h", 22.0, at(2027, 1, 2)), bar("Week", 44.0, When::Unknown)]);
        let d = windows(&json!({"weekly": {"usedPercent": 34, "secondsRemaining": 86400}}), &three, "usedPercent");
        assert!(d.bars[0].used == 34 && d.bars[0].again.left(now()).is_some_and(|l| (86390..=86400).contains(&l)));
        let c = cline(&json!({"success": true, "data": {"limits": [{"type": "five_hour", "percentUsed": 3.0, "resetsAt": null}, {"type": "other", "percentUsed": 9.0}]}}));
        assert_eq!(c.bars, [bar("5h", 3.0, When::Unknown)]);
        let c = command_code(&json!({"credits": {"monthlyCredits": 8.5, "purchasedCredits": 1}, "windowLimits": {"fiveHour": {"cap": 3, "used": 0.75, "resetAt": 1780000000000i64}}}));
        assert_eq!((c.bars, c.money.as_deref()), (vec![bar("5h", 25.0, When::At(1780000000))], Some("$9.50")));
        let m = muse(&json!({"schemaVersion": 1, "allowance": {"window": {"usedPercent": 5, "resetsAtMs": 1780000000000i64, "windowDurationMins": 300}, "weekly": {"usedPercent": 8}}}));
        assert_eq!(m.bars, [bar("5h", 5.0, When::At(1780000000)), bar("Week", 8.0, When::Unknown)]);

        assert_eq!(amp("Signed in as a@b.c (me)\n\x1b[1mAmp Free:\x1b[0m $2.50/$10 remaining (replenishes +$0.42/hour)\nIndividual credits: $20 remaining"), Limit { bars: vec![bar("Day", 75.0, When::Unknown)], money: Some("$20.00".into()), ..Default::default() });
        assert_eq!(amp("Amp Free: 42% remaining today (resets daily)").bars, [bar("Day", 58.0, When::Unknown)]);
        let a = amp("Amp Megawatt Tier: agent usage $15 of $20 remaining (75%), orb usage 732.8h of 750h a1.small orb hours remaining (98%) - resets upon renewal in 12 days");
        assert!(a.bars.len() == 1 && a.bars[0].used == 25 && a.bars[0].again.left(now()).is_some_and(|l| l > 11 * 86400));
        let a = auggie("319,500 credits remaining                     Max Plan\n450,000 credits / month\n9 days remaining in this billing cycle (ends 6/9/2027)");
        assert_eq!(a.bars, [bar("Month", 29.0, at(2027, 6, 9))]);
        assert_eq!(auggie("Max Plan 450,000 credits / month\n1,000 remaining · 9,000 / 10,000 credits used").bars, [bar("Month", 90.0, When::Unknown)]);
        assert_eq!(kiro("Estimated Usage | resets on 2027-06-01 | KIRO FREE\nCredits (12.50 of 50 covered in plan)\n\x1b[32m█████\x1b[0m 25%").bars, [bar("Month", 25.0, at(2027, 6, 1))]);
        assert_eq!((amp("Please sign in"), auggie("auggie login"), kiro("")), Default::default());
        assert!(Limit { name: "Command Code".into(), ..Default::default() }.logo().is_some());
    }

    #[test]
    fn looks_ahead() {
        let now = 1_000_000;
        // Half of five hours is over.
        let of = |used: f64| bar("5h", used, When::At(now + 9000));
        assert_eq!(of(80.0).outlook(now), Some(Outlook::Until(now + 2250)));
        assert_eq!([of(46.0), of(50.0), of(20.0), of(0.0)].map(|b| b.outlook(now)), [Some(Outlook::Fits), Some(Outlook::Fits), Some(Outlook::Spare(60)), Some(Outlook::Spare(100))]);
        // Used up already, too early to tell, or no idea when it starts again.
        assert_eq!([of(100.0), bar("5h", 3.0, When::At(now + 17000)), bar("5h", 40.0, When::Unknown)].map(|b| b.outlook(now)), [None; 3]);
        // What is used up first counts, or else the longest window.
        let week = |used: f64| bar("Week", used, When::At(now + 2 * 86400));
        let both = |a: f64, b: f64| Limit { name: "Claude".into(), bars: vec![of(a), week(b)], ..Default::default() }.outlook(now).map(|(b, o)| (b.label.clone(), o));
        assert_eq!(both(80.0, 90.0), Some(("5h".into(), Outlook::Until(now + 2250))));
        assert_eq!(both(20.0, 50.0), Some(("Week".into(), Outlook::Spare(30))));
        assert!(matches!(both(20.0, 90.0), Some((l, Outlook::Until(_))) if l == "Week"));
        assert_eq!(Outlook::Spare(30).show(now, Lang::En), "Room to spare, about 30 % will be left");
        assert!(Outlook::Until(now + 2250).show(now, Lang::De).starts_with("Zu schnell, reicht nur bis ") && Lang::all().all(|l| Outlook::Until(now).show(now, l).contains(':')));
    }

    #[test]
    fn pace_and_time_only_dates() {
        let now = days(2026, 12, 29) * 86400 + 3600; // 01:00 UTC (ZONE=0 in tests)
        // 3h21m left of 5h -> 1h39m elapsed -> 99/300 = 0.33
        let b5 = bar("5h", 8.0, When::At(now + 3 * 3600 + 21 * 60));
        assert!((b5.pace(now).unwrap() - 0.33).abs() < 0.001);

        // 1.5 days left of 7 days -> 5.5/7 elapsed
        let bw = bar("Week", 78.0, When::At(now + 36 * 3600));
        assert!((bw.pace(now).unwrap() - (5.5 / 7.0)).abs() < 0.001);

        // Model-specific Claude weekly bar keeps its 7-day window.
        let c = claude("Current week (Sonnet): 15% used · resets Jan 2, 2027, 1am (Europe/Berlin)");
        assert_eq!(c.bars.len(), 1);
        assert_eq!(c.bars[0].label, "Sonnet");
        assert_eq!(c.bars[0].window, Some(7 * 86400));
        assert!(c.bars[0].pace(now).is_some());

        // Compact text duration from custom limits_command works too.
        let custom = parse("Claude 5h 17% (3h00) · Week 16% (Sa 01:00)");
        assert!((custom[0].bars[0].pace(now).unwrap() - 0.4).abs() < 0.001);
        assert_eq!(custom[0].bars[1].pace(now), None);

        // Unknown window, unknown reset, expired reset, or mismatched reset yield None.
        assert_eq!(bar("Free tier", 20.0, When::At(now + 3600)).pace(now), None);
        assert_eq!(bar("5h", 20.0, When::Unknown).pace(now), None);
        assert_eq!(bar("5h", 20.0, When::At(now - 10)).pace(now), None);
        assert_eq!(bar("5h", 20.0, When::At(now + 48 * 3600)).pace(now), None);

        // Slight clock rounding past window start clamps to 0.0.
        assert_eq!(bar("5h", 0.0, When::At(now + 5 * 3600 + 45)).pace(now), Some(0.0));

        // Time-only reset later today vs wrapped to tomorrow.
        assert_eq!(date("4:20am (Europe/Berlin)", now), When::At(days(2026, 12, 29) * 86400 + 4 * 3600 + 20 * 60));
        assert_eq!(date("0:30", now), When::At(days(2026, 12, 30) * 86400 + 30 * 60));
    }

    #[test]
    fn picks_the_chosen_window_and_puts_openrouter_last() {
        let claude_lim = Limit { name: "Claude".into(), bars: vec![bar("5h", 45.0, When::Unknown), bar("Week", 12.0, When::Unknown), Bar { label: "Opus".into(), used: 80, again: When::Unknown, window: Some(7 * 86400) }], ..Default::default() };
        assert_eq!((claude_lim.shown(""), claude_lim.shown("5h"), claude_lim.shown("week")), (80, 45, 12));
        // A service with only a weekly bar still shows it when 5h is chosen.
        let grok_lim = Limit { name: "Grok".into(), bars: vec![bar("Week", 22.0, When::Unknown)], ..Default::default() };
        assert_eq!((grok_lim.shown(""), grok_lim.shown("5h"), grok_lim.shown("week")), (22, 22, 22));
        // OpenRouter always lands at the far right, with all subscriptions to its left.
        let mut all = vec![
            claude_lim,
            Limit { name: "OpenRouter".into(), money: Some("$18.13".into()), ..Default::default() },
            grok_lim,
            Limit { name: "Kilo".into(), money: Some("$4.50".into()), ..Default::default() },
            Limit { name: "z.ai".into(), bars: vec![bar("5h", 10.0, When::Unknown)], ..Default::default() },
        ];
        sort(&mut all);
        let names: Vec<&str> = all.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Claude", "Grok", "z.ai", "Kilo", "OpenRouter"]);
    }
}
