//! The visual check: a picture or a video, alone or against the one it should look like. It lays both over each other,
//! measures where they differ and what stands out in how they move, and hands that to an agent.

use crate::app::{Act, App, Drag};
use crate::config::cache;
use crate::film::{self, Info, Player, Study};
use crate::gfx::{fade, rgb, Rgba};
use crate::host::Msg;
use crate::icons;
use crate::lang::{Lang, T};
use crate::measure::{Find, Frame, Gap, What};
use crate::pictures;
use crate::spring::{Rect, RectSpring, Spring};
use crate::theme::{self, ground, veil};
use crate::view::{t1, t2, t3};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;
use winit::keyboard::{Key, NamedKey};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Pair,
    Slide,
    Over,
    Differ,
}
pub const MODES: [(Mode, T); 4] = [(Mode::Pair, T::check_pair), (Mode::Slide, T::check_slide), (Mode::Over, T::check_over), (Mode::Differ, T::check_differ)];

/// Everything that can be clicked here.
#[derive(Clone, PartialEq, Debug)]
pub enum Do {
    Open,
    Close,
    Choose(usize),
    Remove(usize),
    Mode(Mode),
    /// The picture itself: moves it, zooms, pulls the slider.
    Stage,
    Play,
    Step(i32),
    Pace,
    Time,
    Find(usize),
    Give,
}
pub enum News {
    File(usize, PathBuf),
    /// What is in a file. `Err` means that ffmpeg is missing.
    Read(Result<Option<(Info, Option<Frame>)>, ()>),
    Film(usize, Arc<Frame>),
    /// What differs at one picture, and that as a picture.
    Gap(usize, Box<Gap>, Frame),
    Study(Box<Study>),
}

struct Side {
    gen: u64,
    path: PathBuf,
    info: Option<Info>,
    /// The picture that is on, and which one it is.
    frame: Option<(usize, Arc<Frame>)>,
    tex: u64,
    player: Option<Player>,
}

pub struct Check {
    pub o: Spring,
    pub closing: bool,
    sides: [Option<Side>; 2],
    mode: Mode,
    /// Where the slider stands, and how much the second one covers.
    cut: f32,
    /// What of the picture is in sight, in shares of it.
    look: Look,
    at: f64,
    play: bool,
    pace: f32,
    ticked: Instant,
    /// Counts what is looked at, so that late answers about something else fall away.
    round: u64,
    gap: Option<(usize, Gap)>,
    gap_tex: u64,
    weighing: bool,
    study: Option<Study>,
    stop: Arc<AtomicBool>,
    picked: Option<usize>,
}

/// A spring rests once less than a part of a pixel is missing. Shares of a picture are far smaller, so they are counted
/// in ten thousandths.
struct Look(RectSpring);
impl Look {
    const PARTS: f32 = 10_000.0;
    fn sized(r: Rect, k: f32) -> Rect {
        Rect::new(r.x * k, r.y * k, r.w * k, r.h * k)
    }
    fn to(&mut self, r: Rect) {
        self.0.to(Self::sized(r, Self::PARTS));
    }
    fn snap(&mut self, r: Rect) {
        self.0.snap(Self::sized(r, Self::PARTS));
    }
    fn now(&self) -> Rect {
        Self::sized(self.0.now(), 1.0 / Self::PARTS)
    }
    fn goal(&self) -> Rect {
        Self::sized(self.0.goal(), 1.0 / Self::PARTS)
    }
}

const HEAD: f32 = 68.0;
const PANEL: f32 = 320.0;
const TIME: f32 = 112.0;
const PACES: [f32; 4] = [1.0, 0.5, 0.25, 0.1];
const WHOLE: Rect = Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };

/// Red for what everybody sees, the accent for what one sees side by side, grey for details.
fn color(how: u8) -> Rgba {
    match how {
        3 => rgb(0xff5c5c, 1.0),
        2 => rgb(0x5b9dff, 1.0),
        _ => t3(),
    }
}
fn clock(at: f32) -> String {
    format!("{}:{:05.2}", (at / 60.0) as u32, at % 60.0)
}
fn grade(how: u8) -> T {
    match how {
        3 => T::check_3,
        2 => T::check_2,
        _ => T::check_1,
    }
}
fn what(w: What) -> T {
    match w {
        What::Still => T::check_still,
        What::Double => T::check_double,
        What::Flash => T::check_flash,
        What::Flicker => T::check_flicker,
        What::Black => T::check_black,
        What::Cut => T::check_cut,
        What::Differs => T::check_differs,
    }
}

