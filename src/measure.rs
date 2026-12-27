//! Measuring pictures and videos: how far two of them are apart and where, and what is wrong in the way one moves.

/// A picture in red, green, blue and alpha.
#[derive(Clone, Default)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}
impl Frame {
    /// The same picture in another size. Smaller ones are averaged, so nothing in it gets lost.
    pub fn fit(&self, w: usize, h: usize) -> Frame {
        if (self.w, self.h) == (w, h) {
            return self.clone();
        }
        let mut px = vec![255; w * h * 4];
        let (kx, ky) = (self.w as f32 / w as f32, self.h as f32 / h as f32);
        for y in 0..h {
            let y0 = ((y as f32 * ky) as usize).min(self.h - 1);
            let y1 = (((y + 1) as f32 * ky).ceil() as usize).clamp(y0 + 1, self.h);
            for x in 0..w {
                let x0 = ((x as f32 * kx) as usize).min(self.w - 1);
                let x1 = (((x + 1) as f32 * kx).ceil() as usize).clamp(x0 + 1, self.w);
                let mut sum = [0u32; 3];
                for v in y0..y1 {
                    for p in self.px[(v * self.w + x0) * 4..(v * self.w + x1) * 4].chunks_exact(4) {
                        for c in 0..3 {
                            sum[c] += p[c] as u32;
                        }
                    }
                }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                for c in 0..3 {
                    px[(y * w + x) * 4 + c] = ((sum[c] + n / 2) / n) as u8;
                }
            }
        }
        Frame { w, h, px }
    }
}

/// How the eye sees a colour: lightness, green to red, blue to yellow.
type Lab = [f32; 3];
fn lab(px: &[u8]) -> Vec<Lab> {
    let line: Vec<f32> = (0..256).map(|v| v as f32 / 255.0).map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }).collect();
    let f = |t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 };
    px.chunks_exact(4)
        .map(|p| {
            let (r, g, b) = (line[p[0] as usize], line[p[1] as usize], line[p[2] as usize]);
            let x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047);
            let y = f(0.2126 * r + 0.7152 * g + 0.0722 * b);
            let z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883);
            [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
        })
        .collect()
}
/// Each point becomes the middle of its neighbours. Without that, every smoothed edge would count as a difference.
fn soft(v: &[Lab], w: usize, h: usize) -> Vec<Lab> {
    let pass = |v: &[Lab], step: usize, at: &dyn Fn(usize) -> (usize, usize)| -> Vec<Lab> {
        (0..v.len())
            .map(|i| {
                let (p, n) = at(i);
                let a = if p > 0 { v[i - step] } else { v[i] };
                let b = if p + 1 < n { v[i + step] } else { v[i] };
                [0, 1, 2].map(|c| (a[c] + v[i][c] + b[c]) / 3.0)
            })
            .collect()
    };
    let across = pass(v, 1, &|i| (i % w, w));
    pass(&across, w, &|i| (i / w, h))
}

/// A place where the two differ, as shares of the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// 3 is obvious, 2 visible side by side, 1 a detail.
    pub how: u8,
}
#[derive(Clone, Debug, Default)]
pub struct Gap {
    /// How many percent look the same.
    pub same: f32,
    pub spots: Vec<Spot>,
    /// How far the second one lies to the right and further down, in points of the first.
    pub shift: (i32, i32),
    /// How much lighter the second one is, from -100 to 100, and how much warmer.
    pub light: f32,
    pub warm: f32,
}

const CELL: usize = 8;
/// Smaller differences between two colours nobody sees.
const SEEN: f32 = 2.3;

