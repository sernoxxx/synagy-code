//! The message being written: text, caret and selection.

#[derive(Clone, Default)]
pub struct Edit {
    pub text: String,
    pub at: usize,
    pub mark: Option<usize>,
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
    pub fn set(&mut self, t: &str) {
        self.text = t.into();
        self.at = t.len();
        self.mark = None;
    }
    pub fn before_caret(&self) -> Option<char> {
        self.text[..self.picked().map_or(self.at, |p| p.0)].chars().next_back()
    }
    pub fn after_caret(&self) -> Option<char> {
        self.text[self.picked().map_or(self.at, |p| p.1)..].chars().next()
    }
    pub fn picked(&self) -> Option<(usize, usize)> {
        self.mark.filter(|m| *m != self.at).map(|m| (m.min(self.at), m.max(self.at)))
    }
    pub fn picked_text(&self) -> Option<&str> {
        self.picked().map(|(a, b)| &self.text[a..b])
    }
    pub fn cut(&mut self) -> bool {
        let Some((a, b)) = self.picked() else { return false };
        self.text.replace_range(a..b, "");
        self.at = a;
        self.mark = None;
        true
    }
    pub fn insert(&mut self, s: &str) {
        self.cut();
        self.text.insert_str(self.at, s);
        self.at += s.len();
        self.mark = None;
    }
    fn before(&self, word: bool) -> usize {
        let s = &self.text[..self.at];
        if !word {
            return s.char_indices().next_back().map_or(0, |c| c.0);
        }
        let t = s.trim_end();
        t.char_indices().rev().find(|c| c.1.is_whitespace()).map_or(0, |c| c.0 + c.1.len_utf8())
    }
    fn after(&self, word: bool) -> usize {
        let s = &self.text[self.at..];
        if !word {
            return self.at + s.chars().next().map_or(0, char::len_utf8);
        }
        let skip = s.len() - s.trim_start().len();
        self.at + s[skip..].find(char::is_whitespace).map_or(s.len(), |i| i + skip)
    }
    pub fn go(&mut self, to: usize, pick: bool) {
        if pick {
            self.mark.get_or_insert(self.at);
        } else {
            self.mark = None;
        }
        self.at = to;
    }
    pub fn left(&mut self, word: bool, pick: bool) {
        let to = match self.picked() {
            Some((a, _)) if !pick => a,
            _ => self.before(word),
        };
        self.go(to, pick);
    }
    pub fn right(&mut self, word: bool, pick: bool) {
        let to = match self.picked() {
            Some((_, b)) if !pick => b,
            _ => self.after(word),
        };
        self.go(to, pick);
    }
    pub fn backspace(&mut self, word: bool) {
        if !self.cut() {
            let a = self.before(word);
            self.text.replace_range(a..self.at, "");
            self.at = a;
        }
    }
    pub fn delete(&mut self, word: bool) {
        if !self.cut() {
            let b = self.after(word);
            self.text.replace_range(self.at..b, "");
        }
    }
    pub fn all(&mut self) {
        self.mark = Some(0);
        self.at = self.text.len();
    }
}

#[cfg(test)]
mod tests {
    use super::Edit;

    #[test]
    fn words_and_umlauts() {
        let mut e = Edit::default();
        e.insert("größer als");
        e.left(true, false);
        e.backspace(false);
        assert_eq!(e.text, "größerals");
        e.backspace(true);
        assert_eq!((e.text.as_str(), e.at), ("als", 0));
        e.right(false, true);
        assert_eq!(e.picked_text(), Some("a"));
        e.insert("o");
        assert_eq!(e.text, "ols");
    }
}