impl Check {
    fn new(gen: u64) -> Self {
        let mut o = Spring::unit(0.0, 190.0, 1.0);
        o.t = 1.0;
        Self { o, closing: false, sides: [None, None], mode: Mode::Slide, cut: 0.5, look: Look(RectSpring::new(Look::sized(WHOLE, Look::PARTS), 260.0, 1.0)), at: 0.0, play: false, pace: 1.0, ticked: Instant::now(), round: gen, gap: None, gap_tex: 0, weighing: false, study: None, stop: Arc::default(), picked: None }
    }
    fn info(&self, i: usize) -> Option<&Info> {
        self.sides[i].as_ref()?.info.as_ref()
    }
    /// The one that sets shape and pace: the reference, or the only one there is.
    fn main(&self) -> Option<&Info> {
        self.info(0).or(self.info(1))
    }
    fn both(&self) -> bool {
        self.info(0).is_some() && self.info(1).is_some()
    }
    /// The pace of time, and how many pictures there are.
    fn film(&self) -> Option<(f32, usize)> {
        let l: Vec<&Info> = (0..2).filter_map(|i| self.info(i)).filter(|i| i.moves()).collect();
        let fps = l.first()?.fps;
        Some((fps, l.iter().map(|i| (i.n as f32 / i.fps * fps).round() as usize).min()?.max(1)))
    }
    fn late(&self) -> i32 {
        self.study.as_ref().and_then(|s| s.late).unwrap_or(0)
    }
    /// Which picture of one side belongs to this moment.
    fn index(&self, side: usize, at: usize) -> usize {
        match self.info(side) {
            Some(i) if i.moves() => (at as i32 + if side == 1 && self.both() { self.late() } else { 0 }).max(0) as usize,
            _ => 0,
        }
    }
    /// The picture of a side, if it is the one that belongs here right now.
    fn now(&self, side: usize) -> Option<&Arc<Frame>> {
        let f = self.sides[side].as_ref()?.frame.as_ref()?;
        (f.0 == self.index(side, self.at as usize)).then_some(&f.1)
    }
    /// The moments worth a look, with the side that they belong to.
    fn finds(&self) -> Vec<(Option<usize>, &Find)> {
        let Some(s) = &self.study else { return vec![] };
        let one = |i: usize| s.finds[i].iter().map(move |f| (Some(i), f));
        let mut v: Vec<_> = s.apart.iter().map(|f| (None, f)).chain(one(0)).chain(one(1)).filter(|f| f.1.what != What::Cut).collect();
        // What the reference does as well is meant to be.
        if (0..2).all(|i| self.info(i).is_some_and(Info::moves)) {
            v.retain(|(side, _)| *side != Some(0));
            v.retain(|(side, f)| side.is_none() || !s.finds[0].iter().any(|g| g.what == f.what && g.from.abs_diff(f.from) < 4));
            // Where it is clear what is wrong, nobody needs to hear that it looks different as well.
            let clear: Vec<(usize, usize)> = v.iter().filter(|f| f.0.is_some()).map(|f| (f.1.from, f.1.to)).collect();
            v.retain(|(side, f)| side.is_some() || !clear.iter().any(|c| c.0 <= f.from + 2 && c.1 + 4 >= f.to));
        }
        v.sort_by(|a, b| b.1.how.cmp(&a.1.how).then(a.1.from.cmp(&b.1.from)));
        v
    }
    /// Where the whole picture lies when `s` is the place for it.
    fn place(&self, s: &Rect, l: Rect) -> Rect {
        let a = self.main().map_or(1.5, |i| i.w as f32 / i.h as f32);
        let h = s.h.min(s.w / a) / l.w;
        let w = h * a;
        Rect::new(s.cx() - (l.x + l.w / 2.0) * w, s.cy() - (l.y + l.h / 2.0) * h, w, h)
    }
    /// The places for the pictures: one, or two beside or above each other, as long as that does not make them much smaller.
    fn places(&self, s: Rect) -> Vec<Rect> {
        if !self.both() || self.mode != Mode::Pair {
            return vec![s];
        }
        let a = self.main().map_or(1.5, |i| i.w as f32 / i.h as f32);
        let gap = 12.0;
        let (beside, above) = ((s.w - gap) / 2.0, (s.h - gap) / 2.0);
        if s.h.min(beside / a) * 1.3 >= above.min(s.w / a) {
            vec![Rect { w: beside, ..s }, Rect { x: s.x + beside + gap, w: beside, ..s }]
        } else {
            vec![Rect { h: above, ..s }, Rect { y: s.y + above + gap, h: above, ..s }]
        }
    }
    fn zoom(&mut self, s: &Rect, k: f32, x: f32, y: f32) {
        let l = self.look.goal();
        let p = self.place(s, l);
        let (u, v) = ((x - p.x) / p.w, (y - p.y) / p.h);
        let w = (l.w / k).clamp(1.0 / 40.0, 1.0);
        let q = self.place(s, Rect::new(0.0, 0.0, w, w));
        // The spot under the mouse stays where it is.
        let (cx, cy) = ((s.cx() - x + u * q.w) / q.w, (s.cy() - y + v * q.h) / q.h);
        self.look.to(Self::kept(Rect::new(cx - w / 2.0, cy - w / 2.0, w, w)));
    }
    /// Never beside the picture.
    fn kept(l: Rect) -> Rect {
        let at = |v: f32| v.clamp(0.0, (1.0 - l.w).max(0.0));
        Rect { x: at(l.x), y: at(l.y), ..l }
    }

    /// How this very picture differs. While a film plays, it is long gone once it is measured.
    fn gap(&self) -> Option<&Gap> {
        self.gap.as_ref().filter(|_| self.both() && !self.play).map(|g| &g.1)
    }
    /// Everything in words, for an agent.
    fn words(&self, l: Lang) -> String {
        let mut out = vec![];
        for (i, title) in [(0, T::check_ref), (1, T::check_out)] {
            if let Some(s) = &self.sides[i] {
                out.push(format!("{}: {}", l.t(title), s.path.display()));
            }
        }
        if let Some(g) = self.gap() {
            let film = self.film().map_or(String::new(), |f| format!(" ({})", clock(self.at as f32 / f.0)));
            out.push(format!("{:.1} % {}{film}", g.same, l.t(T::check_same)));
        }
        out.extend(self.notes(l));
        let mut n = 0;
        if let (Some(g), Some(i)) = (self.gap(), self.main()) {
            for s in &g.spots {
                n += 1;
                let px = |v: f32, of: usize| (v * of as f32).round() as i32;
                out.push(format!("{n}. {}: x {}–{} px, y {}–{} px", l.t(grade(s.how)), px(s.x, i.w), px(s.x + s.w, i.w), px(s.y, i.h), px(s.y + s.h, i.h)));
            }
        }
        if let Some((fps, _)) = self.film() {
            for (_, f) in self.finds() {
                n += 1;
                out.push(format!("{n}. {}–{} s: {} ({})", clock(f.from as f32 / fps), clock((f.to + 1) as f32 / fps), l.t(what(f.what)), l.t(grade(f.how))));
            }
        }
        out.join("\n")
    }
    /// What holds for the whole picture: moved, lighter, warmer, late.
    fn notes(&self, l: Lang) -> Vec<String> {
        let mut v = vec![];
        if !self.both() {
            return v;
        }
        if let (Some(a), Some(b)) = (self.info(0), self.info(1)) {
            let (ka, kb) = (a.w as f32 / a.h as f32, b.w as f32 / b.h as f32);
            if (ka / kb - 1.0).abs() > 0.01 {
                v.push(format!("{}: {} × {}, {} × {}", l.t(T::check_format), a.w, a.h, b.w, b.h));
            }
        }
        if let Some(g) = self.gap() {
            let (x, y) = g.shift;
            let part = |d: i32, more: T, less: T| (d != 0).then(|| format!("{} px {}", d.abs(), l.t(if d > 0 { more } else { less })));
            let moved: Vec<String> = [part(x, T::check_right, T::check_left), part(y, T::check_lower, T::check_higher)].into_iter().flatten().collect();
            if !moved.is_empty() {
                v.push(moved.join(", "));
            }
            let tone = |d: f32, more: T, less: T| (d.abs() >= 1.5).then(|| format!("{:.0} % {}", d.abs().max(1.0), l.t(if d > 0.0 { more } else { less })));
            v.extend(tone(g.light, T::check_lighter, T::check_darker));
            v.extend(tone(g.warm, T::check_warmer, T::check_cooler));
        }
        if let (Some(d), Some((fps, _))) = (self.study.as_ref().and_then(|s| s.late).filter(|d| *d != 0), self.film()) {
            v.push(format!("{:.2} s {}", d.abs() as f32 / fps, l.t(if d > 0 { T::check_later } else { T::check_earlier })));
        }
        v
    }

