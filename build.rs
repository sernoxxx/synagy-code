//! Gives the programs for Windows their icon.

fn main() {
    println!("cargo:rerun-if-changed=assets/synagy-code.ico");
    #[cfg(windows)]
    if let Err(e) = winresource::WindowsResource::new().set_icon("assets/synagy-code.ico").compile() {
        println!("cargo:warning=no icon: {e}");
    }
}
