//! The server: the sessions live in here, so they go on when the window is closed. It is this program itself, started
//! with `server`, and it ends by itself when the last session is gone. The window talks to it over a socket that only
//! the user can open. Each request is one line of JSON, and so is each answer.

use crate::host::{Pane, Status};
use crate::os::{self, Listener, Stream};
use crate::parts::{self, Part, Row};
use crate::{agents, procs, wrap};
use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, NamedColor, Processor, Rgb};
use base64::Engine;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Lines above the screen that a session keeps.
const HISTORY: usize = 10_000;
/// No terminal gets more pictures than this one per so many milliseconds.
const PACE: Duration = Duration::from_millis(8);
/// How Claude Code is told where to write. Whoever has set one of them has decided.
const CLASSIC: [&str; 2] = ["CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN", "CLAUDE_CODE_NO_FLICKER"];
/// The size of a session that no window has shown yet.
const SIZE: (usize, usize) = (120, 40);

/// Something may go wrong in one session, and the others shall go on.
fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn folder() -> PathBuf {
    os::folder(os::Kind::State)
}
/// A name that can stand in a file.
fn file(session: Option<&str>, end: &str) -> PathBuf {
    let n: String = session.unwrap_or("default").chars().map(|c| if c.is_alphanumeric() || "-_".contains(c) { c } else { '_' }).take(40).collect();
    folder().join(format!("{n}.{end}"))
}
pub fn socket(session: Option<&str>) -> PathBuf {
    file(session, "sock")
}
/// Comes back once no server of this name runs.
pub fn over(session: Option<&str>) {
    if let Ok(l) = std::fs::File::open(file(session, "lock")) {
        let _ = l.lock();
    }
}
/// The names of all servers that may be running.
pub fn names() -> Vec<String> {
    let l = std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|f| f.path());
    l.filter(|p| p.extension().is_some_and(|e| e == "sock")).filter_map(|p| Some(p.file_stem()?.to_str()?.into())).collect()
}

// ── A terminal ──

/// What the emulation wants to tell. It speaks up while it is being fed, so this is only a list for afterwards.
#[derive(Clone, Default)]
struct Ear(Arc<Mutex<Vec<Event>>>);
impl EventListener for Ear {
    fn send_event(&self, e: Event) {
        self.0.lock().unwrap().push(e);
    }
}

struct Size(usize, usize);
impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

struct Terminal {
    term: Term<Ear>,
    ear: Ear,
    reads: Processor,
    /// Set for a moment after an agent got another size, with the beginning of an order that was cut off.
    anew: Option<(wrap::Anew, Vec<u8>)>,
    title: String,
    progress: String,
    /// Goes up with everything that the program draws, and with every move through what is above.
    count: u64,
    drawn: Instant,
}

impl Terminal {
    fn new(cols: usize, rows: usize) -> Self {
        let ear = Ear::default();
        let term = Term::new(Config { scrolling_history: HISTORY, ..Default::default() }, &Size(cols, rows), ear.clone());
        Self { term, ear, reads: Processor::new(), anew: None, title: String::new(), progress: String::new(), count: 0, drawn: Instant::now() }
    }

    /// Takes what the program wrote. Returns what the terminal answers to it.
    fn feed(&mut self, b: &[u8]) -> Vec<u8> {
        match self.anew.take() {
            Some((a, cut)) => self.again(a, [&cut, b].concat()),
            None => self.reads.advance(&mut self.term, b),
        }
        if let Some(p) = progress(b) {
            self.progress = p;
        }
        self.after()
    }
    /// Takes what an agent writes that has just got another size, and keeps what is there already from being there twice.
    fn again(&mut self, mut a: wrap::Anew, mut b: Vec<u8>) {
        const HOME: &[u8] = b"\x1b[H";
        if a.over() {
            return self.reads.advance(&mut self.term, &b);
        }
        let cut = (1..HOME.len()).rev().find(|n| b.ends_with(&HOME[..*n])).map_or(vec![], |n| b.split_off(b.len() - n));
        let mut from = 0;
        for at in (0..b.len()).filter(|i| b[*i..].starts_with(HOME)) {
            self.reads.advance(&mut self.term, &b[from..at]);
            a.home(self.term.grid_mut(), HISTORY);
            from = at;
        }
        self.reads.advance(&mut self.term, &b[from..]);
        a.wrote(self.term.grid_mut(), HISTORY);
        self.anew = Some((a, cut));
    }
    /// A picture that was begun and never finished is shown as it is.
    fn overdue(&mut self) -> Vec<u8> {
        if self.reads.sync_timeout().sync_timeout().is_none_or(|t| t > Instant::now()) {
            return vec![];
        }
        self.reads.stop_sync(&mut self.term);
        self.after()
    }
    fn after(&mut self) -> Vec<u8> {
        (self.count, self.drawn) = (self.count + 1, Instant::now());
        let mut out = String::new();
        let said = std::mem::take(&mut *self.ear.0.lock().unwrap());
        for e in said {
            match e {
                Event::Title(t) => self.title = t,
                Event::ResetTitle => self.title.clear(),
                Event::PtyWrite(t) => out += &t,
                Event::ColorRequest(i, says) => out += &says(colour(i)),
                Event::TextAreaSizeRequest(says) => {
                    let g = self.term.grid();
                    out += &says(alacritty_terminal::event::WindowSize { num_lines: g.screen_lines() as u16, num_cols: g.columns() as u16, cell_width: 9, cell_height: 18 });
                }
                _ => {}
            }
        }
        out.into_bytes()
    }

    /// How many rows of the screen an agent that waits has nothing to do with any more: those above its box.
    fn free(&self) -> usize {
        let l: Vec<String> = (0..self.size().1 as i32).map(|l| self.plain(l)).collect();
        let Some(last) = l.iter().rposition(|t| !t.is_empty()) else { return 0 };
        let Some(mut at) = (last.saturating_sub(14)..=last).rev().find(|&r| l[r].starts_with(['❯', '›'])) else { return 0 };
        while at > 0 && !l[at - 1].is_empty() {
            at -= 1;
        }
        at.saturating_sub(1)
    }
    /// `prose` says that an agent writes here, who breaks its lines to fit the width, and `done` that it waits.
    fn resize(&mut self, cols: usize, rows: usize, prose: bool, done: bool) {
        let (wide, mark) = (self.size().0, wrap::mark(self.term.grid()));
        self.term.resize(Size(cols, rows));
        if cols != wide && !self.mode(TermMode::ALT_SCREEN) {
            let free = if done { self.free() } else { 0 };
            wrap::again(self.term.grid_mut(), mark, prose.then_some(wide), free);
        }
        if prose && !self.mode(TermMode::ALT_SCREEN) {
            let cut = self.anew.take().map_or(vec![], |a| a.1);
            self.anew = Some((wrap::Anew::new(wide), cut));
        }
        self.count += 1;
    }
    fn size(&self) -> (usize, usize) {
        (self.term.grid().columns(), self.term.grid().screen_lines())
    }
    fn mode(&self, m: TermMode) -> bool {
        self.term.mode().intersects(m)
    }

