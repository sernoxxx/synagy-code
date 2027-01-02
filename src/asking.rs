//! The card above the text field: what the agent asks, with buttons for the answers, and what waits until it has time.

use crate::app::{Act, App, G, HEAD};
use crate::forms::{Key, Question, Space};
use crate::spring::{Rect, Spring};
use crate::host::Msg;
use crate::icons;
use crate::lang::T;
use crate::request::Request;
use crate::safe::Want;
use crate::secret;
use crate::session::Session;
use crate::gfx::mix;
use crate::theme::{self, on_accent, veil};
use crate::view::{t1, t2, t3};
use serde_json::json;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use winit::keyboard::NamedKey;

const LINE: f32 = 22.0;
const SMALL: f32 = 19.0;
/// The air left and right of the words.
const PAD: f32 = 24.0;

/// Where everything in the card stands, from its upper edge.
#[derive(Default)]
struct Lay {
    h: f32,
    tabs: Vec<(f32, f32, String, bool)>,
    ask: (f32, Vec<String>),
    /// The box with what it is about.
    about: (f32, Vec<String>),
    /// One below the other: top, height, number of the choice, its words and its note.
    rows: Vec<(f32, f32, usize, Vec<String>, String)>,
    /// Side by side: left, top, width, number of the choice, its words.
    flow: Vec<(f32, f32, f32, usize, String)>,
    /// The button that goes on, and the one that shows more answers: left, top, width.
    on: Option<(f32, f32, f32)>,
    more: Option<(f32, f32, f32)>,
    /// The box where a secret is typed: its top.
    secret: Option<f32>,
    /// Without what it is about, because there is no room for that. Then the terminal shows it.
    short: bool,
    /// The width it was made for.
    w: f32,
    /// What stands below here stays in sight when the rest is scrolled.
    fixed: f32,
    /// How much of its height has room. Without room for all of it, it can be scrolled.
    view: f32,
}

/// The card as it stands there now, and how far it is scrolled. The room in the text field is made from the same one that
/// is painted: with two that are worked out apart, its buttons end up on top of the words below it sooner or later.
pub struct AskCard {
    lay: Lay,
    pub up: Spring,
    /// Whose question it is, what it asks, and the answer with the mark.
    of: (String, String, Option<usize>),
    mark: Option<u8>,
}
impl Default for AskCard {
    fn default() -> Self {
        Self { lay: Lay::default(), up: Spring::px(0.0, 500.0, 1.0), of: Default::default(), mark: None }
    }
}

