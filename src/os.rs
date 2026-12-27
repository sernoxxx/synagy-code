//! What differs between Linux and Windows: starting programs, the connection to herdr, the usual folders, and how a
//! window comes to the front. Notifications, sounds and the microphone have their own differences in their own files.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What stands between the folders of a path.
pub const SEPARATORS: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };

/// The logo, for desktops that do not take it from a theme.
#[cfg(windows)]
pub const ICON: &[u8] = include_bytes!("../assets/synagy-code.png");

/// A file that keeps nothing.
pub const NOWHERE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// The last part of a path.
pub fn last(p: &str) -> &str {
    p.trim_end_matches(SEPARATORS).rsplit(SEPARATORS).next().unwrap_or(p)
}

/// A program that runs unseen. Windows would open a black window for each of them.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    c
}

/// A line of the user, run by the shell of this system.
pub fn shell(line: &str) -> Command {
    #[cfg(unix)]
    {
        let mut c = command("sh");
        c.args(["-c", line]);
        c
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = command("cmd");
        c.raw_arg(format!("/D /S /C \"{line}\""));
        c
    }
}

/// Opens a web address in the browser.
pub fn browse(url: &str) {
    let mut c = if cfg!(windows) { command("rundll32") } else { command("xdg-open") };
    if cfg!(windows) {
        c.arg("url.dll,FileProtocolHandler");
    }
    let _ = c.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

// ── Folders ──

pub fn home() -> PathBuf {
    let own = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    if cfg!(windows) { own("USERPROFILE").unwrap_or_else(|| "C:\\".into()) } else { own("HOME").unwrap_or_else(|| "/".into()) }
}

pub enum Kind {
    Config,
    Cache,
    Data,
    State,
}
/// Where the files of a program go.
pub fn folder(k: Kind) -> PathBuf {
    let own = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    let me = "synagy-code";
    if cfg!(windows) {
        let local = own("LOCALAPPDATA").unwrap_or_else(|| home().join("AppData").join("Local")).join(me);
        return match k {
            Kind::Config => own("APPDATA").unwrap_or_else(|| home().join("AppData").join("Roaming")).join(me),
            Kind::Cache => local.join("cache"),
            Kind::Data => local.join("data"),
            Kind::State => local.join("state"),
        };
    }
    let (var, or) = match k {
        Kind::Config => ("XDG_CONFIG_HOME", ".config"),
        Kind::Cache => ("XDG_CACHE_HOME", ".cache"),
        Kind::Data => ("XDG_DATA_HOME", ".local/share"),
        Kind::State => ("XDG_STATE_HOME", ".local/state"),
    };
    own(var).unwrap_or_else(|| home().join(or)).join(me)
}
/// Where herdr keeps its settings and its socket.
pub fn herdr() -> PathBuf {
    let own = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| p.is_absolute());
    let usual = || if cfg!(windows) { own("APPDATA").unwrap_or_else(|| home().join("AppData").join("Roaming")) } else { home().join(".config") };
    own("XDG_CONFIG_HOME").unwrap_or_else(usual).join("herdr")
}

/// Looks a program up in PATH and in the usual places of a desktop start, where PATH is short.
pub fn find(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut more = vec![home().join(".local/bin"), home().join(".cargo/bin"), home().join(".npm-global/bin"), home().join(".bun/bin")];
    if cfg!(windows) {
        let own = |k: &str, rest: &str| std::env::var_os(k).map(|d| PathBuf::from(d).join(rest));
        more.extend([own("APPDATA", "npm"), own("LOCALAPPDATA", "Programs\\Herdr\\bin"), own("LOCALAPPDATA", "Microsoft\\WinGet\\Links"), own("SystemRoot", "System32")].into_iter().flatten());
    } else {
        more.push("/usr/local/bin".into());
    }
    let ends: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    std::env::split_paths(&path).chain(more).flat_map(|d| ends.iter().map(move |e| d.join(format!("{name}{e}")))).find(|p| p.is_file())
}

/// A new file that only the user can read. On Windows the folder sees to that.
pub fn private() -> std::fs::OpenOptions {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o
}

/// Seconds that the clock here is ahead of UTC.
#[cfg(unix)]
pub fn zone() -> i64 {
    let z = command("date").arg("+%z").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    z.get(1..).and_then(|n| n.parse::<i64>().ok()).map_or(0, |n| (n / 100 * 3600 + n % 100 * 60) * if z.starts_with('-') { -1 } else { 1 })
}
#[cfg(windows)]
pub fn zone() -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut z: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    // 2 means that summer time is on.
    let summer = unsafe { GetTimeZoneInformation(&mut z) } == 2;
    -60 * (z.Bias + if summer { z.DaylightBias } else { z.StandardBias }) as i64
}

