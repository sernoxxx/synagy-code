//! The model and the effort of an agent: what it offers, what a session uses, and how to change it. Every agent has
//! its own way for each of these, and all of them stand here.

use crate::host::{Host, Msg, Send};
use crate::runs::Agents;
use crate::last::{self, Last};
use crate::{config, context, limits, procs};
use crate::context::Full;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthChar;

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// Who offers it, for agents with several sources.
    pub by: String,
    pub efforts: Vec<String>,
    pub extras: Vec<Extra>,
}

/// What an agent can turn on and off beside its levels, under its own name for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Extra {
    /// Claude Code works with several agents on every task.
    Ultracode,
    /// Codex and Grok answer faster, and take more of the limit for it.
    Fast,
    /// Codex keeps going by itself. It shows this in the place of a level.
    Persistent,
}

/// What a session uses. An empty effort means that the agent decides, or that the model has none.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Used {
    pub model: String,
    pub effort: String,
    /// Claude Code works with several agents on every task.
    pub ultra: bool,
    pub fast: bool,
    pub persistent: bool,
}

impl Used {
    pub fn has(&self, x: Extra) -> bool {
        match x {
            Extra::Ultracode => self.ultra,
            Extra::Fast => self.fast,
            Extra::Persistent => self.persistent,
        }
    }
    /// The same with one of them turned on or off.
    pub fn with(mut self, x: Extra, on: bool) -> Self {
        match x {
            Extra::Ultracode => self.ultra = on,
            Extra::Fast => self.fast = on,
            Extra::Persistent => (self.persistent, self.effort) = (on, String::new()),
        }
        self
    }
    /// The effort and all that is turned on, in a few words.
    pub fn short(&self) -> String {
        let on = [Extra::Ultracode, Extra::Persistent, Extra::Fast].into_iter().filter(|x| self.has(*x)).map(|x| format!("{x:?}"));
        Some(label(&self.effort)).filter(|e| !e.is_empty()).into_iter().chain(on).collect::<Vec<_>>().join(" · ")
    }
}

/// The models of each agent, and when they were asked for.
pub type Lists = Arc<Mutex<HashMap<String, (Instant, Vec<Model>)>>>;

/// Agents whose model can be changed while they run.
pub const AGENTS: [&str; 7] = ["claude", "codex", "agy", "opencode", "kilo", "grok", "hermes"];
const LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
const HERMES: [&str; 7] = ["minimal", "low", "medium", "high", "xhigh", "max", "ultra"];

/// The name an agent is known by here.
pub fn known(agent: &str) -> Option<&'static str> {
    let a = match agent {
        "antigravity" => "agy",
        "cursor" => "grok",
        a => a,
    };
    AGENTS.into_iter().find(|k| *k == a)
}

/// Whether `used`, as an agent shows it, is this model. Claude Code lists "Opus" and shows "Opus 5.6".
pub fn same(m: &Model, used: &str) -> bool {
    used.strip_prefix(m.name.as_str()).is_some_and(|r| r.is_empty() || (m.by.is_empty() && r.starts_with(' ')))
}

pub fn label(effort: &str) -> String {
    let mut c = effort.chars();
    match effort {
        "xhigh" => "XHigh".into(),
        _ => c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()),
    }
}

// ── What there is ──

/// Asks an agent for its models, unless that was done a short while ago.
pub fn load(lists: &Lists, agent: &'static str, send: &Send) {
    {
        let mut l = lists.lock().unwrap();
        if l.get(agent).is_some_and(|l| l.0.elapsed() < Duration::from_secs(if l.1.is_empty() { 20 } else { 900 })) {
            return;
        }
        let old = l.remove(agent).map_or(vec![], |l| l.1);
        l.insert(agent.into(), (Instant::now(), old));
    }
    let (lists, send) = (lists.clone(), send.clone());
    std::thread::spawn(move || {
        let got = match agent {
            "claude" => claude(),
            "codex" => limits::ask_codex("model/list").map(|v| codex(&v)).unwrap_or_default(),
            "agy" => agy(&output("agy", &["--log-file", "/dev/null", "models"])),
            "opencode" | "kilo" => {
                let l = opencode(&output(agent, &["models", "--verbose"]));
                // Version 2 has only the names there. The rest comes from its own server.
                if l.is_empty() { opencode_2(&serde_json::from_str(&output(agent, &["api", "model.list"])).unwrap_or_default()) } else { l }
            }
            "grok" => limits::ask_grok().map(|v| grok(&v)).unwrap_or_default(),
            _ => hermes(),
        };
        if !got.is_empty() {
            lists.lock().unwrap().insert(agent.into(), (Instant::now(), got));
            send(Msg::Models);
        }
    });
}

fn output(name: &str, args: &[&str]) -> String {
    let mut c = limits::program(name);
    c.args(args);
    // It has more models with a key, and only looks whether there is one. The real one stays in the vault.
    if let Some(var) = crate::safe::variable(name) {
        c.env(var, "vault").args(crate::host::alone(name));
    }
    limits::run(c, "", 25).unwrap_or_default()
}

fn model(id: &str, name: &str, by: &str, efforts: &[&str]) -> Model {
    Model { id: id.into(), name: name.into(), by: by.into(), efforts: efforts.iter().map(|e| e.to_string()).collect(), extras: vec![] }
}

/// Claude Code has no list to ask for. These names always mean the newest version of each.
fn claude() -> Vec<Model> {
    [("fable", "Fable"), ("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku")].map(|(i, n)| Model { extras: vec![Extra::Ultracode], ..model(i, n, "", &LEVELS) }).into()
}

