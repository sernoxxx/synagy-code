//! The short name: starts the `scode` next to it with the same options.

use std::os::unix::process::CommandExt;

fn main() {
    let near = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()).map(|p| p.with_file_name("scode")).filter(|p| p.is_file());
    let e = std::process::Command::new(near.unwrap_or_else(|| "scode".into())).args(std::env::args_os().skip(1)).exec();
    eprintln!("syc: scode was not found: {e}");
    std::process::exit(1);
}
