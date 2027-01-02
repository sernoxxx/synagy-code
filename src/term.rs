//! A terminal screen as the server sends it: absolute moves, colours, text. The server does the real emulation,
//! so this only needs to understand the small set of sequences in its frames.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use unicode_width::UnicodeWidthChar;

pub const DEFAULT: u32 = u32::MAX;
pub const BOLD: u8 = 1;
pub const DIM: u8 = 2;
pub const ITALIC: u8 = 4;
pub const UNDER: u8 = 8;
pub const INVERSE: u8 = 16;
pub const STRIKE: u8 = 32;
pub const WIDE: u8 = 64;
pub const TAIL: u8 = 128;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cell {
    pub c: char,
    pub fg: u32,
    pub bg: u32,
    pub at: u8,
    pub link: u16,
    /// When this cell appeared, in seconds of the app clock. Older than a second means settled.
    pub born: f32,
}

pub const OLD: f32 = -100.0;
const BLANK: Cell = Cell { c: ' ', fg: DEFAULT, bg: DEFAULT, at: 0, link: 0, born: OLD };

#[derive(Clone, Default)]
pub struct Screen {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<Cell>,
    pub cursor: (usize, usize),
    pub cursor_on: bool,
    pub links: Vec<String>,
    /// The colour that a program fills the whole screen with, instead of leaving it to the window.
    pub ground: Option<u32>,
}

fn indexed(i: u32) -> u32 {
    match i {
        // The sixteen base colours depend on the settings, so only their number is kept.
        0..=15 => crate::theme::NAMED | i,
        16..=231 => {
            let i = i - 16;
            let l = |v: u32| if v == 0 { 0 } else { 55 + v * 40 };
            l(i / 36) << 16 | l(i / 6 % 6) << 8 | l(i % 6)
        }
        _ => {
            let g = 8 + (i.min(255) - 232) * 10;
            g << 16 | g << 8 | g
        }
    }
}

#[derive(Clone, Copy)]
struct Pen {
    fg: u32,
    bg: u32,
    at: u8,
    link: u16,
}

impl Screen {
    pub fn new(cols: usize, rows: usize) -> Self {
        Self { cols, rows, cells: vec![BLANK; cols * rows], ..Default::default() }
    }
    pub fn row(&self, r: usize) -> &[Cell] {
        &self.cells[r * self.cols..(r + 1) * self.cols]
    }
    pub fn line(&self, r: usize) -> String {
        self.row(r).iter().filter(|c| c.at & TAIL == 0).map(|c| c.c).collect::<String>().trim_end().to_string()
    }

    /// A dark colour behind more than half of the screen. Once found it stays while much of it is left, so that nothing
    /// blinks when something large opens. On a light one the writing is dark, and that needs it.
    fn find_ground(&self) -> Option<u32> {
        let wide = (0..self.rows).filter_map(|r| self.row(r).iter().rposition(|c| c.bg != DEFAULT || c.c != ' ')).max()? + 1;
        let all = || (0..self.rows).flat_map(|r| &self.row(r)[..wide]).map(|c| c.bg);
        let share = |bg: u32| all().filter(|&b| b == bg).count() as f32 / (wide * self.rows) as f32;
        if let Some(bg) = self.ground.filter(|&bg| share(bg) > 0.2) {
            return Some(bg);
        }
        let (mut most, mut n) = (DEFAULT, 0);
        for bg in all() {
            if n == 0 {
                most = bg;
            }
            n += if bg == most { 1 } else { -1 };
        }
        let dark = most < crate::theme::NAMED && most.to_be_bytes().iter().all(|&v| v < 0x48);
        Some(most).filter(|&bg| dark && share(bg) > 0.5)
    }

    /// Reads text with colours. With `flow` a new line starts at every "\n" and the screen grows downwards.
    pub fn feed(&mut self, bytes: &[u8], flow: bool) {
        let text = String::from_utf8_lossy(bytes);
        let mut it = text.chars().peekable();
        let mut pen = Pen { fg: DEFAULT, bg: DEFAULT, at: 0, link: 0 };
        let (mut x, mut y) = (self.cursor.0, self.cursor.1);
        while let Some(c) = it.next() {
            match c {
                '\x1b' => match it.next() {
                    Some('[') => {
                        let (mut p, mut end) = (String::new(), ' ');
                        for c in it.by_ref() {
                            if ('@'..='~').contains(&c) {
                                end = c;
                                break;
                            }
                            p.push(c);
                        }
                        let n = |i: usize, d: usize| p.split(';').nth(i).and_then(|v| v.parse().ok()).filter(|v| *v > 0).unwrap_or(d);
                        match end {
                            'm' => pen.set(&p),
                            'H' | 'f' => {
                                y = n(0, 1) - 1;
                                x = n(1, 1) - 1;
                            }
                            'G' => x = n(0, 1) - 1,
                            'd' => y = n(0, 1) - 1,
                            'A' => y = y.saturating_sub(n(0, 1)),
                            'B' => y += n(0, 1),
                            'C' => x += n(0, 1),
                            'D' => x = x.saturating_sub(n(0, 1)),
                            'J' => {
                                let from = if p.starts_with(['2', '3']) { 0 } else { (y * self.cols + x).min(self.cells.len()) };
                                self.cells[from..].fill(BLANK);
                            }
                            'K' if y < self.rows => {
                                let a = y * self.cols;
                                let (from, to) = match p.as_str() {
                                    "1" => (0, (x + 1).min(self.cols)),
                                    "2" => (0, self.cols),
                                    _ => (x.min(self.cols), self.cols),
                                };
                                self.cells[a + from..a + to].fill(Cell { bg: pen.bg, ..BLANK });
                            }
                            'h' | 'l' if p == "?25" => self.cursor_on = end == 'h',
                            _ => {}
                        }
                    }
                    Some(']') => {
                        let mut s = String::new();
                        while let Some(c) = it.next() {
                            if c == '\x07' {
                                break;
                            }
                            if c == '\x1b' {
                                it.next();
                                break;
                            }
                            s.push(c);
                        }
                        if let Some(l) = s.strip_prefix("8;").and_then(|l| l.split_once(';')).map(|l| l.1) {
                            pen.link = match l {
                                "" => 0,
                                _ => match self.links.iter().position(|k| k == l) {
                                    Some(i) => i as u16 + 1,
                                    None if self.links.len() < 4000 => {
                                        self.links.push(l.into());
                                        self.links.len() as u16
                                    }
                                    None => 0,
                                },
                            };
                        }
                    }
                    Some('P' | '_' | '^') => {
                        while let Some(c) = it.next() {
                            if c == '\x1b' {
                                it.next();
                                break;
                            }
                        }
                    }
                    _ => {}
                },
                '\n' => {
                    y += 1;
                    if flow {
                        x = 0;
                    }
                }
                '\r' => x = 0,
                '\t' => x = (x / 8 + 1) * 8,
                c if (c as u32) < 32 || c == '\x7f' => {}
                c => {
                    let w = c.width().unwrap_or(0);
                    if w == 0 {
                        continue;
                    }
                    if flow {
                        while y >= self.rows {
                            self.rows += 1;
                            self.cells.extend(std::iter::repeat_n(BLANK, self.cols));
                        }
                    }
                    if y < self.rows && x + w <= self.cols {
                        let i = y * self.cols + x;
                        let at = pen.at | if w == 2 { WIDE } else { 0 };
                        self.cells[i] = Cell { c, fg: pen.fg, bg: pen.bg, at, link: pen.link, born: OLD };
                        if w == 2 {
                            self.cells[i + 1] = Cell { c: ' ', fg: pen.fg, bg: pen.bg, at: TAIL, link: pen.link, born: OLD };
                        }
                    }
                    x += w;
                }
            }
        }
        self.cursor = (x, y);
        self.ground = self.find_ground();
    }

