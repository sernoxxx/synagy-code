//! The break: a site to scroll through, in a session of its own. Synagy Code brings no browser along. It starts the one
//! that is installed, without a window and with a profile of its own, gets its pictures and hands it mouse and keys.
//! Both talk over a pair of pipes that nobody else can reach, and when this program ends, the browser ends too.

use crate::host::{Msg, Send};
use crate::os::{self, Kind};
use base64::Engine;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, PipeReader, PipeWriter, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The session that shows it.
pub const ID: &str = "break";

pub struct Site {
    pub name: &'static str,
    pub logo: &'static str,
    pub url: &'static str,
    /// It turns browsers without a window away, so it opens in the user's own one.
    pub outside: bool,
}
pub const SITES: [Site; 5] = [
    Site { name: "YouTube Shorts", logo: "shorts", url: "https://www.youtube.com/shorts", outside: false },
    Site { name: "YouTube", logo: "youtube", url: "https://www.youtube.com/", outside: false },
    Site { name: "TikTok", logo: "tiktok", url: "https://www.tiktok.com/foryou", outside: false },
    Site { name: "Instagram", logo: "instagram", url: "https://www.instagram.com/reels/", outside: false },
    Site { name: "X", logo: "x", url: "https://x.com/home", outside: true },
];

/// What the browser reports.
pub enum News {
    /// A new picture waits, see `Web::picture`.
    Picture,
    /// The page has another address now.
    At(String),
    /// The window for signing in was closed again.
    SignedIn,
    /// It ended by itself, or never started.
    Over,
}

pub struct Picture {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Links that want a window of their own stay in this one, and one button rules over the sound of every site: some
/// start silent by themselves.
const SCRIPT: &str = r#"(() => {
  if (window.__break) return;
  const all = () => document.querySelectorAll('video, audio');
  window.__break = { quiet: QUIET, set(q) { this.quiet = q; for (const m of all()) m.muted = q; } };
  addEventListener('playing', e => { if (e.target.muted !== undefined) e.target.muted = window.__break.quiet; }, true);
  addEventListener('click', e => { const a = e.target.closest?.('a[target]'); if (a) a.removeAttribute('target'); }, true);
  window.open = u => { if (u) location.href = u; return null; };
})()"#;

type Line = Arc<Mutex<PipeWriter>>;

/// Width and height in points, and how many pixels of a point are shown.
pub type Size = (u32, u32, f32);

/// The window that the page is in, although nobody sees it. Some browsers put a bar of their own above the page now and
/// then, and Windows has an edge around it. The window grows by as much, so that the page keeps its size.
struct Fit {
    size: Size,
    window: Option<i64>,
    bars: (i64, i64),
    /// How large the page was in the last picture.
    have: (i64, i64),
    /// When pictures were asked for, and whether none has come since. Pages that change their process lose them.
    asked: Instant,
    waits: bool,
    /// The wrong size that was seen before. Only the same one twice in a row counts.
    sure: Option<(i64, i64)>,
    over: bool,
}

pub struct Web {
    pub gen: u64,
    child: Arc<Mutex<Child>>,
    line: Line,
    /// The page inside of the browser, once it is known.
    page: Arc<Mutex<Option<String>>>,
    last: Arc<Mutex<Option<Picture>>>,
    n: Arc<AtomicU64>,
    pub url: String,
    pub quiet: bool,
    fit: Arc<Mutex<Fit>>,
    /// Which buttons are held down.
    down: bool,
}

