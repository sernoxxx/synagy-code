//! Breaks what a terminal keeps at its words again when it gets another width. A terminal alone breaks it anywhere,
//! and an agent only writes its last lines anew.

use alacritty_terminal::grid::{Dimensions, Grid, Row, Scroll};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color, Rgb};
use std::time::{Duration, Instant};

/// Stands in cells that are only there because of a break, so that the next width finds the line as it was written.
/// It is shown as a space.
pub const AIR: char = '\u{1}';
/// The same, but a space was there. It had no room at the end of the row before.
const SPACE: char = '\u{2}';
/// The last letter of a line whose end is known has this colour for a line below it, and no such line.
const END: Color = Color::Spec(Rgb { r: 1, g: 2, b: 3 });

fn ends(r: &Row<Cell>) -> bool {
    !r[Column(r.len() - 1)].flags.contains(Flags::WRAPLINE)
}
/// The rows from the last one that is not empty up to the oldest.
fn upwards(g: &Grid<Cell>) -> impl Iterator<Item = i32> + '_ {
    let empty = |l: &i32| (0..g.columns()).all(|c| g[Line(*l)][Column(c)].c <= ' ');
    (-(g.history_size() as i32)..g.screen_lines() as i32).rev().skip_while(empty)
}
/// Which line is the first in sight, counted from the end, if it is not simply the end that is in sight.
pub fn mark(g: &Grid<Cell>) -> Option<usize> {
    let top = -(g.display_offset() as i32);
    (top < 0).then(|| upwards(g).take_while(|l| *l >= top).filter(|l| ends(&g[Line(*l)])).count())
}

/// Breaks everything above the screen again, and has the line of the mark in sight first. The screen belongs to the
/// program and stays as it is, except for the first `free` rows. `was` is the width before, if a program that writes
/// prose broke its lines to fit it.
pub fn again(g: &mut Grid<Cell>, mark: Option<usize>, was: Option<usize>, free: usize) {
    let (above, rows) = (g.history_size(), g.screen_lines());
    let old: Vec<Row<Cell>> = (0..above + free).map(|i| g[Line(i as i32 - above as i32)].clone()).collect();
    let seen = mark.and_then(|m| upwards(g).filter(|l| ends(&g[Line(*l)])).nth(m.max(1) - 1)).map_or(old.len(), |l| (l + above as i32) as usize);
    let (mut new, top) = broken(&old, g.columns(), was, seen);
    if new.len() < free {
        // Too little is left to fill the rows above what stays.
        return again(g, mark, was, 0);
    }
    let mut screen = new.split_off(new.len() - free);
    screen.extend((free..rows).map(|l| g[Line(l as i32)].clone()));
    fill(g, new, screen, mark.map(|_| top));
}

/// Breaks these rows for another width. Returns them and where the row `seen` is now.
fn broken(old: &[Row<Cell>], cols: usize, was: Option<usize>, seen: usize) -> (Vec<Row<Cell>>, usize) {
    // A line that goes on in the screen has to go on fitting to it.
    let last = old.iter().rposition(ends).map_or(0, |i| i + 1);
    let (mut new, mut top, mut cells, mut from): (Vec<Row<Cell>>, usize, Vec<Cell>, usize) = (Vec::with_capacity(old.len()), 0, vec![], 0);
    let mut open: Option<Text> = None;
    for (i, r) in old[..last].iter().enumerate() {
        cells.extend((0..r.len()).map(|c| r[Column(c)].clone()));
        if !ends(r) {
            continue;
        }
        let line = Text::new(std::mem::take(&mut cells));
        match (&mut open, was) {
            (Some(o), Some(w)) if o.goes_on(&line, w) => o.join(line),
            _ => {
                if let Some(o) = open.replace(line) {
                    o.broken(cols, &mut new);
                }
            }
        }
        if (from..=i).contains(&seen) {
            top = new.len();
        }
        from = i + 1;
    }
    if let Some(o) = open {
        o.broken(cols, &mut new);
    }
    if seen >= last {
        top = new.len() + seen - last;
    }
    new.extend_from_slice(&old[last..]);
    (new, top)
}

