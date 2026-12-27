//! Fonts, glyphs and labels. Two fonts are built in, everything else comes from the system when it is needed.

use crate::gfx::{Batch, Gfx, Rgba, ATLAS};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use swash::scale::{image::Content, Render, ScaleContext, Source, StrikeWith};
use swash::shape::ShapeContext;
use swash::zeno::{Cap, Format, Join, Mask, Stroke, Transform, Vector};
use swash::{CacheKey, FontRef};

/// Glyphs are looked up thousands of times a frame, so these maps use a short hash.
#[derive(Default)]
pub struct Fast(u64);
impl std::hash::Hasher for Fast {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        for c in b {
            self.write_u64(*c as u64);
        }
    }
    fn write_u8(&mut self, v: u8) {
        self.write_u64(v as u64);
    }
    fn write_u16(&mut self, v: u16) {
        self.write_u64(v as u64);
    }
    fn write_u32(&mut self, v: u32) {
        self.write_u64(v as u64);
    }
    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}
type FastMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<Fast>>;

type Bytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

struct Face {
    data: Bytes,
    offset: u32,
    key: CacheKey,
}

impl Face {
    fn new(data: Bytes, index: usize) -> Option<Self> {
        let f = FontRef::from_index((*data).as_ref(), index)?;
        let (offset, key) = (f.offset, f.key);
        Some(Self { data, offset, key })
    }
    fn font(&self) -> FontRef<'_> {
        FontRef { data: (*self.data).as_ref(), offset: self.offset, key: self.key }
    }
}

#[derive(Clone, Copy)]
struct Glyph {
    uv: [f32; 4],
    left: f32,
    top: f32,
    w: f32,
    h: f32,
    colored: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Glyph { face: u16, id: u16, size: u16, weight: u16, blur: u8, sub: u8 },
    Icon { path: *const u8, size: u16, line: u16 },
}

/// A shaped label: glyphs with their place, and the whole width.
pub struct Label {
    glyphs: Vec<(u16, u16, f32)>,
    pub width: f32,
}

const MONO: u16 = 0;
const MONO_BOLD: u16 = 1;
const UI: u16 = 2;

pub struct Text {
    faces: Vec<Face>,
    system: Arc<Mutex<Option<fontdb::Database>>>,
    seen_system: bool,
    scale: ScaleContext,
    shape: ShapeContext,
    glyphs: FastMap<Key, Option<Glyph>>,
    chars: FastMap<(char, bool), Option<(u16, u16)>>,
    ui_chars: FastMap<char, (u16, u16)>,
    labels: HashMap<(String, u16, u16), Rc<Label>>,
    shelf: (i32, i32, i32),
    pub full: bool,
}

fn variations(face: u16, weight: u16) -> Vec<(&'static str, f32)> {
    if face == UI || face == UI + 1 { vec![("wght", weight as f32), ("wdth", 104.0)] } else { vec![] }
}

