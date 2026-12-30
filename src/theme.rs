//! The colours of the user. The window is designed in white and blue on black; this turns every tone of that
//! design into the matching tone of the chosen colours. With the standard colours nothing changes at all.

use crate::config::Colors;
use crate::gfx::{mix, rgb, Rgba};
use std::cell::RefCell;
use std::collections::HashMap;

/// The blue that all light was designed in. Every tone is worked out from here.
pub const ACCENT: u32 = 0x1a6dff;
/// What the accent is until another one is picked.
pub const STANDARD: u32 = 0xc9c9d1;
pub const ACCENTS: [u32; 8] = [STANDARD, ACCENT, 0x12a5b8, 0x1fa865, 0xd98e1f, 0xe0563f, 0xd9478f, 0x8b5cf6];
pub const GROUNDS: [u32; 7] = [0x000000, 0x0c0c0f, 0x16161a, 0x080d1a, 0x07130f, 0x140b16, 0xf4f3ef];
pub const TEXTS: [u32; 5] = [0xffffff, 0xd6d6dc, 0xf3e9d8, 0xd8e6f8, 0xd5ecd9];
pub const CARDS: [u32; 6] = [0x0f0f12, 0x1a1a1f, 0x0f1626, 0x10201a, 0x221422, 0x231a10];
/// The same for a light background. The first text colour is the one that is picked by itself.
pub const DARK_TEXTS: [u32; 5] = [0x101014, 0x3a3a42, 0x3b2c1a, 0x1c2a48, 0x1a3524];
pub const LIGHT_CARDS: [u32; 6] = [0xffffff, 0xe6e4dd, 0xdfe7f6, 0xdeeee3, 0xf3e2ed, 0xf6ead2];
pub const QUIET: [u32; 5] = [0x7f7f88, 0x9c9ca6, 0x918570, 0x71849e, 0x74917c];
/// For agents without a colour of their own.
const AGENTS: [u32; 6] = [0x5bb8d4, 0x9bbf5a, 0xd6a24a, 0xc77dc9, 0x7d93e0, 0x5cc0a0];

pub const SIXTEEN: [&str; 16] = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white", "bright_black", "bright_red", "bright_green", "bright_yellow", "bright_blue", "bright_magenta", "bright_cyan", "bright_white"];
/// Sets of the sixteen terminal colours: black, red, green, yellow, blue, magenta, cyan, white, then the bright ones.
pub const TERMINALS: [(&str, [u32; 16]); 7] = [
    ("Synagy", [0x3a3a42, 0xff6b63, 0x86d79a, 0xf0c674, 0x5b9dff, 0xc79bff, 0x6fd3e6, 0xd2d2d8, 0x7f7f88, 0xff8a83, 0xa5e6b4, 0xffdc9a, 0x8cbcff, 0xdbbcff, 0x9be6f5, 0xffffff]),
    ("Catppuccin", [0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de, 0x585b70, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xa6adc8]),
    ("Dracula", [0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2, 0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff]),
    ("Gruvbox", [0x504945, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984, 0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2]),
    ("Nord", [0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0, 0x4c566a, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4]),
    ("Solarized", [0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5, 0x586e75, 0xcb4b16, 0x859900, 0xb58900, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3]),
    ("Tokyo Night", [0x414868, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xa9b1d6, 0x565f89, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5]),
];

/// Marks a colour as one of the sixteen, so that another set shows at once.
pub const NAMED: u32 = 0x0100_0000;

/// The lights that can have a colour of their own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tint {
    Accent,
    /// Of the text field.
    Field,
    /// Behind the glass.
    Behind,
    /// Of a session that asks something.
    Asks,
}

struct Theme {
    tints: [u32; 4],
    back: u32,
    text: u32,
    quiet: Option<u32>,
    card: Option<u32>,
    link: Option<u32>,
    light: bool,
    base: [u32; 16],
    /// By the colour of the light and the tone of the design.
    tones: HashMap<(u32, u32), u32>,
    turned: HashMap<u32, u32>,
}

thread_local! {
    static THEME: RefCell<Theme> = RefCell::new(Theme { tints: [ACCENT; 4], back: 0, text: 0xffffff, quiet: None, card: None, link: None, light: false, base: TERMINALS[0].1, tones: HashMap::new(), turned: HashMap::new() });
}

