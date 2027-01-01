//! Pictures: finding them in the text of a session, loading, choosing and making them.

use crate::config::{cache, find, home, Config};
use crate::os;
use crate::host::{Msg, Send};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::SystemTime;

const ENDINGS: [&str; 5] = [".png", ".jpg", ".jpeg", ".webp", ".gif"];

/// Paths of picture files in a line of text.
pub fn paths_in(line: &str, cwd: &str) -> Vec<PathBuf> {
    let low = line.to_ascii_lowercase();
    if !ENDINGS.iter().any(|e| low.contains(e)) {
        return vec![];
    }
    let mut out = vec![];
    for w in line.split(|c: char| c.is_whitespace() || "\"'`()[]<>│,;".contains(c)) {
        let w = w.trim_matches(|c: char| ".:*@".contains(c) && c != '.').trim_end_matches(['.', ':']);
        let l = w.to_ascii_lowercase();
        if w.len() < 5 || w.contains("://") || !ENDINGS.iter().any(|e| l.ends_with(e)) {
            continue;
        }
        let p = match w.strip_prefix("~/") {
            Some(r) => home().join(r),
            None => Path::new(cwd).join(w),
        };
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

pub fn load(p: PathBuf, send: Send) {
    std::thread::spawn(move || {
        let small = std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() < 60_000_000);
        let got = if small { image::ImageReader::open(&p).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.decode().ok()) } else { None };
        match got {
            Some(i) => {
                let i = if i.width().max(i.height()) > 2000 { i.thumbnail(2000, 2000) } else { i };
                let mut i = i.into_rgba8();
                for p in i.pixels_mut() {
                    let a = p.0[3] as u32;
                    for c in &mut p.0[..3] {
                        *c = (*c as u32 * a / 255) as u8;
                    }
                }
                send(Msg::Picture(p, i.width(), i.height(), i.into_raw()));
            }
            None => send(Msg::NoPicture(p)),
        }
    });
}

fn stamp() -> u64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis() as u64)
}

/// Saves a picture from the clipboard so that an agent can open it.
pub fn save_clip(w: usize, h: usize, rgba: Vec<u8>, send: Send) {
    std::thread::spawn(move || {
        let p = cache().join(format!("clip-{}.png", stamp()));
        let _ = std::fs::create_dir_all(cache());
        if let Some(i) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
            if i.save(&p).is_ok() {
                send(Msg::Attach(p));
            }
        }
    });
}

#[cfg(target_os = "linux")]
const ANY: &str = "*.png *.jpg *.jpeg *.webp *.gif *.mp4 *.mov *.mkv *.webm *.avi *.m4v";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Picture,
    /// Pictures and videos.
    Any,
    Folder,
}

#[cfg(windows)]
fn dialog(kind: Kind, title: &str) -> Option<Option<Vec<PathBuf>>> {
    let d = rfd::FileDialog::new().set_title(title);
    Some(if kind == Kind::Folder { d.pick_folders() } else if kind == Kind::Any { d.pick_files() } else { d.add_filter("*.png *.jpg *.webp *.gif", &["png", "jpg", "jpeg", "webp", "gif"]).pick_files() })
}
#[cfg(target_os = "macos")]
fn dialog(kind: Kind, title: &str) -> Option<Option<Vec<PathBuf>>> {
    // The title goes in as an argument, so nothing in it can be read as a command.
    let what = match kind {
        Kind::Folder => "{choose folder with prompt (item 1 of a)}",
        Kind::Picture => "choose file with prompt (item 1 of a) of type {\"public.image\"} with multiple selections allowed",
        Kind::Any => "choose file with prompt (item 1 of a) of type {\"public.image\", \"public.movie\"} with multiple selections allowed",
    };
    let script = format!("on run a\nactivate\nset l to {what}\nset t to \"\"\nrepeat with f in l\nset t to t & POSIX path of f & linefeed\nend repeat\nreturn t\nend run");
    let out = os::command("osascript").args(["-e", &script, title]).output().ok()?;
    let l: Vec<PathBuf> = String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect();
    Some((!l.is_empty()).then_some(l))
}
#[cfg(target_os = "linux")]
fn dialog(kind: Kind, title: &str) -> Option<Option<Vec<PathBuf>>> {
    let out = if let Some(z) = find("zenity") {
        let mut c = os::command(z);
        c.args(["--file-selection", "--title", title]);
        match kind {
            Kind::Folder => c.arg("--directory"),
            Kind::Picture => c.args(["--multiple", "--separator", "\n", "--file-filter", "*.png *.jpg *.jpeg *.webp *.gif"]),
            Kind::Any => c.args(["--file-filter", ANY]),
        };
        c.output()
    } else {
        let mut c = os::command(find("kdialog")?);
        c.args(["--title", title]);
        match kind {
            Kind::Folder => c.args(["--getexistingdirectory", "."]),
            Kind::Picture => c.args(["--multiple", "--separate-output", "--getopenfilename", ".", "*.png *.jpg *.jpeg *.webp *.gif"]),
            Kind::Any => c.args(["--getopenfilename", ".", ANY]),
        };
        c.output()
    };
    let t = String::from_utf8_lossy(&out.ok()?.stdout).to_string();
    let l: Vec<PathBuf> = t.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect();
    Some((!l.is_empty()).then_some(l))
}