impl App {
    pub fn ask_title(&self, q: &Question) -> String {
        match &q.ask {
            a if q.space == Some(Space::Secret) && a != self.lang.t(T::vault_ask) => self.lang.t(T::secret_ask).replace("{}", a),
            a if a.is_empty() => self.lang.t(T::ask_ready).into(),
            a => a.clone(),
        }
    }
    fn on_word(&self, q: &Question) -> &'static str {
        self.lang.t(if q.ask == self.lang.t(T::vault_ask) { T::vault_open } else if q.space.is_some() { T::secret_save } else if q.tabs.len() > 2 && !q.over() { T::ask_next } else { T::ask_send })
    }

    /// The whole card. Without room for it, only the question and its answers if the terminal shows the rest, or else
    /// all of it to scroll through. A session is `high`, and the text field takes `rest` of that already.
    fn ask_lay(&mut self, q: &Question, w: f32, high: f32, rest: f32) -> Lay {
        let l = self.ask_rows(q, w);
        let (some, most) = ask_room(high, rest);
        let less = !q.about.is_empty() || q.list.iter().any(|c| !c.note.is_empty());
        let mut l = if l.h > some && less && q.top.is_some() {
            let mut q = q.clone();
            q.about.clear();
            q.list.iter_mut().for_each(|c| c.note.clear());
            Lay { short: true, ..self.ask_rows(&q, w) }
        } else {
            l
        };
        l.view = l.h.min(most);
        if l.h - l.fixed > l.view * 0.7 {
            // There would be nothing left to scroll in.
            l.fixed = l.h;
        }
        l
    }
    fn ask_rows(&mut self, q: &Question, w: f32) -> Lay {
        let mut l = Lay { w, ..Lay::default() };
        let inner = w - 2.0 * PAD;
        let mut y = 16.0;
        if q.tabs.len() > 1 {
            let mut x = 14.0;
            for (name, done) in &q.tabs {
                let tick = if *done { 18.0 } else { 0.0 };
                let name = self.t.fit(&self.b, name, 160.0, 13.5, 600);
                let tw = self.t.width(&self.b, &name, 13.5, 600) + 24.0 + tick;
                if x + tw > w - 52.0 {
                    break;
                }
                l.tabs.push((x, tw, name, *done));
                x += tw + 4.0;
            }
            y += 38.0;
        }
        let secret = q.space == Some(Space::Secret);
        let ask = self.ask_title(q);
        l.ask = (y, self.t.wrap(&self.b, &ask, inner - 30.0, 16.0, 600));
        if l.ask.1.len() > 5 {
            l.ask.1.truncate(5);
            l.ask.1[4] += " …";
        }
        y += LINE * l.ask.1.len() as f32 + 10.0;
        if !q.about.is_empty() {
            // All of it is there: nobody shall say yes to something that was cut off.
            let lines: Vec<String> = q.about.iter().flat_map(|a| self.t.wrap(&self.b, a, inner - 8.0, 14.0, 420)).collect();
            y += 2.0;
            l.about = (y, lines);
            y += SMALL * l.about.1.len() as f32 + 28.0;
        }
        l.fixed = y;
        if secret {
            l.secret = Some(y + 2.0);
            y += 54.0;
        }
        let shown: Vec<usize> = (0..q.list.len()).filter(|&i| !q.list[i].own).collect();
        let long = |s: &mut Self, i: usize| s.t.width(&s.b, &q.list[i].text, 15.0, 600) > 380.0;
        let below = q.many() || shown.iter().any(|&i| !q.list[i].note.is_empty()) || shown.iter().any(|&i| long(self, i));
        if below {
            for &i in &shown {
                let c = &q.list[i];
                let mut text = self.t.wrap(&self.b, &c.text, inner - 40.0, 15.0, 600);
                text.truncate(3);
                let note = self.t.fit(&self.b, &c.note, inner - 40.0, 13.5, 420);
                let h = 18.0 + 20.0 * text.len() as f32 + if note.is_empty() { 0.0 } else { 19.0 };
                l.rows.push((y, h, i, text, note));
                y += h + 6.0;
            }
            l.fixed = y;
        } else {
            let list: Vec<(u8, String)> = shown.iter().map(|&i| (q.list[i].n, q.list[i].text.clone())).collect();
            let mut last = -1.0;
            for (k, (x, row, bw, text)) in self.flow(&list, w - 24.0).into_iter().enumerate() {
                l.flow.push((12.0 + x, y + 2.0 + row * 46.0, bw, shown[k], text));
                last = row;
            }
            y += (last + 1.0) * 46.0;
        }
        if q.more().is_some() {
            l.more = Some((12.0, y + 4.0, self.t.width(&self.b, self.lang.t(T::ask_more), 15.0, 600) + 32.0));
        }
        if q.many() || q.over() || secret {
            let word = self.on_word(q);
            let bw = self.t.width(&self.b, word, 15.0, 600) + 40.0;
            l.on = Some((w - 12.0 - bw, y + 4.0, bw));
        }
        if l.on.is_some() || l.more.is_some() {
            y += 46.0;
        }
        l.h = y;
        l
    }

    /// How high it is, with `rest` for all else in the text field. Where it shows all of the question, the terminal does
    /// not show it too.
    pub fn ask_height(&mut self, rest: f32) -> f32 {
        let (mut h, mut card) = (0.0, false);
        let at = self.focused().map(|s| (s.id().to_string(), s.r.goal().h, s.asked().cloned()));
        if let Some((id, high, Some(q))) = at {
            let l = self.ask_lay(&q, self.field.goal().w, high, rest);
            (h, card) = (l.view, !l.short && q.top.is_some());
            let c = &mut self.ask_card;
            let of = (id, q.ask.clone(), q.here);
            if c.of != of {
                c.up.snap(0.0);
                (c.of, c.mark) = (of, None);
            }
            // The arrow keys may reach an answer that is out of sight.
            if c.mark != q.marked {
                let seen = l.view - (l.h - l.fixed);
                if let Some(r) = l.rows.iter().find(|r| q.marked == Some(q.list[r.2].n)).filter(|_| c.mark.is_some()) {
                    c.up.t = c.up.t.min(r.0 - 12.0).max(r.0 + r.1 + 12.0 - seen);
                }
                c.mark = q.marked;
            }
            let end = l.h - l.view;
            if c.up.t < 0.0 || c.up.t > end {
                c.up.t = c.up.t.clamp(0.0, end);
            }
            c.lay = l;
        } else {
            self.ask_card.of = Default::default();
            if self.queue_of(self.focused()).is_some() {
                h = 46.0;
            }
        }
        let ch = self.cell(false).2 / self.scale;
        let focus = self.focus.clone();
        for s in &mut self.sessions {
            let card = card && focus.as_deref() == Some(s.id());
            if s.card != card && s.screen.rows > 0 {
                s.card = card;
                let end = s.end_of(&s.screen).unwrap_or(s.screen.last_row());
                let end = (0..2).fold(end, |e, _| if e > 1 && s.screen.blank(e - 1) { e - 1 } else { e });
                s.off.x += (end as f32 - s.end as f32) * ch;
                s.end = end;
            }
        }
        h
    }
    /// Scrolls the card if the mouse is over it and not all of it has room.
    pub fn ask_scroll(&mut self, dy: f32, lines: bool) -> bool {
        let (f, c) = (self.field.now(), &mut self.ask_card);
        let end = c.lay.h - c.lay.view;
        if c.of.0.is_empty() || Some(&c.of.0) != self.focus.as_ref() || end < 1.0 || !Rect::new(f.x, f.y, f.w, c.lay.view).has(self.mouse.0, self.mouse.1) {
            return false;
        }
        let to = if lines { c.up.t - dy * 64.0 } else { c.up.x - dy }.clamp(0.0, end);
        if lines { c.up.t = to } else { c.up.snap(to) }
        self.wake();
        true
    }

    /// Paints it with its upper edge at `y`, and returns how high it is.
    pub fn ask_paint(&mut self, s: &Session, x: f32, y: f32, w: f32) -> f32 {
        let Some(q) = s.asked().cloned() else { return self.queue_paint(s, x, y, w) };
        let l = std::mem::take(&mut self.ask_card.lay);
        let (view, all) = (l.view, self.b.clip);
        // What is above `fixed` is scrolled, and the rest stands right above the text field.
        let seen = Rect::new(x, y, w, view - (l.h - l.fixed));
        let end = l.h - view;
        if end > 0.5 {
            let up = self.ask_card.up.x.clamp(0.0, end);
            self.b.clip = seen.cut(&all);
            let edge = |k: f32| 0.5 + k.min(26.0);
            self.b.soft = [seen.y, seen.y + edge(up), seen.bottom() - edge(end - up), seen.bottom()];
            self.ask_part(s, &q, &l, Rect::new(x, y - up, w, l.h), false);
            self.b.soft = [0.0; 4];
            let long = (seen.h - 24.0) * seen.h / l.fixed;
            self.b.boxed(Rect::new(x + w - 7.0, seen.y + 12.0 + (seen.h - 24.0 - long) * up / end, 3.0, long), 1.5, veil(0.22));
            self.b.clip = all;
            self.ask_part(s, &q, &l, Rect::new(x, y - end, w, l.h), true);
        } else {
            self.ask_part(s, &q, &l, Rect::new(x, y, w, l.h), false);
            self.ask_part(s, &q, &l, Rect::new(x, y, w, l.h), true);
        }
        self.ask_card.lay = l;
        view
    }
    /// One part of the card: what can be scrolled, or what is `fixed` below that.
    fn ask_part(&mut self, s: &Session, q: &Question, l: &Lay, card: Rect, fixed: bool) {
        let (x, y, w, id) = (card.x, card.y, card.w, s.id().to_string());
        let mine = |top: f32| (top >= l.fixed) == fixed;
        // While the field changes its width, what stands at the right stays there.
        let right = w - l.w;
        if !fixed {
            self.ask_words(q, l, card, &id);
        }
        for (top, h, i, text, note) in l.rows.iter().filter(|r| mine(r.0)) {
            let c = &q.list[*i];
            let act = Act::Answer(id.clone(), c.n);
            let k = self.warm(&act);
            let r = Rect::new(x + 12.0, y + top, w - 24.0, *h);
            let at = q.marked == Some(c.n);
            self.b.framed(r, 14.0, veil(0.06 + 0.07 * k), if at { theme::glow(0x5b9dff, 0.75) } else { veil(0.0) }, 1.2);
            let cy = r.y + 9.0 + 10.0;
            if let Some(on) = c.ticked {
                let q = Rect::new(r.x + 13.0, cy - 9.0, 18.0, 18.0);
                self.b.framed(q, 6.0, if on { theme::glow(0x2f80ff, 1.0) } else { veil(0.0) }, if on { theme::glow(0x5b9dff, 1.0) } else { veil(0.32 + 0.3 * k) }, 1.5);
                if on {
                    self.icon(q.cx(), q.cy(), icons::CHECK, 13.0, 2.8, on_accent());
                }
            } else {
                self.mid(r.x + 22.0, cy, &c.n.to_string(), 13.5, 600, mix(t3(), t1(), k));
            }
            for (j, t) in text.iter().enumerate() {
                self.txt(r.x + 42.0, cy + 20.0 * j as f32, t, 15.0, 600, t1());
            }
            if !note.is_empty() {
                self.txt(r.x + 42.0, r.bottom() - 18.0, note, 13.5, 420, t2());
            }
            self.hot(r, act);
        }
        for (i, (bx, top, bw, n, text)) in l.flow.iter().enumerate().filter(|f| mine(f.1 .1)) {
            self.answer_button(Rect::new(x + bx, y + top, *bw, 38.0), text, i == 0, Act::Answer(id.clone(), q.list[*n].n));
        }
        if let Some(top) = l.secret.filter(|t| mine(*t)) {
            let r = Rect::new(x + 12.0, y + top, w - 24.0, 46.0);
            let n = s.requests.first().map_or(0, |r| r.typed.chars().count());
            self.b.framed(r, 14.0, veil(0.06), theme::glow(0x5b9dff, 0.75), 1.2);
            let dots = ((r.w - 40.0) / 11.0) as usize;
            for i in 0..n.min(dots) {
                self.b.boxed(Rect::new(r.x + 16.0 + 11.0 * i as f32, r.cy() - 3.5, 7.0, 7.0), 3.5, t1());
            }
            if n == 0 {
                let t = self.lang.t(T::secret_type);
                self.txt(r.x + 18.0, r.cy(), t, 15.0, 420, t3());
            }
            if self.window_focus && self.secret_on(s) {
                self.b.boxed(Rect::new(r.x + 14.0 + 11.0 * n.min(dots) as f32, r.cy() - 10.0, 2.0, 20.0), 1.0, theme::glow(0x5b9dff, 1.0));
            }
            let room = l.on.map_or(0.0, |o| o.0 + right) - PAD - 12.0;
            let t = match s.requests.first().and_then(|r| r.want) {
                None => T::secret_safe,
                Some(Want::Value) => T::vault_safe,
                Some(_) => T::vault_password,
            };
            let t = self.t.fit(&self.b, self.lang.t(t), room.max(0.0), 14.0, 420);
            self.txt(x + PAD, r.bottom() + 31.0, &t, 14.0, 420, t3());
        }
        if let Some((bx, top, bw)) = l.more.filter(|m| mine(m.1)) {
            let word = self.lang.t(T::ask_more);
            self.answer_button(Rect::new(x + bx, y + top, bw, 38.0), word, false, Act::More(id.clone()));
        }
        if let Some((bx, top, bw)) = l.on.filter(|o| mine(o.1)) {
            let word = self.on_word(q);
            self.answer_button(Rect::new(x + bx + right, y + top, bw, 38.0), word, true, Act::Onward(id));
        }
    }
    /// The question and what it is about.
    fn ask_words(&mut self, q: &Question, l: &Lay, card: Rect, id: &str) {
        let (x, y, w) = (card.x, card.y, card.w);
        for (i, (tx, tw, name, done)) in l.tabs.iter().enumerate() {
            let act = Act::Turn(id.into(), i);
            let (here, k) = (q.here == Some(i), if q.here.is_some() { self.warm(&act) } else { 0.0 });
            let r = Rect::new(x + tx, y + 12.0, *tw, 30.0);
            if here || k > 0.01 {
                self.b.boxed(r, 15.0, veil(if here { 0.14 } else { 0.08 * k }));
            }
            let c = if here { t1() } else { mix(t3(), t1(), k) };
            if *done {
                self.icon(r.x + 18.0, r.cy(), icons::CHECK, 13.0, 2.4, theme::glow(0x7db4ff, 1.0));
            }
            self.txt(r.x + 12.0 + if *done { 18.0 } else { 0.0 }, r.cy(), name, 13.5, 600, c);
            if q.here.is_some() && !here {
                self.hot(r, act);
            }
        }
        for (i, t) in l.ask.1.iter().enumerate() {
            self.txt(x + PAD, y + l.ask.0 + LINE * (i as f32 + 0.5), t, 16.0, 600, t1());
        }
        self.round(x + w - 28.0, y + l.ask.0 + LINE / 2.0, 34.0, icons::X, 15.0, Act::Dismiss(id.into()));
        if !l.about.1.is_empty() {
            let r = Rect::new(x + 12.0, y + l.about.0, w - 24.0, SMALL * l.about.1.len() as f32 + 18.0);
            self.b.boxed(r, 14.0, veil(0.055));
            for (i, t) in l.about.1.iter().enumerate() {
                self.txt(x + PAD, r.y + 9.0 + SMALL * (i as f32 + 0.5), t, 14.0, 420, t2());
            }
        }
    }

    // ── What waits until the agent has time ──

    fn queue_of<'a>(&self, s: Option<&'a Session>) -> Option<&'a crate::forms::Queue> {
        s.filter(|s| !s.raw() && !s.asks()).and_then(|s| s.queue.as_ref())
    }
    fn queue_paint(&mut self, s: &Session, x: f32, y: f32, w: f32) -> f32 {
        let Some(q) = self.queue_of(Some(s)).cloned() else { return 0.0 };
        let cy = y + 27.0;
        let mut right = x + w - 12.0;
        for (t, act, first) in [(T::queue_now, Act::SendNow(s.id().into()), true), (T::queue_back, Act::TakeBack(s.id().into()), false)] {
            let t = self.lang.t(t);
            let bw = self.t.width(&self.b, t, 14.0, 600) + 28.0;
            let r = Rect::new(right - bw, cy - 16.0, bw, 32.0);
            let k = self.warm(&act);
            self.b.boxed(r, 16.0, veil(if first { 0.16 + 0.1 * k } else { 0.07 + 0.08 * k }));
            self.mid(r.cx(), r.cy(), t, 14.0, 600, if first { t1() } else { mix(t2(), t1(), k) });
            self.hot(r, act);
            right -= bw + 6.0;
        }
        let word = self.lang.t(T::queue_waits);
        let ww = self.txt(x + PAD, cy, word, 14.0, 600, t2());
        let more = if q.waits.len() > 1 { format!("  +{}", q.waits.len() - 1) } else { String::new() };
        let room = right - x - PAD - ww - 18.0;
        if room > 60.0 {
            let mw = self.t.width(&self.b, &more, 14.0, 420);
            let t = self.t.fit(&self.b, q.waits.last().map_or("", |t| t), room - mw, 14.0, 420) + &more;
            self.txt(x + PAD + ww + 10.0, cy, &t, 14.0, 420, t3());
        }
        46.0
    }
    /// The agent shall not finish first what it does, but read what waits now.
    pub fn send_now(&mut self, id: &str) {
        let Some(i) = self.at(id) else { return };
        let Some(q) = self.sessions[i].queue.take() else { return };
        self.press_keys(id, vec![Key::Text(q.now)]);
        self.fold();
        self.arrange(false);
    }
    /// Takes the messages back into the text field.
    pub fn take_back(&mut self, id: &str) {
        let now = self.now;
        let Some(i) = self.at(id) else { return };
        if self.sessions[i].queue.take().is_some() {
            // From the agent's own box they come over by themselves, and faster when they are expected.
            self.sessions[i].stopped = now;
            self.press_keys(id, vec![Key::Named("up")]);
        }
        self.fold();
        self.arrange(false);
    }

    // ── Answers ──

    /// Presses keys in the terminal of a session, one after the other, so that none is lost.
    pub fn press_keys(&self, id: &str, keys: Vec<Key>) {
        let (h, send, way, id) = (self.host.clone(), self.send.clone(), self.host.way(), id.to_string());
        std::thread::spawn(move || {
            let _way = way;
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    // What came as one piece with the text before it would be part of that text.
                    std::thread::sleep(Duration::from_millis(match &keys[i - 1] {
                        Key::Named("up" | "down" | "left" | "right") => 25,
                        Key::Text(t) if t.chars().count() > 1 => 220,
                        _ => 90,
                    }));
                }
                let r = match k {
                    Key::Text(t) => h.ask("text", json!({"id": id, "text": t})),
                    Key::Named(k) => h.ask("keys", json!({"id": id, "keys": [k]})),
                };
                if let Err(e) = r {
                    return send(Msg::Note(e));
                }
            }
        });
    }

    pub fn answer(&mut self, id: &str, n: u8) {
        let (now, focused) = (self.now, self.focus.as_deref() == Some(id));
        let Some(i) = self.at(id) else { return };
        let s = &mut self.sessions[i];
        if let Some(r) = s.requests.first() {
            if r.meant() {
                let mut r = s.requests.remove(0);
                if r.want.is_none() {
                    r.picked(n);
                } else if self.vault_answer(&mut r, n) {
                    self.sessions[i].requests.insert(0, r);
                }
                self.request_over();
            }
            return;
        }
        let Some(q) = s.question.clone() else { return };
        if !focused && !q.plain() {
            // Its other questions and its own words only have room in the large card.
            return self.go(id);
        }
        if let Some((yes, no)) = s.wanted.take() {
            s.picked = Some(if n == 1 { yes } else { no });
            s.held = s.busy();
        }
        self.press_keys(id, q.pick(n));
        let s = &mut self.sessions[i];
        if q.many() {
            // The tick is there at once, and the agent's own a moment later.
            if let Some(c) = s.question.as_mut().and_then(|q| q.list.iter_mut().find(|c| c.n == n)) {
                c.ticked = c.ticked.map(|t| !t);
            }
        } else {
            // It stands there until the agent has read the key, and nobody shall answer it twice.
            s.answered = Some((q, now));
            s.question = None;
            self.fold();
            self.arrange(false);
        }
        self.wake();
    }
    /// Goes on to the next question, or sends the answers.
    pub fn onward(&mut self, id: &str) {
        if self.session(id).is_some_and(|s| !s.requests.is_empty()) {
            return self.keep_secret(id);
        }
        if let Some(q) = self.session(id).and_then(|s| s.question.clone()) {
            self.press_keys(id, q.on());
            self.wake();
        }
    }
    pub fn more(&mut self, id: &str) {
        if let Some(k) = self.session(id).and_then(|s| s.question.as_ref()).and_then(Question::more) {
            self.press_keys(id, k);
        }
    }
    pub fn turn(&mut self, id: &str, to: usize) {
        if let Some(q) = self.session(id).and_then(|s| s.question.clone()) {
            self.press_keys(id, q.turn(to));
        }
    }
    pub fn dismiss(&mut self, id: &str) {
        let now = self.now;
        let Some(i) = self.at(id) else { return };
        if !self.sessions[i].requests.is_empty() {
            self.sessions[i].requests.remove(0).no();
            return self.request_over();
        }
        self.sessions[i].stopped = now;
        let k = self.sessions[i].question.as_ref().map_or(Key::Named("esc"), Question::leave);
        self.press_keys(id, vec![k]);
    }

    /// Answers a question with what was typed. Returns whether that was all, so nothing is sent as a message.
    pub fn say_answer(&mut self, id: &str, text: &str, hold: &[PathBuf]) -> Said {
        let now = self.now;
        let Some(i) = self.at(id) else { return Said::No };
        let s = &mut self.sessions[i];
        if let Some(r) = s.requests.first() {
            if r.q.space == Some(Space::Words) && r.meant() {
                s.requests.remove(0).reply(json!({"answer": with_files(text, hold)}));
                self.request_over();
                return Said::Done;
            }
            // The agent goes on working, so this is a message for it like any other. A question of its own waits below,
            // and in a plain terminal the program that asks would read it.
            return if s.agent_asks() || s.pane.agent.is_none() { Said::Not } else { Said::No };
        }
        let Some(q) = s.question.clone().filter(|_| s.agent_asks()) else { return Said::No };
        // The number of an answer is that answer.
        if let Some(n) = text.parse::<u8>().ok().filter(|n| hold.is_empty() && q.list.iter().any(|c| c.n == *n && !c.own)) {
            self.answer(id, n);
            return Said::Done;
        }
        if let Some(k) = q.say(&with_files(text, hold)) {
            s.past.push(text.into());
            s.back = 0;
            if !q.many() {
                (s.answered, s.question) = (Some((q, now)), None);
            }
            self.press_keys(id, k);
            return Said::Done;
        }
        if let Some(n) = q.no().filter(|_| q.plain()).map(|c| c.n) {
            // First the no, and then what to do instead, once the agent listens again.
            self.answer(id, n);
            return Said::Later;
        }
        Said::Not
    }

    /// An answer that changed nothing leaves the question where it was. Returns what was said after a no, for whom, as
    /// soon as that agent listens again.
    pub fn ask_tick(&mut self) -> Option<(String, String, Vec<PathBuf>)> {
        let now = self.now;
        let mut again = false;
        for s in &mut self.sessions {
            if s.answered.take_if(|a| now - a.1 > 0.9).is_some() {
                if s.agent_asks() && s.place.up == 0 {
                    let was = s.question.clone();
                    s.read();
                    again |= was != s.question;
                }
            }
        }
        if again {
            self.fold();
            self.arrange(false);
        }
        let ready = |s: &Session| s.then.as_ref().is_some_and(|t| now - t.2 > 0.5 && (!s.agent_asks() && s.live.is_some() && s.screen.input_box().is_some() || now - t.2 > 12.0));
        let i = self.sessions.iter().position(ready)?;
        let (text, hold, _) = self.sessions[i].then.take()?;
        let s = &self.sessions[i];
        let id = s.id().to_string();
        // Without an agent it would be a command for the shell.
        if !s.agent_asks() && s.pane.agent.is_some() {
            return Some((id, text, hold));
        }
        if self.focus.as_deref() == Some(id.as_str()) && self.edit.is_empty() {
            self.edit.set(&text);
            self.fold();
        } else {
            self.sessions[i].draft = text;
        }
        None
    }

    // ── What programs ask ──

    pub fn requested(&mut self, mut r: Request) {
        for c in r.q.list.iter_mut().filter(|c| c.text.is_empty()) {
            c.text = self.lang.t(if c.n == 1 { T::yes } else { T::no }).into();
        }
        if r.secret.is_none() && r.want.is_none() && !self.cfg.programs_ask {
            return r.nobody("off");
        }
        let Some(i) = self.at(&r.session).filter(|&i| !self.sessions[i].gone) else { return r.nobody("other") };
        let id = r.session.clone();
        self.sessions[i].requests.push(r);
        self.ring(&id);
        self.request_over();
    }
    /// The program was stopped, or it has its answer.
    pub fn request_gone(&mut self, n: u64) {
        let had = |s: &Session| s.requests.iter().any(|r| r.n == n);
        if let Some(i) = self.sessions.iter().position(had) {
            self.sessions[i].requests.retain(|r| r.n != n);
            self.request_over();
        }
    }
    fn request_over(&mut self) {
        for r in self.sessions.iter_mut().filter_map(|s| s.requests.first_mut()) {
            r.seen.get_or_insert_with(Instant::now);
        }
        self.fold();
        self.arrange(false);
        self.wake();
    }
    fn secret_here(&mut self) -> Option<&mut Request> {
        let last = self.key_at;
        let r = self.focused_mut()?.requests.first_mut().filter(|r| r.takes_keys(last))?;
        r.on = true;
        Some(r)
    }
    /// Whether the caret is in the box for a secret of this session, and not in the text field.
    pub fn secret_on(&self, s: &Session) -> bool {
        self.focus.as_deref() == Some(s.id()) && s.requests.first().is_some_and(|r| r.takes_keys(self.key_at))
    }
    /// What is typed, pasted or put together while a secret is asked for. Returns whether it was taken for that.
    pub fn type_secret(&mut self, t: &str) -> bool {
        let Some(r) = self.secret_here() else { return false };
        r.typed += t;
        self.wake();
        true
    }
    /// Keys that belong to what a program asks. None of them may go to the agent, and no secret into the text field.
    pub fn request_key(&mut self, named: Option<NamedKey>, letter: Option<char>, digit: Option<u8>, text: Option<&str>) -> bool {
        let Some(id) = self.focus.clone().filter(|_| self.focused().is_some_and(|s| !s.requests.is_empty())) else { return false };
        let (ctrl, empty) = (self.mods.control_key(), self.edit.is_empty() && self.hold.is_empty());
        if named == Some(NamedKey::Escape) {
            self.dismiss(&id);
            return true;
        }
        if self.secret_here().is_none() {
            let q = self.focused().and_then(|s| s.asked()).cloned().unwrap_or_default();
            if let Some(n) = digit.filter(|d| !ctrl && empty && q.list.iter().any(|c| c.n == *d)) {
                self.answer(&id, n);
                return true;
            }
            // An empty Enter would go to the agent.
            return empty && named == Some(NamedKey::Enter);
        }
        match named {
            Some(NamedKey::Enter) => self.keep_secret(&id),
            Some(NamedKey::Backspace) => {
                if let Some(r) = self.secret_here() {
                    if ctrl { r.typed.clear() } else { _ = r.typed.pop() }
                }
            }
            _ if ctrl && letter == Some('v') => {
                let t = self.clip_text().trim_matches(['\r', '\n']).replace("\r\n", "\n");
                self.type_secret(&t);
            }
            _ if ctrl => {
                if let Some(r) = self.secret_here().filter(|_| letter == Some('u')) {
                    r.typed.clear();
                }
            }
            _ => {
                if let Some(t) = text.filter(|t| !t.chars().any(char::is_control)) {
                    self.type_secret(t);
                }
            }
        }
        self.wake();
        true
    }
    /// Writes the secret into its file. The program only hears that it is there.
    fn keep_secret(&mut self, id: &str) {
        let Some(i) = self.at(id) else { return };
        let l = &mut self.sessions[i].requests;
        if l.first().is_none_or(|r| r.typed.is_empty()) {
            return;
        }
        let mut r = l.remove(0);
        if r.want.is_some() {
            if self.vault_answer(&mut r, 1) {
                self.sessions[i].requests.insert(0, r);
            }
            return self.request_over();
        }
        let done = r.secret.as_ref().map(|(key, file)| secret::put(file, key, &r.typed));
        match done {
            Some(Err(e)) => {
                self.note = Some((format!("{}. {e}", self.lang.t(T::secret_failed)), self.now + 8.0));
                r.reply(json!({"error": e.to_string()}));
            }
            _ => r.reply(json!({"saved": true})),
        }
        self.request_over();
    }

    /// What stands in the empty text field while an agent asks something.
    pub fn ask_hint(&self, s: &Session) -> Option<T> {
        let q = s.asked()?;
        if !s.requests.is_empty() {
            q.free().then_some(T::ask_words)
        } else if q.free() {
            Some(T::ask_own)
        } else if q.plain() && q.no().is_some() {
            Some(T::ask_instead)
        } else {
            None
        }
    }
}

