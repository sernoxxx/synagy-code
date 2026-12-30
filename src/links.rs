//! What a click in a terminal opens: web addresses and files, those that an agent has put behind its words and those that
//! only stand there. What is found here looks like a link, and nothing else does.

use crate::app::App;
use crate::config::home;
use crate::gfx::fade;
use crate::icons;
use crate::lang::T;
use crate::os;
use crate::session::Session;
use crate::spring::Rect;
use crate::term::{Cell, Screen, TAIL};
use crate::theme::{self, ground};
use std::path::PathBuf;

/// Where it leads, and the cells it stands in: row, first column, and the one behind its last.
#[derive(Clone, PartialEq, Debug)]
pub struct Link {
    pub to: String,
    /// The address itself stands there, not other words.
    pub open: bool,
    pub parts: Vec<(usize, usize, usize)>,
}

impl Link {
    pub fn has(&self, row: usize, col: usize) -> bool {
        self.parts.iter().any(|p| p.0 == row && (p.1..p.2).contains(&col))
    }
}

/// So close to the right edge a word that is too long for its line is broken. Agents leave some room there.
const EDGE: usize = 4;

/// Only what a browser or a viewer opens. Anything else could start a program.
fn opens(to: &str) -> bool {
    web(to) || to.strip_prefix("file://").is_some_and(|p| p.len() > 1)
}
fn web(to: &str) -> bool {
    ["https://", "http://"].iter().any(|s| to.strip_prefix(s).is_some_and(|r| r.starts_with(|c: char| c.is_alphanumeric() || c == '[')))
}

fn length(row: &[Cell]) -> usize {
    row.iter().rposition(|c| c.c != ' ').map_or(0, |i| i + 1)
}
fn indent(row: &[Cell]) -> usize {
    row.iter().take_while(|c| c.c == ' ').count()
}
/// What can stand in an address.
fn fits(c: &Cell) -> bool {
    !c.c.is_whitespace() && !c.c.is_control() && !"\"'<>`│┃|\\^{}“”‘’«»".contains(c.c)
}

/// All links of a screen above the row `end`.
pub fn find(s: &Screen, end: usize) -> Vec<Link> {
    let end = end.min(s.rows);
    let mut out = named(s, end);
    let known = out.len();
    for r in 0..end {
        let row = s.row(r);
        let mut at = 0;
        while let Some(a) = begins(row, at) {
            if out[..known].iter().any(|l| l.has(r, a)) || out[known..].iter().any(|l| l.has(r, a)) {
                at = a + 4;
                continue;
            }
            let l = plain(s, r, a, end);
            at = l.as_ref().and_then(|l| l.parts.first()).map_or(a + 4, |p| p.2.max(a + 4));
            out.extend(l);
        }
    }
    out
}

/// Those that the agent has put behind its words.
fn named(s: &Screen, end: usize) -> Vec<Link> {
    let mut out: Vec<Link> = vec![];
    // The link that ended with the text of the row above.
    let mut open: Option<(u16, usize)> = None;
    for r in 0..end {
        let row = s.row(r);
        let (from, len) = (indent(row), length(row));
        let above = open.take();
        let mut c = 0;
        while c < row.len() {
            let (a, link) = (c, row[c].link);
            while c < row.len() && row[c].link == link {
                c += 1;
            }
            // Blanks around the words are not a part of them.
            let a = (a..c).find(|i| row[*i].c != ' ').unwrap_or(c);
            let b = (a..c).rev().find(|i| row[*i].c != ' ' || row[*i].at & TAIL != 0).map_or(a, |i| i + 1);
            if link == 0 || a >= b {
                continue;
            }
            let Some(to) = s.links.get(link as usize - 1).filter(|l| opens(l)) else { continue };
            let i = match above.filter(|o| o.0 == link && a == from) {
                Some((_, i)) => {
                    out[i].parts.push((r, a, b));
                    i
                }
                None => {
                    out.push(Link { to: to.clone(), open: false, parts: vec![(r, a, b)] });
                    out.len() - 1
                }
            };
            if b >= len {
                open = Some((link, i));
            }
        }
    }
    out
}

/// Where the next address begins in a row.
fn begins(row: &[Cell], from: usize) -> Option<usize> {
    let is = |i: usize, t: &str| t.chars().enumerate().all(|(k, c)| row.get(i + k).is_some_and(|q| q.c == c));
    (from..row.len()).find(|&i| row[i].c == 'h' && (i == 0 || !row[i - 1].c.is_alphanumeric()) && (is(i, "https://") || is(i, "http://")))
}