impl Text {
    pub fn new() -> Self {
        let st = |b: &'static [u8]| Face::new(Arc::new(b), 0).expect("built-in font");
        let system = Arc::new(Mutex::new(None));
        let slot = system.clone();
        std::thread::spawn(move || {
            let mut db = fontdb::Database::new();
            db.load_system_fonts();
            *slot.lock().unwrap() = Some(db);
        });
        Self {
            faces: vec![
                st(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")),
                st(include_bytes!("../assets/fonts/JetBrainsMono-SemiBold.ttf")),
                st(include_bytes!("../assets/fonts/Archivo-latin.ttf")),
                st(include_bytes!("../assets/fonts/Archivo-latin-ext.ttf")),
            ],
            system,
            seen_system: false,
            scale: ScaleContext::new(),
            shape: ShapeContext::new(),
            glyphs: FastMap::default(),
            chars: FastMap::default(),
            ui_chars: FastMap::default(),
            labels: HashMap::new(),
            shelf: (1, 1, 0),
            full: false,
        }
    }

    /// Finds a font for a character the built-in ones lack.
    fn system_face(&mut self, c: char) -> Option<(u16, u16)> {
        for (i, f) in self.faces.iter().enumerate().skip(4) {
            let g = f.font().charmap().map(c);
            if g != 0 {
                return Some((i as u16, g));
            }
        }
        let mut slot = self.system.lock().unwrap();
        let db = slot.as_mut()?;
        const LIKED: [&str; 7] = ["DejaVu Sans Mono", "Noto Sans Mono", "Noto Sans Symbols2", "Noto Sans Symbols", "Noto Color Emoji", "Symbols Nerd Font Mono", "Noto Sans CJK"];
        let emoji = (c as u32) >= 0x1F000;
        let mut ids: Vec<(usize, fontdb::ID)> = db
            .faces()
            .filter(|f| f.style == fontdb::Style::Normal)
            .map(|f| {
                let name = f.families.first().map_or("", |n| n.0.as_str());
                let mut rank = LIKED.iter().position(|l| name.starts_with(l)).unwrap_or(20);
                if emoji && name == "Noto Color Emoji" {
                    rank = 0;
                }
                (rank * 2 + (f.weight.0 != 400) as usize, f.id)
            })
            .collect();
        ids.sort_by_key(|i| i.0);
        for (_, id) in ids {
            let hit = db.with_face_data(id, |d, i| FontRef::from_index(d, i as usize).map_or(0, |f| f.charmap().map(c))).unwrap_or(0);
            if hit != 0 {
                let (data, index) = unsafe { db.make_shared_face_data(id) }?;
                self.faces.push(Face::new(data, index as usize)?);
                return Some((self.faces.len() as u16 - 1, hit));
            }
        }
        None
    }

    /// Call once a frame: characters that had no font are looked up again when the system fonts are known.
    pub fn tick(&mut self) -> bool {
        if !self.seen_system && self.system.lock().unwrap().is_some() {
            self.seen_system = true;
            self.chars.retain(|_, v| v.is_some());
            self.labels.clear();
            self.ui_chars.clear();
            return true;
        }
        if self.labels.len() > 3000 {
            self.labels.clear();
        }
        if self.full {
            self.full = false;
            self.glyphs.clear();
            self.shelf = (1, 1, 0);
            return true;
        }
        false
    }

    fn mono_char(&mut self, c: char, bold: bool) -> Option<(u16, u16)> {
        if let Some(v) = self.chars.get(&(c, bold)) {
            return *v;
        }
        let f = if bold { MONO_BOLD } else { MONO };
        let g = self.faces[f as usize].font().charmap().map(c);
        let v = if g != 0 { Some((f, g)) } else { self.system_face(c) };
        self.chars.insert((c, bold), v);
        v
    }

    fn ui_char(&mut self, c: char) -> (u16, u16) {
        if let Some(v) = self.ui_chars.get(&c) {
            return *v;
        }
        let mut v = (UI, 0);
        for f in [UI, UI + 1, MONO] {
            let g = self.faces[f as usize].font().charmap().map(c);
            if g != 0 {
                v = (f, g);
                break;
            }
        }
        if v.1 == 0 {
            v = self.system_face(c).unwrap_or((UI, 0));
        }
        self.ui_chars.insert(c, v);
        v
    }

    fn put(&mut self, gfx: &Gfx, w: i32, h: i32, rgba: &[u8]) -> Option<[f32; 4]> {
        if self.shelf.0 + w + 1 > ATLAS {
            self.shelf = (1, self.shelf.1 + self.shelf.2 + 1, 0);
        }
        if self.shelf.1 + h + 1 > ATLAS {
            self.full = true;
            return None;
        }
        let (x, y) = (self.shelf.0, self.shelf.1);
        gfx.upload_glyph(x, y, w, h, rgba);
        self.shelf.0 += w + 1;
        self.shelf.2 = self.shelf.2.max(h);
        let a = ATLAS as f32;
        Some([x as f32 / a, y as f32 / a, (x + w) as f32 / a, (y + h) as f32 / a])
    }

    fn glyph(&mut self, gfx: &Gfx, key: Key) -> Option<Glyph> {
        if let Some(g) = self.glyphs.get(&key) {
            return *g;
        }
        let made = match key {
            Key::Glyph { face, id, size, weight, blur, sub } => {
                let mut scaler = self.scale.builder(self.faces[face as usize].font()).size(size as f32 / 8.0).hint(false).variations(variations(face, weight).iter().copied()).build();
                Render::new(&[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline])
                    .format(Format::Alpha)
                    .offset(Vector::new(sub as f32 / 4.0, 0.0))
                    .render(&mut scaler, id)
                    .map(|i| {
                        let p = i.placement;
                        let colored = i.content == Content::Color;
                        (p.left as f32, p.top as f32, p.width as usize, p.height as usize, i.data, colored, blur as usize)
                    })
            }
            Key::Icon { path, size, line } => {
                let p = ICON_PATHS.with(|m| m.borrow().get(&path).copied())?;
                let z = size as f32 / 8.0 / 24.0;
                let mut m = Mask::new(p);
                m.transform(Some(Transform::scale(z, z)));
                let mut st = Stroke::new(line as f32 / 100.0);
                st.cap(Cap::Round).join(Join::Round);
                if line > 0 {
                    m.style(st);
                }
                let (data, p) = m.render();
                Some((p.left as f32, -p.top as f32, p.width as usize, p.height as usize, data, false, 0))
            }
        };
        let g = made.and_then(|(left, top, w, h, data, colored, blur)| {
            if w == 0 || h == 0 {
                return None;
            }
            let (left, top, w, h, rgba) = if colored {
                (left, top, w, h, data.chunks_exact(4).flat_map(|p| { let a = p[3] as u32; [(p[0] as u32 * a / 255) as u8, (p[1] as u32 * a / 255) as u8, (p[2] as u32 * a / 255) as u8, p[3]] }).collect::<Vec<u8>>())
            } else {
                let (d, w2, h2) = if blur > 0 { soften(&data, w, h, blur) } else { (data, w, h) };
                (left - blur as f32 * 2.0, top + blur as f32 * 2.0, w2, h2, d.iter().flat_map(|&a| [a; 4]).collect())
            };
            let uv = self.put(gfx, w as i32, h as i32, &rgba)?;
            Some(Glyph { uv, left, top, w: w as f32, h: h as f32, colored })
        });
        if !self.full {
            self.glyphs.insert(key, g);
        }
        g
    }

    /// One terminal character. `x` and `base` are real pixels, `size` too.
    #[allow(clippy::too_many_arguments)]
    pub fn mono(&mut self, gfx: &Gfx, b: &mut Batch, x: f32, base: f32, c: char, bold: bool, size: f32, cell: f32, color: Rgba, blur: u8) {
        let Some((face, id)) = self.mono_char(c, bold) else { return };
        let key = Key::Glyph { face, id, size: (size * 8.0) as u16, weight: 0, blur, sub: 0 };
        let Some(g) = self.glyph(gfx, key) else { return };
        // Glyphs from other fonts can be larger than the cell: fit them.
        let k = if face > MONO_BOLD && blur == 0 && g.w > cell * 1.15 { (cell / g.w).max(0.4) } else { 1.0 };
        let k = if g.colored { (cell / g.w).min(1.0) } else { k };
        let (w, h) = (g.w * k, g.h * k);
        let (px, py) = if g.colored { (x + (cell - w) / 2.0, base - size * 0.36 - h / 2.0) } else { (x + g.left * k, base - g.top * k) };
        let r = if k == 1.0 { [px.round(), py.round(), w, h] } else { [px, py, w, h] };
        b.glyph(r, g.uv, color, g.colored);
    }

    pub fn label(&mut self, s: &str, size: f32, weight: u16) -> Rc<Label> {
        let q = (size * 8.0).round() as u16;
        let key = (s.to_string(), q, weight);
        if let Some(l) = self.labels.get(&key) {
            return l.clone();
        }
        let mut runs: Vec<(u16, String)> = vec![];
        for c in s.chars().filter(|c| !c.is_control()) {
            let f = if c == ' ' { runs.last().map_or(UI, |r| r.0) } else { self.ui_char(c).0 };
            match runs.last_mut() {
                Some(r) if r.0 == f => r.1.push(c),
                _ => runs.push((f, c.to_string())),
            }
        }
        let (mut glyphs, mut x) = (vec![], 0.0);
        for (f, run) in runs {
            let mut sh = self.shape.builder(self.faces[f as usize].font()).size(q as f32 / 8.0).variations(variations(f, weight).iter().copied()).build();
            sh.add_str(&run);
            sh.shape_with(|c| {
                for g in c.glyphs {
                    glyphs.push((f, g.id, x + g.x));
                    x += g.advance;
                }
            });
        }
        let l = Rc::new(Label { glyphs, width: x });
        self.labels.insert(key, l.clone());
        l
    }

    /// Width of a label in logical pixels.
    pub fn width(&mut self, b: &Batch, s: &str, size: f32, weight: u16) -> f32 {
        self.label(s, size * b.s, weight).width / b.s
    }

    /// Advance of one character, for folding text quickly.
    pub fn advance(&mut self, b: &Batch, c: char, size: f32, weight: u16) -> f32 {
        let mut s = [0; 4];
        self.width(b, c.encode_utf8(&mut s), size, weight)
    }

    /// Draws a label, vertically centred on `cy`. Returns its width.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, gfx: &Gfx, b: &mut Batch, x: f32, cy: f32, s: &str, size: f32, weight: u16, color: Rgba) -> f32 {
        let px = size * b.s;
        let l = self.label(s, px, weight);
        let base = (cy * b.s + px * 0.345).round();
        let q = (px * 8.0).round() as u16;
        for &(face, id, gx) in &l.glyphs {
            let at = x * b.s + gx;
            let sub = ((at.fract() + 1.0).fract() * 4.0) as u8;
            if let Some(g) = self.glyph(gfx, Key::Glyph { face, id, size: q, weight, blur: 0, sub }) {
                let k = if g.colored { px / g.h } else { 1.0 };
                b.glyph([at.floor() + g.left * k, base - g.top * k, g.w * k, g.h * k], g.uv, color, g.colored);
            }
        }
        l.width / b.s
    }

