//! What the short commands do: they start the `scode` next to them.

use std::process::Command;

/// Runs it with these words first, and then with everything this command got itself.
pub fn start(me: &str, first: &[&str]) {
    let name = if cfg!(windows) { "scode.exe" } else { "scode" };
    let near = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()).map(|p| p.with_file_name(name)).filter(|p| p.is_file());
    let mut c = Command::new(near.unwrap_or_else(|| name.into()));
    c.args(first).args(std::env::args_os().skip(1));
    #[cfg(unix)]
    let e = std::os::unix::process::CommandExt::exec(&mut c);
    #[cfg(windows)]
    let e = match c.spawn() {
        // It prints something and ends, or it opens its window and needs nobody to wait.
        Ok(mut p) if c.get_args().len() > 0 => std::process::exit(p.wait().ok().and_then(|s| s.code()).unwrap_or(0)),
        Ok(_) => return,
        Err(e) => e,
    };
    eprintln!("{me}: scode was not found: {e}");
    std::process::exit(1);
}