pub fn choose(title: &'static str, none: &'static str, send: Send) {
    let to = send.clone();
    choose_to(title, none, send, move |p| to(Msg::Attach(p)));
}
/// Pictures for something else than a message.
pub fn choose_to(title: &'static str, none: &'static str, send: Send, to: impl Fn(PathBuf) + std::marker::Send + 'static) {
    std::thread::spawn(move || match dialog(Kind::Picture, title) {
        Some(l) => l.into_iter().flatten().for_each(to),
        None => send(Msg::Note(none.into())),
    });
}

/// One picture or video.
pub fn choose_any(title: &'static str, none: &'static str, send: Send, to: impl Fn(PathBuf) -> Msg + std::marker::Send + 'static) {
    std::thread::spawn(move || match dialog(Kind::Any, title) {
        Some(l) => l.into_iter().flatten().take(1).for_each(|p| send(to(p))),
        None => send(Msg::Note(none.into())),
    });
}

pub fn choose_folder(title: &'static str, none: &'static str, send: Send) {
    std::thread::spawn(move || match dialog(Kind::Folder, title) {
        Some(l) => l.into_iter().flatten().for_each(|p| send(Msg::Folder(p.to_string_lossy().into()))),
        None => send(Msg::Note(none.into())),
    });
}

/// The three ways to make a picture: (id, name).
pub const SOURCES: [(&str, &str, &str); 3] = [("chatgpt", "ChatGPT", "codex"), ("gemini", "Gemini", "gemini"), ("openrouter", "OpenRouter", "openrouter")];

pub fn ready(source: &str) -> bool {
    match source {
        "chatgpt" => find("codex").is_some(),
        "gemini" => find("agy").is_some(),
        _ => key().is_some(),
    }
}

fn key() -> Option<String> {
    crate::config::key("openrouter", "OPENROUTER_API_KEY")
}

fn folder() -> PathBuf {
    if !cfg!(target_os = "linux") {
        return home().join("Pictures").join("Synagy Code");
    }
    let pics = os::command("xdg-user-dir").arg("PICTURES").output().ok().map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim())).filter(|p| p.is_absolute() && *p != home());
    pics.unwrap_or_else(|| home().join("Pictures")).join("Synagy Code")
}

fn newest(dir: &Path, since: SystemTime, depth: u8) -> Option<(SystemTime, PathBuf)> {
    let mut best = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let (p, Ok(m)) = (e.path(), e.metadata()) else { continue };
        let hit = if m.is_dir() {
            if depth > 0 { newest(&p, since, depth - 1) } else { None }
        } else {
            let l = p.to_string_lossy().to_ascii_lowercase();
            m.modified().ok().filter(|t| *t >= since && ENDINGS.iter().any(|e| l.ends_with(e))).map(|t| (t, p))
        };
        if hit.is_some() && hit > best {
            best = hit;
        }
    }
    best
}

/// Makes a picture and reports the file. `shape` is one of "3:2", "1:1", "2:3".
pub fn make(n: u64, cfg: &Config, text: String, shape: &'static str, from: Option<PathBuf>, send: Send) {
    let (source, model) = (cfg.pictures.clone(), cfg.openrouter_model.clone());
    std::thread::spawn(move || {
        let r = match source.as_str() {
            "chatgpt" => codex(&text, shape, from.as_deref()),
            "gemini" => gemini(&text, shape, from.as_deref()),
            _ => openrouter(&model, &text, shape, from.as_deref()),
        };
        let r = r.and_then(|p| {
            let to = folder().join(format!("{}.{}", stamp(), p.extension().map_or("png".into(), |e| e.to_string_lossy())));
            std::fs::create_dir_all(folder()).and_then(|_| std::fs::copy(&p, &to)).map(|_| to).map_err(|e| e.to_string())
        });
        send(Msg::Made(n, r));
    });
}