    /// Both next to each other with the places marked, for an agent that cannot open this page.
    fn sheet(&self) -> Option<image::RgbaImage> {
        let l: Vec<&Arc<Frame>> = (0..2).filter_map(|i| self.sides[i].as_ref()?.frame.as_ref().map(|f| &f.1)).collect();
        let a = l.first()?;
        let k = (1200.0 / a.w.max(a.h) as f32).min(1.0);
        let (w, h) = (((a.w as f32 * k) as usize).max(1), ((a.h as f32 * k) as usize).max(1));
        let gap = 16;
        let mut out = image::RgbaImage::from_pixel(((w + gap) * l.len() - gap) as u32, h as u32, image::Rgba([0, 0, 0, 255]));
        for (n, f) in l.iter().enumerate() {
            let f = f.fit(w, h);
            let from = (n * (w + gap)) as u32;
            for (i, p) in f.px.chunks_exact(4).enumerate() {
                out.put_pixel(from + (i % w) as u32, (i / w) as u32, image::Rgba([p[0], p[1], p[2], 255]));
            }
            for s in self.gap().iter().flat_map(|g| &g.spots) {
                let c = color(s.how).map(|v| (v * 255.0) as u8);
                let (x0, y0) = ((s.x * w as f32) as i32 - 3, (s.y * h as f32) as i32 - 3);
                let (x1, y1) = (((s.x + s.w) * w as f32) as i32 + 3, ((s.y + s.h) * h as f32) as i32 + 3);
                for y in y0.max(0)..=y1.min(h as i32 - 1) {
                    for x in x0.max(0)..=x1.min(w as i32 - 1) {
                        if x - x0 < 2 || x1 - x < 2 || y - y0 < 2 || y1 - y < 2 {
                            out.put_pixel(from + x as u32, y as u32, image::Rgba([c[0], c[1], c[2], 255]));
                        }
                    }
                }
            }
        }
        Some(out)
    }
}
impl Drop for Check {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

impl App {
    pub fn open_check(&mut self, p: Option<PathBuf>) {
        self.card = None;
        if self.check.as_ref().is_none_or(|c| c.closing) {
            self.drop_check();
            self.gen += 1;
            self.check = Some(Check::new(self.gen));
        }
        if let Some(p) = p {
            self.check_file(1, p);
        }
    }
    pub fn close_check(&mut self) {
        if let Some(c) = &mut self.check {
            c.closing = true;
            c.play = false;
            c.o.t = 0.0;
        }
    }
    fn drop_check(&mut self) {
        if let Some(mut c) = self.check.take() {
            let l: Vec<u64> = c.sides.iter_mut().filter_map(Option::take).map(|s| s.tex).chain([c.gap_tex]).collect();
            l.into_iter().for_each(|t| self.g.forget(t));
        }
    }
    /// A file that was dropped or chosen. Without a side it goes where the mouse is, or where there is room.
    pub fn check_drop(&mut self, p: PathBuf) {
        let Some(c) = &self.check else { return };
        let side = match (&c.sides[0], &c.sides[1]) {
            (Some(_), None) => 1,
            (None, Some(_)) => 0,
            _ => (self.mouse.0 > self.check_stage().cx()) as usize,
        };
        self.check_file(side, p);
    }
    fn check_file(&mut self, side: usize, p: PathBuf) {
        self.gen += 1;
        let (gen, send) = (self.gen, self.send.clone());
        let Some(c) = &mut self.check else { return };
        if let Some(old) = c.sides[side].replace(Side { gen, path: p.clone(), info: None, frame: None, tex: 0, player: None }) {
            self.g.forget(old.tex);
        }
        std::thread::spawn(move || send(Msg::Check(gen, News::Read(film::read(&p)))));
    }
    /// Starts over with what is there now.
    fn check_begin(&mut self) {
        self.gen += 1;
        let (gen, send) = (self.gen, self.send.clone());
        let Some(c) = &mut self.check else { return };
        c.stop.store(true, Relaxed);
        (c.round, c.stop, c.gap, c.study, c.weighing, c.picked) = (gen, Arc::default(), None, None, false, None);
        let film = c.film();
        let at = film.map_or(0, |f| (c.at as usize).min(f.1 - 1));
        c.at = at as f64;
        for i in 0..2 {
            let to = c.index(i, at);
            let Some(s) = &mut c.sides[i] else { continue };
            let (Some(info), Some((fps, _))) = (s.info.clone().filter(Info::moves), film) else { continue };
            let (send, gen) = (send.clone(), s.gen);
            // All run at the pace of the first one.
            s.player = Some(Player::open(s.path.clone(), Info { fps, ..info.clone() }, film::within(&info, 1920), to, move |n, f| send(Msg::Check(gen, News::Film(n, f)))));
            s.frame = None;
        }
        let films: Vec<(PathBuf, Info)> = c.sides.iter().flatten().filter_map(|s| Some((s.path.clone(), s.info.clone().filter(Info::moves)?))).collect();
        let mut l = films.into_iter();
        if let Some(a) = l.next() {
            film::study(a, l.next(), None, c.stop.clone(), move |s| send(Msg::Check(gen, News::Study(Box::new(s)))));
        }
        self.wake();
    }