/// Compares the second picture with the first one. `most` is the longer side in which that happens.
pub fn compare(a: &Frame, b: &Frame, most: usize) -> Gap {
    if a.px.is_empty() || b.px.is_empty() {
        return Gap::default();
    }
    let k = (most as f32 / a.w.max(a.h) as f32).min(1.0);
    let (w, h) = (((a.w as f32 * k) as usize).max(CELL), ((a.h as f32 * k) as usize).max(CELL));
    let (la, lb) = (lab(&a.fit(w, h).px), lab(&b.fit(w, h).px));
    let shift = shift(&la, &lb, w, h);
    let (la, lb) = (soft(&la, w, h), soft(&lb, w, h));
    let n = (w * h) as f32;
    let mean = |v: &[Lab], c: usize| v.iter().map(|p| p[c]).sum::<f32>() / n;
    let far: Vec<f32> = la.iter().zip(&lb).map(|(a, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()).collect();
    let same = 100.0 * far.iter().filter(|d| **d < SEEN).count() as f32 / n;
    let grid = (w.div_ceil(CELL), h.div_ceil(CELL));
    let mut cells = vec![(0.0f32, 0u32); grid.0 * grid.1];
    for (i, d) in far.iter().enumerate() {
        let c = &mut cells[(i / w / CELL) * grid.0 + i % w / CELL];
        *c = (c.0 + d, c.1 + 1);
    }
    let cells: Vec<f32> = cells.iter().map(|c| c.0 / c.1.max(1) as f32).collect();
    let k = a.w as f32 / w as f32;
    Gap {
        same,
        spots: spots(&cells, grid),
        shift: ((shift.0 as f32 * k).round() as i32, (shift.1 as f32 * k).round() as i32),
        light: mean(&lb, 0) - mean(&la, 0),
        warm: mean(&lb, 2) - mean(&la, 2),
    }
}

/// Cells that differ and touch each other become one place. The worst ones come first.
fn spots(cells: &[f32], (gw, gh): (usize, usize)) -> Vec<Spot> {
    let mut seen = vec![false; cells.len()];
    let mut out: Vec<(f32, Spot)> = vec![];
    for from in 0..cells.len() {
        if seen[from] || cells[from] < SEEN {
            continue;
        }
        let (mut todo, mut sum, mut top, mut n) = (vec![from], 0.0, 0.0f32, 0);
        let (mut x0, mut y0, mut x1, mut y1) = (gw, gh, 0, 0);
        seen[from] = true;
        while let Some(i) = todo.pop() {
            let (x, y) = (i % gw, i / gw);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            (sum, top, n) = (sum + cells[i], top.max(cells[i]), n + 1);
            // One quiet cell in between does not part them.
            for v in y.saturating_sub(2)..(y + 3).min(gh) {
                for u in x.saturating_sub(2)..(x + 3).min(gw) {
                    let j = v * gw + u;
                    if !seen[j] && cells[j] >= SEEN {
                        seen[j] = true;
                        todo.push(j);
                    }
                }
            }
        }
        let how = if top > 20.0 && n > 3 || sum > 400.0 { 3 } else if top > 8.0 || sum > 60.0 { 2 } else { 1 };
        if n > 1 || how > 1 {
            let (w, h) = (gw as f32, gh as f32);
            out.push((sum, Spot { x: x0 as f32 / w, y: y0 as f32 / h, w: (x1 - x0) as f32 / w, h: (y1 - y0) as f32 / h, how }));
        }
    }
    out.sort_by(|a, b| b.1.how.cmp(&a.1.how).then(b.0.total_cmp(&a.0)));
    out.into_iter().map(|s| s.1).take(12).collect()
}

/// Tries whether the second one is the same picture, only moved. (0, 0) where that explains nothing.
fn shift(a: &[Lab], b: &[Lab], w: usize, h: usize) -> (i32, i32) {
    let off = |dx: i32, dy: i32, step: usize| {
        let (mut sum, mut n) = (0.0, 0u32);
        for y in (dy.unsigned_abs() as usize..h - (dy.unsigned_abs() as usize).min(h)).step_by(step) {
            for x in (dx.unsigned_abs() as usize..w - (dx.unsigned_abs() as usize).min(w)).step_by(step) {
                let (u, v) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                if u < w && v < h {
                    sum += (a[y * w + x][0] - b[v * w + u][0]).abs();
                    n += 1;
                }
            }
        }
        if n == 0 { f32::MAX } else { sum / n as f32 }
    };
    let still = off(0, 0, 3);
    if still < 0.05 {
        return (0, 0);
    }
    let most = (w.min(h) as i32 / 12).min(40);
    let mut best = (still, 0, 0);
    let look = |x: i32, y: i32, step: usize, best: &mut (f32, i32, i32)| {
        let d = off(x, y, step);
        if d < best.0 {
            *best = (d, x, y);
        }
    };
    for y in (-most..=most).step_by(2) {
        for x in (-most..=most).step_by(2) {
            look(x, y, 7, &mut best);
        }
    }
    let (_, cx, cy) = best;
    best = (still, 0, 0);
    for y in cy - 2..=cy + 2 {
        for x in cx - 2..=cx + 2 {
            look(x, y, 3, &mut best);
        }
    }
    if best.0 < still * 0.6 { (best.1, best.2) } else { (0, 0) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What {
    /// Nothing moves although it did just before and does right after.
    Still,
    /// The same picture is shown twice again and again.
    Double,
    /// One picture that does not belong there.
    Flash,
    Flicker,
    Black,
    /// Another scene. That is no mistake.
    Cut,
    /// The two videos look different here.
    Differs,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Find {
    pub what: What,
    /// First and last picture of it.
    pub from: usize,
    pub to: usize,
    pub how: u8,
}

/// Goes through a video picture by picture and keeps only what it needs to judge how it moves.
#[derive(Default)]
pub struct Flow {
    before: Vec<Vec<f32>>,
    /// How much changes from one picture to the next.
    pub moves: Vec<f32>,
    /// The same, only where most happens. A small thing that moves changes little of the whole.
    peaks: Vec<f32>,
    /// The same over two pictures: small when the one in between stood out.
    skips: Vec<f32>,
    pub light: Vec<f32>,
}
impl Flow {
    pub fn next(&mut self, f: &Frame) {
        let l: Vec<f32> = f.px.chunks_exact(4).map(|p| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32).collect();
        let far = |o: Option<&Vec<f32>>| o.map_or(0.0, |o| o.iter().zip(&l).map(|(a, b)| (a - b).abs()).sum::<f32>() / l.len().max(1) as f32);
        self.moves.push(far(self.before.last()));
        self.peaks.push(self.before.last().map_or(0.0, |o| {
            let mut cells = vec![0.0f32; f.w.div_ceil(CELL) * f.h.div_ceil(CELL)];
            for (i, (a, b)) in o.iter().zip(&l).enumerate() {
                cells[(i / f.w / CELL) * f.w.div_ceil(CELL) + i % f.w / CELL] += (a - b).abs();
            }
            cells.into_iter().fold(0.0, f32::max) / (CELL * CELL) as f32
        }));
        self.skips.push(if self.before.len() > 1 { far(self.before.first()) } else { 0.0 });
        self.light.push(l.iter().sum::<f32>() / l.len().max(1) as f32);
        if self.before.len() > 1 {
            self.before.remove(0);
        }
        self.before.push(l);
    }

    pub fn finds(&self, fps: f32) -> Vec<Find> {
        let (m, n) = (&self.moves, self.moves.len());
        let mut out = vec![];
        // The usual movement around a picture, without that picture itself.
        let around = |l: &[f32], from: usize, to: usize, r: usize| {
            let mut v: Vec<f32> = (from.saturating_sub(r).max(1)..from).chain(to + 1..(to + 1 + r).min(n)).filter(|i| self.peaks[*i] > STILL).map(|i| l[i]).collect();
            v.sort_by(f32::total_cmp);
            v.get(v.len() / 2).copied().unwrap_or(0.0)
        };
        let runs = |on: &dyn Fn(usize) -> bool| {
            let (mut v, mut from) = (vec![], None);
            for i in 0..=n {
                match (i < n && on(i), from) {
                    (true, None) => from = Some(i),
                    (false, Some(f)) => {
                        v.push((f, i - 1));
                        from = None;
                    }
                    _ => {}
                }
            }
            v
        };
        for (a, b) in runs(&|i| self.light[i] < 5.0) {
            // Many videos start and end in black.
            if b - a >= 1 && a > 0 && b + 1 < n {
                out.push(Find { what: What::Black, from: a, to: b, how: 2 });
            }
        }
        let still = runs(&|i| i > 0 && self.peaks[i] <= STILL);
        let near = (fps * 0.4) as usize + 2;
        let long = ((fps * 0.09) as usize).max(2);
        let mut single = vec![];
        for (a, b) in still {
            let busy = a > 2 && b + 3 < n && self.light[a] >= 5.0 && self.peaks[a - 1] > STILL && around(&self.peaks, a, b, near) > STILL * 4.0;
            if busy && b - a + 1 >= long && (b - a) as f32 <= fps * 1.5 {
                out.push(Find { what: What::Still, from: a, to: b, how: if (b - a) as f32 > fps * 0.2 { 3 } else { 2 } });
            } else if busy && b - a + 1 < long {
                single.push(a);
            }
        }
        // One doubled picture is nobody's business, but a whole stretch of them stutters.
        let mut at = 0;
        while at < single.len() {
            let mut end = at;
            while end + 1 < single.len() && (single[end + 1] - single[end]) as f32 <= fps * 0.5 {
                end += 1;
            }
            if end - at >= 3 {
                out.push(Find { what: What::Double, from: single[at], to: single[end], how: 2 });
            }
            at = end + 1;
        }
        for i in 2..n {
            let usual = around(m, i, i, near).max(0.4);
            if m[i] < usual * 5.0 || m[i] < 5.0 || self.light[i] < 5.0 || self.light[i - 1] < 5.0 {
                continue;
            }
            // Back again right after it: only that one stood out.
            if i + 1 < n && self.skips[i + 1] < m[i] * 0.45 && m[i + 1] > m[i] * 0.5 {
                out.push(Find { what: What::Flash, from: i, to: i, how: 3 });
            } else if !(self.skips[i] < m[i - 1] * 0.45 && m[i - 1] > 5.0) {
                out.push(Find { what: What::Cut, from: i, to: i, how: 0 });
            }
        }
        // Light that goes up and down with every picture.
        let step = |i: usize| self.light[i] - self.light[i - 1];
        for (a, b) in runs(&|i| i > 1 && step(i).abs() > 1.2 && step(i) * step(i - 1) < 0.0) {
            if b - a >= 5 {
                out.push(Find { what: What::Flicker, from: a - 1, to: b, how: 3 });
            }
        }
        // Each of these pictures stands out as well, but that is the flicker.
        let shaky: Vec<(usize, usize)> = out.iter().filter(|f| f.what == What::Flicker).map(|f| (f.from, f.to)).collect();
        out.retain(|f| !matches!(f.what, What::Flash | What::Cut) || !shaky.iter().any(|s| (s.0..=s.1 + 1).contains(&f.from)));
        out.sort_by_key(|f| f.from);
        out
    }
}
/// Less than that, where most happens, is only noise of the compression.
const STILL: f32 = 0.7;

/// Stretches in which two videos look different, from the worst place in each picture.
pub fn apart(hows: &[u8], fps: f32) -> Vec<Find> {
    let mut out: Vec<Find> = vec![];
    for (i, &how) in hows.iter().enumerate().filter(|h| *h.1 > 1) {
        match out.last_mut() {
            Some(l) if (i - l.to) as f32 <= fps * 0.25 => (l.to, l.how) = (i, l.how.max(how)),
            _ => out.push(Find { what: What::Differs, from: i, to: i, how }),
        }
    }
    out
}

/// By how many pictures the second video runs late, from small versions of both. None where nothing fits better.
pub fn late(a: &[Frame], b: &[Frame], most: i32) -> Option<i32> {
    let off = |d: i32| {
        let (mut sum, mut n) = (0.0, 0);
        for (i, f) in a.iter().enumerate().step_by((a.len() / 240).max(1)) {
            let Some(g) = usize::try_from(i as i32 + d).ok().and_then(|j| b.get(j)).filter(|g| g.px.len() == f.px.len()) else { continue };
            sum += f.px.iter().zip(&g.px).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f32 / f.px.len() as f32;
            n += 1;
        }
        // Too little left to say anything.
        if n * 2 < a.len().min(240) { f32::MAX } else { sum / n as f32 }
    };
    let still = off(0);
    let best = (-most..=most).map(|d| (off(d), d)).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.abs().cmp(&b.1.abs())))?;
    (best.1 != 0 && best.0 < still * 0.6).then_some(best.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scene with something to hold on to, with a box at a place.
    fn scene(w: usize, h: usize, bx: i32, by: i32, c: [u8; 3]) -> Frame {
        let mut px = vec![255; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let inside = (bx..bx + 40).contains(&(x as i32)) && (by..by + 30).contains(&(y as i32));
                let v = if inside { c } else { [(x * 90 / w) as u8 + 20, (y * 90 / h) as u8 + 20, 60] };
                px[i..i + 3].copy_from_slice(&v);
            }
        }
        Frame { w, h, px }
    }

    #[test]
    fn the_same_is_the_same() {
        let a = scene(320, 200, 50, 60, [220, 40, 40]);
        let g = compare(&a, &a, 960);
        assert_eq!((g.same, g.shift, g.spots.len()), (100.0, (0, 0), 0));
        // Also in twice the size.
        let g = compare(&a, &a.fit(640, 400), 960);
        assert!(g.same > 99.0, "{}", g.same);
    }

    #[test]
    fn finds_the_place_and_the_colour() {
        let a = scene(320, 200, 50, 60, [220, 40, 40]);
        let b = scene(320, 200, 50, 60, [40, 40, 220]);
        let g = compare(&a, &b, 960);
        assert_eq!(g.spots.len(), 1, "{:?}", g.spots);
        let s = &g.spots[0];
        assert_eq!(s.how, 3);
        let near = |a: f32, b: f32| (a - b).abs() < 0.05;
        assert!(near(s.x, 50.0 / 320.0) && near(s.y, 60.0 / 200.0) && near(s.w, 40.0 / 320.0) && near(s.h, 30.0 / 200.0), "{s:?}");
        assert!((g.same - 98.1).abs() < 0.5, "{}", g.same);
        assert!(g.warm < 0.0);
    }

    #[test]
    fn finds_what_only_moved() {
        // Stripes and a box, everything 6 to the right and 4 down.
        let all = |dx: i32, dy: i32| {
            let (w, h) = (300usize, 220usize);
            let mut px = vec![255; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let (u, v) = (x as i32 - dx, y as i32 - dy);
                    let on = (u.div_euclid(37) * 7 + v.div_euclid(23) * 5).rem_euclid(3) as u8;
                    px[(y * w + x) * 4..][..3].fill(40 + on * 80);
                }
            }
            Frame { w, h, px }
        };
        assert_eq!(compare(&all(0, 0), &all(6, 4), 960).shift, (6, 4));
        assert_eq!(compare(&all(0, 0), &all(0, -5), 960).shift, (0, -5));
    }

    #[test]
    fn darker_is_darker() {
        let a = scene(320, 200, 50, 60, [200, 200, 200]);
        let mut b = a.clone();
        b.px.chunks_exact_mut(4).for_each(|p| p[..3].iter_mut().for_each(|c| *c = (*c as f32 * 0.7) as u8));
        assert!(compare(&a, &b, 960).light < -5.0);
    }

    fn film(n: usize, at: impl Fn(usize) -> Frame) -> Vec<Find> {
        let mut f = Flow::default();
        (0..n).for_each(|i| f.next(&at(i)));
        f.finds(30.0)
    }
    fn smooth(i: usize) -> Frame {
        scene(160, 90, i as i32 * 2 - 40, 30, [255, 255, 255])
    }

    #[test]
    fn a_smooth_film_has_nothing() {
        assert_eq!(film(60, smooth), vec![]);
    }
    #[test]
    fn finds_what_stands_still() {
        let v = film(70, |i| smooth(if i < 30 { i } else if i < 40 { 29 } else { i - 10 }));
        assert_eq!(v, vec![Find { what: What::Still, from: 30, to: 39, how: 3 }]);
    }
    #[test]
    fn finds_a_small_thing_that_stands_still() {
        // A box of 8 by 8 in 320 by 180.
        let at = |i: usize| {
            let mut px = [10, 12, 18, 255].repeat(320 * 180);
            for y in 80..88 {
                for x in 0..8 {
                    px[(y * 320 + x + i * 2) * 4..][..3].copy_from_slice(&[30, 104, 255]);
                }
            }
            Frame { w: 320, h: 180, px }
        };
        let v = film(70, |i| at(if i < 30 { i } else if i < 40 { 29 } else { i - 10 }));
        assert_eq!(v, vec![Find { what: What::Still, from: 30, to: 39, how: 3 }]);
    }
    #[test]
    fn finds_doubled_pictures() {
        // 15 pictures a second in a film of 30.
        let v = film(60, |i| smooth(i / 2 * 2));
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(v[0].what, What::Double);
    }
    #[test]
    fn finds_a_flash_a_cut_and_black() {
        let white = |i: usize| if i == 25 { Frame { w: 160, h: 90, px: vec![255; 160 * 90 * 4] } } else { smooth(i) };
        assert_eq!(film(60, white), vec![Find { what: What::Flash, from: 25, to: 25, how: 3 }]);
        let cut = |i: usize| {
            let mut f = smooth(i);
            if i >= 30 {
                f.px.chunks_exact_mut(4).for_each(|p| p[..3].iter_mut().for_each(|c| *c = 255 - *c));
            }
            f
        };
        assert_eq!(film(60, cut), vec![Find { what: What::Cut, from: 30, to: 30, how: 0 }]);
        let black = |i: usize| if (20..24).contains(&i) { Frame { w: 160, h: 90, px: [0, 0, 0, 255].repeat(160 * 90) } } else { smooth(i) };
        assert_eq!(film(60, black), vec![Find { what: What::Black, from: 20, to: 23, how: 2 }]);
    }
    #[test]
    fn finds_flicker() {
        let v = film(60, |i| {
            let mut f = smooth(i);
            if (20..40).contains(&i) && i % 2 == 0 {
                f.px.chunks_exact_mut(4).for_each(|p| p[..3].iter_mut().for_each(|c| *c = c.saturating_add(12)));
            }
            f
        });
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(v[0].what, What::Flicker);
    }
    #[test]
    fn finds_who_is_late() {
        let small = |i: usize| scene(64, 36, i as i32, 3, [255, 255, 255]);
        let a: Vec<Frame> = (0..60).map(small).collect();
        let b: Vec<Frame> = (0..60usize).map(|i| small(i.saturating_sub(5))).collect();
        assert_eq!(late(&a, &b, 15), Some(5));
        assert_eq!(late(&a, &a, 15), None);
    }
    #[test]
    fn stretches_that_differ() {
        let mut hows = vec![0; 60];
        hows[5] = 1;
        hows[20..30].fill(3);
        hows[33] = 2;
        assert_eq!(apart(&hows, 30.0), vec![Find { what: What::Differs, from: 20, to: 33, how: 3 }]);
    }
}