    /// One line with its colours. `Line(0)` is the first one of the screen, those above are negative.
    fn line(&self, l: i32) -> String {
        self.written(l, false)
    }
    /// The same, and with `whole` without the gaps that only a break has put in.
    fn written(&self, l: i32, whole: bool) -> String {
        let row = &self.term.grid()[Line(l)];
        let full = |c: &Cell| c.c != ' ' && c.c >= ' ' && !c.flags.contains(Flags::HIDDEN) || c.bg != Color::Named(NamedColor::Background) || c.flags.intersects(Flags::INVERSE | Flags::ALL_UNDERLINES | Flags::STRIKEOUT);
        let end = (0..row.len()).rev().find(|c| full(&row[Column(*c)])).map_or(0, |c| c + 1);
        let (mut out, mut pen, mut link) = (String::new(), String::new(), None);
        for c in 0..end {
            let c = &row[Column(c)];
            if whole && c.c == wrap::AIR {
                continue;
            }
            if c.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                if c.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
                    out.push(' ');
                }
                continue;
            }
            let now = look(c);
            if now != pen {
                out += &format!("\x1b[0{now}m");
                pen = now;
            }
            let to = c.hyperlink().map(|h| h.uri().to_string());
            if to != link {
                out += &format!("\x1b]8;;{}\x1b\\", to.as_deref().unwrap_or(""));
                link = to;
            }
            out.push(if c.flags.contains(Flags::HIDDEN) || c.c < ' ' { ' ' } else { c.c });
        }
        if link.is_some() {
            out += "\x1b]8;;\x1b\\";
        }
        if !pen.is_empty() {
            out += "\x1b[0m";
        }
        out
    }
    fn plain(&self, l: i32) -> String {
        let row = &self.term.grid()[Line(l)];
        let t: String = (0..row.len()).map(|c| &row[Column(c)]).filter(|c| !c.flags.intersects(Flags::WIDE_CHAR_SPACER)).map(|c| if c.c < ' ' { ' ' } else { c.c }).collect();
        t.trim_end().into()
    }
    /// How many lines are above the screen, and how far up it is shown.
    fn place(&self) -> (usize, usize) {
        let g = self.term.grid();
        (g.history_size(), g.display_offset())
    }
    /// What this line begins with, seen from its first few cells.
    fn row(&self, l: i32) -> Row {
        let row = &self.term.grid()[Line(l)];
        let at = |c: usize| if c < row.len() { row[Column(c)].c } else { ' ' };
        let none = |c: char| c <= ' ' || c == '\u{a0}';
        let first = &row[Column(0)];
        match first.c {
            c @ ('❯' | '›' | '>') if none(at(1)) && (2..row.len()).any(|c| !none(at(c))) => Row::Ask { painted: first.bg != Color::Named(NamedColor::Background), codex: c == '›' },
            '●' | '⏺' | '•' if none(at(1)) => {
                let plain = match first.fg {
                    Color::Named(n) => matches!(n, NamedColor::Foreground | NamedColor::White | NamedColor::BrightWhite | NamedColor::Black),
                    Color::Indexed(i) => matches!(i, 0 | 7 | 15 | 16 | 231 | 255),
                    Color::Spec(c) => (c.r, c.g, c.b) == (255, 255, 255) || (c.r, c.g, c.b) == (0, 0, 0),
                };
                Row::Say { plain: plain && !first.flags.contains(Flags::DIM) }
            }
            _ => match (0..8.min(row.len())).map(at).find(|c| !none(*c)) {
                None => Row::Blank,
                Some('⎿' | '└') => Row::Under,
                Some(_) => Row::Other,
            },
        }
    }
    /// The questions in everything that is kept, and where their answers begin.
    fn parts(&self) -> Vec<Part> {
        let (above, rows) = (self.place().0 as i32, self.size().1 as i32);
        let l: Vec<Row> = (-above..rows).map(|l| self.row(l)).collect();
        parts::find(&l, |i| {
            // A long question goes on in the next lines, with the same paint behind it.
            let from = i as i32 - above;
            let paint = self.term.grid()[Line(from)][Column(0)].bg;
            let same = |l: i32| l == from || paint != Color::Named(NamedColor::Background) && self.term.grid()[Line(l)][Column(0)].bg == paint && l < from + 4;
            let t: Vec<String> = (from..rows).take_while(|l| same(*l)).map(|l| self.plain(l)).collect();
            let t = t.join(" ").chars().skip(1).collect::<String>();
            t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect()
        })
    }
    /// The screen as text, whatever part of it a window shows.
    fn screen(&self) -> String {
        (0..self.size().1 as i32).map(|l| self.plain(l)).collect::<Vec<_>>().join("\n")
    }
    /// The last lines with colours. A line that had no room beside each other is one line here.
    fn recent(&self, lines: usize) -> String {
        let g = self.term.grid();
        let goes_on = |l: i32| g[Line(l)][g.last_column()].flags.contains(Flags::WRAPLINE);
        let (top, mut l) = (g.topmost_line().0, g.bottommost_line().0);
        while l > top && self.plain(l).is_empty() {
            l -= 1;
        }
        let mut out: Vec<String> = vec![];
        while l >= top && out.len() < lines {
            let mut from = l;
            while from > top && goes_on(from - 1) {
                from -= 1;
            }
            out.push((from..=l).map(|l| self.written(l, true)).collect());
            l = from - 1;
        }
        out.reverse();
        out.join("\n")
    }
}

/// The colours and the kind of a letter, as numbers for the terminal.
fn look(c: &Cell) -> String {
    let mut out = String::new();
    for (f, n) in [(Flags::BOLD, ";1"), (Flags::DIM, ";2"), (Flags::ITALIC, ";3"), (Flags::ALL_UNDERLINES, ";4"), (Flags::INVERSE, ";7"), (Flags::STRIKEOUT, ";9")] {
        if c.flags.intersects(f) {
            out += n;
        }
    }
    let mut colour = |c: Color, back: u32| match c {
        Color::Spec(Rgb { r, g, b }) => out += &format!(";{};2;{r};{g};{b}", 38 + back),
        Color::Indexed(n) => out += &format!(";{};5;{n}", 38 + back),
        Color::Named(n) => match n as u32 {
            n @ 0..=7 => out += &format!(";{}", 30 + back + n),
            n @ 8..=15 => out += &format!(";{}", 82 + back + n),
            // The pale ones of the sixteen.
            n if (NamedColor::DimBlack as u32..=NamedColor::DimWhite as u32).contains(&n) => out += &format!(";2;{}", 30 + back + n - NamedColor::DimBlack as u32),
            _ => {}
        },
    };
    colour(c.fg, 0);
    colour(c.bg, 10);
    out
}