    /// Compares with the screen before: how many rows the text moved up, and which words are new.
    /// New words get a birth time so that they can fade in one after the other.
    pub fn follow(&mut self, old: &Screen, now: f32, words: bool) -> i32 {
        if old.cols != self.cols || old.rows == 0 {
            return 0;
        }
        let hash = |s: &Screen, r: usize| {
            let mut h = DefaultHasher::new();
            let mut n = 0;
            for c in s.row(r) {
                c.c.hash(&mut h);
                n += (c.c != ' ') as u32;
            }
            if n < 2 || rule(s.row(r)) { 0 } else { h.finish() }
        };
        let a: Vec<u64> = (0..old.rows).map(|r| hash(old, r)).collect();
        let b: Vec<u64> = (0..self.rows).map(|r| hash(self, r)).collect();
        let score = |k: i32| b.iter().enumerate().filter(|(i, h)| **h != 0 && a.get((*i as i32 + k) as usize) == Some(h)).count();
        let still = score(0);
        let (mut best, mut shift) = (still, 0);
        let filled = b.iter().filter(|h| **h != 0).count();
        if still < filled {
            for k in (1..self.rows as i32).flat_map(|k| [k, -k]) {
                let s = score(k);
                if s > best && s >= 2 {
                    (best, shift) = (s, k);
                }
            }
        }
        // Another screen altogether: nothing to follow.
        let fresh = best * 4 < filled && filled > 6;
        let mut new = vec![];
        for r in 0..self.rows {
            let o = r as i32 + shift;
            let from = (o >= 0 && (o as usize) < old.rows).then(|| old.row(o as usize));
            let start = if quiet_row(self.row(r), from) { self.cols } else { first_new(self.row(r), from) };
            for c in 0..self.cols {
                let i = r * self.cols + c;
                let was = from.map(|f| f[c]);
                let me = &mut self.cells[i];
                me.born = match was {
                    Some(w) if w.c == me.c && c < start => w.born,
                    _ => OLD,
                };
                if words && !fresh && c >= start && me.c != ' ' {
                    new.push(i);
                }
            }
        }
        if !new.is_empty() {
            let gap = |a: usize, b: usize| b != a + 1 || b % self.cols == 0;
            let count = 1 + new.windows(2).filter(|w| gap(w[0], w[1])).count();
            let step = (0.6 / count as f32).min(0.034);
            let mut t = now;
            for (n, &i) in new.iter().enumerate() {
                if n > 0 && gap(new[n - 1], i) {
                    t += step;
                }
                self.cells[i].born = t;
            }
        }
        if fresh { 0 } else { shift }
    }

    /// What stands beside the list of sessions that Grok has at the left of a wide screen, if that is open.
    pub fn beside(&self) -> Option<Screen> {
        let top = (0..self.rows.min(4)).find(|&r| self.first(r) == Some('+') && self.line(r).trim_start().starts_with("+ New Agent"))?;
        let x = self.row(top).iter().position(|c| c.c == '│')? + 1;
        let cells = (0..self.rows).flat_map(|r| self.row(r)[x..].to_vec()).collect();
        Some(Screen { cols: self.cols - x, cells, cursor: (self.cursor.0.saturating_sub(x), self.cursor.1), ..self.clone() })
    }

    /// The agent's own input box, if it is there.
    pub fn input_box(&self) -> Option<Input> {
        if let Some(s) = self.beside() {
            return s.input_box();
        }
        let last = (0..self.rows).rev().find(|&r| !self.blank(r))?;
        // A line that starts with a prompt, with a status line below.
        let bare = || {
            let r = (last.saturating_sub(5)..=last).rev().find(|&r| self.first(r) == Some('›'))?;
            let text = self.line(r);
            let numbered = text.trim_start_matches(['›', ' ']).starts_with(|c: char| c.is_ascii_digit());
            let ruled = r > 0 && rule(self.row(r - 1));
            (!numbered && self.typed(r, r + 1, &['›'])?.is_empty()).then(|| Input { from: r - ruled as usize, low: r + 1, to: last + 1, text: String::new(), at: 0 })
        };
        self.ruled(last).or_else(|| self.tinted(last)).or_else(bare).or_else(|| self.barred(last))
    }

