//! Critically tuned springs. Everything that moves in the window is one of these.

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub x: f32,
    pub t: f32,
    v: f32,
    pub k: f32,
    d: f32,
    eps: f32,
}

impl Spring {
    /// For positions and sizes in pixels.
    pub fn px(x: f32, k: f32, d: f32) -> Self {
        Self { x, t: x, v: 0.0, k, d, eps: 0.03 }
    }
    /// For values between 0 and 1.
    pub fn unit(x: f32, k: f32, d: f32) -> Self {
        Self { x, t: x, v: 0.0, k, d, eps: 0.0006 }
    }
    pub fn snap(&mut self, x: f32) {
        self.x = x;
        self.t = x;
        self.v = 0.0;
    }
    /// Moves on by `dt` seconds. Returns true while it is still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.x == self.t && self.v == 0.0 {
            return false;
        }
        let c = 2.0 * self.d * self.k.sqrt();
        let n = (dt / 0.004).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as usize {
            self.v += (-self.k * (self.x - self.t) - c * self.v) * h;
            self.x += self.v * h;
        }
        if (self.x - self.t).abs() < self.eps && self.v.abs() < self.eps * 12.0 {
            self.snap(self.t);
        }
        true
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RectSpring {
    pub x: Spring,
    pub y: Spring,
    pub w: Spring,
    pub h: Spring,
}

impl RectSpring {
    pub fn new(r: Rect, k: f32, d: f32) -> Self {
        Self { x: Spring::px(r.x, k, d), y: Spring::px(r.y, k, d), w: Spring::px(r.w, k, d), h: Spring::px(r.h, k, d) }
    }
    pub fn to(&mut self, r: Rect) {
        self.x.t = r.x;
        self.y.t = r.y;
        self.w.t = r.w;
        self.h.t = r.h;
    }
    pub fn snap(&mut self, r: Rect) {
        self.x.snap(r.x);
        self.y.snap(r.y);
        self.w.snap(r.w);
        self.h.snap(r.h);
    }
    pub fn step(&mut self, dt: f32) -> bool {
        self.x.step(dt) | self.y.step(dt) | self.w.step(dt) | self.h.step(dt)
    }
    pub fn now(&self) -> Rect {
        Rect { x: self.x.x, y: self.y.x, w: self.w.x.max(1.0), h: self.h.x.max(1.0) }
    }
    pub fn goal(&self) -> Rect {
        Rect { x: self.x.t, y: self.y.t, w: self.w.t, h: self.h.t }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn inset(&self, i: f32) -> Self {
        Self::new(self.x + i, self.y + i, self.w - 2.0 * i, self.h - 2.0 * i)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn cut(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        Rect::new(x, y, (self.right().min(o.right()) - x).max(0.0), (self.bottom().min(o.bottom()) - y).max(0.0))
    }
}