/// What a program gets to hear when it asks for a colour: the window is black, so it takes its dark look.
fn colour(i: usize) -> Rgb {
    const BASE: [u32; 16] = [0x000000, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xd0d0d0, 0x5c6370, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xffffff];
    let step = |v: usize| if v == 0 { 0 } else { 55 + v as u32 * 40 };
    let n = match i {
        0..=15 => BASE[i],
        16..=231 => step((i - 16) / 36) << 16 | step((i - 16) / 6 % 6) << 8 | step((i - 16) % 6),
        232..=255 => (8 + (i as u32 - 232) * 10) * 0x010101,
        i if i == NamedColor::Background as usize => 0,
        _ => 0xe6e6e6,
    };
    Rgb { r: (n >> 16) as u8, g: (n >> 8) as u8, b: n as u8 }
}

/// The last report of progress in what a program wrote: `ESC ] 9 ; 4 ; … BEL`. The emulation does not know it.
fn progress(b: &[u8]) -> Option<String> {
    let from = b.windows(5).rposition(|w| w == b"\x1b]9;4")? + 4;
    let end = b[from..].iter().position(|c| matches!(c, 7 | 0x1b)).filter(|n| *n < 24)?;
    Some(String::from_utf8_lossy(&b[from..from + end]).into())
}

// ── A session ──

/// What brings a session back after the computer was off.
#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
struct Kept {
    id: String,
    cwd: String,
    own: Option<String>,
    /// The line that started its agent.
    run: Option<String>,
    agent: Option<String>,
    /// The number of its conversation, if the agent has one that can be continued.
    talk: Option<String>,
    /// An agent, and what its command gets in addition, so that it has the same model and effort again.
    with: Option<(String, String)>,
}
/// A command and what it gets in addition.
pub fn join(line: &str, with: &str) -> String {
    if with.is_empty() { line.into() } else { format!("{line} {with}") }
}
impl Kept {
    fn again(&self) -> Option<String> {
        // Only what such a number consists of gets into a shell.
        let talk = self.talk.as_ref().filter(|t| t.len() > 8 && t.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
        let line = match (self.agent.as_deref(), talk) {
            (Some("claude"), Some(t)) => Some(format!("{} --resume {t}", os::typed("claude"))),
            (Some("codex"), Some(t)) => Some(format!("{} resume {t}", os::typed("codex"))),
            (None, _) if self.own.is_none() => None,
            _ => self.run.clone(),
        };
        // Another agent in the same session would not know these words.
        let with = self.with.as_ref().filter(|w| self.agent.as_ref() == Some(&w.0));
        line.map(|l| join(&l, with.map_or("", |w| &w.1)))
    }
}

struct Session {
    id: String,
    shell: i32,
    t: Mutex<Inner>,
    /// Something was drawn.
    news: Condvar,
    keys: Sender<Vec<u8>>,
}
struct Inner {
    term: Terminal,
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    kept: Kept,
    pane: Pane,
    /// Its processes in front, and when they were looked up.
    front: Vec<i32>,
    group: Option<i32>,
    asked: Option<Instant>,
    /// Since when the same agent is there.
    since: Instant,
    born: Instant,
    /// The screen that was looked at last, and since when it says that the agent rests.
    read: u64,
    rests: Option<Instant>,
    gone: bool,
}

impl Inner {
    /// What stands in front in the terminal.
    fn group(&self) -> Option<i32> {
        #[cfg(unix)]
        return self.master.process_group_leader();
        #[cfg(windows)]
        None
    }
    /// Whether its processes have to be looked up: something else came to the front, or some time went by.
    fn due(&self) -> bool {
        self.asked.is_none_or(|a| a.elapsed() > Duration::from_secs(2)) || self.group() != self.group
    }
}

impl Session {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        hold(&self.t)
    }
    fn write(&self, b: impl Into<Vec<u8>>) {
        let b = b.into();
        if !b.is_empty() {
            let _ = self.keys.send(b);
        }
    }

    /// Keys as the window sends them. Some programs want the arrows in another way.
    fn typed(&self, b: &[u8]) {
        let mut g = self.lock();
        let app = g.term.mode(TermMode::APP_CURSOR);
        if g.term.term.grid().display_offset() > 0 {
            g.term.term.scroll_display(Scroll::Bottom);
            g.term.count += 1;
            self.news.notify_all();
        }
        drop(g);
        match b {
            [0x1b, b'[', k @ (b'A'..=b'D' | b'H' | b'F')] if app => self.write([0x1b, b'O', *k]),
            _ => self.write(b),
        }
    }
    fn press(&self, key: &str) -> Result<(), String> {
        let b: &[u8] = match key {
            "enter" => b"\r",
            "esc" => b"\x1b",
            "tab" => b"\t",
            "backspace" => b"\x7f",
            "up" => b"\x1b[A",
            "down" => b"\x1b[B",
            "right" => b"\x1b[C",
            "left" => b"\x1b[D",
            _ => return Err(format!("{key}?")),
        };
        self.typed(b);
        Ok(())
    }
    /// Puts a text in as one piece, so that its line ends send nothing.
    fn paste(&self, text: &str) {
        let marked = self.lock().term.mode(TermMode::BRACKETED_PASTE);
        // Nothing in the text may end the piece early.
        let text = text.replace("\x1b[201~", "").replace("\r\n", "\n");
        self.typed(if marked { format!("\x1b[200~{text}\x1b[201~") } else { text.replace('\n', "\r") }.as_bytes());
    }
    /// Gives an agent a message: Enter comes once it has taken the text, otherwise it would only be a new line.
    fn prompt(&self, text: &str) {
        let before = self.lock().term.count;
        self.paste(text);
        let from = Instant::now();
        let quiet = Duration::from_millis(120);
        while from.elapsed() < Duration::from_millis(2500) {
            std::thread::sleep(Duration::from_millis(20));
            let g = self.lock();
            // An agent that works draws all the time, so there is an end to the waiting.
            let taken = g.term.count != before && (g.term.drawn.elapsed() > quiet || g.pane.status == Status::Working && from.elapsed() > Duration::from_millis(400));
            if taken && from.elapsed() > quiet || g.gone {
                break;
            }
        }
        self.typed(b"\r");
    }