/// "#1a6dff", "1a6dff" or "#fff".
pub fn read(t: &str) -> Option<u32> {
    let t = t.trim().trim_start_matches('#');
    if !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match t.len() {
        6 => u32::from_str_radix(t, 16).ok(),
        3 => u32::from_str_radix(&t.chars().flat_map(|c| [c, c]).collect::<String>(), 16).ok(),
        _ => None,
    }
}
pub fn write(c: u32) -> String {
    format!("#{c:06x}")
}

pub fn set(c: &Colors) {
    let back = read(&c.background).unwrap_or(0);
    let light = lab(back)[0] > 0.6;
    let accent = read(&c.accent).unwrap_or(STANDARD);
    THEME.with_borrow_mut(|t| {
        *t = Theme {
            tints: [accent, read(&c.light).unwrap_or(accent), read(&c.backdrop).unwrap_or(accent), read(&c.asks).unwrap_or(accent)],
            quiet: read(&c.quiet),
            back,
            text: read(&c.text).unwrap_or(if light { DARK_TEXTS[0] } else { TEXTS[0] }),
            card: read(&c.cards),
            link: read(&c.links),
            light,
            base: sixteen(c),
            tones: HashMap::new(),
            turned: HashMap::new(),
        }
    });
}

/// The set that was picked, with the colours of the user in it.
pub fn sixteen(c: &Colors) -> [u32; 16] {
    let mut l = TERMINALS.iter().find(|p| p.0.eq_ignore_ascii_case(&c.terminal)).unwrap_or(&TERMINALS[0]).1;
    for (name, to) in SIXTEEN.iter().zip(&mut l) {
        if let Some(own) = c.sixteen.get(*name).and_then(|h| read(h)) {
            *to = own;
        }
    }
    l
}

/// The colour that a tone has on the screen.
pub fn whole(c: Rgba) -> u32 {
    join([c[0], c[1], c[2]].map(|v| (v * 255.0).round() as i32))
}

