//! Pictures behind the sessions: adding them, how each of them is shown, and painting the one that is chosen.

use crate::app::{Act, App, Pic};
use crate::config::{self, Wall};
use crate::gfx::mix;
use crate::host::{Msg, Send};
use crate::icons;
use crate::lang::T;
use crate::pictures;
use crate::settings::{Pick, Slide};
use crate::spring::Rect;
use crate::theme::{self, veil};
use crate::view::{blue, item, t1, t2, t3, Row, CLEAR};
use image::{DynamicImage, ImageDecoder, RgbaImage};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The longest side of a picture in the window, and in the list.
const LARGE: u32 = 3840;
const SMALL: u32 = 480;
/// So many of them stand side by side in the list.
const SIDE: usize = 4;
const GAP: f32 = 10.0;

/// What the threads that read pictures report.
pub enum News {
    /// A new one, already in our own folder, and how bright it is.
    Added(PathBuf, f32),
    /// For the list. None if it cannot be read.
    Small(String, Option<RgbaImage>),
    /// For the window: its file, how blurred it is, and the sharp one to go on with.
    Large(String, f32, Option<(RgbaImage, Arc<RgbaImage>)>),
}

/// The one that is painted.
struct Shown {
    file: String,
    blur: f32,
    pic: Pic,
}

#[derive(Default)]
pub struct Walls {
    shown: Option<Shown>,
    /// What is being read right now.
    waits: Option<(String, f32)>,
    /// Those that could not be read. They are not tried again and again.
    bad: Vec<String>,
    /// The sharp one, only while the settings are open.
    sharp: Option<(String, Arc<RgbaImage>)>,
    small: HashMap<String, Option<Pic>>,
    /// How the last one was shown, for the moment in which it goes.
    was: Option<Wall>,
}

/// Where our copies are, so that a picture stays when its file is moved or deleted.
fn folder() -> PathBuf {
    config::data().join("backgrounds")
}

fn open(p: &Path, side: u32) -> Option<RgbaImage> {
    let mut d = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let turn = d.orientation().ok();
    let mut i = DynamicImage::from_decoder(d).ok()?;
    if let Some(t) = turn {
        i.apply_orientation(t);
    }
    let mut i = if i.width().max(i.height()) > side { i.thumbnail(side, side) } else { i }.into_rgba8();
    for p in i.pixels_mut() {
        let a = p.0[3] as u32;
        for c in &mut p.0[..3] {
            *c = (*c as u32 * a / 255) as u8;
        }
    }
    Some(i)
}

/// `by` runs from 0 to 1. What is that soft needs few pixels, so it is made small first, which also is a lot faster.
fn blurred(i: &RgbaImage, by: f32) -> RgbaImage {
    let far = by.clamp(0.0, 1.0).powf(1.5) * 0.03 * i.width().max(i.height()) as f32;
    if far < 0.3 {
        return i.clone();
    }
    let k = (far / 4.0).max(1.0);
    let [w, h] = [i.width(), i.height()].map(|v| ((v as f32 / k).round() as u32).max(1));
    let small = if k > 1.0 { image::imageops::thumbnail(i, w, h) } else { i.clone() };
    image::imageops::fast_blur(&small, far / k)
}