    /// A field of another colour with a prompt in it, as Codex has it where it knows the colour behind its text. Its
    /// commands are listed above it, and what was said before looks the same, but the cursor is not in that.
    fn tinted(&self, last: usize) -> Option<Input> {
        let own = |r: usize| {
            let row = self.row(r);
            let wide = row.iter().rposition(|c| c.bg != DEFAULT || c.c != ' ')? + 1;
            Some(row[0].bg).filter(|&bg| bg != DEFAULT && wide > 20 && row.iter().filter(|c| c.bg == bg).count() * 10 > wide * 9)
        };
        let b = (last.saturating_sub(5)..=last).rev().find(|&r| own(r).is_some())? + 1;
        let bg = own(b - 1);
        let a = (b.saturating_sub(TALL)..b).rev().take_while(|&r| own(r) == bg).last()?;
        let r = (a..b).find(|&r| !self.blank(r) && self.first(r) == Some('›'))?;
        let start = self.row(r).iter().position(|c| c.c == '›')? + 2;
        let text = self.typed(r, b, &['›'])?;
        let here = self.cursor_on && (r..b).contains(&self.cursor.1);
        (text.is_empty() || here).then(|| Input { from: a, low: b, to: last.max(b - 1) + 1, at: self.caret(&text, r, b, start), text })
    }

    /// Two rules with a prompt between them.
    fn ruled(&self, last: usize) -> Option<Input> {
        const MARKS: [char; 3] = ['❯', '>', '›'];
        let b = (0..=last).rev().find(|&r| edge(self.row(r), '▀'))?;
        let a = (b.saturating_sub(TALL)..b).rev().find(|&r| edge(self.row(r), '▄'))?;
        if b - a < 2 || !matches!(self.first(a + 1), Some('❯' | '>' | '›' | '│')) {
            return None;
        }
        let start = self.row(a + 1).iter().position(|c| MARKS.contains(&c.c))? + 2;
        let empty = b - a < 9 && self.joined(a + 1, a + 2, start, self.cols).is_empty();
        let text = if empty { String::new() } else { self.typed(a + 1, b, &MARKS)? };
        // Only a list of commands takes more room below it than a few lines about the state.
        if last - b > 14 && !text.starts_with(['/', '@', '$', '#']) {
            return None;
        }
        // Gemini says between a rule and the box what it may do by itself.
        let from = if a > 1 && !rule(self.row(a)) && rule(self.row(a - 2)) { a - 2 } else { a };
        Some(Input { from, low: b + 1, to: last + 1, at: self.caret(&text, a + 1, b, start), text })
    }

    /// A bar on the left that ends in a corner, as OpenCode has it: some room, the text, some room, and a line with the
    /// agent and its model.
    fn barred(&self, last: usize) -> Option<Input> {
        let b = (0..=last).rev().find(|&r| self.first(r) == Some('╹') && self.row(r).iter().any(|c| c.c == '▀'))?;
        let x = self.row(b).iter().position(|c| c.c == '╹')?;
        let wide = self.row(b)[x + 1..].iter().take_while(|c| c.c == '▀').count();
        let own = self.row(b.checked_sub(1)?).get(x + 1)?.bg;
        let mut a = b;
        // The list of commands above it has a bar on both sides.
        while a > 0 && self.first(a - 1) == Some('┃') && self.row(a - 1)[x].c == '┃' && self.row(a - 1)[x + 1].bg == own && !self.row(a - 1)[x + 1..].iter().any(|c| c.c == '┃') {
            a -= 1;
        }
        // What lies over it is no text, and the keys are for that.
        if b < a + 4 || (a..b).any(|r| self.row(r)[x + 1..x + 1 + wide].iter().any(|c| c.bg != own)) || self.covered() {
            return None;
        }
        let text = self.joined(a + 1, b - 2, x + 3, x + 1 + wide);
        Some(Input { from: a, low: last + 1, to: last + 1, at: self.caret(&text, a + 1, b - 2, x + 3), text })
    }

    /// Whether a window of OpenCode is open: a field of another colour, with a title and "esc" at its upper edge.
    fn covered(&self) -> bool {
        (1..self.rows.saturating_sub(1)).any(|r| {
            let row = self.row(r);
            let titled = |e: usize| {
                let bg = row[e].bg;
                let from = row[..e].iter().rposition(|c| c.bg != bg).map_or(0, |i| i + 1);
                let to = row[e..].iter().position(|c| c.bg != bg).map_or(self.cols, |i| i + e);
                let plain = |r: usize| self.row(r)[from..to].iter().all(|c| c.c == ' ' && c.bg == bg);
                from > 0 && to < self.cols && to - from > 30 && row[from..e].iter().any(|c| c.c != ' ') && row[to - 1].c == ' ' && plain(r - 1) && plain(r + 1)
            };
            row.windows(5).enumerate().any(|(i, w)| w.iter().map(|c| c.c).eq(" esc ".chars()) && titled(i + 1))
        })
    }

    pub fn blank(&self, r: usize) -> bool {
        self.row(r).iter().all(|c| c.c == ' ')
    }
    fn first(&self, r: usize) -> Option<char> {
        self.row(r).iter().find(|c| !c.c.is_whitespace()).map(|c| c.c)
    }