fn codex(v: &Value) -> Vec<Model> {
    let l = v["data"].as_array().cloned().unwrap_or_default();
    l.iter()
        .filter(|m| m["hidden"] != true)
        .filter_map(|m| {
            // "persistent" is a way of working with a command of its own, not a level.
            let (on, e): (Vec<&str>, Vec<&str>) = m["supportedReasoningEfforts"].as_array()?.iter().filter_map(|e| e["reasoningEffort"].as_str()).partition(|e| *e == "persistent");
            let fast = m["serviceTiers"].as_array().is_some_and(|l| l.iter().any(|t| t["name"] == "Fast"));
            let extras = [(fast, Extra::Fast), (!on.is_empty(), Extra::Persistent)].into_iter().filter(|x| x.0).map(|x| x.1).collect();
            Some(Model { extras, ..model(m["model"].as_str()?, m["displayName"].as_str()?, "", &e) })
        })
        .collect()
}

/// One line for each model and level: "gemini-4-neon-high<tab>Gemini Neon (High)".
fn agy(t: &str) -> Vec<Model> {
    let mut out: Vec<Model> = vec![];
    for (id, name) in t.lines().filter_map(|l| l.trim().split_once('\t')) {
        let cut = name.trim().strip_suffix(')').and_then(|n| n.rsplit_once(" (")).map(|(n, e)| (n, e.to_lowercase()));
        let Some((name, e)) = cut.filter(|(_, e)| LEVELS.contains(&e.as_str()) && id.ends_with(&format!("-{e}"))) else {
            out.push(model(id, name.trim(), "", &[]));
            continue;
        };
        let id = &id[..id.len() - e.len() - 1];
        match out.iter_mut().find(|m| m.id == id) {
            Some(m) => m.efforts.push(e),
            None => out.push(model(id, name, "", &[&e])),
        }
    }
    for m in &mut out {
        m.efforts.sort_by_key(|e| LEVELS.iter().position(|l| l == e));
    }
    out
}

/// A line with the id, then the model as JSON over several lines.
fn opencode(t: &str) -> Vec<Model> {
    let mut out = vec![];
    let mut rest = t;
    while let Some(i) = rest.find("\n{") {
        let mut s = serde_json::Deserializer::from_str(&rest[i + 1..]).into_iter::<Value>();
        let Some(Ok(v)) = s.next() else { break };
        rest = &rest[i + 1 + s.byte_offset()..];
        let e: Vec<&str> = v["variants"].as_object().map_or(vec![], |o| o.keys().map(String::as_str).collect());
        if let (Some(id), Some(name), Some(by)) = (v["id"].as_str(), v["name"].as_str(), v["providerID"].as_str()) {
            let mut m = model(id, name, by, &e);
            m.efforts.sort_by_key(|e| LEVELS.iter().position(|l| l == e).map_or(0, |n| n + 1));
            out.push(m);
        }
    }
    out
}

fn opencode_2(v: &Value) -> Vec<Model> {
    let l = v["data"].as_array().map_or(&[][..], Vec::as_slice);
    l.iter()
        .filter(|m| m["enabled"] != false)
        .filter_map(|m| {
            let e: Vec<&str> = m["variants"].as_array().map_or(vec![], |v| v.iter().filter_map(|e| e["id"].as_str()).collect());
            let mut m = model(m["id"].as_str()?, m["name"].as_str()?, m["providerID"].as_str()?, &e);
            m.efforts.sort_by_key(|e| LEVELS.iter().position(|l| l == e).map_or(0, |n| n + 1));
            Some(m)
        })
        .collect()
}

/// What Grok says about itself has its models in it, with the levels of each and what else can be set.
fn grok(v: &Value) -> Vec<Model> {
    let l = v["_meta"]["modelState"]["availableModels"].as_array().map_or(&[][..], Vec::as_slice);
    l.iter()
        .filter_map(|m| {
            let more = &m["_meta"];
            let e: Vec<&str> = more["reasoningEfforts"].as_array().map_or(vec![], |l| l.iter().filter_map(|e| e["value"].as_str()).collect());
            let fast = more["modelOptions"].as_array().is_some_and(|l| l.iter().any(|o| o["id"] == "fast"));
            Some(Model { extras: if fast { vec![Extra::Fast] } else { vec![] }, ..model(m["modelId"].as_str()?, m["name"].as_str()?, "", &e) })
        })
        .collect()
}

