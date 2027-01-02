//! Drawing. Everything is painted anew for each frame, and every painted button notes where it can be hit.

use crate::app::*;
use crate::check::Do;
use crate::gfx::{fade, mix, rgb, Rgba, Shine};
use crate::host::Status;
use crate::models::Extra;
use crate::icons;
use crate::lang::T;
use crate::links::{self, Link};
use crate::pictures;
use crate::safe::End;
use crate::session::{Role, Session};
use crate::settings::{Field, Hue, Page, Slide};
use crate::spring::{Rect, Spring};
use crate::term::{self, Screen};
use crate::theme::{self, ground, ink, on_accent, veil, Tint};
use crate::tiny;
use crate::tools::{Fit, Tool};
use crate::voice::{self, Voice};
use crate::web;
use crate::os;
use std::hash::{Hash, Hasher};

/// Writing in four strengths, and two tones of the accent.
pub fn t1() -> Rgba {
    ink(0xffffff, 1.0)
}
pub fn tx() -> Rgba {
    ink(0xe2e2e6, 1.0)
}
pub fn t2() -> Rgba {
    theme::quiet(0xb4b4bb)
}
pub fn t3() -> Rgba {
    theme::quiet(0x7f7f88)
}
pub fn blue() -> Rgba {
    theme::glow(theme::ACCENT, 1.0)
}
/// A light tone of the accent, for lines and writing. On a light background the accent itself is easier to see.
fn sky(c: u32) -> Rgba {
    if theme::light() { blue() } else { theme::glow(c, 1.0) }
}
pub const CLEAR: Rgba = [0.0; 4];
pub const RED: Rgba = rgb(0xff5148, 1.0);
/// Writing that warns.
fn warning() -> Rgba {
    rgb(if theme::light() { 0xc4261d } else { 0xff8a83 }, 1.0)
}
/// Stands for the colour of plain writing behind inverted text.
const WRITING: u32 = 0x0200_0000;

