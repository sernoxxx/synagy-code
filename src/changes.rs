//! What is new: after an update, the lines of the changelog that the version before did not have.

use crate::app::{Act, App, Card, G};
use crate::config;
use crate::gfx::mix;
use crate::icons;
use crate::lang::{Lang, T};
use crate::spring::Rect;
use crate::text::leftward;
use crate::theme::{self, ground, on_accent, veil};
use crate::update;
use crate::view::{blue, t1, t2, t3};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::LazyLock;

/// What was published, and on top of it what comes with the next version.
static ALL: LazyLock<String> = LazyLock::new(|| {
    let new: String = read(NEW).iter().filter_map(|c| c.get("en")).map(|l| format!("- {l}\n")).collect();
    let all = include_str!("../CHANGELOG.md");
    match all.find("\n## ") {
        Some(at) if !new.is_empty() => format!("{}\n{NEXT}\n\n{new}{}", &all[..at], &all[at..]),
        _ => all.into(),
    }
});
/// The files of `changes/`, which `build.rs` puts together. They go into the two others when a version comes out.
const NEW: &str = include_str!(concat!(env!("OUT_DIR"), "/changes.toml"));
/// Its lines in the other languages, each below the English one.
const OTHERS: &str = include_str!("../assets/changes.toml");
/// What was changed since the last big version. The small ones between share it.
const NEXT: &str = "## Unreleased";

/// One change: what it is about, and the rest that is said about it.
#[derive(Clone, PartialEq, Debug)]
pub struct Change {
    pub what: String,
    pub more: String,
}

/// The changelog as it was when somebody last saw this window.
fn file() -> PathBuf {
    config::state().join("changes.md")
}

/// The lines that the version that ran here before did not have, and none where none ever did. Has to be asked before
/// the window writes anything itself.
pub fn unseen(updated: bool) -> Vec<&'static str> {
    let new = match std::fs::read_to_string(file()) {
        Ok(old) => since(&ALL, &old),
        // Up to 0.5.2 no version kept it.
        Err(_) if updated || used() => newest(&ALL),
        Err(_) => vec![],
    };
    if new.is_empty() {
        keep();
    }
    new
}

/// Whether Synagy Code ran on this computer before. Its sessions, and where they stand, are kept in such files.
fn used() -> bool {
    std::fs::read_dir(config::state()).is_ok_and(|d| d.flatten().any(|f| f.path().extension().is_some_and(|e| e == "json")))
}

/// From now on, all of this was seen.
pub fn keep() {
    let old = std::fs::read_to_string(file()).unwrap_or_default();
    let new = joined(&ALL, &old);
    if new != old {
        config::write(&file(), &new);
    }
}
/// Lines that only the other version has stay, for those who go back and forth between two of them.
fn joined(all: &str, old: &str) -> String {
    let others = old.lines().filter(|l| l.starts_with("- ") && !all.lines().any(|a| a == *l));
    all.lines().chain(others).map(|l| format!("{l}\n")).collect()
}

fn since<'a>(all: &'a str, old: &str) -> Vec<&'a str> {
    let had = |l: &str| old.lines().any(|o| o == l);
    all.lines().take_while(|l| !l.starts_with("## ") || *l == NEXT || !had(l)).filter(|l| !had(l)).filter_map(|l| l.strip_prefix("- ")).collect()
}

/// The changes of the newest version that has any.
fn newest(all: &str) -> Vec<&str> {
    all.split("\n## ").skip(1).map(|s| s.lines().filter_map(|l| l.strip_prefix("- ")).collect::<Vec<_>>()).find(|v| !v.is_empty()).unwrap_or_default()
}

/// Every line that was translated, by the code of the language. The English one is "en".
fn translated() -> Vec<HashMap<String, String>> {
    [read(NEW), read(OTHERS)].concat()
}
fn read(changes: &str) -> Vec<HashMap<String, String>> {
    toml::from_str::<HashMap<String, Vec<HashMap<String, String>>>>(changes).unwrap_or_default().remove("change").unwrap_or_default()
}
/// The changes in this language. What nobody has translated yet, or was worded anew since, stays English.
fn told_in(l: Lang, lines: &[&str]) -> Vec<Change> {
    let all = translated();
    let own = |line: &str| all.iter().find(|c| c.get("en").is_some_and(|e| e == line))?.get(l.code());
    lines.iter().map(|line| change(own(line).map_or(*line, |t| t))).collect()
}

