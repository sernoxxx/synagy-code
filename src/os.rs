//! What differs between Linux, macOS and Windows: starting programs, the connection to the server, the usual folders, and
//! how a window comes to the front. Notifications, sounds and the microphone have their own differences in their own files.

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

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

/// A command that this one only stands in front of, in the same terminal.
pub fn along(program: &str) -> Command {
    #[cfg(unix)]
    return Command::new(program);
    #[cfg(windows)]
    {
        // Windows itself only knows those that end with .exe.
        let file = if program.contains(SEPARATORS) { None } else { find(program) }.unwrap_or_else(|| program.into());
        // Without a terminal it would open one.
        if unsafe { windows_sys::Win32::System::Console::GetConsoleCP() } == 0 { command(file) } else { Command::new(file) }
    }
}
/// Runs it until it ends, and returns what it ended with. Ctrl+C is for the command, and if this here is stopped, so is the
/// command.
#[cfg(unix)]
pub fn stay_with(mut c: Command) -> std::io::Result<i32> {
    use std::os::unix::process::ExitStatusExt;
    use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
    static IT: AtomicI32 = AtomicI32::new(0);
    extern "C" fn nothing(_: libc::c_int) {}
    extern "C" fn along(n: libc::c_int) {
        if IT.load(Relaxed) > 0 {
            unsafe { libc::kill(IT.load(Relaxed), n) };
        }
    }
    unsafe {
        for n in [libc::SIGINT, libc::SIGQUIT] {
            libc::signal(n, nothing as *const () as libc::sighandler_t);
        }
        for n in [libc::SIGTERM, libc::SIGHUP] {
            libc::signal(n, along as *const () as libc::sighandler_t);
        }
        #[cfg(target_os = "linux")]
        std::os::unix::process::CommandExt::pre_exec(&mut c, || {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM, 0, 0, 0);
            Ok(())
        });
    }
    let mut p = c.spawn()?;
    IT.store(p.id() as i32, Relaxed);
    let r = p.wait()?;
    Ok(r.code().unwrap_or_else(|| 128 + r.signal().unwrap_or(0)))
}
#[cfg(windows)]
pub fn stay_with(mut c: Command) -> std::io::Result<i32> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE};
    let mut p = c.spawn()?;
    unsafe {
        SetConsoleCtrlHandler(None, 1);
        // The group ends with the last who holds it, and that is only this process.
        let group = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut how = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        how.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(group, JobObjectExtendedLimitInformation, (&raw const how).cast(), size_of_val(&how) as u32);
        AssignProcessToJobObject(group, p.as_raw_handle());
    }
    Ok(p.wait()?.code().unwrap_or(1))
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
    let mut c = command(if cfg!(windows) { "rundll32" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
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
/// Looks a program up in PATH and in the usual places of a desktop start, where PATH is short.
pub fn find(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut more = vec![home().join(".local/bin"), home().join(".cargo/bin"), home().join(".npm-global/bin"), home().join(".bun/bin"), home().join(".opencode/bin")];
    if cfg!(windows) {
        let own = |k: &str, rest: &str| std::env::var_os(k).map(|d| PathBuf::from(d).join(rest));
        more.extend([own("APPDATA", "npm"), own("LOCALAPPDATA", "Microsoft\\WinGet\\Links"), own("SystemRoot", "System32")].into_iter().flatten());
    } else {
        more.push("/usr/local/bin".into());
        if cfg!(target_os = "macos") {
            more.push("/opt/homebrew/bin".into());
        }
    }
    let ends: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    std::env::split_paths(&path).chain(more).flat_map(|d| ends.iter().map(move |e| d.join(format!("{name}{e}")))).find(|p| p.is_file())
}

/// The name a shell starts this program by. npm puts `opencode.ps1` and `opencode.cmd` side by side, and PowerShell takes the
/// script for `opencode`, which Windows does not run unless the user allowed scripts. The other one always starts.
pub fn typed(name: &str) -> String {
    if cfg!(windows) { whole_name(name, find(name).as_deref()) } else { name.into() }
}
fn whole_name(name: &str, file: Option<&Path>) -> String {
    let end = file.and_then(|f| f.extension()?.to_str()).filter(|e| ["cmd", "bat"].contains(e));
    end.map_or(name.into(), |e| format!("{name}.{e}"))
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

// ── The connection to the server ──

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};
#[cfg(windows)]
pub use uds_windows::{UnixListener as Listener, UnixStream as Stream};
/// A connection that one part of the program reads from while another writes. Where a process is closed to others, see
/// `guard`, Windows makes no second one of it, so both have the same.
#[derive(Clone)]
pub struct Both(Arc<Stream>);
impl Both {
    pub fn new(s: Stream) -> Self {
        Self(Arc::new(s))
    }
}
impl std::ops::Deref for Both {
    type Target = Stream;
    fn deref(&self) -> &Stream {
        &self.0
    }
}
impl Read for Both {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        (&*self.0).read(b)
    }
}
impl Write for Both {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        (&*self.0).write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        (&*self.0).flush()
    }
}