/// Puts these rows above the screen, and the others on it. `top` is the row to have in sight first, if it is not simply
/// the end.
fn fill(g: &mut Grid<Cell>, new: Vec<Row<Cell>>, screen: Vec<Row<Cell>>, top: Option<usize>) {
    let rows = g.screen_lines();
    g.clear_history();
    for n in (0..new.len()).step_by(rows).map(|i| rows.min(new.len() - i)) {
        g.scroll_up(&(Line(0)..Line(rows as i32)), n);
    }
    // There is an end to what it keeps, and then the oldest goes.
    let kept = g.history_size();
    let gone = new.len() - kept.min(new.len());
    for (i, r) in new.into_iter().skip(gone).enumerate() {
        g[Line(i as i32 - kept as i32)] = r;
    }
    for (l, r) in screen.into_iter().enumerate() {
        g[Line(l as i32)] = r;
    }
    if let Some(top) = top {
        g.scroll_display(Scroll::Delta(kept.saturating_sub(top.saturating_sub(gone)) as i32));
    }
}

/// Watches an agent for a moment after its size has changed. It wipes the screen then and writes its last lines again,
/// often more of them than there is room for. What of that is kept above already would be there twice.
pub struct Anew {
    until: Instant,
    /// The width before.
    was: usize,
    /// The screen before it was wiped, and how many rows were above it when it was.
    old: Vec<Row<Cell>>,
    above: Option<usize>,
}
impl Anew {
    /// So many letters have to be the same to know the place again.
    const SAME: usize = 48;
    /// How many rows an agent may write again.
    const ROOM: usize = 1000;

    pub fn new(was: usize) -> Self {
        Self { until: Instant::now() + Duration::from_secs(4), was, old: vec![], above: None }
    }
    pub fn over(&self) -> bool {
        Instant::now() > self.until
    }
    /// To be called whenever the program goes to the first row, before it does. `limit` is how many rows can be kept.
    pub fn home(&mut self, g: &mut Grid<Cell>, limit: usize) {
        let now: Vec<Row<Cell>> = (0..g.screen_lines()).map(|l| g[Line(l as i32)].clone()).collect();
        if now.iter().any(|r| letters(r).next().is_some()) {
            (self.old, self.above) = (now, None);
        } else if !self.old.is_empty() {
            if g.history_size() + Self::ROOM > limit {
                // The oldest rows make room, or those that come could not be counted.
                g.update_history(limit.saturating_sub(Self::ROOM));
                g.update_history(limit);
            }
            self.above = Some(g.history_size());
        }
    }
    /// To be called after the program has written. As soon as it is clear where in the old rows it began, those from
    /// there on go.
    pub fn wrote(&mut self, g: &mut Grid<Cell>, limit: usize) {
        let (Some(above), kept) = (self.above, g.history_size()) else { return };
        if kept >= limit {
            return self.above = None;
        }
        let written = above as i32 - kept as i32..g.cursor.point.line.0;
        let head: Vec<char> = written.clone().flat_map(|l| letters(&g[Line(l)])).map(|l| l.1).take(Self::SAME).collect();
        if head.len() < Self::SAME {
            return;
        }
        self.above = None;
        let mut all: Vec<Row<Cell>> = (0..kept).map(|i| g[Line(i as i32 - kept as i32)].clone()).collect();
        let new = all.split_off(above);
        all.append(&mut self.old);
        let from = all.len().saturating_sub(Self::ROOM + g.screen_lines());
        let (at, text): (Vec<(usize, usize)>, Vec<char>) = (from..all.len()).flat_map(|r| letters(&all[r]).map(move |(c, l)| ((r, c), l))).unzip();
        let Some((row, col)) = text.windows(Self::SAME).rposition(|w| w == head).map(|i| at[i]) else { return };
        let begins = letters(&all[row]).next().is_some_and(|l| l.0 == col);
        all.truncate(row + !begins as usize);
        if begins {
            // As many empty rows as it has written before its first word are there twice as well.
            let air = written.take_while(|l| letters(&g[Line(*l)]).next().is_none()).count();
            for _ in 0..air {
                if all.last().is_some_and(|r| letters(r).next().is_none()) {
                    all.pop();
                }
            }
        }
        if let Some(r) = all.last_mut() {
            for c in if begins { r.len() } else { col }..r.len() {
                r[Column(c)] = Cell::default();
            }
            let last = Column(r.len() - 1);
            r[last].flags.remove(Flags::WRAPLINE);
        }
        let top = kept - g.display_offset();
        // What was on the screen has not been broken for this width yet.
        let (mut all, seen) = broken(&all, g.columns(), Some(self.was), top.min(all.len()));
        let top = if top >= above { top - above + all.len() } else { seen };
        all.extend(new);
        let screen = (0..g.screen_lines()).map(|l| g[Line(l as i32)].clone()).collect();
        let top = (g.display_offset() > 0).then_some(top.min(all.len()));
        fill(g, all, screen, top);
    }
}
/// What is written in a row, with its columns. Lines are as long as there is room, so they say nothing.
fn letters(r: &Row<Cell>) -> impl Iterator<Item = (usize, char)> + '_ {
    let says = |c: &Cell| c.c > ' ' && c.c != '\u{a0}' && !('\u{2500}'..='\u{257f}').contains(&c.c) && !c.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER);
    (0..r.len()).map(|c| (c, &r[Column(c)])).filter(move |c| says(c.1)).map(|(i, c)| (i, c.c))
}