    pub fn on_check(&mut self, gen: u64, n: News) {
        let Some(c) = &mut self.check else { return };
        let side = c.sides.iter().position(|s| s.as_ref().is_some_and(|s| s.gen == gen));
        match (n, side) {
            (News::File(side, p), _) if c.round == gen => self.check_file(side, p),
            (News::Read(Ok(Some((i, f)))), Some(k)) => {
                let s = c.sides[k].as_mut().unwrap();
                if let Some(f) = f {
                    s.tex = self.g.film(s.tex, f.w as u32, f.h as u32, &f.px);
                    s.frame = Some((0, Arc::new(f)));
                }
                s.info = Some(i);
                c.look.to(WHOLE);
                self.check_begin();
            }
            (News::Read(r), Some(k)) => {
                c.sides[k] = None;
                self.say(if r.is_err() { T::check_needs } else { T::check_bad }, 4.0);
            }
            (News::Film(n, f), Some(k)) => {
                let s = c.sides[k].as_mut().unwrap();
                s.tex = self.g.film(s.tex, f.w as u32, f.h as u32, &f.px);
                s.frame = Some((n, f));
            }
            (News::Gap(at, g, d), _) if c.round == gen => {
                c.weighing = false;
                c.gap = Some((at, *g));
                c.gap_tex = self.g.film(c.gap_tex, d.w as u32, d.h as u32, &d.px);
            }
            (News::Study(s), _) if c.round == gen => {
                let was = c.late();
                c.study = Some(*s);
                if c.late() != was {
                    c.gap = None;
                    self.check_seek(None);
                }
            }
            _ => {}
        }
        self.wake();
    }
    fn check_seek(&mut self, to: Option<f64>) {
        let Some(c) = &mut self.check else { return };
        if let (Some(t), Some((_, n))) = (to, c.film()) {
            c.at = t.clamp(0.0, (n - 1) as f64);
        }
        for i in 0..2 {
            let to = c.index(i, c.at as usize);
            if let Some(p) = c.sides[i].as_ref().and_then(|s| s.player.as_ref()) {
                p.show(to);
            }
        }
        self.wake();
    }
    /// Moves on. Returns whether something is still moving.
    pub fn check_tick(&mut self, dt: f32) -> bool {
        let send = self.send.clone();
        let Some(c) = &mut self.check else { return false };
        let went = c.ticked.elapsed().as_secs_f64().min(0.25);
        c.ticked = Instant::now();
        let m = c.o.step(dt) | c.look.0.step(dt);
        if c.closing && c.o.x < 0.01 {
            self.drop_check();
            return true;
        }
        let film = c.film().filter(|_| c.play);
        if let (Some((fps, n)), false) = (film, c.closing) {
            let mut at = c.at + went * (fps * c.pace) as f64;
            if at >= n as f64 {
                at = 0.0;
            }
            self.check_seek(Some(at));
        }
        let Some(c) = &mut self.check else { return false };
        let at = c.at as usize;
        if let (Some(a), Some(b), false, true) = (c.now(0), c.now(1), c.weighing, c.gap.as_ref().is_none_or(|g| g.0 != at)) {
            film::weigh(a.clone(), b.clone(), send, c.round, at);
            c.weighing = true;
        }
        m || film.is_some()
    }

    pub fn check_do(&mut self, d: Do) {
        let title = self.lang.t(T::check);
        let none = self.lang.t(T::no_dialog);
        let send = self.send.clone();
        match d {
            Do::Open => return self.open_check(None),
            Do::Close => return self.close_check(),
            Do::Give => return self.check_give(),
            _ => {}
        }
        let Some(c) = &mut self.check else { return };
        match d {
            Do::Choose(side) => {
                let gen = c.round;
                pictures::choose_any(title, none, send, move |p| Msg::Check(gen, News::File(side, p)));
            }
            Do::Remove(side) => {
                if let Some(s) = c.sides[side].take() {
                    self.g.forget(s.tex);
                }
                self.check_begin();
            }
            Do::Mode(m) => (c.mode, c.cut) = (m, 0.5),
            Do::Play => c.play = !c.play && c.film().is_some(),
            Do::Pace => c.pace = PACES[(PACES.iter().position(|p| *p == c.pace).unwrap_or(0) + 1) % PACES.len()],
            Do::Step(d) => {
                c.play = false;
                let to = c.at.floor() + d as f64;
                self.check_seek(Some(to));
            }
            Do::Find(i) => {
                let spots = c.gap().map_or(0, |g| g.spots.len());
                if c.picked == Some(i) && i < spots {
                    c.picked = None;
                    return c.look.to(WHOLE);
                }
                if i < spots {
                    let s = c.gap().unwrap().spots[i].clone();
                    let w = (s.w.max(s.h) * 2.2).clamp(0.06, 1.0);
                    c.look.to(Check::kept(Rect::new(s.x + s.w / 2.0 - w / 2.0, s.y + s.h / 2.0 - w / 2.0, w, w)));
                } else if let Some(from) = c.finds().get(i - spots).map(|f| f.1.from) {
                    c.play = false;
                    self.check_seek(Some(from as f64));
                }
                // Other places belong to another moment.
                if let Some(c) = &mut self.check {
                    c.picked = (i < spots).then_some(i);
                }
            }
            _ => {}
        }
    }
    /// Puts what was found into the message, with a picture of it.
    fn check_give(&mut self) {
        let Some(c) = &self.check else { return };
        let words = c.words(self.lang);
        let agent = self.focused().is_some_and(|s| !s.raw());
        if !agent {
            return self.copy(words);
        }
        let sheet = c.sheet();
        let p = cache().join(format!("check-{}.png", std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis())));
        let _ = std::fs::create_dir_all(cache());
        if sheet.is_some_and(|i| i.save(&p).is_ok()) {
            self.attach(p);
        }
        if !self.edit.is_empty() {
            self.edit.insert("\n\n");
        }
        self.edit.insert(&words);
        self.fold();
        self.close_check();
    }