    fn scroll(&self, lines: i32, col: usize, row: usize) {
        let mut g = self.lock();
        let (up, n) = (lines > 0, lines.unsigned_abs().min(200) as usize);
        if g.term.mode(TermMode::MOUSE_MODE) {
            let b = if up { 64 } else { 65 };
            let one = if g.term.mode(TermMode::SGR_MOUSE) { format!("\x1b[<{b};{};{}M", col + 1, row + 1).into_bytes() } else { vec![0x1b, b'[', b'M', 32 + b, 33 + col.min(222) as u8, 33 + row.min(222) as u8] };
            drop(g);
            // The wheel turns by some lines at once.
            return self.write(one.repeat(n.div_ceil(3)));
        }
        if g.term.mode(TermMode::ALT_SCREEN) {
            let app = g.term.mode(TermMode::APP_CURSOR);
            drop(g);
            return self.write([0x1b, if app { b'O' } else { b'[' }, if up { b'A' } else { b'B' }].repeat(n));
        }
        g.term.term.scroll_display(Scroll::Delta(lines));
        g.term.count += 1;
        self.news.notify_all();
    }

    /// Goes to a line of what is kept, so that it is the first one on the screen.
    fn seek(&self, line: usize) {
        let mut g = self.lock();
        let (above, up) = g.term.place();
        let to = above.saturating_sub(line);
        if to != up {
            g.term.term.scroll_display(Scroll::Delta(to as i32 - up as i32));
            g.term.count += 1;
            self.news.notify_all();
        }
    }

    fn resize(&self, cols: usize, rows: usize) {
        let (cols, rows) = (cols.clamp(10, 1000), rows.clamp(2, 1000));
        let mut g = self.lock();
        if g.term.size() != (cols, rows) {
            let prose = g.pane.agent.is_some();
            let done = prose && matches!(g.pane.status, Status::Idle | Status::Done);
            g.term.resize(cols, rows, prose, done);
            let _ = g.master.resize(PtySize { rows: rows as u16, cols: cols as u16, pixel_width: 0, pixel_height: 0 });
            self.news.notify_all();
        }
    }

    fn end(&self) {
        let mut g = self.lock();
        g.gone = true;
        #[cfg(unix)]
        {
            // The agent gets the chance to end by itself, as if its terminal had been closed.
            let groups: Vec<i32> = [g.master.process_group_leader(), Some(self.shell)].into_iter().flatten().filter(|p| *p > 1).collect();
            for p in &groups {
                unsafe { libc::killpg(*p, libc::SIGHUP) };
            }
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                for p in groups {
                    unsafe { libc::killpg(p, libc::SIGKILL) };
                }
            });
        }
        let _ = g.killer.kill();
        self.news.notify_all();
    }
}

/// The user's shell, as a terminal starts it.
fn shell(env: &HashMap<String, String>) -> CommandBuilder {
    if cfg!(windows) {
        let program = ["pwsh", "powershell"].iter().find_map(|p| os::find(p)).map_or_else(|| "cmd.exe".into(), PathBuf::into_os_string);
        let mut c = CommandBuilder::new(&program);
        if program != "cmd.exe" {
            c.arg("-NoLogo");
        }
        return c;
    }
    let sh = env.get("SHELL").filter(|s| Path::new(s).is_file()).cloned().unwrap_or_else(|| CommandBuilder::new_default_prog().get_shell());
    let mut c = CommandBuilder::new(sh);
    if cfg!(target_os = "macos") {
        // Every terminal of a Mac does so, and PATH is only whole then.
        c.arg("-l");
    }
    c
}
/// Variables of the terminal or the agent that this program itself was started from.
fn foreign(k: &str) -> bool {
    ["HERDR_", "TMUX", "CLAUDECODE", "SCODE_", "KITTY_", "WEZTERM_", "ALACRITTY_", "GHOSTTY_", "VTE_", "ITERM_", "WT_"].iter().any(|p| k.starts_with(p)) || ["LINES", "COLUMNS", "TERM_SESSION_ID", "LC_TERMINAL", "LC_TERMINAL_VERSION", "TERMCAP", "STY", "WINDOWID", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_SSE_PORT", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_EXECPATH", "CLAUDE_PID", "CLAUDE_EFFORT"].contains(&k)
}

// ── All of them ──

struct Server {
    name: Option<String>,
    all: Mutex<Vec<Arc<Session>>>,
    /// Goes up when anything in the list of sessions is another one.
    count: Mutex<u64>,
    changed: Condvar,
    /// Open connections of windows, and when the last one or the last session went away.
    windows: Mutex<usize>,
    kept: Mutex<Vec<Kept>>,
    /// Since when that is no longer what is open.
    old: Mutex<Option<Instant>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Ask {
    method: String,
    params: Value,
}

impl Server {
    fn list(&self) -> Vec<Arc<Session>> {
        hold(&self.all).clone()
    }
    fn at(&self, p: &Value) -> Result<Arc<Session>, String> {
        let id = p["id"].as_str().unwrap_or("");
        self.list().into_iter().find(|s| s.id == id).ok_or_else(|| "This session has ended".into())
    }
    fn tell(&self) {
        *hold(&self.count) += 1;
        self.changed.notify_all();
    }