/// Reads "What it is about. And more, with `code` and [links](https://...)."
fn change(line: &str) -> Change {
    let mut t = line.replace('`', "");
    while let Some((a, b)) = t.find("](").and_then(|m| Some((t[..m].rfind('[')?, m + t[m..].find(')')?))) {
        let words = t[a + 1..].split("](").next().unwrap_or("").to_string();
        t.replace_range(a..=b, &words);
    }
    let ends = |(i, c): &(usize, char)| match c {
        // Thai has no full stop, so there a new line begins after the first sentence.
        '。' | '।' | '\n' => true,
        // Not the one of "e.g. this". A sentence may begin with the name of a command, so a small letter says nothing.
        '.' => t[i + 1..].strip_prefix(' ').is_some_and(|r| r.starts_with(char::is_uppercase) || !t[..*i].rsplit(' ').next().unwrap_or("").contains('.')),
        _ => false,
    };
    let (what, more) = t.char_indices().find(ends).map_or((t.as_str(), ""), |(i, c)| (&t[..i], &t[i + c.len_utf8()..]));
    Change { what: what.trim().trim_end_matches('.').into(), more: more.trim().into() }
}

impl App {
    /// Says what is new, once the sessions are there.
    pub fn tell(&mut self) {
        let new = std::mem::take(&mut self.untold);
        if new.is_empty() {
            return;
        }
        self.changes = told_in(self.lang, &new);
        self.open(Card::Changes);
        keep();
    }

    /// The same again, from the settings.
    pub fn changes_do(&mut self) {
        if self.card == Some(Card::Changes) {
            self.card = None;
        } else {
            self.changes = told_in(self.lang, &newest(&ALL));
            self.open(Card::Changes);
        }
    }