/// A folder that nobody else can look into. On Windows it lies in one that sees to that.
pub fn only_mine(_dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    std::fs::set_permissions(_dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

/// A program that was started from the Dock knows only the shortest PATH. The shell of the user knows the whole one, but
/// takes its time to tell, so it is asked again only for the next start.
pub fn path() {
    #[cfg(target_os = "macos")]
    if unsafe { libc::getppid() } == 1 {
        let kept = folder(Kind::Cache).join("path");
        let ask = |to: PathBuf| {
            let sh = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
            let o = command(sh).args(["-ilc", "printf '\\n%s' \"PATH=$PATH\""]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
            let p = String::from_utf8_lossy(&o.stdout).lines().rev().find_map(|l| l.strip_prefix("PATH=").map(String::from)).filter(|p| p.contains("/bin"))?;
            std::fs::create_dir_all(to.parent()?).and_then(|_| std::fs::write(&to, &p)).ok();
            Some(p)
        };
        let p = match std::fs::read_to_string(&kept) {
            Ok(p) => {
                std::thread::spawn(move || ask(kept));
                Some(p)
            }
            Err(_) => ask(kept),
        };
        if let Some(p) = p {
            std::env::set_var("PATH", p);
        }
    }
}

/// A program on Windows keeps the PATH it was started with. What was installed since then stands only in the registry, and
/// is added here, so that new sessions find it too.
pub fn renew_path() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
        let kept = [registry(MACHINE.0, MACHINE.1, "Path"), registry(HKEY_CURRENT_USER, "Environment", "Path")];
        if let Some(p) = longer(&std::env::var_os("PATH").unwrap_or_default(), kept.into_iter().flatten()) {
            std::env::set_var("PATH", p);
        }
    }
}
#[cfg(windows)]
const MACHINE: (windows_sys::Win32::System::Registry::HKEY, &str) = (windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment");
/// This PATH with the folders of the others behind it, or None if it has them all.
#[cfg(windows)]
fn longer(now: &OsStr, others: impl Iterator<Item = std::ffi::OsString>) -> Option<std::ffi::OsString> {
    let mut all: Vec<PathBuf> = std::env::split_paths(now).collect();
    let had = all.len();
    for p in others {
        for d in std::env::split_paths(&p).filter(|d| d.is_absolute()) {
            if !all.iter().any(|a| a.as_os_str().eq_ignore_ascii_case(&d)) {
                all.push(d);
            }
        }
    }
    (all.len() > had).then(|| std::env::join_paths(all).ok())?
}
/// A text in the registry, with the variables in it filled in.
#[cfg(windows)]
fn registry(root: windows_sys::Win32::System::Registry::HKEY, key: &str, name: &str) -> Option<std::ffi::OsString> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(key), wide(name));
    // Longer than a variable can be.
    let mut text = vec![0u16; 32768];
    let mut bytes = (text.len() * 2) as u32;
    let r = unsafe { RegGetValueW(root, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), text.as_mut_ptr().cast(), &mut bytes) };
    let end = text.iter().position(|c| *c == 0)?;
    (r == 0 && end > 0).then(|| std::ffi::OsString::from_wide(&text[..end]))
}

/// Cuts this process off from the terminal that it was started in.
pub fn alone() {
    #[cfg(unix)]
    unsafe {
        libc::setsid();
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
    }
}

/// Starts the server so that nothing of ours takes it along: with a session, a parent and, under systemd, a scope of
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
#[cfg(not(target_os = "linux"))]
pub fn raise(w: &winit::window::Window, _token: &str) {
    w.set_minimized(false);
    w.focus_window();
}
#[cfg(target_os = "linux")]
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
#[cfg(target_os = "linux")]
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

