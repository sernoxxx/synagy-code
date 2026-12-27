//! Videos: what is in a file, and its pictures one by one. ffmpeg reads them, because it knows every kind there is.

use crate::host::{Msg, Send};
use crate::measure::{self, Find, Flow, Frame, Gap};
use crate::os;
use serde_json::Value;
use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};

pub const ENDINGS: [&str; 8] = ["mp4", "mov", "mkv", "webm", "avi", "m4v", "gif", "webp"];

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub w: usize,
    pub h: usize,
    pub fps: f32,
    /// How many pictures it has. A photo has one.
    pub n: usize,
}
impl Info {
    pub fn moves(&self) -> bool {
        self.n > 1
    }
}

pub fn there() -> bool {
    os::find("ffmpeg").is_some() && os::find("ffprobe").is_some()
}

/// Reads what kind of video it is. None if it is none.
pub fn info(p: &Path) -> Option<Info> {
    let mut c = os::command(os::find("ffprobe")?);
    c.args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,avg_frame_rate,r_frame_rate,duration:stream_side_data=rotation:format=duration", "-of", "json"]);
    let out = c.arg(p).stdin(Stdio::null()).output().ok()?;
    facts(&serde_json::from_slice(&out.stdout).ok()?)
}
fn facts(v: &Value) -> Option<Info> {
    let s = &v["streams"][0];
    let rate = |k: &str| {
        let (a, b) = s[k].as_str()?.split_once('/')?;
        let (a, b): (f32, f32) = (a.parse().ok()?, b.parse().ok()?);
        (a > 0.0 && b > 0.0).then_some(a / b)
    };
    let (usual, base) = (rate("avg_frame_rate"), rate("r_frame_rate"));
    // Phones and screen recorders change the pace all the time. Then the finer one counts.
    let fps = match (usual, base) {
        (Some(u), Some(b)) if b <= 125.0 && b >= u * 0.99 => b,
        (u, b) => u.or(b)?.min(240.0),
    };
    let len: f32 = [&s["duration"], &v["format"]["duration"]].iter().find_map(|d| d.as_str()?.parse().ok())?;
    let (mut w, mut h) = (s["width"].as_u64()? as usize, s["height"].as_u64()? as usize);
    let turned = s["side_data_list"].as_array().is_some_and(|l| l.iter().any(|d| d["rotation"].as_i64().is_some_and(|r| r % 180 != 0)));
    if turned {
        (w, h) = (h, w);
    }
    let n = (len * fps).round() as usize;
    (w > 0 && h > 0 && n > 0).then_some(Info { w, h, fps, n })
}

/// The largest size inside of `most` by `most`, in even numbers.
pub fn within(i: &Info, most: usize) -> (usize, usize) {
    let k = (most as f32 / i.w.max(i.h) as f32).min(1.0);
    let even = |v: usize| ((v as f32 * k / 2.0).round() as usize * 2).max(2);
    (even(i.w), even(i.h))
}