/// Hermes keeps a list for each provider, and says in its settings which one it uses.
fn hermes() -> Vec<Model> {
    let dir = std::env::var_os("HERMES_HOME").map(PathBuf::from).unwrap_or_else(|| config::home().join(".hermes"));
    let set = std::fs::read_to_string(dir.join("config.yaml")).unwrap_or_default();
    let list = std::fs::read_to_string(dir.join("cache/model_catalog.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    hermes_list(&set, &list)
}
fn hermes_list(set: &str, list: &Value) -> Vec<Model> {
    let block = set.lines().skip_while(|l| !l.starts_with("model:")).skip(1).take_while(|l| l.starts_with([' ', '#']));
    let of = |k: &str| block.clone().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix(':')).map(|v| v.trim().trim_matches(['"', '\'']).to_string()).unwrap_or_default();
    let (own, by) = (of("default"), of("provider"));
    let mut ids: Vec<&str> = list["providers"][by.as_str()]["models"].as_array().map_or(vec![], |l| l.iter().filter_map(|m| m["id"].as_str()).collect());
    if !own.is_empty() && !ids.contains(&own.as_str()) {
        ids.insert(0, &own);
    }
    ids.into_iter().map(|i| model(i, i.rsplit('/').next().unwrap_or(i), "", &HERMES)).collect()
}

// ── What a session uses ──

pub fn watch(h: Host, agents: Agents, lists: Lists, send: Send) {
    std::thread::spawn(move || {
        let mut last: HashMap<String, Used> = HashMap::new();
        let mut notes: HashMap<String, Notes> = HashMap::new();
        let mut records: HashMap<String, context::Codex> = HashMap::new();
        let mut fulls: HashMap<String, Full> = HashMap::new();
        let mut talks: HashMap<String, PathBuf> = HashMap::new();
        loop {
            let list = agents.lock().unwrap().clone();
            last.retain(|id, _| list.iter().any(|a| a.0 == *id));
            notes.retain(|id, _| list.iter().any(|a| a.0 == *id));
            records.retain(|id, _| list.iter().any(|a| a.0 == *id));
            fulls.retain(|id, _| list.iter().any(|a| a.0 == *id));
            talks.retain(|id, _| list.iter().any(|a| a.0 == *id));
            for (id, agent) in list {
                let Some(agent) = known(&agent) else { continue };
                load(&lists, agent, &send);
                let (mut now, full) = if agent == "claude" {
                    let n = notes.entry(id.clone()).or_default();
                    let now = n.look(&h, &id);
                    if let Some(p) = n.pick.take() {
                        send(Msg::Picked(id.clone(), p));
                    }
                    (now, n.full)
                } else {
                    let list = of(&lists, agent);
                    let t = if list.is_empty() { String::new() } else { screen(&h, &id) };
                    let own = if agent == "codex" { records.entry(id.clone()).or_default().look(|| context::record(&h.front(&id).unwrap_or_default())) } else { None };
                    let used = match agent {
                        "opencode" | "kilo" => in_box(&t, &list),
                        "grok" => on_edge(&t, &list).or_else(|| on_screen(&t, &list)),
                        _ => on_screen(&t, &list),
                    };
                    (used, own.or_else(|| if agent == "grok" { context::grok(&t) } else { context::on_screen(&t) }))
                };
                let talk = if agent == "claude" { notes.get(&id).and_then(|n| n.talk.clone()) } else { records.get(&id).and_then(|r| r.file.clone()) };
                if let Some(t) = talk {
                    if talks.insert(id.clone(), t.clone()).is_some_and(|old| old != t) {
                        send(Msg::Anew(id.clone()));
                    }
                }
                if fulls.get(&id) != full.as_ref() {
                    match full {
                        Some(f) => fulls.insert(id.clone(), f),
                        None => fulls.remove(&id),
                    };
                    send(Msg::Full(id.clone(), full));
                }
                if let Some(u) = now.as_mut().filter(|_| agent == "hermes") {
                    // It does not show its effort. This is the one it was started with.
                    u.effort = match last.get(&id) {
                        Some(l) => l.effort.clone(),
                        None => h.front(&id).and_then(|f| last::value(&procs::args(*f.first()?), "--reasoning")).unwrap_or_default(),
                    };
                }
                if let Some(u) = now.filter(|u| last.get(&id) != Some(u)) {
                    last.insert(id.clone(), u.clone());
                    send(Msg::Used(id, u));
                }
            }
            std::thread::sleep(Duration::from_millis(1500));
        }
    });
}

pub fn of(lists: &Lists, agent: &str) -> Vec<Model> {
    lists.lock().unwrap().get(agent).map_or(vec![], |l| l.1.clone())
}

fn screen(h: &Host, id: &str) -> String {
    h.screen(id)
}

/// The number of the conversation that Claude Code has open in this process.
pub fn conversation(pid: i32) -> Option<String> {
    let me: Value = serde_json::from_str(&std::fs::read_to_string(claude_dir().join(format!("sessions/{pid}.json"))).ok()?).ok()?;
    me["sessionId"].as_str().map(String::from)
}

/// Most agents show it at the foot of their screen: "Gemini Neon · low", "GPT-6-Luna high fast · ~/app".
fn on_screen(t: &str, list: &[Model]) -> Option<Used> {
    let rows: Vec<&str> = t.lines().map(str::trim).filter(|l| l.chars().any(char::is_alphanumeric)).collect();
    // Codex lists "GPT-6.3-Astra" and shows "GPT-6.3 Astra".
    let even = |t: &str| t.replace('-', " ");
    rows.iter().rev().take(5).find_map(|row| {
        let mut hit: Option<(&Model, usize)> = None;
        for m in list {
            let Some(i) = even(row).find(&even(&m.name)) else { continue };
            let end = i + m.name.len();
            let free = |c: Option<char>| c.is_none_or(|c| c.is_whitespace() || c == '·');
            if free(row[..i].chars().next_back()) && free(row[end..].chars().next()) && hit.is_none_or(|h| h.0.name.len() < m.name.len()) {
                hit = Some((m, end));
            }
        }
        let (m, end) = hit?;
        let effort = row[end..].split([' ', '·', '(', ')']).map(str::to_lowercase).find(|w| m.efforts.contains(w)).unwrap_or_default();
        // Codex writes "low fast" or "persistent" right behind the model. What follows the dot is the folder.
        let on = |x: Extra, word: &str| m.extras.contains(&x) && row[end..].split('·').next().is_some_and(|t| t.split_whitespace().any(|w| w.eq_ignore_ascii_case(word)));
        Some(Used { model: m.name.clone(), effort, fast: on(Extra::Fast, "fast"), persistent: on(Extra::Persistent, "persistent"), ..Default::default() })
    })
}

/// OpenCode shows it in its input box: "┃  Build · Claude Sonnet 5.5 Anthropic · low". Elsewhere on its screen may stand the
/// models of older answers, or its whole list.
fn in_box(t: &str, list: &[Model]) -> Option<Used> {
    on_screen(t.lines().rev().find(|l| l.trim_start().starts_with('┃') && l.contains(" · "))?, list)
}

/// What Grok writes into the lower edge of its input box: "╰──── Grok 4.7 (high) · Fast · plan ─╯".
pub fn edge(line: &str) -> Option<std::str::Split<'_, &'static str>> {
    // At its left may be a list of sessions.
    let t = line.trim().strip_suffix('╯')?.rsplit_once('╰')?.1.trim_matches(['─', ' ']);
    (!t.is_empty()).then(|| t.split(" · "))
}
fn on_edge(t: &str, list: &[Model]) -> Option<Used> {
    let mut l = t.lines().rev().find_map(edge)?;
    let first = l.next()?;
    let (name, effort) = first.strip_suffix(')').and_then(|t| t.rsplit_once(" (")).unwrap_or((first, ""));
    let m = list.iter().find(|m| m.name.eq_ignore_ascii_case(name))?;
    let effort = match effort.trim().to_lowercase().as_str() {
        "extra high" => "xhigh".into(),
        e => e.into(),
    };
    Some(Used { model: m.name.clone(), effort, fast: m.extras.contains(&Extra::Fast) && l.any(|w| w.eq_ignore_ascii_case("Fast")), ..Default::default() })
}

/// What a command of Claude Code answers begins with this in the record.
const SAID: &str = "<local-command-stdout>";

/// Claude Code writes the model and the effort of every answer into the record of a conversation.
#[derive(Default)]
struct Notes {
    pid: Option<(i32, Instant)>,
    /// The conversation that is open. Its record is only there once something was said.
    talk: Option<PathBuf>,
    file: PathBuf,
    read: u64,
    model: String,
    effort: String,
    ultra: bool,
    /// An effort picked in the session stays when the model changes.
    picked: bool,
    /// The last pick that is meant for new sessions too, until it is passed on.
    pick: Option<Last>,
    /// What the last answer took up.
    used: u64,
    full: Option<Full>,
}

fn claude_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| config::home().join(".claude"))
}