// ── The connection to herdr ──

#[cfg(unix)]
pub use std::os::unix::net::UnixStream as Stream;

/// herdr's named pipe. Reading happens in a thread, since a pipe knows no time limit.
#[cfg(windows)]
pub struct Stream {
    pipe: std::fs::File,
    from: Option<std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>>>,
    rest: Vec<u8>,
    limit: std::cell::Cell<Option<std::time::Duration>>,
}

#[cfg(windows)]
impl Stream {
    /// The name of the pipe is the path of the socket that herdr would have elsewhere.
    pub fn connect(path: &Path) -> std::io::Result<Self> {
        let name = format!(r"\\.\pipe\{}", path.display());
        let from = std::time::Instant::now();
        loop {
            match std::fs::OpenOptions::new().read(true).write(true).open(&name) {
                Ok(pipe) => return Ok(Self { pipe, from: None, rest: vec![], limit: Default::default() }),
                // All of its ends are taken for a moment.
                Err(e) if e.raw_os_error() == Some(231) && from.elapsed().as_secs() < 3 => std::thread::sleep(std::time::Duration::from_millis(15)),
                Err(e) => return Err(e),
            }
        }
    }
    pub fn set_read_timeout(&self, limit: Option<std::time::Duration>) -> std::io::Result<()> {
        self.limit.set(limit);
        Ok(())
    }
}
#[cfg(windows)]
impl std::io::Read for Stream {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        use std::sync::mpsc::RecvTimeoutError;
        if self.rest.is_empty() {
            if self.from.is_none() {
                let mut pipe = self.pipe.try_clone()?;
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let mut b = vec![0; 1 << 16];
                    loop {
                        let r = match pipe.read(&mut b) {
                            Ok(n) => Ok(b[..n].to_vec()),
                            // The other side is gone.
                            Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(vec![]),
                            Err(e) => Err(e),
                        };
                        let over = r.as_ref().map_or(true, Vec::is_empty);
                        if tx.send(r).is_err() || over {
                            return;
                        }
                    }
                });
                self.from = Some(rx);
            }
            let Some(rx) = &self.from else { return Ok(0) };
            self.rest = match self.limit.get() {
                Some(l) => match rx.recv_timeout(l) {
                    Ok(r) => r?,
                    Err(RecvTimeoutError::Timeout) => return Err(std::io::ErrorKind::TimedOut.into()),
                    Err(RecvTimeoutError::Disconnected) => return Ok(0),
                },
                None => rx.recv().unwrap_or_else(|_| Ok(vec![]))?,
            };
        }
        let n = self.rest.len().min(to.len());
        to[..n].copy_from_slice(&self.rest[..n]);
        self.rest.drain(..n);
        Ok(n)
    }
}
#[cfg(windows)]
impl std::io::Write for Stream {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.pipe.write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Starts herdr's server so that nothing of ours takes it along: with a session, a parent and, under systemd, a scope of
/// its own.
#[cfg(unix)]
pub fn apart(server: &Command) {
    const APART: &str = r#"systemd-run --user --scope -q true 2>/dev/null && set -- systemd-run --user --scope --collect -q "$@"
if command -v setsid >/dev/null; then setsid -f "$@"; else "$@" & fi"#;
    let mut c = command("sh");
    c.args(["-c", APART, "sh"]).arg(server.get_program()).args(server.get_args());
    for (k, _) in server.get_envs() {
        c.env_remove(k);
    }
    let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}
#[cfg(windows)]
pub fn apart(server: &Command) {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
    // Where a program may not leave the group it was started in, it stays in there.
    for more in [CREATE_BREAKAWAY_FROM_JOB, 0] {
        let mut c = Command::new(server.get_program());
        c.args(server.get_args()).creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | more);
        for (k, _) in server.get_envs() {
            c.env_remove(k);
        }
        if c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok() {
            return;
        }
    }
}

// ── The window ──