pub enum Row {
    Title(String),
    Note(String),
    Item { icon: Option<&'static str>, logo: Option<&'static str>, text: String, sub: String, right: String, tick: bool, act: Act },
    /// A key, and the field at its end: it says yes to it, takes it away again, or shows the others.
    Key { text: String, sub: String, end: End, act: Act, side: Act },
    Switch { logo: Option<&'static str>, text: String, on: bool, act: Act },
    /// A button of the bar at the bottom right, and whether it is shown.
    Tool(Tool),
    Choice { text: String, options: Vec<(String, Act, bool)> },
    Service(crate::limits::Limit),
    /// A command that runs, and since when.
    Run(String, i64),
    /// The effort of a session: all levels, and the one in use.
    Lever { id: String, levels: Vec<String>, at: Option<usize> },
    Slider { text: String, s: Slide },
    Paint { text: String, h: Hue },
    /// A colour with a page of its own.
    Color { text: String, h: Hue },
    /// All shades of a colour, and all hues.
    Picker(Hue),
    /// The colours of the terminal, one by one.
    Sixteen,
    /// The pictures to put behind the sessions.
    Walls,
    /// Leads to a page, and says what is set there.
    Go { text: String, logo: Option<&'static str>, value: String, page: Page },
    Input { text: String, f: Field, hint: String },
    /// A set of terminal colours.
    Dots { text: String, dots: [u32; 16], tick: bool, act: Act },
    Agent { logo: Option<&'static str>, text: String, sub: String, color: Option<u32>, act: Act },
}

pub fn item(icon: &'static str, text: &str, act: Act) -> Row {
    Row::Item { icon: Some(icon), logo: None, text: text.into(), sub: String::new(), right: String::new(), tick: false, act }
}

impl App {
    /// Text that ends with "…" where there is no more room for it. Returns its width.
    #[allow(clippy::too_many_arguments)]
    pub fn short(&mut self, x: f32, cy: f32, s: &str, max: f32, size: f32, weight: u16, c: Rgba) -> f32 {
        let s = self.t.fit(&self.b, s, max, size, weight);
        self.txt(x, cy, &s, size, weight, c)
    }
    pub fn txt(&mut self, x: f32, cy: f32, s: &str, size: f32, weight: u16, c: Rgba) -> f32 {
        self.t.draw(&self.g, &mut self.b, x, cy, s, size, weight, c)
    }
    pub fn mid(&mut self, cx: f32, cy: f32, s: &str, size: f32, weight: u16, c: Rgba) {
        let w = self.t.width(&self.b, s, size, weight);
        self.txt(cx - w / 2.0, cy, s, size, weight, c);
    }
    pub fn icon(&mut self, cx: f32, cy: f32, path: &'static str, size: f32, line: f32, c: Rgba) {
        self.t.icon(&self.g, &mut self.b, cx, cy, path, size, line, c);
    }
    /// How far the glass is there: 1 on, 0 off, and in between while it is switched.
    pub fn glassy(&self) -> f32 {
        self.glass_o.x.clamp(0.0, 1.0)
    }
    /// How far the text field has a frame of its own, the same way.
    pub fn framed(&self) -> f32 {
        self.frame_o.x.clamp(0.0, 1.0)
    }
    /// A plate of glass, darker for what has to be read well. `over` is how far the mouse lights it up.
    pub fn plate(&mut self, r: Rect, radius: f32, dark: f32, over: f32) {
        let (g, k, alpha) = (&self.cfg.glass, self.glassy(), self.b.alpha);
        if k == 0.0 {
            return;
        }
        self.b.alpha = alpha * k;
        let tint = theme::smoke((dark + 0.7 * g.tint).min(0.97) * (1.0 - 0.1 * over));
        let shine = mix(rgb(0xffffff, 1.0), theme::glow(0xbfd8ff, 1.0), 0.5);
        self.b.halo(r, radius, 18.0, theme::shade(0.5), -1.0, 0.0);
        self.b.glass(r, radius, tint, shine, 60.0 * g.bend, 1.0 + 0.6 * over);
        self.b.alpha = alpha;
    }
    /// The body of something: glass, or a plain surface with a line around it.
    pub fn body(&mut self, r: Rect, radius: f32, dark: f32, plain: Rgba, line: f32) {
        if self.glassy() < 1.0 {
            self.b.framed(r, radius, plain, veil(line), 1.0);
        }
        self.plate(r, radius, dark, 0.0);
    }
    pub fn hot(&mut self, r: Rect, act: Act) {
        let r = r.cut(&self.b.clip);
        if r.w > 0.0 && r.h > 0.0 {
            self.hits.push((r, act));
        }
    }
    /// How far a button is lit by the mouse, 0 to 1, moving softly.
    pub fn warm(&mut self, act: &Act) -> f32 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        format!("{act:?}").hash(&mut h);
        let on = self.hover.as_ref() == Some(act);
        let s = self.warm.entry(h.finish()).or_insert(Spring::unit(0.0, 520.0, 1.0));
        if s.t != on as u8 as f32 {
            s.t = on as u8 as f32;
            self.awake = true;
        }
        s.x
    }
    pub fn round(&mut self, cx: f32, cy: f32, d: f32, icon: &'static str, size: f32, act: Act) {
        let k = self.warm(&act);
        let r = Rect::new(cx - d / 2.0, cy - d / 2.0, d, d);
        self.b.boxed(r, d / 2.0, veil(0.09 * k));
        self.icon(cx, cy, icon, size, 1.9, mix(t3(), t1(), k));
        self.hot(r, act);
    }

    pub fn paint(&mut self) {
        self.b.start(self.w, self.h, self.scale);
        self.b.round = self.cfg.corners.clamp(0.0, 1.0);
        self.hits.clear();
        if self.bare {
            // Lies below everything else: whatever is empty at the top moves the window.
            let h = if self.narrow() { self.stage.y } else if self.big().is_empty() { HEAD } else { G };
            self.hot(Rect::new(0.0, 0.0, self.w, h), Act::Grip(None));
        }
        self.paint_wall();
        let (glass, there) = (self.cfg.glass.clone(), self.glassy());
        if there > 0.0 {
            // A picture shows through between the light, and without one there is the plain background.
            let (back, bright) = (fade(theme::back(), if self.wall_there() { 0.0 } else { 1.0 }), glass.backdrop * there * self.wall_light());
            self.b.backdrop(Rect::new(0.0, 0.0, self.w, self.h), back, theme::tint(Tint::Behind, 0x1e62ff, bright), theme::tint(Tint::Behind, 0x7fb0ff, 1.0), self.flow, self.shift());
            self.b.cut(glass.blur);
        }
        self.numbers = self.sessions.iter().filter(|s| !s.gone).map(|s| s.id().to_string()).collect();
        self.place_model();
        self.settle_field();
        let mut ss = std::mem::take(&mut self.sessions);
        for s in ss.iter_mut().filter(|s| s.m.x < 0.5) {
            self.pane(s);
        }
        self.dividers_();
        for s in ss.iter_mut().filter(|s| s.m.x >= 0.5) {
            self.pane(s);
        }
        self.b.free(self.w, self.h);
        if self.place_o.x > 0.01 {
            let r = self.place.now();
            self.b.alpha = self.place_o.x;
            self.b.halo(r, 22.0, 20.0, theme::glow(0x1e68ff, 0.5), -1.0, 0.0);
            self.b.lit(r, 22.0, r.w / 2.0, r.w * 0.7, r.h * 0.6, 0.0, theme::glow(0x1e68ff, 0.34), theme::glow(0x1446ff, 0.14), 0.5, 0.75);
            self.b.framed(r, 22.0, CLEAR, theme::glow(0x5b9dff, 1.0), 1.5);
            self.b.alpha = 1.0;
        }
        self.paint_field(&ss);
        self.sessions = ss;
        if self.narrow() {
            self.marks_row();
        }
        self.toolbar();
        self.gap();
        if self.sessions.is_empty() {
            self.nothing();
        }
        if there > 0.0 && (self.card.is_some() || self.view.is_some() || self.ghost.is_some() || self.note.is_some() || self.over_o.x > 0.01) {
            // Text lies behind what comes now, so it is blurred at least enough to read on top of it.
            self.b.cut(glass.blur.max(0.5));
        }
        self.paint_over();
        self.paint_card();
        self.paint_view();
        self.paint_check();
        self.paint_ghost();
        if let Some((n, _)) = self.note.clone() {
            let n = self.t.fit(&self.b, &n, self.w - 80.0, 15.0, 600);
            let w = self.t.width(&self.b, &n, 15.0, 600) + 36.0;
            // The visual check has its own buttons up there.
            let y = if self.check.is_some() { 76.0 } else { 16.0 };
            let r = Rect::new((self.stage.w - w).max(24.0) / 2.0, y, w, 40.0);
            self.body(r, 20.0, 0.4, ground(0x16181f, 0.97), 0.12);
            self.txt(r.x + 18.0, r.cy(), &n, 15.0, 600, t1());
        }
        let (x, y) = self.mouse;
        let h = match self.drag {
            Drag::None | Drag::Press { .. } => self.hit(x, y),
            Drag::Tool { t, .. } => Some(t.act()),
            _ => None,
        };
        if h != self.hover {
            self.hover = h;
            self.peek = true;
            self.awake = true;
        }
        let on = if let Some(Act::Body(id)) = &self.hover { Some(id.clone()) } else { None };
        self.find_over(on);
        let shine = Shine { lamp: (self.lamp.0.x, self.lamp.1.x), light: glass.shine };
        self.g.draw(&self.b, (self.w * self.scale).round() as u32, (self.h * self.scale).round() as u32, theme::back(), shine);
    }

    fn nothing(&mut self) {
        let (cx, cy) = (self.w / 2.0, self.h / 2.0 - 20.0);
        let (a, b) = match self.offline.as_deref() {
            Some(_) => (T::offline, T::empty_2),
            None if self.known => (T::empty, T::empty_2),
            None => return,
        };
        // The light behind the glass can be as bright as the writing, so that lies on a plate.
        let (more, l) = (self.offline.is_none(), self.lang);
        let w = self.t.width(&self.b, l.t(a), 22.0, 650).max(if more { self.t.width(&self.b, l.t(b), 15.0, 420) } else { 0.0 }) + 72.0;
        self.plate(Rect::new(cx - w / 2.0, cy - 40.0, w, if more { 104.0 } else { 80.0 }), 24.0, 0.4, 0.0);
        self.mid(cx, cy, l.t(a), 22.0, 650, t1());
        if more {
            self.mid(cx, cy + 32.0, l.t(b), 15.0, 420, t2());
        }
    }

    /// The gap beside the small sessions, with a grip to pull it.
    fn gap(&mut self) {
        if self.narrow() || self.small().is_empty() || matches!(self.drag, Drag::Pane { .. }) {
            return;
        }
        let k = if matches!(self.drag, Drag::Side { .. }) { 1.0 } else { self.warm(&Act::Side) };
        let r = Rect::new(self.w - self.side - 2.0 * G, 0.0, G, self.h);
        let (w, h) = (3.0 + k, 36.0 + 28.0 * k);
        self.b.boxed(Rect::new(r.cx() - w / 2.0, r.cy() - h / 2.0, w, h), w / 2.0, mix(veil(0.2), sky(0x4d97ff), k));
        self.hot(r.inset(-2.0), Act::Side);
    }

    fn dividers_(&mut self) {
        if self.narrow() || matches!(self.drag, Drag::Pane { .. }) {
            return;
        }
        self.b.free(self.w, self.h);
        for i in 0..self.dividers.len() {
            let (d, act) = (self.dividers[i].clone(), Act::Divider(i));
            let held = matches!(&self.drag, Drag::Divider { d: k, .. } if k.path == d.path && k.i == d.i);
            let k = if held { 1.0 } else { self.warm(&act) };
            let line = mix(ground(0x1f1f24, 1.0), theme::glow(0x4d97ff, 1.0), k);
            let r = if d.across { Rect::new(d.at.x - 0.5, d.at.y, 1.0 + k, d.at.h) } else { Rect::new(d.at.x, d.at.y - 0.5, d.at.w, 1.0 + k) };
            // Between plates of glass the gap is enough until the mouse is there.
            self.b.boxed(r, 0.0, fade(line, 1.0 - self.glassy() * (1.0 - k)));
            let hit = if d.across { Rect::new(d.at.x - 6.0, d.at.y, 13.0, d.at.h) } else { Rect::new(d.at.x, d.at.y - 6.0, d.at.w, 13.0) };
            self.hot(hit, act);
        }
    }

    // ── Sessions ──

    fn mark(&mut self, cx: f32, cy: f32, s: &Session, number: Option<usize>) {
        // It is a circle in any case, like the ring that turns around it.
        let round = std::mem::replace(&mut self.b.round, 1.0);
        self.mark_in(cx, cy, s, number);
        self.b.round = round;
    }
    fn mark_in(&mut self, cx: f32, cy: f32, s: &Session, number: Option<usize>) {
        let d = 28.0 * (0.4 + 0.6 * s.pop.x);
        let r = Rect::new(cx - d / 2.0, cy - d / 2.0, d, d);
        if let Some(n) = number {
            self.b.boxed(r, d / 2.0, veil(0.16));
            return self.mid(cx, cy, &n.to_string(), 15.0, 750, t1());
        }
        let name = s.agent();
        let logo = name.and_then(icons::logo).or(s.pane.agent.as_deref().and_then(icons::logo));
        let own = name.and_then(|n| self.color_of(n)).map(|c| rgb(c, 1.0));
        let ink = match s.status() {
            Status::Blocked => {
                let glow = |c, a| theme::tint(Tint::Asks, c, a);
                self.b.halo(r, d / 2.0, 7.0, glow(0x1e68ff, 0.95), -1.0, 0.0);
                self.b.framed(r, d / 2.0, glow(theme::ACCENT, 1.0), glow(0x9cc6ff, 1.0), 1.0);
                return self.mid(cx, cy, "?", 16.0, 750, theme::on_tint(Tint::Asks));
            }
            Status::Done => {
                self.b.boxed(r, d / 2.0, t1());
                return self.mid(cx, cy, "1", 15.0, 750, theme::back());
            }
            Status::Working => {
                let (c, c2) = self.ring_of(name);
                self.b.spinner(r, 2.0, (self.now / 1.5).fract() as f32, c, c2);
                own.unwrap_or(t1())
            }
            _ => {
                self.b.framed(r, d / 2.0, CLEAR, veil(0.13), 2.0);
                own.map_or(t3(), |c| fade(c, 0.75))
            }
        };
        match logo {
            Some(l) => self.icon(cx, cy, l, 13.0, 0.0, ink),
            None if s.id() == web::ID => self.icon(cx, cy, icons::BREAK, 15.0, 2.2, ink),
            None if name.is_none() => self.icon(cx, cy, icons::TERMINAL, 14.0, 2.4, ink),
            None => {
                let c = name.unwrap_or("?").chars().next().unwrap_or('?').to_uppercase().to_string();
                self.mid(cx, cy, &c, 13.0, 700, ink)
            }
        }
    }

    fn pane(&mut self, s: &mut Session) {
        let o = s.o.x.clamp(0.0, 1.0);
        if o < 0.01 {
            return;
        }
        let r = s.r.now();
        let id = s.id().to_string();
        let m = s.m.x.clamp(0.0, 1.0);
        let mine = self.focus.as_deref() == Some(&id);
        self.b.free(self.w, self.h);
        let body = if s.role == Role::Small { Act::Small(id.clone()) } else { Act::Body(id.clone()) };
        let head = if s.role == Role::Small { Act::Small(id.clone()) } else { Act::Head(id.clone()) };
        let grip = Act::Grip(Some(id.clone()));
        let mut over = self.warm(&body).max(self.warm(&head));
        if self.bare {
            over = over.max(self.warm(&grip));
        }
        let asking = self.ask_id.as_deref() == Some(&id);
        let glassy = self.glassy();
        // Without a frame the text field is the lower end of its session, and the light rises from there.
        let typing = s.field_o.x.clamp(0.0, 1.0) * (1.0 - m) * (1.0 - self.framed());
        let low = (self.field.now().h + G).min(r.h);
        let low = Rect::new(r.x, r.bottom() - low, r.w, low);
        let light = if mine { self.cfg.glow * typing } else { 0.0 };
        if mine {
            self.light.from = self.inset(&s.r.goal());
        }
        if glassy > 0.0 {
            // The large sessions are plates as well, only darker.
            self.b.alpha = o;
            if asking {
                self.ask.behind(&mut self.b, r, 24.0, self.cfg.glow * m * glassy);
            }
            self.light.behind(&mut self.b, low, 24.0, light * glassy);
            // Over a picture it is as dark as the settings of that want it, whatever the glass is tinted with.
            let tint = 0.7 * self.cfg.glass.tint;
            let dark = self.wall_cover((0.22 + 0.22 * (1.0 - m) + tint).min(0.97)) - tint;
            self.plate(r, 24.0, dark, over * m);
            if asking {
                self.ask.inside(&mut self.b, r, 24.0, self.cfg.glow * m * glassy);
            }
        }
        if glassy < 1.0 && self.wall_there() {
            self.b.alpha = o * (1.0 - glassy);
            self.b.boxed(r, 24.0, fade(theme::back(), self.wall_cover(0.0)));
        }
        if glassy < 1.0 && m > 0.01 {
            self.b.alpha = o * m * (1.0 - glassy);
            if asking {
                self.ask.behind(&mut self.b, r, 24.0, self.cfg.glow);
                self.b.boxed(r, 24.0, ground(0x050507, 1.0));
            }
            self.b.framed(r, 24.0, theme::card(over), veil(0.075), 1.0);
            if asking {
                self.ask.inside(&mut self.b, r, 24.0, self.cfg.glow);
            }
        }
        if typing > 0.01 {
            if glassy < 1.0 {
                self.b.alpha = o * (1.0 - glassy);
                self.light.behind(&mut self.b, low, 24.0, light);
                // A picture stays in sight: it is covered already.
                self.b.boxed(r, 24.0, fade(theme::back(), if self.wall_there() { 0.0 } else { 1.0 }));
            }
            self.b.alpha = o * typing;
            self.b.soft = [low.y - 30.0, low.y + 34.0, 0.0, 0.0];
            self.b.boxed(r, 24.0, veil(0.05 * self.cfg.field.fade.clamp(0.0, 2.0)));
            self.b.soft = [0.0; 4];
            self.b.alpha = o;
            self.light.inside(&mut self.b, low, 24.0, light);
        }
        self.b.alpha = o;
        self.hot(r, body);
        let head_h = HEAD - 4.0 * m;
        self.hot(Rect::new(r.x, r.y, r.w, head_h), head);

        // The text: the live terminal, or the folded text of the small card.
        self.b.clip = r.cut(&Rect::new(0.0, 0.0, self.w, self.h));
        let mut foot = 18.0;
        if m > 0.5 || (s.role == Role::Big && !mine) {
            foot = self.answers(s, r, if m > 0.5 { 14.0 } else { self.pad(&r) }, o);
            s.below = foot;
        }
        let shown = s.runs_o.x.clamp(0.0, 1.0);
        let line = m > 0.5 && r.h >= 110.0;
        if line && shown > 0.01 {
            self.b.alpha = o * m * shown;
            self.runs(s, r.x + 20.0, r.right() - 20.0, r.bottom() - foot - 4.0, true);
            foot += 28.0 * shown;
        }
        let site = self.pause.as_ref().filter(|_| id == web::ID).map(|p| (p.site, p.tex, p.shape, p.signing, p.quiet()));
        if let Some((_, tex, shape, signing, _)) = site {
            let page = self.page(&r);
            self.b.alpha = o;
            if tex > 0 && !signing {
                // While its size changes, the last picture has another shape than its place.
                let h = page.w * shape;
                self.b.picture(Rect { h: page.h.min(h), ..page }, 14.0, tex, o, [0.0, 0.0, 1.0, (page.h / h).min(1.0)]);
            } else {
                let t = self.t.fit(&self.b, self.lang.t(if signing { T::pause_signing } else { T::models_loading }), page.w - 20.0, 16.0, 500);
                self.mid(page.cx(), page.cy(), &t, 16.0, 500, t2());
            }
            if s.role == Role::Big {
                self.hot(page, Act::Web);
            }
        } else if m > 0.02 {
            self.small_text(s, r, foot, o * m);
        }
        if m < 0.98 && site.is_none() {
            self.large_text(s, r, o * (1.0 - m), mine);
        }
        self.b.soft = [0.0; 4];
        self.b.alpha = o;
        self.shots(s, r, foot, mine);
        if m < 0.5 {
            self.answers_bar(s, r, o * (1.0 - m));
        }

        // Head
        let left = r.x + 14.0 + 14.0 + (self.pad(&r) - 14.0).max(0.0) * (1.0 - m);
        let cy = r.y + head_h / 2.0;
        let n = self.sessions_number(&id);
        self.mark(left, cy, s, n);
        let k = if s.role == Role::Small { 0.0 } else { 1.0 };
        let buttons = 36.0 + 36.0 * k;
        let hover = over.max(self.warm(&Act::Away(id.clone()))).max(self.warm(&Act::AskClose(id.clone())));
        let room = r.right() - left - 26.0 - 14.0 - if hover > 0.05 { buttons } else { 0.0 };
        let name = self.t.fit(&self.b, &s.name, room * 0.62, 15.0, 650);
        let c = if m > 0.5 { tx() } else if mine { t1() } else { t3() };
        let w = self.txt(left + 24.0, cy, &name, 15.0, 650, c);
        if self.bare && s.role != Role::Hidden && r.y <= self.stage.y + G {
            // The name moves the session, the rest of the line moves the window.
            let from = left + 24.0 + w + 8.0;
            self.hot(Rect::new(from, r.y, r.right() - from, head_h), grip);
        }
        let st = s.state(self.lang);
        // What runs stands at the right, and always leaves room for the buttons there, so that nothing jumps.
        let mut room = room;
        let mut right = r.right() - 20.0 - buttons;
        if let Some((site, _, _, _, quiet)) = site {
            self.b.alpha = o;
            let mut x = right - 8.0;
            self.round(x, cy, 36.0, if quiet { icons::MUTE } else { icons::SPEAKER }, 17.0, Act::Hush);
            // A small one has only room for its name and the sound.
            if k > 0.0 && r.w > 560.0 {
                x -= 36.0;
                self.round(x, cy, 36.0, icons::BACK, 16.0, Act::WebBack);
                for (i, s) in web::SITES.iter().enumerate().rev() {
                    x -= 38.0;
                    let act = Act::Site(i);
                    let warm = self.warm(&act);
                    let c = Rect::new(x - 17.0, cy - 17.0, 34.0, 34.0);
                    self.b.boxed(c, 17.0, veil(if i == site { 0.14 } else { 0.09 * warm }));
                    self.icon(x, cy, icons::logo(s.logo).unwrap_or(icons::BREAK), 15.0, 0.0, if i == site { t1() } else { mix(t3(), t1(), warm) });
                    self.hot(c, act);
                }
                let t = self.lang.t(T::pause_sign);
                let (tw, act) = (self.t.width(&self.b, t, 14.0, 500), Act::SignIn);
                if x - 34.0 - tw > left + 24.0 + w + 10.0 {
                    let warm = self.warm(&act);
                    let c = Rect::new(x - 36.0 - tw, cy - 17.0, tw + 14.0, 34.0);
                    self.txt(c.x + 7.0, cy, t, 14.0, 500, mix(t3(), t1(), warm));
                    self.hot(c, act);
                }
            }
        }
        if let Some(f) = s.full.filter(|_| self.cfg.context && k > 0.0 && r.w > 420.0) {
            self.b.alpha = o * (1.0 - m);
            right -= self.fullness(&id, f, right, cy) + 14.0;
            self.b.alpha = o;
            room = room.min(right - left - 24.0);
        }
        if !line && !s.runs.is_empty() {
            let from = left + 24.0 + w + 10.0 + self.t.width(&self.b, &st, 14.0, 420).min(130.0) + 26.0;
            self.b.alpha = o * shown;
            let x = self.runs(s, from, right, cy, false);
            self.b.alpha = o;
            room = room.min(x - 14.0 - left - 24.0);
        }
        let st = self.t.fit(&self.b, &st, (room - w - 10.0).max(0.0), 14.0, 420);
        if st.chars().count() > 1 {
            self.txt(left + 24.0 + w + 10.0, cy + 0.5, &st, 14.0, 420, if s.asks() { sky(0x7db4ff) } else { t3() });
        }
        if hover > 0.02 && matches!(self.drag, Drag::None | Drag::Press { .. }) {
            self.b.alpha = o * hover;
            let x = r.right() - 10.0 - 18.0;
            self.round(x, cy, 36.0, icons::X, 16.0, Act::AskClose(id.clone()));
            if k > 0.0 && self.sessions_known() > 1 {
                self.round(x - 36.0, cy, 36.0, icons::AWAY, 16.0, Act::Away(id.clone()));
            }
        }
        self.b.free(self.w, self.h);
        if asking && m > 0.01 {
            self.b.alpha = o * m;
            self.ask.rim(&mut self.b, r, 24.0, self.cfg.glow);
        }
        if typing > 0.01 {
            self.b.alpha = o;
            self.light.rim(&mut self.b, low, 24.0, light);
        }
        self.b.alpha = 1.0;
    }
    /// The bar beside the session in focus. Every piece of it is a question with its answer, and the one that is being
    /// read is white.
    fn answers_bar(&mut self, s: &Session, r: Rect, o: f32) {
        let (Some((at, bar)), k) = (self.bar_of(s), s.bar_o.x.clamp(0.0, 1.0)) else { return };
        if k < 0.01 {
            return;
        }
        let held = matches!(&self.drag, Drag::Bar(id) if id == s.id());
        // A plain shell has no pieces to fill. There a light part shows the place, as on any scroll bar.
        let plain = s.parts.is_empty().then(|| {
            let (first, h) = (s.glide.map_or(s.first as f32, |g| g.x), (at.h * s.end as f32 / (s.place.above + s.end).max(1) as f32).max(22.0));
            (at.y + (at.h - h) * (first / s.place.above.max(1) as f32).clamp(0.0, 1.0), h)
        });
        let mut shown = None;
        for (i, p) in bar.pieces.iter().enumerate() {
            let act = Act::Part(s.id().into(), i);
            let warm = self.warm(&act);
            let over = self.hover.as_ref() == Some(&act);
            // It grows while it comes out, and a little more under the mouse.
            let w = 3.0 + 3.0 * k + 2.0 * warm;
            let q = Rect::new(at.x - w / 2.0, p.y, w, p.h);
            self.b.alpha = o * k;
            self.b.boxed(q, w / 2.0, veil(0.2 + 0.25 * warm));
            // On its way to another piece the light leaves the one at the same time as it fills the other.
            let (a, b) = ((s.lit.x - i as f32).clamp(0.0, 1.0), (s.lit.x + 1.0 - i as f32).clamp(0.0, 1.0));
            if b - a > 0.002 {
                // With hundreds of questions a piece is thinner than a line, but its light still has to be seen.
                let more = (6.0 - p.h).max(0.0) * (b - a) / 2.0;
                let (y, h) = plain.unwrap_or((p.y + p.h * a - more, p.h * (b - a) + more * 2.0));
                let l = Rect::new(q.x, y, w, h);
                self.b.boxed(l, (w / 2.0).min(l.h / 2.0), t1());
            }
            if self.focus.as_deref() == Some(s.id()) {
                self.hot(Rect::new(at.x - 14.0, p.y - 1.5, r.right() - at.x + 14.0, p.h + 3.0), act);
            }
            if over && !held {
                shown = Some((*p, warm));
            }
        }
        if held {
            shown = self.reads(s, &bar).map(|i| (bar.pieces[i], 1.0));
        }
        // The words of the question, beside its piece.
        if let Some((p, q)) = shown.and_then(|(p, k)| Some((p, (p.part?, k)))) {
            let Some(part) = s.parts.get(q.0) else { return };
            self.b.alpha = o * q.1;
            let n = format!("{}/{}", q.0 + 1, s.parts.len());
            let nw = self.t.width(&self.b, &n, 13.0, 600);
            let text = self.t.fit(&self.b, &part.2, (r.w * 0.5).min(440.0), 14.0, 420);
            let w = self.t.width(&self.b, &text, 14.0, 420) + nw + 38.0;
            let y = (p.y + p.h / 2.0 - 17.0).clamp(at.y, (at.bottom() - 34.0).max(at.y));
            let c = Rect::new(at.x - 22.0 - w, y, w, 34.0);
            self.body(c, 17.0, 0.5, ground(0x16181f, 0.97), 0.12);
            self.txt(c.x + 14.0, c.cy(), &n, 13.0, 600, t3());
            self.txt(c.x + 24.0 + nw, c.cy(), &text, 14.0, 420, t1());
        }
        self.b.alpha = o;
    }

    /// How full the memory of an agent is: a ring and the share, and under the mouse the tokens. Returns its width.
    fn fullness(&mut self, id: &str, f: crate::context::Full, right: f32, cy: f32) -> f32 {
        let act = Act::Full(id.into());
        let k = self.warm(&act);
        let (p, high) = (f.percent(), f.percent() >= 80);
        let (short, long) = (format!("{p} %"), f.tokens().unwrap_or(format!("{p} %")));
        let (a, b) = (self.t.width(&self.b, &short, 13.5, 600), self.t.width(&self.b, &long, 13.5, 600));
        let w = a + (b - a) * k.clamp(0.0, 1.0);
        let x = right - w;
        let (old, c) = (self.b.alpha, if high { warning() } else { mix(t3(), t1(), k) });
        self.b.ring(Rect::new(x - 23.0, cy - 8.0, 16.0, 16.0), 2.0, p as f32 / 100.0, if high { rgb(0xff5148, 1.0) } else { mix(t2(), theme::glow(0x3d8bff, 1.0), k) }, veil(0.14));
        for (t, o) in [(&short, 1.0 - k), (&long, k)] {
            if o > 0.02 {
                self.b.alpha = old * o.clamp(0.0, 1.0);
                self.txt(x, cy, t, 13.5, 600, c);
            }
        }
        self.b.alpha = old;
        self.hot(Rect::new(x - 28.0, cy - 14.0, w + 34.0, 28.0), act);
        w + 23.0
    }
    // While sessions are being painted they are out of `self`, so these two use the order instead.
    fn sessions_number(&self, id: &str) -> Option<usize> {
        self.mods.alt_key().then(|| self.numbers.iter().position(|n| n == id)).flatten().map(|i| i + 1)
    }
    fn sessions_known(&self) -> usize {
        self.numbers.len()
    }

    /// The commands that an agent has running, each with its time, between `from` and `to`. Those that find no room
    /// are counted. With `whole` they take the whole width, otherwise they stand at the right. Returns their left edge.
    fn runs(&mut self, s: &Session, from: f32, to: f32, cy: f32, whole: bool) -> f32 {
        const TIME: f32 = 54.0;
        const REST: f32 = 21.0 + 8.0 + TIME;
        let now = crate::limits::now();
        let act = Act::Runs(s.id().into());
        let k = if whole { 0.0 } else { self.warm(&act) };
        let n = s.runs.len();
        let more = |left: usize| if left > 0 { 30.0 } else { 0.0 };
        // First the widths, then the place.
        let mut ws: Vec<f32> = vec![];
        for (i, q) in s.runs.iter().enumerate() {
            let used: f32 = ws.iter().map(|w| w + REST + 20.0).sum();
            let free = to - from - used - REST - more(n - i - 1);
            let want = self.t.width(&self.b, &q.label, 13.5, 420);
            let w = if whole { free } else { want.min(250.0) };
            if i > 0 && (whole || w > free) {
                break;
            }
            ws.push(w.min(free).max(0.0));
        }
        let rest = n - ws.len();
        let all = ws.iter().map(|w| w + REST).sum::<f32>() + 20.0 * ws.len().saturating_sub(1) as f32 + more(rest);
        let start = (to - all).max(from.min(to - all));
        if !whole {
            let q = Rect::new(start - 13.0, cy - 16.0, all + 26.0, 32.0);
            self.b.boxed(q, 16.0, veil(0.055 + 0.06 * k));
            self.hot(q, act);
        }
        let mut x = start;
        for (q, w) in s.runs.iter().zip(&ws) {
            self.icon(x + 6.5, cy, icons::TERMINAL, 13.0, 2.0, t3());
            if *w > 24.0 {
                let l = self.t.fit(&self.b, &q.label, *w, 13.5, 420);
                self.txt(x + 21.0, cy, &l, 13.5, 420, mix(t2(), t1(), k));
            }
            let t = crate::runs::long(now - q.since);
            x += w + REST;
            let tw = self.t.width(&self.b, &t, 13.5, 600);
            self.txt(x - tw, cy, &t, 13.5, 600, t1());
            x += 20.0;
        }
        if rest > 0 {
            let t = format!("+{rest}");
            let w = self.t.width(&self.b, &t, 13.5, 600);
            self.txt(start + all - w, cy, &t, 13.5, 600, t3());
        }
        start - if whole { 0.0 } else { 13.0 }
    }

    /// Answer buttons at the foot of a session. Returns the height they take.
    fn answers(&mut self, s: &Session, r: Rect, pad: f32, o: f32) -> f32 {
        let Some(q) = s.asked() else { return 18.0 };
        let mut list = q.list.iter().map(|c| (c.n, c.text.clone())).collect::<Vec<_>>();
        // The terminal does not show what a program asks, so it stands here. Without room for all of it there are no
        // buttons, and a click opens the session.
        let asks = !s.requests.is_empty();
        let mut words: Vec<(String, bool)> = vec![];
        // Nothing of it may reach into the head.
        let room = r.h - HEAD - 2.0;
        if asks {
            for (t, first) in std::iter::once((&self.ask_title(q), true)).chain(q.about.iter().map(|a| (a, false))) {
                words.extend(self.t.wrap(&self.b, t, r.w - 2.0 * pad, 14.0, if first { 600 } else { 420 }).into_iter().map(|l| (l, first)));
            }
            let lines = |used: f32| (((room - used) / 21.0).max(0.0) as usize).min(8);
            let mut max = lines(if list.is_empty() { 0.0 } else { 46.0 });
            if words.len() > max {
                list.clear();
                max = lines(0.0);
            }
            if words.len() > max {
                words.truncate(max);
                if let Some(l) = words.last_mut() {
                    l.0 = self.t.fit(&self.b, &format!("{} …", l.0), r.w - 2.0 * pad, 14.0, if l.1 { 600 } else { 420 });
                }
            }
        } else if room < 38.0 {
            list.clear();
        }
        if list.is_empty() && words.is_empty() {
            return 18.0;
        }
        // Without words the terminal shows the question, so some of it stays in sight.
        let max = ((room - if asks { 21.0 * words.len() as f32 } else { 34.0 }) / 46.0).max(1.0) as usize;
        let flow = self.flow(&list, r.w - 2.0 * pad);
        let rows = flow.last().map_or(0, |f| f.1 as usize + 1).min(max);
        let h = (rows as f32 * 46.0 - 8.0).max(0.0);
        let top = r.bottom() - h - 14.0;
        // Answers without room are counted. Nobody shall think that the ones in sight are all.
        let mut shown: Vec<_> = flow.into_iter().filter(|f| (f.1 as usize) < rows).collect();
        let mut rest = None;
        while shown.len() < list.len() {
            let more = format!("+{}", list.len() - shown.len());
            let (mw, room) = (self.t.width(&self.b, &more, 15.0, 600) + 32.0, r.w - 2.0 * pad);
            let last = shown.len().wrapping_sub(1);
            let Some((x, row, w, text)) = shown.last_mut() else { break };
            if *x + *w + 8.0 + mw > room && *x > 0.0 {
                shown.pop();
                continue;
            }
            if *x + *w + 8.0 + mw > room {
                *w = room - 8.0 - mw;
                *text = self.t.fit(&self.b, &list[last].1, room - 40.0 - mw, 15.0, 600);
            }
            rest = Some((*x + *w + 8.0, *row, mw, more));
            break;
        }
        self.b.alpha = o;
        let over = if words.is_empty() { 0.0 } else { 21.0 * words.len() as f32 + 8.0 };
        for (i, (l, first)) in words.iter().enumerate() {
            self.txt(r.x + pad, top - over + 10.0 + 21.0 * i as f32, l, 14.0, if *first { 600 } else { 420 }, if *first { t1() } else { t2() });
        }
        for (i, (x, row, w, text)) in shown.into_iter().enumerate() {
            self.answer_button(Rect::new(r.x + pad + x, top + row * 46.0, w, 38.0), &text, i == 0, Act::Answer(s.id().into(), list[i].0));
        }
        if let Some((x, row, w, text)) = rest {
            self.answer_button(Rect::new(r.x + pad + x, top + row * 46.0, w, 38.0), &text, false, Act::Small(s.id().into()));
        }
        h + over + 26.0
    }
    pub fn answer_button(&mut self, r: Rect, text: &str, first: bool, act: Act) {
        let k = self.warm(&act);
        let (fill, ink) = if first { (mix(t1(), sky(0xdbe8ff), k), theme::back()) } else { (veil(0.1 + 0.09 * k), t1()) };
        self.b.boxed(r, 19.0, fill);
        self.mid(r.cx(), r.cy(), text, 15.0, 600, ink);
        self.hot(r, act);
    }

    fn small_text(&mut self, s: &mut Session, r: Rect, foot: f32, o: f32) {
        let (size, cw, ch, base) = self.cell(true);
        let goal = s.r.goal();
        let shots = if s.shots.is_empty() || goal.w < 260.0 { 0.0 } else { 106.0 };
        let cols = if s.role == Role::Small { ((goal.w - 40.0 - shots) * self.scale / cw) as usize } else { s.small_cols };
        if cols != s.small_cols || s.small.cols == 0 {
            s.small_cols = cols.max(8);
            s.small = term::small(&s.source, s.small_cols, s.question.is_none());
        }
        s.small.ground = s.source.ground.filter(|_| s.pane.agent.is_some());
        self.b.alpha = o;
        self.b.soft = [r.y + 46.0, r.y + 70.0, r.bottom() - foot + 2.0, r.bottom() - foot + 16.0];
        let top = (r.bottom() - foot + s.small_off.x) * self.scale - s.small.rows as f32 * ch;
        self.grid(&s.small, (r.x + 20.0) * self.scale, top, (size, cw, ch, base), s.small.rows, None, false, &[], None);
    }

    fn large_text(&mut self, s: &mut Session, r: Rect, o: f32, mine: bool) {
        let cell = self.cell(false);
        let (_, cw, ch, _) = cell;
        self.b.alpha = o * if mine || s.role != Role::Big { 1.0 } else { 0.8 };
        let top = self.text_top(s, ch / self.scale);
        self.b.soft = [r.y + 40.0, r.y + if s.bare() { 52.0 } else { 72.0 }, 0.0, 0.0];
        if !s.bare() {
            // It fades away before the text field, and earlier where the text goes on below.
            let end = self.text_end(s);
            let far = 64.0 * self.cfg.field.fade.clamp(0.0, 2.0) * (1.0 - self.framed());
            self.b.soft[2] = end + 2.0 - far * s.more_o.x.clamp(0.0, 1.0);
            self.b.soft[3] = end + 22.0;
        }
        let x = (r.x + self.pad(&r)) * self.scale;
        let y = (top * self.scale).round();
        let sel = self.select.as_ref().filter(|q| q.id == s.id()).map(|q| if q.a <= q.b { (q.a, q.b) } else { (q.b, q.a) });
        let links = links::find(s.shown(), s.end.max(1));
        let over = self.over.clone().filter(|o| o.0 == s.id() && links.contains(&o.1)).map(|o| o.1);
        self.grid(s.shown(), x, y, cell, s.end.max(1), sel, s.pane.agent.is_none(), &links, over.as_ref());
        if s.bare() && s.screen.cursor_on && mine {
            let (cx, cy) = s.screen.cursor;
            let px = [x + cx as f32 * cw, y + cy as f32 * ch, cw, ch];
            if self.window_focus {
                self.b.cell_corner(px, 3.0 * self.scale, theme::glow(0x5b9dff, 1.0), 1.5 * self.scale);
                self.b.cell(px, theme::glow(0x2f80ff, 0.45));
            } else {
                self.b.cell_corner(px, 3.0 * self.scale, t3(), self.scale);
            }
        }
    }

    /// Paints terminal cells in real pixels. What a click opens looks like it, and `over` is the link under the mouse.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn grid(&mut self, s: &Screen, x0: f32, y0: f32, (size, cw, ch, base): (f32, f32, f32, f32), rows: usize, sel: Option<((i32, i32), (i32, i32))>, plain: bool, links: &[Link], over: Option<&Link>) {
        let clip = self.b.clip;
        let (top, low) = (clip.y * self.scale, clip.bottom() * self.scale);
        let now = self.now as f32;
        let glow = self.cfg.glow;
        let power = self.cfg.motion.strength;
        // An agent that fills the whole screen with a colour of its own would cover the window, so that one is left out.
        let ground = s.ground.filter(|_| !plain);
        if let Some(l) = over {
            self.link_light(l, x0, y0, cw, ch);
        }
        for r in 0..rows.min(s.rows) {
            let y = y0 + r as f32 * ch;
            if y + ch < top || y > low {
                continue;
            }
            let row = s.row(r);
            // Backgrounds first, joined into runs.
            let mut c = 0;
            while c < s.cols {
                let bg = |c: usize| if row[c].at & term::INVERSE != 0 { if row[c].fg == term::DEFAULT { WRITING } else { row[c].fg } } else { row[c].bg };
                let (b, a) = (bg(c), c);
                while c < s.cols && bg(c) == b {
                    c += 1;
                }
                if b != term::DEFAULT && b != 0 && Some(b) != ground {
                    self.b.cell([x0 + a as f32 * cw, y, (c - a) as f32 * cw, ch], if b == WRITING { tx() } else { rgb(theme::cell(b), 1.0) });
                }
            }
            if let Some((a, b)) = sel.filter(|(a, b)| (a.0..=b.0).contains(&(r as i32))) {
                let from = if r as i32 == a.0 { a.1.max(0) as f32 } else { 0.0 };
                let to = if r as i32 == b.0 { (b.1.max(0) as f32).min(s.cols as f32) } else { s.cols as f32 };
                if to > from {
                    self.b.cell([x0 + from * cw, y, (to - from) * cw, ch], theme::glow(0x1a6dff, 0.45));
                }
            }
            let here: Vec<&Link> = links.iter().filter(|l| l.parts.iter().any(|p| p.0 == r)).collect();
            for (c, q) in row.iter().enumerate() {
                let link = here.iter().find(|l| l.has(r, c));
                if q.at & term::TAIL != 0 || (q.c == ' ' && link.is_none() && q.at & (term::UNDER | term::STRIKE) == 0) {
                    continue;
                }
                let mut col = if q.at & term::INVERSE != 0 { if q.bg == term::DEFAULT { theme::back() } else { rgb(theme::cell(q.bg), 1.0) } } else if q.fg == term::DEFAULT {
                    // Dark writing on a strong colour would be hard to read.
                    if theme::light() && q.bg != term::DEFAULT { theme::on(theme::cell(q.bg)) } else { tx() }
                } else { rgb(theme::cell(q.fg), 1.0) };
                let lit = link.is_some_and(|l| Some(*l) == over);
                if link.is_some() && q.at & term::INVERSE == 0 {
                    col = if lit { mix(theme::link(), t1(), 0.35) } else { theme::link() };
                } else if q.at & term::DIM != 0 {
                    col[3] *= 0.6;
                }
                let x = x0 + c as f32 * cw;
                let wide = if q.at & term::WIDE != 0 { 2.0 * cw } else { cw };
                let age = now - q.born;
                if age < 0.0 {
                    continue;
                }
                if age < 0.85 && !plain {
                    let k = age / 0.85;
                    let a = (k / 0.22).min(1.0);
                    let shine = if k < 0.22 { a } else { let z = (k - 0.22) / 0.78; (1.0 - z) * (1.0 - z) };
                    let shine = (shine * power).min(1.0);
                    if glow > 0.0 {
                        self.t.mono(&self.g, &mut self.b, x, y + base, q.c, false, size, wide, theme::glow(0x1f74ff, 0.95 * shine * glow), (4.0 * self.scale) as u8);
                        self.t.mono(&self.g, &mut self.b, x, y + base, q.c, false, size, wide, theme::glow(0x8cc0ff, 0.8 * shine * glow), (1.6 * self.scale).max(1.0) as u8);
                    }
                    col = fade(mix(col, t1(), shine), a);
                }
                if q.c != ' ' && !self.line_art(q.c, x, y, wide, ch, col) {
                    self.t.mono(&self.g, &mut self.b, x, y + base, q.c, q.at & term::BOLD != 0, size, wide, col, 0);
                }
                let line = (self.scale * 1.2).round().max(1.0);
                if q.at & term::UNDER != 0 || link.is_some() {
                    self.b.cell([x, y + base + line * 1.6, wide, if lit { 2.0 * line } else { line }], fade(col, if link.is_none() { 0.8 } else if lit { 1.0 } else { 0.55 }));
                }
                if q.at & term::STRIKE != 0 {
                    self.b.cell([x, y + base - size * 0.3, wide, line], col);
                }
            }
        }
    }

    /// Frames and blocks are drawn as shapes so that they join without gaps.
    fn line_art(&mut self, c: char, x: f32, y: f32, w: f32, h: f32, col: Rgba) -> bool {
        let t = self.scale.round().max(1.0) * if matches!(c, '━' | '┃' | '┏' | '┓' | '┗' | '┛' | '╹') { 2.0 } else { 1.0 };
        let (mx, my) = ((x + w / 2.0 - t / 2.0).round(), (y + h / 2.0 - t / 2.0).round());
        // up, right, down, left
        let arms = match c {
            '─' | '━' => (0, 1, 0, 1),
            '│' | '┃' => (1, 0, 1, 0),
            '┌' | '╭' | '┏' => (0, 1, 1, 0),
            '┐' | '╮' | '┓' => (0, 0, 1, 1),
            '└' | '╰' | '┗' => (1, 1, 0, 0),
            '┘' | '╯' | '┛' => (1, 0, 0, 1),
            '├' => (1, 1, 1, 0),
            '┤' => (1, 0, 1, 1),
            '┬' => (0, 1, 1, 1),
            '┴' => (1, 1, 0, 1),
            '┼' => (1, 1, 1, 1),
            '╹' => (1, 0, 0, 0),
            '\u{2580}'..='\u{259f}' => {
                let (hw, hh) = ((w / 2.0).round(), (h / 2.0).round());
                let n = c as u32 - 0x2580;
                let mut part = |x0: f32, y0: f32, w0: f32, h0: f32, a: f32| self.b.cell([x + x0, y + y0, w0, h0], fade(col, a));
                match n {
                    0 => part(0.0, 0.0, w, hh, 1.0),
                    1..=8 => {
                        let k = (h * n as f32 / 8.0).round().max(1.0);
                        part(0.0, h - k, w, k, 1.0)
                    }
                    9..=15 => part(0.0, 0.0, (w * (16 - n) as f32 / 8.0).round().max(1.0), h, 1.0),
                    16 => part(hw, 0.0, w - hw, h, 1.0),
                    17..=19 => part(0.0, 0.0, w, h, (n - 16) as f32 / 4.0),
                    20 => part(0.0, 0.0, w, (h / 8.0).round().max(1.0), 1.0),
                    21 => part(w - (w / 8.0).round().max(1.0), 0.0, (w / 8.0).round().max(1.0), h, 1.0),
                    _ => {
                        // Quarters: upper left, upper right, lower left, lower right.
                        let q = [0b0010, 0b0001, 0b1000, 0b1011, 0b1001, 0b1110, 0b1101, 0b0100, 0b0110, 0b0111][n as usize - 22];
                        if q & 8 != 0 {
                            part(0.0, 0.0, hw, hh, 1.0);
                        }
                        if q & 4 != 0 {
                            part(hw, 0.0, w - hw, hh, 1.0);
                        }
                        if q & 2 != 0 {
                            part(0.0, hh, hw, h - hh, 1.0);
                        }
                        if q & 1 != 0 {
                            part(hw, hh, w - hw, h - hh, 1.0);
                        }
                    }
                }
                return true;
            }
            _ => return false,
        };
        if arms.0 == 1 {
            self.b.cell([mx, y, t, my - y + t], col);
        }
        if arms.2 == 1 {
            self.b.cell([mx, my, t, y + h - my], col);
        }
        if arms.1 == 1 {
            self.b.cell([mx, my, x + w - mx, t], col);
        }
        if arms.3 == 1 {
            self.b.cell([x, my, mx - x + t, t], col);
        }
        true
    }

    fn shots(&mut self, s: &mut Session, r: Rect, foot: f32, mine: bool) {
        if s.shots.is_empty() {
            return;
        }
        let small = s.role == Role::Small;
        let (_, _, ch, _) = self.cell(false);
        let ch = ch / self.scale;
        let pad = if small { 14.0 } else { self.pad(&r) };
        let bw = if small { 92.0 } else { self.shot_width(r.w) };
        let low = if small { r.bottom() - foot } else if mine { self.field.now().y - 18.0 } else { r.bottom() - foot };
        let top = self.text_top(s, ch);
        let mut under = low;
        for q in s.shots.iter_mut().rev() {
            let pic = self.pics.get(&q.path).and_then(|p| p.as_ref()).map(|p| (p.tex, p.w / p.h));
            let k = pic.map_or(q.shape, |p| p.1);
            let max = if small { 92.0 } else { 300.0 };
            let (mut w, mut h) = (bw, bw / k);
            if h > max {
                (w, h) = (max * k, max);
            }
            let line = if small { low } else { q.row.map_or(low, |r| top + (r as f32 + 1.0) * ch) };
            let y = (line - if bw > 200.0 { 24.0 } else { h }).min(under - h);
            if y < r.y + 50.0 {
                q.at = None;
                continue;
            }
            under = y - 12.0;
            let at = Rect::new(r.right() - pad - w, y, w, h);
            q.at = Some(at);
            if self.view.as_ref().is_some_and(|v| v.path == q.path && q.making.is_none()) {
                continue;
            }
            let round = if small { 8.0 } else { 12.0 };
            let act = Act::Shot(q.path.clone());
            self.b.boxed(at, round, ground(0x121214, 1.0));
            match pic {
                Some((tex, _)) => {
                    let lit = self.warm(&act);
                    self.b.picture(at, round, tex, 0.9 + 0.1 * lit, [0.0, 0.0, 1.0, 1.0]);
                    self.hot(at, act);
                }
                None => {
                    let x = ((self.now / 1.6).fract() as f32 * 1.8 - 0.4) * w;
                    self.b.lit(at, round, x, w * 0.5, h * 1.4, 0.0, theme::glow(0x3c82ff, 0.5), theme::glow(0x1e50ff, 0.2), 0.45, 0.7);
                }
            }
            self.b.framed(at, round, CLEAR, veil(0.1), 1.0);
        }
    }

    // ── Text field ──

    fn paint_field(&mut self, ss: &[Session]) {
        let Some(s) = ss.iter().find(|s| self.focus.as_deref() == Some(s.id())) else { return };
        // It shows once its session is there and the text of the agent has made room.
        let (o, r) = (s.field_o.x.clamp(0.0, 1.0) * s.o.x.clamp(0.0, 1.0) * (1.0 - s.m.x.clamp(0.0, 1.0)), s.r.now());
        let o = (2.0 * o - 1.0).max(0.0);
        if o < 0.01 {
            return;
        }
        let f = self.field.now();
        let glow = self.cfg.glow;
        self.b.alpha = o;
        self.hot(Rect::new(r.x, f.y, r.w, r.bottom() - f.y), Act::Field);
        let frame = self.framed();
        if frame > 0.0 {
            let glassy = self.glassy();
            self.b.alpha = o * frame;
            self.light.from = 0.0;
            self.light.behind(&mut self.b, f, 28.0, glow);
            if glassy < 1.0 {
                self.b.boxed(f, 28.0, ground(0x08090d, 0.94));
            }
            self.plate(f, 28.0, 0.3, 0.0);
            self.light.inside(&mut self.b, f, 28.0, glow);
            if glassy < 1.0 {
                self.b.framed(f, 28.0, CLEAR, veil(0.09 * (1.0 - glassy)), 1.0);
            }
            self.b.alpha = o;
        }
        self.b.clip = f;
        let (x, w) = (f.x, f.w);
        let mut y = f.bottom() - self.field_h;
        let focus = self.focus.clone().unwrap_or_default();
        if let Some(s) = ss.iter().find(|s| s.id() == focus) {
            y += self.ask_paint(s, x, y, w);
        }
        if !self.hold.is_empty() {
            let mut bx = x + EDGE;
            for i in 0..self.hold.len() {
                let pic = self.pics.get(&self.hold[i]).and_then(|p| p.as_ref()).map(|p| (p.tex, p.w / p.h));
                let r = Rect::new(bx, y + 12.0, 64.0 * pic.map_or(1.0, |p| p.1.clamp(0.4, 2.4)), 64.0);
                self.b.boxed(r, 12.0, ground(0x1a1a1f, 1.0));
                if let Some((tex, _)) = pic {
                    self.b.picture(r, 12.0, tex, 1.0, [0.0, 0.0, 1.0, 1.0]);
                }
                let act = Act::Drop(i);
                let k = self.warm(&act);
                let c = Rect::new(r.right() - 28.0, r.y + 4.0, 24.0, 24.0);
                self.b.boxed(c, 12.0, mix(fade(theme::back(), 0.66), ground(0x303038, 1.0), k));
                self.icon(c.cx(), c.cy(), icons::X, 13.0, 2.4, t1());
                self.hot(c, act);
                bx = r.right() + 8.0;
            }
            y += 78.0;
        }
        if self.making {
            let cy = y + 27.0;
            let name = pictures::SOURCES.iter().find(|s| s.0 == self.cfg.pictures).map_or("", |s| s.1);
            let k = self.warm(&Act::Sources);
            self.icon(x + 27.0, cy, icons::PICTURE, 18.0, 1.9, mix(t2(), t1(), k));
            let nw = self.txt(x + 44.0, cy, name, 14.0, 420, mix(t2(), t1(), k));
            self.hot(Rect::new(x + 12.0, cy - 17.0, nw + 44.0, 34.0), Act::Sources);
            if self.hold.is_empty() {
                let l = SHAPES.iter().enumerate().map(|(i, s)| (self.lang.t(s.0).to_string(), Act::Shape(i), i == self.shape)).collect();
                self.choice(l, x + w - 14.0, cy, 34.0, 14.0, "shape");
            }
        }
        let ask = ss.iter().find(|s| s.id() == focus).and_then(Session::waiting);
        if let Some((l, button)) = self.boosted_lines(ask) {
            for (i, t) in l.iter().enumerate() {
                self.txt(x + EDGE, y + 22.0 + 20.0 * i as f32, t, 14.0, 420, t2());
            }
            let act = Act::OwnWords;
            let k = self.warm(&act);
            let r = Rect::new(x + w - 12.0 - button, y + 7.0, button, 30.0);
            self.b.boxed(r, 15.0, veil(0.08 + 0.06 * k));
            self.mid(r.cx(), r.cy(), self.lang.t(T::boost_undo), 14.0, 600, mix(t2(), t1(), k));
            self.hot(r, act);
        }
        // The one in the hand lies on top.
        let held = if let Drag::Quick { i, .. } = self.drag { Some(i) } else { None };
        let mut pills: Vec<_> = self.pills.clone().into_iter().enumerate().collect();
        pills.sort_by_key(|p| Some(p.0) == held);
        for (i, (bx, bw, text)) in pills {
            let act = Act::Quick(i);
            let k = self.warm(&act);
            let k = if held == Some(i) { 1.0 } else { k };
            let r = Rect::new(x + EDGE + self.pill_x.get(i).map_or(bx, |s| s.x), y + 11.0, bw, 32.0);
            self.b.boxed(r, 16.0, veil(0.07 + 0.08 * k));
            self.mid(r.cx(), r.cy(), &text, 14.0, 420, mix(t2(), t1(), k));
            self.hot(r, act);
        }
        // Buttons and the text itself
        let boosting = self.boosting() || self.posting();
        let by = f.bottom() - 28.0;
        let turn = self.making || self.card == Some(Card::Plus);
        self.round(x + 28.0, by, 44.0, if turn { icons::X } else { icons::PLUS }, 19.0, Act::Plus);
        // Whoever speaks can send right away.
        let full = self.full() || self.talking();
        let k = self.warm(&Act::Send);
        let r = Rect::new(x + w - 50.0, by - 22.0, 44.0, 44.0);
        if boosting {
            let (c, c2) = self.ring_of(None);
            self.b.spinner(r.inset(3.0), 2.0, (self.now / 1.5).fract() as f32, c, c2);
        } else if full {
            self.b.halo(r, 22.0, 9.0, theme::glow(0x1e68ff, 0.6 * glow), -1.0, 0.0);
            self.b.framed(r, 22.0, mix(blue(), theme::glow(0x3d86ff, 1.0), k), theme::glow(0x8fc0ff, 1.0), 1.0);
        }
        self.icon(r.cx(), r.cy(), icons::SEND, 19.0, 2.2, if boosting { t1() } else if full { on_accent() } else { mix(t3(), t1(), k) });
        self.hot(r, Act::Send);

        self.microphone(x + w - 72.0, by);

        let show = self.lines.len().min(8);
        let left = x + 56.0;
        let top = f.bottom() - 16.0 - 24.0 * show as f32;
        self.model_button(x + w - 98.0, by);
        self.b.clip = Rect::new(left - 4.0, top - 4.0, w - 152.0 - self.pill, 24.0 * show as f32 + 8.0).cut(&f);
        if self.speech.text.is_empty() {
            let p = if !self.making { T::message } else if self.hold.is_empty() { T::describe } else { T::change_it };
            let hint = ss.iter().find(|s| s.id() == focus && !self.making).and_then(|s| self.ask_hint(s));
            let p = self.lang.t(hint.unwrap_or(p));
            let p = match &self.voice {
                Voice::Listening(r) => {
                    let s = r.since.elapsed().as_secs();
                    format!("{}  {}:{:02}", self.lang.t(T::listening), s / 60, s % 60)
                }
                Voice::Writing(_) => self.lang.t(T::writes).into(),
                _ => p.to_string(),
            };
            // What the button under the mouse sends.
            let over = match &self.hover {
                Some(Act::Quick(i)) if self.peek && matches!(self.drag, Drag::None | Drag::Press { .. }) && *i < self.pills.len() => self.cfg.quick.get(*i).map(|q| (*i, q.text.split_whitespace().collect::<Vec<_>>().join(" "))),
                _ => None,
            };
            if let Some((i, text)) = over {
                let keys = if i < 9 { format!("{} {}", self.lang.t(T::ctrl), i + 1) } else { String::new() };
                let kw = self.t.width(&self.b, &keys, 14.0, 420) + 20.0;
                let room = (self.b.clip.w - 8.0 - kw).max(40.0);
                let text = self.t.fit(&self.b, &text, room, 16.0, 420);
                let tw = self.txt(left, top + 12.0, &text, 16.0, 420, t2());
                self.txt(left + tw + 14.0, top + 12.0, &keys, 14.0, 420, t3());
            } else {
                self.txt(left, top + 12.0, &p, 16.0, 420, t3());
            }
        }
        let picked = self.edit.picked().map(|(p, q)| (self.speech.caret(p), self.speech.end(q)));
        for i in self.first_line..(self.first_line + show).min(self.lines.len()) {
            let (a, b) = self.lines[i];
            let cy = top + 12.0 + 24.0 * (i - self.first_line) as f32;
            if let Some((p, q)) = picked.filter(|(p, q)| *p <= b && *q > a) {
                let [from, to] = [p, q].map(|i| self.t.caret(&self.b, &self.speech.text[a..b], i.clamp(a, b) - a, 16.0, 420));
                // Writing from right to left ends on the left.
                let (from, to) = (from.min(to), from.max(to) + if q > b { 5.0 } else { 0.0 });
                self.b.boxed(Rect::new(left + from, cy - 12.0, to - from, 24.0), 4.0, theme::glow(0x1a6dff, 0.5));
            }
            for (p, q, said) in self.speech.pieces(a, b) {
                // Writing from right to left, the first piece stands on the right.
                let x = if (p, q) == (a, b) { 0.0 } else { let [m, n] = [p, q].map(|i| self.t.caret(&self.b, &self.speech.text[a..b], i - a, 16.0, 420)); m.min(n) };
                self.t.draw(&self.g, &mut self.b, left + x, cy, &self.speech.text[p..q], 16.0, 420, if said { t3() } else if boosting { t2() } else { t1() });
            }
        }
        if self.window_focus && self.view.is_none() && self.card != Some(Card::Settings) && !ss.iter().any(|s| self.secret_on(s)) {
            let on = self.light.busy() || (self.now / 0.53) as i64 % 2 == 0;
            if on {
                let cy = top + 12.0 + self.caret.1.x - 24.0 * self.first_line as f32;
                self.b.boxed(Rect::new(left + self.caret.0.x, cy - 10.0, 2.0, 20.0), 1.0, if theme::light() { blue() } else { theme::tint(Tint::Field, 0xa9d0ff, 1.0) });
            }
        }
        self.b.free(self.w, self.h);
        if frame > 0.0 {
            self.b.alpha = o * frame;
            self.light.rim(&mut self.b, f, 28.0, glow);
        }
        self.b.alpha = 1.0;
    }

    /// The button for speaking. It swells with the voice while it listens.
    /// What the button for the model shows: session, model and effort. A narrow field only has room for the model.
    fn model_text(&mut self) -> Option<(String, String, String)> {
        let s = self.focused().filter(|_| !self.making).filter(|s| !s.bare())?;
        s.pane.agent.as_deref()?;
        let (id, used) = (s.id().to_string(), s.uses());
        let slim = self.field.goal().w < 600.0;
        let effort = if slim { String::new() } else { used.short() };
        let name = if used.model.is_empty() { self.lang.t(T::model).into() } else { used.model };
        let name = self.t.fit(&self.b, &name, if slim { 96.0 } else { 190.0 }, 14.0, 420);
        Some((id, name, effort))
    }

    /// What the button for the mode shows, in the words of the agent.
    fn mode_text(&mut self) -> Option<(String, String, f32)> {
        let s = self.focused().filter(|_| !self.making && self.field.goal().w > 480.0).filter(|s| !s.bare())?;
        let (id, mode) = (s.id().to_string(), s.mode.clone()?);
        let mode = self.t.fit(&self.b, &mode, 130.0, 14.0, 420);
        let w = self.t.width(&self.b, &mode, 14.0, 420) + 28.0;
        Some((id, mode, w))
    }

    /// Makes room for both buttons in the text field.
    fn place_model(&mut self) {
        self.mode_text = self.mode_text();
        self.pill_text = self.model_text();
        let pill = self.pill_text.clone().map_or(0.0, |(_, name, effort)| {
            let e = if effort.is_empty() { 0.0 } else { self.t.width(&self.b, &effort, 14.0, 420) + 7.0 };
            self.t.width(&self.b, &name, 14.0, 420) + e + 50.0
        }) + self.mode_text.as_ref().map_or(0.0, |m| m.2);
        if (pill - self.pill).abs() > 0.5 {
            self.pill = pill;
            let h = self.field_h;
            self.fold();
            if h != self.field_h {
                self.place_field(false);
            }
        }
    }

    fn model_button(&mut self, right: f32, cy: f32) {
        let mut wide = self.pill;
        if let Some((id, mode, w)) = self.mode_text.clone() {
            let act = Act::Mode(id);
            let k = self.warm(&act);
            let r = Rect::new(right - self.pill + 8.0, cy - 17.0, w - 4.0, 34.0);
            self.b.boxed(r, 17.0, veil(0.09 * k));
            self.mid(r.cx(), cy, &mode, 14.0, 420, mix(t3(), t1(), k));
            self.hot(r, act);
            wide -= w;
        }
        let Some((id, name, effort)) = self.pill_text.clone() else { return };
        let act = Act::Models(id);
        let k = if matches!(self.card, Some(Card::Models(_))) { 1.0 } else { self.warm(&act) };
        let r = Rect::new(right - wide + 8.0, cy - 17.0, wide - 8.0, 34.0);
        self.b.boxed(r, 17.0, veil(0.09 * k));
        let w = self.txt(r.x + 12.0, cy, &name, 14.0, 420, mix(t2(), t1(), k));
        self.txt(r.x + 19.0 + w, cy, &effort, 14.0, 420, mix(t3(), t2(), k));
        self.icon(r.right() - 15.0, cy, icons::DOWN, 13.0, 2.2, mix(t3(), t1(), k));
        self.hot(r, act);
    }

    fn microphone(&mut self, cx: f32, cy: f32) {
        let r = Rect::new(cx - 18.0, cy - 18.0, 36.0, 36.0);
        match &self.voice {
            Voice::Off => return self.round(cx, cy, 44.0, icons::MIC, 19.0, Act::Voice),
            // The button beside it turns already.
            Voice::Writing(_) if self.posting() => return self.icon(cx, cy, icons::MIC, 19.0, 1.9, t3()),
            Voice::Listening(_) => {
                let l = self.level.x.clamp(0.0, 1.0);
                self.b.halo(r, 18.0, 4.0 + 14.0 * l, theme::glow(0x1e68ff, 0.4 + 0.55 * l), -1.0, 0.0);
                self.b.framed(r, 18.0, blue(), theme::glow(0x8fc0ff, 1.0), 1.0);
                self.icon(cx, cy, icons::MIC, 18.0, 1.9, on_accent());
            }
            Voice::Writing(_) => {
                let (c, c2) = self.ring_of(None);
                self.b.spinner(r, 2.0, (self.now / 1.5).fract() as f32, c, c2);
                self.icon(cx, cy, icons::MIC, 17.0, 1.9, t1());
            }
            Voice::Failed(_) => {
                self.b.framed(r, 18.0, CLEAR, RED, 2.0);
                self.icon(cx, cy, icons::MIC, 17.0, 1.9, RED);
            }
        }
        self.hot(Rect::new(cx - 22.0, cy - 22.0, 44.0, 44.0), Act::Voice);
    }

    /// Segmented choice with a sliding pill, right edge at `right`.
    fn choice(&mut self, l: Vec<(String, Act, bool)>, right: f32, cy: f32, h: f32, size: f32, key: &str) {
        let ws: Vec<f32> = l.iter().map(|o| self.t.width(&self.b, &o.0, size, 420) + 26.0).collect();
        let mut x = right - ws.iter().sum::<f32>();
        let start = x;
        let at: Option<(f32, f32)> = l.iter().position(|o| o.2).map(|i| (ws[..i].iter().sum::<f32>(), ws[i]));
        if let Some((px, pw)) = at {
            let mut hs = std::collections::hash_map::DefaultHasher::new();
            key.hash(&mut hs);
            let s = self.slide.entry(hs.finish()).or_insert((Spring::px(px, 340.0, 0.8), Spring::px(pw, 340.0, 0.9)));
            if s.0.t != px || s.1.t != pw {
                (s.0.t, s.1.t) = (px, pw);
                self.awake = true;
            }
            let r = Rect::new(start + s.0.x, cy - h / 2.0, s.1.x, h);
            self.b.boxed(r, h / 2.0, veil(0.12));
            self.b.lit(r, h / 2.0, r.w / 2.0, r.w * 0.8, 11.0, 0.0, theme::glow(0x468cff, 0.75 * self.cfg.glow), theme::glow(0x468cff, 0.3 * self.cfg.glow), 0.5, 0.8);
        }
        for (i, (text, act, on)) in l.into_iter().enumerate() {
            let k = self.warm(&act);
            self.mid(x + ws[i] / 2.0, cy, &text, size, 420, if on { t1() } else { mix(t3(), t1(), k) });
            self.hot(Rect::new(x, cy - h / 2.0, ws[i], h), act);
            x += ws[i];
        }
    }

    // ── Tools ──

    fn marks_row(&mut self) {
        let ss = std::mem::take(&mut self.sessions);
        let step = 46f32.min((self.w - self.tools.goal().w - 42.0) / ss.len().max(1) as f32);
        for (i, s) in ss.iter().enumerate() {
            let (x, act) = (G + 22.0 + i as f32 * step, Act::Mark(s.id().into()));
            let on = self.focus.as_deref() == Some(s.id());
            let k = self.warm(&act);
            let r = Rect::new(x - 22.0, G + 5.0, 44.0, 44.0);
            self.b.boxed(r, 22.0, veil(if on { 0.12 } else { 0.08 * k }));
            self.mark(x, G + 27.0, s, None);
            self.hot(r, act);
        }
        self.sessions = ss;
    }

    /// How wide the button for a new version is. A narrow bar only has room for its picture.
    fn update_width(&mut self) -> f32 {
        let words = [T::update, T::updating].map(|t| self.lang.t(t));
        if self.tight() { 38.0 } else { words.iter().map(|t| self.t.width(&self.b, t, 14.0, 600)).fold(0.0, f32::max) + 28.0 }
    }
    /// The room it takes, `there` is how far it is there at all.
    pub fn update_room(&mut self, there: f32) -> f32 {
        if there < 0.01 { 0.0 } else { (self.update_width() + 10.0) * there }
    }
    /// The button for a new version. It fills up while that is made ready.
    fn update_button(&mut self, right: f32, cy: f32) {
        if self.news_o.x < 0.01 {
            return;
        }
        let w = self.update_width();
        let r = Rect::new(right - w, cy - 19.0, w, 38.0);
        let k = self.warm(&Act::Update);
        self.b.alpha = self.news_o.x;
        let part = if self.built.is_some() { self.bar } else { 1.0 };
        self.b.boxed(r, 19.0, veil(0.12));
        self.b.clip = Rect::new(r.x, r.y, r.w * part, r.h);
        self.b.boxed(r, 19.0, mix(blue(), theme::glow(0x3d86ff, 1.0), k));
        self.b.free(self.w, self.h);
        let ink = mix(t1(), on_accent(), part);
        let word = self.lang.t(if self.built.is_some() { T::updating } else { T::update });
        if self.tight() { self.icon(r.cx(), cy, icons::UPDATE, 17.0, 2.0, ink) } else { self.mid(r.cx(), cy, word, 14.0, 600, ink) }
        self.b.alpha = 1.0;
        self.hot(r, Act::Update);
    }

    fn toolbar(&mut self) {
        let r = self.tools.now();
        if r.w < 20.0 {
            return;
        }
        let round = r.h / 2.0;
        // A bright picture needs as much cover here as in the sessions.
        let (plain, tint) = (1.0 - self.glassy(), 0.7 * self.cfg.glass.tint);
        if self.wall_there() {
            self.b.boxed(r, round, fade(theme::back(), self.wall_cover(0.0) * plain));
        }
        self.b.boxed(r, round, veil(0.042 * plain));
        self.plate(r, round, self.wall_cover(0.22 + tint).max(0.22 + tint) - tint, 0.0);
        // A right click works everywhere on it.
        self.hot(r, Act::Nothing);
        self.round(r.right() - 28.0, r.cy(), 44.0, icons::TUNE, 19.0, Act::Settings);
        let left = self.paint_tools(r);
        self.update_button(left - 4.0, r.cy());
    }

    /// Lays out the limits first, so that the hover body fits them. `room` is what the other buttons leave.
    pub fn limits_fit(&mut self, room: f32) -> Option<Fit> {
        let tight = self.tight();
        let mut l: Vec<_> = self.limits.iter().filter(|l| self.shown(&l.name)).cloned().collect();
        if l.is_empty() {
            return None;
        }
        let which = self.cfg.limits_show.clone();
        let mut widths = |tight: bool| -> Vec<f32> { l.iter().map(|q| if q.money.is_some() { 23.0 + self.t.width(&self.b, q.money.as_deref().unwrap_or(""), 14.0, 600) } else if tight { 26.0 } else { 34.0 + self.t.width(&self.b, &format!("{} %", q.shown(&which)), 14.0, 600) }).collect() };
        let whole = |ws: &[f32]| ws.iter().sum::<f32>() + 18.0 * (ws.len() - 1) as f32 + 22.0;
        // Rings alone if there is no room for the numbers, and nothing that is cut in half.
        let mut ws = widths(tight);
        let tight = tight || whole(&ws) > room;
        if tight {
            ws = widths(true);
        }
        while ws.len() > 1 && whole(&ws) > room {
            let drop = l.iter().rposition(|q| !q.name.eq_ignore_ascii_case("openrouter")).unwrap_or(l.len() - 1);
            ws.remove(drop);
            l.remove(drop);
        }
        let w = whole(&ws).min(room).max(0.0);
        Some(Fit { list: l, ws, tight, w })
    }

    pub fn limits_button(&mut self, r: Rect, fit: &Fit) {
        let k = self.warm(&Act::Limits);
        let mut x = r.x + 10.0;
        let body = Rect::new(r.x, r.cy() - 22.0, fit.w, 44.0);
        self.b.boxed(body, 22.0, veil(0.06 * k));
        self.b.clip = Rect::new(r.x, r.y, fit.w, r.h).cut(&self.tools.now());
        let which = self.cfg.limits_show.clone();
        for (q, w) in fit.list.iter().zip(&fit.ws) {
            let used = q.shown(&which);
            let full = used >= 80;
            let ink = mix(t2(), t1(), k);
            if let Some(m) = &q.money {
                if let Some(p) = q.logo() {
                    self.icon(x + 7.5, r.cy(), p, 15.0, 0.0, ink);
                }
                self.txt(x + 23.0, r.cy(), m, 14.0, 600, ink);
            } else {
                self.b.ring(Rect::new(x, r.cy() - 13.0, 26.0, 26.0), 2.5, used.min(100) as f32 / 100.0, if full { rgb(0xff5148, 1.0) } else { theme::glow(0x3d8bff, 1.0) }, veil(0.13));
                match q.logo() {
                    Some(p) => self.icon(x + 13.0, r.cy(), p, 12.0, 0.0, ink),
                    None => self.mid(x + 13.0, r.cy(), &q.name.chars().take(1).collect::<String>(), 12.0, 700, ink),
                }
                if !fit.tight {
                    self.txt(x + 34.0, r.cy(), &format!("{} %", used), 14.0, 600, if full { warning() } else { ink });
                }
            }
            x += w + 18.0;
        }
        self.hot(body, Act::Limits);
        self.b.free(self.w, self.h);
    }

    /// The switch at the right end of a row. It slides when it changes.
    pub fn knob(&mut self, r: Rect, on: bool, act: &Act) {
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        format!("switch{act:?}").hash(&mut hs);
        let s = self.slide.entry(hs.finish()).or_insert((Spring::unit(on as u8 as f32, 380.0, 0.75), Spring::unit(0.0, 1.0, 1.0)));
        if s.0.t != on as u8 as f32 {
            s.0.t = on as u8 as f32;
            self.awake = true;
        }
        let k = s.0.x;
        let b = Rect::new(r.right() - 60.0, r.cy() - 14.0, 46.0, 28.0);
        self.b.halo(b, 14.0, 8.0, theme::glow(0x1e68ff, 0.6 * k.clamp(0.0, 1.0) * self.cfg.glow), -1.0, 0.0);
        self.b.framed(b, 14.0, mix(veil(0.14), blue(), k), theme::glow(0x7db4ff, k.clamp(0.0, 1.0)), 1.0);
        self.b.boxed(Rect::new(b.x + 3.0 + 18.0 * k, b.y + 3.0, 22.0, 22.0), 11.0, mix(t1(), on_accent(), k.clamp(0.0, 1.0)));
    }

    pub fn card_rows(&mut self, c: &Card) -> Vec<Row> {
        let l = self.lang;
        match c {
            Card::Plus => {
                let mut v = vec![item(icons::CLIP, l.t(T::attach), Act::Attach), item(icons::PICTURE, l.t(T::make), Act::Make), item(icons::COMPARE, l.t(T::check), Act::Check(Do::Open))];
                let shown = self.pills.len();
                if shown < self.cfg.quick.len() && self.focused().is_some_and(|s| !s.raw() && !s.asks()) {
                    v.push(Row::Title(String::new()));
                    v.extend(self.cfg.quick.iter().enumerate().skip(shown).filter(|q| !q.1.label().is_empty()).map(|(i, q)| item(icons::BOLT, q.label(), Act::Quick(i))));
                    v.push(Row::Title(String::new()));
                }
                if !self.making && !self.edit.text.trim().is_empty() {
                    v.push(item(icons::PLUS, l.t(T::quick_keep), Act::KeepQuick));
                }
                v.push(item(icons::BOLT, l.t(T::quick), Act::QuickPage));
                v
            }
            Card::Sources => pictures::SOURCES
                .iter()
                .map(|(id, name, logo)| Row::Item {
                    icon: None,
                    logo: icons::logo(logo),
                    text: name.to_string(),
                    sub: l.t(if *id == "openrouter" { T::per_picture } else { T::included }).into(),
                    right: if pictures::ready(id) { String::new() } else { l.t(T::not_there).into() },
                    tick: self.cfg.pictures == *id && pictures::ready(id),
                    act: Act::Source(id),
                })
                .collect(),
            Card::Voice => {
                let says = self.says();
                let here = voice::ready(voice::LOCAL, says);
                let used = voice::used(&self.cfg.voice, says);
                let mut v = vec![Row::Title(l.t(T::voice_how).into())];
                let (sub, right) = match &self.loading {
                    Some((p, _)) if *p >= 98 => (l.t(T::voice_unpacking).into(), "98 %".into()),
                    Some((p, _)) => (l.t(T::voice_loading).into(), format!("{p} %")),
                    None if here => (l.t(T::voice_local).into(), String::new()),
                    None => (l.t(T::voice_get).replace("{}", &tiny::size(says.chosen, says.window).to_string()), String::new()),
                };
                v.push(Row::Item { icon: Some(icons::COMPUTER), logo: None, text: "TinyASR".into(), sub, right, tick: here && used == voice::LOCAL, act: Act::VoiceUse(voice::LOCAL) });
                if self.loading.is_some() {
                    v.push(item(icons::X, l.t(T::voice_stop), Act::VoiceStop));
                }
                // Only for those who have it from before.
                if let Some(name) = voice::older(says) {
                    v.push(Row::Item { icon: Some(icons::COMPUTER), logo: None, text: name.into(), sub: l.t(T::voice_older).into(), right: String::new(), tick: used == voice::OLDER, act: Act::VoiceUse(voice::OLDER) });
                }
                v.push(Row::Title(l.t(T::by_key).into()));
                for a in &voice::APIS {
                    let ready = voice::ready(a.id, says);
                    let tick = ready && self.cfg.voice == a.id;
                    v.push(Row::Item { icon: None, logo: icons::logo(a.logo).or(Some("")), text: a.name.into(), sub: l.t(if tick { T::other_key } else { T::per_minute }).into(), right: if ready { String::new() } else { l.t(T::needs_key).into() }, tick, act: Act::VoiceUse(a.id) });
                }
                v
            }
            Card::Newer => {
                let says = self.says();
                let name = voice::older(says).unwrap_or_default();
                let mb = tiny::size(says.chosen, says.window).to_string();
                vec![
                    Row::Title(l.t(T::voice_newer).into()),
                    Row::Note(l.t(T::voice_newer_why).replace("{}", name)),
                    Row::Item { icon: Some(icons::CHECK), logo: None, text: l.t(T::voice_newer_yes).into(), sub: l.t(T::voice_newer_get).replace("{}", &mb), right: String::new(), tick: false, act: Act::VoiceUse(voice::LOCAL) },
                    Row::Item { icon: Some(icons::X), logo: None, text: l.t(T::voice_newer_no).replace("{}", name), sub: l.t(T::voice_newer_later).into(), right: String::new(), tick: false, act: Act::VoiceKeep },
                ]
            }
            Card::Key(id) => {
                let Some(a) = voice::api(id) else { return vec![] };
                let mut v = vec![Row::Title(format!("{} {}", l.t(T::key_for), a.name))];
                v.extend(self.vault_key_rows(id, &[a.env], true));
                v.extend([item(icons::LINK, l.t(T::key_get), Act::KeyPage(a.page)), item(icons::CLIP, l.t(T::key_paste), Act::KeyPaste), Row::Note(l.t(T::key_stays).into())]);
                v
            }
            Card::Limits => {
                let mut v = vec![Row::Title(l.t(T::limits).into())];
                let shown: Vec<_> = self.limits.iter().filter(|q| self.shown(&q.name)).cloned().collect();
                let has_bars = shown.iter().any(|q| !q.bars.is_empty());
                v.extend(shown.into_iter().map(Row::Service));
                if has_bars {
                    v.push(Row::Title(String::new()));
                    v.push(self.limits_show_row());
                }
                v
            }
            Card::New { cwd, .. } => {
                let mut v = vec![Row::Title(l.t(T::new_in).into())];
                let home = crate::config::home().to_string_lossy().to_string();
                let mut dirs = vec![cwd.clone()];
                for s in self.sessions.iter().map(|s| s.cwd().to_string()).chain([home.clone()]) {
                    if !dirs.contains(&s) && (dirs.len() < 5 || s == home) {
                        dirs.push(s);
                    }
                }
                for d in dirs {
                    let name = Some(os::last(&d)).filter(|n| !n.is_empty()).unwrap_or("/").to_string();
                    let mut sub = match d.strip_prefix(&home) {
                        Some(r) => format!("~{r}"),
                        None => d.clone(),
                    };
                    // Of a long path the end says more than the start.
                    while self.t.width(&self.b, &sub, 13.0, 420) > 290.0 {
                        let Some((_, rest)) = sub.trim_start_matches("…/").trim_start_matches(os::SEPARATORS).split_once(os::SEPARATORS).filter(|r| r.1.contains(os::SEPARATORS)) else { break };
                        sub = format!("…/{}", rest.trim_start_matches(os::SEPARATORS));
                    }
                    v.push(Row::Item { icon: None, logo: None, sub: if d == home { String::new() } else { sub }, text: if d == home { l.t(T::home).into() } else { name }, right: String::new(), tick: d == *cwd, act: Act::In(d) });
                }
                v.push(Row::Item { icon: None, logo: None, text: l.t(T::other_folder).into(), sub: String::new(), right: String::new(), tick: false, act: Act::OtherFolder });
                v.push(Row::Title(String::new()));
                for &i in self.agents.iter().filter(|i| self.offered(**i)) {
                    let a = AGENTS[i];
                    v.push(Row::Item { icon: None, logo: icons::logo(a.0).or(Some("")), text: a.2.into(), sub: String::new(), right: String::new(), tick: false, act: Act::Start(Some(i)) });
                }
                for (i, a) in self.cfg.agents.iter().enumerate().filter(|a| !a.1.name.trim().is_empty() && !a.1.command.trim().is_empty()) {
                    v.push(Row::Item { icon: None, logo: Some(""), text: a.name.trim().into(), sub: String::new(), right: String::new(), tick: false, act: Act::StartOwn(i) });
                }
                v.push(item(icons::HELP, l.t(T::missing), Act::Missing));
                v.push(item(icons::TERMINAL, l.t(T::shell), Act::Start(None)));
                v.push(item(icons::COMPARE, l.t(T::check), Act::Check(Do::Open)));
                v.push(item(icons::BREAK, l.t(T::pause), Act::Pause));
                v
            }
            // It has a window of its own, see settings.rs.
            Card::Settings | Card::Changes => vec![],
            Card::Menu { id, .. } => {
                let Some(s) = self.session(id) else { return vec![] };
                let (agent, direct) = (s.agent().is_some(), s.direct);
                let big = self.big();
                let mut v = vec![item(icons::SPLIT_RIGHT, l.t(T::beside), Act::NewAt(id.clone(), 0)), item(icons::SPLIT_BELOW, l.t(T::below), Act::NewAt(id.clone(), 1))];
                if !(big.len() == 1 && big[0] == *id) {
                    v.push(item(icons::SINGLE, l.t(T::only), Act::Only(id.clone())));
                }
                if big.len() < self.order.len() {
                    v.push(item(icons::GRID, l.t(T::all), Act::All));
                }
                if big.contains(id) && self.order.len() > 1 {
                    v.push(item(icons::AWAY, l.t(T::away), Act::Away(id.clone())));
                }
                if agent {
                    v.push(item(icons::TERMINAL, l.t(if direct { T::field } else { T::direct }), Act::Direct(id.clone())));
                }
                v.push(item(icons::X, l.t(T::close), Act::AskClose(id.clone())));
                v
            }
            Card::Runs { id, .. } => {
                let Some(s) = self.session(id).filter(|s| !s.runs.is_empty()) else { return vec![] };
                let mut v = vec![Row::Title(l.t(T::runs).into())];
                v.extend(s.runs.iter().map(|q| Row::Run(q.text.chars().take(700).collect(), q.since)));
                v
            }
            Card::Models(id) => {
                let Some(used) = self.session(id).map(|s| s.uses()) else { return vec![] };
                let mut list = self.models_of(id);
                if list.is_empty() {
                    return vec![Row::Title(l.t(T::models_loading).into())];
                }
                let long = list.len() > 12;
                if long && self.find.is_empty() {
                    list.sort_by_key(|m| !crate::models::same(m, &used.model));
                }
                let mut v = vec![];
                let now = list.iter().find(|m| crate::models::same(m, &used.model));
                if let Some(m) = now.filter(|m| !m.efforts.is_empty() && self.find.is_empty()) {
                    v.push(Row::Title(l.t(T::effort).into()));
                    v.push(Row::Lever { id: id.clone(), at: m.efforts.iter().position(|e| *e == used.effort), levels: m.efforts.clone() });
                }
                for x in now.filter(|_| self.find.is_empty()).map_or(&[][..], |m| &m.extras) {
                    let what = match x {
                        Extra::Ultracode => T::ultracode,
                        Extra::Fast => T::fast,
                        Extra::Persistent => T::persistent,
                    };
                    v.push(Row::Switch { logo: None, text: format!("{x:?}"), on: used.has(*x), act: Act::Extra(id.clone(), *x) });
                    v.push(Row::Note(l.t(what).into()));
                }
                v.push(Row::Title(if !self.find.is_empty() { self.find.clone() } else { l.t(if long { T::search } else { T::model }).into() }));
                let find = self.find.to_lowercase();
                let many = list.iter().any(|m| m.by != list[0].by);
                let n = v.len();
                v.extend(list.iter().filter(|m| find.split_whitespace().all(|w| m.name.to_lowercase().contains(w) || m.id.to_lowercase().contains(w))).map(|m| Row::Item {
                    icon: None,
                    logo: None,
                    text: m.name.clone(),
                    sub: String::new(),
                    right: if many { m.by.clone() } else { String::new() },
                    tick: now == Some(m),
                    act: Act::Model(id.clone(), m.id.clone(), m.by.clone()),
                }));
                if v.len() == n {
                    v.push(Row::Note(l.t(T::no_model).into()));
                }
                v
            }
            Card::Sure { id, .. } => vec![Row::Title(l.t(T::close_sure).into()), item(icons::X, l.t(T::close), Act::Close(id.clone()))],
        }
    }

    fn paint_card(&mut self) {
        let Some(card) = self.card.clone() else { return };
        if card == Card::Settings {
            return self.paint_settings();
        }
        if card == Card::Changes {
            return self.paint_changes();
        }
        let rows = self.card_rows(&card);
        if rows.is_empty() {
            self.card = None;
            return;
        }
        let w = if matches!(card, Card::Limits | Card::Voice | Card::Newer | Card::Key(_) | Card::New { .. } | Card::Models(_)) { 380f32 } else if matches!(card, Card::Runs { .. }) { 520.0 } else { 316.0 }.min(self.w - 24.0);
        let inner = w - 44.0;
        let hs: Vec<f32> = rows.iter().map(|r| self.row_height(r, inner)).collect();
        let all = hs.iter().sum::<f32>() + 16.0;
        // A list of models never covers the button that opened it.
        let most = if matches!(card, Card::Models(_)) { (self.field.now().y - 22.0).min(560.0) } else { self.h - 24.0 };
        let h = all.min(most.max(120.0));
        let scroll = self.scrolled(all - h);
        let tools = self.tools.goal();
        let (x, y, up) = match &card {
            Card::Plus | Card::Sources => (self.field.now().x, self.field.now().y - 10.0 - h, true),
            Card::Models(_) => (self.field.now().right() - 90.0 - w, self.field.now().y - 10.0 - h, true),
            Card::Voice | Card::Newer | Card::Key(_) => (self.field.now().right() - w, self.field.now().y - 10.0 - h, true),
            Card::New { at: Some((id, _)), .. } => {
                let r = self.session(id).map_or(self.stage, |s| s.r.now());
                (r.cx() - w / 2.0, r.cy() - h / 2.0, true)
            }
            Card::Limits | Card::Settings | Card::Changes | Card::New { .. } if self.narrow() => (tools.right() - w, tools.bottom() + 10.0, false),
            Card::Limits | Card::Settings | Card::Changes | Card::New { .. } => (tools.right() - w, tools.y - 10.0 - h, true),
            Card::Menu { x, y, .. } | Card::Sure { x, y, .. } | Card::Runs { x, y, .. } => (*x, *y, false),
        };
        let r = Rect::new(x.clamp(12.0, (self.w - w - 12.0).max(12.0)), y.clamp(12.0, (self.h - h - 12.0).max(12.0)), w, h);
        self.card_r = r;
        let o = self.card_o.x;
        let r = Rect { y: r.y + (1.0 - o) * if up { 14.0 } else { -12.0 } * self.cfg.motion.strength, ..r };
        self.b.free(self.w, self.h);
        self.b.alpha = o.clamp(0.0, 1.0);
        self.b.halo(r, 22.0, 34.0, theme::shade(0.8), -1.0, 0.0);
        self.body(r, 22.0, 0.36, ground(0x0f1016, 1.0), 0.11);
        self.b.lit(r, 22.0, r.w / 2.0, r.w * 0.5, 8.0, 1.0, theme::glow(0x78b0ff, 0.6 * self.cfg.glow), theme::glow(0x78b0ff, 0.3 * self.cfg.glow), 0.5, 0.8);
        self.hot(r, Act::Nothing);
        self.b.clip = r.inset(1.0);
        let mut y = r.y + 8.0 - scroll;
        for (row, h) in rows.into_iter().zip(hs) {
            self.card_row(row, Rect::new(r.x + 8.0, y, r.w - 16.0, h));
            y += h;
        }
        self.b.free(self.w, self.h);
        self.b.alpha = 1.0;
    }

    pub fn row_height(&mut self, row: &Row, inner: f32) -> f32 {
        match row {
            Row::Title(t) if t.is_empty() => 10.0,
            Row::Title(_) => 38.0,
            Row::Note(t) => 12.0 + 19.0 * self.t.wrap(&self.b, t, inner, 13.0, 420).len() as f32,
            Row::Item { sub, .. } if !sub.is_empty() => 52.0,
            Row::Key { .. } => 52.0,
            Row::Run(t, _) => 14.0 + 20.0 * self.t.wrap(&self.b, t, inner - 78.0, 14.0, 420).len().min(6) as f32,
            Row::Lever { .. } => 76.0,
            Row::Service(l) => 44.0 + 24.0 * l.bars.len() as f32 + if l.outlook(crate::limits::now()).is_some() { 24.0 } else { 0.0 },
            _ => self.own_row_height(row, inner),
        }
    }

    pub fn card_row(&mut self, row: Row, r: Rect) {
        let left = r.x + 14.0;
        match row {
            Row::Title(t) if t.is_empty() => self.b.boxed(Rect::new(left, r.cy(), r.w - 28.0, 1.0), 0.0, veil(0.08)),
            Row::Title(t) => {
                self.short(left, r.y + 22.0, &t, r.w - 28.0, 14.0, 600, t3());
            }
            Row::Note(t) => {
                for (i, l) in self.t.wrap(&self.b, &t, r.w - 28.0, 13.0, 420).iter().enumerate() {
                    self.txt(left, r.y + 10.0 + 19.0 * i as f32, l, 13.0, 420, t2());
                }
            }
            Row::Item { icon, logo, text, sub, right, tick, act } => {
                let k = if act == Act::Nothing { 0.0 } else { self.warm(&act) };
                self.b.boxed(r, 16.0, veil(0.08 * k));
                let ink = mix(t2(), t1(), k);
                let mut x = left;
                if let Some(i) = icon {
                    self.icon(x + 9.0, r.cy(), i, 17.0, 1.9, ink);
                    x += 30.0;
                } else if let Some(l) = logo {
                    if l == " " {
                        // Only keeps the place, so that all names stand in one line.
                    } else if l.is_empty() {
                        self.mid(x + 9.0, r.cy(), &text.chars().take(1).collect::<String>(), 14.0, 700, ink);
                    } else {
                        self.icon(x + 9.0, r.cy(), l, 15.0, 0.0, ink);
                    }
                    x += 30.0;
                }
                let end = if right.is_empty() { 0.0 } else { self.t.width(&self.b, &right, 13.0, 420) };
                let room = r.right() - x - if end > 0.0 { end + 26.0 } else { 44.0 };
                if sub.is_empty() {
                    let t = self.t.fit(&self.b, &text, room, 15.0, 420);
                    self.txt(x, r.cy(), &t, 15.0, 420, if tick { t1() } else { ink });
                } else {
                    let t = self.t.fit(&self.b, &text, room, 15.0, 600);
                    self.txt(x, r.cy() - 9.0, &t, 15.0, 600, mix(tx(), t1(), k));
                    let t = self.t.fit(&self.b, &sub, room, 13.0, 420);
                    self.txt(x, r.cy() + 10.0, &t, 13.0, 420, t3());
                }
                if tick {
                    self.icon(r.right() - 20.0, r.cy(), icons::CHECK, 17.0, 2.4, theme::glow(0x2f80ff, 1.0));
                } else if !right.is_empty() {
                    let w = self.t.width(&self.b, &right, 13.0, 420);
                    self.txt(r.right() - 14.0 - w, r.cy(), &right, 13.0, 420, t3());
                }
                self.hot(r, act);
            }
            Row::Key { text, sub, end, act, side } => self.key_row(r, &text, &sub, end, act, side),
            Row::Switch { logo, text, on, act } => {
                let mut x = left;
                if let Some(l) = logo {
                    if l.is_empty() {
                        self.mid(x + 8.0, r.cy(), &text.chars().take(1).collect::<String>().to_uppercase(), 14.0, 700, t2());
                    } else {
                        self.icon(x + 8.0, r.cy(), l, 15.0, 0.0, t2());
                    }
                    x += 28.0;
                }
                self.short(x, r.cy(), &text, r.right() - 72.0 - x, 15.0, 420, tx());
                self.knob(r, on, &act);
                self.hot(r, act);
            }
            Row::Choice { text, options } => {
                let two = r.h > 60.0;
                self.short(left, if two { r.y + 20.0 } else { r.cy() }, &text, r.w - 28.0, 15.0, 420, tx());
                let key = text.clone();
                self.choice(options, r.right() - 8.0, if two { r.y + 58.0 } else { r.cy() }, 34.0, 14.0, &key);
            }
            Row::Service(l) => {
                let y = r.y + 20.0;
                let mut x = left;
                match l.logo() {
                    Some(p) => self.icon(x + 8.0, y, p, 15.0, 0.0, t2()),
                    None => self.mid(x + 8.0, y, &l.name.chars().take(1).collect::<String>().to_uppercase(), 14.0, 700, t2()),
                }
                x += 26.0;
                self.txt(x, y, &l.name, 15.0, 650, t1());
                if let Some(m) = &l.money {
                    let t = format!("{} {}", m.trim_start_matches('−'), self.lang.t(if l.spent { T::spent } else { T::left }));
                    let w = self.t.width(&self.b, &t, 15.0, 650);
                    self.txt(r.right() - 14.0 - w, y, &t, 15.0, 650, t1());
                }
                let now = crate::limits::now();
                let lang = self.lang;
                let named = |q: &str| match q {
                    "Week" => lang.t(T::week).to_string(),
                    "Month" => lang.t(T::month).to_string(),
                    "Tools" => lang.t(T::tools).to_string(),
                    n => n.to_string(),
                };
                // The bars begin and end where the longest words on both sides leave room.
                let mut widest = |t: String| self.t.width(&self.b, &t, 14.0, 420);
                let before = l.bars.iter().map(|q| widest(named(&q.label))).fold(0.0, f32::max).clamp(60.0, 100.0);
                let after = l.bars.iter().map(|q| widest(q.again.show(now, lang))).fold(0.0, f32::max).clamp(86.0, 124.0);
                for (i, q) in l.bars.iter().enumerate() {
                    let p = q.used;
                    let name = named(&q.label);
                    let y = r.y + 48.0 + 24.0 * i as f32;
                    let full = p >= 80;
                    self.short(left, y, &name, before, 14.0, 420, t3());
                    let (a, b) = (left + before + 6.0, r.right() - 74.0 - after);
                    let c = Rect::new(a, y - 2.5, b - a, 5.0);
                    self.b.boxed(c, 2.5, veil(0.12));
                    self.b.boxed(Rect { w: c.w * p.min(100) as f32 / 100.0, ..c }, 2.5, if full { rgb(0xff5148, 1.0) } else { theme::glow(0x3d8bff, 1.0) });
                    if c.w > 4.0 {
                        if let Some(pace) = q.pace(now) {
                            let mx = (c.x + c.w * pace).clamp(c.x + 1.0, c.right() - 1.0);
                            let gx = (mx - 2.0).max(c.x);
                            let gw = ((mx + 2.0).min(c.right()) - gx).max(0.0);
                            self.b.boxed(Rect::new(gx, c.y, gw, c.h), 0.0, theme::smoke(0.85));
                            self.b.boxed(Rect::new(mx - 1.0, y - 5.5, 2.0, 11.0), 1.0, t1());
                        }
                    }
                    let t = format!("{p} %");
                    let w = self.t.width(&self.b, &t, 14.0, 600);
                    self.txt(b + 54.0 - w, y, &t, 14.0, 600, if full { warning() } else { t1() });
                    let when = q.again.show(now, self.lang);
                    let when = self.t.fit(&self.b, &when, after, 14.0, 420);
                    let w = self.t.width(&self.b, &when, 14.0, 420);
                    self.txt(r.right() - 14.0 - w, y, &when, 14.0, 420, t3());
                }
                // What becomes of it at this pace, below the bars.
                if let Some((q, o)) = l.outlook(now) {
                    let y = r.y + 48.0 + 24.0 * l.bars.len() as f32;
                    let t = if l.bars.len() > 1 { format!("{}: {}", named(&q.label), o.show(now, lang)) } else { o.show(now, lang) };
                    let soon = matches!(o, crate::limits::Outlook::Until(_));
                    self.short(left, y, &t, r.w - 28.0, 14.0, if soon { 600 } else { 420 }, if soon { warning() } else { tx() });
                }
            }
            Row::Lever { id, levels, at } => {
                let act = Act::Lever(id.clone());
                let over = if matches!(self.drag, Drag::Lever) { 1.0 } else { self.warm(&act) };
                self.awake |= self.lever.set(&id, &levels, at, r);
                // Its light shines out over the sides of the card.
                let clip = self.b.clip;
                (self.b.clip.x, self.b.clip.w) = (0.0, self.w);
                self.lever.draw(&mut self.b, r, self.cfg.glow, self.cfg.motion.strength, self.now, over);
                self.b.clip = clip;
                for (i, l) in levels.iter().enumerate() {
                    let c = mix(t3(), t1(), self.lever.lit(i));
                    self.mid(self.lever.stop(i), r.y + 57.0, &crate::models::label(l), 14.0, 420, c);
                }
                self.hot(r, act);
            }
            Row::Run(t, since) => {
                let room = r.w - 28.0 - 78.0;
                for (i, l) in self.t.wrap(&self.b, &t, room, 14.0, 420).iter().take(6).enumerate() {
                    let l = self.t.fit(&self.b, l, room, 14.0, 420);
                    self.txt(left, r.y + 17.0 + 20.0 * i as f32, &l, 14.0, 420, tx());
                }
                let t = crate::runs::long(crate::limits::now() - since);
                let w = self.t.width(&self.b, &t, 14.0, 600);
                self.txt(r.right() - 14.0 - w, r.y + 17.0, &t, 14.0, 600, t1());
            }
            row => self.own_row(row, r),
        }
    }

    // ── On top ──

    fn paint_view(&mut self) {
        let Some(v) = &self.view else { return };
        let (r, o, path) = (v.r.now(), v.o.x.clamp(0.0, 1.0), v.path.clone());
        let Some(tex) = self.pics.get(&path).and_then(|p| p.as_ref()).map(|p| p.tex) else { return };
        let all = Rect::new(0.0, 0.0, self.w, self.h);
        self.b.boxed(all, 0.0, rgb(0, 0.97 * o));
        self.hot(all, Act::ViewClose);
        self.b.picture(r, 12.0 + 4.0 * o, tex, 1.0, [0.0, 0.0, 1.0, 1.0]);
        self.b.alpha = o;
        let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into());
        let name = self.t.fit(&self.b, &name, self.w * 0.34, 15.0, 420);
        let (a, b, c) = (self.lang.t(T::insert), self.lang.t(T::change), self.lang.t(T::compare));
        let nw = self.t.width(&self.b, &name, 15.0, 420);
        let [aw, bw, cw] = [a, b, c].map(|t| self.t.width(&self.b, t, 15.0, 600) + 28.0);
        let w = 20.0 + nw + 14.0 + aw + bw + cw + 44.0;
        let bar = Rect::new((self.w - w) / 2.0, self.h - 72.0, w, 48.0);
        self.body(bar, 24.0, 0.3, ground(0x18181c, 0.94), 0.09);
        self.hot(bar, Act::Nothing);
        self.txt(bar.x + 20.0, bar.cy(), &name, 15.0, 420, t2());
        let mut x = bar.x + 34.0 + nw;
        for (t, w, act) in [(a, aw, Act::ViewInsert), (b, bw, Act::ViewChange), (c, cw, Act::ViewCheck)] {
            let k = self.warm(&act);
            let r = Rect::new(x, bar.cy() - 18.0, w, 36.0);
            self.b.boxed(r, 18.0, veil(0.12 * k));
            self.mid(r.cx(), r.cy(), t, 15.0, 600, t1());
            self.hot(r, act);
            x += w;
        }
        self.round(x + 19.0, bar.cy(), 36.0, icons::X, 16.0, Act::ViewClose);
        self.b.alpha = 1.0;
    }