    pub fn paint_changes(&mut self) {
        let (head, foot) = (72.0, 74.0);
        let w = (self.w - 2.0 * G).min(540.0);
        let inner = w - 80.0;
        let changes = std::mem::take(&mut self.changes);
        let texts: Vec<_> = changes.iter().map(|c| (self.t.wrap(&self.b, &c.what, inner, 15.0, 600), self.t.wrap(&self.b, &c.more, inner, 14.0, 420))).collect();
        self.changes = changes;
        let height = |t: &(Vec<String>, Vec<String>)| 21.0 * t.0.len() as f32 + if t.1.is_empty() { 0.0 } else { 3.0 + 20.0 * t.1.len() as f32 } + 18.0;
        let all: f32 = texts.iter().map(height).sum();
        let h = (head + all + foot).min(self.h - 2.0 * G).min(600.0);
        let r = Rect::new(((self.w - w) / 2.0).round(), ((self.h - h) / 2.0).round(), w, h);
        self.card_r = r;

        let o = self.card_o.x;
        self.b.free(self.w, self.h);
        self.b.alpha = o.clamp(0.0, 1.0);
        // It opens out of its middle, like the settings.
        let body = r.inset((1.0 - o) * 22.0 * self.cfg.motion.strength.min(1.5));
        self.b.halo(body, 24.0, 44.0, theme::shade(0.85), -1.0, 0.0);
        self.body(body, 24.0, 0.36, ground(0x0f1016, 1.0), 0.11);
        self.b.lit(body, 24.0, body.w / 2.0, body.w * 0.5, 8.0, 1.0, theme::glow(0x78b0ff, 0.6 * self.cfg.glow), theme::glow(0x78b0ff, 0.3 * self.cfg.glow), 0.5, 0.8);
        self.hot(r, Act::Nothing);

        let t = self.lang.t(T::whats_new).replace("{}", update::MINE);
        let t = self.t.fit(&self.b, &t, w - 90.0, 19.0, 650);
        let x = if leftward(&t) { r.right() - 64.0 - self.t.width(&self.b, &t, 19.0, 650) } else { r.x + 28.0 };
        self.txt(x, r.y + 38.0, &t, 19.0, 650, t1());
        self.round(r.right() - 34.0, r.y + 38.0, 40.0, icons::X, 17.0, Act::Changes);

        let view = Rect::new(r.x, r.y + head - 8.0, w, h - head - foot + 16.0);
        let more = (all + 8.0 - view.h).max(0.0);
        let scroll = self.scrolled(more);
        let soft = |on: bool| if on { 22.0 } else { 0.0 };
        let edge = [view.y, view.y + soft(scroll > 0.5), view.bottom() - soft(scroll < more - 0.5), view.bottom()];
        let mut y = view.y + 8.0 - scroll;
        for t in &texts {
            let high = height(t);
            if y + high > view.y && y < view.bottom() {
                self.b.clip = view;
                self.b.soft = edge;
                let back = t.0.iter().any(|l| leftward(l));
                self.b.boxed(Rect::new(if back { r.right() - 35.0 } else { r.x + 29.0 }, y + 8.0, 6.0, 6.0), 3.0, t2());
                let mut cy = y + 11.0;
                let lines = t.0.iter().map(|l| (l, 15.0, 600, 21.0)).chain(t.1.iter().map(|l| (l, 14.0, 420, 20.0)));
                for (i, (l, size, weight, step)) in lines.enumerate() {
                    if i == t.0.len() {
                        cy += 3.0;
                    }
                    let ink = if i < t.0.len() { t1() } else { t2() };
                    if back {
                        // The mark keeps a line that begins with a command running to the left like the others.
                        let l = if leftward(l) { format!("\u{200f}{l}") } else { l.clone() };
                        let x = r.right() - 50.0 - self.t.width(&self.b, &l, size, weight);
                        self.txt(x, cy, &l, size, weight, ink);
                    } else {
                        self.txt(r.x + 50.0, cy, l, size, weight, ink);
                    }
                    cy += step;
                }
            }
            y += high;
        }
        self.b.free(self.w, self.h);

        let cy = r.bottom() - 37.0;
        let t = self.lang.t(T::got_it);
        let bw = self.t.width(&self.b, t, 15.0, 600) + 40.0;
        let q = Rect::new(r.right() - 24.0 - bw, cy - 19.0, bw, 38.0);
        // The same as the cross, but each lights up by itself.
        let k = self.warm(&Act::Told);
        self.b.boxed(q, 19.0, mix(blue(), theme::glow(0x3d86ff, 1.0), k));
        self.mid(q.cx(), cy, t, 15.0, 600, on_accent());
        self.hot(q, Act::Told);
        let t = self.lang.t(T::all_versions);
        let bw = self.t.width(&self.b, t, 14.0, 420) + 28.0;
        let q = Rect::new(r.x + 14.0, cy - 19.0, bw, 38.0);
        if q.right() < r.right() - 24.0 - 80.0 {
            let k = self.warm(&Act::Versions);
            self.b.boxed(q, 19.0, veil(0.08 * k));
            self.txt(q.x + 14.0, cy, t, 14.0, 420, mix(t3(), t1(), k));
            self.hot(q, Act::Versions);
        }
        self.b.free(self.w, self.h);
        self.b.alpha = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "# Changelog\n\n## 0.5.2\n\n- An old one.\n";

    #[test]
    fn tells_only_what_the_version_before_did_not_have() {
        let new = "# Changelog\n\n## 0.6.0\n\n- Third.\n- Second.\n\n## 0.5.3\n\nA word.\n\n- First.\n\n## 0.5.2\n\n- An old one, said better.\n";
        assert_eq!(since(new, OLD), ["Third.", "Second.", "First."]);
        assert!(since(new, new).is_empty());
        // The small versions have their changes in one part, which gets a name later.
        let small = "# Changelog\n\n## Unreleased\n\n- First.\n\n## 0.5.2\n\n- An old one.\n";
        let next = "# Changelog\n\n## Unreleased\n\n- Second.\n- First.\n\n## 0.5.2\n\n- An old one.\n";
        assert_eq!(since(small, OLD), ["First."]);
        assert_eq!(since(next, small), ["Second."]);
        assert!(since(&next.replace("Unreleased", "0.6.0"), next).is_empty());
        // Back to a version that was seen, and forth again.
        assert!(since(next, &joined(small, next)).is_empty());
        assert_eq!(joined(next, next), next);
    }

    #[test]
    fn the_newest_version_with_changes() {
        assert_eq!(newest("# Changelog\n\n## Unreleased\n\n## 0.5.2\n\n- One.\n- Two.\n\n## 0.5.0\n\n- Three.\n"), ["One.", "Two."]);
        // The real one can be read, in every language.
        for c in Lang::all().flat_map(|l| told_in(l, &newest(&ALL))) {
            assert!(!c.what.is_empty() && !c.what.contains(['`', '[']) && !c.more.contains("]("), "{c:?}");
        }
        assert!(!newest(&ALL).is_empty());
    }

    #[test]
    fn splits_a_change_into_its_first_sentence_and_the_rest() {
        let is = |l: &str, what: &str, more: &str| assert_eq!(change(l), Change { what: what.into(), more: more.into() });
        is("`scode update` gets 0.5.2. Which one you have stands in the [settings](docs/settings.md).", "scode update gets 0.5.2", "Which one you have stands in the settings.");
        is("Only this, e.g. here.", "Only this, e.g. here", "");
        is("Agents talk. `who` lists them.", "Agents talk", "who lists them.");
        is("新しい音。静かです。", "新しい音", "静かです。");
        is("नई आवाज़ें। वे शांत हैं।", "नई आवाज़ें", "वे शांत हैं।");
        is("เสียงใหม่\nเบาลง", "เสียงใหม่", "เบาลง");
    }

    #[test]
    fn every_translated_change_fits() {
        assert!(!read(OTHERS).is_empty(), "assets/changes.toml cannot be read");
        for c in translated() {
            let en = c.get("en").expect("each change needs its English line, as in CHANGELOG.md");
            for (l, t) in &c {
                assert!(Lang::all().any(|k| k.code() == l), "{l} is no language: {en}");
                // Commands, and what else has to be typed, are the same everywhere.
                let code = |t: &str| { let mut v: Vec<String> = t.split('`').skip(1).step_by(2).map(String::from).collect(); v.sort(); v };
                assert!(!t.trim().is_empty() && code(t) == code(en) && change(t).more.is_empty() == change(en).more.is_empty(), "{l}: {t}");
            }
        }
    }

    /// `scripts/publish.py` reads these files too, only simpler: a line that begins with `en = "`.
    #[test]
    fn every_file_of_changes_can_be_read() {
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/changes")).unwrap().flatten().filter(|f| f.file_name() != "README.md") {
            let (name, text) = (f.path(), std::fs::read_to_string(f.path()).unwrap());
            assert!(name.extension().is_some_and(|e| e == "toml"), "{name:?} has to end with .toml");
            let all: HashMap<String, Vec<HashMap<String, String>>> = toml::from_str(&text).unwrap_or_else(|e| panic!("{name:?}: {e}"));
            assert!(all.len() == 1 && all.contains_key("change"), "{name:?}: each change begins with [[change]]");
            let lines: Vec<String> = text.lines().filter_map(|l| serde_json::from_str(l.strip_prefix("en = ")?).ok()).collect();
            let en: Vec<_> = all["change"].iter().map(|c| c.get("en").unwrap_or_else(|| panic!("{name:?}: a change has no English line"))).collect();
            assert!(en.iter().copied().eq(&lines) && en.iter().all(|l| !l.contains('\n') && !l.starts_with(['-', ' '])), "{name:?}: write it as one line: en = \"What is new.\"");
        }
    }

    /// Before a release: cargo test every_word -- --ignored
    #[test]
    #[ignore]
    fn every_word_of_the_newest_changes_is_translated() {
        let all = translated();
        let has = |line: &str, l: Lang| all.iter().any(|c| c.get("en").is_some_and(|e| e == line) && c.contains_key(l.code()));
        let gaps: Vec<String> = newest(&ALL).iter().flat_map(|t| Lang::all().skip(1).filter(|l| !has(t, *l)).map(move |l| format!("{} {t}", l.code()))).collect();
        assert!(gaps.is_empty(), "{gaps:#?}");
    }
}
