//! New versions: finds one on this computer or on GitHub, gets it from there, and changes into it in place.
//! The agents live in the server, a process of its own, so they do not notice.

use crate::host::{Msg, Send};
use crate::{config, limits, os};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub use hand::{arrive, change, wires, Hold, Wire};

const REPO: &str = "sernoxxx/synagy-code";
/// What every version has brought.
pub const PAGE: &str = "https://github.com/sernoxxx/synagy-code/releases";
/// The connection of the window that stays on the screen until the new version has drawn its own.
#[cfg(target_os = "linux")]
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
    P.get_or_init(|| {
        let p = std::env::current_exe().unwrap_or_else(|_| "scode".into());
        // On a Mac the command is only a link into the app.
        if cfg!(target_os = "macos") { p.canonicalize().unwrap_or(p) } else { p }
    })
}
/// The folder it was installed to, if it was installed at all. On a Mac that is the app.
fn prefix() -> Option<&'static Path> {
    if cfg!(target_os = "macos") {
        return program().ancestors().nth(3).filter(|a| a.extension().is_some_and(|e| e == "app"));
    }
    program().parent().filter(|d| d.file_name().is_some_and(|n| n == "bin")).and_then(Path::parent)
}

/// The finished program for this computer, as it is named on GitHub.
const PACKAGE: Option<&str> = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("synagy-code-linux-x86_64.tar.gz")
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some("synagy-code-linux-aarch64.tar.gz")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("synagy-code-macos-aarch64.tar.gz")
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    Some("synagy-code-macos-x86_64.tar.gz")
} else if cfg!(windows) {
    Some("synagy-code-windows-x86_64.zip")
} else {
    None
};
const SCODE: &str = if cfg!(windows) { "scode.exe" } else { "scode" };
const SYC: &str = if cfg!(windows) { "syc.exe" } else { "syc" };
const TALK: &str = if cfg!(windows) { "synagy-talk.exe" } else { "synagy-talk" };