/// Lets the user choose pictures, and copies them into our folder.
pub fn choose(title: &'static str, none: &'static str, bad: &'static str, send: Send) {
    let to = send.clone();
    pictures::choose_to(title, none, send, move |p| match keep(&p) {
        Some((p, bright)) => to(Msg::Wall(News::Added(p, bright))),
        None => to(Msg::Note(format!("{bad}: {}", p.file_name().unwrap_or_default().to_string_lossy()))),
    });
}
fn keep(p: &Path) -> Option<(PathBuf, f32)> {
    let bright = brightness(&open(p, 8)?);
    std::fs::create_dir_all(folder()).ok()?;
    let name = |n: usize| {
        let (stem, end) = (p.file_stem().unwrap_or_default().to_string_lossy(), p.extension().unwrap_or_default().to_string_lossy());
        folder().join(if n == 0 { format!("{stem}.{end}") } else { format!("{stem} {n}.{end}") })
    };
    let to = (0..1000).map(name).find(|p| !p.exists())?;
    std::fs::copy(p, &to).ok()?;
    Some((to, bright))
}
/// From 0 to 1, on average.
fn brightness(i: &RgbaImage) -> f32 {
    let sum: f32 = i.pixels().map(|p| 0.2126 * p.0[0] as f32 + 0.7152 * p.0[1] as f32 + 0.0722 * p.0[2] as f32).sum();
    sum / 255.0 / (i.width() * i.height()).max(1) as f32
}
/// How much of a picture has to be covered so that text on it can be read: the brighter it is, the more. On a light
/// background, where text is dark, it is the other way round.
fn cover_for(bright: f32, light: bool) -> f32 {
    let off = if light { 1.0 - bright } else { bright };
    ((1.0 - 0.2 / off.max(0.01)) * 20.0).round().clamp(10.0, 16.0) / 20.0
}

/// Where a picture lies in the window. It fills it, or is seen as a whole, and `x` and `y` say which part or where.
fn place(w: &Wall, shape: (f32, f32), window: (f32, f32)) -> Rect {
    let (a, b) = (window.0 / shape.0.max(1.0), window.1 / shape.1.max(1.0));
    let k = if w.whole { a.min(b) } else { a.max(b) } * w.zoom.clamp(1.0, 4.0);
    let (pw, ph) = (shape.0 * k, shape.1 * k);
    Rect::new((window.0 - pw) * w.x.clamp(0.0, 1.0), (window.1 - ph) * w.y.clamp(0.0, 1.0), pw, ph)
}

impl App {
    /// The picture that is chosen, if there is one.
    pub fn wall(&self) -> Option<&Wall> {
        self.cfg.walls.iter().find(|w| !w.file.is_empty() && w.file == self.cfg.wall)
    }
    fn wall_now(&self) -> Option<&Wall> {
        self.wall().or(self.walls.was.as_ref())
    }
    pub fn wall_mut(&mut self) -> Option<&mut Wall> {
        self.cfg.walls.iter_mut().find(|w| !w.file.is_empty() && w.file == self.cfg.wall)
    }
    /// How far a picture is there: 1 it is, 0 it is not, and in between while it comes and goes.
    fn walled(&self) -> f32 {
        self.wall_o.x.clamp(0.0, 1.0)
    }
    pub fn wall_there(&self) -> bool {
        self.walled() > 0.0 && self.walls.shown.is_some()
    }
    /// How strong the light behind the glass is over the picture.
    pub fn wall_light(&self) -> f32 {
        1.0 - self.walled() * (1.0 - self.wall_now().map_or(1.0, |w| w.light.clamp(0.0, 1.0)))
    }
    /// How much a session covers of what lies behind it: `plain` without a picture, and what is set for it with one.
    pub fn wall_cover(&self, plain: f32) -> f32 {
        plain + (self.wall_now().map_or(plain, |w| w.cover.clamp(0.0, 1.0)) - plain) * self.walled()
    }

    /// Reads what is needed, and forgets what is not. Called before each frame.
    pub fn walls_tick(&mut self, open: bool) {
        if !open {
            self.walls.sharp = None;
        }
        let want = self.wall().map(|w| (w.file.clone(), w.blur));
        let there = matches!((&want, &self.walls.shown), (Some(w), Some(s)) if w.0 == s.file);
        self.wall_o.t = there as u8 as f32;
        if want.is_none() && self.wall_o.x < 0.01 {
            if let Some(s) = self.walls.shown.take() {
                self.g.forget(s.pic.tex);
            }
        }
        let Some((file, blur)) = want else { return };
        let done = self.walls.shown.as_ref().is_some_and(|s| s.file == file && s.blur == blur);
        // One after the other: while a slider moves, those in between are left out.
        if done || self.walls.waits.is_some() || self.walls.bad.contains(&file) {
            return;
        }
        self.walls.waits = Some((file.clone(), blur));
        let sharp = self.walls.sharp.clone().filter(|s| s.0 == file).map(|s| s.1);
        let send = self.send.clone();
        std::thread::spawn(move || {
            let got = sharp.or_else(|| self::open(Path::new(&file), LARGE).map(Arc::new)).map(|s| (blurred(&s, blur), s));
            send(Msg::Wall(News::Large(file, blur, got)));
        });
    }

