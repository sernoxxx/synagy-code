//! What an agent wants to know. Each of them draws a list of its own on the screen: with numbers, with boxes to tick, with
//! several questions side by side, or as buttons in a row. Here all of them become the same question, so that the window
//! can show it with its own buttons, and here stands which keys give the answer.

use crate::term::{Cell, Screen, BOLD, INVERSE};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Choice {
    pub n: u8,
    pub text: String,
    /// The smaller line below it.
    pub note: String,
    /// Whether it is ticked, if more than one can be.
    pub ticked: Option<bool>,
    /// Here one writes the answer oneself.
    pub own: bool,
}

/// How an answer is chosen.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Way {
    #[default]
    Digit,
    /// The number only goes there, and the space bar ticks it.
    DigitSpace,
    /// With the arrow keys, from the one that is marked.
    Down,
    Across,
    /// The same as a digit, and `z` begins an answer in one's own words.
    Radio,
    /// With the first letter, as in `[y/N]`.
    Letter,
}

/// What is typed for an answer, where there is nothing to choose from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Space {
    Words,
    /// Only dots are shown for it.
    Secret,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Key {
    Text(String),
    Named(&'static str),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Question {
    pub ask: String,
    /// What stands with it, such as the command it is about. Only what nobody would see otherwise.
    pub about: Vec<String>,
    pub list: Vec<Choice>,
    /// The one the agent has its mark at.
    pub marked: Option<u8>,
    /// First row of the answers.
    pub row: usize,
    /// First row of all that stands in our own card, so the terminal can end there.
    pub top: Option<usize>,
    /// Several questions at once: their names, and whether each is answered. The last one sends them.
    pub tabs: Vec<(String, bool)>,
    pub here: Option<usize>,
    pub space: Option<Space>,
    way: Way,
    /// It has a line of its own that sends what is ticked, and whether the mark is there.
    send: Option<bool>,
    /// Tab goes from one question to the next. Otherwise the arrow keys do.
    tab: bool,
    /// A few words can go along with a yes or a no.
    amend: bool,
    /// It names the keys for it, and marks an answer.
    clear: bool,
    /// The list goes on out of sight, and the line that sends is at its end.
    long: bool,
}

const MARKS: [char; 8] = ['❯', '›', '→', '▸', '●', '>', '➤', '▶'];
const SIDES: [char; 6] = ['│', '┃', '║', '█', '▌', '\u{a0}'];
/// The words of a line that only sends what is chosen.
const SENDS: [&str; 6] = ["submit", "next", "done", "continue", "confirm", "review"];

fn paint(c: &Cell) -> (u32, u32, u8) {
    (c.fg, c.bg, c.at)
}

/// A row without the frame around it: where its text begins and ends.
#[derive(Clone, Default)]
struct Line {
    at: usize,
    to: usize,
    text: String,
}
impl Line {
    fn of(s: &Screen, r: usize) -> Self {
        let row = s.row(r);
        let air = |c: &Cell| c.c == ' ' || SIDES.contains(&c.c);
        let Some(at) = row.iter().position(|c| !air(c)) else { return Self::default() };
        let to = row.iter().rposition(|c| !air(c)).map_or(at, |i| i + 1);
        Self { at, to, text: row[at..to].iter().filter(|c| c.at & crate::term::TAIL == 0).map(|c| c.c).collect::<String>().replace('\u{a0}', " ") }
    }
    fn empty(&self) -> bool {
        self.text.is_empty()
    }
    /// Only a line that divides, or the edge of a box.
    fn drawn(&self) -> bool {
        !self.empty() && self.text.chars().all(|c| matches!(c, '─' | '━' | '╌' | '╭' | '╮' | '╰' | '╯' | '┌' | '┐' | '└' | '┘' | '├' | '┤' | '▀' | '▄' | '╹' | '▲' | '▼' | ' ' | '│'))
    }
}

/// One answer as it stands there: its mark, its number, its box and its words.
struct Entry {
    marked: bool,
    n: Option<u8>,
    ticked: Option<bool>,
    /// Whether the box stands in front of the number.
    first: bool,
    /// Where the words begin.
    at: usize,
    text: String,
}
fn entry(l: &Line) -> Option<Entry> {
    let mut t = l.text.as_str();
    let whole = t.chars().count();
    let marked = t.starts_with(MARKS);
    if marked {
        t = t[t.chars().next()?.len_utf8()..].trim_start();
    }
    let tick = |t: &mut &str| {
        let mut c = t.chars();
        let (a, b, z) = (c.next()?, c.next()?, c.next()?);
        let on = match b {
            ' ' => false,
            'x' | 'X' | '✓' | '✔' | '*' | '•' | '■' => true,
            _ => return None,
        };
        let rest = c.as_str();
        (matches!((a, z), ('[', ']') | ('(', ')')) && rest.starts_with(' ')).then(|| *t = rest.trim_start())?;
        Some(on)
    };
    let mut ticked = tick(&mut t);
    let first = ticked.is_some();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    let mut n = None;
    if (1..=2).contains(&digits) {
        if let Some(rest) = t[digits..].strip_prefix(['.', ')']).filter(|r| r.starts_with(' ')) {
            n = t[..digits].parse().ok().filter(|n| *n > 0);
            t = rest.trim_start();
        }
    }
    if n.is_some() && ticked.is_none() {
        ticked = tick(&mut t);
    }
    // Qwen paints a caret of its own in front of what one writes.
    let text = if n.is_some() { t.strip_prefix("> ").unwrap_or(t) } else { t };
    (!text.is_empty()).then(|| Entry { marked, n, ticked, first, at: l.at + whole - t.chars().count(), text: text.trim_end().into() })
}

/// The hints that name keys: they are for the terminal, and our buttons do the same.
fn hint(t: &str) -> bool {
    let t = t.to_lowercase();
    let key = ["enter", "esc", "↑", "⇆", "←", "space", "tab ", "tab/", "ctrl+", "shift+tab"].iter().any(|k| t.contains(k));
    let does = ["cancel", "select", "navigate", "confirm", "submit", "toggle", "amend", "dismiss", "switch", "choose", "reject", "close", "edit", "send", "interrupt", "accept", "continue", "go back", "scroll", "expand"].iter().any(|k| t.contains(k));
    key && does
}

/// "Yes, proceed (y)" without the key, which only counts in the terminal.
fn without_key(t: &str) -> String {
    const KEYS: [&str; 9] = ["esc", "enter", "return", "tab", "shift+tab", "space", "once", "or", "ctrl+c"];
    let mut t = t.trim();
    while let Some((a, b)) = t.strip_suffix(')').and_then(|r| r.rsplit_once(" (")) {
        let key = |w: &str| w.chars().count() == 1 || KEYS.contains(&w.to_lowercase().as_str());
        if a.is_empty() || !b.split([' ', '/', ',']).filter(|w| !w.is_empty()).all(key) {
            break;
        }
        t = a.trim_end();
    }
    t.into()
}

fn own(t: &str) -> bool {
    let t = t.trim_start_matches(['>', ' ']).to_lowercase();
    ["type something", "type your", "type a", "enter a custom", "enter your own", "something else", "other (", "custom answer", "write your own"].iter().any(|w| t.starts_with(w)) || t == "other" || t == "other..." || t == "other…"
}

/// The answers, from top to bottom: the row of each, and the row behind the last one.
struct List {
    at: Vec<(usize, Entry)>,
    to: usize,
}

fn numbered(l: &[Line]) -> Option<List> {
    let mut at: Vec<(usize, Entry)> = vec![];
    for r in (0..l.len()).rev() {
        if at.last().is_some_and(|a| a.0 - r > 9) {
            break;
        }
        let Some(e) = entry(&l[r]) else { continue };
        let Some(n) = e.n else { continue };
        match at.last().and_then(|a| a.1.n) {
            Some(b) if n + 1 != b => continue,
            _ => at.push((r, e)),
        }
        if n == 1 {
            break;
        }
    }
    at.reverse();
    // Where a long list was scrolled, the first ones are out of sight.
    (at.len() > 1).then(|| List { to: at[at.len() - 1].0 + 1, at })
}

fn marked(s: &Screen, l: &[Line]) -> Option<List> {
    let from = l.len().saturating_sub(16);
    let (row, at) = (from..l.len()).rev().find_map(|r| {
        let t = &l[r].text;
        let c = t.chars().next().filter(|c| MARKS.contains(c) && *c != '●')?;
        let gap = t.chars().skip(1).take_while(|c| *c == ' ').count();
        (gap > 0 && t.chars().count() > 1 + gap).then_some((r, l[r].at + c.len_utf8().min(1) + gap))
    })?;
    // The other answers stand right above and below, in the same column.
    let fits = |r: usize| r < l.len() && at < s.cols && s.row(r)[at].c != ' ' && s.row(r)[..at].iter().all(|c| c.c == ' ' || SIDES.contains(&c.c) || MARKS.contains(&c.c)) && !hint(&l[r].text);
    let (mut a, mut b) = (row, row + 1);
    while a > 0 && fits(a - 1) {
        a -= 1;
    }
    while fits(b) {
        b += 1;
    }
    let of = |r: usize| Entry { marked: r == row, n: Some((r - a) as u8 + 1), ticked: entry(&l[r]).and_then(|e| e.ticked), first: false, at, text: entry(&l[r]).map_or(String::new(), |e| e.text) };
    (fits(row) && (2..14).contains(&(b - a))).then(|| List { at: (a..b).map(|r| (r, of(r))).collect(), to: b })
}

/// Buttons side by side, as OpenCode has them: "Allow once   Always allow   Reject      ⇆ select  enter confirm".
fn across(s: &Screen, l: &[Line]) -> Option<List> {
    let r = (l.len().saturating_sub(8)..l.len()).rev().find(|&r| l[r].text.contains("⇆ select"))?;
    let mut at: Vec<(usize, Entry)> = vec![];
    for (from, _, text) in pieces(s, r, &l[r], 3) {
        if text.contains("ctrl+") || hint(&text) || text.starts_with('⇆') {
            break;
        }
        at.push((r, Entry { marked: false, n: Some(at.len() as u8 + 1), ticked: None, first: false, at: from, text }));
    }
    if let Some(i) = odd(at.iter().map(|a| paint(&s.row(r)[a.1.at]))) {
        at[i].1.marked = true;
    }
    (at.len() > 1 && at.iter().any(|a| a.1.marked)).then_some(List { at, to: r + 1 })
}

/// What stands in one row with at least `gap` blanks between: (from, to, text).
fn pieces(s: &Screen, r: usize, l: &Line, gap: usize) -> Vec<(usize, usize, String)> {
    let row = &s.row(r)[..l.to];
    let (mut out, mut at) = (vec![], l.at);
    while at < l.to {
        let to = (at..l.to).find(|&i| row[i].c == '│' || row[i..].iter().take(gap).filter(|c| c.c == ' ').count() == gap).unwrap_or(l.to);
        if to > at {
            out.push((at, to, row[at..to].iter().filter(|c| c.at & crate::term::TAIL == 0).map(|c| c.c).collect::<String>().trim().to_string()));
        }
        at = (to..l.to).find(|&i| row[i].c != ' ' && row[i].c != '│').unwrap_or(l.to);
    }
    out.retain(|p| !p.2.is_empty());
    out
}

/// The only one that looks different from all others.
fn odd(l: impl Iterator<Item = (u32, u32, u8)>) -> Option<usize> {
    let l: Vec<_> = l.collect();
    let one = |f: &dyn Fn(&(u32, u32, u8)) -> u32| {
        let v: Vec<u32> = l.iter().map(f).collect();
        let mut it = (0..v.len()).filter(|&i| v.iter().filter(|x| **x == v[i]).count() == 1);
        it.next().filter(|_| it.next().is_none())
    };
    // Its ground says more than its colour. Of two, only the one with a ground of its own can be meant.
    if l.len() == 2 {
        let own = |i: usize| l[i].1 != crate::term::DEFAULT || l[i].2 & (INVERSE | BOLD) != 0;
        return match (own(0), own(1)) {
            (true, false) => Some(0),
            (false, true) => Some(1),
            _ => None,
        };
    }
    one(&|x| x.1).or_else(|| one(&|x| (x.2 & INVERSE) as u32)).or_else(|| one(&|x| x.0)).or_else(|| one(&|x| x.2 as u32))
}

/// "← ✓ Database │ □ Extras │ ≡ Review →", "Database ✔   Extras   Submit" or "▸ Database   Extras  Submit".
#[allow(clippy::type_complexity)]
fn tabs(s: &Screen, r: usize, l: &Line) -> Option<(Vec<(String, bool)>, Option<usize>)> {
    let last = l.text.trim_end_matches(['→', ' ']).rsplit([' ']).next()?.to_lowercase();
    if !SENDS.contains(&last.as_str()) || l.text.contains("? ") {
        return None;
    }
    let (mut out, mut looks, mut here) = (vec![], vec![], None);
    let row = s.row(r);
    // Qwen puts its mark right behind the tab before it.
    let halves = |(a, b, t): (usize, usize, String)| match (a + 1..b).find(|&i| row[i].c == '▸') {
        Some(i) => vec![(a, i, row[a..i].iter().map(|c| c.c).collect::<String>()), (i, b, row[i..b].iter().map(|c| c.c).collect())],
        None => vec![(a, b, t)],
    };
    for (from, to, text) in pieces(s, r, l, 2).into_iter().flat_map(halves) {
        let bare = text.trim_matches(['←', '→', ' ']);
        if bare.is_empty() || (out.is_empty() && bare == "Ask") {
            continue;
        }
        let done = bare.contains(['✓', '✔', '☒', '☑']);
        if bare.starts_with('▸') {
            here = Some(out.len());
        }
        let name = bare.trim_matches(['✓', '✔', '☒', '☑', '☐', '□', '≡', '▸', ' ']);
        // Its look counts at the first letter of the name, not at the signs before it.
        looks.push(paint(&row[(from..to).find(|&i| row[i].c.is_alphanumeric()).unwrap_or(from)]));
        out.push((name.to_string(), done));
    }
    // Claude Code has a tick at the one that sends from the beginning. Here it would say that they are sent.
    if let Some(l) = out.last_mut() {
        l.1 = false;
    }
    // The one with a ground of its own is open, or else the one that looks different.
    let ground = row[l.at.saturating_sub(1)].bg;
    let raised = |x: &(u32, u32, u8)| x.1 != ground || x.2 & INVERSE != 0;
    let here = here.or_else(|| looks.iter().position(raised).filter(|_| looks.iter().filter(|x| raised(x)).count() == 1)).or_else(|| odd(looks.into_iter()));
    (out.len() > 1 && out.iter().all(|t| !t.0.is_empty() && t.0.chars().count() < 40)).then_some((out, here))
}

/// One answer of Grok: its key, whether it is picked, whether several can be, and its words.
fn radio(t: &str) -> Option<(Option<char>, bool, bool, &str)> {
    let (key, rest) = match t.split_once(' ') {
        Some((k, r)) if k.len() == 1 && r.trim_start().starts_with(['(', '[']) => (k.chars().next(), r.trim_start()),
        _ => (None, t),
    };
    let (on, many, text) = [("(○) ", false, false), ("(●) ", true, false), ("[ ] ", false, true), ("[x] ", true, true)].iter().find_map(|(w, on, many)| Some((*on, *many, rest.strip_prefix(w)?)))?;
    (!many || key.is_some()).then_some((key, on, many, text.trim()))
}

/// Grok asks behind a bar: the question, what it is about, the answers with a key in front of each, and the hints.
fn barred(s: &Screen, l: &[Line]) -> Option<Question> {
    let bar = |r: usize| s.row(r).iter().find(|c| c.c != ' ').is_some_and(|c| c.c == '┃');
    let low = (l.len().saturating_sub(4)..l.len()).rev().find(|&r| bar(r))?;
    let top = (0..=low).rev().take_while(|&r| bar(r)).last()?;
    let first = (top..=low).find(|&r| radio(&l[r].text).is_some_and(|a| a.0.is_some()))?;
    let mut q = Question { row: first, top: Some(top), way: Way::Radio, clear: true, ..Default::default() };
    let mut open = false;
    for x in &l[first..=low] {
        if x.empty() {
            break;
        }
        let Some((key, on, many, text)) = radio(&x.text) else {
            // The words of the answer above go on here.
            if let Some(c) = q.list.last_mut().filter(|_| open) {
                c.note = format!("{} {}", c.note, x.text).trim().into();
            }
            continue;
        };
        // One without a key, such as the one that allows everything from now on, is left to the terminal.
        let own = key == Some('z');
        let n = if own { q.list.last().map_or(1, |c| c.n + 1) } else { key.and_then(|k| k.to_digit(10)).unwrap_or(0) as u8 };
        open = n > 0;
        if !open {
            continue;
        }
        let (text, note) = text.split_once("  ").unwrap_or((text, ""));
        let text = text.trim_end_matches(" (type to add feedback)");
        q.list.push(Choice { n, text: text.into(), note: note.trim().into(), ticked: many.then_some(on), own });
        if on && !many {
            q.marked = Some(n);
        }
    }
    for x in l[top..first].iter().filter(|x| !x.empty() && x.text != "e edit pattern") {
        q.about.push(x.text.trim_start_matches(['›', ' ']).into());
    }
    // The first button is the bright one, and that shall not be a rule for all times.
    q.list.sort_by_key(|c| ["Always ", "Never "].iter().any(|w| c.text.starts_with(w)));
    // A long question goes over several lines, and ends before the first empty one.
    let begin = (top..first).find(|&r| !l[r].empty())?;
    let lines = (begin..first).take_while(|&r| !l[r].empty() && l[r].at == l[begin].at).count();
    q.ask = q.about.drain(..lines).collect::<Vec<_>>().join(" ");
    (q.list.len() > 1).then_some(q)
}

/// The question an agent is asking.
pub fn question(s: &Screen) -> Option<Question> {
    if let Some(s) = s.beside() {
        return question(&s);
    }
    let l: Vec<Line> = (0..s.last_row()).map(|r| Line::of(s, r)).collect();
    if let Some(q) = barred(s, &l) {
        return Some(q);
    }
    let nums = numbered(&l);
    let arrows = marked(s, &l).filter(|m| {
        let sends = |r: usize| entry(&l[r]).is_some_and(|e| SENDS.contains(&e.text.to_lowercase().as_str()));
        nums.as_ref().is_none_or(|n| m.at[0].0 >= n.to && !m.at.iter().any(|a| sends(a.0)))
    });
    let (list, way) = match (arrows, nums, across(s, &l)) {
        (Some(m), ..) => (m, Way::Down),
        (_, _, Some(a)) => (a, Way::Across),
        (_, Some(n), _) => {
            let way = if n.at.iter().any(|a| a.1.n > Some(9)) { Way::Down } else if n.at[0].1.first { Way::DigitSpace } else { Way::Digit };
            (n, way)
        }
        _ => return last_page(s, &l).or_else(|| letters(&l)),
    };
    let first = list.at[0].0;
    let mut by_look = false;
    let mut q = Question { row: first, way, marked: list.at.iter().find(|a| a.1.marked).and_then(|a| a.1.n), ..Default::default() };

    if q.marked.is_none() && way != Way::Letter {
        // OpenCode only gives it another colour.
        q.marked = odd(list.at.iter().map(|a| paint(&s.row(a.0)[a.1.at]))).and_then(|i| list.at[i].1.n);
        by_look = q.marked.is_some();
    }

    // The answers, each with the lines below it.
    let (region, boxed) = region(s, &l, first);
    let right = if boxed { l[first..list.to].iter().map(|x| x.to).max().unwrap_or(s.cols).max(s.row(first).iter().rposition(|c| SIDES.contains(&c.c)).unwrap_or(s.cols)) } else { s.cols };
    let mut end = list.to;
    for (i, (r, e)) in list.at.iter().enumerate() {
        let mut c = Choice { n: e.n.unwrap_or(i as u8 + 1), text: e.text.clone(), ticked: e.ticked, ..Default::default() };
        let to = list.at.get(i + 1).map_or(l.len(), |n| n.0);
        let mut before = &l[*r];
        for x in l.iter().take(to).skip(r + 1).take_while(|x| way != Way::Across && !x.empty() && !x.drawn() && x.at + 1 >= e.at && !hint(&x.text)) {
            if SENDS.contains(&x.text.to_lowercase().as_str()) || entry(x).is_some_and(|e| e.marked) {
                break;
            }
            let look = |x: &Line, r: usize| paint(&s.row(r)[x.at.min(s.cols - 1)]).0;
            let here = l.iter().position(|y| std::ptr::eq(x, y)).unwrap_or(*r);
            let word = x.text.split(' ').next().map_or(0, |w| w.chars().count());
            // It goes on if its next word had no room any more.
            let folded = before.to + 1 + word + 3 > right;
            let same = look(x, here) == paint(&s.row(*r)[e.at.min(s.cols - 1)]).0;
            match (c.note.is_empty(), folded) {
                (true, true) if same => c.text = format!("{} {}", c.text, x.text),
                (true, _) => c.note = x.text.clone(),
                _ => c.note = format!("{} {}", c.note, x.text),
            }
            before = x;
            end = end.max(here + 1);
        }
        c.text = without_key(&c.text);
        c.own = own(&c.text);
        q.list.push(c);
    }

    // What stands below: the line that sends, more words, and the hints.
    let (mut below, mut hints) = (vec![], String::new());
    let mut told = false;
    for (i, x) in l.iter().enumerate().skip(if way == Way::Across { first } else { end }) {
        if x.empty() {
            continue;
        }
        if hint(&x.text) {
            told = true;
            hints += &format!("{} ", x.text.to_lowercase());
        } else if x.drawn() {
            told |= boxed && i > end && x.text.starts_with(['╰', '└']);
        } else if way == Way::Across {
        } else if let Some(e) = entry(x).filter(|e| e.n.is_none() && SENDS.contains(&e.text.to_lowercase().as_str())) {
            q.send = Some(e.marked);
        } else if !told && !x.text.starts_with(|c| ('\u{2800}'..='\u{28ff}').contains(&c)) {
            below.push(x.text.clone());
        }
    }
    q.amend = hints.contains("tab to amend");
    q.long = (from_top(&l, first)..l.len()).any(|r| l[r].text == "▼");
    q.tab = hints.contains("⇆ tab") || hints.contains("tab/arrow");
    q.clear = !hints.is_empty() && q.marked.is_some() && !by_look;
    let sure = !hints.is_empty() || q.marked.is_some() && !by_look;

    // What stands above: the names of all questions, this question, and what it is about.
    let head = |r: usize| l[r].text.starts_with("Ask · ") || l[r].text == "Questions" || l[r].text == "Answer Questions" || l[r].text.starts_with("(Select ");
    let from = region.map_or(first.saturating_sub(12), |r| r + 1);
    let mut names = None;
    for r in from..first {
        if let Some((t, here)) = tabs(s, r, &l[r]) {
            (q.tabs, q.here, names) = (t, here, Some(r));
        }
    }
    let begin = names.map_or(from, |r| r + 1);
    let summary = !q.tabs.is_empty() && (q.here == Some(q.tabs.len() - 1) || q.list.iter().any(|c| c.text.to_lowercase().starts_with("submit")));
    let asks = |r: usize| l[r].text.ends_with(['?', '？', '؟']) && !["$ ", "Reason:"].iter().any(|p| l[r].text.starts_with(p));
    let plain = |r: usize| !l[r].empty() && !l[r].drawn() && !head(r);
    let ask = if summary {
        None
    } else {
        (begin..first).rev().find(|&r| asks(r)).or_else(|| if boxed { (begin..first).find(|&r| plain(r)) } else { (begin..first).rev().find(|&r| plain(r) && l[r].text.chars().any(char::is_alphabetic)) })
    };
    let mut start = ask;
    if let Some(r) = ask {
        q.ask = l[r].text.clone();
        // A long question goes over several lines.
        let mut a = r;
        while a > begin && plain(a - 1) && l[a - 1].at == l[a].at && l[a - 1].to + l[a].text.split(' ').next().map_or(0, |w| w.chars().count()) + 4 > right {
            a -= 1;
            q.ask = format!("{} {}", l[a].text, q.ask);
        }
        q.ask = q.ask.trim_start_matches(['△', '⚠', '\u{fe0f}', '?', ' ']).to_string();
        start = Some(a);
        if let Some((a, rest)) = q.ask.split_once("? ").filter(|_| !q.ask.ends_with('?')) {
            q.about.push(rest.into());
            q.ask = format!("{a}?");
        }
    }
    let of_ask = |r: usize| start.zip(ask).is_some_and(|(a, b)| (a..=b).contains(&r));
    let above = (from..start.unwrap_or(first)).filter(|&r| plain(r) && Some(r) != names).count();
    let whole = boxed || summary || (region.is_some() && above == 0);
    let mut cut = if whole { region.or(names) } else { [start, names].into_iter().flatten().min() };
    let tell = |at: usize| (at.max(from)..first).filter(|&r| plain(r) && !(summary && said(&l[r].text)) && !of_ask(r) && Some(r) != names).map(|r| l[r].text.trim_matches(['│', ' ']).to_string()).collect::<Vec<_>>();
    let mut about = tell(cut.unwrap_or(first));
    if about.len() > MOST {
        // Too much for a card, such as a whole file: that stays in the terminal.
        cut = start;
        about = tell(start.unwrap_or(first));
    }
    about.extend(below);
    q.about.extend(about);
    q.top = cut.filter(|_| sure);
    Some(q)
}
fn from_top(l: &[Line], first: usize) -> usize {
    (first..l.len()).find(|&r| l[r].drawn()).unwrap_or(l.len())
}
/// How many lines of what a question is about have room in a card.
const MOST: usize = 14;

/// Where the frame around the answers begins: the edge of a box, or the last line across.
fn region(s: &Screen, l: &[Line], first: usize) -> (Option<usize>, bool) {
    let side = s.row(first).iter().position(|c| c.c != ' ').filter(|&i| matches!(s.row(first)[i].c, '│' | '┃'));
    let Some(x) = side else {
        let rule = |r: usize| s.row(r).iter().filter(|c| matches!(c.c, '─' | '━')).count() * 10 >= s.cols * 6 && l[r].drawn();
        return ((first.saturating_sub(60)..first).rev().find(|&r| rule(r)), false);
    };
    if s.row(first)[x].c == '┃' {
        let top = (0..first).rev().take_while(|&r| s.row(r)[x].c == '┃').last();
        return (top.map(|t| t.saturating_sub(1)), true);
    }
    ((0..first).rev().find(|&r| matches!(s.row(r)[x].c, '╭' | '┌')), true)
}

/// Words above and below the answers that our own card says already.
fn said(t: &str) -> bool {
    t.ends_with("answers:") || t.ends_with("your answers?")
}

/// The end of several questions: what was answered, and only Enter is left.
fn last_page(s: &Screen, l: &[Line]) -> Option<Question> {
    let foot = (l.len().saturating_sub(14)..l.len()).rev().find(|&r| {
        let t = l[r].text.to_lowercase();
        hint(&t) && (t.contains("enter submit") || t.contains("enter to submit"))
    })?;
    let (r, (t, here)) = (foot.saturating_sub(30)..foot).rev().find_map(|r| Some((r, tabs(s, r, &l[r])?)))?;
    let (top, _) = region(s, l, foot);
    let about = l[r + 1..foot].iter().filter(|x| !x.empty() && !x.drawn() && !said(&x.text)).map(|x| x.text.clone()).collect();
    Some(Question { about, row: foot, top: Some(top.unwrap_or(r)), here: here.or(Some(t.len() - 1)), tabs: t, tab: l[foot].text.contains("⇆ tab"), clear: true, ..Default::default() })
}

/// "Overwrite it? [y/N]"
fn letters(l: &[Line]) -> Option<Question> {
    let r = (0..l.len()).rev().find(|&r| !l[r].empty())?;
    let t = l[r].text.trim_end_matches([' ', ':', '>', '█']);
    let low = t.to_lowercase();
    let k = ["[y/n]", "(y/n)", "[yes/no]", "(yes/no)"].iter().find(|k| low.ends_with(**k))?;
    let ask = t[..t.len() - k.len()].trim().to_string();
    let choice = |n, t: &str| Choice { n, text: t.into(), ..Default::default() };
    (!ask.is_empty()).then(|| Question { ask, list: vec![choice(1, "Yes"), choice(2, "No")], row: r, way: Way::Letter, ..Default::default() })
}

impl Question {
    /// One that no terminal shows.
    pub fn new(ask: String, about: Vec<String>, list: Vec<Choice>, space: Option<Space>) -> Self {
        Self { ask, about, list, space, ..Self::default() }
    }
    /// Whether it is the same question, whatever is marked or ticked in it.
    pub fn same(&self, q: &Question) -> bool {
        let words = |q: &Question| q.list.iter().map(|c| c.text.clone()).collect::<Vec<_>>();
        (&self.ask, &self.about, self.here) == (&q.ask, &q.about, q.here) && words(self) == words(q)
    }
    /// Whether nothing else can look like this.
    pub fn clear(&self) -> bool {
        self.clear && (self.over() || self.ask.ends_with('?'))
    }
    /// Whether more than one answer can be ticked.
    pub fn many(&self) -> bool {
        self.list.iter().any(|c| c.ticked.is_some())
    }
    /// Whether only sending is left.
    pub fn over(&self) -> bool {
        self.list.is_empty() && self.space.is_none()
    }
    pub fn own(&self) -> Option<&Choice> {
        self.list.iter().find(|c| c.own)
    }
    /// Whether an answer of one's own has a place.
    pub fn free(&self) -> bool {
        self.own().is_some() || self.space == Some(Space::Words) || self.long && self.no().is_none()
    }
    /// The keys that bring the next answers of a long list in sight.
    pub fn more(&self) -> Option<Vec<Key>> {
        let last = self.list.last().filter(|_| self.long)?.n;
        Some(vec![Key::Named("down"); (last + 1 - self.marked.unwrap_or(last).min(last)) as usize])
    }
    /// The answer that turns it down, to say then what to do instead. Who does not trust a folder leaves the agent, and
    /// then nobody is there to hear it.
    pub fn no(&self) -> Option<&Choice> {
        let leaves = |t: &str| ["trust", "exit", "quit"].iter().any(|w| t.to_lowercase().contains(w));
        self.list.iter().rev().filter(|c| !leaves(&self.ask) && !leaves(&c.text)).find(|c| ["no", "deny", "reject", "decline", "skip"].contains(&c.text.to_lowercase().split([',', ' ', '.']).next().unwrap_or("")))
    }
    /// Whether it is about a yes or a no.
    pub fn plain(&self) -> bool {
        !self.many() && self.tabs.is_empty() && !self.free()
    }

    fn to(&self, n: u8) -> Vec<Key> {
        let m = self.marked.unwrap_or(1);
        let (back, on) = if self.way == Way::Across { ("left", "right") } else { ("up", "down") };
        vec![Key::Named(if n > m { on } else { back }); n.abs_diff(m) as usize]
    }
    /// The keys that leave it without an answer. Esc does that everywhere but in Grok.
    pub fn leave(&self) -> Key {
        match (self.way, self.own()) {
            (Way::Radio, Some(_)) => Key::Text("X".into()),
            (Way::Radio, None) => Key::Text("\x03".into()),
            _ => Key::Named("esc"),
        }
    }
    /// The keys that give this answer, or tick it.
    pub fn pick(&self, n: u8) -> Vec<Key> {
        match self.way {
            Way::Radio if self.own().is_some_and(|c| c.n == n) => vec![Key::Text("z".into())],
            Way::Radio => vec![Key::Text(n.to_string())],
            Way::Digit => vec![Key::Text(n.to_string())],
            Way::DigitSpace => vec![Key::Text(n.to_string()), Key::Text(" ".into())],
            Way::Letter => vec![Key::Text(if n == 1 { "y" } else { "n" }.into())],
            Way::Down | Way::Across => {
                let mut k = self.to(n);
                k.push(if self.many() { Key::Text(" ".into()) } else { Key::Named("enter") });
                k
            }
        }
    }
    /// The keys that go on to the next question, or send all of them.
    pub fn on(&self) -> Vec<Key> {
        let turn = Key::Named(if self.tab { "tab" } else { "right" });
        match self.send {
            _ if self.over() => vec![Key::Named("enter")],
            // With a single question there is nothing to look at again.
            _ if self.tabs.len() == 2 => vec![turn, Key::Named("enter")],
            _ if !self.tabs.is_empty() => vec![turn],
            // Above the first one comes the last one again.
            _ if self.long && self.many() && self.send != Some(true) => {
                let mut k = vec![Key::Named("up"); self.marked.unwrap_or(1) as usize];
                k.push(Key::Named("enter"));
                k
            }
            Some(false) => vec![Key::Named("tab"), Key::Named("enter")],
            _ => vec![Key::Named("enter")],
        }
    }
    /// The keys that go to another one of the questions.
    pub fn turn(&self, to: usize) -> Vec<Key> {
        let Some(here) = self.here.filter(|_| !self.tab || to > self.here.unwrap_or(0)) else {
            // Tab only goes one way, and around.
            let n = self.tabs.len();
            return self.here.map_or(vec![], |h| vec![Key::Named("tab"); (to + n - h) % n]);
        };
        let k = if self.tab { "tab" } else if to > here { "right" } else { "left" };
        vec![Key::Named(k); to.abs_diff(here)]
    }
    /// The keys that answer in one's own words.
    pub fn say(&self, text: &str) -> Option<Vec<Key>> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(c) = self.own() {
            let mut k = if self.way == Way::Down { self.to(c.n) } else if self.way == Way::Radio { self.pick(c.n) } else { vec![Key::Text(c.n.to_string())] };
            k.extend([Key::Text(text), Key::Named("enter")]);
            return Some(k);
        }
        if self.free() {
            // Gemini has a place for that at the end of the list, and above the first one comes the last one again.
            let mut k = vec![Key::Named("up"); self.marked.unwrap_or(1) as usize + self.many() as usize];
            k.extend([Key::Text(text), Key::Named("enter")]);
            return Some(k);
        }
        // Claude Code takes the reason along with the no.
        let n = self.no().filter(|_| self.amend && self.marked.is_some())?.n;
        let mut k = self.to(n);
        k.extend([Key::Named("tab"), Key::Text(text), Key::Named("enter")]);
        Some(k)
    }
}

