//! What is being said already shows in the text field, in gray and at the caret, where it is going to stand. It is only
//! painted there: the message itself gets it once it is written down for good. And what happens when the button for
//! sending is pressed before that.

use crate::app::{Act, App};
use crate::edit::Edit;
use crate::session::Session;
use crate::voice::Voice;
use std::path::PathBuf;

/// The time between two words that show, in seconds.
const STEP: f64 = 0.03;

/// The message as the text field shows it, and which part of it is only being said: where that begins and how long it is.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Speech {
    pub text: String,
    pub at: usize,
    pub len: usize,
}
impl Speech {
    fn new(text: &str, at: usize, said: &str) -> Self {
        Self { text: [&text[..at], said, &text[at..]].concat(), at, len: said.len() }
    }
    /// From a place in the message to the one in the field. The caret stands behind what is being said.
    pub fn caret(&self, i: usize) -> usize {
        if i >= self.at { i + self.len } else { i }
    }
    /// The same for the end of what is marked.
    pub fn end(&self, i: usize) -> usize {
        if i > self.at { i + self.len } else { i }
    }
    /// And back.
    pub fn back(&self, i: usize) -> usize {
        if i <= self.at { i } else { i.saturating_sub(self.len).max(self.at) }
    }
    /// A line in up to three pieces, and whether each of them is only being said.
    pub fn pieces(&self, a: usize, b: usize) -> impl Iterator<Item = (usize, usize, bool)> {
        let (p, q) = (self.at.clamp(a, b), (self.at + self.len).clamp(a, b));
        [(a, p, false), (p, q, true), (q, b, false)].into_iter().filter(|l| l.0 < l.1)
    }
}

/// Words that come in between two others, with the spaces they need.
pub fn between(before: Option<char>, words: &str, after: Option<char>) -> String {
    let front = if before.is_some_and(|c| !c.is_whitespace()) { " " } else { "" };
    let back = if after.is_some_and(char::is_alphanumeric) { " " } else { "" };
    format!("{front}{words}{back}")
}

/// Where the words of a text end. Some languages have no spaces between them, so there it is every sign.
fn ends(t: &str) -> Vec<usize> {
    let alone = |c: char| matches!(c, '\u{0e00}'..='\u{0eff}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}');
    let mut rest = t.char_indices().peekable();
    let mut v = vec![];
    while let Some((i, c)) = rest.next() {
        if !c.is_whitespace() && rest.peek().is_none_or(|n| n.1.is_whitespace() || alone(c)) {
            v.push(i + c.len_utf8());
        }
    }
    v
}

/// A message that goes out as soon as it is written down: for which session, and what is sent along.
pub struct Post {
    pub id: String,
    /// The message as it stood there, with its caret.
    pub was: Edit,
    pub hold: Vec<PathBuf>,
    /// It describes a picture and is not for the agent.
    pub making: bool,
    /// The agent was asking something already, so this is the answer.
    pub asked: bool,
}

impl App {
    /// Whether something is being said or written down right now that lands in this text field.
    pub fn talking(&self) -> bool {
        matches!(self.voice, Voice::Listening(_) | Voice::Writing(_)) && self.post.as_ref().is_none_or(|p| self.focus.as_ref() == Some(&p.id))
    }
    /// Whether the message in the text field leaves by itself in a moment.
    pub fn posting(&self) -> bool {
        self.post.as_ref().is_some_and(|p| self.focus.as_ref() == Some(&p.id))
    }