    pub fn on_wall(&mut self, n: News) {
        match n {
            News::Added(p, bright) => {
                let file = p.to_string_lossy().to_string();
                self.walls.bad.retain(|b| *b != file);
                self.cfg.walls.push(Wall { file: file.clone(), cover: cover_for(bright, theme::light()), ..Default::default() });
                self.cfg.wall = file;
                self.cfg.save();
            }
            News::Small(file, i) => {
                let pic = i.map(|i| Pic { tex: self.g.add_picture(i.width(), i.height(), &i), w: i.width() as f32, h: i.height() as f32 });
                self.walls.small.insert(file, pic);
            }
            News::Large(file, blur, got) => {
                self.walls.waits = None;
                match got {
                    // Another one was chosen in the meantime.
                    _ if self.cfg.wall != file => {}
                    Some((i, sharp)) => {
                        if let Some(s) = self.walls.shown.take() {
                            self.g.forget(s.pic.tex);
                        }
                        // The same shape as the sharp one, though it may have fewer pixels.
                        let pic = Pic { tex: self.g.add_picture(i.width(), i.height(), &i), w: sharp.width() as f32, h: sharp.height() as f32 };
                        self.walls.sharp = Some((file.clone(), sharp));
                        self.walls.shown = Some(Shown { file, blur, pic });
                    }
                    None => {
                        self.say(T::wall_bad, 5.0);
                        self.walls.bad.push(file);
                    }
                }
            }
        }
        self.wake();
    }

    /// Paints it below everything else.
    pub fn paint_wall(&mut self) {
        let o = self.walled();
        let Some((tex, shape)) = self.walls.shown.as_ref().filter(|_| o > 0.0).map(|s| (s.pic.tex, (s.pic.w, s.pic.h))) else { return };
        let Some(w) = self.wall_now().cloned() else { return };
        let r = place(&w, shape, (self.w, self.h));
        self.b.wall(r, tex, o * w.opacity.clamp(0.0, 1.0), w.colour.clamp(0.0, 2.0));
        self.walls.was = Some(w);
    }

    // ── In the settings ──

    /// What stands behind the row that leads to them.
    pub fn wall_name(&self) -> String {
        self.wall().and_then(|w| Path::new(&w.file).file_stem()).map_or_else(|| self.lang.t(T::wall_none).into(), |n| n.to_string_lossy().into())
    }

    pub fn wall_rows(&self) -> Vec<Row> {
        let l = self.lang;
        let mut v = vec![Row::Walls];
        let Some(w) = self.wall() else {
            v.push(Row::Note(l.t(T::wall_how).into()));
            return v;
        };
        v.push(Row::Title(l.t(T::wall_this).into()));
        v.push(Row::Choice { text: l.t(T::wall_size).into(), options: [(T::wall_fill, false), (T::wall_whole, true)].map(|(t, on)| (l.t(t).to_string(), Act::Choose(Pick::Whole(on)), w.whole == on)).into() });
        v.extend([(T::wall_zoom, Slide::Zoom), (T::wall_x, Slide::Across), (T::wall_y, Slide::Down)].map(|(t, s)| self.slider(t, s)));
        v.push(Row::Title(String::new()));
        v.extend([(T::wall_opacity, Slide::Opacity), (T::glass_blur, Slide::Soft), (T::wall_colour, Slide::Colour), (T::wall_cover, Slide::Cover)].map(|(t, s)| self.slider(t, s)));
        // Without glass there is no light behind it.
        if self.cfg.glass.on && self.cfg.glass.backdrop > 0.0 {
            v.push(self.slider(T::wall_light, Slide::Over));
        }
        v.push(Row::Title(String::new()));
        v.push(item(icons::RESET, l.t(T::wall_reset), Act::PlainWall));
        v.push(item(icons::X, l.t(if self.form.sure { T::remove_sure } else { T::wall_remove }), Act::RemoveWall));
        v
    }