/// Brings the window to the front after a click on a notification. `token` is what the desktop gave for it.
#[cfg(windows)]
pub fn raise(w: &winit::window::Window, _token: &str) {
    w.set_minimized(false);
    w.focus_window();
}
#[cfg(unix)]
pub fn raise(w: &winit::window::Window, token: &str) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if !matches!(w.window_handle().map(|h| h.as_raw()), Ok(RawWindowHandle::Wayland(_))) {
        w.set_minimized(false);
        return w.focus_window();
    }
    if !token.is_empty() && activate(w, token).is_some() {
        return;
    }
    // Without a token no window may come forward by itself, but these desktops can be told to do it.
    let me = std::process::id();
    let has = |k: &str| std::env::var_os(k).is_some();
    if has("NIRI_SOCKET") {
        std::thread::spawn(move || {
            let ask = |args: &[&str]| command("niri").arg("msg").args(args).stdin(Stdio::null()).output().map(|o| o.stdout).unwrap_or_default();
            let l: Vec<serde_json::Value> = serde_json::from_slice(&ask(&["-j", "windows"])).unwrap_or_default();
            if let Some(id) = l.iter().filter(|w| w["pid"] == me).filter_map(|w| w["id"].as_u64()).max() {
                ask(&["action", "focus-window", "--id", &id.to_string()]);
            }
        });
    } else if has("SWAYSOCK") {
        let _ = command("swaymsg").arg(format!("[pid={me}] focus")).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    } else if has("HYPRLAND_INSTANCE_SIGNATURE") {
        let _ = command("hyprctl").args(["dispatch", "focuswindow", &format!("pid:{me}")]).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    } else {
        w.request_user_attention(Some(winit::window::UserAttentionType::Informational));
    }
}

/// Hands the token to the desktop, over the connection that the window has already.
#[cfg(unix)]
fn activate(w: &winit::window::Window, token: &str) -> Option<()> {
    use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
    use wayland_client::backend::{Backend, ObjectId};
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{wl_registry::WlRegistry, wl_surface::WlSurface};
    use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle};
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

    struct Nobody;
    impl Dispatch<WlRegistry, GlobalListContents> for Nobody {
        fn event(_: &mut Self, _: &WlRegistry, _: <WlRegistry as Proxy>::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
    }
    delegate_noop!(Nobody: ignore XdgActivationV1);

    let (RawDisplayHandle::Wayland(d), RawWindowHandle::Wayland(s)) = (w.display_handle().ok()?.as_raw(), w.window_handle().ok()?.as_raw()) else { return None };
    // Both live as long as the window does, and that is longer than this call.
    let c = Connection::from_backend(unsafe { Backend::from_foreign_display(d.display.as_ptr().cast()) });
    let surface = WlSurface::from_id(&c, unsafe { ObjectId::from_ptr(WlSurface::interface(), s.surface.as_ptr().cast()) }.ok()?).ok()?;
    let (globals, queue) = registry_queue_init::<Nobody>(&c).ok()?;
    let a: XdgActivationV1 = globals.bind(&queue.handle(), 1..=1, ()).ok()?;
    a.activate(token.into(), &surface);
    a.destroy();
    c.flush().ok()
}

/// A program without a window of its own prints into the one it was started from.
pub fn console() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE};
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// Windows has a tar of its own, and the one that comes with Git would not understand its paths.
pub fn tar() -> PathBuf {
    if cfg!(windows) { std::env::var_os("SystemRoot").map_or_else(|| "C:\\Windows".into(), PathBuf::from).join("System32").join("tar.exe") } else { "tar".into() }
}

/// The checksum of a file, as sha256 in hexadecimal.
pub fn sha256(p: &Path) -> std::io::Result<String> {
    let mut c = if cfg!(windows) { command("certutil") } else { command("sha256sum") };
    let o = if cfg!(windows) { c.arg("-hashfile").arg(p).arg("SHA256") } else { c.arg(p) }.output()?;
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    let is = |w: &&str| w.len() == 64 && w.chars().all(|c| c.is_ascii_hexdigit());
    // sha256sum puts a backslash before the sum if the name of the file has one.
    t.split_whitespace().map(|w| w.trim_start_matches('\\')).find(is).map(str::to_lowercase).ok_or_else(|| std::io::Error::other("sha256"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_end_of_a_path() {
        assert_eq!((last("/home/me/shop"), last("/home/me/shop/"), last("shop")), ("shop", "shop", "shop"));
        #[cfg(windows)]
        assert_eq!(last(r"C:\Users\me\shop"), "shop");
    }

    #[test]
    fn sums_and_shells() {
        let p = std::env::temp_dir().join(format!("synagy-code-sum-{}", std::process::id()));
        std::fs::write(&p, "abc").unwrap();
        assert_eq!(sha256(&p).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let _ = std::fs::remove_file(&p);
        let o = shell("echo \"a b\"").output().unwrap();
        assert!(String::from_utf8_lossy(&o.stdout).contains("a b"));
        assert!(find(if cfg!(windows) { "cmd" } else { "sh" }).is_some() && find("no-such-program").is_none());
    }
}
