//! One session: what herdr knows about it, its screen, and where it is in the window.

use crate::herdr::{Live, Pane, Status};
use crate::lang::{Lang, T};
use crate::models::Used;
use crate::runs::Run;
use crate::sounds::{self, Sound};
use crate::spring::{Rect, RectSpring, Spring};
use crate::term::{self, Screen};
use crate::os;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Hidden,
    Big,
    Small,
}

pub struct Shot {
    pub path: PathBuf,
    /// Row of the live screen it belongs to; None for pictures made here.
    pub row: Option<usize>,
    pub making: Option<u64>,
    pub shape: f32,
    pub at: Option<Rect>,
    pub o: Spring,
}

/// What Prompt Boost made of the message in the text field: it waits there for the user to read it.
pub struct Boosted {
    /// The user's own words. Empty once they were taken back.
    pub was: String,
    /// What was unclear.
    pub ask: String,
}

pub struct Session {
    pub pane: Pane,
    pub name: String,
    pub seen: bool,
    pub live: Option<Live>,
    pub gen: u64,
    pub tries: u8,
    /// The large terminal and the plain text of the small card.
    pub screen: Screen,
    pub fresh: bool,
    pub source: Screen,
    pub small: Screen,
    pub small_cols: usize,
    /// Rows hidden at the bottom because our own text field stands in for the agent's.
    pub end: usize,
    pub hide: usize,
    pub off: Spring,
    pub small_off: Spring,
    pub doing: Option<(String, String)>,
    pub question: Option<term::Question>,
    pub shots: Vec<Shot>,
    /// Commands of the agent that have not ended yet, and how far their line is there.
    pub runs: Vec<Run>,
    pub runs_o: Spring,
    /// Its model and effort, and what the user just picked, until the agent shows it.
    pub used: Option<Used>,
    /// How full its memory is.
    pub full: Option<crate::context::Full>,
    pub picked: Option<Used>,
    /// How many picks are on their way to the agent. Until the last one is there, what it shows may be an earlier one.
    pub sent: u32,
    /// It was picked while the agent works, which only shows it with its next task.
    pub held: bool,
    /// What it uses after a yes and after a no, in case the agent asks whether it really shall switch.
    pub wanted: Option<(Used, Used)>,
    /// Claude Code asks that while it still works.
    pub switch: bool,
    pub direct: bool,
    /// The user began with "/": the agent's own box is shown with its suggestions until it is empty again.
    /// 1 while the command is being typed, 2 after Enter.
    pub slash: u8,
    pub draft: String,
    pub boosted: Option<Boosted>,
    /// An error or a reached limit at the end of its text, and whether that is new. None before the first look.
    trouble: Option<Option<Sound>>,
    pub alarm: Option<Sound>,
    pub past: Vec<String>,
    pub back: usize,
    pub role: Role,
    pub r: RectSpring,
    pub o: Spring,
    /// 0 = large, 1 = small card.
    pub m: Spring,
    pub pop: Spring,
    pub gone: bool,
}

