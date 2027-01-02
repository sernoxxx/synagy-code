//! Settings in config.toml (~/.config/synagy-code, on Windows %APPDATA%\synagy-code), and the last arrangement in the
//! state folder.

use crate::os::{self, Kind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Colours as "#rrggbb". An empty one means the standard.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Colors {
    pub accent: String,
    /// The light of the text field, the light behind the glass, and that of a session that asks. Empty: the accent.
    pub light: String,
    pub backdrop: String,
    pub asks: String,
    pub background: String,
    pub text: String,
    /// Writing that stays in the background.
    pub quiet: String,
    /// Body of the small sessions.
    pub cards: String,
    /// Links in a terminal. Empty: the blue of the terminal.
    pub links: String,
    /// Name of a set of terminal colours, see theme.rs.
    pub terminal: String,
    /// Those of the sixteen terminal colours that differ from the set, by the names in theme.rs.
    pub sixteen: BTreeMap<String, String>,
    /// Every agent has a colour of its own.
    pub agents: bool,
    pub agent: BTreeMap<String, String>,
}

impl Default for Colors {
    fn default() -> Self {
        let none = String::new;
        Self { accent: none(), light: none(), backdrop: none(), asks: none(), background: none(), text: none(), quiet: none(), cards: none(), links: none(), terminal: "Synagy".into(), sixteen: BTreeMap::new(), agents: true, agent: BTreeMap::new() }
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
    /// The light behind the glass moves with the mouse: how far (1 is normal), and how fast it comes after.
    pub follow: bool,
    pub sway: f32,
    pub pace: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Self { speed: 1.4, strength: 0.25, windows: true, field: true, hover: true, follow: true, sway: 0.8, pace: 0.3 }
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
        Self { on: true, blur: 0.0, bend: 1.0, tint: 0.5, shine: 0.15, backdrop: 1.0, wander: true }
    }
}

/// The text field below a session.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextField {
    /// It lies above the session with a frame of its own, instead of being the lower end of it.
    pub frame: bool,
    /// How clearly it stands apart without a frame: 0 not at all, 1 as designed, 2 twice as much.
    pub fade: f32,
}

impl Default for TextField {
    fn default() -> Self {
        Self { frame: false, fade: 1.0 }
    }
}

/// A picture behind the sessions, and how it is shown.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wall {
    pub file: String,
    /// All of it is seen, instead of filling the window.
    pub whole: bool,
    /// 1 to 4 times as large.
    pub zoom: f32,
    /// Which part is seen: 0 the left and the upper one, 1 the right and the lower one.
    pub x: f32,
    pub y: f32,
    pub opacity: f32,
    /// How blurred it is, 0 to 1.
    pub blur: f32,
    /// 0 is grey, 1 as it is, 2 twice as colourful.
    pub colour: f32,
    /// How much of it the sessions cover, so that their text can be read.
    pub cover: f32,
    /// How much of the light behind the glass lies over it.
    pub light: f32,
}

impl Default for Wall {
    fn default() -> Self {
        Self { file: String::new(), whole: false, zoom: 1.0, x: 0.5, y: 0.5, opacity: 1.0, blur: 0.0, colour: 1.0, cover: 0.6, light: 0.0 }
    }
}

/// The buttons at the bottom right, by the names in tools.rs.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Toolbar {
    /// From left to right. One that is not in here stands where it was designed.
    pub order: Vec<String>,
    pub hidden: Vec<String>,
}

/// Which sounds there are, and how loud, 0 to 1. Only those are on that say something one would miss.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sounds {
    pub on: bool,
    pub volume: f32,
    /// By the names in sounds.rs. What is not in here is as it was designed.
    pub each: BTreeMap<String, bool>,
}

impl Default for Sounds {
    fn default() -> Self {
        Self { on: true, volume: 0.6, each: BTreeMap::new() }
    }
}

