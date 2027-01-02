//! One session: what the server knows about it, its screen, and where it is in the window.

use crate::forms::{self, Question, Queue};
use crate::host::{Live, Pane, Status};
use crate::lang::{Lang, T};
use crate::models::Used;
use crate::parts::{Part, Place};
use crate::request::Request;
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
    /// Where the live terminal stands in what it keeps, how far the last scrolling moved it, and the bar for that.
    pub place: Place,
    pub went: i32,
    /// The first line in the picture that it has now. `place` may be ahead of it.
    pub first: usize,
    /// The line that it is on its way to, and the way there in lines. The picture follows that and is never far behind.
    pub aim: Option<usize>,
    pub glide: Option<Spring>,
    /// The line that was asked for, and the first one in sight for it. Several short parts are in sight at once, and
    /// then it is this one that counts.
    pub pick: Option<(usize, usize)>,
    pub parts: Vec<Part>,
    pub bar_o: Spring,
    /// The piece of the bar that is lit. On its way to another one it is in both.
    pub lit: Spring,
    /// How far the text field is there, which only the session in focus has, and the soft end of a text that goes on below.
    pub field_o: Spring,
    pub more_o: Spring,
    pub small_off: Spring,
    pub doing: Option<(String, String)>,
    pub question: Option<Question>,
    /// What programs in it ask, the first one first.
    pub requests: Vec<Request>,
    /// Whether it asks something that only its screen tells, and not its status.
    pub form: bool,
    /// Whether our card shows all of it, so that the terminal can end above it.
    pub card: bool,
    /// The room for its answers at its lower end, while the text field is somewhere else.
    pub below: f32,
    /// The question that was just answered, and when. It may stand there a moment longer.
    pub answered: Option<(Question, f64)>,
    /// What the agent hears after a no, once it listens again, and since when that waits.
    pub then: Option<(String, Vec<PathBuf>, f64)>,
    /// Messages that wait until the agent has time.
    pub queue: Option<Queue>,
    pub shots: Vec<Shot>,
    /// When another conversation began here.
    pub anew: f64,
    /// Commands of the agent that have not ended yet, and how far their line is there.
    pub runs: Vec<Run>,
    pub runs_o: Spring,
    /// Its model and effort, and what the user just picked, until the agent shows it.
    pub used: Option<Used>,
    /// Whether that comes from the agent that is there now, and not from one before it.
    pub known: bool,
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
    /// The user began with "/": the keys go to the agent, which lists its commands, until its box is empty again.
    /// 1 while the command is being typed, 2 after Enter.
    pub slash: u8,
    /// Meanwhile our text field shows what stands in the agent's box, and this is the screen without that box. None
    /// when the agent has put something else in its place.
    pub cut: Option<Screen>,
    /// The mode the agent says it works in.
    pub mode: Option<String>,
    /// What stood below its box when that was last empty.
    pub foot: Vec<String>,
    pub draft: String,
    pub boosted: Option<Boosted>,
    /// An error or a reached limit at the end of its text, and whether that is new. None before the first look.
    trouble: Option<Option<Sound>>,
    pub alarm: Option<Sound>,
    pub past: Vec<String>,
    pub back: usize,
    /// The last message it got from here.
    pub given: Option<Given>,
    /// When the user last interrupted it.
    pub stopped: f64,
    /// A message that stands in the agent's own box. It moves over into ours.
    pub left: Option<Left>,
    pub role: Role,
    pub r: RectSpring,
    pub o: Spring,
    /// 0 = large, 1 = small card.
    pub m: Spring,
    pub pop: Spring,
    pub gone: bool,
}

/// A message as the agent got it and as the user wrote it.
pub struct Given {
    pub sent: String,
    pub typed: String,
    pub hold: Vec<PathBuf>,
    /// It came from a button.
    pub quick: bool,
    pub at: f64,
}

pub struct Left {
    pub text: String,
    /// When it was seen first, or when it was last wiped.
    pub since: f64,
    pub tries: u8,
}
impl Left {
    /// The agent did not let go of it, so its box stays in sight.
    pub fn stuck(&self) -> bool {
        self.tries > 3
    }
}

