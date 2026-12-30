//! The parts of a conversation: every question with its answer. The server finds them in what the terminal keeps,
//! and the window shows them as a scroll bar that is cut into them.

use serde::{Deserialize, Serialize};

/// Where a question stands, where its last answer begins, and its first words. Lines count from the oldest one kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part(pub usize, pub usize, pub String);

/// What a window needs to know to draw the bar: the lines above the screen, how far up it is, and the parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub above: usize,
    pub up: usize,
    pub parts: Option<Vec<Part>>,
}

/// What a line begins with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Blank,
    /// The mark of a question. Most agents paint its line, some do not.
    Ask { painted: bool, codex: bool },
    /// The dot before something that the agent says or does. It is `plain` before words.
    Say { plain: bool },
    /// What came out of a tool, below its dot.
    Under,
    Other,
}

/// Finds the questions and their answers. `text` gives the words of a question that begins in this line.
pub fn find(rows: &[Row], text: impl Fn(usize) -> String) -> Vec<Part> {
    let asks: Vec<(usize, bool, bool)> = rows.iter().enumerate().filter_map(|(i, r)| if let Row::Ask { painted, codex } = r { Some((i, *painted, *codex)) } else { None }).collect();
    let paints = asks.iter().any(|a| a.1);
    let end = |n: usize| asks.get(n + 1).map_or(rows.len(), |a| a.0);
    let mut out = vec![];
    for (n, &(at, painted, codex)) in asks.iter().enumerate() {
        // Without paint, a menu and the box for typing look the same as a question, but nobody answers below them.
        let said = rows[at..end(n)].iter().any(|r| matches!(r, Row::Say { .. }));
        if painted != paints || !said && (!painted || codex && n + 1 == asks.len()) {
            continue;
        }
        out.push(Part(at, at, text(at)));
    }
    for n in 0..out.len() {
        let (from, to) = (out[n].0, out.get(n + 1).map_or(rows.len(), |p| p.0));
        let words = |any: bool| {
            (from..to).rev().find(|&i| {
                let below = rows[i + 1..to].iter().find(|r| **r != Row::Blank);
                matches!(rows[i], Row::Say { plain } if plain || any) && below != Some(&Row::Under)
            })
        };
        out[n].1 = words(false).or_else(|| words(true)).unwrap_or(from);
    }
    out
}

/// One piece of the bar: its lines, and where it stands in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub from: usize,
    pub to: usize,
    pub y: f32,
    pub h: f32,
    /// The question that it belongs to. What came before the first one has none.
    pub part: Option<usize>,
}

/// The whole bar. Long parts get more of it, but even the shortest one can be hit with the mouse.
#[derive(Clone, Debug, Default)]
pub struct Bar {
    pub pieces: Vec<Piece>,
}
impl Bar {
    pub fn new(y: f32, h: f32, total: usize, parts: &[Part]) -> Self {
        const HEAD: usize = 24;
        let mut cuts: Vec<(usize, Option<usize>)> = parts.iter().enumerate().filter(|p| p.1 .0 < total).map(|(i, p)| (p.0, Some(i))).collect();
        match cuts.first_mut() {
            // The greeting of the agent is no part of its own.
            Some(c) if c.0 <= HEAD => c.0 = 0,
            _ => cuts.insert(0, (0, None)),
        }
        let n = cuts.len() as f32;
        let gap = if h / n > 9.0 { 3.0 } else if h / n > 4.0 { 1.0 } else { 0.0 };
        let room = (h - gap * (n - 1.0)).max(1.0);
        let least = (room / n).min(12.0);
        let rest = room - least * n;
        let mut at = y;
        let pieces = (0..cuts.len()).map(|i| {
            let (from, to) = (cuts[i].0, cuts.get(i + 1).map_or(total, |c| c.0));
            let h = least + rest * (to - from) as f32 / total.max(1) as f32;
            let p = Piece { from, to, y: at, h, part: cuts[i].1 };
            at += h + gap;
            p
        });
        Self { pieces: pieces.collect() }
    }
    /// Which line stands at this height.
    pub fn line(&self, y: f32) -> f32 {
        let Some(p) = self.pieces.iter().rev().find(|p| p.y <= y).or(self.pieces.first()) else { return 0.0 };
        p.from as f32 + (p.to - p.from) as f32 * ((y - p.y) / p.h.max(0.01)).clamp(0.0, 1.0)
    }
    /// The piece that this line belongs to.
    pub fn at(&self, line: usize) -> Option<usize> {
        self.pieces.iter().rposition(|p| p.from <= line)
    }
}