/// The address that begins there. A long one goes on in the rows below.
fn plain(s: &Screen, r: usize, a: usize, end: usize) -> Option<Link> {
    let run = |r: usize, from: usize| s.row(r)[from..].iter().position(|c| !fits(c)).map_or(s.cols, |i| from + i);
    let text = |r: usize, a: usize, b: usize| s.row(r)[a..b].iter().filter(|c| c.at & TAIL == 0).map(|c| c.c).collect::<String>();
    let mut parts = vec![(r, a, run(r, a))];
    let mut to = text(r, a, parts[0].2);
    while let Some(&(r, _, b)) = parts.last() {
        if b < length(s.row(r)) || b + EDGE < s.cols || r + 1 >= end {
            break;
        }
        let next = s.row(r + 1);
        let (from, c) = (indent(next), run(r + 1, indent(next).min(s.cols - 1)));
        if from >= c || from > a || begins(next, from) == Some(from) {
            break;
        }
        // Only a line without any room left was surely broken inside a word. Otherwise the next one could be a new word.
        let more = text(r + 1, from, c);
        let whole = more.trim_end_matches(['.', ',', ':', ';', '!', '?', ')']);
        let goes_on = to.ends_with(['/', '-', '_', '=', '&', '?', '%', '#', '.', '+']) || whole.contains(['/', '=', '&', '%', '_', '#', '?', '.']) || whole.contains(|c: char| c.is_ascii_digit()) || whole.contains('-');
        if b < s.cols && !goes_on {
            break;
        }
        to += &more;
        parts.push((r + 1, from, c));
    }
    // The end of a sentence, and a bracket that was opened before the address, belong to the text around it.
    loop {
        let Some(c) = to.chars().last() else { return None };
        let count = |k: char| to.matches(k).count();
        let around = ".,:;!?*…".contains(c) || c == ')' && count(')') > count('(') || c == ']' && count(']') > count('[');
        if !around {
            break;
        }
        // Without its end it would lead elsewhere.
        if c == '…' {
            return None;
        }
        to.pop();
        let last = parts.last_mut()?;
        last.2 -= 1;
        if last.1 >= last.2 {
            parts.pop();
        }
    }
    opens(&to).then_some(Link { to, open: true, parts })
}

/// The file that a link leads to: "file:///home/me/a%20b.md", with a host or without, and maybe with a line behind it.
fn file(to: &str) -> Option<PathBuf> {
    let p = to.strip_prefix("file://")?;
    let p = &p[p.find('/')?..];
    let p = p.split(['#', '?']).next()?;
    let mut b = vec![];
    let mut it = p.bytes();
    while let Some(c) = it.next() {
        let hex = |c: Option<u8>| c.and_then(|c| (c as char).to_digit(16));
        match c {
            b'%' => b.push((hex(it.next())? * 16 + hex(it.next())?) as u8),
            c => b.push(c),
        }
    }
    let p = String::from_utf8(b).ok()?;
    // Windows writes "/C:/Users".
    let p = if cfg!(windows) { p.trim_start_matches('/').replace('/', "\\") } else { p };
    let there = |p: &str| Some(PathBuf::from(p)).filter(|p| p.exists());
    there(&p).or_else(|| p.rsplit_once(':').filter(|l| l.1.parse::<u32>().is_ok()).and_then(|l| there(l.0)))
}

/// Files that are only read when they are opened. Of others their folder is shown, since a script would run.
fn harmless(p: &std::path::Path) -> bool {
    let end = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    p.is_dir() || ["png", "jpg", "jpeg", "webp", "gif", "pdf", "txt", "md", "log", "csv", "json", "toml", "yaml", "yml", "html", "htm", "css", "mp3", "wav", "ogg", "mp4", "mov", "webm", "mkv"].contains(&end.as_str())
}

/// An address as short as people say it.
fn short(to: &str) -> String {
    let t = ["https://", "http://", "file://"].iter().find_map(|s| to.strip_prefix(s)).unwrap_or(to);
    let t = t.strip_prefix("www.").unwrap_or(t).trim_end_matches('/');
    match t.strip_prefix(&*home().to_string_lossy()) {
        Some(r) if to.starts_with("file") => format!("~{r}"),
        _ => t.into(),
    }
}

impl App {
    /// The link under the mouse, if a click would open it.
    pub fn link_at(&self, id: &str, at: (i32, i32)) -> Option<Link> {
        let (r, c) = (usize::try_from(at.0).ok()?, usize::try_from(at.1).ok()?);
        let s = self.session(id)?;
        find(s.shown(), s.end.max(1)).into_iter().find(|l| l.has(r, c))
    }

