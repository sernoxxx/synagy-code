//! The card above the text field: what the agent asks, with buttons for the answers, and what waits until it has time.

use crate::app::{Act, App};
use crate::forms::{Key, Question, Space};
use crate::spring::Rect;
use crate::host::Msg;
use crate::icons;
use crate::lang::T;
use crate::request::Request;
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
}

impl App {
    pub fn ask_title(&self, q: &Question) -> String {
        match &q.ask {
            a if q.space == Some(Space::Secret) => self.lang.t(T::secret_ask).replace("{}", a),
            a if a.is_empty() => self.lang.t(T::ask_ready).into(),
            a => a.clone(),
        }
    }
    fn on_word(&self, q: &Question) -> &'static str {
        self.lang.t(if q.space.is_some() { T::secret_save } else if q.tabs.len() > 2 && !q.over() { T::ask_next } else { T::ask_send })
    }

    /// The whole card if it fits, and otherwise only the question and its answers.
    fn ask_lay(&mut self, q: &Question, w: f32, room: f32) -> Lay {
        let l = self.ask_rows(q, w);
        if l.h <= room || q.about.is_empty() && q.list.iter().all(|c| c.note.is_empty()) {
            return l;
        }
        let mut q = q.clone();
        if q.top.is_none() && !q.about.is_empty() {
            // No terminal shows the rest of it, so it stands here that there is more.
            let mut lines: Vec<String> = q.about.iter().flat_map(|a| self.t.wrap(&self.b, a, w - 2.0 * PAD - 30.0, 14.0, 420)).collect();
            lines.truncate(lines.len().saturating_sub(((l.h - room) / SMALL).ceil() as usize).max(1));
            if let Some(l) = lines.last_mut() {
                l.push_str(" …");
            }
            q.about = lines;
            return self.ask_rows(&q, w);
        }
        q.about.clear();
        q.list.iter_mut().for_each(|c| c.note.clear());
        Lay { short: true, ..self.ask_rows(&q, w) }
    }
    fn ask_rows(&mut self, q: &Question, w: f32) -> Lay {
        let mut l = Lay::default();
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

    /// The question of the session that has the text field, if the card shows one.
    fn ask_of<'a>(&self, s: Option<&'a Session>) -> Option<&'a Question> {
        s.and_then(Session::asked)
    }
    /// How high the card may be, so that some of the session is still in sight above it.
    fn ask_room(s: &Session) -> f32 {
        (s.r.goal().h - 230.0).max(120.0)
    }
    /// How high it is. Where it shows all of the question, the terminal does not show it too.
    pub fn ask_height(&mut self) -> f32 {
        let (mut h, mut card) = (0.0, false);
        if let Some(q) = self.ask_of(self.focused()).cloned() {
            let (w, room) = (self.field.goal().w, self.focused().map_or(0.0, Self::ask_room));
            let l = self.ask_lay(&q, w, room);
            (h, card) = (l.h, !l.short && q.top.is_some());
        } else if self.queue_of(self.focused()).is_some() {
            h = 46.0;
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

    /// Paints it with its upper edge at `y`, and returns how high it is.
    pub fn ask_paint(&mut self, s: &Session, x: f32, y: f32, w: f32) -> f32 {
        let Some(q) = self.ask_of(Some(s)).cloned() else { return self.queue_paint(s, x, y, w) };
        let (l, id) = (self.ask_lay(&q, w, Self::ask_room(s)), s.id().to_string());
        for (i, (tx, tw, name, done)) in l.tabs.iter().enumerate() {
            let act = Act::Turn(id.clone(), i);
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
        self.round(x + w - 28.0, y + l.ask.0 + LINE / 2.0, 34.0, icons::X, 15.0, Act::Dismiss(id.clone()));
        if !l.about.1.is_empty() {
            let r = Rect::new(x + 12.0, y + l.about.0, w - 24.0, SMALL * l.about.1.len() as f32 + 18.0);
            self.b.boxed(r, 14.0, veil(0.055));
            for (i, t) in l.about.1.iter().enumerate() {
                self.txt(x + PAD, r.y + 9.0 + SMALL * (i as f32 + 0.5), t, 14.0, 420, t2());
            }
        }
        for (top, h, i, text, note) in &l.rows {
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
        for (i, (bx, top, bw, n, text)) in l.flow.iter().enumerate() {
            self.answer_button(Rect::new(x + bx, y + top, *bw, 38.0), text, i == 0, Act::Answer(id.clone(), q.list[*n].n));
        }
        if let Some(top) = l.secret {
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
            let room = l.on.map_or(0.0, |o| o.0) - PAD - 12.0;
            let t = self.t.fit(&self.b, self.lang.t(T::secret_safe), room.max(0.0), 14.0, 420);
            self.txt(x + PAD, r.bottom() + 31.0, &t, 14.0, 420, t3());
        }
        if let Some((bx, top, bw)) = l.more {
            let word = self.lang.t(T::ask_more);
            self.answer_button(Rect::new(x + bx, y + top, bw, 38.0), word, false, Act::More(id.clone()));
        }
        if let Some((bx, top, bw)) = l.on {
            let word = self.on_word(&q);
            self.answer_button(Rect::new(x + bx, y + top, bw, 38.0), word, true, Act::Onward(id));
        }
        l.h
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
                s.requests.remove(0).picked(n);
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
            self.sessions[i].requests.remove(0).reply(json!({"no": true}));
            return self.request_over();
        }
        self.sessions[i].stopped = now;
        self.press_keys(id, vec![Key::Named("esc")]);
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
        if r.secret.is_none() && !self.cfg.programs_ask {
            return r.reply(json!({"nobody": "off"}));
        }
        let Some(i) = self.at(&r.session).filter(|&i| !self.sessions[i].gone) else { return r.reply(json!({"nobody": "other"})) };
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
        let r = l.remove(0);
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
        let q = self.ask_of(Some(s))?;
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