    /// Opens a session. `line` is what its shell gets to run.
    fn open(self: &Arc<Self>, k: Kept, line: Option<String>, env: Option<HashMap<String, String>>) -> Result<String, String> {
        let says = |e: &dyn std::fmt::Display| e.to_string();
        let env = env.unwrap_or_else(|| std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect());
        let size = PtySize { rows: SIZE.1 as u16, cols: SIZE.0 as u16, pixel_width: 0, pixel_height: 0 };
        let pty = portable_pty::native_pty_system().openpty(size).map_err(|e| says(&e))?;
        let cwd = if Path::new(&k.cwd).is_dir() { k.cwd.clone() } else { os::home().to_string_lossy().into() };
        let id = if k.id.is_empty() { fresh() } else { k.id.clone() };
        let mut c = shell(&env);
        c.env_clear();
        for (k, v) in env.iter().filter(|e| !foreign(e.0)) {
            c.env(k, v);
        }
        for (k, v) in [("TERM", "xterm-256color"), ("COLORTERM", "truecolor"), ("TERM_PROGRAM", "synagy-code"), ("TERM_PROGRAM_VERSION", crate::update::MINE), ("SYNAGY_CODE_SESSION", &id)] {
            c.env(k, v);
        }
        if !CLASSIC.iter().any(|k| env.contains_key(*k)) {
            // On a screen of its own, Claude Code would keep the conversation to itself: no bar, no parts.
            c.env(CLASSIC[0], "1");
        }
        if !cfg!(windows) && !["LC_ALL", "LC_CTYPE", "LANG"].iter().any(|k| env.contains_key(*k)) {
            // Started from the Dock, nothing says that text is UTF-8.
            c.env("LC_CTYPE", "UTF-8");
        }
        if let Some(at) = crate::ssh::socket(self.name.as_deref(), env.get("SSH_AUTH_SOCK")) {
            c.env("SSH_AUTH_SOCK", at);
            // The ssh that Git for Windows brings along cannot reach it, but the one of Windows can.
            if let Some(ssh) = os::own_ssh().filter(|_| !env.contains_key("GIT_SSH")) {
                c.env("GIT_SSH", ssh);
            }
        }
        c.cwd(&cwd);
        let mut child = pty.slave.spawn_command(c).map_err(|e| says(&e))?;
        crate::ssh::shell(child.process_id().unwrap_or(0) as i32, &id);
        drop(pty.slave);
        let mut out = pty.master.try_clone_reader().map_err(|e| says(&e))?;
        let mut to = pty.master.take_writer().map_err(|e| says(&e))?;
        let (keys, typed) = channel::<Vec<u8>>();
        // A program that reads nothing must not hold up anybody but itself.
        std::thread::spawn(move || {
            for b in typed {
                if to.write_all(&b).and_then(|_| to.flush()).is_err() {
                    break;
                }
            }
        });
        let now = Instant::now();
        let s = Arc::new(Session {
            id: id.clone(),
            shell: child.process_id().unwrap_or(0) as i32,
            news: Condvar::new(),
            keys,
            t: Mutex::new(Inner {
                term: Terminal::new(SIZE.0, SIZE.1),
                master: pty.master,
                killer: child.clone_killer(),
                pane: Pane { id: id.clone(), cwd: cwd.clone(), own: k.own.clone(), ..Default::default() },
                kept: Kept { id: id.clone(), cwd, ..k },
                front: vec![],
                group: None,
                asked: None,
                since: now,
                born: now,
                read: u64::MAX,
                rests: None,
                gone: false,
            }),
        });
        let me = s.clone();
        std::thread::spawn(move || {
            let mut b = vec![0; 1 << 16];
            while let Ok(n @ 1..) = out.read(&mut b) {
                let mut g = me.lock();
                let says = g.term.feed(&b[..n]);
                drop(g);
                me.write(says);
                me.news.notify_all();
            }
        });
        let (me, all) = (s.clone(), self.clone());
        std::thread::spawn(move || {
            let _ = child.wait();
            // Its last words may still be on their way.
            std::thread::sleep(Duration::from_millis(60));
            me.lock().gone = true;
            hold(&all.all).retain(|s| s.id != me.id);
            me.news.notify_all();
            all.keep();
            all.tell();
        });
        hold(&self.all).push(s.clone());
        if let Some(line) = line {
            std::thread::spawn(move || {
                // The shell has to be there first: it says so by writing its prompt.
                let from = Instant::now();
                while from.elapsed() < Duration::from_secs(4) {
                    std::thread::sleep(Duration::from_millis(30));
                    let g = s.lock();
                    if g.term.count > 0 && g.term.drawn.elapsed() > Duration::from_millis(180) {
                        break;
                    }
                }
                s.write(format!("{line}\r"));
            });
        }
        self.keep();
        self.tell();
        Ok(id)
    }

    /// Has it written down what is open. That waits a moment: when the computer shuts down, the agents end shortly
    /// before this program does, and they are to be there again afterwards.
    fn keep(&self) {
        hold(&self.old).get_or_insert_with(Instant::now);
    }
    fn write(&self) {
        let now: Vec<Kept> = self.list().iter().map(|s| s.lock().kept.clone()).collect();
        let mut kept = hold(&self.kept);
        if *kept == now {
            return;
        }
        let to = file(self.name.as_deref(), "json");
        let new = to.with_extension("json.new");
        let _ = std::fs::remove_file(&new);
        let text = serde_json::to_string_pretty(&now).unwrap_or_default();
        if os::private().open(&new).and_then(|mut f| f.write_all(text.as_bytes())).and_then(|_| std::fs::rename(&new, &to)).is_ok() {
            *kept = now;
        }
    }

    fn answer(self: &Arc<Self>, a: &Ask) -> Result<Value, String> {
        let p = &a.params;
        let text = || p["text"].as_str().unwrap_or("");
        match a.method.as_str() {
            "hello" => Ok(json!({"version": crate::update::MINE, "pid": std::process::id()})),
            "create" => {
                let word = |k: &str| p[k].as_str().filter(|t| !t.is_empty()).map(String::from);
                let run = word("run");
                let k = Kept { cwd: word("cwd").unwrap_or_default(), own: word("own"), run: word("bare").or(run.clone()), with: serde_json::from_value(p["with"].clone()).ok(), ..Default::default() };
                Ok(self.open(k, run, serde_json::from_value(p["env"].clone()).ok())?.into())
            }
            "close" => {
                self.at(p)?.end();
                Ok(Value::Null)
            }
            "screen" => Ok(self.at(p)?.lock().term.screen().into()),
            "recent" => Ok(self.at(p)?.lock().term.recent(p["lines"].as_u64().unwrap_or(90).min(2000) as usize).into()),
            "front" => {
                let s = self.at(p)?;
                let l = s.lock().front.clone();
                Ok(json!(if l.is_empty() { vec![s.shell] } else { l }))
            }
            "text" => {
                self.at(p)?.typed(text().as_bytes());
                Ok(Value::Null)
            }
            "keys" => {
                let s = self.at(p)?;
                p["keys"].as_array().into_iter().flatten().filter_map(Value::as_str).try_for_each(|k| s.press(k))?;
                Ok(Value::Null)
            }
            "prompt" => {
                self.at(p)?.prompt(text());
                Ok(Value::Null)
            }
            // The model or the effort of a session is another one now.
            "with" => {
                self.at(p)?.lock().kept.with = serde_json::from_value(p["with"].clone()).ok();
                self.keep();
                Ok(Value::Null)
            }
            "seen" => {
                let s = self.at(p)?;
                let mut g = s.lock();
                if g.pane.status == Status::Done {
                    g.pane.status = Status::Idle;
                    drop(g);
                    self.tell();
                }
                Ok(Value::Null)
            }
            // A newer version wants to take over.
            "retire" if self.list().is_empty() => {
                self.away();
                Ok(Value::Null)
            }
            "retire" => Err("busy".into()),
            "stop" => {
                self.list().iter().for_each(|s| s.end());
                let from = Instant::now();
                while !self.list().is_empty() && from.elapsed() < Duration::from_secs(4) {
                    std::thread::sleep(Duration::from_millis(30));
                }
                self.away();
                Ok(Value::Null)
            }
            m => Err(format!("{m}?")),
        }
    }