/// How high the card may be in a session that is so high: with some of the session still in sight above it, and at most.
fn ask_room(high: f32, rest: f32) -> (f32, f32) {
    let some = (high - 230.0).max(120.0);
    let all = high - HEAD - G - 10.0 - rest;
    (some.min(all.max(96.0)), some.max(300.0).min(all).max(96.0))
}

/// A message with the files that go along with it.
fn with_files(text: &str, hold: &[PathBuf]) -> String {
    hold.iter().fold(text.to_string(), |msg, p| {
        let p = p.to_string_lossy();
        let p = if p.contains(' ') { format!("\"{p}\"") } else { p.to_string() };
        if msg.is_empty() { p } else { format!("{msg} {p}") }
    })
}

/// What became of the words that were typed while an agent asked something.
#[derive(PartialEq)]
pub enum Said {
    /// It does not ask, or in a way that is not known.
    No,
    Done,
    /// They go out as a message as soon as the agent listens again.
    Later,
    /// There is no place for them in this question.
    Not,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_never_reaches_into_the_head_of_its_session() {
        for high in 240..1400 {
            // From one line in the text field to eight of them.
            for rest in [56.0, 80.0, 224.0] {
                let (some, most) = ask_room(high as f32, rest);
                assert!((96.0..=most).contains(&some), "{high} {rest}: {some} {most}");
                assert!(most <= 96.0 || most + rest + G + HEAD < high as f32, "{high} {rest}: {most}");
            }
        }
        // In a high session some of the conversation stays in sight, and a low one gives all that it has.
        assert_eq!((ask_room(876.0, 56.0), ask_room(430.0, 56.0)), ((646.0, 646.0), (200.0, 298.0)));
    }
}
