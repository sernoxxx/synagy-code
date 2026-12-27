//! Settings in ~/.config/synagy-code/config.toml, and the last arrangement in the state folder.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// "en", "de" or "" for the language of the system.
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
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: String::new(),
            glow: 1.0,
            words: true,
            text: 14.0,
            limits_command: String::new(),
            hidden_limits: vec![],
            pictures: "chatgpt".into(),
            openrouter_model: "google/gemini-nano-banana-3".into(),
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