    fn paint_ghost(&mut self) {
        let Some(g) = &self.ghost else { return };
        let (x, y) = (g.x.x, g.y.x);
        if let Some(p) = g.path.clone() {
            if let Some((tex, k)) = self.pics.get(&p).and_then(|p| p.as_ref()).map(|p| (p.tex, p.w / p.h)) {
                self.b.picture(Rect::new(x - 75.0, y - 75.0 / k, 150.0, 150.0 / k), 12.0, tex, 0.95, [0.0, 0.0, 1.0, 1.0]);
            }
        } else if let Some(s) = g.id.clone().and_then(|i| self.at(&i)) {
            let (name, logo) = (self.sessions[s].name.clone(), self.sessions[s].agent().and_then(icons::logo));
            let name = self.t.fit(&self.b, &name, 260.0, 15.0, 650);
            let w = self.t.width(&self.b, &name, 15.0, 650) + if logo.is_some() { 61.0 } else { 36.0 };
            let r = Rect::new(x - w / 2.0, y - 22.0, w, 44.0);
            self.b.halo(r, 22.0, 20.0, theme::shade(0.7), -1.0, 0.0);
            self.body(r, 22.0, 0.3, ground(0x24242a, 0.96), 0.12);
            let mut tx = r.x + 18.0;
            if let Some(l) = logo {
                self.icon(tx + 7.5, r.cy(), l, 15.0, 0.0, t1());
                tx += 25.0;
            }
            self.txt(tx, r.cy(), &name, 15.0, 650, t1());
        }
    }

    pub fn pointer(&self) -> winit::window::CursorIcon {
        use winit::window::CursorIcon as C;
        match (&self.drag, &self.hover) {
            (Drag::Pane { .. } | Drag::Shot { .. } | Drag::Quick { .. } | Drag::Tool { .. }, _) => C::Grabbing,
            (Drag::Side { .. }, _) | (_, Some(Act::Side)) => C::ColResize,
            (Drag::Shade(_), _) | (_, Some(Act::Shade(_))) => C::Crosshair,
            (Drag::Divider { d, .. }, _) => if d.across { C::ColResize } else { C::RowResize },
            (_, Some(Act::Divider(i))) => if self.dividers.get(*i).is_some_and(|d| d.across) { C::ColResize } else { C::RowResize },
            (Drag::None, Some(Act::Body(_))) if self.over.is_some() => C::Pointer,
            (_, Some(Act::Field | Act::Body(_) | Act::Input(_))) => C::Text,
            _ => C::Default,
        }
    }
}