/// A text that names the command for the vault. PowerShell does not wait for `scode`, because that one opens windows.
pub fn named(t: &str) -> String {
    if cfg!(windows) { t.replace("scode vault", "syc vault") } else { t.into() }
}

/// The ssh that comes with Windows.
pub fn own_ssh() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("SystemRoot").filter(|_| cfg!(windows))?).join(r"System32\OpenSSH\ssh.exe");
    p.is_file().then_some(p)
}

/// Loads a file from the internet, or what is still missing of it. `tell` hears how much is there. Returns false if
/// `stop` was set.
pub fn download(url: &str, size: u64, file: &Path, stop: &AtomicBool, tell: &mut dyn FnMut(u64)) -> Result<bool, String> {
    let says = |e: std::io::Error| e.to_string();
    let mut have = std::fs::metadata(file).map_or(0, |m| m.len());
    if have >= size {
        return Ok(true);
    }
    // Through a pipe, so that the download ends together with the window.
    let mut c = command("curl").args(["-fsSL", "--connect-timeout", "20", "-C", &have.to_string(), url]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(says)?;
    let mut to = std::fs::OpenOptions::new().create(true).append(true).open(file).map_err(says)?;
    let mut from = c.stdout.take().ok_or("curl")?;
    let mut b = vec![0; 1 << 16];
    loop {
        if stop.load(Relaxed) {
            let _ = c.kill();
            let _ = c.wait();
            return Ok(false);
        }
        let n = from.read(&mut b).unwrap_or(0);
        if n == 0 {
            break;
        }
        if let Err(e) = to.write_all(&b[..n]) {
            let _ = c.kill();
            let _ = c.wait();
            return Err(e.to_string());
        }
        have += n as u64;
        tell(have);
    }
    drop(from);
    let o = c.wait_with_output().map_err(says)?;
    if o.status.success() { Ok(true) } else { Err(String::from_utf8_lossy(&o.stderr).trim().lines().last().unwrap_or("curl").chars().take(160).collect()) }
}

/// The checksum of a file, as sha256 in hexadecimal.
pub fn sha256(p: &Path) -> std::io::Result<String> {
    let mut c = command(if cfg!(windows) { "certutil" } else if cfg!(target_os = "macos") { "shasum" } else { "sha256sum" });
    if cfg!(target_os = "macos") {
        c.args(["-a", "256"]);
    }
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
    #[cfg(windows)]
    fn finds_what_was_installed_since() {
        let kept = registry(MACHINE.0, MACHINE.1, "Path").unwrap();
        assert!(kept.to_string_lossy().to_lowercase().contains(r"\system32") && !kept.to_string_lossy().to_lowercase().contains("%systemroot%"));
        assert!(registry(MACHINE.0, "No such key", "Path").is_none());
        let now = longer(OsStr::new(r"C:\one;C:\two"), [r"c:\TWO;C:\new tools;not\whole".into(), "".into()].into_iter()).unwrap();
        assert_eq!(now, r"C:\one;C:\two;C:\new tools");
        assert!(longer(&now, [r"C:\New Tools".into()].into_iter()).is_none());
    }

    #[test]
    fn names_the_file_that_starts() {
        assert_eq!(whole_name("opencode", Some(Path::new("/npm/opencode.cmd"))), "opencode.cmd");
        assert_eq!(whole_name("claude", Some(Path::new("/bin/claude.exe"))), "claude");
        assert_eq!(whole_name("codex", None), "codex");
    }

    /// As on a computer where scripts are not allowed, which is how Windows comes.
    #[test]
    #[cfg(windows)]
    fn starts_without_scripts() {
        let d = std::env::temp_dir().join(format!("synagy-code-scripts-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("agent-x.ps1"), "echo script").unwrap();
        std::fs::write(d.join("agent-x.cmd"), "@echo started").unwrap();
        let path = std::env::join_paths([d.clone()].into_iter().chain(std::env::split_paths(&std::env::var_os("PATH").unwrap()))).unwrap();
        let run = |line: &str| {
            let o = command("powershell").args(["-NoProfile", "-ExecutionPolicy", "Restricted", "-Command", line]).env("PATH", &path).env_remove("PSModulePath").output().unwrap();
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        assert_eq!(run("agent-x"), "");
        assert_eq!(run(&whole_name("agent-x", Some(&d.join("agent-x.cmd")))), "started");
        let _ = std::fs::remove_dir_all(&d);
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