/// Prompt Boost: a second model rewrites a message before the agent gets it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Boost {
    pub on: bool,
    /// Who decides whether a message needs it: "model", "rule" or "all".
    pub gate: String,
    /// Empty: the standard one.
    pub gate_model: String,
    /// How sure that model has to be, 0 to 1.
    pub from: f32,
    /// Who rewrites, by the ids in boost.rs. Empty: the first one that is ready.
    pub by: String,
    /// The model of each of them, where it is not the standard one.
    pub models: BTreeMap<String, String>,
    /// Empty: the model decides.
    pub effort: String,
    /// "english", "precise", "brief", "context" or "grammar".
    pub mode: String,
    /// How far it may go: "lite", "full" or "ultra".
    pub level: String,
    /// Write in English, whatever language it was typed in.
    pub english: bool,
    /// Further wishes, and names that have to be spelled right.
    pub style: String,
    pub names: String,
    /// It sees the last messages and the end of the screen, to know what "this" means.
    pub context: bool,
    /// The new version waits in the text field instead of being sent.
    pub review: bool,
}

impl Default for Boost {
    fn default() -> Self {
        Self {
            on: false,
            gate: "model".into(),
            gate_model: String::new(),
            from: 0.5,
            by: String::new(),
            models: BTreeMap::new(),
            effort: "low".into(),
            mode: "english".into(),
            level: "lite".into(),
            english: true,
            style: String::new(),
            names: String::new(),
            context: true,
            review: false,
        }
    }
}

/// Notifications of the desktop, while the window is not in front.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notify {
    /// An agent asks something.
    pub asks: bool,
    /// An agent is done.
    pub done: bool,
}

impl Default for Notify {
    fn default() -> Self {
        Self { asks: true, done: true }
    }
}

/// In a quick command it stands for what the user has written.
pub const SLOT: &str = "{}";

/// A message that is sent with one click.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quick {
    /// What the button says. Empty: the start of the text.
    pub name: String,
    pub text: String,
    /// Sent at once, or only put into the text field.
    pub send: bool,
}

impl Default for Quick {
    fn default() -> Self {
        Self { name: String::new(), text: String::new(), send: true }
    }
}

impl Quick {
    pub fn label(&self) -> &str {
        Some(self.name.trim()).filter(|n| !n.is_empty()).unwrap_or(self.text.trim())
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
    /// The language of the window, "de" for German, see lang.rs. Empty: that of the computer.
    pub language: String,
    /// Strength of the light: 0 off, 0.55 calm, 1 strong.
    pub glow: f32,
    /// How round the corners are: 0 not at all, 1 as designed.
    pub corners: f32,
    /// New words of an agent light up for a moment.
    pub words: bool,
    /// Size of the terminal text in points.
    pub text: f32,
    /// Text that is selected with the mouse is copied right away.
    pub copy_on_select: bool,
    /// Programs may ask the user something with `scode ask`.
    pub programs_ask: bool,
    /// Sessions in auto mode use what is in the normal level of the vault without a question.
    pub vault_auto: bool,
    /// How full the memory of an agent is stands in the head of its session.
    pub context: bool,
    /// A shell command that prints one limit per line, see docs/limits.md.
    pub limits_command: String,
    /// Which bar is shown in the toolbar for each plan: "" (highest), "5h", or "week".
    pub limits_show: String,
    pub hidden_limits: Vec<String>,
    /// Plans to show the limits of, by their id in `limits::SERVICES`.
    pub subscriptions: Vec<String>,
    /// Who makes pictures: "chatgpt", "gemini" or "openrouter".
    pub pictures: String,
    pub openrouter_model: String,
    /// Who writes down speech: "local", "openrouter", "openai", "groq", "deepgram", or "" for not chosen yet.
    pub voice: String,
    /// The language that is spoken, like the one above. Empty: it is recognised.
    pub spoken: String,
    /// The model of each provider, where it is not the standard one.
    pub voice_models: BTreeMap<String, String>,
    /// What this was called before there was one for each.
    #[serde(skip_serializing)]
    openrouter_voice_model: String,
    /// Agents that are installed but not offered for new sessions, by name.
    pub hidden_agents: Vec<String>,
    /// The file of the picture behind the sessions, one of `walls`. Empty: none.
    pub wall: String,
    pub colors: Colors,
    pub motion: Motion,
    pub glass: Glass,
    pub field: TextField,
    pub toolbar: Toolbar,
    pub sounds: Sounds,
    pub boost: Boost,
    pub notify: Notify,
    pub quick: Vec<Quick>,
    pub agents: Vec<Own>,
    pub walls: Vec<Wall>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: String::new(),
            glow: 1.0,
            corners: 0.5,
            words: true,
            text: 13.0,
            copy_on_select: true,
            programs_ask: true,
            vault_auto: true,
            context: true,
            limits_command: String::new(),
            limits_show: String::new(),
            hidden_limits: vec![],
            subscriptions: vec![],
            pictures: "chatgpt".into(),
            openrouter_model: "google/gemini-nano-banana-3".into(),
            voice: String::new(),
            spoken: String::new(),
            voice_models: BTreeMap::new(),
            openrouter_voice_model: String::new(),
            wall: String::new(),
            walls: vec![],
            colors: Colors::default(),
            motion: Motion::default(),
            glass: Glass::default(),
            field: TextField::default(),
            toolbar: Toolbar::default(),
            sounds: Sounds::default(),
            boost: Boost::default(),
            notify: Notify::default(),
            quick: vec![],
            agents: vec![],
            hidden_agents: vec![],
        }
    }
}