    pub fn wall_do(&mut self, a: Act) {
        match a {
            Act::Wall(file) => {
                self.form.sure = false;
                // One that could not be read gets another try with a click.
                self.walls.bad.retain(|b| *b != file);
                self.cfg.wall = file;
            }
            Act::AddWall => {
                self.form.sure = false;
                let l = self.lang;
                return choose(l.t(T::wall_add), l.t(T::no_dialog), l.t(T::wall_bad), self.send.clone());
            }
            Act::PlainWall => {
                let sharp = self.walls.sharp.as_ref().filter(|s| s.0 == self.cfg.wall);
                let cover = sharp.map_or(Wall::default().cover, |s| cover_for(brightness(&image::imageops::thumbnail(&*s.1, 8, 8)), theme::light()));
                if let Some(w) = self.wall_mut() {
                    *w = Wall { file: std::mem::take(&mut w.file), cover, ..Default::default() };
                }
            }
            Act::RemoveWall if !self.form.sure => {
                self.form.sure = true;
                return;
            }
            Act::RemoveWall => {
                self.form.sure = false;
                let file = std::mem::take(&mut self.cfg.wall);
                self.cfg.walls.retain(|w| w.file != file);
                if let Some(Some(p)) = self.walls.small.remove(&file) {
                    self.g.forget(p.tex);
                }
                // Only our copy goes. A file that the user wrote into the settings stays where it is.
                if Path::new(&file).parent() == Some(&folder()) {
                    let _ = std::fs::remove_file(&file);
                }
            }
            _ => return,
        }
        self.cfg.save();
    }

