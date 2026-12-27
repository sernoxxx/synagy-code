//! Settings in ~/.config/synagy-code/config.toml, and the last arrangement in the state folder.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// "en", or "de" for German.
    pub language: String,
    /// Strength of the light: 0 off, 0.55 calm, 1 strong.
    pub glow: f32,
    /// New words of an agent light up for a moment.
    pub words: bool,
    /// Size of the terminal text in points: 13, 14 or 16.
    pub text: f32,
    /// A shell command that prints one limit per line, see the README.
    pub limits_command: String,
    pub hidden_limits: Vec<String>,
    /// Who makes pictures: "chatgpt", "gemini" or "openrouter".
    pub pictures: String,
    pub openrouter_model: String,
    /// Who writes down speech: "local", "openrouter", "openai", "groq", "deepgram", or "" for not chosen yet.
    pub voice: String,
    pub openrouter_voice_model: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: "en".into(),
            glow: 1.0,
            words: true,
            text: 14.0,
            limits_command: String::new(),
            hidden_limits: vec![],
            pictures: "chatgpt".into(),
            openrouter_model: "google/gemini-nano-banana-3".into(),
            voice: String::new(),
            openrouter_voice_model: "openai/gpt-transcribe".into(),
        }
    }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into())
}

fn base(var: &str, or: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(or)).join("synagy-code")
}
pub fn dir() -> PathBuf {
    base("XDG_CONFIG_HOME", ".config")
}
pub fn cache() -> PathBuf {
    base("XDG_CACHE_HOME", ".cache")
}
pub fn data() -> PathBuf {
    base("XDG_DATA_HOME", ".local/share")
}
pub fn state() -> PathBuf {
    base("XDG_STATE_HOME", ".local/state")
}

/// Looks a program up in PATH and in the usual places of a desktop start, where PATH is short.
pub fn find(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let more = [home().join(".local/bin"), home().join(".cargo/bin"), home().join(".npm-global/bin"), home().join(".bun/bin"), "/usr/local/bin".into()];
    std::env::split_paths(&path).chain(more).map(|d| d.join(name)).find(|p| p.is_file())
}

/// Writes a file in one step, so that a crash never leaves half of it.
pub fn write(p: &Path, text: &str) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("new");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, p);
    }
}

/// Writes a file that only the user can read.
pub fn write_private(p: &Path, what: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::remove_file(p);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(p)?.write_all(what)
}

/// An API key, if the text is one.
pub fn as_key(t: &str) -> Option<&str> {
    let t = t.trim();
    ((16..=300).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))).then_some(t)
}

/// The key of a provider: the one saved here, or else the one of the environment.
pub fn key(id: &str, env: &str) -> Option<String> {
    let file = std::fs::read_to_string(dir().join(format!("{id}.key"))).ok();
    [file, std::env::var(env).ok()].into_iter().flatten().find_map(|k| as_key(&k).map(String::from))
}
pub fn save_key(id: &str, key: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir())?;
    let new = dir().join(format!("{id}.key.new"));
    write_private(&new, key.as_bytes())?;
    std::fs::rename(new, dir().join(format!("{id}.key")))
}

impl Config {
    pub fn load() -> Self {
        let text = std::fs::read_to_string(dir().join("config.toml")).unwrap_or_default();
        toml::from_str(&text).unwrap_or_else(|e| {
            eprintln!("synagy code: config.toml is ignored: {e}");
            Self::default()
        })
    }
    pub fn save(&self) {
        if let Ok(t) = toml::to_string_pretty(self) {
            write(&dir().join("config.toml"), &t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::as_key;

    #[test]
    fn keys() {
        assert_eq!(as_key(" sk-or-v1-0123456789abcdef\n"), Some("sk-or-v1-0123456789abcdef"));
        assert!(["", "short", "a sentence that is no key", "0123456789abcdef\"\nurl = x"].iter().all(|t| as_key(t).is_none()));
    }
}