/// Those who make Synagy Code get every change from a private repository right away, and not only what was published.
fn other_repo() -> Option<String> {
    chosen().and_then(|(r, on)| on.then_some(r))
}
/// That repository, and whether the versions come from there now. It is kept while they do not.
fn chosen() -> Option<(String, bool)> {
    source(&std::fs::read_to_string(repo_file()).ok()?).filter(|(r, _)| ours(r))
}
fn source(file: &str) -> Option<(String, bool)> {
    let mut l = file.lines().map(str::trim);
    Some((l.next()?.into(), l.next() != Some(PUBLIC)))
}
const PUBLIC: &str = "public";
/// There is only this one, so nobody else has a choice here. Its name does not have to stand in a public file.
fn ours(repo: &str) -> bool {
    sum(&repo.to_ascii_lowercase()) == 0x87e2_bf29_38a8_a9f7
}
/// FNV-1a.
fn sum(t: &str) -> u64 {
    t.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
/// Whether the versions come from there. Nothing for everyone else, who has no choice.
pub fn internal() -> Option<bool> {
    chosen().map(|(_, on)| on)
}
fn set_internal(on: bool) {
    if let Some((r, _)) = chosen() {
        config::write(&repo_file(), &if on { r } else { format!("{r}\n{PUBLIC}") });
    }
}
fn repo_file() -> PathBuf {
    config::state().join("updates")
}
/// What loads a file of the newest version to a place, "-" for the output. From another repository gh does it, since it is
/// signed in.
fn load_file(file: &str, to: &str, secs: u32) -> std::process::Command {
    if let Some(r) = other_repo() {
        let mut c = limits::program("gh");
        c.args(["release", "download", "internal-build", "--clobber", "-R", &r, "-p", file, "-O", to]);
        return c;
    }
    let mut c = curl(secs);
    c.args(["-o", to]).arg(format!("https://github.com/{REPO}/releases/latest/download/{file}"));
    c
}
fn curl(secs: u32) -> std::process::Command {
    let mut c = limits::program("curl");
    c.args(["-fsSL", "--connect-timeout", "10", "-m", &secs.to_string()]);
    c
}

/// What is built on GitHub is told its version there.
pub const MINE: &str = match option_env!("SCODE_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// "0.4.0" as numbers. An internal version has a fourth one that counts the builds.
fn version(t: &str) -> Option<Vec<u32>> {
    let v: Vec<u32> = t.trim().split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    matches!(v.len(), 3 | 4).then_some(v)
}
/// The version on GitHub, if it says one.
fn newest() -> Option<String> {
    let file = if other_repo().is_some() { format!("{}.version", PACKAGE?) } else { "version.txt".into() };
    limits::run(load_file(&file, "-", 20), "", 25).ok().map(|t| t.trim().to_string()).filter(|t| version(t).is_some())
}
fn newer(t: &str) -> bool {
    other(t, MINE, other_repo().is_some())
}
/// Whether this version shall take the place of the one that runs. From and to the internal ones, any other one does.
fn other(t: &str, mine: &str, elsewhere: bool) -> bool {
    let (t, mine) = (version(t), version(mine));
    if elsewhere || mine.as_ref().is_some_and(|m| m.len() == 4) { t != mine } else { t > mine }
}

pub fn watch(send: Send) {
    std::thread::spawn(move || {
        tidy();
        let mine = own();
        let (mut seen, mut before, mut said) = (None, None, None);
        let (mut here, mut there) = (false, false);
        let mut asked: Option<Instant> = None;
        let mut from = other_repo();
        loop {
            let place = other_repo();
            if place != from {
                (from, asked) = (place, None);
            }
            let now = std::fs::metadata(program()).ok().map(|m| (m.len(), m.modified().ok()));
            // Not while it is still being written.
            if now.is_some() && now == before && now != seen {
                seen = now;
                // Whether the installed file is another program than the running one.
                here = matches!((std::fs::read(program()), &mine), (Ok(a), Some(b)) if a != *b);
            }
            before = now;
            if !here && prefix().is_some() && asked.is_none_or(|a| a.elapsed() > Duration::from_secs(if other_repo().is_some() { 300 } else { 1800 })) {
                asked = Some(Instant::now());
                there = newest().map_or(there, |t| newer(&t));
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
            News::Here => works(),
            News::There => fetch(&|p| send(Msg::Building(p))),
        };
        send(Msg::Built(r));
    });
}
/// Changes between the versions of the other repository and the published ones, and gets the newest from there. It is
/// loaded in any case: the program on the disk may be another one already than the one that runs.
pub fn switch(on: bool, send: Send) {
    std::thread::spawn(move || {
        let before = internal();
        set_internal(on);
        let r = newest().ok_or_else(silent).and_then(|_| fetch(&|p| send(Msg::Building(p))));
        if let (Err(_), Some(b)) = (&r, before) {
            set_internal(b);
        }
        send(Msg::Built(r));
    });
}
fn silent() -> String {
    match other_repo() {
        Some(r) => format!("gh is not signed in, or may not read {r}"),
        None => "GitHub does not say which version is the newest".into(),
    }
}
/// Gets the new version from GitHub and puts it in its place.
fn fetch(tell: &dyn Fn(u8)) -> Result<(), String> {
    let r = build(tell).and_then(|_| works());
    if r.is_err() && works().is_err() {
        // Nobody shall end up with a program that does not start, so the running one goes back to its place.
        if let Some(b) = own() {
            let new = program().with_extension("new");
            let _ = std::fs::write(&new, b).and_then(|_| fits(&new)).and_then(|_| put(&new, program()));
        }
    }
    r
}

/// `scode update`: the same without a window. For those who make it, "from owner/name" and "stable" first change where the
/// versions come from. Returns what the command ends with.
pub fn command(args: &[String]) -> i32 {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let place = match args[..] {
        [] => None,
        ["stable"] => Some(None),
        ["from", r] if ours(r) => Some(Some(r)),
        _ => {
            eprintln!("scode: update stands alone, there is nothing to add to it.");
            return 2;
        }
    };
    tidy();
    // Read now, as long as its file is still the running program.
    own();
    let r = if prefix().is_none() {
        Err(format!("{} was not installed, so there is nothing to update", program().display()))
    } else {
        let before = std::fs::read_to_string(repo_file()).unwrap_or_default();
        match place {
            Some(Some(r)) => config::write(&repo_file(), r),
            Some(None) => set_internal(false),
            None => {}
        }
        let silent = || silent() + if other_repo().is_some() { ". scode update stable goes back to the published versions" } else { "" };
        let new = newest().ok_or_else(silent);
        // Whoever may not read there gets no choice either.
        if new.is_err() && place.is_some() {
            config::write(&repo_file(), &before);
        }
        new.and_then(|t| {
            if !newer(&t) {
                return Ok(format!("Synagy Code {MINE} is the newest version"));
            }
            println!("Synagy Code {MINE}, getting {t} ...");
            // Loading begins with 10, building with 0.
            let quiet = std::cell::Cell::new(false);
            let tell = |p: u8| {
                if p == 0 && !quiet.replace(true) {
                    println!("Building it on this computer, which takes about a minute ...");
                }
            };
            fetch(&tell).map_err(|e| format!("{}. Synagy Code {MINE} stays", if e.is_empty() { "The new version does not start here" } else { &e }))?;
            Ok(format!("Synagy Code {t} is installed. An open window changes into it with the button beside the plus, and no agent stops"))
        })
    };
    match r {
        Ok(t) => {
            println!("{t}.");
            0
        }
        Err(e) => {
            eprintln!("scode: {e}.");
            1
        }
    }
}

/// The running program itself, also when another one has taken its place on the disk.
fn own() -> Option<Vec<u8>> {
    if cfg!(target_os = "linux") {
        return std::fs::read("/proc/self/exe").ok();
    }
    static P: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    P.get_or_init(|| std::fs::read(program()).ok()).clone()
}

/// Puts a file in the place of another one, which may be running.
fn put(new: &Path, to: &Path) -> std::io::Result<()> {
    if cfg!(windows) && to.exists() {
        // Windows lets nobody write over a running program, but it can be moved out of the way.
        let mut old = to.with_extension("old");
        for n in 2..20 {
            if std::fs::remove_file(&old).is_ok() || !old.exists() {
                break;
            }
            old = to.with_extension(format!("old{n}"));
        }
        std::fs::rename(to, old)?;
    }
    std::fs::rename(new, to)
}
/// Removes what an update moved out of the way.
fn tidy() {
    if !cfg!(windows) {
        return;
    }
    for f in program().parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
        if f.path().extension().is_some_and(|e| e.to_string_lossy().starts_with("old")) && f.file_name().to_string_lossy().starts_with("s") {
            let _ = std::fs::remove_file(f.path());
        }
    }
}
fn fits(_p: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    std::fs::set_permissions(_p, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    Ok(())
}

fn works() -> Result<(), String> {
    starts(program())
}
fn starts(p: &Path) -> Result<(), String> {
    let mut c = os::command(p);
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
        let old = d.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 7200);
        if old && d.file_name().to_string_lossy().starts_with("update-") {
            let _ = std::fs::remove_dir_all(d.path());
        }
    }
    let dir = root.join(format!("update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let r = ready_made(&dir, to, tell).or_else(|e| {
        // The finished program does not run everywhere. Whoever has Rust can build it here.
        if !cfg!(target_os = "linux") || other_repo().is_some() || config::find("cargo").is_none() {
            return Err(e);
        }
        let t = newest().ok_or(e)?;
        load(&dir, &t).and_then(|_| install(&dir, to, &t, tell))
    });
    let _ = std::fs::remove_dir_all(&dir);
    r
}

/// Gets the finished program, and puts it in place once it is whole and has started here.
fn ready_made(dir: &Path, to: &Path, tell: &dyn Fn(u8)) -> Result<(), String> {
    let name = PACKAGE.ok_or("No package for this computer")?;
    let says = |e: std::io::Error| e.to_string();
    let get = |file: &str, secs: u32| -> Result<PathBuf, String> {
        let p = dir.join(file);
        let o = load_file(file, &p.to_string_lossy(), secs).stdin(Stdio::null()).output().map_err(|_| if other_repo().is_some() { "gh is missing" } else { "curl is missing" })?;
        if o.status.success() { Ok(p) } else { Err(last(&String::from_utf8_lossy(&o.stderr))) }
    };
    tell(10);
    let (sum, package) = (get(&format!("{name}.sha256"), 30)?, get(name, 600)?);
    tell(LAST);
    let sum = std::fs::read_to_string(sum).map_err(says)?;
    if sum.split_whitespace().next() != Some(os::sha256(&package).map_err(says)?.as_str()) {
        return Err("The download does not fit its checksum".into());
    }
    let new = dir.join("new");
    std::fs::create_dir_all(&new).map_err(says)?;
    let o = os::command(os::tar()).arg("-xf").arg(&package).arg("-C").arg(&new).stdin(Stdio::null()).output().map_err(says)?;
    if !o.status.success() {
        return Err(last(&String::from_utf8_lossy(&o.stderr)));
    }
    let new = new.join("synagy-code");
    if cfg!(target_os = "macos") {
        // The app is changed as a whole, because its signature covers all of it.
        let app = new.join("Synagy Code.app");
        starts(&app.join("Contents/MacOS").join(SCODE)).map_err(|_| "The new version does not start here")?;
        let (near, old) = (to.with_extension("new"), to.with_extension("old"));
        for d in [&near, &old] {
            let _ = std::fs::remove_dir_all(d);
        }
        let o = os::command("cp").arg("-R").arg(&app).arg(&near).output().map_err(says)?;
        if !o.status.success() {
            return Err(last(&String::from_utf8_lossy(&o.stderr)));
        }
        std::fs::rename(to, &old).map_err(says)?;
        if let Err(e) = std::fs::rename(&near, to) {
            let _ = std::fs::rename(&old, to);
            return Err(says(e));
        }
        let _ = std::fs::remove_dir_all(&old);
        return Ok(());
    }
    starts(&new.join(SCODE)).map_err(|_| "The new version does not start here")?;
    // An older version may not have all of them.
    for f in [TALK, SYC, SCODE].into_iter().filter(|f| new.join(f).exists()) {
        // First beside its place, since the cache may be on another disk.
        let (near, at) = (to.join("bin").join(f).with_extension("new"), to.join("bin").join(f));
        std::fs::copy(new.join(f), &near).and_then(|_| fits(&near)).and_then(|_| put(&near, &at)).map_err(says)?;
    }
    Ok(())
}

fn load(dir: &Path, version: &str) -> Result<(), String> {
    let step = |name: &str, args: &[&str]| -> Result<(), String> {
        let o = limits::program(name).current_dir(dir).args(args).stdin(Stdio::null()).output().map_err(|_| format!("{name} is missing"))?;
        if o.status.success() { Ok(()) } else { Err(last(&String::from_utf8_lossy(&o.stderr))) }
    };
    step("curl", &["-fsSL", "--connect-timeout", "20", "-m", "300", "-o", "source.tar.gz", &format!("https://github.com/{REPO}/archive/refs/tags/v{version}.tar.gz")])?;
    step("tar", &["xzf", "source.tar.gz", "--strip-components=1"])
}

fn install(dir: &Path, to: &Path, version: &str, tell: &dyn Fn(u8)) -> Result<(), String> {
    // Gently, the agents need the processor too.
    let mut c = os::command("sh").args(["-c", "exec nice sh install.sh 2>&1"]).current_dir(dir).env("PREFIX", to).env("SCODE_VERSION", version).env_remove("CARGO_TARGET_DIR").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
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

/// On Linux the new version is the same process, and takes over the window of the old one.
#[cfg(target_os = "linux")]
mod hand {
    use super::{os, program, Stood, HOLD, STOOD};
    use std::io::Read;
    use std::os::fd::RawFd;
    use std::os::unix::process::CommandExt;

    /// A connection to the screen.
    pub type Wire = RawFd;

    /// Open sockets of this process.
    pub fn wires() -> Vec<RawFd> {
        let l = std::fs::read_dir("/proc/self/fd").into_iter().flatten().flatten();
        l.filter(|e| std::fs::read_link(e.path()).is_ok_and(|p| p.to_string_lossy().starts_with("socket:"))).filter_map(|e| e.file_name().to_str()?.parse().ok()).collect()
    }
    fn inherit(fd: RawFd, on: bool) {
        unsafe { libc::fcntl(fd, libc::F_SETFD, if on { 0 } else { libc::FD_CLOEXEC }) };
    }

    /// Becomes the installed version: the same process with the same options. The old window stays until `Hold` is dropped there.
    pub fn change(window: &[Wire], stood: &Stood) {
        for fd in window {
            inherit(*fd, true);
        }
        std::env::set_var(HOLD, window.iter().map(RawFd::to_string).collect::<Vec<_>>().join(" "));
        std::env::set_var(STOOD, serde_json::to_string(stood).unwrap_or_default());
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        let e = os::command(program()).args(&args).exec();
        eprintln!("scode: the new version did not start: {e}");
        // So the old one starts again. Its file is gone, but it is still there as long as it runs.
        let _ = os::command("/proc/self/exe").args(&args).exec();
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
}

/// Elsewhere the new version is a process of its own that opens its window where the old one was.
#[cfg(not(target_os = "linux"))]
mod hand {
    use super::{os, program, Stood, STOOD};

    pub type Wire = ();
    pub struct Hold;

    pub fn wires() -> Vec<Wire> {
        vec![]
    }
    pub fn change(_: &[Wire], stood: &Stood) {
        let stood = serde_json::to_string(stood).unwrap_or_default();
        if let Err(e) = os::command(program()).args(std::env::args_os().skip(1)).env(STOOD, stood).spawn() {
            eprintln!("scode: the new version did not start: {e}");
        }
    }
    pub fn arrive() -> Option<(Hold, Stood)> {
        let stood = std::env::var(STOOD).ok().and_then(|t| serde_json::from_str(&t).ok())?;
        std::env::remove_var(STOOD);
        Some((Hold, stood))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_numbers() {
        assert!(version("0.10.0\n") > version("0.9.3"));
        assert!(version("1.0.0") > version("0.99.0"));
        assert_eq!(version("0.1.0"), Some(vec![0, 1, 0]));
        assert!(["soon", "", "404: Not Found", "1.2", "1.2.3.4.5"].iter().all(|t| version(t).is_none()));
        assert!(version(MINE).is_some());
    }

    #[test]
    fn the_team_gets_what_was_built_last_and_everyone_else_what_is_newer() {
        assert!(other("0.5.3", "0.5.2", false) && !other("0.5.2", "0.5.2", false) && !other("0.5.1", "0.5.2", false));
        // The one from the other repository may have a lower number than the published one, and still has more in it.
        assert!(other("0.5.2.48", "0.5.3", true) && other("0.5.2.48", "0.5.2.47", true) && !other("0.5.2.48", "0.5.2.48", true));
        // Back to the published ones.
        assert!(other("0.5.2", "0.5.2.48", false));
    }

    #[test]
    fn only_those_who_make_it_have_a_choice() {
        assert_eq!((sum(""), sum("a")), (0xcbf2_9ce4_8422_2325, 0xaf63_dc4c_8601_ec8c));
        assert!(["", "a/b", REPO, "stable", "-R/x"].iter().all(|r| !ours(r)));
    }

    #[test]
    fn the_other_repository_is_kept_while_the_published_versions_run() {
        let is = |on| Some(("a/b".to_string(), on));
        assert_eq!((source("a/b"), source("a/b\n"), source("a/b\npublic\n"), source("")), (is(true), is(true), is(false), None));
    }

    #[test]
    fn a_new_file_takes_the_place_of_the_old_one() {
        let d = std::env::temp_dir().join(format!("synagy-code-put-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (new, to) = (d.join("scode.new"), d.join("scode"));
        for text in ["1", "2", "3"] {
            std::fs::write(&new, text).unwrap();
            put(&new, &to).unwrap();
            assert_eq!(std::fs::read_to_string(&to).unwrap(), text);
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