    /// What stands in an input box, with its folded lines joined. None if it is a list to choose from.
    fn typed(&self, from: usize, to: usize, marks: &[char]) -> Option<String> {
        let at = self.row(from).iter().position(|c| marks.contains(&c.c))? + 2;
        // The caret may stand on the first letter of a hint, and then that one is not pale.
        let two = self.row(from).get(at..at + 2)?;
        if two[0].at & INVERSE != 0 && two[1].c != ' ' && pale(&two[1]) {
            return Some(String::new());
        }
        let out = self.joined(from, to, at, self.cols);
        let numbered = out.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(". ") && !out.starts_with('.');
        (!numbered).then_some(out)
    }
    fn joined(&self, from: usize, to: usize, at: usize, right: usize) -> String {
        let line = |r: usize| {
            let row = &self.row(r)[..right.min(self.cols)];
            // A hint, pale or behind the text, is not part of it.
            let end = row.iter().rposition(|c| !matches!(c.c, ' ' | '\u{a0}' | '│' | '┃' | '█') && !pale(c)).map_or(at, |i| i + 1).max(at.min(row.len()));
            row.get(at..end).unwrap_or(&[]).iter().filter(|c| c.at & TAIL == 0).map(|c| c.c).collect::<String>()
        };
        let mut out = line(from);
        let mut len = out.chars().count();
        for r in from + 1..to {
            let next = line(r);
            // It was folded if its next word had no room any more.
            let word = next.split(' ').next().map_or(0, |w| w.chars().count());
            let folded = word > 0 && len > 0 && at + len + word + 4 > right;
            out.push(if folded { ' ' } else { '\n' });
            out.push_str(&next);
            len = next.chars().count();
        }
        out.trim().into()
    }
    /// How many characters are before the caret, with the spaces behind the text. Some agents paint one of their own.
    fn caret(&self, text: &str, from: usize, to: usize, start: usize) -> usize {
        let own = (from..to).find_map(|r| self.row(r).iter().position(|c| c.at & INVERSE != 0).map(|x| (x, r)));
        let all = text.chars().count();
        match own.or(Some(self.cursor).filter(|c| self.cursor_on && (from..to).contains(&c.1))) {
            Some((x, r)) if r == from && !text.contains('\n') => self.row(r)[start.min(self.cols)..x.clamp(start.min(self.cols), self.cols)].iter().filter(|c| c.at & TAIL == 0).count(),
            _ => all,
        }
    }

    /// The mode that an agent says it works in, beside its input box and in its own words.
    pub fn mode(&self, agent: &str, b: &Input) -> Option<String> {
        let below = (b.low..b.to).map(|r| self.line(r));
        let word = match agent {
            // "⏵⏵ auto mode on (shift+tab to cycle)"
            "claude" => below.filter_map(|l| Some(l.trim().strip_prefix(['⏵', '⏸'])?.trim_start_matches('⏵').split(" on").next()?.to_string())).next()?,
            // "Plan mode (shift+tab to cycle)", and nothing at all while it is not planning.
            "codex" => if below.into_iter().any(|l| l.contains("Plan mode")) { "plan".into() } else { "default".into() },
            // "plan · Gemini Neon · high" on the right, where a model begins with a capital letter.
            "agy" => {
                let l = below.filter(|l| l.contains(" · ")).last()?;
                let first = l.rsplit("  ").next()?.split(" · ").next()?.trim().to_string();
                if first.starts_with(char::is_lowercase) { first } else { "manual".into() }
            }
            // "plan Shift+Tab to manual", and only the second half while everything is asked for.
            "gemini" => {
                let l = (b.from..b.low).map(|r| self.line(r)).find(|l| l.contains("Shift+Tab to"))?;
                let w = l.split("Shift+Tab to").next()?.trim().trim_start_matches("auto-").to_string();
                if w.is_empty() { "manual".into() } else { w }
            }
            // "╰──── Grok 4.7 (high) · Fast · plan ─╯", and no word for it where it asks before it acts.
            "grok" | "cursor" => {
                let l = (b.from..b.low).rev().map(|r| self.line(r)).find(|l| crate::models::edge(l).is_some())?;
                crate::models::edge(&l)?.skip(1).filter(|w| !w.eq_ignore_ascii_case("Fast")).last().unwrap_or("agent").to_string()
            }
            // "Build · Claude Sonnet 5.5 Anthropic · low"
            "opencode" | "kilo" => {
                let r = (b.from..b.to).find(|&r| self.first(r) == Some('╹'))?;
                self.line(r - 1).trim_start_matches([' ', '┃']).split_once(" · ")?.0.to_string()
            }
            _ => return None,
        };
        let word = word.trim().trim_end_matches(" mode").replace('-', " ");
        let mut c = word.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect())
    }

    /// The screen without the input box, while a command is typed there. What the agent lists for it stays. `known` is
    /// what stood below the box before.
    pub fn without(&self, b: &Input, known: &[String]) -> Screen {
        let old = |r: usize| {
            let l = self.line(r);
            l.split_whitespace().all(|w| known.iter().any(|k| k.split_whitespace().any(|o| o == w)))
        };
        let keep = (0..b.from).chain((b.low..b.to).filter(|&r| !old(r)));
        let mut out = Screen { cells: keep.flat_map(|r| self.row(r).to_vec()).collect(), cursor_on: false, ..self.clone() };
        out.cells.resize(self.cells.len(), BLANK);
        out
    }

    pub fn last_row(&self) -> usize {
        (0..self.rows).rev().find(|&r| self.row(r).iter().any(|c| c.c != ' ')).map_or(0, |r| r + 1)
    }
}

/// The most rows that belong to one input box.
const TALL: usize = 30;

/// The input box of an agent: the rows it takes, and what stands in it.
#[derive(Clone, PartialEq, Debug)]
pub struct Input {
    pub from: usize,
    /// Where the box itself ends. The rows from there on tell about the state, or list commands.
    pub low: usize,
    pub to: usize,
    pub text: String,
    /// The characters before the caret.
    pub at: usize,
}

fn pale(c: &Cell) -> bool {
    if c.at & DIM != 0 {
        return true;
    }
    if c.fg == DEFAULT {
        return false;
    }
    if c.fg & 0xff00_0000 == crate::theme::NAMED {
        return matches!(c.fg & 255, 0 | 8);
    }
    let (r, g, b) = ((c.fg >> 16) & 255, (c.fg >> 8) & 255, c.fg & 255);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    hi < 190 && hi - lo < 40
}