    /// Ends the server, once the answer is out.
    fn away(&self) {
        self.write();
        let socket = socket(self.name.as_deref());
        // Nobody finds it any more from now on.
        let _ = std::fs::remove_file(socket);
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(100));
            std::process::exit(0);
        });
    }

    fn talk(self: Arc<Self>, s: Stream) -> std::io::Result<()> {
        let mut out = s.try_clone()?;
        let mut from = BufReader::new(s);
        let mut line = String::new();
        from.read_line(&mut line)?;
        let Ok(a) = serde_json::from_str::<Ask>(&line) else { return Ok(()) };
        match a.method.as_str() {
            "watch" | "attach" => {
                *hold(&self.windows) += 1;
                let r = if a.method == "watch" { self.watch(out) } else { self.show(&a.params, from, out) };
                *hold(&self.windows) -= 1;
                r
            }
            _ => {
                let v = match self.answer(&a) {
                    Ok(v) => json!({"result": v}),
                    Err(e) => json!({"error": e}),
                };
                writeln!(out, "{v}")
            }
        }
    }

    /// Sends the list of sessions, now and whenever it changes.
    fn watch(&self, mut out: Stream) -> std::io::Result<()> {
        loop {
            let seen = *hold(&self.count);
            let l: Vec<Pane> = self.list().iter().map(|s| s.lock().pane.clone()).collect();
            writeln!(out, "{}", serde_json::to_string(&l)?)?;
            let mut g = hold(&self.count);
            while *g == seen {
                let (now, late) = self.changed.wait_timeout(g, Duration::from_secs(5)).unwrap_or_else(|e| e.into_inner());
                g = now;
                if late.timed_out() {
                    drop(g);
                    // An empty line tells whether the window is still there.
                    writeln!(out)?;
                    g = hold(&self.count);
                }
            }
        }
    }

    /// Shows a session in a window: only the lines that changed go out, and the keys come in.
    fn show(&self, p: &Value, from: BufReader<Stream>, mut out: Stream) -> std::io::Result<()> {
        let Ok(s) = self.at(p) else { return Ok(()) };
        let size = |v: &Value, k: usize| v.as_u64().map_or(k, |n| n as usize);
        s.resize(size(&p["cols"], SIZE.0), size(&p["rows"], SIZE.1));
        let me = s.clone();
        let over = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ends = over.clone();
        std::thread::spawn(move || {
            for l in from.lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
                if let Some(b) = v["keys"].as_str().and_then(|k| base64::engine::general_purpose::STANDARD.decode(k).ok()) {
                    me.typed(&b);
                } else if v["size"].is_array() {
                    me.resize(size(&v["size"][0], SIZE.0), size(&v["size"][1], SIZE.1));
                } else if let Some(n) = v["scroll"].as_i64() {
                    me.scroll(n as i32, size(&v["at"][0], 0), size(&v["at"][1], 0));
                } else if let Some(n) = v["to"].as_u64() {
                    me.seek(n as usize);
                }
            }
            ends.store(true, std::sync::atomic::Ordering::Relaxed);
            me.news.notify_all();
        });
        let mut had = Drawn::default();
        let mut count = u64::MAX;
        // A window from before an update does not ask for the parts, and would not understand them.
        let bar = p["parts"] == true;
        let (mut place, mut parts, mut looked): ((usize, usize), Vec<Part>, Option<Instant>) = ((0, 0), vec![], None);
        // Reading all that is kept takes a moment, so it does not happen with every word.
        let (mut owes, often) = (false, Duration::from_millis(250));
        loop {
            let mut g = s.lock();
            while g.term.count == count && !g.gone && !over.load(std::sync::atomic::Ordering::Relaxed) && !(owes && looked.is_none_or(|l| l.elapsed() >= often)) {
                g = s.news.wait_timeout(g, if owes { often } else { Duration::from_millis(500) }).unwrap_or_else(|e| e.into_inner()).0;
            }
            if g.gone || over.load(std::sync::atomic::Ordering::Relaxed) {
                return Ok(());
            }
            owes |= bar && g.term.count != count;
            count = g.term.count;
            let (w, h) = g.term.size();
            let b = had.next(&g.term);
            let mut more = String::new();
            let moved = bar && std::mem::replace(&mut place, g.term.place()) != place;
            if owes && looked.is_none_or(|l| l.elapsed() >= often) {
                (owes, looked) = (false, Some(Instant::now()));
                let now = if g.pane.agent.is_some() { g.term.parts() } else { vec![] };
                if now != parts {
                    more = serde_json::to_string(&now)?;
                    parts = now;
                }
            }
            drop(g);
            if bar && (moved || !b.is_empty() || !more.is_empty()) {
                out.write_all(format!("{w} {h} {} {} {} {}\n", b.len(), place.0, place.1, more.len()).as_bytes())?;
                out.write_all(b.as_bytes())?;
                out.write_all(more.as_bytes())?;
            } else if !b.is_empty() {
                out.write_all(format!("{w} {h} {}\n", b.len()).as_bytes())?;
                out.write_all(b.as_bytes())?;
            }
            std::thread::sleep(PACE);
        }
    }

    /// Looks after the sessions: which agent is there, what it does, and in which folder.
    fn tend(self: Arc<Self>) {
        let mut alone: Option<Instant> = None;
        loop {
            std::thread::sleep(Duration::from_millis(120));
            let all = self.list();
            // Reading the processes takes a moment, and nobody shall wait for it.
            let table = all.iter().any(|s| s.lock().due()).then(procs::table);
            let (mut changed, mut keep) = (false, false);
            for s in &all {
                let mut g = s.lock();
                let says = g.term.overdue();
                if !says.is_empty() {
                    s.write(says);
                }
                let (c, k) = look_after(s, &mut g, table.as_ref());
                (changed, keep) = (changed | c, keep | k);
            }
            if changed {
                self.tell();
            }
            if keep {
                self.keep();
            }
            if hold(&self.old).take_if(|t| t.elapsed() > Duration::from_millis(1500)).is_some() {
                self.write();
            }
            // Without sessions and without a window there is nothing left to do.
            if all.is_empty() && *hold(&self.windows) == 0 {
                if alone.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(20) {
                    self.away();
                    return;
                }
            } else {
                alone = None;
            }
        }
    }
}