    fn tile(&self, inner: f32) -> (f32, f32) {
        let w = ((inner - GAP * (SIDE - 1) as f32) / SIDE as f32).floor();
        (w, (w * 0.625).floor())
    }
    /// None, all pictures, and one more to add another.
    pub fn walls_height(&self, inner: f32) -> f32 {
        let lines = (self.cfg.walls.len() + 2).div_ceil(SIDE);
        lines as f32 * (self.tile(inner).1 + GAP) + 6.0
    }
    pub fn walls_row(&mut self, r: Rect) {
        let r = Rect::new(r.x + 14.0, r.y + 4.0, r.w - 28.0, r.h);
        let (w, h) = self.tile(r.w);
        let files: Vec<String> = self.cfg.walls.iter().map(|w| w.file.clone()).collect();
        let on = self.wall().map(|w| w.file.clone()).unwrap_or_default();
        let acts = std::iter::once(Act::Wall(String::new())).chain(files.into_iter().map(Act::Wall)).chain([Act::AddWall]);
        for (i, act) in acts.enumerate() {
            let q = Rect::new(r.x + (w + GAP) * (i % SIDE) as f32, r.y + (h + GAP) * (i / SIDE) as f32, w, h);
            let k = self.warm(&act);
            self.b.boxed(q, 12.0, veil(0.05 + 0.05 * k));
            let mut chosen = false;
            match &act {
                Act::Wall(f) if f.is_empty() => {
                    chosen = on.is_empty();
                    let t = self.t.fit(&self.b, self.lang.t(T::wall_none), w - 16.0, 14.0, 500);
                    self.mid(q.cx(), q.cy(), &t, 14.0, 500, if chosen { t1() } else { t2() });
                }
                Act::Wall(f) => {
                    chosen = *f == on;
                    match self.walls.small.get(f) {
                        Some(Some(p)) => {
                            // As much of it as the tile has room for, from its middle.
                            let (tex, a, b) = (p.tex, p.w / p.h.max(1.0), w / h);
                            let (x, y) = if a > b { ((1.0 - b / a) / 2.0, 0.0) } else { (0.0, (1.0 - a / b) / 2.0) };
                            self.b.picture(q, 12.0, tex, 0.85 + 0.15 * k.max(chosen as u8 as f32), [x, y, 1.0 - x, 1.0 - y]);
                        }
                        Some(None) => self.icon(q.cx(), q.cy(), icons::X, 18.0, 1.9, t3()),
                        None => {
                            self.walls.small.insert(f.clone(), None);
                            let (f, send) = (f.clone(), self.send.clone());
                            std::thread::spawn(move || {
                                let i = open(Path::new(&f), SMALL);
                                send(Msg::Wall(News::Small(f, i)));
                            });
                        }
                    }
                }
                _ => self.icon(q.cx(), q.cy(), icons::PLUS, 20.0, 1.9, mix(t2(), t1(), k)),
            }
            self.b.framed(q, 12.0, CLEAR, if chosen { blue() } else { veil(0.12 + 0.1 * k) }, if chosen { 2.5 } else { 1.0 });
            self.hot(q, act);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_fills_the_window_or_is_seen_as_a_whole() {
        let w = |whole, zoom, x| Wall { whole, zoom, x, ..Default::default() };
        let at = |w: &Wall| {
            let r = place(w, (400.0, 100.0), (200.0, 100.0));
            (r.x, r.y, r.w, r.h)
        };
        assert_eq!(at(&w(false, 1.0, 0.5)), (-100.0, 0.0, 400.0, 100.0));
        // From its left edge to its right one, and never past them.
        assert_eq!((at(&w(false, 1.0, 0.0)).0, at(&w(false, 1.0, 1.0)).0), (0.0, -200.0));
        assert_eq!(at(&w(true, 1.0, 0.5)), (0.0, 25.0, 200.0, 50.0));
        assert_eq!(at(&w(true, 2.0, 0.5)), (-100.0, 0.0, 400.0, 100.0));
    }

    #[test]
    fn blur_keeps_the_shape_and_mixes_what_lies_side_by_side() {
        let i = RgbaImage::from_fn(640, 320, |x, _| image::Rgba(if x < 320 { [0, 0, 0, 255] } else { [255; 4] }));
        assert!(blurred(&i, 0.0) == i);
        let b = blurred(&i, 1.0);
        assert!(b.width() < i.width() && (b.width() as f32 / b.height() as f32 - 2.0).abs() < 0.05);
        let mid = b.get_pixel(b.width() / 2, b.height() / 2).0[0];
        assert!((60..200).contains(&mid) && b.get_pixel(0, 0).0[0] < 20 && b.get_pixel(b.width() - 1, 0).0[0] > 235, "{mid}");
    }

    #[test]
    fn a_bright_picture_is_covered_more() {
        assert_eq!([0.0, 0.3, 0.6, 1.0].map(|b| cover_for(b, false)), [0.5, 0.5, 0.65, 0.8]);
        assert_eq!((cover_for(1.0, true), cover_for(0.0, true)), (0.5, 0.8));
        assert!((brightness(&RgbaImage::from_pixel(4, 4, image::Rgba([255; 4]))) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn reads_only_pictures() {
        let d = std::env::temp_dir().join(format!("scode walls {}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (good, bad) = (d.join("a.png"), d.join("b.png"));
        RgbaImage::from_pixel(900, 300, image::Rgba([200, 100, 50, 255])).save(&good).unwrap();
        std::fs::write(&bad, "no picture").unwrap();
        assert_eq!(open(&good, 450).map(|i| i.dimensions()), Some((450, 150)));
        assert!(open(&bad, 450).is_none() && open(&d.join("none.png"), 450).is_none());
        std::fs::remove_dir_all(d).unwrap();
    }
}
