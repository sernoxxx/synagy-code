// A curl that serves the releases page from the folder in LOOK_REL.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let url = a.iter().find(|x| x.starts_with("http")).cloned().unwrap_or_default();
    let out = a.iter().position(|x| x == "-o").map(|i| a[i + 1].clone());
    let dir = std::env::var("LOOK_REL").unwrap();
    use std::io::Write;
    let _ = std::fs::OpenOptions::new().append(true).create(true).open(format!("{dir}\\curl.log")).and_then(|mut f| writeln!(f, "{url}"));
    let Some((_, name)) = url.split_once("/releases/latest/download/") else { std::process::exit(7) };
    let Ok(b) = std::fs::read(format!("{dir}\\{name}")) else { std::process::exit(22) };
    match out { Some(o) => std::fs::write(o, b).unwrap(), None => std::io::stdout().write_all(&b).unwrap() }
}