/// Pictures from one place on, one after the other.
struct Reel {
    child: Child,
    out: ChildStdout,
    size: (usize, usize),
    next: usize,
}
impl Reel {
    fn open(p: &Path, i: &Info, size: (usize, usize), from: usize) -> Option<Self> {
        let mut c = os::command(os::find("ffmpeg")?);
        c.args(["-v", "error", "-nostdin"]);
        if from > 0 {
            // A little before it, so that rounding never skips the one that is meant.
            c.arg("-ss").arg(format!("{:.5}", (from as f32 - 0.25) / i.fps));
        }
        c.arg("-i").arg(p).args(["-an", "-sn", "-vf"]).arg(format!("fps={},scale={}:{}:flags=area", i.fps, size.0, size.1));
        c.args(["-pix_fmt", "rgba", "-f", "rawvideo", "-"]);
        let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let out = child.stdout.take()?;
        Some(Self { child, out, size, next: from })
    }
    fn next(&mut self) -> Option<Frame> {
        let mut px = vec![0; self.size.0 * self.size.1 * 4];
        self.out.read_exact(&mut px).ok()?;
        self.next += 1;
        Some(Frame { w: self.size.0, h: self.size.1, px })
    }
}
impl Drop for Reel {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Fetches the picture that is wanted right now. It goes on reading where it can, and jumps where that is faster.
pub struct Player {
    want: Arc<(Mutex<(usize, bool)>, Condvar)>,
}
impl Player {
    pub fn open(p: PathBuf, i: Info, size: (usize, usize), at: usize, got: impl Fn(usize, Arc<Frame>) + std::marker::Send + 'static) -> Self {
        let want = Arc::new((Mutex::new((at, false)), Condvar::new()));
        let mine = want.clone();
        std::thread::spawn(move || {
            // As many as fit into some 200 MB, so that a step back is there at once.
            let keep = (200_000_000 / (size.0 * size.1 * 4)).clamp(8, 90);
            let mut old: VecDeque<(usize, Arc<Frame>)> = VecDeque::new();
            let (mut reel, mut shown): (Option<Reel>, Option<usize>) = (None, None);
            loop {
                let at = {
                    let mut w = mine.0.lock().unwrap();
                    while !w.1 && shown == Some(w.0) {
                        w = mine.1.wait(w).unwrap();
                    }
                    if w.1 {
                        return;
                    }
                    w.0
                };
                if let Some(f) = old.iter().find(|f| f.0 == at) {
                    got(at, f.1.clone());
                    shown = Some(at);
                    continue;
                }
                if !reel.as_ref().is_some_and(|r| r.next <= at && at - r.next < 45) {
                    // Who goes back one step goes back another one as well.
                    let back = if shown.is_some_and(|s| at < s && s - at < 4) { keep.min(16) - 1 } else { 0 };
                    reel = Reel::open(&p, &i, size, at.saturating_sub(back));
                }
                match reel.as_mut().and_then(|r| r.next().map(|f| (r.next - 1, Arc::new(f)))) {
                    Some((n, f)) => {
                        if n == at {
                            got(at, f.clone());
                            shown = Some(at);
                        }
                        old.retain(|o| o.0 != n);
                        old.push_back((n, f));
                        if old.len() > keep {
                            old.pop_front();
                        }
                    }
                    None => {
                        // Past the end the last one stays.
                        reel = None;
                        if let Some(f) = old.iter().filter(|f| f.0 < at).max_by_key(|f| f.0) {
                            got(at, f.1.clone());
                        }
                        shown = Some(at);
                    }
                }
            }
        });
        Self { want }
    }
    pub fn show(&self, at: usize) {
        self.want.0.lock().unwrap().0 = at;
        self.want.1.notify_one();
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.want.0.lock().unwrap().1 = true;
        self.want.1.notify_one();
    }
}

/// What came out of looking through whole videos.
#[derive(Clone, Default)]
pub struct Study {
    /// What each of them does wrong by itself.
    pub finds: [Vec<Find>; 2],
    pub moves: Vec<f32>,
    /// How much of each picture looks the same in both, and where it does not.
    pub same: Vec<f32>,
    pub apart: Vec<Find>,
    /// By how many pictures the second one runs late.
    pub late: Option<i32>,
    /// From 0 to 1.
    pub done: f32,
}

/// Longer videos are looked at only this far, in pictures.
pub const MOST: usize = 36_000;

/// Looks through one or two videos. With `late` the second one is read that much later, otherwise that is found out.
pub fn study(a: (PathBuf, Info), b: Option<(PathBuf, Info)>, late: Option<i32>, stop: Arc<AtomicBool>, got: impl Fn(Study) + std::marker::Send + 'static) {
    std::thread::spawn(move || {
        let mut s = Study::default();
        let pace = a.1.fps;
        // Both at the pace of the first one, otherwise they drift apart.
        let b = b.map(|(p, i)| (p, Info { n: (i.n as f32 / i.fps * pace).round() as usize, fps: pace, ..i }));
        if let Some(b) = &b {
            s.late = late.or_else(|| {
                let small = |v: &(PathBuf, Info)| -> Vec<Frame> {
                    let mut r = Reel::open(&v.0, &v.1, (64, 36), 0);
                    let n = (pace * 30.0) as usize;
                    std::iter::from_fn(|| r.as_mut()?.next()).take_while(|_| !stop.load(Relaxed)).take(n).collect()
                };
                measure::late(&small(&a), &small(b), pace as i32)
            });
        }
        let off = s.late.unwrap_or(0);
        let size = within(&a.1, if b.is_some() { 320 } else { 240 });
        let start = |v: &(PathBuf, Info), from: i32| Reel::open(&v.0, &v.1, size, from.max(0) as usize);
        let mut ra = start(&a, 0);
        let mut rb = b.as_ref().and_then(|b| start(b, off));
        let mut flows = [Flow::default(), Flow::default()];
        let mut hows = vec![];
        let n = b.as_ref().map_or(a.1.n, |b| a.1.n.min(b.1.n)).clamp(1, MOST);
        let mut told = std::time::Instant::now();
        while let Some(f) = ra.as_mut().and_then(Reel::next).filter(|_| !stop.load(Relaxed) && flows[0].moves.len() < MOST) {
            let i = flows[0].moves.len();
            flows[0].next(&f);
            // Before it starts there is nothing to compare with.
            if i as i32 + off >= 0 {
                if let Some(g) = rb.as_mut().and_then(Reel::next) {
                    flows[1].next(&g);
                    let g = measure::compare(&f, &g, 320);
                    s.same.push(g.same);
                    hows.push(g.spots.first().map_or(0, |s| s.how));
                }
            } else {
                s.same.push(100.0);
                hows.push(0);
            }
            if told.elapsed().as_millis() > 250 {
                told = std::time::Instant::now();
                s.done = (i as f32 / n as f32).min(0.99);
                s.moves = flows[0].moves.clone();
                got(s.clone());
            }
        }
        if stop.load(Relaxed) {
            return;
        }
        s.finds = [flows[0].finds(pace), flows[1].finds(pace)];
        // The second one is told in the time of the first.
        s.finds[1].iter_mut().for_each(|f| {
            let back = |i: usize| (i as i32 - off.min(0)).max(0) as usize;
            (f.from, f.to) = (back(f.from), back(f.to));
        });
        s.apart = measure::apart(&hows, pace);
        s.moves = std::mem::take(&mut flows[0].moves);
        s.done = 1.0;
        got(s);
    });
}

/// Loads a photo, or a video's facts. `Err` says that ffmpeg is missing.
pub fn read(p: &Path) -> Result<Option<(Info, Option<Frame>)>, ()> {
    let end = p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
    // GIF and WebP can be both.
    if ENDINGS.contains(&end.as_str()) {
        if there() {
            if let Some(i) = info(p).filter(Info::moves) {
                return Ok(Some((i, None)));
            }
        } else if end != "gif" && end != "webp" {
            return Err(());
        }
    }
    let i = image::ImageReader::open(p).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.decode().ok());
    let Some(i) = i else {
        // An unknown ending may still be a video.
        return if there() { Ok(info(p).filter(Info::moves).map(|i| (i, None))) } else { Ok(None) };
    };
    let i = if i.width().max(i.height()) > 4096 { i.thumbnail(4096, 4096) } else { i };
    let mut i = i.into_rgba8();
    // See-through pictures lie on black, like everywhere here.
    for p in i.pixels_mut() {
        let a = p.0[3] as u32;
        p.0 = [0, 1, 2, 3].map(|c| if c == 3 { 255 } else { (p.0[c] as u32 * a / 255) as u8 });
    }
    let (w, h) = (i.width() as usize, i.height() as usize);
    Ok(Some((Info { w, h, fps: 1.0, n: 1 }, Some(Frame { w, h, px: i.into_raw() }))))
}

