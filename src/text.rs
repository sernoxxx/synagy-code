//! Fonts, glyphs and labels. Two fonts are built in, everything else comes from the system when it is needed.

use crate::gfx::{Batch, Gfx, Rgba, ATLAS};
use crate::lang::Lang;
use harfrust::{Buffer, Direction, Language, ShaperFont};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use swash::scale::{image::Content, Render, ScaleContext, Source, StrikeWith};
use swash::text::{ClusterBreak, Codepoint, Script};
use swash::zeno::{Cap, Fill, Format, Join, Mask, Stroke, Transform, Vector};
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
    index: u32,
    offset: u32,
    key: CacheKey,
}

impl Face {
    fn new(data: Bytes, index: usize) -> Option<Self> {
        let f = FontRef::from_index((*data).as_ref(), index)?;
        let (offset, key) = (f.offset, f.key);
        Some(Self { data, index: index as u32, offset, key })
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

/// A shaped label: glyphs with their face and place, and the whole width.
pub struct Label {
    glyphs: Vec<(u16, u16, f32, f32)>,
    pub width: f32,
    /// Only with writing from right to left: where the caret stands before each piece of the text.
    stops: Vec<(usize, f32)>,
}

/// Fonts of the systems for writing that the built-in ones lack, the best first. Those of the language of the window go
/// before them, since Chinese, Japanese and Korean share characters that each of them draws in its own way.
const SANS: [&str; 34] = [
    "Segoe UI Variable Text", "Segoe UI", ".SF NS", ".AppleSystemUIFont", "Helvetica Neue", "Inter", "Noto Sans", "Open Sans", "Roboto", "Ubuntu", "Cantarell", "Noto Sans Arabic", "Vazirmatn", "Geeza Pro", "Noto Sans Hebrew", "Arial Hebrew", "Noto Sans Devanagari", "Noto Sans Bengali",
    "Nirmala UI", "Nirmala Text", "Kohinoor Devanagari", "Kohinoor Bangla", "Lohit Devanagari", "Lohit Bengali", "Noto Sans Thai", "Leelawadee UI", "Thonburi", "Loma", "DejaVu Sans", "Liberation Sans", "Arial", "FreeSans", "Noto Sans CJK SC", "Droid Sans Fallback",
];
fn sans_of(l: Lang) -> &'static [&'static str] {
    match l.code() {
        "zh-Hans" => &["Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC", "Hiragino Sans GB", "Noto Sans CJK SC", "Noto Sans SC", "Source Han Sans SC", "WenQuanYi Micro Hei", "WenQuanYi Zen Hei"],
        "zh-Hant" => &["Microsoft JhengHei UI", "Microsoft JhengHei", "PingFang TC", "Heiti TC", "Noto Sans CJK TC", "Noto Sans TC", "Source Han Sans TC", "WenQuanYi Zen Hei"],
        "ja" => &["Yu Gothic UI", "Meiryo UI", "Hiragino Sans", "Hiragino Kaku Gothic ProN", "Noto Sans CJK JP", "Noto Sans JP", "IPAexGothic", "IPAPGothic", "TakaoPGothic", "IPAGothic"],
        "ko" => &["Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans CJK KR", "Noto Sans KR", "NanumGothic", "UnDotum"],
        _ => &[],
    }
}

/// Writing from right to left.
pub fn leftward(s: &str) -> bool {
    s.chars().any(|c| matches!(c as u32, 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF))
}
/// Writing whose characters change with their neighbours, so that only a whole line has the right places. That is all
/// from Hebrew to Thai.
fn woven(s: &str) -> bool {
    leftward(s) || s.chars().any(|c| matches!(c as u32, 0x900..=0xEFF))
}
/// Characters of writing without spaces, where a line may end almost anywhere.
fn solid(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}
/// Whether a line may end between these two.
pub fn may_break(a: char, b: char) -> bool {
    let closes = |c| "、。，．・：；！？）］｝〉》」』】〕’”ー々ぁぃぅぇぉっゃゅょァィゥェォッャュョ,.:;!?)]}%…".contains(c);
    let opens = |c| "（［｛〈《「『【〔‘“([{".contains(c);
    a == ' ' && b != ' ' || (solid(a) || solid(b)) && !closes(b) && !opens(a) && b != ' '
}
/// One long piece that has to be cut somewhere.
fn solid_run(s: &str) -> bool {
    !s.trim_end().contains(' ')
}
/// Belongs to the character before it.
fn clings(c: char) -> bool {
    matches!(c.cluster_break(), ClusterBreak::EX | ClusterBreak::SM | ClusterBreak::ZWJ)
}

const MONO: u16 = 0;
const MONO_BOLD: u16 = 1;
const UI: u16 = 2;

pub struct Text {
    faces: Vec<Face>,
    system: Arc<Mutex<Option<fontdb::Database>>>,
    seen_system: bool,
    scale: ScaleContext,
    /// The fonts once more, for putting letters together: by face and weight.
    shapers: HashMap<(u16, u16), harfrust::Font>,
    glyphs: FastMap<Key, Option<Glyph>>,
    chars: FastMap<(char, bool), Option<(u16, u16)>>,
    ui_chars: FastMap<(char, bool), (u16, u16)>,
    lang: Lang,
    /// The fonts of the system for the window, normal and heavy: which ones, in order, and those that are loaded.
    sans: [Vec<fontdb::ID>; 2],
    loaded: HashMap<fontdb::ID, u16>,
    labels: HashMap<(String, u16, u16), Rc<Label>>,
    shelf: (i32, i32, i32),
    pub full: bool,
}

fn variations(face: u16, weight: u16) -> Vec<(&'static str, f32)> {
    // The terminal has no weight. A font that cannot change it does not mind.
    if face >= UI && weight > 0 { vec![("wght", weight as f32), ("wdth", 104.0)] } else { vec![] }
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
            shapers: HashMap::new(),
            glyphs: FastMap::default(),
            chars: FastMap::default(),
            ui_chars: FastMap::default(),
            lang: Lang::En,
            sans: [vec![], vec![]],
            loaded: HashMap::new(),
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

    /// Some characters look different from language to language.
    pub fn speak(&mut self, l: Lang) {
        if self.lang != l {
            self.lang = l;
            self.sans = [vec![], vec![]];
            self.ui_chars.clear();
            self.labels.clear();
        }
    }

    /// Whether there is a font for all of it.
    pub fn can(&mut self, s: &str) -> bool {
        s.chars().all(|c| c == ' ' || clings(c) || self.ui_char(c, false).1 != 0)
    }

    /// Whether the system is known to have no font for it.
    pub fn lacks(&mut self, s: &str) -> bool {
        self.seen_system && !self.can(s)
    }

    /// Finds a font for the window, where the one of a terminal would look out of place.
    fn sans_face(&mut self, c: char, heavy: bool) -> Option<(u16, u16)> {
        let mut slot = self.system.lock().unwrap();
        let db = slot.as_mut()?;
        if self.sans[heavy as usize].is_empty() {
            let liked: Vec<&str> = sans_of(self.lang).iter().chain(&SANS).copied().collect();
            let want = if heavy { 650 } else { 400 };
            let mut ids: Vec<_> = db
                .faces()
                .filter(|f| f.style == fontdb::Style::Normal && f.stretch == fontdb::Stretch::Normal)
                .map(|f| {
                    let known = liked.iter().position(|l| f.families.iter().any(|n| n.0 == *l));
                    let sans = f.families.iter().any(|n| n.0.contains("Sans") || n.0.contains("Gothic"));
                    (known.unwrap_or(liked.len() + if f.monospaced { 2 } else { !sans as usize }), f.weight.0.abs_diff(want), f.id)
                })
                .collect();
            ids.sort_by_key(|i| (i.0, i.1));
            self.sans[heavy as usize] = ids.into_iter().map(|i| i.2).collect();
        }
        for &id in &self.sans[heavy as usize] {
            let hit = db.with_face_data(id, |d, i| FontRef::from_index(d, i as usize).map_or(0, |f| f.charmap().map(c))).unwrap_or(0);
            if hit == 0 {
                continue;
            }
            if let Some(f) = self.loaded.get(&id) {
                return Some((*f, hit));
            }
            let (data, index) = unsafe { db.make_shared_face_data(id) }?;
            self.faces.push(Face::new(data, index as usize)?);
            self.loaded.insert(id, self.faces.len() as u16 - 1);
            return Some((self.faces.len() as u16 - 1, hit));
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

    fn ui_char(&mut self, c: char, heavy: bool) -> (u16, u16) {
        if let Some(v) = self.ui_chars.get(&(c, heavy)) {
            return *v;
        }
        let of = |t: &Self, l: &[u16]| l.iter().map(|&f| (f, t.faces[f as usize].font().charmap().map(c))).find(|v| v.1 != 0);
        let writing = matches!(c as u32, 0x370..=0x1FFF | 0x2E80..=0x1EFFF | 0x20000..=0x3FFFF);
        let mut v = of(self, &[UI, UI + 1]);
        if v.is_none() && writing {
            v = self.sans_face(c, heavy);
        }
        let v = v.or_else(|| of(self, &[MONO])).or_else(|| self.system_face(c)).unwrap_or((UI, 0));
        self.ui_chars.insert((c, heavy), v);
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
                } else {
                    // The logos are made for this rule: where two parts lie over each other, there is a hole.
                    m.style(Fill::EvenOdd);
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
        let clean: String = s.chars().filter(|c| !c.is_control()).collect();
        let mut l = Label { glyphs: vec![], width: 0.0, stops: vec![] };
        if leftward(&clean) {
            let info = unicode_bidi::BidiInfo::new(&clean, None);
            for p in &info.paragraphs {
                let (levels, runs) = info.visual_runs(p, p.range.clone());
                for r in runs {
                    let back = levels[r.start].is_rtl();
                    self.shape(&mut l, &clean, r, back, q, weight);
                }
            }
            // After the last character: the side of it that the writing runs to.
            if let Some(back) = info.levels.last().map(|l| l.is_rtl()) {
                let last = l.stops.iter().max_by_key(|s| s.0).copied().unwrap_or_default();
                let edges = l.stops.iter().map(|s| s.1).chain([0.0, l.width]);
                let x = if back { edges.filter(|x| *x < last.1).fold(0.0, f32::max) } else { edges.filter(|x| *x > last.1).fold(l.width, f32::min) };
                l.stops.push((clean.len(), x));
            }
        } else {
            self.shape(&mut l, &clean, 0..clean.len(), false, q, weight);
            l.stops.push((clean.len(), l.width));
        }
        let l = Rc::new(l);
        self.labels.insert(key, l.clone());
        l
    }

    fn shaper(&mut self, face: u16, weight: u16) -> Option<harfrust::Font> {
        if let Some(f) = self.shapers.get(&(face, weight)) {
            return Some(f.clone());
        }
        let Face { data, index, .. } = &self.faces[face as usize];
        let f = harfrust::Font::new(data.clone(), *index)?.instance_builder().variations(variations(face, weight)).build();
        self.shapers.insert((face, weight), f.clone());
        Some(f)
    }

    /// Adds a piece of text that runs in one direction, font by font.
    fn shape(&mut self, l: &mut Label, s: &str, range: std::ops::Range<usize>, back: bool, q: u16, weight: u16) {
        let mut runs: Vec<(u16, Script, std::ops::Range<usize>)> = vec![];
        for (i, c) in s[range.clone()].char_indices() {
            let (at, end) = (range.start + i, range.start + i + c.len_utf8());
            let last = runs.last().map(|r| r.0);
            let f = match last {
                Some(f) if c == ' ' || clings(c) && self.faces[f as usize].font().charmap().map(c) != 0 => f,
                _ => self.ui_char(c, weight >= 600).0,
            };
            // A space or a comma belongs to the writing around it.
            let script = match c.script() {
                Script::Common | Script::Inherited | Script::Unknown => None,
                s => Some(s),
            };
            match runs.last_mut() {
                Some(r) if r.0 == f && (script.is_none() || r.1 == Script::Common || script == Some(r.1)) => {
                    r.2.end = end;
                    r.1 = script.unwrap_or(r.1);
                }
                _ => runs.push((f, script.unwrap_or(Script::Common), at..end)),
            }
        }
        if back {
            runs.reverse();
        }
        for (f, _, r) in runs {
            let dir = if back { Direction::RightToLeft } else { Direction::LeftToRight };
            let Some(font) = self.shaper(f, weight) else { continue };
            let k = q as f32 / 8.0 / font.units_per_em().max(1) as f32;
            let mut out = Buffer::new();
            out.push_str(&s[r.clone()]);
            out.set_direction(dir);
            out.set_language(Language::new(self.lang.code()));
            // Finds the script.
            out.guess_segment_properties();
            if harfrust::shape(&ShaperFont::new(&font), &mut out, Default::default()).is_err() {
                continue;
            }
            // Glyphs of one cluster belong together, and the caret only stands between clusters.
            let glyphs: Vec<_> = out.glyph_infos().iter().zip(out.glyph_positions()).collect();
            for piece in glyphs.chunk_by(|a, b| a.0.cluster == b.0.cluster) {
                let from = l.width;
                for (g, p) in piece {
                    l.glyphs.push((f, g.glyph_id as u16, l.width + p.x_offset as f32 * k, p.y_offset as f32 * k));
                    l.width += p.x_advance as f32 * k;
                }
                l.stops.push((r.start + piece[0].0.cluster as usize, if back { l.width } else { from }));
            }
        }
    }

    /// Where the caret stands before the byte `at` of a line, in logical pixels.
    pub fn caret(&mut self, b: &Batch, s: &str, at: usize, size: f32, weight: u16) -> f32 {
        if !woven(s) {
            return self.width(b, &s[..at], size, weight);
        }
        let l = self.label(s, size * b.s, weight);
        l.stops.iter().filter(|p| p.0 <= at).max_by_key(|p| p.0).map_or(0.0, |p| p.1) / b.s
    }

    /// The byte of a line whose caret is the nearest to `x`.
    pub fn nearest(&mut self, b: &Batch, s: &str, x: f32, size: f32, weight: u16) -> usize {
        if woven(s) {
            let l = self.label(s, size * b.s, weight);
            return l.stops.iter().min_by(|p, q| (p.1 / b.s - x).abs().total_cmp(&(q.1 / b.s - x).abs())).map_or(0, |p| p.0);
        }
        let mut left = 0.0;
        for (i, c) in s.char_indices() {
            let w = self.advance(b, c, size, weight);
            if x < left + w / 2.0 {
                return i;
            }
            left += w;
        }
        s.len()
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
        for &(face, id, gx, gy) in &l.glyphs {
            let at = x * b.s + gx;
            let sub = ((at.fract() + 1.0).fract() * 4.0) as u8;
            if let Some(g) = self.glyph(gfx, Key::Glyph { face, id, size: q, weight, blur: 0, sub }) {
                let k = if g.colored { px / g.h } else { 1.0 };
                b.glyph([at.floor() + g.left * k, base - g.top * k - gy.round(), g.w * k, g.h * k], g.uv, color, g.colored);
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
        let clean = s.split_whitespace().collect::<Vec<_>>().join(" ");
        let (mut out, mut line, mut last) = (vec![], String::new(), ' ');
        // The end of the last piece that still fits.
        let mut fits = 0;
        for c in clean.chars().chain(['\n']) {
            let end = c == '\n';
            if !line.is_empty() && (end || may_break(last, c)) {
                if self.width(b, line.trim_end(), size, weight) > max && fits > 0 {
                    let rest = line.split_off(fits);
                    out.push(std::mem::replace(&mut line, rest).trim_end().to_string());
                }
                // Thai has no spaces between words, and a path has none at all.
                while solid_run(&line) && self.width(b, line.trim_end(), size, weight) > max {
                    let l = line.clone();
                    let cut = l.char_indices().skip(1).filter(|(_, c)| !clings(*c)).map(|i| i.0).take_while(|i| self.width(b, &l[..*i], size, weight) <= max).last().unwrap_or(0);
                    if cut == 0 {
                        break;
                    }
                    let rest = line.split_off(cut);
                    out.push(std::mem::replace(&mut line, rest));
                }
                fits = line.len();
            }
            if !end {
                line.push(c);
                last = c;
            }
        }
        if !line.trim().is_empty() {
            out.push(line.trim_end().to_string());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_end_where_the_writing_allows_it() {
        let breaks = |s: &str| s.chars().zip(s.chars().skip(1)).map(|(a, b)| may_break(a, b)).collect::<Vec<_>>();
        assert_eq!(breaks("a bc"), [false, true, false]);
        // No line begins with a full stop or ends with an opening bracket.
        assert_eq!(breaks("保存。「次"), [true, false, true, false]);
        assert_eq!(breaks("한국 어"), [false, false, true]);
    }

    #[test]
    fn everything_fits_into_the_width_and_nothing_is_lost() {
        let (mut t, b) = (Text::new(), Batch::new());
        for s in ["Der Agent fragt etwas und wartet auf dich", "エージェントが質問しています。返事を待っています。", "เอเจนต์กำลังรอคำตอบจากคุณอยู่ตอนนี้", "الوكيل يسأل شيئًا وينتظر إجابتك", "/home/someone/a/path/that/has/no/spaces/at/all/and/goes/on"] {
            let lines = t.wrap(&b, s, 90.0, 14.0, 400);
            assert!(lines.len() > 1 && lines.iter().all(|l| t.width(&b, l, 14.0, 400) <= 90.0), "{lines:?}");
            let bare = |s: &str| s.chars().filter(|c| *c != ' ').collect::<String>();
            assert_eq!(bare(&lines.concat()), bare(s));
        }
    }

    /// Every text of the window in every language, one after the other as in the window. The library before this one
    /// crashed on some words.
    #[test]
    fn every_text_can_be_put_together() {
        let (mut t, b) = (Text::new(), Batch::new());
        while !t.tick() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        for l in Lang::all() {
            t.speak(l);
            for s in l.words() {
                assert!(s.is_empty() || t.width(&b, s, 14.0, 400) > 0.0, "{} {s}", l.code());
            }
        }
    }

    #[test]
    fn the_caret_runs_with_the_writing() {
        let (mut t, b) = (Text::new(), Batch::new());
        let (ar, th) = ("مرحبا", "ที่นี่");
        assert!(t.caret(&b, ar, 0, 14.0, 400) > t.caret(&b, ar, ar.len(), 14.0, 400));
        assert_eq!((t.nearest(&b, ar, 1000.0, 14.0, 400), t.nearest(&b, ar, -1.0, 14.0, 400)), (0, ar.len()));
        assert!(t.caret(&b, th, 0, 14.0, 400) == 0.0 && t.caret(&b, th, th.len(), 14.0, 400) > 0.0);
        assert_eq!(t.nearest(&b, th, 1000.0, 14.0, 400), th.len());
        // Latin inside of Hebrew keeps its own direction.
        let mixed = "שלום ab";
        let at = |t: &mut Text, w: &str| t.caret(&b, mixed, mixed.find(w).unwrap(), 14.0, 400);
        assert!(at(&mut t, "b") > at(&mut t, "a"));
    }
}