fn rule(r: &[Cell]) -> bool {
    let bars = r.iter().filter(|c| matches!(c.c, '─' | '━' | '╌')).count();
    bars >= 8 && bars * 10 >= r.iter().filter(|c| c.c != ' ').count() * 6
}

/// The upper or lower edge of an input box: a rule, or half blocks.
fn edge(r: &[Cell], half: char) -> bool {
    let n = r.iter().filter(|c| c.c == half).count();
    // Grok writes its model and its mode into the lower edge, and in a narrow session they take most of it.
    let mut own = r.iter().filter(|c| c.c != ' ');
    let ends = own.next().map(|c| c.c).zip(own.next_back().map(|c| c.c));
    let round = matches!(ends, Some(('╭', '╮') | ('╰', '╯'))) && r.iter().filter(|c| c.c == '─').count() >= 2;
    rule(r) || round || n > 20 && n * 10 > r.iter().filter(|c| c.c != ' ').count() * 9
}

/// The column from which a line is new: after the part it shares with the line that stood there before.
fn first_new(row: &[Cell], old: Option<&[Cell]>) -> usize {
    let Some(old) = old else { return 0 };
    let same = row.iter().zip(old).take_while(|(a, b)| a.c == b.c).count();
    if same < row.len() && row[same..].iter().all(|c| c.c == ' ') { row.len() } else { same }
}

/// A line that only counts or spins: most of it is the same as before, and nothing was added at its end.
fn quiet_row(row: &[Cell], old: Option<&[Cell]>) -> bool {
    if spinner(row) {
        return true;
    }
    let Some(old) = old else { return false };
    let same = row.iter().zip(old).take_while(|(a, b)| a.c == b.c).count();
    let left = |r: &[Cell]| r.iter().skip(same).filter(|c| c.c != ' ').count();
    if left(old) == 0 {
        return false;
    }
    let all = row.iter().filter(|c| c.c != ' ').count();
    let kept = row.iter().zip(old).filter(|(a, b)| a.c != ' ' && a.c == b.c).count();
    kept * 2 > all
}

/// Lines that change all the time, such as "✻ Thinking… (12s)".
fn spinner(r: &[Cell]) -> bool {
    r.iter().find(|c| c.c != ' ').is_some_and(|c| matches!(c.c, '✻' | '✽' | '✶' | '✳' | '✢' | '·' | '*' | '⬝' | '■' | '\u{2800}'..='\u{28ff}'))
}