/// A message without the notes that stand for a long text or a picture, like `[Pasted text #2 +9 lines]`.
pub fn without_notes(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(a) = ["[Pasted ", "[Image #"].iter().filter_map(|n| rest.find(n)).min() {
        let Some(b) = rest[a..].find(']') else { break };
        out.push_str(&rest[..a]);
        rest = &rest[a + b + 1..];
    }
    out + rest
}

/// How long the screen may take to show the new conversation, in seconds.
const ANEW: f64 = 3.0;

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
            place: Place::default(),
            went: 0,
            first: 0,
            aim: None,
            glide: None,
            pick: None,
            parts: vec![],
            bar_o: Spring::unit(0.0, 260.0, 1.0),
            lit: Spring::unit(0.0, 260.0, 1.0),
            field_o: Spring::unit(0.0, 200.0, 1.0),
            more_o: Spring::unit(0.0, 200.0, 1.0),
            small_off: Spring::px(0.0, 210.0, 1.0),
            doing: None,
            question: None,
            requests: vec![],
            form: false,
            card: false,
            below: 18.0,
            answered: None,
            then: None,
            queue: None,
            shots: vec![],
            anew: f64::MIN,
            runs: vec![],
            runs_o: Spring::unit(0.0, 190.0, 1.0),
            used: None,
            known: false,
            full: None,
            picked: None,
            sent: 0,
            held: false,
            wanted: None,
            switch: false,
            direct: false,
            slash: 0,
            cut: None,
            mode: None,
            foot: vec![],
            draft: String::new(),
            boosted: None,
            trouble: None,
            alarm: None,
            past: vec![],
            back: 0,
            given: None,
            stopped: -99.0,
            left: None,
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
        &self.pane.id
    }
    /// The agent in this session: the name of the user's own, or the one that was recognised.
    pub fn agent(&self) -> Option<&str> {
        self.pane.own.as_deref().or(self.pane.agent.as_deref())
    }
    pub fn cwd(&self) -> &str {
        if self.pane.cwd.is_empty() { "/" } else { &self.pane.cwd }
    }
    /// Takes over what the server reports. Returns true when the state changed.
    pub fn update(&mut self, p: Pane) -> bool {
        let folder = Some(os::last(&p.cwd)).filter(|f| !f.is_empty()).unwrap_or("/").to_string();
        let mut p = p;
        if matches!(p.agent.as_deref(), Some("grok" | "cursor")) {
            p.title = of_grok(&p.title, matches!(p.status, Status::Working | Status::Blocked)).unwrap_or(&self.name).to_string();
        }
        let own = |t: &str| {
            let l = t.trim().to_lowercase();
            // Titles that say nothing: the program's own name, a path, a shell prompt.
            let dull = ["claude", "claude code", "codex", "gemini", "antigravity", "opencode", "grok", "bash", "zsh", "fish"];
            l.len() > 2 && !dull.contains(&l.as_str()) && !l.contains('~') && !l.contains(os::SEPARATORS) && l != folder.to_lowercase()
        };
        self.name = if p.id == crate::web::ID { p.title.clone() } else if p.agent.is_some() && own(&p.title) { p.title.trim().to_string() } else { folder.clone() };
        let changed = p.status != self.pane.status || p.agent != self.pane.agent;
        self.known &= p.agent == self.pane.agent;
        if p.agent != self.pane.agent {
            self.mode = None;
        }
        if p.status != self.pane.status {
            if self.pane.status == Status::Blocked {
                self.unasked();
            }
            self.seen = false;
            self.pop.x = 0.4;
            if p.status != Status::Blocked && !self.form {
                self.question = None;
            }
            if p.status == Status::Working {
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
        if let Some((_, no)) = self.wanted.as_ref().filter(|_| self.agent_asks()) {
            return no.clone();
        }
        self.picked.as_ref().or(self.used.as_ref()).cloned().unwrap_or_default()
    }
    pub fn status(&self) -> Status {
        match self.pane.status {
            _ if self.switch || self.form || !self.requests.is_empty() => Status::Blocked,
            Status::Done if self.seen => Status::Idle,
            s => s,
        }
    }
    pub fn busy(&self) -> bool {
        self.pane.status == Status::Working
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
    /// Where the agent's own input box begins: there the terminal ends, because our text field stands in for it.
    pub fn end_of(&self, s: &Screen) -> Option<usize> {
        if self.agent_asks() {
            // The same with a question that our card shows.
            return forms::question(s).filter(|_| self.card).and_then(|q| q.top);
        }
        s.input_box().filter(|b| b.text.is_empty() || !self.left.as_ref().is_some_and(Left::stuck)).map(|b| b.from)
    }
    /// Notes what stands in the agent's own box. Returns the message that was wiped there just now.
    pub fn look(&mut self, s: &Screen, now: f64) -> Option<String> {
        if self.raw() {
            self.left = None;
            return None;
        }
        match (s.input_box().filter(|_| !self.agent_asks()), &mut self.left) {
            (Some(b), l) if b.text.is_empty() => return l.take().filter(|l| l.tries > 0).map(|l| l.text),
            // While it is being wiped, parts of it may still be there.
            (Some(b), Some(l)) if l.tries == 0 && l.text != b.text => *l = Left { text: b.text, since: now, tries: 0 },
            (Some(b), l @ None) => *l = Some(Left { text: b.text, since: now, tries: 0 }),
            // Its box is gone, so there is nothing to wipe: the keys would go to what stands there now.
            (None, l) if l.as_ref().is_some_and(|l| l.tries == 0) => *l = None,
            _ => {}
        }
        None
    }
    /// Whether the message in its box is the last one that it got from here. Agents show a long one only as a note.
    pub fn is_given(&self, text: &str) -> bool {
        let bare = |t: &str| t.split_whitespace().collect::<String>();
        self.given.as_ref().is_some_and(|g| {
            let (sent, rest) = (bare(&g.sent), bare(&without_notes(text)));
            sent == rest || self.stopped > g.at && sent.contains(&rest)
        })
    }
    /// How many characters may stand in its box, some more to be sure, and whether it is the message from here.
    pub fn length(&self, text: &str) -> (usize, bool) {
        let ours = self.is_given(text);
        let sent = self.given.as_ref().filter(|_| ours).map_or(0, |g| g.sent.chars().count());
        (sent.max(text.chars().count()) + 8, ours)
    }
    /// How long the message in its box has to stand there before it moves: at once after an interruption, and
    /// otherwise long enough that nobody is still typing or sending it.
    pub fn patience(&self, now: f64) -> f64 {
        let given = self.given.as_ref().map_or(-99.0, |g| g.at);
        match &self.left {
            Some(l) if l.tries > 0 => 0.7,
            Some(_) if self.stopped > given && now - self.stopped < 6.0 => 0.1,
            Some(l) if self.is_given(&l.text) => 4.0,
            _ => 1.2,
        }
    }
    /// By how many lines the picture is off on its way to another place: the next one is still being fetched.
    pub fn behind(&self) -> f32 {
        self.glide.map_or(0.0, |g| (self.first as f32 - g.x).clamp(-3.0, 3.0))
    }
    /// Stays where it is, because someone scrolls by hand from here on. `ch` is the height of a line.
    pub fn halt(&mut self, ch: f32) {
        self.off.x += self.behind() * ch;
        (self.aim, self.glide, self.pick) = (None, None, None);
    }
    /// Whether it wants an answer: the agent, or a program that it runs.
    pub fn asks(&self) -> bool {
        self.agent_asks() || !self.requests.is_empty()
    }
    pub fn agent_asks(&self) -> bool {
        self.switch || self.form || self.pane.status == Status::Blocked
    }
    /// The question to show: that of a program, or that of the agent.
    pub fn asked(&self) -> Option<&Question> {
        self.requests.first().map(|r| &r.q).or(self.question.as_ref().filter(|_| !self.raw()))
    }
    /// Keys go straight to the terminal: plain shells, or when the user wants it.
    pub fn raw(&self) -> bool {
        self.requests.is_empty() && (self.pane.agent.is_none() || self.direct || self.slash > 0)
    }
    /// The terminal alone, without our text field.
    pub fn bare(&self) -> bool {
        self.raw() && self.cut.is_none()
    }
    /// The screen as the window shows it.
    pub fn shown(&self) -> &Screen {
        self.cut.as_ref().unwrap_or(&self.screen)
    }
    pub fn read(&mut self) {
        let s = if self.role == Role::Big && self.screen.rows > 0 { &self.screen } else { &self.source };
        let asked = self.switch;
        self.switch = self.busy() && (self.switch || self.picked.is_some()) && term::switches(s);
        let q = if self.pane.agent.is_some() && !self.raw() { forms::question(s) } else { None };
        self.form = self.pane.status != Status::Blocked && !self.switch && s.input_box().is_none() && q.as_ref().is_some_and(Question::clear);
        self.question = q.filter(|q| self.agent_asks() && !self.answered.as_ref().is_some_and(|a| a.0.same(q)));
        self.queue = if self.busy() && !self.agent_asks() { forms::queue(s) } else { None };
        self.doing = if self.busy() { term::doing(s) } else { None };
        // While it works it may still try again by itself.
        let trouble = if self.pane.agent.is_some() && !self.busy() { sounds::trouble(s, s.input_box().map_or(s.last_row(), |b| b.from)) } else { None };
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
        if self.id() == crate::web::ID {
            return String::new();
        }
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

impl Session {
    /// Another conversation began, so the pictures of the one before go. Only one that is still being made stays.
    pub fn begin_anew(&mut self, now: f64) {
        self.anew = now;
        self.shots.retain(|q| q.making.is_some());
    }

    /// Puts each picture beside the line that names it, and takes those out of `seen`.
    pub fn place_shots(&mut self, seen: &mut Vec<(PathBuf, usize)>, now: f64) {
        // The screen may have shown the conversation before for a moment longer.
        let anew = now - self.anew < ANEW;
        self.shots.retain_mut(|q| {
            if q.row.is_none() {
                return true;
            }
            let k = seen.iter().position(|p| p.0 == q.path);
            // When its line has scrolled away, the picture stays where it was until others need the room.
            q.row = Some(k.map_or(0, |k| seen.remove(k).1));
            k.is_some() || !anew
        });
    }
}

/// Grok writes what it does in front of the name of the conversation, and its own behind it: "Thinking - Fix the login -
/// grok", and "Action required - ⠋ - " before that while it asks. None while the conversation has no name yet.
fn of_grok(t: &str, acts: bool) -> Option<&str> {
    let mut t = match t.trim().strip_suffix(" - grok") {
        Some(t) if acts => t,
        t => return Some(t.unwrap_or("grok")),
    };
    loop {
        let (first, rest) = t.split_once(" - ")?;
        t = rest;
        if first != "Action required" && first.chars().count() > 1 {
            return Some(t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_of_grok_is_called_like_its_conversation() {
        assert_eq!((of_grok("grok", false), of_grok("grok", true)), (Some("grok"), Some("grok")));
        assert_eq!(of_grok("Fix the login - part 2 - grok", false), Some("Fix the login - part 2"));
        assert_eq!(of_grok("Thinking - Fix the login - part 2 - grok", true), Some("Fix the login - part 2"));
        assert_eq!(of_grok("Action required - ⠋ - Delete it… - Fix the login - grok", true), Some("Fix the login"));
        assert_eq!(of_grok("Thinking… - grok", true), None);
    }

    fn agent(text: &str) -> Screen {
        let rule = "────────────────────";
        let mut s = Screen::new(40, 0);
        s.feed(format!("● Done\n\n{rule}\n❯ {text}\n{rule}\n  status").as_bytes(), true);
        s
    }
    fn session(sent: &str) -> Session {
        let mut s = Session::new(Pane { agent: Some("claude".into()), ..Default::default() });
        s.given = Some(Given { sent: sent.into(), typed: sent.into(), hold: vec![], quick: true, at: 10.0 });
        s
    }

    #[test]
    fn a_message_comes_back_after_an_interruption() {
        let mut s = session("Go on until it is finished.");
        s.stopped = 12.0;
        assert_eq!(s.look(&agent("Go on until it is finished."), 12.1), None);
        assert!(s.is_given("Go on until it is finished.") && s.patience(12.2) < 0.2);
        // The box of the agent never comes into sight, and what is half wiped does not count.
        assert_eq!(s.end_of(&agent("Go on until it is finished.")), Some(2));
        s.left.as_mut().unwrap().tries = 1;
        assert_eq!(s.look(&agent("Go on"), 12.3), None);
        assert_eq!(s.look(&agent(""), 12.4), Some("Go on until it is finished.".into()));
        assert!(s.left.is_none());
    }

    #[test]
    fn pictures_go_with_their_conversation() {
        let shot = |p: &str, row, making| Shot { path: p.into(), row, making, shape: 1.0, at: None, o: Spring::unit(0.0, 120.0, 1.0) };
        let names = |s: &Session| s.shots.iter().map(|q| q.path.to_string_lossy().to_string()).collect::<Vec<_>>();
        let mut s = session("a");
        s.shots = vec![shot("/a.png", Some(4), None), shot("/made.png", None, None), shot("", None, Some(1))];
        // Its line scrolls away: it stays.
        s.place_shots(&mut vec![], 20.0);
        assert_eq!((names(&s), s.shots[0].row), (vec!["/a.png".into(), "/made.png".into(), String::new()], Some(0)));
        s.begin_anew(21.0);
        assert_eq!(names(&s), [""]);
        // The old text was still on the screen, and leaves it a moment later.
        s.shots.push(shot("/a.png", Some(4), None));
        s.place_shots(&mut vec![("/a.png".into(), 2)], 21.1);
        assert_eq!(s.shots.len(), 2);
        s.place_shots(&mut vec![], 21.4);
        assert_eq!(names(&s), [""]);
        // From then on everything is as before.
        s.shots.push(shot("/b.png", Some(1), None));
        s.place_shots(&mut vec![], 30.0);
        assert_eq!(names(&s), ["", "/b.png"]);
    }

    #[test]
    fn a_message_on_its_way_is_left_alone() {
        let mut s = session("Go on");
        s.look(&agent("Go on"), 10.1);
        assert!(s.patience(10.2) > 3.0);
        // The agent took it by itself.
        assert_eq!(s.look(&agent(""), 10.4), None);
        // Text from elsewhere waits until nobody types any more.
        s.look(&agent("typed over there"), 20.0);
        assert!(!s.is_given("typed over there") && s.patience(20.1) > 1.0);
    }

    #[test]
    fn nothing_is_wiped_when_the_box_is_gone() {
        let mut s = session("a");
        s.look(&agent("/models"), 20.0);
        assert!(s.left.is_some());
        s.look(&Screen::new(40, 6), 20.5);
        assert!(s.left.is_none());
    }

    #[test]
    fn shows_the_box_if_its_text_does_not_leave() {
        let mut s = session("a");
        s.look(&agent("b"), 20.0);
        s.left.as_mut().unwrap().tries = 4;
        assert_eq!(s.end_of(&agent("b")), None);
        assert_eq!(s.end_of(&agent("")), Some(2));
    }

    #[test]
    fn knows_a_message_behind_the_notes_of_the_agent() {
        assert_eq!(without_notes("look [Image #1] here [Pasted text #2 +9 lines]"), "look  here ");
        assert_eq!(without_notes("[Pasted broken"), "[Pasted broken");
        let mut s = session("one\ntwo\nthree\nfour");
        assert!(!s.is_given("[Pasted text #1 +3 lines]"));
        s.stopped = 11.0;
        assert!(s.is_given("[Pasted text #1 +3 lines]") && !s.is_given("[Pasted text #1 +3 lines] and more"));
        assert!(s.length("[Pasted text #1 +3 lines]").0 > 25);
    }
}