impl Notes {
    fn look(&mut self, h: &Host, id: &str) -> Option<Used> {
        if self.pid.is_none_or(|p| p.1.elapsed() > Duration::from_secs(15)) {
            let pid = *h.front(id)?.first()?;
            if self.pid.is_none_or(|p| p.0 != pid) {
                self.begin(&procs::args(pid));
            }
            self.pid = Some((pid, Instant::now()));
        }
        let dir = claude_dir();
        let name = format!("{}.jsonl", conversation(self.pid?.0)?);
        self.talk = Some(PathBuf::from(&name));
        if !self.file.ends_with(&name) {
            // A new conversation goes on with what was picked before.
            match std::fs::read_dir(dir.join("projects")).ok()?.flatten().map(|d| d.path().join(&name)).find(|p| p.is_file()) {
                Some(p) => (self.file, self.read, self.used, self.full) = (p, 0, 0, None),
                None => (self.used, self.full) = (0, None),
            }
        }
        if let Some(t) = self.more() {
            let set = settings();
            self.take(&t, &set);
            self.full = (self.used > 0).then(|| context::claude(self.used, &self.model, &set));
        }
        if self.model.is_empty() {
            // There was no answer yet.
            let set = settings();
            self.model = title(set["model"].as_str().unwrap_or("opus"));
            if !self.picked {
                self.effort = saved(&set, &self.model);
            }
        }
        Some(Used { model: self.model.clone(), effort: self.effort.clone(), ultra: self.ultra, ..Default::default() })
    }

    /// What the command that started it says goes before the settings.
    fn begin(&mut self, args: &[String]) {
        *self = Self { ultra: last::is_ultra(args), ..Self::default() };
        if let Some(e) = last::value(args, "--effort") {
            (self.effort, self.picked) = (e, true);
        }
    }

    /// The whole lines that were added since the last look. A long record is only read from near its end.
    fn more(&mut self) -> Option<String> {
        let mut f = std::fs::File::open(&self.file).ok()?;
        let len = f.metadata().ok()?.len();
        if len < self.read {
            self.read = 0;
        }
        if len == self.read {
            return None;
        }
        let from = self.read.max(len.saturating_sub(6 << 20));
        f.seek(SeekFrom::Start(from)).ok()?;
        let mut b = vec![];
        f.take(len - from).read_to_end(&mut b).ok()?;
        let end = b.iter().rposition(|c| *c == b'\n')? + 1;
        self.read = from + end as u64;
        Some(String::from_utf8_lossy(&b[..end]).into_owned())
    }

    fn take(&mut self, t: &str, set: &Value) {
        for l in t.lines().filter(|l| ["\"assistant\"", "\"compact_boundary\"", SAID].iter().any(|w| l.contains(w))) {
            let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
            if v["isSidechain"] == true {
                continue;
            }
            if v["type"] == "assistant" {
                let id = v["message"]["model"].as_str().unwrap_or("");
                if id.starts_with("claude") {
                    self.model = title(id);
                    self.effort = v["effort"].as_str().unwrap_or("").into();
                    self.used = context::of_answer(&v["message"]["usage"]);
                }
                continue;
            }
            if v["subtype"] == "compact_boundary" {
                // How much is left of it shows with the next answer.
                self.used = v["compactMetadata"]["postTokens"].as_u64().unwrap_or(0);
                continue;
            }
            let Some(said) = v["message"]["content"].as_str().or(v["content"].as_str()).and_then(|c| c.strip_prefix(SAID)) else { continue };
            let word = |t: &str| t.trim_start_matches(['`', ' ']).chars().take_while(char::is_ascii_alphanumeric).collect::<String>();
            // Whether new sessions are to have it too. A pick for one session only is not, but for the highest effort
            // and for Ultracode there is no other way.
            let mut keep = false;
            if let Some(m) = said.strip_prefix("Set model to ") {
                let name = m.trim_start_matches('`').split(['`', '(']).next().unwrap_or("").split(" and ").next().unwrap_or("").trim();
                self.model = title(name);
                let with = m.split(" with ").nth(1).map(word).filter(|w| LEVELS.contains(&w.as_str()));
                match with {
                    Some(e) => (self.effort, self.picked, keep) = (e, true, m.contains("saved as your default")),
                    None if !self.picked => self.effort = saved(set, &self.model),
                    None => {}
                }
            } else if let Some(e) = said.strip_prefix("Set effort level to ") {
                (self.effort, self.picked) = (word(e), true);
                keep = self.effort == "max" || e.contains("(saved");
            } else if said.starts_with("Effort level set to auto") {
                (self.effort, self.picked, keep) = (String::new(), true, true);
            } else if !said.starts_with("Ultracode o") {
                continue;
            }
            if let Some(on) = said.split("Ultracode ").skip(1).map(word).find(|w| w == "on" || w == "off") {
                (self.ultra, keep) = (on == "on", true);
            }
            if keep {
                self.pick = Some(Last { effort: self.effort.clone(), ultra: self.ultra, at: v["timestamp"].as_str().unwrap_or("").into(), ..Default::default() });
            }
        }
    }
}