/// The browsers that can do it, by the names of their programs.
fn browser() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let names = ["Google Chrome", "Brave Browser", "Microsoft Edge", "Chromium", "Vivaldi"];
        return [PathBuf::from("/Applications"), os::home().join("Applications")].iter().find_map(|d| names.iter().map(|n| d.join(format!("{n}.app/Contents/MacOS/{n}"))).find(|p| p.is_file()));
    }
    if cfg!(windows) {
        let ends = ["Google\\Chrome\\Application\\chrome.exe", "BraveSoftware\\Brave-Browser\\Application\\brave.exe", "Microsoft\\Edge\\Application\\msedge.exe", "Chromium\\Application\\chrome.exe", "Vivaldi\\Application\\vivaldi.exe"];
        let dirs: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
        return ends.iter().find_map(|e| dirs.iter().map(|d| d.join(e)).find(|p| p.is_file()));
    }
    ["google-chrome", "google-chrome-stable", "brave-browser", "brave-browser-stable", "brave", "microsoft-edge", "microsoft-edge-stable", "chromium", "chromium-browser", "vivaldi", "vivaldi-stable"].iter().find_map(|n| os::find(n))
}
pub fn there() -> bool {
    browser().is_some()
}
/// Signed in there once, the user stays signed in.
fn profile() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join(format!("scode-break-{}", std::process::id()));
    }
    os::folder(Kind::Data).join("break")
}
fn command(program: &PathBuf) -> Command {
    let mut c = os::command(program);
    c.arg(format!("--user-data-dir={}", profile().display())).args(["--no-first-run", "--no-default-browser-check"]);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c
}