/// Messages that an agent keeps until it has time, and the keys that have it read them at once.
#[derive(Clone, PartialEq, Debug)]
pub struct Queue {
    pub waits: Vec<String>,
    pub now: String,
}
/// Claude Code writes "⎿  Queued · ctrl+x ctrl+s to send now" below them.
pub fn queue(s: &Screen) -> Option<Queue> {
    let last = s.last_row();
    let r0 = last.saturating_sub(40);
    let l: Vec<Line> = (r0..last).map(|r| Line::of(s, r)).collect();
    let r = l.iter().rposition(|x| x.text.contains("Queued") && x.text.ends_with("to send now")).filter(|r| *r > 0)?;
    let keys = l[r].text.strip_suffix(" to send now")?.rsplit(" · ").next()?;
    let now = keys.split_whitespace().map(|k| {
        let c = k.strip_prefix("ctrl+").filter(|c| c.len() == 1)?.chars().next().filter(char::is_ascii_lowercase)?;
        Some((c as u8 - b'a' + 1) as char)
    });
    let now: String = now.collect::<Option<_>>()?;
    let (mut waits, mut lines): (Vec<String>, Vec<&str>) = (vec![], vec![]);
    // Several of them stand below each other in the same colour. What was sent before has another one.
    let look = |i: usize| s.row(r0 + i).iter().rev().find(|c| c.c != ' ').map(|c| (c.fg, c.at));
    let same = |i: usize| look(i) == look(r - 1);
    for (i, x) in l[..r].iter().enumerate().rev() {
        if x.empty() && lines.is_empty() {
            continue;
        }
        if x.empty() || !same(i) || x.text.starts_with(['●', '✻', '⎿']) {
            break;
        }
        match x.text.strip_prefix('❯') {
            Some(t) => {
                lines.push(t.trim());
                waits.push(lines.drain(..).rev().collect::<Vec<_>>().join(" "));
            }
            None => lines.push(&x.text),
        }
    }
    waits.reverse();
    (!waits.is_empty()).then_some(Queue { waits, now })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(cols: usize, text: &str) -> Question {
        question(&screen(cols, text)).unwrap()
    }
    fn screen(cols: usize, text: &str) -> Screen {
        let mut s = Screen::new(cols, 0);
        s.feed(text.as_bytes(), true);
        s
    }
    fn words(q: &Question) -> Vec<&str> {
        q.list.iter().map(|c| c.text.as_str()).collect()
    }
    fn text(t: &str) -> Key {
        Key::Text(t.into())
    }
    use Key::Named;

    const RULE: &str = "────────────────────────────────────────────────────────────";

    #[test]
    fn a_permission_with_its_command_above() {
        let q = read(60, "● Bash(rm -rf dist)\n\nDo you want to proceed?\n❯ 1. Yes\n  2. Yes, always\n  3. No\n\nEsc to cancel · tab to amend");
        assert_eq!((q.ask.as_str(), q.marked, q.row), ("Do you want to proceed?", Some(1), 3));
        assert_eq!(words(&q), ["Yes", "Yes, always", "No"]);
        assert_eq!(q.pick(2), [text("2")]);
        assert_eq!(q.top, Some(2), "the command stays in the terminal");
        assert_eq!(q.say("only show it").unwrap(), [Named("down"), Named("down"), Named("tab"), text("only show it"), Named("enter")]);
        let s = screen(60, "● Bash(rm -rf dist)\n\nDo you want to proceed?\n❯ 1. Yes\n  2. No");
        assert_eq!(crate::term::small(&s, 60, false).last_row(), 3);
    }

    #[test]
    fn answers_without_numbers_are_reached_with_the_arrow_keys() {
        let q = read(60, &format!("{RULE}\nTrust this folder?\n\nIts files can run code.\n\n ❯ No, exit\n   Yes, I trust it\n\n enter to confirm"));
        assert_eq!((words(&q), q.marked, q.top), (vec!["No, exit", "Yes, I trust it"], Some(1), Some(0)));
        assert_eq!((q.about.as_slice(), q.pick(2)), (["Its files can run code.".to_string()].as_slice(), vec![Named("down"), Named("enter")]));
        assert!(q.clear());
        // A no would end the agent, and then the words would go to the shell.
        assert_eq!((q.no(), q.say("why")), (None, None));
    }

    #[test]
    fn several_questions_with_boxes_to_tick() {
        let tabs = "←  ☒ Database  \x1b[7m ☐ Extras \x1b[0m  ✔ Submit  →";
        let q = read(60, &format!("{RULE}\n{tabs}\n\nWhat else shall I add?\n\n❯ 1. [ ] Tests\n         Write tests for it\n  2. [✔] Docs\n  3. [ ] Type something else\n     Next\n\nEnter to select · Tab/Arrow keys to navigate · Esc to cancel"));
        assert_eq!((q.here, q.tabs.len(), q.tabs[0].clone()), (Some(1), 3, ("Database".into(), true)));
        assert_eq!(q.tabs[2], ("Submit".into(), false), "nothing is sent yet");
        assert_eq!((q.list[0].note.as_str(), q.list[0].ticked, q.list[1].ticked), ("Write tests for it", Some(false), Some(true)));
        assert!(q.list[2].own && q.many());
        assert_eq!((q.on(), q.turn(2)), (vec![Named("tab")], vec![Named("tab")]));
        assert_eq!(q.say("a  page\nof it").unwrap(), [text("3"), text("a page of it"), Named("enter")]);
    }

    #[test]
    fn one_question_with_a_line_that_sends() {
        let at = |m: &str, n: &str| read(60, &format!("What else shall I add?\n\n{m} 1. [ ] Tests\n  2. [x] Docs\n{n}   Submit\n\nEnter to select · Esc to cancel"));
        assert_eq!(at("❯", " ").on(), [Named("tab"), Named("enter")]);
        assert_eq!(at(" ", "❯").on(), [Named("enter")]);
    }

    #[test]
    fn the_box_of_gemini_and_what_its_list_hides() {
        let q = read(46, "> hello\n╭──────────────────────────────────────────╮\n│ Answer Questions                         │\n│                                          │\n│ Which database?                          │\n│                                          │\n│ ▲                                        │\n│ ● 1.  SQLite                             │\n│       One file                           │\n│   2.  Postgres                           │\n│ ▼                                        │\n│ Enter to select · Esc to cancel          │\n╰──────────────────────────────────────────╯");
        assert_eq!((q.ask.as_str(), q.top, q.about.len(), q.marked), ("Which database?", Some(1), 0, Some(1)));
        assert_eq!((words(&q), q.list[0].note.as_str()), (vec!["SQLite", "Postgres"], "One file"));
        assert_eq!(q.more().unwrap(), [Named("down"), Named("down")]);
        assert_eq!(q.say("MariaDB").unwrap(), [Named("up"), text("MariaDB"), Named("enter")]);
    }

    #[test]
    fn only_sending_is_left() {
        let q = read(60, "┃  Database   Extras  \x1b[48;2;80;80;80m Submit \x1b[0m\n┃\n┃  Review your answers:\n┃  Database: SQLite\n┃\n┃  ⇆ tab  enter submit  esc dismiss\n╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀");
        assert!(q.over() && q.clear());
        assert_eq!((q.about.as_slice(), q.here, q.on()), (["Database: SQLite".to_string()].as_slice(), Some(2), vec![Named("enter")]));
    }

    #[test]
    fn buttons_side_by_side() {
        let q = read(90, "hello\n┃  △ Permission required\n┃\n┃  $ rm -rf dist\n┃\n┃  \x1b[48;2;200;150;90m Allow once \x1b[0m   Always allow    Reject        ⇆ select  enter confirm\n╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀");
        assert_eq!((q.ask.as_str(), words(&q)), ("Permission required", vec!["Allow once", "Always allow", "Reject"]));
        assert_eq!((q.about.as_slice(), q.marked), (["$ rm -rf dist".to_string()].as_slice(), Some(1)));
        assert_eq!(q.pick(3), [Named("right"), Named("right"), Named("enter")]);
        assert_eq!(q.no().map(|c| c.n), Some(3));
    }

    #[test]
    fn where_a_number_only_moves_the_mark() {
        let q = read(60, "What else shall I add?\n\n❯ [ ] 1. Tests\n  [✓] 2. Docs\n\nSpace: Toggle · Enter: Confirm · Esc: Cancel");
        assert_eq!((q.pick(2), q.on(), q.list[1].ticked), (vec![text("2"), text(" ")], vec![Named("enter")], Some(true)));
    }

    #[test]
    fn the_words_of_codex() {
        let q = read(70, "  Would you like to run the following command?\n\n  Reason: May I remove the old build?\n\n  $ rm -rf dist\n\n› 1. Yes, proceed (y)\n  2. Yes, and don't ask again for commands that start with `rm -rf\n     dist` (p)\n  3. No, and tell Codex what to do differently (esc)\n\n  Press enter to confirm or esc to cancel");
        assert_eq!(q.ask, "Would you like to run the following command?");
        assert_eq!(q.about, ["Reason: May I remove the old build?", "$ rm -rf dist"]);
        assert_eq!(words(&q), ["Yes, proceed", "Yes, and don't ask again for commands that start with `rm -rf dist`", "No, and tell Codex what to do differently"]);
    }

    #[test]
    fn grok_asks_behind_a_bar() {
        let q = read(90, "  ◆ Thought for 1s\n  ◆ Delete old.txt… 4.2s   [stop]\n\n  ┃\n  ┃  ›  Delete old.txt as requested\n  ┃  │ rm old.txt\n  ┃  e edit pattern\n  ┃\n  ┃  1 (○) Always allow: rm old.txt\n  ┃  3 (●) Yes, proceed\n  ┃  4 (○) No, reject (type to add feedback)\n  ┃    (○) Yes, and don't ask again for anything\n  ┃\n\n  1/4:select  │  Tab:next option  │  Ctrl+c:cancel");
        assert_eq!((q.ask.as_str(), q.about.as_slice(), q.top), ("Delete old.txt as requested", ["rm old.txt".to_string()].as_slice(), Some(3)));
        assert_eq!((words(&q), q.marked), (vec!["Yes, proceed", "No, reject", "Always allow: rm old.txt"], Some(3)));
        assert_eq!((q.pick(4), q.no().map(|c| c.n), q.plain()), (vec![text("4")], Some(4), true));
        assert_eq!((q.say("why"), q.leave()), (None, text("\x03")));
    }

    #[test]
    fn grok_asks_with_boxes_and_takes_own_words() {
        let at = |a: &str, b: &str| read(70, &format!("  ┃  Thinking about it\n\n  ┃\n  ┃  Which fruits shall go into the\n  ┃  basket?\n  ┃\n  ┃  1 {a} Apple  A red one\n  ┃  2 {b} Pear\n  ┃  z {a} Type your answer here\n  ┃\n  ┃  [1/2] ↑/↓ navigate · ←/→ question        Enter:next\n  ┃\n\n  Tab:next answer  │  Shift+x:dismiss"));
        let q = at("[ ]", "[x]");
        assert_eq!((q.ask.as_str(), q.about.len(), words(&q)), ("Which fruits shall go into the basket?", 0, vec!["Apple", "Pear", "Type your answer here"]));
        assert_eq!((q.list[0].note.as_str(), q.list[0].ticked, q.list[1].ticked, q.marked), ("A red one", Some(false), Some(true), None));
        assert_eq!((q.pick(2), q.on(), q.leave()), (vec![text("2")], vec![Named("enter")], text("X")));
        assert_eq!(q.say("a plum").unwrap(), [text("z"), text("a plum"), Named("enter")]);
        let q = at("(○)", "(●)");
        assert_eq!((q.many(), q.marked, q.own().map(|c| c.n)), (false, Some(2), Some(3)));
    }

    #[test]
    fn a_long_file_stays_in_the_terminal() {
        let file: String = (0..30).map(|i| format!("  line {i}\n")).collect();
        let q = read(60, &format!("{RULE}\n{file}\nMake this change?\n❯ 1. Yes\n  2. No\n\nEsc to cancel"));
        assert_eq!((q.about.len(), q.top), (0, Some(32)));
    }

    #[test]
    fn a_letter_is_enough_and_a_list_in_a_text_is_no_question() {
        let q = read(60, "Overwrite the file? [y/N] ");
        assert_eq!((q.ask.as_str(), q.pick(1), q.pick(2)), ("Overwrite the file?", vec![text("y")], vec![text("n")]));
        assert!(!read(60, "Shall I do this?\n1. Build it\n2. Test it\n\nThat is my plan.").clear());
    }

    #[test]
    fn messages_that_wait() {
        let grey = "\x1b[38;2;168;168;168m";
        let s = screen(60, &format!("❯ the first one\n\n{grey}❯ then the tests\n\n{grey}❯ and a page\n{grey}  about it\n{grey}  ⎿  Queued · ctrl+x ctrl+s to send now\x1b[0m\n\n✻ Working…"));
        assert_eq!(queue(&s), Some(Queue { waits: vec!["then the tests".into(), "and a page about it".into()], now: "\x18\x13".into() }));
        assert_eq!(queue(&screen(60, "❯ hello\n\n● Queued work to send now")), None);
    }
}
