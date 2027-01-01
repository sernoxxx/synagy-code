//! What each system does so that nobody but the window gets to the keys: how the process of the vault starts, and what keeps
//! other programs out of its memory.

use crate::os;
use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Result;
use std::mem::MaybeUninit;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use zeroize::Zeroize;

/// The line between the window and the vault. On Linux and macOS both directions are one socket: a pipe could be opened by
/// others through `/proc`. Windows has only pipes for this.
#[cfg(unix)]
pub use os::{Stream as Hear, Stream as Line};
#[cfg(windows)]
pub use std::io::{PipeReader as Hear, PipeWriter as Line};

/// Starts the process. Returns the line on which only this window can talk to it.
pub fn start(set: &str) -> Result<(Hear, Line)> {
    #[cfg(unix)]
    let (hear, line, to, from) = {
        let (mine, theirs) = Line::pair()?;
        (mine.try_clone()?, mine, Stdio::from(std::os::fd::OwnedFd::from(theirs)), Stdio::null())
    };
    #[cfg(windows)]
    let (hear, line, to, from) = {
        window();
        let ((hear, from), (to, line)) = (std::io::pipe()?, std::io::pipe()?);
        (hear, line, Stdio::from(to), Stdio::from(from))
    };
    // On Linux it is this very version, also when the file is another one by now.
    let me = if cfg!(target_os = "linux") { "/proc/self/exe".into() } else { std::env::current_exe()? };
    let mut child = os::command(me).args(["keeper", set]).stdin(to).stdout(from).env_remove("SYNAGY_CODE_SESSION").spawn()?;
    std::thread::spawn(move || child.wait());
    Ok((hear, line))
}

/// In the vault, when the window is a newer version now: that one starts as the next process, on the same line. Returns a
/// second line, which only these two have, as soon as nobody can look into the new one any more.
#[cfg(target_os = "linux")]
pub fn next(program: &str, set: &str, line: &Line) -> Result<Line> {
    use std::io::Read;
    use std::os::fd::OwnedFd;
    let (mut mine, theirs) = Line::pair()?;
    let mut child = os::command(program).args(["keeper", set, "next"]).stdin(OwnedFd::from(line.try_clone()?)).stdout(OwnedFd::from(theirs)).spawn()?;
    std::thread::spawn(move || child.wait());
    mine.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    mine.read_exact(&mut [0])?;
    mine.set_read_timeout(None)?;
    Ok(mine)
}
/// The other end of that line. Has to come after `shut`.
#[cfg(target_os = "linux")]
pub fn before() -> Result<Line> {
    use std::io::Write;
    use std::os::fd::FromRawFd;
    let mut line = unsafe {
        libc::fcntl(1, libc::F_SETFD, libc::FD_CLOEXEC);
        Line::from_raw_fd(1)
    };
    line.write_all(b"\n")?;
    Ok(line)
}

/// Whatever the vault frees is written over first, also what the parts for JSON and TLS had in their hands. So once it is
/// locked, nothing of a key is left lying around. Everything else in Synagy Code only pays for a look at one word.
struct Wipes;
#[global_allocator]
static HEAP: Wipes = Wipes;
static WIPES: AtomicBool = AtomicBool::new(false);
unsafe impl GlobalAlloc for Wipes {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        System.alloc(l)
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        System.alloc_zeroed(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if WIPES.load(Relaxed) {
            std::slice::from_raw_parts_mut(p.cast::<MaybeUninit<u8>>(), l.size()).zeroize();
        }
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        if !WIPES.load(Relaxed) {
            return System.realloc(p, l, size);
        }
        // It may move, and then the old place has to be wiped as well.
        let new = System.alloc(Layout::from_size_align_unchecked(size, l.align()));
        if !new.is_null() {
            std::ptr::copy_nonoverlapping(p, new, l.size().min(size));
            self.dealloc(p, l);
        }
        new
    }
}

/// In the process itself, before it hears anything: from here on only an administrator can look into its memory, not even
/// other programs of the same user. Without that there is no line, and so no vault.
#[cfg(unix)]
pub fn shut(_: &[String]) -> Option<(Hear, Line)> {
    use std::os::fd::FromRawFd;
    WIPES.store(true, Relaxed);
    let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    unsafe {
        #[cfg(target_os = "linux")]
        let ok = libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) == 0;
        // The signature of the app keeps out what does not come as a debugger, see scripts/package.sh.
        #[cfg(target_os = "macos")]
        let ok = libc::ptrace(libc::PT_DENY_ATTACH, 0, std::ptr::null_mut(), 0) == 0;
        if !ok || traced() {
            eprintln!("scode: something looks into the vault, so it stays closed");
            return None;
        }
        libc::setrlimit(libc::RLIMIT_CORE, &none);
        // Ctrl+C in a terminal that the window was started from is not for us.
        libc::setsid();
        libc::fcntl(0, libc::F_SETFD, libc::FD_CLOEXEC);
        let line = Line::from_raw_fd(0);
        Some((line.try_clone().ok()?, line))
    }
}
/// Whoever was faster than that.
#[cfg(target_os = "linux")]
fn traced() -> bool {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find_map(|l| l.strip_prefix("TracerPid:")).is_none_or(|p| p.trim() != "0")
}
/// macOS ends the process by itself then.
#[cfg(target_os = "macos")]
fn traced() -> bool {
    false
}

