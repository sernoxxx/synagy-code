//! The short name: starts the `scode` next to it with the same options.

use std::process::Command;

fn main() {
    let name = if cfg!(windows) { "scode.exe" } else { "scode" };
    let near = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()).map(|p| p.with_file_name(name)).filter(|p| p.is_file());
    let mut c = Command::new(near.unwrap_or_else(|| name.into()));
    c.args(std::env::args_os().skip(1));
    #[cfg(unix)]
    let e = std::os::unix::process::CommandExt::exec(&mut c);
    #[cfg(windows)]
    let e = match c.spawn() {
        // It prints something and ends, or it opens its window and needs nobody to wait.
        Ok(mut p) if std::env::args_os().len() > 1 => std::process::exit(p.wait().ok().and_then(|s| s.code()).unwrap_or(0)),
        Ok(_) => return,
        Err(e) => e,
    };
    eprintln!("syc: scode was not found: {e}");
    std::process::exit(1);
}