/// Where someone reads: in the upper third of the screen, but at its edge at both ends of the conversation. Otherwise
/// the first and the last parts would never get their turn. Each pair is a first line in sight and the line read then.
fn reading(above: usize, seen: usize) -> [(f32, f32); 4] {
    let (a, s) = (above as f32, seen as f32);
    let end = (a, a + s);
    if a < s * 4.0 / 3.0 { [(0.0, 0.0), (0.0, 0.0), end, end] } else { [(0.0, 0.0), (s / 3.0, s * 2.0 / 3.0), (a - s, a - s * 2.0 / 3.0), end] }
}
fn along(way: [(f32, f32); 4], x: f32) -> f32 {
    let i = (1..3).find(|&i| x < way[i].0).unwrap_or(3);
    let (a, b) = (way[i - 1], way[i]);
    a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0).max(0.01)).clamp(0.0, 1.0)
}
/// The line that is read while `top` is the first one in sight.
pub fn read(top: usize, above: usize, seen: usize) -> f32 {
    along(reading(above, seen), top as f32)
}
/// The other way round: the first line in sight, so that this one is read.
pub fn top(line: f32, above: usize, seen: usize) -> usize {
    along(reading(above, seen).map(|(a, b)| (b, a)), line).round() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASK: Row = Row::Ask { painted: true, codex: false };
    const LOOSE: Row = Row::Ask { painted: false, codex: true };
    const SAY: Row = Row::Say { plain: true };
    const DO: Row = Row::Say { plain: false };

    fn at(rows: &[Row]) -> Vec<(usize, usize)> {
        find(rows, |i| i.to_string()).iter().map(|p| (p.0, p.1)).collect()
    }

    #[test]
    fn the_last_words_are_the_answer() {
        use Row::*;
        let l = [Other, Blank, ASK, Blank, SAY, DO, Under, SAY, Other, Blank, ASK, DO, Under, Blank, Blank];
        // The second one has only used a tool so far.
        assert_eq!(at(&l), [(2, 7), (10, 10)]);
        // A dot with an outcome below is a tool, whatever its colour.
        assert_eq!(at(&[ASK, SAY, Blank, SAY, Under]), [(0, 1)]);
    }

    #[test]
    fn boxes_and_menus_are_no_questions() {
        use Row::*;
        let unpainted = Ask { painted: false, codex: false };
        assert_eq!(at(&[ASK, SAY, Blank, unpainted, Other]), [(0, 1)]);
        assert_eq!(at(&[LOOSE, SAY, LOOSE, Other]), [(0, 1)]);
        assert_eq!(at(&[unpainted, Other, unpainted, Other]), []);
        // It is sent, and nothing came back yet.
        assert_eq!(at(&[ASK, SAY, ASK, Other]), [(0, 1), (2, 2)]);
        let painted = Ask { painted: true, codex: true };
        assert_eq!(at(&[painted, SAY, painted, Other]), [(0, 1)]);
    }

    #[test]
    fn every_line_has_its_place_on_the_bar() {
        let parts: Vec<Part> = [5, 40, 44, 900].map(|l| Part(l, l, String::new())).into();
        let b = Bar::new(100.0, 400.0, 1000, &parts);
        assert_eq!(b.pieces.len(), 4);
        assert!(b.pieces.iter().all(|p| p.h >= 11.9));
        let end = b.pieces.last().unwrap();
        assert!((end.y + end.h - 500.0).abs() < 0.01);
        assert_eq!((b.line(0.0), b.line(100.0), b.line(900.0)), (0.0, 0.0, 1000.0));
        // Half of a piece is half of its lines.
        let p = b.pieces[2];
        assert!((b.line(p.y + p.h / 2.0) - 472.0).abs() < 0.1);
        assert_eq!((b.at(0), b.at(43), b.at(44), b.at(999)), (Some(0), Some(1), Some(2), Some(3)));
    }

    #[test]
    fn every_line_gets_its_turn() {
        for (above, seen) in [(1000, 40), (54, 40), (30, 40), (1, 40), (5, 1)] {
            assert_eq!((read(0, above, seen), read(above, above, seen)), (0.0, (above + seen) as f32), "{above}");
            for l in 0..above {
                let (a, b) = (read(l, above, seen), read(l + 1, above, seen));
                // It never goes back, and what is read is in sight.
                assert!(a < b && a >= l as f32 && a <= (l + seen) as f32, "{above} {l}");
                assert_eq!(top(a, above, seen), l, "{above} {l}");
            }
        }
        assert!((read(500, 1000, 39) - 513.0).abs() < 0.01);
        assert_eq!((top(-5.0, 1000, 40), top(9000.0, 1000, 40)), (0, 1000));
    }

    #[test]
    fn a_long_beginning_and_no_parts_at_all() {
        let b = Bar::new(0.0, 300.0, 500, &[Part(200, 210, String::new())]);
        assert_eq!((b.pieces.len(), b.pieces[0].part, b.pieces[1].part), (2, None, Some(0)));
        let b = Bar::new(0.0, 300.0, 500, &[]);
        assert_eq!((b.pieces.len(), b.pieces[0].h), (1, 300.0));
        // More questions than pixels still fit.
        let many: Vec<Part> = (0..900).map(|i| Part(i * 10, i * 10, String::new())).collect();
        let b = Bar::new(0.0, 300.0, 9000, &many);
        assert!((b.pieces[899].y + b.pieces[899].h - 300.0).abs() < 0.1);
    }
}