/// Starts the program with one end of each pipe: it reads its orders from `orders` and writes into `says`.
#[cfg(unix)]
fn spawn(mut c: Command, orders: PipeReader, says: PipeWriter) -> std::io::Result<Child> {
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    c.arg("--remote-debugging-pipe");
    let (r, w) = (orders.as_raw_fd(), says.as_raw_fd());
    unsafe {
        c.pre_exec(move || {
            // It expects them as 3 and 4. They may have just these numbers already, so they move out of the way first.
            let (r, w) = (libc::fcntl(r, libc::F_DUPFD, 10), libc::fcntl(w, libc::F_DUPFD, 10));
            if r < 0 || w < 0 || libc::dup2(r, 3) < 0 || libc::dup2(w, 4) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            libc::close(r);
            libc::close(w);
            Ok(())
        });
    }
    c.spawn()
}
#[cfg(windows)]
fn spawn(mut c: Command, orders: PipeReader, says: PipeWriter) -> std::io::Result<Child> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    let (r, w) = (orders.as_raw_handle(), says.as_raw_handle());
    for h in [r, w] {
        unsafe { SetHandleInformation(h as _, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    }
    c.arg("--remote-debugging-pipe").arg(format!("--remote-debugging-io-pipes={},{}", r as usize, w as usize));
    c.spawn()
}

fn order(line: &Line, n: &AtomicU64, page: Option<&str>, method: &str, params: Value) -> u64 {
    let id = n.fetch_add(1, Relaxed);
    let mut v = json!({"id": id, "method": method, "params": params});
    if let Some(p) = page {
        v["sessionId"] = p.into();
    }
    let mut b = v.to_string().into_bytes();
    b.push(0);
    let _ = line.lock().unwrap().write_all(&b);
    id
}

impl Web {
    /// `scale` is the one of the screen. It cannot change later on.
    pub fn open(url: &str, size: Size, scale: f32, quiet: bool, gen: u64, send: Send) -> Result<Self, String> {
        Self::start(url, size, scale, quiet, gen, send, &[])
    }

    fn start(url: &str, size: Size, scale: f32, quiet: bool, gen: u64, send: Send, more: &[&str]) -> Result<Self, String> {
        let says = |e: std::io::Error| e.to_string();
        let program = browser().ok_or("no browser")?;
        std::fs::create_dir_all(profile()).map_err(says)?;
        os::only_mine(&profile()).map_err(says)?;
        let (theirs, ours) = std::io::pipe().map_err(says)?;
        let (from, to) = std::io::pipe().map_err(says)?;
        let mut c = command(&program);
        c.args(["--headless=new", "--autoplay-policy=no-user-gesture-required", "--disable-features=Translate", "--hide-crash-restore-bubble"]).args(more);
        // As an app it has no bars of its own: the window is the page.
        c.arg("--app=data:text/html,").arg(format!("--window-size={},{}", size.0, size.1)).arg(format!("--force-device-scale-factor={scale}"));
        let child = Arc::new(Mutex::new(spawn(c, theirs, to).map_err(says)?));
        let w = Self { gen, child, line: Arc::new(Mutex::new(ours)), page: Arc::default(), last: Arc::default(), n: Arc::new(AtomicU64::new(1)), url: url.into(), quiet, fit: Arc::new(Mutex::new(Fit { size, window: None, bars: (0, 0), have: (0, 0), asked: Instant::now(), waits: false, sure: None, over: false })), down: false };
        Self::keep(w.line.clone(), w.n.clone(), w.page.clone(), w.fit.clone());
        let (line, n, page, last, fit) = (w.line.clone(), w.n.clone(), w.page.clone(), w.last.clone(), w.fit.clone());
        let (url, script) = (w.url.clone(), SCRIPT.replace("QUIET", if quiet { "true" } else { "false" }));
        std::thread::spawn(move || {
            order(&line, &n, None, "Target.setDiscoverTargets", json!({"discover": true}));
            let mut from = BufReader::with_capacity(1 << 20, from);
            let mut b = vec![];
            let (mut target, mut asked) = (String::new(), 0);
            loop {
                b.clear();
                if !matches!(from.read_until(0, &mut b), Ok(1..)) {
                    break;
                }
                b.pop();
                if cfg!(test) {
                    // Shown only when the test fails.
                    eprintln!("{}", String::from_utf8_lossy(&b[..b.len().min(300)]));
                }
                let Ok(mut v) = serde_json::from_slice::<Value>(&b) else { continue };
                if let (Some(id), Some(page)) = (v["result"]["windowId"].as_i64(), &*page.lock().unwrap()) {
                    let mut f = fit.lock().unwrap();
                    f.window = Some(id);
                    Self::shape(&line, &n, page, &mut f);
                }
                if v["id"] == asked && !v["error"].is_null() {
                    // The page can be there before its window is.
                    std::thread::sleep(Duration::from_millis(100));
                    asked = order(&line, &n, None, "Browser.getWindowForTarget", json!({"targetId": target}));
                }
                let p = v["params"].take();
                match v["method"].as_str() {
                    // The first page is the one that is shown.
                    Some("Target.targetCreated") if target.is_empty() && p["targetInfo"]["type"] == "page" => {
                        target = p["targetInfo"]["targetId"].as_str().unwrap_or("").into();
                        order(&line, &n, None, "Target.attachToTarget", json!({"targetId": target, "flatten": true}));
                    }
                    Some("Target.attachedToTarget") if page.lock().unwrap().is_none() => {
                        let id = p["sessionId"].as_str().unwrap_or("").to_string();
                        let tell = |m: &str, p: Value| order(&line, &n, Some(&id), m, p);
                        tell("Page.enable", json!({}));
                        tell("Page.addScriptToEvaluateOnNewDocument", json!({"source": script}));
                        tell("Emulation.setFocusEmulationEnabled", json!({"enabled": true}));
                        // Not a white page in a black window.
                        tell("Emulation.setEmulatedMedia", json!({"features": [{"name": "prefers-color-scheme", "value": "dark"}]}));
                        tell("Page.navigate", json!({"url": url}));
                        *page.lock().unwrap() = Some(id);
                        asked = order(&line, &n, None, "Browser.getWindowForTarget", json!({"targetId": target}));
                    }
                    // A page in a process of its own shows nothing until something moves in it, unless it is asked.
                    Some("Page.loadEventFired") => {
                        if let Some(id) = &*page.lock().unwrap() {
                            Self::shape(&line, &n, id, &mut fit.lock().unwrap());
                        }
                    }
                    // The page itself, not a frame inside of it.
                    Some("Page.frameNavigated") if p["frame"]["parentId"].is_null() => send(Msg::Break(gen, News::At(p["frame"]["url"].as_str().unwrap_or("").into()))),
                    Some("Page.navigatedWithinDocument") if p["frameId"] == target.as_str() => send(Msg::Break(gen, News::At(p["url"].as_str().unwrap_or("").into()))),
                    Some("Page.screencastFrame") => {
                        if let Some(id) = &*page.lock().unwrap() {
                            order(&line, &n, Some(id), "Page.screencastFrameAck", json!({"sessionId": p["sessionId"]}));
                            let m = |k: &str| p["metadata"][k].as_f64().unwrap_or(0.0).round() as i64;
                            let mut f = fit.lock().unwrap();
                            (f.have, f.waits) = ((m("deviceWidth"), m("deviceHeight")), false);
                        }
                        let Some(i) = p["data"].as_str().and_then(|d| base64::engine::general_purpose::STANDARD.decode(d).ok()).and_then(|d| image::load_from_memory(&d).ok()) else { continue };
                        let i = i.into_rgba8();
                        let new = Picture { w: i.width(), h: i.height(), rgba: i.into_raw() };
                        // Whoever has not fetched the one before gets only this one.
                        if last.lock().unwrap().replace(new).is_none() {
                            send(Msg::Break(gen, News::Picture));
                        }
                    }
                    _ => {}
                }
            }
            fit.lock().unwrap().over = true;
            send(Msg::Break(gen, News::Over));
        });
        Ok(w)
    }

    /// Gives the page its size and asks for pictures of it.
    fn shape(line: &Line, n: &AtomicU64, page: &str, fit: &mut Fit) {
        let ((w, h, scale), Some(window)) = (fit.size, fit.window) else { return };
        let px = |v: u32| (v as f32 * scale).round() as u32;
        order(line, n, None, "Browser.setWindowBounds", json!({"windowId": window, "bounds": {"width": w as i64 + fit.bars.0, "height": h as i64 + fit.bars.1}}));
        // Starting again also brings a new picture where nothing moves.
        order(line, n, Some(page), "Page.stopScreencast", json!({}));
        order(line, n, Some(page), "Page.startScreencast", json!({"format": "jpeg", "quality": 85, "maxWidth": px(w), "maxHeight": px(h), "everyNthFrame": 1}));
        (fit.asked, fit.waits) = (Instant::now(), true);
    }
    /// Looks after the pictures: asks again where none comes, and makes room for the bars of the browser.
    fn keep(line: Line, n: Arc<AtomicU64>, page: Arc<Mutex<Option<String>>>, fit: Arc<Mutex<Fit>>) {
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(100));
            let page = page.lock().unwrap().clone();
            let mut f = fit.lock().unwrap();
            if f.over {
                return;
            }
            let (Some(page), false) = (page, f.window.is_none()) else { continue };
            let since = f.asked.elapsed().as_millis();
            let less = (f.size.0 as i64 - f.have.0, f.size.1 as i64 - f.have.1);
            let bars = (f.bars.0 + less.0, f.bars.1 + less.1);
            if f.waits {
                if since > 700 {
                    Self::shape(&line, &n, &page, &mut f);
                }
            } else if less.0.abs() <= 1 && less.1.abs() <= 1 {
                // At a scale like 1.5 not every size can be had. One point is as close as it gets.
                f.sure = None;
            } else if since > 250 {
                if f.sure != Some(f.have) {
                    f.sure = Some(f.have);
                } else if [bars.0, bars.1].iter().all(|b| (0..=400).contains(b)) {
                    (f.bars, f.sure) = (bars, None);
                } else {
                    continue;
                }
                Self::shape(&line, &n, &page, &mut f);
            }
        });
    }
    fn tell(&self, method: &str, params: Value) {
        if let Some(p) = &*self.page.lock().unwrap() {
            order(&self.line, &self.n, Some(p), method, params);
        }
    }

    pub fn picture(&self) -> Option<Picture> {
        self.last.lock().unwrap().take()
    }
    pub fn resize(&mut self, size: Size) {
        // In the same order as everywhere, so that nobody waits for each other.
        let page = self.page.lock().unwrap();
        let mut f = self.fit.lock().unwrap();
        if f.size == size || size.0 < 50 || size.1 < 50 {
            return;
        }
        f.size = size;
        f.sure = None;
        if let Some(p) = &*page {
            Self::shape(&self.line, &self.n, p, &mut f);
        }
    }
    pub fn size(&self) -> Size {
        self.fit.lock().unwrap().size
    }
    pub fn go(&mut self, url: &str) {
        self.url = url.into();
        self.tell("Page.navigate", json!({"url": url}));
    }
    pub fn back(&self) {
        self.run("history.back()");
    }
    fn run(&self, script: &str) {
        self.tell("Runtime.evaluate", json!({"expression": script, "userGesture": true}));
    }
    pub fn hush(&mut self, quiet: bool) {
        self.quiet = quiet;
        // Pages that come later get it from their first moment on.
        self.tell("Page.addScriptToEvaluateOnNewDocument", json!({"source": format!("window.__break?.set({quiet})")}));
        self.run(&format!("window.__break?.set({quiet})"));
    }

    /// The mouse, in points from the corner of the page.
    pub fn mouse(&mut self, what: Mouse, x: f32, y: f32) {
        let (kind, button, count) = match what {
            Mouse::Move => ("mouseMoved", if self.down { "left" } else { "none" }, 0),
            Mouse::Down(n) => ("mousePressed", "left", n),
            Mouse::Up(n) => ("mouseReleased", "left", n),
        };
        self.down = match what {
            Mouse::Move => self.down,
            Mouse::Down(_) => true,
            Mouse::Up(_) => false,
        };
        self.tell("Input.dispatchMouseEvent", json!({"type": kind, "x": x, "y": y, "button": button, "buttons": self.down as u8, "clickCount": count}));
    }
    pub fn scroll(&self, x: f32, y: f32, dx: f32, dy: f32) {
        self.tell("Input.dispatchMouseEvent", json!({"type": "mouseWheel", "x": x, "y": y, "deltaX": dx, "deltaY": dy}));
    }
    pub fn text(&self, t: &str) {
        self.tell("Input.insertText", json!({"text": t}));
    }
    /// A key by its name on the web, its old number, and what it writes. `held` are Alt, Ctrl, Meta and Shift as bits.
    pub fn key(&self, name: &str, code: u32, text: Option<&str>, held: u8) {
        let mut v = json!({"type": if text.is_some() { "keyDown" } else { "rawKeyDown" }, "key": name, "windowsVirtualKeyCode": code, "modifiers": held});
        if let Some(t) = text {
            v["text"] = t.into();
        }
        self.tell("Input.dispatchKeyEvent", v);
        self.tell("Input.dispatchKeyEvent", json!({"type": "keyUp", "key": name, "windowsVirtualKeyCode": code, "modifiers": held}));
    }

    /// Opens the same page in a window of the browser, where one can sign in. This one has to end for that, because only
    /// one at a time may use the profile.
    pub fn sign_in(&mut self, send: Send) {
        let (gen, url, child, line, n) = (self.gen, self.url.clone(), self.child.clone(), self.line.clone(), self.n.clone());
        // What ends now is meant to.
        *self.page.lock().unwrap() = None;
        std::thread::spawn(move || {
            end(&child, &line, &n);
            if let Some(p) = browser() {
                let _ = command(&p).arg("--new-window").arg(url).status();
            }
            send(Msg::Break(gen, News::SignedIn));
        });
    }
}

