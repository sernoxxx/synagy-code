//! Settings in ~/.config/synagy-code/config.toml, and the last arrangement in the state folder.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Colours as "#rrggbb". An empty one means the standard.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Colors {
    pub accent: String,
    pub background: String,
    pub text: String,
    /// Body of the small sessions.
    pub cards: String,
    /// Name of a set of terminal colours, see theme.rs.
    pub terminal: String,
    /// Every agent has a colour of its own.
    pub agents: bool,
    pub agent: BTreeMap<String, String>,
}

impl Default for Colors {
    fn default() -> Self {
        Self { accent: String::new(), background: String::new(), text: String::new(), cards: String::new(), terminal: "Synagy".into(), agents: true, agent: BTreeMap::new() }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Motion {
    /// 1 is normal, 2 twice as fast.
    pub speed: f32,
    /// How far things swing and flare: 0 nothing moves, 1 normal, 2 twice as much.
    pub strength: f32,
    /// Sessions, cards and the text field glide to their place.
    pub windows: bool,
    /// The light of the text field follows the writing.
    pub field: bool,
    /// Buttons light up softly.
    pub hover: bool,
}

impl Default for Motion {
    fn default() -> Self {
        Self { speed: 1.0, strength: 1.0, windows: true, field: true, hover: true }
    }
}

impl Motion {
    /// The time step for something that moves; without end when it is to jump.
    pub fn step(&self, dt: f32, on: bool) -> f32 {
        if on && self.strength > 0.01 { dt * self.speed.clamp(0.25, 4.0) } else { f32::INFINITY }
    }
}

/// All values run from 0 to 1.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Glass {
    pub on: bool,
    /// How blurred things are behind it.
    pub blur: f32,
    /// How far its edge bends them.
    pub bend: f32,
    /// How dark it is.
    pub tint: f32,
    /// How strongly it shines where the mouse is.
    pub shine: f32,
    /// The light behind it: how bright, and whether it wanders.
    pub backdrop: f32,
    pub wander: bool,
}

impl Default for Glass {
    fn default() -> Self {
        Self { on: true, blur: 0.15, bend: 0.6, tint: 0.5, shine: 0.7, backdrop: 0.5, wander: true }
    }
}

/// An agent that the user added.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub name: String,
    /// What is typed into the terminal to start it.
    pub command: String,
    /// The plan whose limits are shown: an id of limits.rs, "command", or "" for none.
    pub limits: String,
    pub limits_command: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// "en", or "de" for German.
    pub language: String,
    /// Strength of the light: 0 off, 0.55 calm, 1 strong.
    pub glow: f32,
    /// New words of an agent light up for a moment.
    pub words: bool,
    /// Size of the terminal text in points.
    pub text: f32,
    /// Text that is selected with the mouse is copied right away.
    pub copy_on_select: bool,
    /// A shell command that prints one limit per line, see the README.
    pub limits_command: String,
    pub hidden_limits: Vec<String>,
    /// Plans to show the limits of: "claude", "codex", "gemini", "openrouter", "zai", "kimi".
    pub subscriptions: Vec<String>,
    /// Who makes pictures: "chatgpt", "gemini" or "openrouter".
    pub pictures: String,
    pub openrouter_model: String,
    /// Who writes down speech: "local", "openrouter", "openai", "groq", "deepgram", or "" for not chosen yet.
    pub voice: String,
    pub openrouter_voice_model: String,
    /// Agents that are installed but not offered for new sessions, by herdr's name.
    pub hidden_agents: Vec<String>,
    pub colors: Colors,
    pub motion: Motion,
    pub glass: Glass,
    pub agents: Vec<Own>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: "en".into(),
            glow: 1.0,
            words: true,
            text: 14.0,
            copy_on_select: true,
            limits_command: String::new(),
            hidden_limits: vec![],
            subscriptions: vec![],
            pictures: "chatgpt".into(),
            openrouter_model: "google/gemini-nano-banana-3".into(),
            voice: String::new(),
            openrouter_voice_model: "openai/gpt-transcribe".into(),
            colors: Colors::default(),
            motion: Motion::default(),
            glass: Glass::default(),
            agents: vec![],
            hidden_agents: vec![],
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
    use super::*;

    #[test]
    fn an_older_file_still_works_and_everything_comes_back() {
        let mut c: Config = toml::from_str("language = \"\"\nglow = 0.55\ntext = 13.0\nhidden_limits = [\"Codex\"]").unwrap();
        assert!(c.copy_on_select && c.motion.windows && c.colors.agents && c.agents.is_empty() && c.glass == Glass::default());
        c.glass.bend = 0.9;
        c.colors.agent.insert("claude".into(), "#112233".into());
        c.agents.push(Own { name: "GLM \"5\"".into(), command: "A=1 claude --x 'y'".into(), ..Default::default() });
        let back: Config = toml::from_str(&toml::to_string_pretty(&c).unwrap()).unwrap();
        assert!(back.agents == c.agents && back.colors.agent == c.colors.agent && back.hidden_limits == c.hidden_limits && back.glow == c.glow && back.glass == c.glass);
    }

    #[test]
    fn keys() {
        assert_eq!(as_key(" sk-or-v1-0123456789abcdef\n"), Some("sk-or-v1-0123456789abcdef"));
        assert!(["", "short", "a sentence that is no key", "0123456789abcdef\"\nurl = x"].iter().all(|t| as_key(t).is_none()));
    }
}
