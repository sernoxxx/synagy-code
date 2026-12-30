//! The light: a sharp white core inside a thick blue glow that rises from the lower rim of a body.

use crate::gfx::{fade, rgb, Batch};
use crate::theme::{self, Tint};
use crate::spring::{Rect, Spring};

pub struct Light {
    /// How far inside the body `gx` begins.
    pub from: f32,
    /// Where along the rim, half its width, and how strong.
    pub gx: Spring,
    pub half: Spring,
    pub l: Spring,
    pub rest: f32,
    /// How far it flares: 0 stays at rest, 1 as designed.
    pub power: f32,
    /// Where it lies when nothing holds it up.
    base: f32,
    tint: Tint,
    until: f64,
}

impl Light {
    pub fn new(rest: f32, tint: Tint) -> Self {
        Self { from: 0.0, gx: Spring::px(0.0, 120.0, 0.95), half: Spring::px(200.0, 120.0, 0.95), l: Spring::unit(rest, 26.0, 1.0), rest, power: 1.0, base: rest, tint, until: 0.0 }
    }
    /// Flares up and sinks back to rest after `secs`.
    pub fn flare(&mut self, to: f32, now: f64, secs: f64) {
        if self.power < 0.01 {
            return;
        }
        self.l.k = 420.0;
        self.l.t = self.at(to);
        self.until = now + secs;
    }
    /// How bright `to` is with the power that is set.
    pub fn at(&self, to: f32) -> f32 {
        self.base + (to - self.base) * self.power
    }
    pub fn busy(&self) -> bool {
        self.until > 0.0
    }
    pub fn calm(&mut self, rest: f32) {
        self.rest = rest;
        if !self.busy() && self.l.t != rest {
            self.l.k = 40.0;
            self.l.t = rest;
        }
    }
    /// Returns whether it still moves.
    pub fn step(&mut self, now: f64, dt: f32) -> bool {
        if self.busy() && now > self.until {
            self.until = 0.0;
            self.l.k = 26.0;
            self.l.t = self.rest;
        }
        let m = self.gx.step(dt) | self.half.step(dt) | self.l.step(dt);
        m || self.busy()
    }
    fn parts(&self, strength: f32) -> Option<(f32, f32, f32)> {
        let l = self.l.x.clamp(0.0, 1.15);
        let st = strength * (l * 6.0).min(1.0);
        (st > 0.004).then_some((l, st, self.half.x.max(20.0)))
    }
    /// The glow around and below the body. Draw before the body.
    pub fn behind(&self, b: &mut Batch, r: Rect, radius: f32, strength: f32) {
        let Some((l, st, h)) = self.parts(strength) else { return };
        let glow = |c, a| theme::tint(self.tint, c, a);
        let (x, y) = (r.x + self.from + self.gx.x, r.bottom());
        let at = |w: f32, up: f32| Rect::new(x - w, y - up, 2.0 * w, 2.0 * up);
        let o = st * (0.1 + 0.9 * l).min(1.0);
        b.glow(at(h, 60.0 * (0.8 + 0.2 * l)), glow(0x2e80ff, o), glow(0x1456ff, 0.74 * o), 0.38, 0.72, 0.2 * o);
        let wide = ((h * 2.0 / r.w - 0.6) / 0.5).clamp(0.0, 1.0);
        b.halo(r, radius, 22.0, glow(0x1f74ff, 0.85 * st * l * wide), 0.38, 0.9);
        b.halo(r, radius, 6.0, glow(0x6fb0ff, 0.8 * st * l * wide), 0.42, 0.95);
        let o = st * (l * l).min(1.0);
        b.glow(at(h * 0.8, 15.0), glow(0xa9d0ff, o), glow(0x4a96ff, 0.9 * o), 0.38, 0.72, 0.34 * o);
    }
    /// The light inside the body.
    pub fn inside(&self, b: &mut Batch, r: Rect, radius: f32, strength: f32) {
        let Some((l, st, h)) = self.parts(strength) else { return };
        let glow = |c, a| theme::tint(self.tint, c, a);
        let o = st * (0.36 + 0.64 * l).min(1.0);
        b.lit(r, radius, self.from + self.gx.x, h * 0.9, 52.0 * (0.66 + 0.44 * l), 0.0, glow(0x96c8ff, 0.8 * o), glow(0x2878ff, 0.62 * o), 0.32, 0.68);
    }
    /// The rim: thick blue with the white core on top.
    pub fn rim(&self, b: &mut Batch, r: Rect, radius: f32, strength: f32) {
        let Some((l, st, h)) = self.parts(strength) else { return };
        let glow = |c, a| theme::tint(self.tint, c, a);
        let o = st * (0.45 + 0.55 * l).min(1.0);
        b.lit(r, radius, self.from + self.gx.x, h * 1.05, 46.0 * (0.7 + 0.35 * l), 2.0, glow(0x8fc4ff, o), glow(0x2a7dff, o), 0.42, 0.72);
        let o = st * (0.3 + 0.7 * l).min(1.0);
        b.lit(r, radius, self.from + self.gx.x, h * 0.62, 26.0 * (0.7 + 0.4 * l), 2.0, rgb(0xffffff, o), fade(glow(0xe6f0ff, 1.0), o), 0.46, 0.66);
    }
}