impl Pen {
    fn set(&mut self, p: &str) {
        let v: Vec<u32> = p.split([';', ':']).map(|s| s.parse().unwrap_or(0)).collect();
        let mut i = 0;
        while i < v.len() {
            match v[i] {
                0 => (self.fg, self.bg, self.at) = (DEFAULT, DEFAULT, 0),
                1 => self.at |= BOLD,
                2 => self.at |= DIM,
                3 => self.at |= ITALIC,
                4 => self.at |= UNDER,
                7 => self.at |= INVERSE,
                9 => self.at |= STRIKE,
                22 => self.at &= !(BOLD | DIM),
                23 => self.at &= !ITALIC,
                24 => self.at &= !UNDER,
                27 => self.at &= !INVERSE,
                29 => self.at &= !STRIKE,
                30..=37 => self.fg = indexed(v[i] - 30),
                90..=97 => self.fg = indexed(v[i] - 82),
                39 => self.fg = DEFAULT,
                40..=47 => self.bg = indexed(v[i] - 40),
                100..=107 => self.bg = indexed(v[i] - 92),
                49 => self.bg = DEFAULT,
                k @ (38 | 48 | 58) => {
                    let c = match v.get(i + 1) {
                        Some(5) => {
                            i += 2;
                            indexed(*v.get(i).unwrap_or(&7))
                        }
                        Some(2) => {
                            i += 4;
                            let g = |n: usize| v.get(n).copied().unwrap_or(0).min(255);
                            g(i - 2) << 16 | g(i - 1) << 8 | g(i)
                        }
                        _ => DEFAULT,
                    };
                    match k {
                        38 => self.fg = c,
                        48 => self.bg = c,
                        _ => {}
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
}

/// The text of a session for its small card: no input box, no rules, lines folded to `cols`.
pub fn small(s: &Screen, cols: usize, keep_options: bool) -> Screen {
    let end = s.input_box().map_or(s.last_row(), |b| b.from);
    // With answer buttons in the card, the options and the hints below them only take room.
    let end = if keep_options { end } else { crate::forms::question(s).map_or(end, |q| q.row) };
    let mut out = Screen::new(cols.max(8), 0);
    let cols = out.cols;
    let mut blank = true;
    let indent = |r: &[Cell]| r.iter().take_while(|c| c.c == ' ').count();
    let length = |r: &[Cell]| r.iter().rposition(|c| c.c != ' ').map_or(0, |i| i + 1);
    let width = (0..end).filter(|&r| !rule(s.row(r))).map(|r| length(s.row(r))).max().unwrap_or(0);
    let mut r = 0;
    while r < end {
        let row = s.row(r);
        r += 1;
        let len = length(row);
        if rule(row) || spinner(row) {
            continue;
        }
        if len == 0 {
            if !blank {
                out.cells.extend(std::iter::repeat_n(BLANK, cols));
                out.rows += 1;
            }
            blank = true;
            continue;
        }
        blank = false;
        // The agent folded this line for its own width: join it with what follows before folding it anew.
        let mut line = row[..len].to_vec();
        let mut last = len;
        while r < end {
            let next = s.row(r);
            let (pad, to) = (indent(next), length(next));
            let word = next[pad.min(to)..to].iter().take_while(|c| c.c != ' ').count();
            let fits = next.get(pad).is_some_and(|c| c.c.is_alphanumeric() || "\"'`(".contains(c.c)) && pad <= indent(row) + 2 && pad > 0;
            if to == 0 || !fits || last + 1 + word <= width.max(40) || option(&s.line(r)).is_some() {
                break;
            }
            line.push(Cell { c: ' ', ..line[line.len() - 1] });
            line.extend_from_slice(&next[pad..to]);
            last = to;
            r += 1;
        }
        let (row, len) = (&line, line.len());
        let pad = indent(row).min(cols / 4);
        let mut from = indent(row);
        let mut first = true;
        while from < len {
            let lead = if first { pad } else { (pad + 2).min(cols / 3) };
            let room = cols - lead;
            let mut to = (from + room).min(len);
            if to < len {
                if let Some(i) = row[from..=to].iter().rposition(|c| c.c == ' ').filter(|i| *i > room / 3) {
                    to = from + i;
                }
            }
            let at = out.cells.len();
            out.cells.extend(std::iter::repeat_n(BLANK, cols));
            out.rows += 1;
            out.cells[at + lead..at + lead + to - from].copy_from_slice(&row[from..to]);
            from = to + row[to..len].iter().take_while(|c| c.c == ' ').count();
            first = false;
        }
    }
    while out.rows > 0 && out.row(out.rows - 1).iter().all(|c| c.c == ' ') {
        out.rows -= 1;
        out.cells.truncate(out.rows * cols);
    }
    out.links = s.links.clone();
    out
}

/// "❯ 1. Yes" gives (1, "Yes").
pub fn option(line: &str) -> Option<(u8, String)> {
    let t = line.trim_start_matches([' ', '│', '┃', '❯', '›', '>', '●', '\u{a0}']);
    let n = t.chars().next()?.to_digit(10).filter(|n| *n > 0)? as u8;
    let rest = t[1..].strip_prefix(['.', ')'])?;
    let rest = rest.strip_prefix(' ')?.trim().trim_end_matches(['│', '┃', ' ']);
    (!rest.is_empty()).then(|| (n, rest.to_string()))
}

/// Claude Code asks whether it shall really change its model or effort.
pub fn switches(s: &Screen) -> bool {
    let lines: Vec<String> = (0..s.last_row()).map(|r| s.line(r).trim().to_string()).filter(|l| !l.is_empty()).collect();
    let last = &lines[lines.len().saturating_sub(12)..];
    last.last().is_some_and(|l| l.contains("enter to confirm")) && last.iter().any(|l| l == "Switch model?" || l == "Change effort level?")
}

/// What an agent is doing, from its last tool line: (tool, rest).
pub fn doing(s: &Screen) -> Option<(String, String)> {
    for r in (0..s.last_row()).rev() {
        let l = s.line(r);
        let t = l.trim_start();
        let Some(t) = t.strip_prefix(['●', '⏺', '•', '✦']).map(str::trim_start) else { continue };
        if let Some((tool, rest)) = t.split_once('(') {
            if !tool.is_empty() && tool.len() < 24 && tool.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '_') {
                return Some((tool.trim().into(), rest.split_once(')').map_or(rest, |r| r.0).trim_end_matches('…').into()));
            }
        }
        for verb in ["Ran ", "Running ", "Read ", "Edited ", "Explored ", "Added "] {
            if let Some(rest) = t.strip_prefix(verb) {
                return Some((verb.trim().into(), rest.into()));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(cols: usize, text: &str) -> Screen {
        let mut s = Screen::new(cols, 0);
        s.feed(text.as_bytes(), true);
        s
    }

    #[test]
    fn colours_and_positions() {
        let mut s = Screen::new(10, 2);
        s.feed(b"\x1b[?2026h\x1b[2J\x1b[2;3H\x1b[0;1;38;2;1;2;3;49mhi\x1b[0m!\x1b[?25h", false);
        assert_eq!(s.line(1), "  hi!");
        let c = s.row(1)[2];
        assert_eq!((c.fg, c.at & BOLD), (0x010203, BOLD));
        assert_eq!(s.row(1)[4].fg, DEFAULT);
        assert!(s.cursor_on);
    }

    #[test]
    fn a_colour_behind_everything_is_the_ground() {
        let paint = |bg: &str, rows: usize| format!("\x1b[{bg}m{}\x1b[0m", vec![" ".repeat(40); rows].join("\n"));
        let grok = paint("48;2;20;20;20", 10);
        assert_eq!(screen(200, &grok).ground, Some(0x141414));
        // A field of its own colour is none, and neither is a light one, one of the sixteen, or nothing.
        assert_eq!(screen(200, &format!("{}\n{}", vec!["word ".repeat(8); 10].join("\n"), paint("48;2;40;40;40", 3))).ground, None);
        assert_eq!(screen(200, &paint("48;2;250;250;250", 10)).ground, None);
        assert_eq!(screen(200, &paint("44", 10)).ground, None);
        assert_eq!(screen(200, "").ground, None);
        // It stays while something large lies over it, and goes with the program.
        let mut s = Screen::new(40, 10);
        s.feed(grok.as_bytes(), false);
        for r in 0..10 {
            s.feed(format!("\x1b[{};1H{}", r + 1, paint("48;2;20;20;20", 1)).as_bytes(), false);
        }
        assert_eq!(s.ground, Some(0x141414));
        for r in 0..7 {
            s.feed(format!("\x1b[{};1H{}", r + 1, paint("48;2;40;60;40", 1)).as_bytes(), false);
        }
        assert_eq!(s.ground, Some(0x141414));
        s.feed(b"\x1b[0m\x1b[2J", false);
        assert_eq!(s.ground, None);
    }

    #[test]
    fn moved_text_keeps_its_age_and_new_words_are_born() {
        let old = screen(12, "one two\nthree four\nfive\nsix seven");
        let mut new = screen(12, "three four\nfive\nsix seven\nnew words");
        assert_eq!(new.follow(&old, 5.0, true), 1);
        assert_eq!(new.row(2)[0].born, OLD);
        assert_eq!(new.row(3)[0].born, 5.0);
        assert!(new.row(3)[4].born > 5.0);
    }

    #[test]
    fn a_replaced_line_is_new_as_a_whole_but_a_counter_is_not() {
        let old = screen(40, "one line\ntwo lines\nthree lines\nUpdate(src/a.ts)\nRunning for 12 s");
        let mut new = screen(40, "one line\ntwo lines\nthree lines\nThe price is right now\nRunning for 13 s");
        new.follow(&old, 5.0, true);
        assert!(new.row(3)[..3].iter().all(|c| c.born >= 5.0));
        assert!(new.row(4).iter().all(|c| c.born == OLD));
    }

    #[test]
    fn finds_the_input_box_and_what_stands_in_it() {
        let rules = "────────────";
        let s = screen(20, &format!("● Done\n\n{rules}\n❯\u{a0}\n{rules}\n  status"));
        assert_eq!(s.input_box(), Some(Input { from: 2, low: 5, to: 6, text: String::new(), at: 0 }));
        let typed = |cols, mark: &str, text: &str| screen(cols, &format!("● Done\n\n{rules}\n{mark} {text}\n{rules}\n  status")).input_box().map(|b| (b.from, b.text));
        assert_eq!(typed(20, "❯", "hello"), Some((2, "hello".into())));
        assert_eq!(typed(40, "›", "hello\x1b[2m there"), Some((2, "hello".into())));
        // Folded lines are one line again, others stay apart.
        assert_eq!(typed(20, "❯", "please go on until\n  it is done\n\n  thanks"), Some((2, "please go on until it is done\n\nthanks".into())));
        // The caret stands on the first letter of a hint.
        assert_eq!(typed(40, "❯", "\x1b[7mP\x1b[0m\x1b[2mress up to edit\x1b[0m").map(|t| t.1), Some(String::new()));
        let menu = screen(30, "Run it?\n› 1. Yes\n  2. No");
        assert_eq!(menu.input_box(), None);
        assert_eq!(typed(30, "❯", "1. Yes\n  2. No"), None);
    }

    #[test]
    fn joins_what_the_agent_folded() {
        let s = screen(48, "● The build is clean. Next I check the row on\n  a narrow screen.\n\n● Short.\n  Another line");
        let k = small(&s, 80, true);
        assert_eq!(k.line(0), "● The build is clean. Next I check the row on a narrow screen.");
        assert_eq!(k.line(2), "● Short.");
    }

    #[test]
    fn folds_long_lines() {
        let s = small(&screen(60, "● one two three four five six seven"), 16, true);
        assert_eq!((s.line(0).as_str(), s.line(1).as_str()), ("● one two three", "  four five six"));
    }

    /// OpenCode with this text in its box, and something above it.
    fn opencode(above: &str, text: &str) -> Screen {
        let bar = |t: &str| format!("  \x1b[34m┃\x1b[39;48;5;236m  {t:32}\x1b[49m\n");
        let box_ = [bar(""), bar(text), bar(""), bar("Build · Iceman Free Own · low")].concat();
        screen(44, &format!("{above}{box_}  ╹{}\n  ~/app   ctrl+p commands", "▀".repeat(34)))
    }

    #[test]
    fn finds_the_box_of_opencode() {
        let find = |above: &str, text: &str| opencode(above, text).input_box().map(|b| (b.from, b.text, b.at));
        assert_eq!(find("Done\n\n", ""), Some((2, String::new(), 0)));
        assert_eq!(find("Done\n\n", "\x1b[2mAsk anything                    \x1b[22m"), Some((2, String::new(), 0)));
        assert_eq!(find("Done\n\n", "/mod"), Some((2, "/mod".into(), 4)));
        // Its commands stand right above the box, between two bars.
        assert_eq!(find("Done\n  ┃ /models   Switch model       ┃\n", "/mod"), Some((2, "/mod".into(), 4)));
        // On its first screen there is a lot of room below.
        let mut s = opencode("", "");
        s.cells.extend(vec![BLANK; 44 * 30]);
        s.rows += 30;
        assert_eq!(s.input_box().map(|b| b.from), Some(0));
        // While a window of its own is open, the keys are for that.
        let line = |t: &str| format!("    \x1b[48;5;234m  {t:32}\x1b[49m\n");
        let list = [line(""), line("Select model               esc"), line(""), line("Iceman Free")].concat();
        assert_eq!(find(&list, ""), None);
    }

    #[test]
    fn finds_the_box_of_gemini_and_long_lists_of_commands() {
        let rule = "─".repeat(30);
        let s = screen(30, &format!("Hi\n{rule}\n plan   Shift+Tab to manual\n{}\n > \x1b[2mType here\x1b[22m\n{}\n /model\n Auto", "▄".repeat(30), "▀".repeat(30)));
        let b = s.input_box().unwrap();
        assert_eq!((b.from, b.low, b.to, b.text.as_str(), s.mode("gemini", &b)), (1, 6, 8, "", Some("Plan".into())));
        // The text of a small session has more columns than the agent uses.
        assert!(screen(90, &format!("Hi\n{}\n > \x1b[2mType here\x1b[22m\n{}\n Auto", "▄".repeat(30), "▀".repeat(30))).input_box().is_some());
        let with = |text: &str| screen(30, &format!("Hi\n{rule}\n❯ {text}\n{rule}\n{}", "  /command\n".repeat(25))).input_box();
        assert_eq!(with("/c").map(|b| (b.from, b.low, b.to)), Some((1, 4, 29)));
        assert_eq!(with("said before"), None);
    }

    #[test]
    fn finds_the_box_of_codex_by_its_colour() {
        let on = |t: &str| format!("\x1b[48;2;30;30;30m{t:40}\x1b[49m\n");
        let with = |text: &str, cursor: Option<(usize, usize)>| {
            let mut s = screen(60, &format!("{}Fine\n› /model  choose\n{}{}{}  GPT-6.3 high · ~/app", on("› said before"), on(""), on(text), on("")));
            (s.cursor, s.cursor_on) = (cursor.unwrap_or_default(), cursor.is_some());
            s.input_box().map(|b| (b.from, b.low, b.to, b.text, b.at))
        };
        assert_eq!(with("› \x1b[2mAsk Codex to do anything\x1b[22m", None), Some((3, 6, 7, String::new(), 0)));
        assert_eq!(with("› /mod", Some((6, 4))), Some((3, 6, 7, "/mod".into(), 4)));
        // Something said before, or an answer to choose.
        assert_eq!(with("› said before", None), None);
        assert_eq!(with("› 1. Yes", Some((0, 4))), None);
    }

    #[test]
    fn the_box_of_grok_has_its_model_and_its_mode_in_the_edge() {
        let at = |typed: &str, edge: &str| {
            let (bar, room) = ("─".repeat(76 - edge.chars().count()), " ".repeat(74 - typed.chars().count()));
            let s = screen(90, &format!("  Done.\n\n  ╭{}╮\n  │ ❯ {typed}{room} │\n  ╰{bar} {edge} ─╯\n\n  Shift+Tab:mode  │  Ctrl+x:shortcuts", "─".repeat(79)));
            let b = s.input_box().unwrap();
            (b.from, b.low, b.text.clone(), s.mode("grok", &b).unwrap())
        };
        assert_eq!(at("", "Grok 4.7 (high)"), (2, 5, "".into(), "Agent".into()));
        assert_eq!(at("", "Grok 4.7 (high) · Fast"), (2, 5, "".into(), "Agent".into()));
        assert_eq!(at("/mod", "Grok 4.7 (high) · Fast · always-approve"), (2, 5, "/mod".into(), "Always approve".into()));
        assert_eq!(at("", "Auto · plan").3, "Plan");
        // In a narrow session only a few dashes remain on the lower edge.
        let narrow = screen(56, &format!("  Done.\n  ╭{}╮\n  │ ❯ {:<46}│\n  ╰── Claude Opus 5.6 (high) · Fast · auto-review ─╯", "─".repeat(50), ""));
        let nb = narrow.input_box().unwrap();
        assert_eq!((nb.from, nb.low, narrow.mode("grok", &nb).as_deref(), narrow.mode("cursor", &nb).as_deref()), (1, 4, Some("Auto review"), Some("Auto review")));
        // On a wide screen its list of sessions stands at the left.
        let row = |l: &str, r: &str| format!(" {l:<20}│  {r}\n");
        let bar = "─".repeat(30);
        let s = screen(70, &[row("+ New Agent  [Hide]", "~/app     27k / 256k"), row("Sessions", ""), row("> Fix it - 1", &format!("╭{bar}{}╮", "─".repeat(14))), row("  Other ❯ one", &format!("│ ❯ {:<41}│", "hi")), row("", &format!("╰{bar} Auto · plan ─╯")), row("Search", "Shift+Tab:mode")].concat());
        let b = s.input_box().unwrap();
        assert_eq!((b.from, b.low, b.text.as_str(), s.mode("grok", &b).as_deref()), (2, 5, "hi", Some("Plan")));
        assert_eq!((s.beside().unwrap().line(1).as_str(), s.beside().unwrap().beside().is_none()), ("", true));
    }

    #[test]
    fn reads_the_mode_of_each_agent() {
        let rule = "─".repeat(60);
        let mode = |agent: &str, below: &str| {
            let s = screen(60, &format!("Hi\n{rule}\n❯\n{rule}\n{below}"));
            s.mode(agent, &s.input_box().unwrap())
        };
        assert_eq!(mode("claude", "  Opus 5.6\n  ⏵⏵ auto mode on (shift+tab to cycle) · ← 2 agents").as_deref(), Some("Auto"));
        assert_eq!(mode("claude", "  ⏵⏵ bypass permissions on (shift+tab to cycle)").as_deref(), Some("Bypass permissions"));
        assert_eq!(mode("claude", "  ⏸ manual mode on").as_deref(), Some("Manual"));
        assert_eq!(mode("claude", "  ⏵⏵ accept edits on (shift+tab to cycle)").as_deref(), Some("Accept edits"));
        assert_eq!(mode("claude", "  ? for shortcuts"), None);
        assert_eq!(mode("agy", "? for shortcuts      accept-edits · Gemini Neon · high").as_deref(), Some("Accept edits"));
        assert_eq!(mode("agy", "? for shortcuts      Gemini Neon · high").as_deref(), Some("Manual"));
        assert_eq!(mode("codex", "  GPT-6.3 high · ~/app\n  ? for shortcuts    Plan mode (shift+tab to cycle)").as_deref(), Some("Plan"));
        assert_eq!(mode("codex", "  GPT-6.3 high · ~/app").as_deref(), Some("Default"));
        assert_eq!(mode("hermes", "  ready"), None);
        let s = opencode("", "");
        assert_eq!(s.mode("opencode", &s.input_box().unwrap()).as_deref(), Some("Build"));
    }

    #[test]
    fn a_command_leaves_the_box_but_not_its_list() {
        let rule = "─".repeat(30);
        let known = ["  ⏵⏵ auto mode on".to_string()];
        let s = screen(30, &format!("Hi\n{rule}\n❯ /mo\n{rule}\n  /model\n  ⏵⏵ auto mode on"));
        let k = s.without(&s.input_box().unwrap(), &known);
        assert_eq!((k.line(0).as_str(), k.line(1).as_str(), k.last_row(), k.rows), ("Hi", "  /model", 2, s.rows));
        // The space behind a command counts, although nobody sees it.
        let mut s = screen(30, &format!("{rule}\n❯ /model \n{rule}"));
        (s.cursor, s.cursor_on) = ((9, 1), true);
        assert_eq!(s.input_box().map(|b| (b.text, b.at)), Some(("/model".into(), 7)));
    }
}
