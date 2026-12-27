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

    /// The agent's own input box, if it is there.
    pub fn input_box(&self) -> Option<Input> {
        let last = (0..self.rows).rev().find(|&r| self.row(r).iter().any(|c| c.c != ' '))?;
        let low = last.saturating_sub(14);
        let first = |r: usize| self.row(r).iter().find(|c| !c.c.is_whitespace()).map(|c| c.c);
        // A pale hint is no text.
        let empty = |r: usize, marks: &[char]| {
            let row = self.row(r);
            let Some(i) = row.iter().position(|c| marks.contains(&c.c)) else { return false };
            row[i + 1..].iter().all(|c| matches!(c.c, ' ' | '\u{a0}' | '│' | '┃' | '█') || pale(c))
        };
        // Two rules with a prompt between them.
        if let Some(b) = (low..=last).rev().find(|&r| rule(self.row(r))) {
            if let Some(a) = (b.saturating_sub(TALL)..b).rev().find(|&r| rule(self.row(r))) {
                if b - a > 1 && matches!(first(a + 1), Some('❯' | '>' | '›' | '│')) {
                    let marks = ['❯', '>', '›'];
                    let text = if b - a < 9 && empty(a + 1, &marks) { String::new() } else { self.typed(a + 1, b, &marks)? };
                    return Some(Input { from: a, to: last + 1, text });
                }
            }
        }
        // A line that starts with a prompt, with a status line below.
        if let Some(r) = (last.saturating_sub(5)..=last).rev().find(|&r| first(r) == Some('›')) {
            let text = self.line(r);
            let numbered = text.trim_start_matches(['›', ' ']).starts_with(|c: char| c.is_ascii_digit());
            if !numbered && empty(r, &['›']) {
                let ruled = r > 0 && rule(self.row(r - 1));
                return Some(Input { from: r - ruled as usize, to: last + 1, text: String::new() });
            }
        }
        // A bar on the left that ends in a corner.
        if let Some(b) = (low..=last).rev().find(|&r| first(r) == Some('╹')) {
            let mut a = b;
            while a > 0 && first(a - 1) == Some('┃') {
                a -= 1;
            }
            let quiet = |r: usize| self.row(r).iter().skip_while(|c| c.c != '┃').skip(1).all(|c| c.c == ' ' || pale(c));
            if b > a + 1 && quiet(a) && quiet(a + 1) {
                return Some(Input { from: a, to: last + 1, text: String::new() });
            }
        }
        None
    }

    /// What stands in an input box, with its folded lines joined. None if it is a list to choose from.
    fn typed(&self, from: usize, to: usize, marks: &[char]) -> Option<String> {
        let at = self.row(from).iter().position(|c| marks.contains(&c.c))? + 2;
        let line = |r: usize| {
            let row = self.row(r);
            // A hint behind the text is not part of it.
            let end = row.iter().rposition(|c| !matches!(c.c, ' ' | '\u{a0}' | '│' | '┃' | '█') && !pale(c)).map_or(at, |i| i + 1).max(at.min(row.len()));
            row.get(at..end).unwrap_or(&[]).iter().map(|c| c.c).collect::<String>()
        };
        let mut out = line(from);
        if out.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(". ") && !out.starts_with('.') {
            return None;
        }
        let mut len = out.chars().count();
        for r in from + 1..to {
            let next = line(r);
            // It was folded if its next word had no room any more.
            let word = next.split(' ').next().map_or(0, |w| w.chars().count());
            let folded = word > 0 && len > 0 && at + len + word + 4 > self.cols;
            out.push(if folded { ' ' } else { '\n' });
            out.push_str(&next);
            len = next.chars().count();
        }
        Some(out.trim().into())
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
    pub to: usize,
    pub text: String,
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
    let end = if keep_options { end } else { question(s).map_or(end, |q| q.row) };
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

/// A question of an agent with its possible answers.
#[derive(Clone, PartialEq, Debug)]
pub struct Question {
    pub ask: String,
    pub list: Vec<(u8, String)>,
    /// Without numbers the answer is chosen with the arrow keys: the one that is marked now.
    pub marked: Option<u8>,
    /// First row of the answers.
    pub row: usize,
}

/// The question an agent is asking: the line above the options, and the options themselves.
pub fn question(s: &Screen) -> Option<Question> {
    let lines: Vec<String> = (0..s.last_row()).map(|r| s.line(r)).collect();
    let numbered = || {
        let start = lines.iter().rposition(|l| option(l).is_some_and(|o| o.0 == 1))?;
        let mut list: Vec<(u8, String)> = vec![];
        for o in lines[start..].iter().filter_map(|l| option(l)) {
            if o.0 as usize == list.len() + 1 {
                list.push(o);
            }
        }
        (list.len() > 1).then_some((start, list, None))
    };
    let arrows = || {
        let (row, at) = (lines.len().saturating_sub(14)..lines.len()).rev().find_map(|r| {
            let at = s.row(r).iter().position(|c| c.c != ' ')?;
            matches!(s.row(r)[at].c, '❯' | '›').then_some((r, at + 2))
        })?;
        // The other answers stand right above and below, in the same column.
        let fits = |r: usize| r < s.rows && at < s.cols && s.row(r)[at].c != ' ' && s.row(r)[..at].iter().all(|c| matches!(c.c, ' ' | '❯' | '›'));
        let (mut a, mut b) = (row, row + 1);
        while a > 0 && fits(a - 1) {
            a -= 1;
        }
        while fits(b) {
            b += 1;
        }
        let text = |r: usize| s.row(r)[at..].iter().map(|c| c.c).collect::<String>().trim().to_string();
        (fits(row) && (2..9).contains(&(b - a))).then(|| (a, (a..b).enumerate().map(|(i, r)| (i as u8 + 1, text(r))).collect(), Some((row - a) as u8 + 1)))
    };
    let (row, list, marked) = numbered().or_else(arrows)?;
    let ask = lines[..row].iter().rev().take(12).map(|l| l.trim_matches([' ', '│', '┃'])).find(|l| l.chars().any(char::is_alphabetic)).unwrap_or("").to_string();
    Some(Question { ask, list, marked, row })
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
        assert_eq!(s.input_box(), Some(Input { from: 2, to: 6, text: String::new() }));
        let typed = |cols, mark: &str, text: &str| screen(cols, &format!("● Done\n\n{rules}\n{mark} {text}\n{rules}\n  status")).input_box().map(|b| (b.from, b.text));
        assert_eq!(typed(20, "❯", "hello"), Some((2, "hello".into())));
        assert_eq!(typed(40, "›", "hello\x1b[2m there"), Some((2, "hello".into())));
        // Folded lines are one line again, others stay apart.
        assert_eq!(typed(20, "❯", "please go on until\n  it is done\n\n  thanks"), Some((2, "please go on until it is done\n\nthanks".into())));
        let menu = screen(30, "Run it?\n› 1. Yes\n  2. No");
        assert_eq!(menu.input_box(), None);
        assert_eq!(typed(30, "❯", "1. Yes\n  2. No"), None);
    }

    #[test]
    fn reads_question_and_options() {
        let s = screen(40, "● Bash(rm -rf dist)\n\nDo you want to proceed?\n❯ 1. Yes\n  2. Yes, always\n  3. No\n\nEsc to cancel");
        let q = question(&s).unwrap();
        assert_eq!((q.ask.as_str(), q.marked), ("Do you want to proceed?", None));
        assert_eq!(q.list, [(1, "Yes".into()), (2, "Yes, always".into()), (3, "No".into())]);
        assert_eq!(doing(&s), Some(("Bash".into(), "rm -rf dist".into())));
        assert_eq!(small(&s, 40, false).last_row(), 3);
        let s = screen(40, "Trust this folder?\n\n ❯ No, exit\n   Yes, I trust it\n\n enter to confirm");
        let q = question(&s).unwrap();
        assert_eq!((q.list, q.marked), (vec![(1, "No, exit".into()), (2, "Yes, I trust it".into())], Some(1)));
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
}