    pub fn check_key(&mut self, key: &Key, digit: Option<u8>) {
        let far = if self.mods.shift_key() { 10 } else { 1 };
        match (key, digit) {
            (Key::Named(NamedKey::Escape), _) => match &mut self.check {
                Some(c) if c.look.goal().w < 0.999 => {
                    c.picked = None;
                    c.look.to(WHOLE);
                }
                _ => self.close_check(),
            },
            (Key::Named(NamedKey::Space), _) => self.check_do(Do::Play),
            (Key::Named(NamedKey::ArrowRight), _) => self.check_do(Do::Step(far)),
            (Key::Named(NamedKey::ArrowLeft), _) => self.check_do(Do::Step(-far)),
            (_, Some(d @ 1..=4)) => self.check_do(Do::Mode(MODES[d as usize - 1].0)),
            _ => {}
        }
    }
    /// The mouse button goes down. Returns what is dragged from now on.
    pub fn check_press(&mut self, d: &Do, twice: bool) -> Option<Drag> {
        let (x, y) = self.mouse;
        let s = self.check_stage();
        let c = self.check.as_mut()?;
        match d {
            Do::Time => {
                c.play = false;
                self.check_time(x);
                Some(Drag::CheckTime)
            }
            Do::Stage if twice => {
                c.look.to(WHOLE);
                Some(Drag::None)
            }
            Do::Stage if c.both() && c.mode == Mode::Slide && (x - s.x - c.cut * s.w).abs() < 18.0 => Some(Drag::CheckCut),
            Do::Stage if c.both() && c.mode == Mode::Over && (x - s.x - c.cut * s.w).abs() < 18.0 && y > s.bottom() - 44.0 => Some(Drag::CheckCut),
            Do::Stage => Some(Drag::CheckMove { x, y, look: c.look.goal() }),
            _ => None,
        }
    }
    pub fn check_drag(&mut self, x: f32, y: f32) {
        let s = self.check_stage();
        if let Drag::CheckTime = self.drag {
            return self.check_time(x);
        }
        let Some(c) = &mut self.check else { return };
        match &self.drag {
            Drag::CheckCut => c.cut = ((x - s.x) / s.w).clamp(0.0, 1.0),
            Drag::CheckMove { x: x0, y: y0, look } => {
                let p = c.place(&c.places(s)[0], *look);
                c.look.snap(Check::kept(Rect { x: look.x - (x - x0) / p.w, y: look.y - (y - y0) / p.h, ..*look }));
            }
            _ => {}
        }
    }
    fn check_time(&mut self, x: f32) {
        let r = self.check_track();
        let n = self.check.as_ref().and_then(Check::film).map_or(1, |f| f.1);
        self.check_seek(Some((((x - r.x) / r.w).clamp(0.0, 1.0) * (n - 1) as f32).round() as f64));
    }
    pub fn check_scroll(&mut self, dy: f32, lines: bool) {
        let (x, y) = self.mouse;
        let s = self.check_stage();
        let Some(c) = &mut self.check else { return };
        if let Some(p) = c.places(s).into_iter().find(|p| p.has(x, y)) {
            c.zoom(&p, (if lines { dy * 0.25 } else { dy / 200.0 }).exp(), x, y);
        }
    }

    // ── Drawing ──

    fn check_wide(&self) -> bool {
        self.w >= 900.0
    }
    fn check_stage(&self) -> Rect {
        self.check_room(self.check.as_ref().is_some_and(|c| c.film().is_some()))
    }
    fn check_room(&self, film: bool) -> Rect {
        let right = if self.check_wide() { PANEL + 28.0 } else { 16.0 };
        Rect::new(16.0, HEAD, (self.w - 16.0 - right).max(50.0), (self.h - HEAD - if film { TIME } else { 16.0 }).max(50.0))
    }
    fn check_track(&self) -> Rect {
        let s = self.check_room(true);
        Rect::new(s.x, s.bottom() + 12.0, s.w, 44.0)
    }

    pub fn paint_check(&mut self) {
        let Some(c) = self.check.take() else { return };
        self.b.free(self.w, self.h);
        let all = Rect::new(0.0, 0.0, self.w, self.h);
        let o = c.o.x.clamp(0.0, 1.0);
        self.b.alpha = 1.0;
        self.b.boxed(all, 0.0, ground(0, o));
        self.b.alpha = o;
        self.hot(all, Act::Nothing);
        self.check_head(&c);
        let s = self.check_room(c.film().is_some());
        if c.sides.iter().all(Option::is_none) {
            // Nothing there yet: two places to drop something.
            let w = (self.w - 48.0) / 2.0;
            self.check_empty(Rect { w, ..s }, 0);
            self.check_empty(Rect { x: s.x + w + 16.0, w, ..s }, 1);
        } else {
            self.check_pictures(&c, s);
        }
        if self.check_wide() && c.sides.iter().any(Option::is_some) {
            self.check_panel(&c, Rect::new(self.w - PANEL - 16.0, HEAD, PANEL, self.h - HEAD - 16.0));
        }
        if c.film().is_some() {
            self.check_timeline(&c);
        }
        self.b.free(self.w, self.h);
        self.b.alpha = 1.0;
        self.check = Some(c);
    }

