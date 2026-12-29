//! Puts the files of `changes/` together for the window, and gives the programs for Windows their icon.

use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=changes");
    let mut files: Vec<_> = fs::read_dir("changes").into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "toml")).collect();
    files.sort();
    let all: String = files.iter().map(|p| fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())) + "\n").collect();
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("changes.toml"), all).unwrap();

    println!("cargo:rerun-if-changed=assets/synagy-code.ico");
    #[cfg(windows)]
    if let Err(e) = winresource::WindowsResource::new().set_icon("assets/synagy-code.ico").compile() {
        println!("cargo:warning=no icon: {e}");
    }
}