fn blank(c: &Cell) -> bool {
    c.c == ' ' && !c.flags.contains(Flags::WIDE_CHAR_SPACER)
}

/// One line as it was written, without its breaks.
struct Text {
    cells: Vec<Cell>,
    /// The paint behind a line goes on to its end, whatever the width is.
    paint: Option<Cell>,
    /// It is known where it ends, from the width before.
    sure: bool,
    /// How wide the row was that its program wrote last.
    tail: usize,
}
impl Text {
    fn new(mut cells: Vec<Cell>) -> Self {
        let none = Cell::default();
        cells.retain(|c| c.c != AIR && !c.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER));
        for c in &mut cells {
            c.flags.remove(Flags::WRAPLINE);
            if c.c == SPACE {
                c.c = ' ';
            }
        }
        while cells.last().is_some_and(|c| blank(c) && c.bg == none.bg) {
            cells.pop();
        }
        let paint = cells.last().filter(|c| blank(c) && cells[0].bg == c.bg).cloned();
        while cells.last().is_some_and(blank) {
            cells.pop();
        }
        let sure = cells.last().is_some_and(|c| c.underline_color() == Some(END));
        Self { tail: cells.len(), cells, paint, sure }
    }
    fn indent(&self) -> usize {
        self.cells.iter().take_while(|c| blank(c)).count()
    }
    /// Where its words begin, after the dot of an agent and the mark of a list. The next row stands below that.
    fn start(&self) -> usize {
        let at = |i: usize| self.cells.get(i).map_or('\0', |c| c.c);
        let mut i = self.indent();
        if i == 0 && "●⏺•❯›>".contains(at(0)) && at(1) == ' ' {
            i = 2;
        }
        let digits = (i..i + 3).take_while(|&k| at(k).is_ascii_digit()).count();
        match digits {
            0 if "-*•".contains(at(i)) && at(i + 1) == ' ' => i + 2,
            1.. if ".)".contains(at(i + digits)) && at(i + digits + 1) == ' ' => i + digits + 2,
            _ => i,
        }
    }
    /// Whether these are words, and not code, a table or a drawing.
    fn prose(&self) -> bool {
        let none = Cell::default();
        let l: Vec<&Cell> = self.cells.iter().filter(|c| c.c > ' ').collect();
        let plain = l.iter().filter(|c| c.fg == none.fg || self.paint.is_some()).count();
        plain * 10 >= l.len() * 6 && !l.iter().any(|c| ('\u{2500}'..='\u{259f}').contains(&c.c) || c.c == '⎿') && !l.last().is_some_and(|c| "{};".contains(c.c))
    }
    /// Whether the program only broke the line here because the next word had no room.
    fn goes_on(&self, next: &Text, was: usize) -> bool {
        let into = next.indent();
        let word = next.cells[into..].iter().take_while(|c| !blank(c)).count();
        !self.sure
            && word > 0
            && self.tail <= was
            && self.tail + 1 + word >= was
            && self.cells.len() > self.start()
            && into == self.start()
            && next.start() == into
            && self.paint.as_ref().map(|c| c.bg) == next.paint.as_ref().map(|c| c.bg)
            && self.prose()
            && next.prose()
    }
    fn join(&mut self, next: Text) {
        let into = next.indent();
        if let Some(c) = self.cells.last_mut() {
            c.set_underline_color(None);
        }
        self.cells.push(self.paint.clone().unwrap_or_default());
        self.cells.extend_from_slice(&next.cells[into..]);
        (self.tail, self.sure) = (next.tail, next.sure);
    }

    /// Breaks it into rows of this width.
    fn broken(self, cols: usize, out: &mut Vec<Row<Cell>>) {
        let left = Some(self.start()).filter(|l| *l <= cols / 3).unwrap_or(0);
        let Self { cells: mut line, paint, .. } = self;
        if let Some(c) = line.last_mut() {
            c.set_underline_color(Some(END));
        }
        let filler = |c: char| Cell { c, ..paint.clone().unwrap_or_default() };
        let (mut at, mut first) = (0, true);
        loop {
            let into = if first { 0 } else { left };
            let gap = into > 0 && blank(&line[at]);
            at += gap as usize;
            let mut end = (at + cols - into).min(line.len());
            if end < line.len() {
                // After the last space that has room, or anywhere if there is only one long word.
                let words = (at + 1..=end).rev().find(|&i| blank(&line[i - 1]) || blank(&line[i]));
                end = match words.filter(|&i| line[at..i].iter().any(|c| !blank(c))) {
                    Some(i) => i,
                    None if line[end].flags.contains(Flags::WIDE_CHAR_SPACER) && end > at + 1 => end - 1,
                    None => end,
                };
            }
            let more = end < line.len();
            let mut row: Vec<Cell> = (0..into).map(|_| filler(AIR)).collect();
            if gap {
                row[into - 1].c = SPACE;
            }
            row.extend_from_slice(&line[at..end]);
            let full = row.len();
            row.resize(cols, filler(if more { AIR } else { ' ' }));
            if more {
                row[cols - 1].flags.insert(Flags::WRAPLINE);
            }
            out.push(Row::from_vec(row, if more || paint.is_some() { cols } else { full }));
            (at, first) = (end, false);
            if !more {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::term::{Config, Term};
    use alacritty_terminal::vte::ansi::Processor;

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
    fn term(cols: usize, text: &str) -> Term<VoidListener> {
        let mut t = Term::new(Config { scrolling_history: 100, ..Default::default() }, &Size(cols, 3), VoidListener);
        let mut p: Processor = Processor::new();
        p.advance(&mut t, text.replace('\n', "\r\n").as_bytes());
        t
    }
    fn wide(t: &mut Term<VoidListener>, cols: usize) {
        with(t, cols, 0);
    }
    fn with(t: &mut Term<VoidListener>, cols: usize, free: usize) {
        let (m, was) = (mark(t.grid()), t.grid().columns());
        t.resize(Size(cols, 3));
        again(t.grid_mut(), m, Some(was), free);
    }
    fn kept(t: &Term<VoidListener>) -> Vec<String> {
        let g = t.grid();
        let row = |l: i32| (0..g.columns()).map(|c| g[Line(l)][Column(c)].clone()).filter(|c| !c.flags.contains(Flags::WIDE_CHAR_SPACER)).map(|c| if c.c < ' ' { ' ' } else { c.c }).collect::<String>();
        (-(g.history_size() as i32)..0).map(|l| row(l).trim_end().to_string()).collect()
    }

    #[test]
    fn breaks_at_words_and_finds_back() {
        let text = "● one two three four\n    code_is_here and_more\nplain words\nx\ny\nz\nend";
        let mut t = term(26, text);
        let before = kept(&t);
        wide(&mut t, 12);
        assert_eq!(kept(&t), ["● one two", "  three four", "    code_is_", "    here", "    and_more", "plain words", "x"]);
        wide(&mut t, 26);
        assert_eq!(kept(&t), before);
        // Many small steps leave nothing behind either.
        for w in (7..26).rev().chain(8..=26) {
            wide(&mut t, w);
        }
        assert_eq!(kept(&t), before);
    }

    #[test]
    fn the_screen_and_the_cursor_stay() {
        let mut t = term(20, "aaaa bbbb cccc dddd\nb\nc\nd\n> now");
        let at = t.grid().cursor.point;
        wide(&mut t, 10);
        assert_eq!(kept(&t), ["aaaa bbbb", "cccc dddd", "b"]);
        assert_eq!(t.grid().cursor.point, at);
        assert_eq!(t.grid()[Line(2)][Column(2)].c, 'n');
    }

    #[test]
    fn paint_goes_to_the_edge_and_wide_letters_stay_whole() {
        let mut t = term(16, "\x1b[44m❯ what is that  \x1b[0m\n日本語日本語\na\nb\nc");
        wide(&mut t, 9);
        assert_eq!(kept(&t), ["❯ what is", "  that", "日本語日", "本語"]);
        let g = t.grid();
        assert!((0..9).all(|c| g[Line(-3)][Column(c)].bg != Cell::default().bg));
        assert!((0..9).all(|c| g[Line(-1)][Column(c)].bg == Cell::default().bg));
    }

    #[test]
    fn keeps_the_place_and_an_end() {
        let lines: Vec<String> = (0..90).map(|i| format!("line {i} has words")).collect();
        let mut t = term(30, &lines.join("\n"));
        t.scroll_display(Scroll::Delta(40));
        let top = |t: &Term<VoidListener>| kept(t)[t.grid().history_size() - t.grid().display_offset()].clone();
        assert_eq!(top(&t), "line 47 has words");
        wide(&mut t, 10);
        assert_eq!(t.grid().history_size(), 100);
        assert_eq!(top(&t), "line 47");
        wide(&mut t, 40);
        assert_eq!(top(&t), "line 47 has words");
    }
    #[test]
    fn puts_together_what_the_agent_broke() {
        // Written for 24 columns, as Claude Code does it.
        let text = "● Some words that went on\n  into the next row, and\n  one more.\n  - a point that is long\n    as well\n  - next\nx\ny\nz";
        let mut t = term(24, &text.replace("went on", "went"));
        wide(&mut t, 60);
        assert_eq!(kept(&t), ["● Some words that went into the next row, and one more.", "  - a point that is long as well", "  - next"]);
        wide(&mut t, 20);
        assert_eq!(kept(&t)[3..], ["  - a point that is", "    long as well", "  - next"]);
        // What ended by itself is never joined later, whatever would fit.
        let mut t = term(30, "short line\nand another line\nx\ny\nz");
        wide(&mut t, 16);
        wide(&mut t, 40);
        assert_eq!(kept(&t), ["short line", "and another line"]);
    }

    #[test]
    fn what_the_program_is_done_with_on_the_screen() {
        // The last two rows of the screen are its box.
        let mut t = term(20, "● first words here\n  and more\n● last words that we\n  long for\n────\n❯ x");
        let at = t.grid().cursor.point;
        with(&mut t, 40, 1);
        assert_eq!(kept(&t), ["● first words here and more"]);
        let row = |t: &Term<VoidListener>, l: i32| (0..t.grid().columns()).map(|c| t.grid()[Line(l)][Column(c)].c).collect::<String>().trim_end().to_string();
        assert_eq!([0, 1, 2].map(|l| row(&t, l)), ["● last words that we long for", "────", "❯ x"]);
        assert_eq!(t.grid().cursor.point, at);
        let mut t = term(40, "one two three four five six\nseven eight\n────\n❯ x");
        with(&mut t, 14, 1);
        assert_eq!(kept(&t), ["one two three", "four five six"]);
        assert_eq!((row(&t, 0), row(&t, 2)), ("seven eight".into(), "❯ x".into()));
    }

    #[test]
    fn leaves_code_and_tables_alone() {
        let mut t = term(24, "  let a = call(b, c, d);\n  return a;\n│ one two three four  │\n│ five │\na\nb\nc");
        let before = kept(&t);
        wide(&mut t, 60);
        assert_eq!(kept(&t)[..4], before[..4]);
    }

    #[test]
    fn a_long_conversation_is_quick() {
        let text: String = (0..9000).map(|i| format!("  {i} words and more words, until there is no room for any of them left in here\n")).collect();
        let mut t = Term::new(Config { scrolling_history: 10_000, ..Default::default() }, &Size(150, 50), VoidListener);
        let mut p: Processor = Processor::new();
        p.advance(&mut t, text.replace('\n', "\r\n").as_bytes());
        let from = std::time::Instant::now();
        t.resize(Size(100, 50));
        again(t.grid_mut(), None, Some(150), 0);
        assert!(from.elapsed().as_millis() < 1500);
    }
}