    /// The name, the ways to compare, and what is laid in.
    fn check_head(&mut self, c: &Check) {
        let cy = HEAD / 2.0;
        let l = self.lang;
        let title = self.txt(24.0, cy, l.t(T::check), 16.0, 650, t1());
        self.round(self.w - 36.0, cy, 36.0, icons::X, 16.0, Act::Check(Do::Close));
        if c.both() {
            let ws: Vec<f32> = MODES.iter().map(|m| self.t.width(&self.b, l.t(m.1), 14.0, 550) + 28.0).collect();
            let w = ws.iter().sum::<f32>() + 8.0;
            let mut x = ((self.w - w) / 2.0).max(24.0 + title + 24.0);
            self.b.framed(Rect::new(x, cy - 20.0, w, 40.0), 20.0, veil(0.05), veil(0.08), 1.0);
            x += 4.0;
            for ((m, title), w) in MODES.iter().zip(ws) {
                let act = Act::Check(Do::Mode(*m));
                let (on, warm) = (c.mode == *m, self.warm(&act));
                let r = Rect::new(x, cy - 16.0, w, 32.0);
                self.b.boxed(r, 16.0, veil(if on { 0.16 } else { 0.07 * warm }));
                self.mid(r.cx(), cy, l.t(*title), 14.0, 550, if on || warm > 0.5 { t1() } else { t2() });
                self.hot(r, act);
                x += w;
            }
        }
    }

    fn check_empty(&mut self, r: Rect, side: usize) {
        let act = Act::Check(Do::Choose(side));
        let warm = self.warm(&act);
        self.b.framed(r, 24.0, veil(0.03 + 0.03 * warm), veil(0.10 + 0.10 * warm), 1.0);
        let (title, sub) = if side == 0 { (T::check_ref, T::check_ref_sub) } else { (T::check_out, T::check_out_sub) };
        let cy = r.cy();
        self.icon(r.cx(), cy - 52.0, icons::PICTURE, 30.0, 1.7, t2());
        self.mid(r.cx(), cy, self.lang.t(title), 18.0, 650, t1());
        for (i, t) in [sub, T::check_drop].into_iter().enumerate() {
            let t = self.t.fit(&self.b, self.lang.t(t), r.w - 24.0, 14.0, 420);
            self.mid(r.cx(), cy + 28.0 + 22.0 * i as f32, &t, 14.0, 420, if i == 0 { t2() } else { t3() });
        }
        self.hot(r, act);
    }

    fn check_pictures(&mut self, c: &Check, s: Rect) {
        let look = c.look.now();
        let tex = |i: usize| c.sides[i].as_ref().map_or(0, |s| s.tex);
        let o = self.b.alpha;
        let whole = [0.0, 0.0, 1.0, 1.0];
        let places = c.places(s);
        for (i, r) in places.iter().enumerate() {
            let p = c.place(r, look);
            self.b.clip = *r;
            self.hot(*r, Act::Check(Do::Stage));
            // What is drawn here: which of them, and from where to where.
            let one = if places.len() == 2 { i } else { c.info(0).is_none() as usize };
            let x = s.x + c.cut * s.w;
            let mut lay = |r: Rect, tex: u64, a: f32| {
                if tex > 0 {
                    self.b.clip = r;
                    self.b.picture(p, 0.0, tex, a * o, whole);
                }
            };
            if !c.both() || c.mode == Mode::Pair {
                lay(*r, tex(one), 1.0);
            } else {
                match c.mode {
                    Mode::Slide => {
                        lay(Rect { w: x - r.x, ..*r }, tex(0), 1.0);
                        lay(Rect { x, w: r.right() - x, ..*r }, tex(1), 1.0);
                    }
                    Mode::Over => {
                        lay(*r, tex(0), 1.0);
                        lay(*r, tex(1), c.cut);
                    }
                    _ => lay(*r, c.gap_tex, 1.0),
                }
            }
            self.b.clip = *r;
            let spots = c.gap.as_ref().filter(|g| c.both() && !c.play && g.0 == c.at as usize).map_or(&[][..], |g| &g.1.spots);
            for (n, q) in spots.iter().enumerate() {
                let on = c.picked == Some(n);
                let k = 5.0;
                let b = Rect::new(p.x + q.x * p.w - k, p.y + q.y * p.h - k, q.w * p.w + 2.0 * k, q.h * p.h + 2.0 * k);
                self.b.framed(b, 8.0, [0.0; 4], fade(color(q.how), if on { 1.0 } else { 0.75 }), if on { 2.5 } else { 1.5 });
                let m = Rect::new(b.x - 1.0, (b.y - 22.0).max(r.y + 2.0), 20.0, 20.0);
                self.b.boxed(m, 10.0, color(q.how));
                self.mid(m.cx(), m.cy(), &(n + 1).to_string(), 12.0, 700, rgb(0, 1.0));
            }
            // What of the picture is in sight.
            let r = p.cut(r);
            // Which is which.
            let names: &[(usize, bool)] = if places.len() == 2 { &[(i, false)][..] } else if !c.both() { &[(one, false)] } else if c.mode == Mode::Differ { &[] } else { &[(0, false), (1, true)] };
            for (side, right) in names {
                let t = self.lang.t(if *side == 0 { T::check_ref } else { T::check_out });
                let w = self.t.width(&self.b, t, 13.0, 600) + 22.0;
                let b = Rect::new(if *right { r.right() - w - 10.0 } else { r.x + 10.0 }, r.y + 10.0, w, 28.0);
                self.b.boxed(b, 14.0, rgb(0, 0.62));
                self.mid(b.cx(), b.cy(), t, 13.0, 600, rgb(0xffffff, 0.92));
            }
            if c.both() && c.mode == Mode::Slide {
                self.b.boxed(Rect::new(x - 1.0, r.y, 2.0, r.h), 0.0, rgb(0xffffff, 0.9));
                self.b.halo(Rect::new(x - 18.0, r.cy() - 18.0, 36.0, 36.0), 18.0, 10.0, rgb(0, 0.5), -1.0, 0.0);
                self.b.boxed(Rect::new(x - 18.0, r.cy() - 18.0, 36.0, 36.0), 18.0, rgb(0xffffff, 0.96));
                self.icon(x - 6.0, r.cy(), icons::BACK, 13.0, 2.4, rgb(0x111111, 1.0));
                self.icon(x + 6.0, r.cy(), icons::NEXT, 13.0, 2.4, rgb(0x111111, 1.0));
            }
            if c.both() && c.mode == Mode::Over {
                let y = r.bottom() - 22.0;
                self.b.boxed(Rect::new(r.x, y - 2.0, r.w, 4.0), 2.0, rgb(0xffffff, 0.25));
                self.b.boxed(Rect::new(x - 9.0, y - 9.0, 18.0, 18.0), 9.0, rgb(0xffffff, 0.96));
            }
        }
        self.b.free(self.w, self.h);
        self.b.alpha = o;
        if look.w < 0.99 {
            // How large one point of the file is on the screen.
            let k = c.main().map_or(1.0, |i| c.place(&places[0], look).w * self.scale / i.w as f32);
            let t = format!("{:.0} %", k * 100.0);
            let w = self.t.width(&self.b, &t, 13.0, 600) + 22.0;
            let b = Rect::new(s.x + 10.0, s.bottom() - 38.0, w, 28.0);
            self.b.boxed(b, 14.0, rgb(0, 0.62));
            self.mid(b.cx(), b.cy(), &t, 13.0, 600, rgb(0xffffff, 0.92));
        }
    }

