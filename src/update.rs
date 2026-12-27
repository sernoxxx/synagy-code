//! New versions: finds one on this computer or on GitHub, builds it, and changes into it in place.
//! The agents live in the herdr server, so they do not notice.

use crate::config;
use crate::herdr::{Msg, Send};
use crate::limits;
use std::io::{BufRead, BufReader, Read};
use std::os::fd::RawFd;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const REPO: &str = "sernoxxx/synagy-code";
/// The connection of the window that stays on the screen until the new version has drawn its own.
const HOLD: &str = "SCODE_HOLD";
/// How that window stood there.
const STOOD: &str = "SCODE_STOOD";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum News {
    /// A new version is installed already.
    Here,
    /// GitHub has a new version.
    There,
}

/// The file of this program. The first call has to come before a new version takes its place.
pub fn program() -> &'static Path {
    static P: OnceLock<PathBuf> = OnceLock::new();
    P.get_or_init(|| std::env::current_exe().unwrap_or_else(|_| "scode".into()))
}
/// The folder it was installed to, if it was installed at all.
fn prefix() -> Option<&'static Path> {
    program().parent().filter(|d| d.file_name().is_some_and(|n| n == "bin")).and_then(Path::parent)
}

/// The version in the text of a Cargo.toml, as numbers.
fn version(toml: &str) -> Option<Vec<u32>> {
    let v = toml.lines().find_map(|l| l.strip_prefix("version = \""))?;
    v.split('"').next()?.split('.').map(|n| n.parse().ok()).collect()
}
fn newer() -> Option<bool> {
    let mut c = limits::program("curl");
    c.args(["-fsSL", "--connect-timeout", "10", "-m", "20"]).arg(format!("https://raw.githubusercontent.com/{REPO}/main/Cargo.toml"));
    Some(version(&limits::run(c, "", 25).ok()?)? > version(include_str!("../Cargo.toml"))?)
}

/// Whether the installed file is another program than the running one.
fn differs() -> bool {
    let read = |p: &Path| std::fs::read(p).ok();
    match (read(program()), read(Path::new("/proc/self/exe"))) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    }
}