/// The difference of two pictures as a picture of its own: black where they are the same.
pub fn differ(a: &Frame, b: &Frame) -> Frame {
    let k = (1280.0 / a.w.max(a.h) as f32).min(1.0);
    let (w, h) = ((a.w as f32 * k) as usize, (a.h as f32 * k) as usize);
    let (a, b) = (a.fit(w, h), b.fit(w, h));
    let px = a.px.chunks_exact(4).zip(b.px.chunks_exact(4)).flat_map(|(a, b)| [0, 1, 2, 3].map(|c| if c == 3 { 255 } else { (a[c].abs_diff(b[c]) as u32 * 3).min(255) as u8 })).collect();
    Frame { w, h, px }
}

/// Compares two pictures without holding up the window.
pub fn weigh(a: Arc<Frame>, b: Arc<Frame>, send: Send, gen: u64, at: usize) {
    std::thread::spawn(move || {
        let (g, d): (Gap, Frame) = (measure::compare(&a, &b, 1280), differ(&a, &b));
        send(Msg::Check(gen, crate::check::News::Gap(at, Box::new(g), d)));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn facts_of_a_video() {
        let v = json!({"streams": [{"width": 1920, "height": 1080, "avg_frame_rate": "30000/1001", "r_frame_rate": "30/1", "duration": "2.0", "side_data_list": [{"rotation": -90}]}]});
        assert_eq!(facts(&v), Some(Info { w: 1080, h: 1920, fps: 30.0, n: 60 }));
        // A screen recording that only names a clock as its pace.
        let v = json!({"streams": [{"width": 100, "height": 50, "avg_frame_rate": "24/1", "r_frame_rate": "90000/1"}], "format": {"duration": "1.5"}});
        assert_eq!(facts(&v), Some(Info { w: 100, h: 50, fps: 24.0, n: 36 }));
        assert_eq!(facts(&json!({"streams": []})), None);
    }

    /// Needs ffmpeg, and says so where there is none.
    #[test]
    fn shows_the_picture_that_is_wanted_and_finds_what_is_wrong() {
        if !there() {
            return eprintln!("No ffmpeg here, nothing was tried.");
        }
        let dir = std::env::temp_dir().join(format!("scode-film-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Each picture is one step brighter than the one before. The second film stands still from 1.0 to 1.4 s.
        let make = |name: &str, look: &str| {
            let p = dir.join(name);
            let ok = os::command(os::find("ffmpeg").unwrap()).args(["-v", "error", "-y", "-f", "lavfi", "-i", look, "-c:v", "ffv1"]).arg(&p).stdin(Stdio::null()).status().unwrap();
            assert!(ok.success());
            p
        };
        let grey = make("grey.mkv", "color=black:s=160x90:r=30:d=3,geq=lum='16+N*2':cb=128:cr=128");
        let i = info(&grey).unwrap();
        assert_eq!((i.w, i.h, i.fps, i.n), (160, 90, 30.0, 90));
        let (tx, rx) = channel();
        let p = Player::open(grey, i, (160, 90), 0, move |n, f| {
            let _ = tx.send((n, f.px[0]));
        });
        let mut last = None;
        for want in [0usize, 1, 40, 39, 38, 80, 5] {
            p.show(want);
            let (n, v) = loop {
                let g = rx.recv_timeout(Duration::from_secs(10)).unwrap();
                if g.0 == want {
                    break g;
                }
            };
            let should = (want as f32 * 2.0 * 255.0 / 219.0).round() as i32;
            assert!((v as i32 - should).abs() <= 1, "picture {n}: {v} instead of {should}");
            last = Some(n);
        }
        assert_eq!(last, Some(5));

        let moving = make("moving.mkv", "testsrc2=s=320x180:r=30:d=3");
        let stuck = make("stuck.mkv", "testsrc2=s=320x180:r=30:d=3,select='not(between(n,30,41))',setpts='if(gte(N,30),N+12,N)/30/TB',fps=30");
        let look = |a: &PathBuf, b: Option<&PathBuf>| {
            let (tx, rx) = channel();
            let with = |p: &PathBuf| (p.clone(), info(p).unwrap());
            study(with(a), b.map(with), None, Arc::default(), move |s| drop(tx.send(s)));
            loop {
                let s = rx.recv_timeout(Duration::from_secs(20)).unwrap();
                if s.done == 1.0 {
                    return s;
                }
            }
        };
        let s = look(&moving, None);
        assert_eq!(s.finds[0], vec![]);
        let s = look(&moving, Some(&stuck));
        assert!(s.finds[0].is_empty() && s.finds[1].iter().any(|f| f.what == measure::What::Still && f.from.abs_diff(30) < 3), "{:?}", s.finds);
        assert!(s.apart.iter().all(|f| f.from > 27 && f.to < 45) && !s.apart.is_empty(), "{:?}", s.apart);
        let _ = std::fs::remove_dir_all(dir);
    }
}