    /// Opens what was clicked, and says so: the browser may be on another screen.
    pub fn follow_link(&mut self, id: &str, at: (i32, i32)) {
        let Some(l) = self.link_at(id, at) else { return };
        if web(&l.to) {
            os::browse(&l.to);
            let host = short(&l.to).split(['/', '?', '#']).next().unwrap_or("").to_string();
            self.note = Some((self.lang.t(T::link_opened).replace("{}", &host), self.now + 2.0));
            return;
        }
        let Some(p) = file(&l.to) else { return self.say(T::link_gone, 4.0) };
        let show = if harmless(&p) { p.clone() } else { p.parent().map_or(p.clone(), |d| d.into()) };
        os::browse(&show.to_string_lossy());
        let name = show.file_name().map_or_else(|| show.to_string_lossy(), |n| n.to_string_lossy()).to_string();
        self.note = Some((self.lang.t(T::link_opened).replace("{}", &name), self.now + 2.0));
    }

    /// Notes which link the mouse is on.
    pub fn find_over(&mut self, id: Option<String>) {
        let (x, y) = self.mouse;
        let now = id.and_then(|id| self.cell_under(&id, x, y).and_then(|at| self.link_at(&id, at)).map(|l| (id, l)));
        if now != self.over {
            self.over = now;
            self.awake = true;
        }
        let hides = self.over.as_ref().is_some_and(|o| !o.1.open);
        self.over_o.t = hides as u8 as f32;
        if hides {
            self.told_over.clone_from(&self.over);
        }
    }

    /// Says where the link under the mouse leads, right below it, if its words do not.
    pub fn paint_over(&mut self) {
        let o = self.over_o.x.clamp(0.0, 1.0);
        let Some((id, l)) = self.told_over.clone().filter(|_| o > 0.01) else { return };
        let (_, cw, ch, _) = self.cell(false);
        let (cw, ch) = (cw / self.scale, ch / self.scale);
        let Some(at) = self.session(&id).and_then(|s| self.link_rect(s, &l, cw, ch)) else { return };
        let t = short(&l.to);
        let t = self.t.fit(&self.b, &t, (self.w * 0.6).min(560.0), 14.0, 500);
        let w = self.t.width(&self.b, &t, 14.0, 500) + 48.0;
        let below = at.bottom() + 8.0;
        let y = if below + 34.0 > self.h - 8.0 { at.y - ch - 20.0 } else { below };
        let r = Rect::new(at.x.min(self.w - w - 12.0).max(12.0), y + 4.0 * (1.0 - o), w, 34.0);
        self.b.free(self.w, self.h);
        self.b.alpha = o;
        self.b.halo(r, 17.0, 14.0, theme::shade(0.6), -1.0, 0.0);
        self.body(r, 17.0, 0.55, ground(0x16181f, 0.98), 0.14);
        self.icon(r.x + 18.0, r.cy(), icons::LINK, 13.0, 2.0, theme::link());
        self.txt(r.x + 32.0, r.cy(), &t, 14.0, 500, crate::view::t1());
        self.b.alpha = 1.0;
    }

    /// The last row of a link in the window.
    fn link_rect(&self, s: &Session, l: &Link, cw: f32, ch: f32) -> Option<Rect> {
        let (row, a, b) = *l.parts.last()?;
        let r = s.r.now();
        Some(Rect::new(r.x + self.pad(&r) + a as f32 * cw, self.text_top(s, ch) + row as f32 * ch, (b - a) as f32 * cw, ch))
    }