fn settings() -> Value {
    std::fs::read_to_string(claude_dir().join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// "claude-opus-5-6" becomes "Opus 5.6", "opus" becomes "Opus".
pub fn title(id: &str) -> String {
    let id = id.split('[').next().unwrap_or(id);
    let Some(rest) = id.strip_prefix("claude-") else { return label(id) };
    let mut p = rest.split('-').filter(|w| w.len() < 8);
    let name = label(p.next().unwrap_or(""));
    let version = p.collect::<Vec<_>>().join(".");
    if version.is_empty() { name } else { format!("{name} {version}") }
}

/// The level that the settings hold for a model, otherwise the one that Claude Code starts with.
fn saved(set: &Value, name: &str) -> String {
    let own = set["modelSettings"].as_object().and_then(|o| o.iter().rev().find(|(k, _)| title(k) == name).and_then(|(_, v)| v["effortLevel"].as_str()));
    own.unwrap_or("medium").into()
}

// ── Changing it ──

/// One change at a time, so that the keys of two never mix.
static TURN: Mutex<()> = Mutex::new(());

/// Gives a session another model, another effort or both. `whole` says that the model changes too.
pub fn change(h: &Host, id: &str, agent: &str, m: &Model, effort: &str, fast: bool, whole: bool) -> Result<(), String> {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let say = |t: String| h.ask("prompt", json!({"id": id, "text": t})).map(|_| ());
    match agent {
        "claude" => {
            // While it asks whether to switch, Enter would say yes.
            let asks = |h: &Host| ["Switch model?", "Change effort level?"].iter().any(|q| screen(h, id).lines().any(|l| l.trim() == *q));
            let from = Instant::now();
            while asks(h) {
                if from.elapsed() > Duration::from_secs(30) {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(300));
            }
            say(if whole { format!("/model {}", m.id) } else { format!("/effort {effort}") })?;
            // The question comes a moment later, and what was picked next has to wait for it.
            let from = Instant::now();
            while from.elapsed() < Duration::from_millis(1500) && !asks(h) {
                std::thread::sleep(Duration::from_millis(150));
            }
            Ok(())
        }
        "codex" if effort.is_empty() => say(format!("/model {}", m.id)),
        "codex" => say(format!("/model {} --reasoning={effort}", m.id)),
        "agy" if effort.is_empty() => say(format!("/model {}", m.id)),
        "agy" => say(format!("/model {}-{effort}", m.id)),
        "grok" if whole => say(grok_to(m, effort, fast)),
        "grok" => say(format!("/effort {effort}")),
        "hermes" if whole => say(format!("/model {} --session", m.id)),
        "hermes" => say(format!("/reasoning {effort}")),
        _ => by_hand(h, id, agent, m, effort, whole),
    }
}

/// Grok asks for the speed in a list of its own, unless the command says it.
fn grok_to(m: &Model, effort: &str, fast: bool) -> String {
    let speed = if m.extras.contains(&Extra::Fast) { format!("[fast={fast}]") } else { String::new() };
    format!("/model {}{speed} {effort}", m.id).trim_end().into()
}

/// Turns something on or off that an agent has beside its levels.
pub fn turn(h: &Host, id: &str, agent: &str, m: &Model, x: Extra, on: bool) -> Result<(), String> {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    if agent == "grok" {
        // The effort stays as it is.
        return h.ask("prompt", json!({"id": id, "text": grok_to(m, "", on)})).map(|_| ());
    }
    let word = match x {
        Extra::Ultracode if on => "/effort ultracode on",
        Extra::Ultracode => "/effort ultracode off",
        Extra::Fast => "/fast",
        Extra::Persistent => "/persistent",
    };
    // The commands of Codex only turn it over, so what it shows right now decides.
    if x != Extra::Ultracode && on_screen(&screen(h, id), std::slice::from_ref(m)).is_none_or(|u| u.has(x) == on) {
        return Ok(());
    }
    h.ask("prompt", json!({"id": id, "text": word}))?;
    if x != Extra::Ultracode {
        // The next one looks at the screen again, which needs a moment to show this.
        let from = Instant::now();
        while from.elapsed() < Duration::from_secs(2) && on_screen(&screen(h, id), std::slice::from_ref(m)).is_none_or(|u| u.has(x) != on) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}

/// OpenCode and Kilo have no command for it. Their own list is opened, and the row picked that really is this model:
/// the first one it finds may be a newer version.
fn by_hand(h: &Host, id: &str, agent: &str, m: &Model, effort: &str, whole: bool) -> Result<(), String> {
    let put = |t: &str| h.ask("text", json!({"id": id, "text": t}));
    let press = |k: &[&str]| h.ask("keys", json!({"id": id, "keys": k}));
    let wait = |ok: &dyn Fn(&str) -> bool| {
        (0..30).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            ok(&screen(h, id))
        })
    };
    let one = std::slice::from_ref(m);
    let label = if agent == "kilo" { "Kilo" } else { "OpenCode" };
    let miss = || format!("{label}: {}?", m.name);
    if whole {
        put("/models")?;
        std::thread::sleep(Duration::from_millis(500));
        press(&["enter"])?;
        if !wait(&|t| t.contains("Select model")) {
            return Err(miss());
        }
        put(&m.name)?;
        if !wait(&|t| row_of(t, m).is_some()) {
            press(&["esc"])?;
            return Err(miss());
        }
        std::thread::sleep(Duration::from_millis(250));
        let Some(n) = row_of(&screen(h, id), m) else {
            press(&["esc"])?;
            return Err(miss());
        };
        for _ in 0..n {
            press(&["down"])?;
            std::thread::sleep(Duration::from_millis(40));
        }
        press(&["enter"])?;
        // It may ask for the effort next.
        if wait(&|t| t.contains("Select variant") || (!t.contains("Select model") && in_box(t, one).is_some())) {
            std::thread::sleep(Duration::from_millis(250));
            if screen(h, id).contains("Select variant") {
                press(&["esc"])?;
            }
        }
        if !wait(&|t| in_box(t, one).is_some()) {
            return Err(miss());
        }
    }
    if effort.is_empty() || !m.efforts.iter().any(|e| e == effort) {
        return Ok(());
    }
    let there = |t: &str| in_box(t, one).is_some_and(|u| u.effort == effort);
    for _ in 0..m.efforts.len() + 2 {
        if there(&screen(h, id)) {
            return Ok(());
        }
        // Ctrl T
        put("\x14")?;
        std::thread::sleep(Duration::from_millis(250));
    }
    if there(&screen(h, id)) { Ok(()) } else { Err(miss()) }
}

/// How many rows below the first result of the open list this model stands.
fn row_of(t: &str, m: &Model) -> Option<usize> {
    // What stands to the left and right of the list belongs to the conversation behind it.
    let title = t.lines().find(|l| l.contains("Select model"))?;
    let cols = |s: &str| s.chars().map(|c| c.width().unwrap_or(0)).sum::<usize>();
    let from = cols(&title[..title.find("Select model")?]).saturating_sub(4);
    let to = title.rfind("esc").map_or(usize::MAX, |i| cols(&title[..i]) + 6);
    let inside = |l: &str| {
        let mut x = 0;
        l.chars().filter(|c| { let at = x; x += c.width().unwrap_or(0); (from..to).contains(&at) }).collect::<String>()
    };
    let all: Vec<String> = t.lines().skip_while(|l| !l.contains("Select model")).skip(1).map(inside).collect();
    let mut rows = all.iter().map(String::as_str).filter(|l| !l.trim_matches([' ', '┃', '│']).is_empty());
    // The first one holds what was typed.
    rows.next().filter(|l| l.contains(m.name.as_str()))?;
    let l: Vec<&str> = rows.take_while(|l| !l.contains("Connect provider") && !l.contains("Connect an integration")).collect();
    let is = |l: &str| l.find(m.name.as_str()).is_some_and(|i| (l[..i].ends_with("  ") || l[..i].ends_with("● ")) && (l[i + m.name.len()..].starts_with("  ") || l[i + m.name.len()..].is_empty()));
    let by = m.by.to_lowercase();
    l.iter().position(|l| is(l) && l.to_lowercase().split_whitespace().any(|w| w == by)).or_else(|| {
        let mut all = l.iter().enumerate().filter(|l| is(l.1));
        let one = all.next();
        // Two of the same name from sources that cannot be told apart are not guessed at.
        one.filter(|_| all.next().is_none()).map(|l| l.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_lists() {
        let v = json!({"data": [{"model": "gpt-6-luna", "displayName": "GPT-6-Luna", "hidden": false, "supportedReasoningEfforts": [{"reasoningEffort": "low"}, {"reasoningEffort": "persistent"}]}, {"model": "x", "displayName": "X", "hidden": true, "supportedReasoningEfforts": []}]});
        assert_eq!(codex(&v), [Model { extras: vec![Extra::Persistent], ..model("gpt-6-luna", "GPT-6-Luna", "", &["low"]) }]);
        let v = json!({"data": [{"model": "a", "displayName": "A", "supportedReasoningEfforts": [], "serviceTiers": [{"id": "priority", "name": "Fast"}]}, {"model": "b", "displayName": "B", "supportedReasoningEfforts": []}]});
        assert_eq!(codex(&v).into_iter().map(|m| m.extras).collect::<Vec<_>>(), [vec![Extra::Fast], vec![]]);
        let t = "Fetching available models...\ngemini-4-neon-high\tGemini Neon (High)\ngemini-4-neon-xhigh\tGemini Neon (XHigh)\ngemini-4-neon-low\tGemini Neon (Low)\ngemini-pro-orchestrator-neon\tOrchestrator (Neon)\n";
        assert_eq!(agy(t), [model("gemini-4-neon", "Gemini Neon", "", &["low", "high", "xhigh"]), model("gemini-pro-orchestrator-neon", "Orchestrator (Neon)", "", &[])]);
        let t = "opencode/a\n{\n  \"id\": \"a\",\n  \"providerID\": \"opencode\",\n  \"name\": \"A 1\",\n  \"variants\": {\"max\": {}, \"low\": {}}\n}\nopencode/b\n{\n  \"id\": \"b\", \"providerID\": \"opencode\", \"name\": \"B\"\n}\n";
        assert_eq!(opencode(t), [model("a", "A 1", "opencode", &["low", "max"]), model("b", "B", "opencode", &[])]);
        let v = json!({"location": {}, "data": [{"id": "a", "name": "A 1", "providerID": "opencode", "enabled": true, "variants": [{"id": "max"}, {"id": "none"}, {"id": "low"}]}, {"id": "b", "name": "B", "providerID": "x", "enabled": false, "variants": []}]});
        assert_eq!(opencode_2(&v), [model("a", "A 1", "opencode", &["none", "low", "max"])]);
        let l = json!({"providers": {"openrouter": {"models": [{"id": "openai/gpt-6-luna"}]}}});
        let h = hermes_list("x: 1\nmodel:\n  default: own/tiny\n  provider: openrouter\nagent:\n  provider: no\n", &l);
        assert_eq!(h.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["tiny", "gpt-6-luna"]);
    }

    #[test]
    fn sees_what_is_used() {
        let l = [model("a", "GPT-6-Luna", "", &["low", "high"]), model("b", "Gemini Neon", "", &["low"]), model("c", "Claude Sonnet 5", "anthropic", &["low"]), model("d", "Claude Sonnet 5.5", "anthropic", &["low"])];
        let see = |t: &str| on_screen(t, &l).map(|u| (u.model, u.effort));
        let is = |m: &str, e: &str| Some((m.to_string(), e.to_string()));
        assert_eq!(see("text\n› Ask\n────\n  GPT-6-Luna high fast · /tmp/low\n  ← for agents"), is("GPT-6-Luna", "high"));
        assert_eq!(see("? for shortcuts              Gemini Neon · low\n"), is("Gemini Neon", "low"));
        assert_eq!(see("┃  Build · Claude Sonnet 5.5 Anthropic · low\n╹▀▀▀\n  tab agents"), is("Claude Sonnet 5.5", "low"));
        assert_eq!(see("┃  Build · Claude Sonnet 5 Anthropic\n"), is("Claude Sonnet 5", ""));
        assert_eq!(see("Gemini Neon · low\n1\n2\n3\n4\n5\n6"), None);
    }

    #[test]
    fn sees_what_is_turned_on() {
        let l = [Model { extras: vec![Extra::Fast, Extra::Persistent], ..model("a", "GPT-6.3-Astra", "", &["low", "high"]) }, model("b", "GPT-6-Luna", "", &["low"])];
        let see = |t: &str| on_screen(t, &l).map(|u| (u.effort.clone(), u.fast, u.persistent, u.short()));
        let is = |e: &str, fast: bool, on: bool, short: &str| Some((e.to_string(), fast, on, short.to_string()));
        assert_eq!(see("GPT-6.3 Astra low · ~/app"), is("low", false, false, "Low"));
        assert_eq!(see("GPT-6.3 Astra low fast · ~/app"), is("low", true, false, "Low · Fast"));
        assert_eq!(see("GPT-6.3 Astra persistent · ~"), is("", false, true, "Persistent"));
        // A folder may be called like that, and a model without it has none.
        assert_eq!(see("GPT-6.3 Astra low · ~/my fast persistent app"), is("low", false, false, "Low"));
        assert_eq!(see("GPT-6-Luna low fast · ~"), is("low", false, false, "Low"));
        let u = Used { effort: "high".into(), ..Default::default() }.with(Extra::Ultracode, true);
        assert!(u.has(Extra::Ultracode) && u.short() == "High · Ultracode" && u.with(Extra::Ultracode, false).short() == "High");
    }

    #[test]
    fn grok_tells_all_of_it_and_takes_it_in_one_command() {
        let v = json!({"_meta": {"modelState": {"currentModelId": "grok-4.7", "availableModels": [
            {"modelId": "default", "name": "Auto", "_meta": {"totalContextTokens": 256000}},
            {"modelId": "grok-4.7", "name": "Grok 4.7", "_meta": {"reasoningEfforts": [{"id": "low", "value": "low"}, {"id": "xhigh", "value": "xhigh"}], "modelOptions": [{"id": "fast", "kind": "boolean"}]}}]}}});
        let l = grok(&v);
        assert_eq!((l.len(), l[0].name.as_str(), l[0].efforts.len(), l[0].extras.len()), (2, "Auto", 0, 0));
        assert_eq!((l[1].id.as_str(), l[1].efforts.as_slice(), l[1].extras.as_slice()), ("grok-4.7", ["low".to_string(), "xhigh".into()].as_slice(), [Extra::Fast].as_slice()));
        assert!(grok(&Value::Null).is_empty());
        let at = |t: &str| on_edge(&format!("  Switched to Auto\n  ╭──────────╮\n  │ ❯ Auto   │\n  ╰─────{t}─╯\n\n  Shift+Tab:mode"), &l);
        let used = |model: &str, effort: &str, fast| Some(Used { model: model.into(), effort: effort.into(), fast, ..Default::default() });
        assert_eq!(at(" Grok 4.7 (xhigh) "), used("Grok 4.7", "xhigh", false));
        assert_eq!(at(" Grok 4.7 (Extra High) "), used("Grok 4.7", "xhigh", false));
        assert_eq!(at(" Grok 4.7 (low) · Fast · always-approve "), used("Grok 4.7", "low", true));
        assert_eq!(at(" Auto · plan "), used("Auto", "", false));
        assert_eq!((at(" Grok 4.6 (low) "), at("")), (None, None));
        assert_eq!(on_screen("Grok 4.7 (xhigh) · auto-review", &l), used("Grok 4.7", "xhigh", false));
        assert_eq!((known("cursor"), known("kilo"), known("grok")), (Some("grok"), Some("kilo"), Some("grok")));
        assert_eq!(grok_to(&l[1], "low", false), "/model grok-4.7[fast=false] low");
        assert_eq!((grok_to(&l[1], "", true), grok_to(&l[0], "", false)), ("/model grok-4.7[fast=true]".into(), "/model default".into()));
    }

    #[test]
    fn sees_what_opencode_uses_behind_its_list() {
        let l = [model("a", "Big Pickle", "opencode", &[]), model("b", "Iceman Free", "opencode", &["low", "max"])];
        let see = |t: &str| in_box(t, &l).map(|u| (u.model, u.effort));
        let list = "   Select model      esc\n   Iceman Free      Free\n   Big Pickle       Free\n   ctrl+a\n";
        assert_eq!(see(&format!("  ┃  Build · Iceman Free Personal / OpenCode · max\n  ╹▀▀▀\n{list}")), Some(("Iceman Free".into(), "max".into())));
        assert_eq!(see(&format!("     Build · Iceman Free · 7.0s\n  ┃  Buil{list}")), None);
    }

    #[test]
    fn follows_the_record_of_claude() {
        let mut n = Notes::default();
        let set = json!({"modelSettings": {"claude-sonnet-5-6": {"effortLevel": "high"}}});
        let said = |t: &str| json!({"type": "user", "message": {"content": format!("<local-command-stdout>{t}</local-command-stdout>")}}).to_string();
        let answer = |m: &str, e: &str| json!({"type": "assistant", "effort": e, "message": {"model": m}}).to_string();
        let mut after = |l: String| {
            n.take(&l, &set);
            (n.model.clone(), n.effort.clone())
        };
        let is = |m: &str, e: &str| (m.to_string(), e.to_string());
        assert_eq!(after(answer("claude-opus-5-6", "xhigh")), is("Opus 5.6", "xhigh"));
        assert_eq!(after(said("Set model to `Sonnet 5.6` and saved as your default for new sessions")), is("Sonnet 5.6", "high"));
        assert_eq!(after(said("Set effort level to max (this session only): Maximum")), is("Sonnet 5.6", "max"));
        assert_eq!(after(said("Set model to `Fable 5.2 (default)` and saved")), is("Fable 5.2", "max"));
        assert_eq!(after(answer("<synthetic>", "")), is("Fable 5.2", "max"));
        assert_eq!(after(said("Effort level set to auto")), is("Fable 5.2", ""));
        assert_eq!(after(answer("claude-fable-5-2", "max")), is("Fable 5.2", "max"));
        // The same words in a message or in the output of a command mean nothing.
        assert_eq!(after(json!({"type": "user", "message": {"content": "say <local-command-stdout>Set model to `Haiku`"}}).to_string()), is("Fable 5.2", "max"));
        assert_eq!(title("claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert!(same(&model("opus", "Opus", "", &[]), "Opus 5.6") && !same(&model("x", "Claude Sonnet 5", "a", &[]), "Claude Sonnet 5 Fast"));
    }

    #[test]
    fn notes_what_was_picked_for_new_sessions() {
        let mut n = Notes::default();
        n.begin(&["claude", "--effort", "xhigh", "--settings", "{\"ultracode\":true}"].map(String::from));
        assert!((n.effort.as_str(), n.ultra, n.picked) == ("xhigh", true, true) && n.pick.is_none());
        let mut pick = |t: &str| {
            let l = json!({"type": "user", "timestamp": "2026-12-28T14:06:23.646Z", "message": {"content": format!("<local-command-stdout>{t}</local-command-stdout>")}});
            n.take(&l.to_string(), &json!({}));
            n.pick.take().map(|p| (p.effort, p.ultra, p.at.len()))
        };
        let is = |e: &str, ultra: bool| Some((e.to_string(), ultra, 24));
        assert_eq!(pick("Set effort level to high (saved as your default for new sessions): Comprehensive"), is("high", true));
        assert_eq!(pick("Set effort level to low (this session only): Quick"), None);
        assert_eq!(pick("Set effort level to max (this session only): Maximum"), is("max", true));
        assert_eq!(pick("Ultracode off. Effort stays max."), is("max", false));
        assert_eq!(pick("Set effort level to xhigh (saved as your default for new sessions): Deeper · Ultracode on"), is("xhigh", true));
        assert_eq!(pick("Set model to `Opus 5.6` and saved as your default for new sessions with `high` effort"), is("high", true));
        assert_eq!(pick("Set model to `Sonnet 5.6` for this session only with `low` effort"), None);
        assert_eq!(pick("Effort level set to auto"), is("", true));
        assert_eq!(pick("Kept model as `Opus 5.6`"), None);
    }

    #[test]
    fn finds_the_row_in_opencode() {
        let t = "   Select model                                esc\n\n   Claude Sonnet 5       \n\n   Claude Sonnet 5.5              Anthropic\n ┃ Claude Sonnet 5.6    Other\n   Claude Sonnet 5                Other\n ● Claude Sonnet 5                Anthropic\n\n   Connect provider ctrl+a\n";
        assert_eq!(row_of(t, &model("x", "Claude Sonnet 5", "anthropic", &[])), Some(3));
        assert_eq!(row_of(t, &model("x", "Claude Sonnet 5", "nobody", &[])), None);
        assert_eq!(row_of(t, &model("x", "Claude Sonnet 5.5", "nobody", &[])), None);
        // Version 2, with a conversation to both sides of the list.
        let line = |l: &str, mid: &str, r: &str| format!("{l:10}    {mid:52}{r}\n");
        let t = [
            line("12. The", "Select model                               esc", "of the sea"),
            line("goes on", "", "and on"),
            line("13. The", "B 2", "ends"),
            line("14. And", "", "another"),
            line("so", "A B 2                           Personal / Own", "B 2"),
            line("it", "B 2                             Personal / Own", "B 2"),
            line("15. It", "Connect an integration    Usage", "ends"),
        ]
        .concat();
        assert_eq!(row_of(&t, &model("x", "B 2", "own", &[])), Some(1));
    }
}