/// Who may do what with something of ours on Windows: the user as far as it says here, the system everything, and nobody
/// else anything. What the owner may do has to be said too, or they could simply allow themselves the rest.
#[cfg(windows)]
pub fn only(rights: &str) -> Option<windows_sys::Win32::Security::PSECURITY_DESCRIPTOR> {
    use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    let t: Vec<u16> = format!("D:P(A;;{rights};;;OW)(A;;GA;;;SY)").encode_utf16().chain([0]).collect();
    let mut out = std::ptr::null_mut();
    // It is needed for as long as the process runs, so nobody frees it.
    (unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(t.as_ptr(), SDDL_REVISION_1, &mut out, std::ptr::null_mut()) } != 0).then_some(out)
}
/// To see that a process runs, to wait for it and to end it, but not to read or write its memory or to copy its line.
#[cfg(windows)]
const SEEN: &str = "0x101401";
/// The window has the other end of the line, and it hears what the user types. So it is closed to other programs as well.
#[cfg(windows)]
fn window() {
    use windows_sys::Win32::Security::Authorization::{SetSecurityInfo, SE_KERNEL_OBJECT};
    use windows_sys::Win32::Security::{GetSecurityDescriptorDacl, DACL_SECURITY_INFORMATION};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let (mut has, mut usual, mut dacl, none) = (0, 0, std::ptr::null_mut(), std::ptr::null_mut());
    if let Some(sd) = only(SEEN) {
        unsafe {
            if GetSecurityDescriptorDacl(sd, &mut has, &mut dacl, &mut usual) != 0 {
                SetSecurityInfo(GetCurrentProcess(), SE_KERNEL_OBJECT, DACL_SECURITY_INFORMATION, none, none, dacl, std::ptr::null());
            }
        }
    }
}
#[cfg(windows)]
pub fn shut(args: &[String]) -> Option<(Hear, Line)> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::Security::{GetSecurityDescriptorDacl, SetTokenInformation, TokenDefaultDacl, TOKEN_ADJUST_DEFAULT, TOKEN_DEFAULT_DACL};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    use windows_sys::Win32::System::Diagnostics::Debug::{IsDebuggerPresent, SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken, ProcessExtensionPointDisablePolicy, SetProcessMitigationPolicy};
    let sd = only(SEEN)?;
    if args.len() < 2 {
        // This has to hold from the very beginning, so that nobody can be faster. So it starts once more.
        again(sd);
        return None;
    }
    WIPES.store(true, Relaxed);
    unsafe {
        // The same for each thread that it will ever have.
        let mut dacl = TOKEN_DEFAULT_DACL::default();
        let (mut has, mut usual, mut token) = (0, 0, std::ptr::null_mut());
        let ok = GetSecurityDescriptorDacl(sd, &mut has, &mut dacl.DefaultDacl, &mut usual) != 0
            && OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_DEFAULT, &mut token) != 0
            && SetTokenInformation(token, TokenDefaultDacl, (&raw const dacl).cast(), size_of::<TOKEN_DEFAULT_DACL>() as u32) != 0;
        CloseHandle(token);
        if !ok || IsDebuggerPresent() != 0 {
            return None;
        }
        // No memory in a report about a crash, and no programs that load themselves into all others.
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        SetProcessMitigationPolicy(ProcessExtensionPointDisablePolicy, (&raw const ONE).cast(), 4);
        let own = |n| OwnedHandle::from_raw_handle(GetStdHandle(n));
        Some((own(STD_INPUT_HANDLE).into(), own(STD_OUTPUT_HANDLE).into()))
    }
}
/// The same program with the same words and the same line, but only with these rights for others.
#[cfg(windows)]
fn again(sd: windows_sys::Win32::Security::PSECURITY_DESCRIPTOR) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, SetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    use windows_sys::Win32::System::Environment::GetCommandLineW;
    use windows_sys::Win32::System::Threading::{CreateProcessW, CREATE_NO_WINDOW, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW};
    let Ok(me) = std::env::current_exe() else { return };
    let me: Vec<u16> = me.as_os_str().encode_wide().chain([0]).collect();
    let who = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd, bInheritHandle: 0 };
    unsafe {
        let said = GetCommandLineW();
        let len = (0..).take_while(|i| *said.add(*i) != 0).count();
        let mut line: Vec<u16> = std::slice::from_raw_parts(said, len).iter().copied().chain(" inside\0".encode_utf16()).collect();
        let (to, from) = (GetStdHandle(STD_INPUT_HANDLE), GetStdHandle(STD_OUTPUT_HANDLE));
        for h in [to, from] {
            SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
        }
        let how = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, dwFlags: STARTF_USESTDHANDLES, hStdInput: to, hStdOutput: from, ..Default::default() };
        let mut it = PROCESS_INFORMATION::default();
        if CreateProcessW(me.as_ptr(), line.as_mut_ptr(), &who, &who, 1, CREATE_NO_WINDOW, std::ptr::null(), std::ptr::null(), &how, &mut it) != 0 {
            CloseHandle(it.hThread);
            CloseHandle(it.hProcess);
        }
    }
}
#[cfg(windows)]
static ONE: u32 = 1;

/// Keeps this from being written to the disk with the rest of the memory.
pub fn stay(b: &[u8]) {
    unsafe {
        #[cfg(unix)]
        libc::mlock(b.as_ptr().cast(), b.len());
        #[cfg(windows)]
        windows_sys::Win32::System::Memory::VirtualLock(b.as_ptr().cast(), b.len());
    }
}