/// Returns whether anything about the session is another one now, and whether that has to be written down.
fn look_after(s: &Session, g: &mut Inner, table: Option<&HashMap<i32, procs::Proc>>) -> (bool, bool) {
    let before = g.pane.clone();
    if let Some(all) = table.filter(|_| g.due()) {
        let group = g.group();
        (g.group, g.asked) = (group, Some(Instant::now()));
        let mut front = procs::front(s.shell, group, all);
        let found = front.iter().enumerate().find_map(|(i, p)| Some((i, agents::named(&procs::args(*p)).filter(|_| *p != s.shell)?)));
        if let Some((i, _)) = found.filter(|_| cfg!(windows)) {
            // Under Windows a script may stand in front of it.
            front.swap(0, i);
        }
        let only_shell = front == [s.shell];
        let mut agent = found.map(|f| f.1.to_string());
        if agent.is_none() && !only_shell && g.pane.own.is_some() {
            // It gets a moment, in case it is one of those that are known.
            agent = g.pane.own.clone().filter(|_| g.pane.agent == g.pane.own || g.born.elapsed() > Duration::from_secs(3));
        }
        if only_shell && g.pane.own.is_some() && g.born.elapsed() > Duration::from_secs(6) {
            (g.pane.own, g.kept.own) = (None, None);
        }
        if agent != g.pane.agent {
            g.since = Instant::now();
            g.read = u64::MAX;
            g.rests = None;
            g.pane.agent = agent;
            g.pane.status = if g.pane.agent.is_some() { Status::Idle } else { Status::Unknown };
        }
        if let Some(c) = procs::cwd(front[0]).or_else(|| procs::cwd(s.shell)) {
            g.pane.cwd = c;
        }
        g.front = front;
        g.kept.talk = match g.pane.agent.as_deref() {
            Some("claude") => crate::models::conversation(g.front[0]),
            Some("codex") => crate::context::record(&g.front).and_then(|p| Some(p.file_stem()?.to_str()?.rsplitn(6, '-').take(5).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("-"))),
            _ => None,
        }
        .or(g.kept.talk.take().filter(|_| g.kept.agent == g.pane.agent));
        g.kept.agent = g.pane.agent.clone();
        g.kept.cwd = g.pane.cwd.clone();
    }
    let title = g.term.title.trim_start_matches(|c: char| !c.is_alphanumeric() && !"/~([\"'".contains(c)).trim().to_string();
    g.pane.title = title;
    if let Some(a) = g.pane.agent.clone() {
        if g.read != g.term.count || g.rests.is_some() || g.pane.own.is_some() || !agents::read_from_screen(&a) {
            g.read = g.term.count;
            let now = match agents::state(&a, &agents::Shown { screen: &g.term.screen(), title: &g.term.title, progress: &g.term.progress }) {
                Some(s) => Some(s),
                None if g.pane.own.as_ref() == Some(&a) || !agents::read_from_screen(&a) => {
                    // Nobody knows its screen: it works as long as that changes. What stands there first is not work.
                    let works = g.term.drawn.elapsed() < Duration::from_millis(2500) && g.since.elapsed() > Duration::from_secs(4);
                    Some((if works { Status::Working } else { Status::Idle }, true))
                }
                None => None,
            };
            if let Some((now, sure)) = now {
                g.pane.status = settle(g.pane.status, now, sure, &mut g.rests, g.since.elapsed() < Duration::from_secs(4));
            }
        }
    }
    (g.pane != before, g.pane.cwd != before.cwd || g.pane.agent != before.agent || g.pane.own != before.own || g.kept.talk.is_some())
}

/// What an agent does now, after what it did before. Between two steps some of them look for a moment as if they were
/// done, so that has to last a while unless they show it clearly.
fn settle(was: Status, now: Status, sure: bool, rests: &mut Option<Instant>, young: bool) -> Status {
    if now != Status::Idle || was != Status::Working {
        *rests = None;
        // Done stays until somebody has seen it.
        return if now == Status::Idle && was == Status::Done { was } else { now };
    }
    let wait = Duration::from_millis(if sure { 200 } else { 700 });
    if rests.get_or_insert_with(Instant::now).elapsed() < wait {
        return was;
    }
    *rests = None;
    // What an agent does while it starts is not a task that is done.
    if young { Status::Idle } else { Status::Done }
}

/// What a window has on its screen already.
#[derive(Default)]
struct Drawn {
    size: (usize, usize),
    lines: Vec<String>,
    end: String,
}
impl Drawn {
    fn next(&mut self, t: &Terminal) -> String {
        let (w, h) = t.size();
        let mut out = String::new();
        if self.size != (w, h) {
            *self = Self { size: (w, h), lines: vec![String::new(); h], end: String::new() };
            out += "\x1b[0m\x1b[2J";
        }
        let g = t.term.grid();
        let up = g.display_offset() as i32;
        for r in 0..h {
            let l = t.line(r as i32 - up);
            if l != self.lines[r] {
                out += &format!("\x1b[{};1H\x1b[0m\x1b[K{l}", r + 1);
                self.lines[r] = l;
            }
        }
        let at = g.cursor.point;
        let on = up == 0 && t.mode(TermMode::SHOW_CURSOR);
        let end = format!("\x1b[{};{}H\x1b[?25{}", at.line.0 + 1, at.column.0 + 1, if on { 'h' } else { 'l' });
        if end != self.end || !out.is_empty() {
            out += &end;
            self.end = end;
        }
        out
    }
}