pub fn watch(send: Send) {
    std::thread::spawn(move || {
        let (mut seen, mut before, mut said) = (None, None, None);
        let (mut here, mut there) = (false, false);
        let mut asked: Option<Instant> = None;
        loop {
            let now = std::fs::metadata(program()).ok().map(|m| (m.ino(), m.len(), m.mtime(), m.mtime_nsec()));
            // Not while it is still being written.
            if now.is_some() && now == before && now != seen {
                seen = now;
                here = differs();
            }
            before = now;
            if !here && prefix().is_some() && asked.is_none_or(|a| a.elapsed() > Duration::from_secs(1800)) {
                asked = Some(Instant::now());
                there = newer().unwrap_or(there);
            }
            let news = if here { Some(News::Here) } else { there.then_some(News::There) };
            if news != said {
                said = news;
                send(Msg::News(news));
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Gets the installed version ready: from GitHub first, if that is where the new one is.
pub fn prepare(news: News, send: Send) {
    std::thread::spawn(move || {
        let r = match news {
            News::Here => Ok(()),
            News::There => build(&|p| send(Msg::Building(p))),
        };
        let r = r.and_then(|_| works());
        if r.is_err() && news == News::There && works().is_err() {
            // Nobody shall end up with a program that does not start, so the running one goes back to its place.
            let new = program().with_extension("new");
            let _ = std::fs::copy("/proc/self/exe", &new).and_then(|_| std::fs::rename(&new, program()));
        }
        send(Msg::Built(r));
    });
}

fn works() -> Result<(), String> {
    let mut c = Command::new(program());
    c.arg("--version");
    match limits::run(c, "", 10) {
        Ok(t) if t.starts_with("Synagy Code") => Ok(()),
        // It says nothing by itself.
        _ => Err(String::new()),
    }
}

fn build(tell: &dyn Fn(u8)) -> Result<(), String> {
    let to = prefix().ok_or("Not installed")?;
    let root = config::cache();
    // What is left of an update that was cut off.
    for d in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        if d.file_name().to_str().and_then(|n| n.strip_prefix("update-")).is_some_and(|pid| !Path::new("/proc").join(pid).exists()) {
            let _ = std::fs::remove_dir_all(d.path());
        }
    }
    let dir = root.join(format!("update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let r = load(&dir).and_then(|_| install(&dir, to, tell));
    let _ = std::fs::remove_dir_all(&dir);
    r
}

fn load(dir: &Path) -> Result<(), String> {
    let step = |name: &str, args: &[&str]| -> Result<(), String> {
        let o = limits::program(name).current_dir(dir).args(args).stdin(Stdio::null()).output().map_err(|_| format!("{name} is missing"))?;
        if o.status.success() { Ok(()) } else { Err(last(&String::from_utf8_lossy(&o.stderr))) }
    };
    step("curl", &["-fsSL", "--connect-timeout", "20", "-m", "300", "-o", "source.tar.gz", &format!("https://github.com/{REPO}/archive/refs/heads/main.tar.gz")])?;
    step("tar", &["xzf", "source.tar.gz", "--strip-components=1"])
}

fn install(dir: &Path, to: &Path, tell: &dyn Fn(u8)) -> Result<(), String> {
    // Gently, the agents need the processor too.
    let mut c = Command::new("sh").args(["-c", "exec nice sh install.sh 2>&1"]).current_dir(dir).env("PREFIX", to).env_remove("CARGO_TARGET_DIR").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    let (mut n, mut text) = (0, String::new());
    if let Some(o) = c.stdout.take() {
        for l in BufReader::new(o).lines().map_while(Result::ok) {
            if let Some(what) = l.trim_start().strip_prefix("Compiling ") {
                n += 1;
                tell(part(n, what));
            }
            text = format!("{text}{l}\n");
        }
    }
    if c.wait().is_ok_and(|s| s.success()) { Ok(()) } else { Err(text.lines().find(|l| l.starts_with("error")).map_or_else(|| last(&text), last)) }
}
/// How far a build is when it has begun with its nth package of about 150. Our own is the last one and takes the longest.
fn part(n: usize, what: &str) -> u8 {
    if what.starts_with("synagy-code ") { LAST } else { (n * 40 / 150).min(40) as u8 }
}
pub const LAST: u8 = 60;

fn last(t: &str) -> String {
    t.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().chars().take(160).collect()
}

// ── The change itself ──

/// Open sockets of this process.
pub fn sockets() -> Vec<RawFd> {
    let l = std::fs::read_dir("/proc/self/fd").into_iter().flatten().flatten();
    l.filter(|e| std::fs::read_link(e.path()).is_ok_and(|p| p.to_string_lossy().starts_with("socket:"))).filter_map(|e| e.file_name().to_str()?.parse().ok()).collect()
}
fn inherit(fd: RawFd, on: bool) {
    unsafe { libc::fcntl(fd, libc::F_SETFD, if on { 0 } else { libc::FD_CLOEXEC }) };
}

/// How the window stands on the screen.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Stood {
    pub full: bool,
    pub max: bool,
    pub size: (u32, u32),
    pub at: Option<(i32, i32)>,
    /// Its width in the units of the desktop.
    pub width: f32,
}
impl Stood {
    /// niri gives every new window its standard width, so it has to be told the one from before.
    pub fn widen(&self) {
        if self.full || self.max || std::env::var_os("NIRI_SOCKET").is_none() {
            return;
        }
        let (width, me) = (self.width.round(), std::process::id());
        let niri = |args: &[&str]| {
            let mut c = limits::program("niri");
            c.arg("msg").args(args);
            limits::run(c, "", 3).unwrap_or_default()
        };
        std::thread::spawn(move || {
            for _ in 0..12 {
                let l: Vec<serde_json::Value> = serde_json::from_str(&niri(&["-j", "windows"])).unwrap_or_default();
                // The window of the version before belongs to the same process. The newest one is ours.
                let mine = l.iter().filter(|w| w["pid"] == me).max_by_key(|w| w["id"].as_u64());
                if let Some(w) = mine {
                    if w["is_floating"] == true || w["layout"]["window_size"][0].as_f64().is_some_and(|x| (x as f32 - width).abs() < 2.0) {
                        return;
                    }
                    niri(&["action", "set-window-width", "--id", &w["id"].to_string(), &width.to_string()]);
                }
                std::thread::sleep(Duration::from_millis(80));
            }
        });
    }
}

/// Becomes the installed version: the same process with the same options. The old window stays until `Hold` is dropped there.
pub fn change(window: &[RawFd], stood: &Stood) {
    for fd in window {
        inherit(*fd, true);
    }
    std::env::set_var(HOLD, window.iter().map(RawFd::to_string).collect::<Vec<_>>().join(" "));
    std::env::set_var(STOOD, serde_json::to_string(stood).unwrap_or_default());
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let e = Command::new(program()).args(&args).exec();
    eprintln!("scode: the new version did not start: {e}");
    // So the old one starts again. Its file is gone, but it is still there as long as it runs.
    let _ = Command::new("/proc/self/exe").args(&args).exec();
}

/// The window of the version before.
pub struct Hold(Vec<RawFd>);
impl Drop for Hold {
    fn drop(&mut self) {
        for fd in &self.0 {
            unsafe { libc::close(*fd) };
        }
    }
}

/// Takes over from the version before. Has to be the first thing a program does.
pub fn arrive() -> Option<(Hold, Stood)> {
    let fds: Vec<RawFd> = std::env::var(HOLD).ok()?.split(' ').filter_map(|f| f.parse().ok()).collect();
    let stood = std::env::var(STOOD).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    std::env::remove_var(HOLD);
    std::env::remove_var(STOOD);
    for fd in &fds {
        inherit(*fd, false);
    }
    // Programs that the version before had started are still ours, and somebody has to collect them.
    let mut l = String::new();
    let _ = std::fs::File::open(format!("/proc/self/task/{}/children", std::process::id())).and_then(|mut f| f.read_to_string(&mut l));
    let l: Vec<i32> = l.split_whitespace().filter_map(|p| p.parse().ok()).collect();
    if !l.is_empty() {
        std::thread::spawn(move || {
            for p in l {
                unsafe { libc::waitpid(p, std::ptr::null_mut(), 0) };
            }
        });
    }
    Some((Hold(fds), stood))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_numbers() {
        let v = |s: &str| version(&format!("[package]\nname = \"x\"\nversion = \"{s}\"\n"));
        assert!(v("0.10.0") > v("0.9.3"));
        assert!(v("1.0.0") > v("0.99.0"));
        assert_eq!(v("0.1.0"), Some(vec![0, 1, 0]));
        assert_eq!(v("soon"), None);
        assert_eq!(version("404: Not Found"), None);
        assert!(version(include_str!("../Cargo.toml")).is_some());
    }
}
