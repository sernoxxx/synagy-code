//! The lever for the effort: a knob in a groove that can be pulled, clicked or turned with the wheel. It has one colour,
//! the accent. On the left it is pale and quiet, and towards the right it gains colour and light.

use crate::gfx::{mix, rgb, Batch, Rgba};
use crate::spring::{Rect, Spring};
use crate::theme::{self, ink, veil};

const KNOB: f32 = 26.0;
const GROOVE: f32 = 12.0;
/// From the end of the row to the middle of the knob on the first and the last level.
const EDGE: f32 = 14.0 + KNOB / 2.0;
/// How long the wheel has to rest before the agent is told.
const REST: f64 = 0.45;

struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
}

pub struct Lever {
    /// The session it stands for, the levels of its model, and the one that is in use.
    id: String,
    levels: Vec<String>,
    at: Option<usize>,
    /// The way of the middle of the knob, from the first level to the last, and the middle of the groove.
    x: f32,
    w: f32,
    cy: f32,
    /// Where the knob is, 0 to 1.
    pos: Spring,
    shown: Spring,
    held: Spring,
    /// Flashes when the knob reaches a level: from 1 back to 0, as strong as the level is high.
    kick: Spring,
    burst: f32,
    near: usize,
    pulled: bool,
    sparks: Vec<Spark>,
    seed: u32,
    turned: f32,
    /// A level that was picked, and when the agent is told.
    pick: Option<(usize, f64)>,
}

impl Lever {
    pub fn new() -> Self {
        Self {
            id: String::new(),
            levels: vec![],
            at: None,
            x: 0.0,
            w: 1.0,
            cy: 0.0,
            pos: Spring::unit(0.0, 340.0, 0.55),
            shown: Spring::unit(0.0, 260.0, 1.0),
            held: Spring::unit(0.0, 520.0, 0.7),
            kick: Spring::unit(0.0, 70.0, 1.0),
            burst: 0.0,
            near: 0,
            pulled: false,
            sparks: vec![],
            seed: 7,
            turned: 0.0,
            pick: None,
        }
    }

    fn part(&self, i: usize) -> f32 {
        if self.levels.len() < 2 { 1.0 } else { i as f32 / (self.levels.len() - 1) as f32 }
    }
    fn nearest(&self, p: f32) -> usize {
        (p.clamp(0.0, 1.0) * self.levels.len().saturating_sub(1) as f32).round() as usize
    }
    /// The middle of a level, for its name.
    pub fn stop(&self, i: usize) -> f32 {
        self.x + self.w * self.part(i)
    }
    /// How close the knob is to a level, 0 to 1.
    pub fn lit(&self, i: usize) -> f32 {
        let far = (self.pos.x - self.part(i)).abs() * self.levels.len().saturating_sub(1) as f32;
        (1.0 - far).clamp(0.0, 1.0) * self.shown.x.clamp(0.0, 1.0)
    }

    /// Takes over what the session uses, and where the row stands. Returns whether something has to move.
    pub fn set(&mut self, id: &str, levels: &[String], at: Option<usize>, r: Rect) -> bool {
        (self.x, self.w, self.cy) = (r.x + EDGE, (r.w - 2.0 * EDGE).max(1.0), r.y + 24.0);
        self.at = at;
        if self.id != id || self.levels != levels {
            *self = Self { id: id.into(), levels: levels.into(), at, x: self.x, w: self.w, cy: self.cy, seed: self.seed, ..Self::new() };
            self.pos.snap(at.map_or(0.0, |i| self.part(i)));
            self.shown.snap(at.is_some() as u8 as f32);
            self.near = at.unwrap_or(0);
            return true;
        }
        let to = self.pick.map(|p| p.0).or(at);
        let shown = (self.pulled || to.is_some()) as u8 as f32;
        let mut new = self.shown.t != shown;
        self.shown.t = shown;
        if let Some(i) = to.filter(|_| !self.pulled) {
            new |= self.pos.t != self.part(i);
            (self.pos.t, self.pos.k, self.pos.d) = (self.part(i), 340.0, 0.55);
        }
        new
    }