/// A name for a session that no other one has or had.
fn fresh() -> String {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let t = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis() as u64);
    format!("s{:x}-{:x}", t, N.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// Runs until the last session is gone. Returns at once if there is a server already.
pub fn run(name: Option<String>) -> Result<(), String> {
    os::alone();
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    os::only_mine(&dir).map_err(|e| e.to_string())?;
    // Two windows may start one at the same moment.
    let lock = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(file(name.as_deref(), "lock")).map_err(|e| e.to_string())?;
    let from = Instant::now();
    while lock.try_lock().is_err() {
        // The one before may be on its way out.
        if from.elapsed() > Duration::from_millis(1500) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let at = socket(name.as_deref());
    let _ = std::fs::remove_file(&at);
    let l = Listener::bind(&at).map_err(|e| format!("{}: {e}", at.display()))?;
    let kept: Vec<Kept> = std::fs::read_to_string(file(name.as_deref(), "json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let s = Arc::new(Server { name, all: Mutex::default(), count: Mutex::new(0), changed: Condvar::new(), windows: Mutex::new(0), kept: Mutex::new(kept.clone()), old: Mutex::default() });
    for k in kept {
        let line = k.again();
        if let Err(e) = s.open(k, line, None) {
            eprintln!("scode server: {e}");
        }
    }
    let me = s.clone();
    std::thread::spawn(move || me.tend());
    for c in l.incoming().flatten() {
        let s = s.clone();
        std::thread::spawn(move || s.talk(c));
    }
    drop(lock);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terminal(cols: usize, rows: usize, text: &str) -> Terminal {
        let mut t = Terminal::new(cols, rows);
        t.feed(text.as_bytes());
        t
    }

    #[test]
    fn lines_keep_their_colours() {
        let t = terminal(20, 3, "\x1b[1;31mred\x1b[0m plain\r\n\x1b[48;2;1;2;3m \x1b[0m\r\n日本");
        assert_eq!(t.line(0), "\x1b[0;1;31mred\x1b[0m plain");
        assert_eq!(t.line(1), "\x1b[0;48;2;1;2;3m \x1b[0m");
        assert_eq!((t.line(2).as_str(), t.screen().as_str()), ("日本", "red plain\n\n日本"));
    }

    #[test]
    fn long_lines_are_one_again() {
        let t = terminal(5, 3, "one\r\nabcdefghijkl\r\nend\r\n\r\n");
        assert_eq!(t.recent(2), "abcdefghijkl\nend");
        assert_eq!(t.recent(9), "one\nabcdefghijkl\nend");
    }

    #[test]
    fn a_window_gets_only_what_changed() {
        let mut t = terminal(10, 3, "a\r\nb");
        let mut d = Drawn::default();
        let first = d.next(&t);
        assert!(first.contains("\x1b[1;1H\x1b[0m\x1b[Ka") && first.contains("\x1b[2;1H\x1b[0m\x1b[Kb") && first.ends_with("\x1b[2;2H\x1b[?25h"));
        assert_eq!(d.next(&t), "");
        t.feed(b"c");
        assert_eq!(d.next(&t), "\x1b[2;1H\x1b[0m\x1b[Kbc\x1b[2;3H\x1b[?25h");
        // What a window makes of it is the same screen again.
        let mut again = Terminal::new(10, 3);
        again.feed(first.as_bytes());
        assert_eq!(again.screen(), "a\nb\n");
    }

    #[test]
    fn answers_what_programs_ask() {
        assert_eq!(Terminal::new(10, 3).feed(b"\x1b[6n"), b"\x1b[1;1R");
        assert_eq!(Terminal::new(10, 3).feed(b"\x1b]11;?\x07"), b"\x1b]11;rgb:0000/0000/0000\x07");
        let t = terminal(10, 3, "\x1b]0;Fix it\x07\x1b]9;4;1;20\x07");
        assert_eq!((t.title.as_str(), t.progress.as_str()), ("Fix it", "4;1;20"));
    }

    #[test]
    fn done_only_after_work() {
        use Status::*;
        let mut r = None;
        assert_eq!(settle(Idle, Working, true, &mut r, false), Working);
        assert_eq!(settle(Working, Idle, false, &mut r, false), Working);
        r = Some(Instant::now() - Duration::from_secs(1));
        assert_eq!(settle(Working, Idle, false, &mut r, false), Done);
        assert_eq!((settle(Done, Idle, true, &mut r, false), settle(Done, Blocked, true, &mut r, false)), (Done, Blocked));
        r = Some(Instant::now() - Duration::from_secs(1));
        assert_eq!(settle(Working, Idle, true, &mut r, true), Idle);
    }

    #[test]
    fn comes_back_with_its_conversation() {
        let k = |agent: &str, talk: &str, run: &str| Kept { agent: Some(agent.into()), talk: Some(talk.into()), run: Some(run.into()), ..Default::default() }.again();
        assert_eq!(k("claude", "0b9f6c1e-aa11", "claude"), Some("claude --resume 0b9f6c1e-aa11".into()));
        assert_eq!(k("codex", "0b9f6c1e-aa11", "codex"), Some("codex resume 0b9f6c1e-aa11".into()));
        assert_eq!(k("claude", "x; rm -rf /", "claude"), Some("claude".into()));
        assert_eq!(k("amp", "", "amp"), Some("amp".into()));
        assert_eq!(Kept { run: Some("claude".into()), ..Default::default() }.again(), None);
        let with = |agent: &str, talk: Option<&str>, with: &str| Kept { agent: Some(agent.into()), talk: talk.map(String::from), run: Some(agent.into()), with: Some(("claude".into(), with.into())), ..Default::default() }.again();
        assert_eq!(with("claude", Some("0b9f6c1e-aa11"), "--effort max"), Some("claude --resume 0b9f6c1e-aa11 --effort max".into()));
        assert_eq!(with("claude", None, "--effort max"), Some("claude --effort max".into()));
        assert_eq!(with("codex", None, "--effort max"), Some("codex".into()));
    }

    #[test]
    fn nothing_of_the_terminal_before() {
        assert!(foreign("CLAUDECODE") && foreign("TMUX_PANE") && foreign("HERDR_SOCKET") && !foreign("PATH") && !foreign("CLAUDE_CONFIG_DIR") && !foreign("CLAUDE_CODE_OAUTH_TOKEN"));
    }
    #[test]
    fn what_an_agent_writes_again_is_there_once() {
        // As Claude Code does it: it wipes every row, and then writes its last lines for the new width.
        let words = |from: usize, to: usize, wide: usize| {
            let (mut out, mut row) = (vec![], String::new());
            for i in from..to {
                let w = format!("word{i}");
                if row.len() + w.len() + 1 > wide {
                    out.push(std::mem::take(&mut row));
                }
                row = if row.is_empty() { w } else { format!("{row} {w}") };
            }
            out.push(row);
            out.join("\r\n")
        };
        let all = |t: &Terminal| {
            let (above, rows) = (t.place().0 as i32, t.size().1 as i32);
            (-above..rows).map(|l| t.plain(l)).collect::<Vec<_>>().join(" ").split_whitespace().map(String::from).collect::<Vec<_>>()
        };
        let wipe = format!("\x1b[H{}\x1b[2K\x1b[H", "\x1b[2K\x1b[1B".repeat(9));
        let want: Vec<String> = (0..200).map(|i| format!("word{i}")).collect();
        // It begins in the middle of a row that is kept, long before the screen, and right on it.
        for (to, from) in [(34, 60), (34, 101), (34, 171), (90, 20), (90, 133)] {
            for size in [1 << 16, 7] {
                let mut t = Terminal::new(60, 10);
                t.feed(words(0, 200, 60).as_bytes());
                t.resize(to, 10, true, false);
                let b = format!("{wipe}{}", words(from, 200, to));
                b.as_bytes().chunks(size).for_each(|b| {
                    t.feed(b);
                });
                assert_eq!(all(&t), want, "{to} {from} {size}");
            }
        }
        // Without another size, nobody touches what is kept.
        let mut t = Terminal::new(60, 10);
        t.feed(words(0, 200, 60).as_bytes());
        t.feed(format!("{wipe}{}", words(60, 200, 60)).as_bytes());
        assert!(all(&t).len() > 250);
    }
}