    /// At the right: the two files, how much looks the same, and what does not.
    fn check_panel(&mut self, c: &Check, r: Rect) {
        let l = self.lang;
        let mut y = r.y;
        for side in 0..2 {
            let b = Rect::new(r.x, y, r.w, 52.0);
            y += 60.0;
            let act = Act::Check(Do::Choose(side));
            let warm = self.warm(&act);
            self.b.framed(b, 16.0, veil(0.04 + 0.04 * warm), veil(0.07), 1.0);
            self.hot(b, act);
            let name = l.t(if side == 0 { T::check_ref } else { T::check_out });
            match &c.sides[side] {
                Some(s) => {
                    self.txt(b.x + 16.0, b.y + 17.0, name, 12.0, 550, t3());
                    let facts = s.info.as_ref().map_or(String::new(), |i| format!("{} × {}", i.w, i.h));
                    let w = self.t.width(&self.b, &facts, 12.0, 450);
                    self.txt(b.right() - 48.0 - w, b.y + 17.0, &facts, 12.0, 450, t3());
                    let file = s.path.file_name().map_or(String::new(), |n| n.to_string_lossy().into());
                    let file = self.t.fit(&self.b, &file, b.w - 66.0, 14.0, 550);
                    self.txt(b.x + 16.0, b.y + 35.0, &file, 14.0, 550, t1());
                    self.round(b.right() - 24.0, b.cy(), 30.0, icons::X, 13.0, Act::Check(Do::Remove(side)));
                }
                None => {
                    self.txt(b.x + 16.0, b.cy(), name, 14.0, 550, t1());
                    let t = self.t.fit(&self.b, l.t(T::check_add), b.w - 130.0, 13.0, 420);
                    let w = self.t.width(&self.b, &t, 13.0, 420);
                    self.txt(b.right() - 16.0 - w, b.cy(), &t, 13.0, 420, t3());
                }
            }
        }
        y += 12.0;
        // The study of the whole film knows every picture, also while it plays.
        let gap = c.gap();
        let same = gap.map(|g| g.same).or_else(|| c.study.as_ref().filter(|_| c.both() && c.play)?.same.get(c.at as usize).copied());
        if let Some(same) = same {
            let n = format!("{same:.1}").replace('.', if l == Lang::De { "," } else { "." });
            let w = self.txt(r.x, y + 22.0, &n, 44.0, 650, t1());
            self.txt(r.x + w + 8.0, y + 30.0, "%", 20.0, 550, t2());
            y += 52.0;
            let b = Rect::new(r.x, y, r.w, 6.0);
            self.b.boxed(b, 3.0, veil(0.10));
            self.b.boxed(Rect { w: (b.w * same / 100.0).max(6.0), ..b }, 3.0, theme::glow(theme::ACCENT, 1.0));
            y += 24.0;
            self.txt(r.x, y, l.t(T::check_same), 14.0, 450, t2());
            y += 22.0;
        }
        for n in c.notes(l) {
            let n = self.t.fit(&self.b, &n, r.w, 14.0, 450);
            self.txt(r.x, y, &n, 14.0, 450, t2());
            y += 21.0;
        }
        let foot = r.bottom() - 60.0;
        let film = c.film();
        // Everything that stands out, first in this picture, then in the whole film.
        let mut rows: Vec<(u8, String, String)> = gap.map_or(vec![], |g| {
            let i = c.main().unwrap();
            let px = |v: f32, of: usize| (v * of as f32).round() as i32;
            g.spots.iter().map(|s| (s.how, l.t(grade(s.how)).into(), format!("{} × {} px", px(s.w, i.w), px(s.h, i.h)))).collect()
        });
        let spots = rows.len();
        if let Some((fps, _)) = film {
            rows.extend(c.finds().iter().map(|(_, f)| (f.how, l.t(what(f.what)).into(), clock(f.from as f32 / fps))));
        }
        y += 14.0;
        for (i, (how, text, right)) in rows.iter().enumerate() {
            if i == spots && i > 0 {
                y += 14.0;
            }
            if i == 0 || i == spots {
                self.txt(r.x, y + 6.0, l.t(if i < spots { T::check_places } else { T::check_moments }), 13.0, 600, t3());
                y += 26.0;
            }
            if y + 40.0 > foot {
                self.txt(r.x + 12.0, y + 8.0, &format!("+ {}", rows.len() - i), 13.0, 550, t3());
                break;
            }
            let act = Act::Check(Do::Find(i));
            let warm = self.warm(&act);
            let b = Rect::new(r.x, y, r.w, 38.0);
            self.b.boxed(b, 12.0, veil(if c.picked == Some(i) { 0.12 } else { 0.07 * warm }));
            let m = Rect::new(b.x + 10.0, b.cy() - 10.0, 20.0, 20.0);
            if i < spots {
                self.b.boxed(m, 10.0, color(*how));
                self.mid(m.cx(), m.cy(), &(i + 1).to_string(), 12.0, 700, rgb(0, 1.0));
            } else {
                self.b.boxed(m.inset(6.0), 4.0, color(*how));
            }
            let w = self.t.width(&self.b, right, 13.0, 450);
            let text = self.t.fit(&self.b, text, b.w - 60.0 - w, 14.0, 500);
            self.txt(b.x + 40.0, b.cy(), &text, 14.0, 500, t1());
            self.txt(b.right() - 12.0 - w, b.cy(), right, 13.0, 450, t3());
            self.hot(b, act);
            y += 40.0;
        }
        let looking = c.study.as_ref().map_or(film.is_some(), |s| s.done < 1.0);
        if rows.is_empty() && !looking && (gap.is_some() || film.is_some()) {
            self.icon(r.x + 9.0, y + 8.0, icons::CHECK, 16.0, 2.2, t2());
            self.txt(r.x + 28.0, y + 8.0, l.t(T::check_none), 14.0, 500, t2());
        }
        if gap.is_some() || film.is_some() && !looking {
            let agent = self.focused().is_some_and(|s| !s.raw());
            let act = Act::Check(Do::Give);
            let warm = self.warm(&act);
            let b = Rect::new(r.x, r.bottom() - 46.0, r.w, 46.0);
            self.b.boxed(b, 23.0, fade(theme::glow(theme::ACCENT, 1.0), 0.86 + 0.14 * warm));
            self.mid(b.cx(), b.cy(), l.t(if agent { T::check_give } else { T::check_copy }), 15.0, 620, theme::on_accent());
            self.hot(b, act);
        }
    }