    pub fn grab(&mut self, x: f32) {
        self.pulled = true;
        self.pick = None;
        self.held.t = 1.0;
        (self.pos.k, self.pos.d) = (1500.0, 1.0);
        self.pull(x);
        if self.shown.t == 0.0 {
            self.pos.snap(self.pos.t);
        }
    }
    /// The knob follows the mouse, is drawn to the levels, and gives a little at both ends.
    pub fn pull(&mut self, x: f32) {
        if !self.pulled {
            return;
        }
        let p = (x - self.x) / self.w;
        let n = self.levels.len().saturating_sub(1) as f32;
        self.pos.t = if p < 0.0 || p > 1.0 || n == 0.0 {
            let end = if p < 0.5 { 0.0 } else { 1.0 };
            end + (10.0 / self.w) * ((p - end) * self.w / 60.0).tanh()
        } else {
            let u = p * n;
            let d = u - u.round();
            (u.round() + d.signum() * 0.5 * (2.0 * d.abs()).powf(1.7)) / n
        };
    }
    pub fn let_go(&mut self, now: f64) {
        self.held.t = 0.0;
        if std::mem::take(&mut self.pulled) && !self.levels.is_empty() {
            self.pick = Some((self.nearest(self.pos.t), now));
        }
    }
    /// The wheel: one notch is one level, up is more.
    pub fn turn(&mut self, by: f32, now: f64) {
        self.turned += by;
        let n = self.turned.trunc();
        self.turned -= n;
        if n == 0.0 || self.pulled || self.levels.is_empty() {
            return;
        }
        let from = self.pick.map(|p| p.0).or(self.at);
        let i = from.map_or(0, |i| (i as i32 + n as i32).clamp(0, self.levels.len() as i32 - 1) as usize);
        self.pick = Some((i, now + REST));
    }
    /// What the agent is to be told now: the session and its new level. A closed menu does not wait any longer.
    pub fn due(&mut self, now: f64, open: bool) -> Option<(String, String)> {
        if !open {
            (self.pulled, self.held.t) = (false, 0.0);
        }
        let (i, _) = self.pick.filter(|p| !open || p.1 <= now)?;
        self.pick = None;
        (self.at != Some(i)).then(|| (self.id.clone(), self.levels[i].clone()))
    }
    pub fn waits(&self) -> bool {
        self.pick.is_some()
    }
    /// On the highest level the light never quite rests.
    pub fn alive(&self) -> bool {
        self.levels.len() > 1 && self.shown.x > 0.5 && self.pos.x > 0.97
    }