/// Hue, how full the colour is, and how bright, all from 0 to 1.
pub fn hsv(c: u32) -> [f32; 3] {
    let [r, g, b] = channels(c).map(|v| v as f32 / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    let h = if d == 0.0 { 0.0 } else if hi == r { ((g - b) / d).rem_euclid(6.0) } else if hi == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    [h / 6.0, if hi == 0.0 { 0.0 } else { d / hi }, hi]
}
pub fn of_hsv([h, s, v]: [f32; 3]) -> u32 {
    join([0.0, 2.0, 1.0].map(|k| {
        let full = (((h + k / 3.0).fract() * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
        ((1.0 + (full - 1.0) * s) * v * 255.0).round() as i32
    }))
}

fn channels(c: u32) -> [i32; 3] {
    [(c >> 16 & 255) as i32, (c >> 8 & 255) as i32, (c & 255) as i32]
}
fn join(c: [i32; 3]) -> u32 {
    c.iter().fold(0, |a, v| a << 8 | (*v).clamp(0, 255) as u32)
}

pub fn back() -> Rgba {
    rgb(THEME.with_borrow(|t| t.back), 1.0)
}
/// A surface that lies a little above the background: `c` is its colour on black.
pub fn ground(c: u32, a: f32) -> Rgba {
    THEME.with_borrow(|t| {
        let (b, c, k) = (channels(t.back), channels(c), if t.light { -1 } else { 1 });
        rgb(join([0, 1, 2].map(|i| b[i] + k * c[i])), a)
    })
}
/// Writing: `c` is its colour as white text on black.
pub fn ink(c: u32, a: f32) -> Rgba {
    THEME.with_borrow(|t| {
        let (b, w, c) = (channels(t.back), channels(t.text), channels(c));
        rgb(join([0, 1, 2].map(|i| b[i] + ((w[i] - b[i]) as f32 * c[i] as f32 / 255.0).round() as i32)), a)
    })
}
/// Quieter writing. The colour picked for it is that of the quietest tone, the others lie between it and the text.
pub fn quiet(c: u32) -> Rgba {
    match THEME.with_borrow(|t| t.quiet) {
        Some(q) => mix(rgb(q, 1.0), ink(0xffffff, 1.0), ((c & 255) as f32 - 136.0).max(0.0) / 119.0),
        None => ink(c, 1.0),
    }
}
pub fn light() -> bool {
    THEME.with_borrow(|t| t.light)
}
/// A link in a terminal: the colour picked for it, or the blue of the terminal.
pub fn link() -> Rgba {
    let own = THEME.with_borrow(|t| t.link);
    rgb(own.unwrap_or_else(|| cell(NAMED | 4)), 1.0)
}
/// A shadow. On a light background a fraction of it is enough.
pub fn shade(a: f32) -> Rgba {
    rgb(0, if light() { a * 0.22 } else { a })
}
/// A thin veil of the text colour, for lines and for what the mouse is on.
pub fn veil(a: f32) -> Rgba {
    ink(0xffffff, a)
}
/// The body of a small session.
pub fn card(over: f32) -> Rgba {
    match THEME.with_borrow(|t| t.card) {
        Some(c) => mix(rgb(c, 1.0), veil(1.0), 0.05 * over),
        None => veil(0.042 + 0.03 * over),
    }
}
/// What glass is tinted with: smoke, or the colour that was picked for cards.
pub fn smoke(a: f32) -> Rgba {
    match THEME.with_borrow(|t| t.card) {
        Some(c) => rgb(c, a),
        None => ground(0x06070a, a),
    }
}
/// A tone of the light: `c` is the blue of the design.
pub fn glow(c: u32, a: f32) -> Rgba {
    tint(Tint::Accent, c, a)
}
/// The same for a light that may have its own colour.
pub fn tint(of: Tint, c: u32, a: f32) -> Rgba {
    THEME.with_borrow_mut(|t| {
        let to = t.tints[of as usize];
        rgb(if to == ACCENT { c } else { *t.tones.entry((to, c)).or_insert_with(|| tone(c, to)) }, a)
    })
}
/// A tone of the light that keeps only the part `k` of its colour, just as bright.
pub fn pale(c: u32, a: f32, k: f32) -> Rgba {
    let [l, x, y] = lab(whole(glow(c, 1.0)));
    rgb(rgb_of(l, x * k, y * k), a)
}
/// Text on a body filled with the accent.
pub fn on_accent() -> Rgba {
    on_tint(Tint::Accent)
}
pub fn on_tint(of: Tint) -> Rgba {
    on(THEME.with_borrow(|t| t.tints[of as usize]))
}
pub fn on(c: u32) -> Rgba {
    rgb(if lab(c)[0] > 0.72 { 0 } else { 0xffffff }, 1.0)
}
/// A colour of a terminal cell. On a light background dark and light change places.
pub fn cell(c: u32) -> u32 {
    THEME.with_borrow_mut(|t| {
        let c = if c & 0xff00_0000 == NAMED { t.base[(c & 15) as usize] } else { c };
        if t.light { *t.turned.entry(c).or_insert_with(|| turn(c)) } else { c }
    })
}

/// The colour of an agent: chosen by the user, that of its logo, or one that its name picks.
pub fn agent(c: &Colors, name: &str) -> Option<u32> {
    if !c.agents {
        return None;
    }
    let own = c.agent.get(name).and_then(|h| read(h));
    Some(own.unwrap_or(match name {
        "claude" => 0xd97757,
        "codex" => STANDARD,
        "gemini" | "agy" | "antigravity" => 0x8b8cf5,
        "openrouter" => 0x94a3b8,
        _ => AGENTS[name.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % AGENTS.len()],
    }))
}

// ── Oklab, where equal steps look equal ──

fn lab(c: u32) -> [f32; 3] {
    let [r, g, b] = channels(c).map(|v| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s]
}

/// Back to a colour of the screen. What it cannot show loses colour, not brightness.
fn rgb_of(light: f32, a: f32, b: f32) -> u32 {
    let at = |k: f32| {
        let (a, b) = (a * k, b * k);
        let l = (light + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (light - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (light - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        [4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s, -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s, -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s]
    };
    let fits = |c: &[f32; 3]| c.iter().all(|v| (-0.002..=1.002).contains(v));
    let mut c = at(1.0);
    if !fits(&c) {
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..12 {
            let k = (lo + hi) / 2.0;
            if fits(&at(k)) { lo = k } else { hi = k }
        }
        c = at(lo);
    }
    join(c.map(|v| {
        let v = v.clamp(0.0, 1.0);
        ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0).round() as i32
    }))
}

/// What `c` is to the blue of the design, the result is to `to`.
fn tone(c: u32, to: u32) -> u32 {
    let ([l, a, b], [l0, a0, b0], [l1, a1, b1]) = (lab(c), lab(ACCENT), lab(to));
    let light = if l >= l0 { 1.0 - (1.0 - l) * (1.0 - l1) / (1.0 - l0) } else { l * l1 / l0 };
    let (c, c0, c1) = (a.hypot(b), a0.hypot(b0), a1.hypot(b1));
    let (h, c) = (b.atan2(a) - b0.atan2(a0) + b1.atan2(a1), c * c1 / c0);
    rgb_of(light, c * h.cos(), c * h.sin())
}

/// Dark becomes light and light dark. A colour stays light enough to be seen as one.
fn turn(c: u32) -> u32 {
    let [l, a, b] = lab(c);
    let least = 0.48 * (a.hypot(b) / 0.07).min(1.0);
    rgb_of((1.0 - l * 0.92).max(least), a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: u32, b: u32) -> bool {
        channels(a).iter().zip(channels(b)).all(|(x, y)| (x - y).abs() <= 1)
    }

    #[test]
    fn reads_colours() {
        assert_eq!((read("#1A6dff"), read(" fff "), read("#12"), read("grün"), read("")), (Some(0x1a6dff), Some(0xffffff), None, None, None));
        assert_eq!(read(&write(0x00ab0c)), Some(0x00ab0c));
    }

    #[test]
    fn the_design_stays_as_it_is_in_its_own_blue() {
        set(&Colors { accent: "#1a6dff".into(), ..Default::default() });
        assert_eq!(ground(0x0f1016, 1.0), rgb(0x0f1016, 1.0));
        assert_eq!(ink(0xb4b4bb, 1.0), rgb(0xb4b4bb, 1.0));
        assert_eq!(glow(0x2e80ff, 0.5), rgb(0x2e80ff, 0.5));
        assert_eq!(cell(NAMED | 1), 0xff6b63);
        assert!(near(tone(0xa9d0ff, ACCENT), 0xa9d0ff) && near(tone(0x1446ff, ACCENT), 0x1446ff));
    }

    #[test]
    fn tones_follow_the_accent() {
        // The accent itself becomes the new one, lighter tones stay lighter, and grey gets no colour.
        assert!(near(tone(ACCENT, 0x1fa865), 0x1fa865));
        assert!(lab(tone(0xa9d0ff, 0x1fa865))[0] > lab(0x1fa865)[0] + 0.1);
        let [r, g, b] = channels(tone(0x2e80ff, 0xc9c9c9));
        assert!((r - g).abs() < 6 && (g - b).abs() < 6);
    }

    #[test]
    fn hues_there_and_back() {
        for c in [0x000000, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xc9c9d1, 0x1a6dff, 0xd97757, 0x123456] {
            assert_eq!(of_hsv(hsv(c)), c, "{c:06x}");
        }
        assert_eq!(hsv(0x00ff00)[0], 1.0 / 3.0);
    }

    #[test]
    fn each_light_can_have_its_own_colour() {
        set(&Colors { light: "#1fa865".into(), ..Default::default() });
        assert!(near(whole(glow(ACCENT, 1.0)), STANDARD));
        assert!(near(whole(tint(Tint::Field, ACCENT, 1.0)), 0x1fa865));
        assert_eq!(tint(Tint::Behind, ACCENT, 1.0), glow(ACCENT, 1.0));
        set(&Colors::default());
    }

    #[test]
    fn single_terminal_colours_replace_those_of_the_set() {
        let c = Colors { terminal: "Nord".into(), sixteen: [("red".into(), "#ff0000".into()), ("blue".into(), "no colour".into())].into(), ..Default::default() };
        let l = sixteen(&c);
        assert_eq!((l[1], l[4], l[0]), (0xff0000, 0x81a1c1, 0x3b4252));
    }

    #[test]
    fn a_light_background_gets_dark_writing() {
        set(&Colors { background: "#f4f3ef".into(), ..Default::default() });
        assert!(ink(0xffffff, 1.0)[0] < 0.1 && ink(0x7f7f88, 1.0)[0] > 0.3);
        assert!(lab(cell(0xffffff))[0] < 0.2 && lab(cell(0x373737))[0] > 0.6);
        // Pale colours do not turn black.
        assert!((0.45..0.6).contains(&lab(cell(0xf0c674))[0]));
        set(&Colors::default());
    }
}