fn work() -> Result<PathBuf, String> {
    let d = cache().join("make");
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

fn last_line(o: &std::process::Output) -> String {
    let t = if o.stderr.is_empty() { &o.stdout } else { &o.stderr };
    String::from_utf8_lossy(t).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").chars().take(160).collect()
}

fn codex(text: &str, shape: &str, from: Option<&Path>) -> Result<PathBuf, String> {
    let (dir, since) = (work()?, SystemTime::now());
    let task = format!("Use your image generation tool exactly once and nothing else. Aspect ratio {shape}. {}Picture: {text}\nThen reply with the word done.", if from.is_some() { "Edit the attached picture. " } else { "" });
    let mut c = os::command(find("codex").ok_or("codex")?);
    c.args(["exec", "--skip-git-repo-check", "-s", "read-only", "-C"]).arg(&dir);
    if let Some(p) = from {
        c.arg("-i").arg(p);
    }
    let o = c.arg("--").arg(task).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    let store = std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".codex")).join("generated_images");
    newest(&store, since, 2).map(|n| n.1).ok_or_else(|| last_line(&o))
}

fn gemini(text: &str, shape: &str, from: Option<&Path>) -> Result<PathBuf, String> {
    let (dir, since) = (work()?, SystemTime::now());
    let task = format!(
        "Delegate this to your built-in image-generator subagent: call invoke_subagent once with TypeName \"image-generator\" and pass it exactly these parameters. Do nothing else yourself; wait for its reply.\nPrompt (use verbatim): {}\nAspectRatio: {shape}\nImageName: picture\n{}Reply with only the absolute path of the generated image.",
        json!(text),
        from.map_or(String::new(), |p| format!("ImagePaths: {}\n", json!([p])))
    );
    let mut c = os::command(find("agy").ok_or("agy")?);
    c.args(["-p", &task, "--output-format", "json", "--print-timeout", "5m"]).current_dir(&dir);
    if let Some(d) = from.and_then(Path::parent) {
        c.arg("--add-dir").arg(d);
    }
    let o = c.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_slice(&o.stdout).map_err(|_| last_line(&o))?;
    let said = v["response"].as_str().unwrap_or("");
    let named = paths_in(said, "/").into_iter().rfind(|p| p.is_file());
    named.or_else(|| newest(&home().join(".gemini/antigravity-cli/brain"), since, 2).map(|n| n.1)).ok_or_else(|| said.chars().take(160).collect())
}

fn openrouter(model: &str, text: &str, shape: &str, from: Option<&Path>) -> Result<PathBuf, String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut content = vec![json!({"type": "text", "text": text})];
    if let Some(p) = from {
        let kind = p.extension().map_or("png".into(), |e| e.to_string_lossy().to_lowercase().replace("jpg", "jpeg"));
        let data = STANDARD.encode(std::fs::read(p).map_err(|e| e.to_string())?);
        content.push(json!({"type": "image_url", "image_url": {"url": format!("data:image/{kind};base64,{data}")}}));
    }
    let body = json!({"model": model, "modalities": ["image", "text"], "image_config": {"aspect_ratio": shape}, "messages": [{"role": "user", "content": content}]});
    let file = work()?.join("ask.json");
    std::fs::write(&file, body.to_string()).map_err(|e| e.to_string())?;
    // The key goes in through a pipe, so that it never shows up in the list of processes.
    let mut c = os::command("curl").args(["-sS", "-m", "240", "-K", "-", "-H", "Content-Type: application/json", "--data-binary"]).arg(format!("@{}", file.display())).arg("https://openrouter.ai/api/v1/chat/completions").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    if let Some(mut i) = c.stdin.take() {
        let _ = writeln!(i, "{}header = \"Authorization: Bearer {}\"", crate::safe::way("openrouter"), key().ok_or("OPENROUTER_API_KEY")?);
    }
    let o = c.wait_with_output().map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_slice(&o.stdout).map_err(|_| last_line(&o))?;
    let url = v["choices"][0]["message"]["images"][0]["image_url"]["url"].as_str().ok_or_else(|| v["error"]["message"].as_str().unwrap_or("no picture").to_string())?;
    let (head, data) = url.split_once(',').ok_or("no picture")?;
    let end = if head.contains("jpeg") { "jpg" } else if head.contains("webp") { "webp" } else { "png" };
    let p = work()?.join(format!("made.{end}"));
    std::fs::write(&p, STANDARD.decode(data).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::paths_in;

    #[test]
    fn finds_files() {
        let at = if cfg!(windows) { r"C:\work" } else { "/work" };
        let l = paths_in("● Read(shots/home.png) and `shots/a.JPG`, see https://x.y/z.png", at);
        assert_eq!(l, ["shots/home.png", "shots/a.JPG"].map(|p| std::path::Path::new(at).join(p)));
        let whole = if cfg!(windows) { r"C:\tmp\a.png" } else { "/tmp/a.png" };
        assert_eq!(paths_in(&format!("saved to {whole}."), at), [std::path::PathBuf::from(whole)]);
    }
}