    /// Cuts a label so that it fits, with an ellipsis.
    pub fn fit(&mut self, b: &Batch, s: &str, max: f32, size: f32, weight: u16) -> String {
        if self.width(b, s, size, weight) <= max {
            return s.to_string();
        }
        let chars: Vec<char> = s.chars().collect();
        let (mut lo, mut hi) = (0, chars.len());
        while lo < hi {
            let m = (lo + hi).div_ceil(2);
            let t: String = chars[..m].iter().collect::<String>().trim_end().to_string() + "…";
            if self.width(b, &t, size, weight) <= max { lo = m } else { hi = m - 1 }
        }
        chars[..lo].iter().collect::<String>().trim_end().to_string() + "…"
    }

    pub fn wrap(&mut self, b: &Batch, s: &str, max: f32, size: f32, weight: u16) -> Vec<String> {
        let (mut out, mut line) = (vec![], String::new());
        for w in s.split_whitespace() {
            let t = if line.is_empty() { w.to_string() } else { format!("{line} {w}") };
            if !line.is_empty() && self.width(b, &t, size, weight) > max {
                out.push(std::mem::replace(&mut line, w.to_string()));
            } else {
                line = t;
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
        out
    }

    /// Draws an icon centred on (cx, cy). `line` 0 fills the shape.
    #[allow(clippy::too_many_arguments)]
    pub fn icon(&mut self, gfx: &Gfx, b: &mut Batch, cx: f32, cy: f32, path: &'static str, size: f32, line: f32, color: Rgba) {
        ICON_PATHS.with(|m| {
            m.borrow_mut().insert(path.as_ptr(), path);
        });
        let px = size * b.s;
        let key = Key::Icon { path: path.as_ptr(), size: (px * 8.0).round() as u16, line: (line * 100.0) as u16 };
        if let Some(g) = self.glyph(gfx, key) {
            let (x, y) = ((cx * b.s - px / 2.0).round(), (cy * b.s - px / 2.0).round());
            b.glyph([x + g.left, y - g.top, g.w, g.h], g.uv, color, false);
        }
    }

    /// Cell size of the terminal font in real pixels: width, height, baseline.
    pub fn cell(&mut self, size: f32, line: f32) -> (f32, f32, f32) {
        let m = self.faces[0].font().glyph_metrics(&[]).scale(size);
        let w = m.advance_width(self.faces[0].font().charmap().map('0')).round().max(1.0);
        let h = (size * line).round();
        (w, h, (h / 2.0 + size * 0.36).round())
    }
}

thread_local! {
    static ICON_PATHS: std::cell::RefCell<HashMap<*const u8, &'static str>> = std::cell::RefCell::new(HashMap::new());
}

/// Three box blurs are close enough to a gaussian.
fn soften(d: &[u8], w: usize, h: usize, r: usize) -> (Vec<u8>, usize, usize) {
    let p = r * 2;
    let (w2, h2) = (w + 2 * p, h + 2 * p);
    let mut a = vec![0f32; w2 * h2];
    for y in 0..h {
        for x in 0..w {
            a[(y + p) * w2 + x + p] = d[y * w + x] as f32;
        }
    }
    let side = |i: usize, o: isize, n: usize| (i as isize + o).clamp(0, n as isize - 1) as usize;
    for _ in 0..2 {
        let q = r as isize;
        let k = 1.0 / (2 * r + 1) as f32;
        let mut t = vec![0f32; w2 * h2];
        for y in 0..h2 {
            for x in 0..w2 {
                t[y * w2 + x] = (-q..=q).map(|o| a[y * w2 + side(x, o, w2)]).sum::<f32>() * k;
            }
        }
        for y in 0..h2 {
            for x in 0..w2 {
                a[y * w2 + x] = (-q..=q).map(|o| t[side(y, o, h2) * w2 + x]).sum::<f32>() * k;
            }
        }
    }
    (a.iter().map(|v| (v * 1.6).min(255.0) as u8).collect(), w2, h2)
}