    fn check_timeline(&mut self, c: &Check) {
        let Some((fps, n)) = c.film() else { return };
        let r = self.check_track();
        self.hot(r, Act::Check(Do::Time));
        self.b.framed(r, 12.0, veil(0.04), veil(0.07), 1.0);
        self.b.clip = r;
        let x = |i: f32| r.x + r.w * i / (n - 1).max(1) as f32;
        if let Some(s) = &c.study {
            // How far both are apart, or how much one moves.
            let l: Vec<f32> = if c.both() && !s.same.is_empty() { s.same.iter().map(|v| ((100.0 - v) / 100.0).sqrt()).collect() } else { let top = s.moves.iter().copied().fold(4.0, f32::max); s.moves.iter().map(|v| (v / top).sqrt()).collect() };
            let bars = (r.w / 3.0) as usize;
            for b in 0..bars {
                let (from, to) = (b * n / bars, ((b + 1) * n / bars).max(b * n / bars + 1));
                let v = l.get(from..to.min(l.len()).max(from)).map_or(0.0, |v| v.iter().copied().fold(0.0, f32::max)).min(1.0);
                let h = (r.h - 10.0) * v;
                if h > 0.5 {
                    self.b.boxed(Rect::new(r.x + b as f32 * 3.0, r.bottom() - 4.0 - h, 2.0, h), 1.0, veil(0.22));
                }
            }
            for (_, f) in c.finds() {
                let (a, b) = (x(f.from as f32), x(f.to as f32 + 1.0));
                self.b.boxed(Rect::new(a, r.y, (b - a).max(3.0), r.h), 2.0, fade(color(f.how), 0.28));
                self.b.boxed(Rect::new(a, r.y, (b - a).max(3.0), 4.0), 2.0, color(f.how));
            }
            for f in s.finds[0].iter().filter(|f| f.what == What::Cut) {
                self.b.boxed(Rect::new(x(f.from as f32), r.y, 1.0, r.h), 0.0, veil(0.35));
            }
            if s.done < 1.0 {
                self.b.boxed(Rect::new(r.x, r.bottom() - 2.0, r.w * s.done, 2.0), 1.0, theme::glow(theme::ACCENT, 1.0));
            }
        }
        self.b.free(self.w, self.h);
        let at = c.at as usize;
        let px = x(at as f32).clamp(r.x + 1.0, r.right() - 1.0);
        self.b.boxed(Rect::new(px - 1.0, r.y - 4.0, 2.0, r.h + 8.0), 1.0, t1());
        let cy = r.bottom() + 28.0;
        self.round(r.x + 18.0, cy, 36.0, icons::BACK, 16.0, Act::Check(Do::Step(-1)));
        self.round(r.x + 56.0, cy, 40.0, if c.play { icons::PAUSE } else { icons::PLAY }, 18.0, Act::Check(Do::Play));
        self.round(r.x + 94.0, cy, 36.0, icons::NEXT, 16.0, Act::Check(Do::Step(1)));
        let t = format!("{} / {}", clock(at as f32 / fps), clock(n as f32 / fps));
        let w = self.txt(r.x + 126.0, cy, &t, 14.0, 550, t1());
        self.txt(r.x + 126.0 + w + 14.0, cy, &format!("{} {}", self.lang.t(T::check_frame), at + 1), 14.0, 420, t3());
        let act = Act::Check(Do::Pace);
        let warm = self.warm(&act);
        let t = format!("{} ×", c.pace).replace('.', if self.lang == Lang::De { "," } else { "." });
        let w = self.t.width(&self.b, &t, 14.0, 600) + 24.0;
        let b = Rect::new(r.right() - w, cy - 16.0, w, 32.0);
        self.b.boxed(b, 16.0, veil(0.06 + 0.06 * warm));
        self.mid(b.cx(), cy, &t, 14.0, 600, t1());
        self.hot(b, act);
        if c.study.as_ref().is_none_or(|s| s.done < 1.0) {
            let t = self.lang.t(T::check_looking);
            let tw = self.t.width(&self.b, t, 13.0, 420);
            if r.x + 420.0 + tw < b.x {
                self.txt(b.x - 16.0 - tw, cy, t, 13.0, 420, t3());
            }
        }
    }
}