pub use crate::os::{find, home};

pub fn dir() -> PathBuf {
    os::folder(Kind::Config)
}
pub fn cache() -> PathBuf {
    os::folder(Kind::Cache)
}
pub fn data() -> PathBuf {
    os::folder(Kind::Data)
}
pub fn state() -> PathBuf {
    os::folder(Kind::State)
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
    let _ = std::fs::remove_file(p);
    os::private().open(p)?.write_all(what)
}

/// An API key, if the text is one.
pub fn as_key(t: &str) -> Option<&str> {
    let t = t.trim();
    ((16..=300).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))).then_some(t)
}

/// The key of a provider: the one from the vault, which is only a stand-in, the one saved here, or that of the environment.
pub fn key(id: &str, env: &str) -> Option<String> {
    if let Some(k) = crate::safe::lent(id) {
        return Some(k);
    }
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
        Self::read(&text).unwrap_or_else(|e| {
            eprintln!("synagy code: config.toml is ignored: {e}");
            Self::default()
        })
    }
    fn read(text: &str) -> Result<Self, toml::de::Error> {
        let mut c: Self = toml::from_str(text)?;
        let old = std::mem::take(&mut c.openrouter_voice_model);
        if !old.is_empty() {
            c.voice_models.entry("openrouter".into()).or_insert(old);
        }
        Ok(c)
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
        assert!(c.copy_on_select && c.context && c.limits_show.is_empty() && c.notify == Notify::default() && c.quick.is_empty() && c.motion.windows && c.colors.agents && c.agents.is_empty() && c.glass == Glass::default());
        c.limits_show = "week".into();
        c.glass.bend = 0.9;
        c.colors.agent.insert("claude".into(), "#112233".into());
        c.agents.push(Own { name: "GLM \"5\"".into(), command: "A=1 claude --x 'y'".into(), ..Default::default() });
        c.quick.push(Quick { text: "Run the \"tests\"\nand fix them".into(), send: false, ..Default::default() });
        assert!(c.wall.is_empty() && c.walls.is_empty());
        c.wall = "/a \"b\"/c.png".into();
        c.walls.push(Wall { file: c.wall.clone(), zoom: 1.5, ..Default::default() });
        let back: Config = toml::from_str(&toml::to_string_pretty(&c).unwrap()).unwrap();
        assert!(back.wall == c.wall && back.walls == c.walls);
        assert!(back.quick == c.quick && toml::from_str::<Config>("[[quick]]\ntext = \"a\"").unwrap().quick[0].send);
        assert!(back.agents == c.agents && back.colors.agent == c.colors.agent && back.hidden_limits == c.hidden_limits && back.limits_show == c.limits_show && back.glow == c.glow && back.glass == c.glass);
    }

    #[test]
    fn the_voice_model_moves_to_its_new_place() {
        let c = Config::read("openrouter_voice_model = \"a/b\"\n[boost]\nby = \"codex\"").unwrap();
        assert_eq!(c.voice_models["openrouter"], "a/b");
        let t = toml::to_string_pretty(&c).unwrap();
        assert!(!t.contains("openrouter_voice_model"));
        let back = Config::read(&t).unwrap();
        assert!(back.voice_models == c.voice_models && back.boost == c.boost && back.sounds == c.sounds);
    }

    #[test]
    fn keys() {
        assert_eq!(as_key(" sk-or-v1-0123456789abcdef\n"), Some("sk-or-v1-0123456789abcdef"));
        assert!(["", "short", "a sentence that is no key", "0123456789abcdef\"\nurl = x"].iter().all(|t| as_key(t).is_none()));
    }
}