pub enum Mouse {
    Move,
    /// How often it was clicked in a row.
    Down(u8),
    Up(u8),
}

/// Lets it write down what it has to, and then makes sure.
fn end(child: &Mutex<Child>, line: &Line, n: &AtomicU64) {
    order(line, n, None, "Browser.close", json!({}));
    let from = Instant::now();
    let mut c = child.lock().unwrap();
    while from.elapsed() < Duration::from_secs(3) {
        if !matches!(c.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = c.kill();
    let _ = c.wait();
}
impl Drop for Web {
    fn drop(&mut self) {
        let (child, line, n) = (self.child.clone(), self.line.clone(), self.n.clone());
        std::thread::spawn(move || end(&child, &line, &n));
    }
}

/// The name, the number and the text of a key, as the web knows them.
pub fn named(key: &winit::keyboard::Key) -> Option<(String, u32, Option<String>)> {
    use winit::keyboard::{Key, NamedKey::*};
    let k = |n: &str, c: u32, t: Option<&str>| Some((n.to_string(), c, t.map(String::from)));
    match key {
        Key::Named(n) => match n {
            Enter => k("Enter", 13, Some("\r")),
            Tab => k("Tab", 9, None),
            Space => k(" ", 32, Some(" ")),
            Backspace => k("Backspace", 8, None),
            Delete => k("Delete", 46, None),
            Escape => k("Escape", 27, None),
            ArrowLeft => k("ArrowLeft", 37, None),
            ArrowUp => k("ArrowUp", 38, None),
            ArrowRight => k("ArrowRight", 39, None),
            ArrowDown => k("ArrowDown", 40, None),
            PageUp => k("PageUp", 33, None),
            PageDown => k("PageDown", 34, None),
            End => k("End", 35, None),
            Home => k("Home", 36, None),
            _ => None,
        },
        Key::Character(c) => {
            let up = c.chars().next()?.to_ascii_uppercase();
            k(c, if up.is_ascii_alphanumeric() { up as u32 } else { 0 }, Some(c))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn keys_of_the_web() {
        use winit::keyboard::{Key, NamedKey};
        assert_eq!(named(&Key::Named(NamedKey::ArrowDown)), Some(("ArrowDown".into(), 40, None)));
        assert_eq!(named(&Key::Character("m".into())), Some(("m".into(), 77, Some("m".into()))));
        assert_eq!(named(&Key::Named(NamedKey::F5)), None);
    }

    /// Needs an installed browser, and says so where there is none.
    #[test]
    fn a_page_shows_up_and_hears_the_mouse() {
        if !there() {
            return eprintln!("No browser here, nothing was tried.");
        }
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let send: Send = Arc::new(move |m| drop(tx.lock().unwrap().send(m)));
        std::fs::create_dir_all(profile()).unwrap();
        let file = profile().join("page.html");
        std::fs::write(&file, "<body style='margin:0;background:rgb(255,0,0)' onclick=\"document.body.style.background='rgb(0,0,255)';location.hash='two'\">").unwrap();
        let url = &format!("file://{}{}", if cfg!(windows) { "/" } else { "" }, file.display());
        let mut w = Web::start(url, (600, 700, 1.5), 1.5, true, 1, send, &["--mute-audio"]).unwrap();
        let from = Instant::now();
        let (mut step, mut at) = (0, String::new());
        // One point of the page, at the scale of 1.5.
        let near = |p: &Picture, w: u32, h: u32| p.w.abs_diff(w) <= 3 && p.h.abs_diff(h) <= 3;
        while !(step == 3 && at.ends_with("#two")) {
            assert!(from.elapsed() < Duration::from_secs(60), "step {step}, at {at}");
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(Msg::Break(1, News::Picture)) => {
                    let p = w.picture().unwrap();
                    let c = &p.rgba[(p.h / 2 * p.w + p.w / 2) as usize * 4..][..3];
                    let (red, blue) = (c[0] > 200 && c[2] < 60, c[2] > 200 && c[0] < 60);
                    match step {
                        0 if red && near(&p, 900, 1050) => {
                            step = 1;
                            w.mouse(Mouse::Down(1), 50.0, 50.0);
                            w.mouse(Mouse::Up(1), 50.0, 50.0);
                        }
                        1 if blue => {
                            step = 2;
                            w.resize((500, 400, 1.5));
                        }
                        2 if blue && near(&p, 750, 600) => step = 3,
                        _ => {}
                    }
                }
                Ok(Msg::Break(1, News::At(u))) => at = u,
                Ok(Msg::Break(1, News::Over)) => panic!("the browser ended"),
                _ => {}
            }
        }
        let child = w.child.clone();
        drop(w);
        let from = Instant::now();
        while matches!(child.lock().unwrap().try_wait(), Ok(None)) {
            assert!(from.elapsed() < Duration::from_secs(10), "the browser goes on");
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(profile());
    }
}