    /// The message with what is being said in it.
    pub fn with_speech(&self) -> Speech {
        let shows = self.told.0.checked_sub(1).and_then(|k| ends(&self.hears).get(k).copied()).unwrap_or(0);
        let (e, words) = (&self.edit, self.hears[..shows].trim());
        // An empty text field says by itself that it listens.
        if !self.talking() || (words.is_empty() && e.is_empty()) {
            return Speech { text: e.text.clone(), at: e.text.len(), len: 0 };
        }
        let words = if words.is_empty() { "…".into() } else { format!("{words} …") };
        Speech::new(&e.text, e.at, &between(e.before_caret(), &words, e.after_caret()))
    }
    /// The words come in handfuls. They show one after the other, so that it looks as if somebody typed along.
    pub fn reveal(&mut self) {
        let all = ends(&self.hears).len();
        if self.told.0 != all && self.talking() && (self.now - self.told.1).abs() >= STEP {
            // However many there are, they are all there in a quarter of a second.
            self.told = (all.min(self.told.0 + all.saturating_sub(self.told.0).div_ceil(8)), self.now);
            self.show_speech();
        }
    }
    /// Shows it anew after something has changed there.
    pub fn show_speech(&mut self) {
        self.fold();
        if self.light.power > 0.01 && !self.speech.text.is_empty() {
            self.light.gx.t = 56.0 + self.caret.0.t;
        }
        self.arrange(false);
    }

    /// Whether a message has to wait for its last words. While somebody speaks, sending ends that, and the message goes
    /// out once it is complete.
    pub fn waits_for_words(&mut self) -> bool {
        let Some(id) = self.focus.clone().filter(|_| self.talking()) else { return false };
        self.post = Some(Post { id, was: self.edit.clone(), hold: self.hold.clone(), making: self.making, asked: self.focused().is_some_and(Session::asks) });
        if matches!(self.voice, Voice::Listening(_)) {
            self.act(Act::Voice, 0.0, 0.0);
        }
        self.show_speech();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_said_stands_at_the_caret() {
        // "Bitte| neu", and somebody says "die Seite".
        let l = Speech::new("Bitte neu", 5, &between(Some('e'), "die Seite …", Some(' ')));
        assert_eq!((l.text.as_str(), l.at, l.len), ("Bitte die Seite … neu", 5, " die Seite …".len()));
        assert_eq!((l.caret(5), l.caret(3), l.caret(9)), (5 + l.len, 3, 9 + l.len));
        // What is marked before the caret does not reach into it, and what is marked behind it begins after it.
        assert_eq!((l.end(5), l.caret(5), l.end(9)), (5, 5 + l.len, 9 + l.len));
        // A click into it goes to the caret, and every other place is found again.
        assert!((5..=5 + l.len).all(|i| l.back(i) == 5));
        assert!((0..5).all(|i| l.back(l.caret(i)) == i) && (5..=9).all(|i| l.back(l.caret(i)) == i));
    }

    #[test]
    fn words_come_one_after_the_other() {
        let cut = |t: &str| ends(t).into_iter().map(|i| t[..i].to_string()).collect::<Vec<_>>();
        assert_eq!(cut("Bau das ein."), ["Bau", "Bau das", "Bau das ein."]);
        assert_eq!(cut("直す API"), ["直", "直す", "直す API"]);
        assert!(cut("").is_empty() && cut("  ").is_empty());
    }

    #[test]
    fn a_line_falls_into_pieces() {
        let l = Speech { text: "ab cd ef".into(), at: 3, len: 2 };
        let of = |a, b| l.pieces(a, b).collect::<Vec<_>>();
        assert_eq!(of(0, 8), [(0, 3, false), (3, 5, true), (5, 8, false)]);
        assert_eq!((of(0, 2), of(4, 5), of(5, 8)), (vec![(0, 2, false)], vec![(4, 5, true)], vec![(5, 8, false)]));
        let none = Speech { text: "ab".into(), at: 2, len: 0 };
        assert_eq!((none.pieces(0, 2).collect::<Vec<_>>(), none.pieces(0, 0).count()), (vec![(0, 2, false)], 0));
    }

    #[test]
    fn words_get_the_spaces_they_need() {
        assert_eq!(between(None, "a", None), "a");
        assert_eq!(between(Some('x'), "a", Some('y')), " a ");
        assert_eq!((between(Some(' '), "a", Some('.')), between(Some('\n'), "a", Some(' '))), ("a".into(), "a".into()));
    }
}