impl Session {
    pub fn new(pane: Pane) -> Self {
        let mut s = Self {
            pane: Pane::default(),
            name: String::new(),
            seen: false,
            live: None,
            gen: 0,
            tries: 0,
            screen: Screen::default(),
            fresh: true,
            source: Screen::default(),
            small: Screen::default(),
            small_cols: 0,
            end: 0,
            hide: 6,
            off: Spring::px(0.0, 210.0, 1.0),
            small_off: Spring::px(0.0, 210.0, 1.0),
            doing: None,
            question: None,
            shots: vec![],
            runs: vec![],
            runs_o: Spring::unit(0.0, 190.0, 1.0),
            used: None,
            full: None,
            picked: None,
            sent: 0,
            held: false,
            wanted: None,
            switch: false,
            direct: false,
            slash: 0,
            draft: String::new(),
            boosted: None,
            trouble: None,
            alarm: None,
            past: vec![],
            back: 0,
            role: Role::Hidden,
            r: RectSpring::new(Rect::default(), 150.0, 1.0),
            o: Spring::unit(0.0, 150.0, 1.0),
            m: Spring::unit(0.0, 190.0, 1.0),
            pop: Spring::unit(1.0, 320.0, 0.55),
            gone: false,
        };
        s.update(pane);
        s
    }
    pub fn id(&self) -> &str {
        &self.pane.pane_id
    }
    /// The agent in this session: the name of the user's own, or what herdr recognised.
    pub fn agent(&self) -> Option<&str> {
        self.pane.tokens.get(crate::herdr::OWN).map(String::as_str).or(self.pane.agent.as_deref())
    }
    pub fn cwd(&self) -> &str {
        self.pane.foreground_cwd.as_deref().or(self.pane.cwd.as_deref()).unwrap_or("/")
    }
    /// Takes over what herdr reports. Returns true when the state changed.
    pub fn update(&mut self, p: Pane) -> bool {
        let folder = p.foreground_cwd.as_deref().or(p.cwd.as_deref()).map(os::last).filter(|f| !f.is_empty()).unwrap_or("/").to_string();
        let own = |t: &str| {
            let l = t.trim().to_lowercase();
            // Titles that say nothing: the program's own name, a path, a shell prompt.
            let dull = ["claude", "claude code", "codex", "gemini", "antigravity", "opencode", "bash", "zsh", "fish"];
            l.len() > 2 && !dull.contains(&l.as_str()) && !l.contains('~') && !l.contains(os::SEPARATORS) && l != folder.to_lowercase()
        };
        let title = p.title.as_deref().or(p.terminal_title_stripped.as_deref()).filter(|t| p.agent.is_some() && own(t));
        self.name = p.label.as_deref().filter(|l| !l.is_empty()).or(title).map_or(folder.clone(), |t| t.trim().to_string());
        let changed = p.agent_status != self.pane.agent_status || p.agent != self.pane.agent;
        if p.agent_status != self.pane.agent_status {
            if self.pane.agent_status == Status::Blocked {
                self.unasked();
            }
            self.seen = false;
            self.pop.x = 0.4;
            if p.agent_status != Status::Blocked {
                self.question = None;
            }
            if p.agent_status == Status::Working {
                self.held = false;
            } else if self.busy() && !self.held {
                self.picked = None;
            }
        }
        self.pane = p;
        changed
    }
    /// The model and the effort to show.
    pub fn uses(&self) -> Used {
        if let Some((_, no)) = self.wanted.as_ref().filter(|_| self.asks()) {
            return no.clone();
        }
        self.picked.as_ref().or(self.used.as_ref()).cloned().unwrap_or_default()
    }
    pub fn status(&self) -> Status {
        match self.pane.agent_status {
            _ if self.switch => Status::Blocked,
            Status::Done if self.seen => Status::Idle,
            s => s,
        }
    }
    pub fn busy(&self) -> bool {
        self.pane.agent_status == Status::Working
    }
    /// The question about a rewritten message that waits in the text field. It can be empty.
    pub fn waiting(&self) -> Option<String> {
        self.boosted.as_ref().filter(|b| !b.was.is_empty() && !self.raw()).map(|b| b.ask.clone())
    }
    /// What Prompt Boost sees of the conversation: the last messages, and the end of the text.
    pub fn about(&self) -> String {
        let past = &self.past[self.past.len().saturating_sub(3)..];
        let mut out: String = past.iter().map(|p| format!("The user wrote: {}\n", p.chars().take(300).collect::<String>())).collect();
        let lines = (0..self.end.min(self.screen.rows)).map(|r| self.screen.line(r)).filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
        let from = lines.char_indices().rev().nth(1499).map_or(0, |c| c.0);
        if !lines.is_empty() {
            out += &format!("The end of the screen:\n{}", &lines[from..]);
        }
        out
    }
    /// Whether its text ends with an error or a reached limit.
    pub fn failed(&self) -> bool {
        self.trouble.flatten().is_some()
    }
    pub fn asks(&self) -> bool {
        self.switch || self.pane.agent_status == Status::Blocked
    }
    /// Keys go straight to the terminal: plain shells, or when the user wants it.
    pub fn raw(&self) -> bool {
        self.pane.agent.is_none() || self.direct || self.slash > 0
    }
    pub fn read(&mut self) {
        let s = if self.role == Role::Big && self.screen.rows > 0 { &self.screen } else { &self.source };
        let asked = self.switch;
        self.switch = self.busy() && (self.switch || self.picked.is_some()) && term::switches(s);
        self.question = if self.asks() { term::question(s) } else { None };
        self.doing = if self.busy() { term::doing(s) } else { None };
        // While it works it may still try again by itself.
        let trouble = if self.pane.agent.is_some() && !self.busy() { sounds::trouble(s, s.input_box().map_or(s.last_row(), |b| b.0)) } else { None };
        if self.trouble == Some(None) {
            self.alarm = trouble.or(self.alarm);
        }
        self.trouble = Some(trouble);
        if asked && !self.switch && self.busy() {
            self.unasked();
        }
    }
    /// The question went away without an answer from here, so what the agent shows counts.
    fn unasked(&mut self) {
        if self.wanted.take().is_some() {
            (self.picked, self.held) = (None, false);
        }
    }
    pub fn state(&self, l: Lang) -> String {
        match self.status() {
            Status::Blocked => l.t(T::asks).into(),
            Status::Done => l.t(T::done).into(),
            Status::Working => match &self.doing {
                None => l.t(T::working).into(),
                Some((tool, what)) => {
                    let file = what.split([',', ' ']).next().unwrap_or(what).rsplit(os::SEPARATORS).next().unwrap_or(what);
                    match tool.as_str() {
                        "Read" => format!("{} {file}", l.t(T::reads)),
                        "Update" | "Edit" | "Write" | "MultiEdit" | "Edited" | "Added" => format!("{} {file}", l.t(T::edits)),
                        "Grep" | "Glob" | "Search" | "Explored" | "WebSearch" | "Web Search" => format!("{} {what}", l.t(T::searches)),
                        // The command stands beside it already, with its time.
                        "Bash" | "Shell" | "Ran" | "Running" if !self.runs.is_empty() => l.t(T::working).into(),
                        "Bash" | "Shell" | "Ran" | "Running" => what.clone(),
                        _ => l.t(T::working).into(),
                    }
                }
            },
            _ if self.pane.agent.is_none() => l.t(T::shell).into(),
            _ => l.t(T::ready).into(),
        }
    }
}