    /// The light behind a link that the mouse is on, below its letters. The place is in real pixels, like that of a cell.
    pub fn link_light(&mut self, l: &Link, x0: f32, y0: f32, cw: f32, ch: f32) {
        let k = self.scale;
        for &(r, a, b) in &l.parts {
            let q = Rect::new((x0 + (a as f32 - 0.3) * cw) / k, (y0 + r as f32 * ch) / k, ((b - a) as f32 + 0.6) * cw / k, ch / k);
            self.b.boxed(q, 5.0, fade(theme::link(), 0.2));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(cols: usize, text: &str) -> Vec<(String, Vec<(usize, usize, usize)>)> {
        let mut s = Screen::new(cols, 0);
        s.feed(text.as_bytes(), true);
        find(&s, s.rows).into_iter().map(|l| (l.to, l.parts)).collect()
    }
    fn to(cols: usize, text: &str) -> Vec<String> {
        links(cols, text).into_iter().map(|l| l.0).collect()
    }

    #[test]
    fn finds_addresses_without_the_text_around_them() {
        assert_eq!(links(60, "See https://a.dev/x. Or not"), [("https://a.dev/x".into(), vec![(0, 4, 19)])]);
        assert_eq!(to(80, "(https://a.dev/x_(y)), [b](http://localhost:3000), **https://c.dev/**"), ["https://a.dev/x_(y)", "http://localhost:3000", "https://c.dev/"]);
        assert_eq!(to(80, "https://a.dev/?q=1&b=2#c \"https://b.dev\""), ["https://a.dev/?q=1&b=2#c", "https://b.dev"]);
        // Half an address leads elsewhere, and these are none.
        assert!(to(80, "https://a.dev/long… https:// xhttps://a.dev ftp://a.dev javascript:alert(1)").is_empty());
    }

    #[test]
    fn a_long_address_goes_on_in_the_next_row() {
        assert_eq!(links(20, "https://a.dev/abcdefghijk/lm end"), [("https://a.dev/abcdefghijk/lm".into(), vec![(0, 0, 20)])].map(|l: (String, Vec<_>)| (l.0[..20].to_string(), l.1)));
        let row = |a: &str, b: &str| links(20, &format!("{a}\n{b}"));
        assert_eq!(row("https://a.dev/abcdef", "ghijk end"), [("https://a.dev/abcdefghijk".into(), vec![(0, 0, 20), (1, 0, 5)])]);
        // An agent breaks it a little earlier, below where it began.
        assert_eq!(row("  https://a.dev/ab", "  cd/ef.html."), [("https://a.dev/abcd/ef.html".into(), vec![(0, 2, 18), (1, 2, 12)])]);
        // A new word is none of it, and neither is the next address.
        assert_eq!(row("  https://a.dev/ab", "  and then"), [("https://a.dev/ab".into(), vec![(0, 2, 18)])]);
        assert_eq!(to(20, "https://a.dev/abcdef\nhttps://b.dev"), ["https://a.dev/abcdef", "https://b.dev"]);
        assert_eq!(row("https://a.dev/abc", ""), [("https://a.dev/abc".into(), vec![(0, 0, 17)])]);
    }

    #[test]
    fn finds_what_is_behind_words() {
        let named = |to: &str, t: &str| format!("\x1b]8;;{to}\x1b\\{t}\x1b]8;;\x1b\\");
        assert_eq!(links(40, &format!("Read {} now", named("https://a.dev", "the guide"))), [("https://a.dev".into(), vec![(0, 5, 14)])]);
        // Folded words are one link, and the same one elsewhere is another.
        let t = format!("Read {}\n  {}\n{}", named("https://a.dev", "the long"), named("https://a.dev", "guide"), named("https://a.dev", "again"));
        assert_eq!(links(13, &t), [("https://a.dev".into(), vec![(0, 5, 13), (1, 2, 7), (2, 0, 5)])]);
        assert_eq!(links(40, &format!("{} and {}", named("https://a.dev", "one"), named("https://a.dev", "two"))).len(), 2);
        // An address as the words is found once, and what could start a program is no link.
        assert_eq!(to(60, &named("https://b.dev", "https://a.dev")), ["https://b.dev"]);
        assert!(to(60, &format!("{} {}", named("vscode://x", "a"), named("javascript:x", "b"))).is_empty());
    }

    #[test]
    fn finds_the_file_behind_a_link() {
        let d = std::env::temp_dir().join(format!("scode links {}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.md");
        std::fs::write(&p, "").unwrap();
        let url = |p: &std::path::Path| format!("file://{}{}", if cfg!(windows) { "/" } else { "" }, p.to_string_lossy().replace('\\', "/").replace(' ', "%20"));
        assert_eq!(file(&url(&p)), Some(p.clone()));
        assert_eq!(file(&(url(&p) + ":12")), Some(p.clone()));
        assert_eq!(file(&(url(&p) + "#L12")), Some(p.clone()));
        assert_eq!(file(&url(&d.join("none.md"))), None);
        assert!(harmless(&p) && harmless(&d) && !harmless(&d.join("run.sh")) && !harmless(&d.join("setup.exe")));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn says_an_address_as_short_as_people_do() {
        assert_eq!([short("https://www.a.dev/"), short("http://localhost:3000/x")], ["a.dev", "localhost:3000/x"]);
    }
}