    fn chance(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    /// `lively` is the strength of all motion.
    pub fn step(&mut self, dt: f32, lively: f32) -> bool {
        let from = self.pos.x;
        let mut m = self.pos.step(dt) | self.shown.step(dt) | self.held.step(dt) | self.kick.step(dt);
        let near = self.nearest(self.pos.x);
        if near != self.near && dt.is_finite() {
            self.burst = self.part(near);
            self.kick.snap(1.0);
            self.kick.t = 0.0;
            m = true;
            if self.pos.x > from && self.burst > 0.5 {
                for _ in 0..((self.burst - 0.4) * 24.0 * lively.min(2.0)) as usize {
                    let (a, v) = (self.chance() * std::f32::consts::TAU, 60.0 + 190.0 * self.chance());
                    let life = 0.35 + 0.4 * self.chance();
                    let (x, y) = (self.x + self.w * self.pos.x, self.cy);
                    self.sparks.push(Spark { x: x + a.cos() * KNOB * 0.4, y: y + a.sin() * KNOB * 0.4, vx: a.cos() * v, vy: a.sin() * v * 0.7, age: 0.0, life });
                }
            }
        }
        self.near = near;
        if !dt.is_finite() {
            self.sparks.clear();
        }
        for s in &mut self.sparks {
            s.age += dt;
            s.x += s.vx * dt;
            s.y += s.vy * dt;
            let slow = (-3.2 * dt).exp();
            (s.vx, s.vy) = (s.vx * slow, s.vy * slow);
        }
        self.sparks.retain(|s| s.age < s.life);
        m | !self.sparks.is_empty()
    }

    /// `r` is the row, `light` the strength of the light, `over` how far the mouse lights it up.
    pub fn draw(&self, b: &mut Batch, r: Rect, light: f32, lively: f32, now: f64, over: f32) {
        let o = self.shown.x.clamp(0.0, 1.0);
        let (x, cy, half) = (self.x + self.w * self.pos.x, self.cy, KNOB / 2.0);
        let base = Rect::new(r.x + 14.0, cy - GROOVE / 2.0, r.w - 28.0, GROOVE);
        // When the knob swings past an end, the groove gives way.
        let (left, right) = if o > 0.5 { (base.x.min(x - half), base.right().max(x + half)) } else { (base.x, base.right()) };
        b.boxed(Rect { x: left, w: right - left, ..base }, GROOVE / 2.0, veil(0.1));
        let e = self.pos.x.clamp(0.0, 1.0);
        let color = 0.24 + 0.76 * e;
        let tone = |c: u32, a: f32| -> Rgba { theme::pale(c, (a * o).clamp(0.0, 1.0), color) };
        let flash = self.kick.x.clamp(0.0, 1.0) * self.burst;
        let breath = if self.alive() { 1.0 + 0.09 * lively.min(1.0) * (now * 2.6).sin() as f32 } else { 1.0 };
        let s = light * (0.13 + 0.87 * e.powf(1.5)) * (1.0 + 0.45 * flash) * breath;

        // The light around the way that lies behind the knob, and around the knob itself.
        let at = |x: f32, w: f32, h: f32| Rect::new(x - w, cy - h, 2.0 * w, 2.0 * h);
        let long = (x - left).max(1.0);
        b.glow(at(x - long * 0.28, long * 0.62 + 20.0, 15.0 + 13.0 * e), tone(0x2e80ff, 0.62 * s), tone(0x1456ff, 0.34 * s), 0.4, 0.72, 0.1 * s * o);
        b.glow(at(x, 30.0 + 48.0 * e + 16.0 * flash, 20.0 + 26.0 * e + 8.0 * flash), tone(0x2e80ff, 0.9 * s), tone(0x1456ff, 0.5 * s), 0.34, 0.68, 0.14 * s * o);

        let way = Rect { x: left, w: long, ..base };
        b.fill(way, GROOVE / 2.0, theme::pale(0x2a7dff, 0.24 * o, 0.24), tone(0x2a7dff, 0.42 + 0.58 * e), 1.0);
        let hot = Rect::new(left + long * 0.3, cy - 1.5, long * 0.7, 3.0);
        b.fill(hot, 1.5, rgb(0xffffff, 0.0), rgb(0xffffff, 0.92 * e * e * o * (0.4 + 0.6 * light)), 2.2);
        for i in 0..self.levels.len() {
            let c = self.stop(i);
            if (c - x).abs() > half + 3.0 || o < 0.5 {
                b.boxed(Rect::new(c - 2.0, cy - 2.0, 4.0, 4.0), 2.0, if c < x && o > 0.5 { rgb(0xffffff, 0.5) } else { veil(0.3) });
            }
        }

        let kick = self.kick.x.clamp(0.0, 1.0);
        if flash > 0.01 {
            let d = KNOB + 46.0 * (1.0 - kick);
            b.framed(Rect::new(x - d / 2.0, cy - d / 2.0, d, d), d / 2.0, [0.0; 4], tone(0x9cc8ff, 0.8 * flash * kick), 1.0 + 1.5 * kick);
        }
        for q in &self.sparks {
            let k = 1.0 - q.age / q.life;
            let d = 2.0 + 5.0 * k;
            b.glow(Rect::new(q.x - d, q.y - d, 2.0 * d, 2.0 * d), rgb(0xffffff, k * o), tone(0x5b9dff, 0.9 * k), 0.3, 0.6, 0.12 * k * o);
        }

        // The faster it goes, the longer and flatter the knob.
        let d = KNOB + 1.5 * over + 2.5 * self.held.x + 3.0 * flash;
        let fast = (self.pos.speed().abs() * self.w / 2600.0).min(0.34) * lively.min(1.4);
        let (w, h) = (d * (1.0 + fast), d * (1.0 - 0.5 * fast));
        let q = Rect::new(x - w / 2.0, cy - h / 2.0, w, h);
        // It begins under the edge of the knob, so that no dark line stays between them.
        b.halo(q.inset(1.0), h / 2.0 - 1.0, 6.0 + 15.0 * e + 5.0 * flash, tone(0x4a96ff, 0.95 * s), -1.0, 0.0);
        let quiet = mix(ink(0x94949c, 1.0), theme::pale(0x86aef0, 1.0, 0.7), 0.35);
        let body = mix(quiet, if theme::light() { rgb(0xffffff, 1.0) } else { ink(0xffffff, 1.0) }, 0.1 + 0.9 * e);
        b.framed(q, h / 2.0, [body[0], body[1], body[2], o], tone(0x8fc0ff, 0.25 + 0.75 * e), 1.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lever(at: Option<usize>) -> Lever {
        let mut l = Lever::new();
        l.set("a", &["low", "medium", "high", "xhigh", "max"].map(String::from), at, Rect::new(0.0, 0.0, 400.0 + 2.0 * EDGE, 76.0));
        l
    }
    fn told(l: &mut Lever, now: f64) -> Option<String> {
        l.due(now, true).map(|d| d.1)
    }

    #[test]
    fn a_pull_ends_on_the_nearest_level() {
        let mut l = lever(Some(1));
        l.grab(EDGE + 100.0);
        l.pull(EDGE + 285.0);
        assert_eq!(told(&mut l, 1.0), None);
        // It is drawn to the level at 300.
        assert!(l.pos.t * 400.0 > 290.0 && l.pos.t * 400.0 < 300.0);
        l.let_go(1.0);
        assert_eq!((told(&mut l, 1.0).as_deref(), told(&mut l, 1.0)), (Some("xhigh"), None));
        // Far past the end it gives only a little.
        l.grab(EDGE + 900.0);
        assert!(l.pos.t > 1.0 && l.pos.t < 1.03);
        l.let_go(2.0);
        assert_eq!(told(&mut l, 2.0).as_deref(), Some("max"));
    }

    #[test]
    fn the_wheel_tells_only_the_last_level() {
        let mut l = lever(Some(1));
        l.turn(1.0, 0.0);
        l.turn(1.0, 0.2);
        assert_eq!(told(&mut l, 0.5), None);
        assert_eq!(told(&mut l, 0.7).as_deref(), Some("xhigh"));
        // Back to where it was: nothing to tell.
        l.turn(1.0, 1.0);
        l.turn(-1.0, 1.1);
        assert_eq!(told(&mut l, 9.0), None);
        // A closed menu tells at once.
        l.turn(9.0, 10.0);
        assert_eq!(l.due(10.0, false).map(|d| d.1).as_deref(), Some("max"));
        // A touchpad needs some way for one level.
        l.turn(0.4, 11.0);
        assert!(!l.waits());
    }

    #[test]
    fn a_closed_menu_forgets_the_pull() {
        let mut l = lever(None);
        l.grab(EDGE + 200.0);
        assert_eq!(l.due(1.0, false), None);
        l.let_go(1.0);
        assert_eq!(l.due(1.0, true), None);
    }

    #[test]
    fn it_swings_and_rests() {
        let mut l = lever(Some(0));
        l.at = Some(4);
        l.set("a", &l.levels.clone(), Some(4), Rect::new(0.0, 0.0, 400.0 + 2.0 * EDGE, 76.0));
        let (mut far, mut n, mut sparks) = (0f32, 0, 0);
        while l.step(0.008, 1.0) && n < 1000 {
            far = far.max(l.pos.x);
            sparks = sparks.max(l.sparks.len());
            n += 1;
        }
        assert!(far > 1.04 && far < 1.2 && n < 250 && sparks > 5, "{far} {n} {sparks}");
        // Without motion it jumps, and nothing flies.
        l.set("a", &l.levels.clone(), Some(0), Rect::new(0.0, 0.0, 400.0, 76.0));
        l.step(f32::INFINITY, 0.0);
        assert!(l.pos.x == 0.0 && l.sparks.is_empty() && !l.step(f32::INFINITY, 0.0));
    }
}
