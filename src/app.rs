//! The window's state: which session is where, what the mouse and keys do. Drawing lives in view.rs.

use crate::asking::{AskCard, Said};
use crate::boost;
use crate::check::{Check, Do};
use crate::config::{self, Config, Quick};
use crate::edit::Edit;
use crate::gfx::{Batch, Gfx};
use crate::host::{Host, Live, Msg, Pane, Send, Start, Status};
use crate::keys;
use crate::lang::{self, Lang, T};
use crate::lever::Lever;
use crate::light::Light;
use crate::links::Link;
use crate::limits::{self, Limit, Order, Plan, Problem, Source};
use crate::last::{self, Last};
use crate::models::{self, Extra, Model, Used};
use crate::notify;
use crate::os::browse;
use crate::parts::{Bar, Part};
use crate::pictures;
use crate::runs;
use crate::session::{without_notes, Boosted, Given, Role, Session, Shot};
use crate::settings::{Field, Form, Group, Hue, Page, Pick, Slide, Tab, Toggle};
use crate::sounds::{Player, Sound};
use crate::speech::{self, Post, Speech};
use crate::spring::{Rect, RectSpring, Spring};
use crate::term::{self, Screen};
use crate::text::{self, Text};
use crate::theme::Tint;
use crate::tools::{Slot, Tool};
use crate::tree::{self, Divider, Node, Side};
use crate::update::{self, News};
use crate::tiny;
use crate::voice::{self, Fail, Rec, Stopped, Voice};
use crate::walls::Walls;
use crate::web::{self, Mouse, Web};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use winit::keyboard::{Key, ModifiersState, NamedKey};

pub const G: f32 = 12.0;
pub const HEAD: f32 = 54.0;
/// Space the text field needs below the text of an agent: its height, the gap, some air.
pub const FOOT: f32 = 56.0 + G + 22.0;
/// How far inside the text field its icons and buttons begin. There they stand in line with the text of the agent.
pub const EDGE: f32 = 19.0;
pub const SHAPES: [(T, &str, f32); 3] = [(T::wide, "3:2", 1.5), (T::square, "1:1", 1.0), (T::tall, "2:3", 2.0 / 3.0)];
/// Agents that can be started: (name, its program, shown name).
pub const AGENTS: [(&str, &str, &str); 34] = [
    ("claude", "claude", "Claude Code"),
    ("codex", "codex", "Codex"),
    ("agy", "agy", "Antigravity"),
    ("gemini", "gemini", "Gemini"),
    ("opencode", "opencode", "OpenCode"),
    ("cursor", "cursor-agent", "Cursor"),
    ("copilot", "copilot", "Copilot"),
    ("aider", "aider", "Aider"),
    ("amp", "amp", "Amp"),
    ("auggie", "auggie", "Auggie"),
    ("cline", "cline", "Cline"),
    ("codebuddy", "codebuddy", "CodeBuddy"),
    ("command-code", "command-code", "Command Code"),
    ("continue", "cn", "Continue"),
    ("crush", "crush", "Crush"),
    ("devin", "devin", "Devin"),
    ("droid", "droid", "Droid"),
    ("goose", "goose", "Goose"),
    ("grok", "grok", "Grok"),
    ("hermes", "hermes", "Hermes"),
    ("junie", "junie", "Junie"),
    ("kilo", "kilo", "Kilo Code"),
    ("kimi", "kimi", "Kimi"),
    ("kiro", "kiro-cli", "Kiro"),
    ("letta", "letta", "Letta Code"),
    ("maki", "maki", "Maki"),
    ("mastracode", "mastracode", "Mastra Code"),
    ("vibe", "vibe", "Mistral Vibe"),
    ("muse", "muse", "Muse"),
    ("omp", "omp", "Oh My Pi"),
    ("openhands", "openhands", "OpenHands"),
    ("pi", "pi", "Pi"),
    ("qodercli", "qodercli", "Qoder"),
    ("qwen", "qwen", "Qwen Code"),
];

/// Which of them this computer has.
fn installed() -> Vec<usize> {
    crate::os::renew_path();
    (0..AGENTS.len()).filter(|&i| config::find(AGENTS[i].1).is_some()).collect()
}

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Nothing,
    /// A piece of the bar beside a session.
    Part(String, usize),
    /// The top of the window, which moves it like a title bar, and the session that stands there.
    Grip(Option<String>),
    /// Makes the window as large as the screen allows, and back.
    Zoom,
    Body(String),
    Head(String),
    Small(String),
    Mark(String),
    Away(String),
    AskClose(String),
    /// Shows what runs in this session.
    Runs(String),
    /// Shows the models of the agent.
    Models(String),
    /// The next mode of the agent in this session.
    Mode(String),
    /// Gives a session this model, by its id and source.
    Model(String, String, String),
    /// Shows what is new, or closes that again.
    Changes,
    Told,
    /// The page with everything that ever changed.
    Versions,
    /// The lever for the effort of a session.
    Lever(String),
    /// Turns something on or off that the agent has beside its levels.
    Extra(String, Extra),
    Close(String),
    Answer(String, u8),
    /// Goes on to the next question of an agent, or sends what was chosen.
    Onward(String),
    /// The answers of a long list that are out of sight.
    More(String),
    /// Another one of its questions.
    Turn(String, usize),
    /// Leaves its question without an answer.
    Dismiss(String),
    /// Messages that wait until the agent has time: read them now, or take them back.
    SendNow(String),
    TakeBack(String),
    Field,
    Send,
    Update,
    Plus,
    Attach,
    Make,
    Sources,
    Source(&'static str),
    Shape(usize),
    Drop(usize),
    Limits,
    New,
    In(String),
    OtherFolder,
    Start(Option<usize>),
    StartOwn(usize),
    /// Says why an agent is not in the list.
    Missing,
    Settings,
    Tab(Tab),
    /// Opens a group in the list of the settings, or closes it.
    Fold(Group),
    Page(Option<Page>),
    /// A colour, or the standard one.
    Paint(Hue, Option<u32>),
    Terminal(usize),
    Plain,
    PlainGlass,
    PlainSixteen,
    /// The picture behind the sessions, by its file. Empty: none.
    Wall(String),
    AddWall,
    PlainWall,
    RemoveWall,
    /// The language of the window, and the one that is spoken. Empty: like the computer, and any.
    Language(&'static str),
    Spoken(&'static str),
    Toggle(Toggle),
    Slide(Slide),
    Input(Field),
    ShowLimit(String),
    Subscribe(&'static str),
    /// The copied key belongs to this service.
    KeyFor(&'static str),
    Vault(crate::safe::Do),
    AddAgent,
    RemoveAgent(usize),
    /// Sends a quick command.
    Quick(usize),
    /// Makes one from what stands in the text field.
    KeepQuick,
    /// Adds an empty one, or one of the suggestions.
    AddQuick(Option<usize>),
    RemoveQuick(usize),
    QuickSend(usize),
    /// Opens the settings where they stand.
    QuickPage,
    /// Shows how full the memory of a session is.
    Full(String),
    PlanOf(usize, &'static str),
    /// Whether an agent stands in the list for new sessions.
    Offer(usize),
    Shot(PathBuf),
    Divider(usize),
    /// The gap between the stage and the small sessions.
    Side,
    /// The field of shades of a colour, or the strip with all hues.
    Shade(bool),
    Choose(Pick),
    /// Takes back what Prompt Boost wrote.
    OwnWords,
    NewAt(String, u8),
    Only(String),
    All,
    Direct(String),
    /// The visual check, see check.rs.
    Check(Do),
    /// Opens the break, or one of its sites.
    Pause,
    Site(usize),
    /// Its page, where the mouse belongs to the site.
    Web,
    WebBack,
    Hush,
    SignIn,
    Voice,
    VoiceUse(&'static str),
    /// No to TinyASR: the model that is here already stays, and listens right away.
    VoiceKeep,
    VoiceStop,
    KeyPage(&'static str),
    KeyPaste,
    ViewClose,
    ViewInsert,
    ViewCheck,
    ViewChange,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Card {
    Plus,
    Sources,
    Limits,
    New { cwd: String, at: Option<(String, Side)> },
    Settings,
    Voice,
    /// Whether somebody with an older model on this computer wants TinyASR.
    Newer,
    Key(&'static str),
    Menu { id: String, x: f32, y: f32 },
    Sure { id: String, x: f32, y: f32 },
    Runs { id: String, x: f32, y: f32 },
    Models(String),
    /// What is new since the last update.
    Changes,
}

/// What the window itself shall do. Only the main loop can reach it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wish {
    Move,
    Zoom,
}

pub enum Drag {
    None,
    Press { act: Act, x: f32, y: f32, right: bool },
    Pane { id: String, small: bool },
    Divider { d: Divider, x: f32, y: f32, a: f32, b: f32, sum: f32 },
    /// Where the mouse took hold of the gap, and how wide the small sessions were.
    Side { x: f32, side: f32 },
    Shade(bool),
    Select,
    /// The bar beside a session.
    Bar(String),
    Web,
    /// In the visual check: its slider, its time, or the picture itself.
    CheckCut,
    CheckTime,
    CheckMove { x: f32, y: f32, look: Rect },
    Field,
    Slide(Slide),
    Lever,
    Input,
    Shot { path: PathBuf },
    /// The button of a quick command, and how far left of the mouse it begins.
    Quick { i: usize, by: f32 },
    /// The same for one of the bar at the bottom right.
    Tool { t: Tool, by: f32 },
}

pub struct Ghost {
    pub id: Option<String>,
    pub path: Option<PathBuf>,
    pub x: Spring,
    pub y: Spring,
}

pub struct View {
    pub path: PathBuf,
    pub from: Rect,
    pub r: RectSpring,
    pub o: Spring,
    pub closing: bool,
}

pub struct Pic {
    pub tex: u64,
    pub w: f32,
    pub h: f32,
}

/// The break: the browser, the site, and the picture that it shows.
pub struct Pause {
    web: Web,
    pub site: usize,
    pub tex: u64,
    /// Its height for its width.
    pub shape: f32,
    /// The user signs in in a window of the browser.
    pub signing: bool,
}
impl Pause {
    pub fn quiet(&self) -> bool {
        self.web.quiet
    }
}

/// Selected terminal text: session, and two ends as (row, column).
pub struct Select {
    pub id: String,
    pub a: (i32, i32),
    pub b: (i32, i32),
    pub done: bool,
}

/// Where a dragged session would land.
pub type Target = (Option<String>, Side);

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Saved {
    #[serde(default)]
    session: String,
    tree: Option<Node>,
    order: Vec<String>,
    focus: Option<String>,
    /// How much of the width the small sessions have, if the user has set that.
    #[serde(default)]
    side: Option<f32>,
}

/// A message on its way through Prompt Boost: its number, its session, the text and the pictures that go with it.
struct Going {
    n: u64,
    id: String,
    text: String,
    hold: Vec<PathBuf>,
}

/// What else the next version needs, so that nothing is lost when this one changes into it.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Kept {
    sessions: HashMap<String, Memory>,
    caret: usize,
    hold: Vec<PathBuf>,
    clip: Option<String>,
}
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Memory {
    draft: String,
    past: Vec<String>,
    seen: bool,
    direct: bool,
    /// Pictures made here, with their shape.
    made: Vec<(PathBuf, f32)>,
}

pub enum Next {
    Now,
    In(f32),
    Rest,
}

pub struct App {
    pub g: Gfx,
    pub t: Text,
    pub b: Batch,
    pub cfg: Config,
    pub lang: Lang,
    pub host: Host,
    pub send: Send,
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    pub sessions: Vec<Session>,
    pub known: bool,
    pub offline: Option<String>,
    pub tree: Option<Node>,
    pub order: Vec<String>,
    pub focus: Option<String>,
    pub stage: Rect,
    pub side: f32,
    share: Option<f32>,
    pub dividers: Vec<Divider>,
    pub tools: RectSpring,
    /// How its buttons move, and which ones stood there last.
    pub slots: HashMap<Tool, Slot>,
    pub tools_were: Vec<Tool>,
    pub field: RectSpring,
    pub field_h: f32,
    /// How much of that is for the lines, and for what stands above them.
    lines_h: f32,
    above_h: f32,
    /// What the agent in focus asks, as it stands above them.
    pub ask_card: AskCard,
    /// The quick commands that find room in the text field: x, width, text.
    pub pills: Vec<(f32, f32, String)>,
    pub pill_x: Vec<Spring>,
    pub edit: Edit,
    pub lines: Vec<(usize, usize)>,
    /// The message as it shows, with what is being said in it. The lines are those of this text.
    pub speech: Speech,
    /// What was understood so far of what is being said.
    pub hears: String,
    /// How many words of it show already, and since when. See `speech.rs`.
    pub told: (usize, f64),
    /// It goes out as soon as it is written down.
    pub post: Option<Post>,
    pub first_line: usize,
    pub caret: (Spring, Spring),
    pub hold: Vec<PathBuf>,
    pub making: bool,
    pub shape: usize,
    pub made: u64,
    pub light: Light,
    pub ask: Light,
    pub ask_r: RectSpring,
    pub ask_id: Option<String>,
    pub card: Option<Card>,
    pub card_o: Spring,
    pub card_r: Rect,
    pub card_scroll: Spring,
    pub form: Form,
    pub hits: Vec<(Rect, Act)>,
    pub hover: Option<Act>,
    /// Whether the text field shows what the button under the mouse sends. Not any more once it is sent.
    pub peek: bool,
    pub warm: HashMap<u64, Spring>,
    pub slide: HashMap<u64, (Spring, Spring)>,
    pub lever: Lever,
    /// The light over the glass follows the mouse, and the one behind it wanders by itself.
    pub lamp: (Spring, Spring),
    /// Where the mouse has moved the light behind the glass.
    sway: (Spring, Spring),
    pub glass_o: Spring,
    /// The same for the frame of the text field.
    pub frame_o: Spring,
    pub flow: f32,
    /// The pictures behind the sessions, and how far one is there.
    pub walls: Walls,
    pub wall_o: Spring,
    /// The link under the mouse and its session, how far the note about it is there, and what that says.
    pub over: Option<(String, Link)>,
    pub over_o: Spring,
    pub told_over: Option<(String, Link)>,
    /// When a card was last scrolled.
    rolled: f64,
    pub mouse: (f32, f32),
    pub mods: ModifiersState,
    pub drag: Drag,
    pub ghost: Option<Ghost>,
    pub target: Option<Target>,
    pub place: RectSpring,
    pub place_o: Spring,
    pub view: Option<View>,
    pub pics: HashMap<PathBuf, Option<Pic>>,
    /// A notification was clicked: what lets the window come to the front.
    pub raise: Option<String>,
    /// The desktop draws no title bar, so this window has a grip and a button for its size of its own.
    pub bare: bool,
    pub zoomed: bool,
    pub wish: Option<Wish>,
    pub limits: Vec<Limit>,
    /// What each source of limits said last.
    pub found: Vec<(Source, Result<Vec<Limit>, Problem>)>,
    pub limits_to: Sender<Order>,
    running: runs::Agents,
    pub models: models::Lists,
    /// What is new, and the lines of the changelog that nobody was told yet.
    pub changes: Vec<crate::changes::Change>,
    pub untold: Vec<&'static str>,
    /// What was typed to find a model, and the room that its button takes in the text field.
    pub find: String,
    pub pill: f32,
    pub pill_text: Option<(String, String, String)>,
    /// The mode beside it, with its session and its width.
    pub mode_text: Option<(String, String, f32)>,
    pub note: Option<(String, f64)>,
    pub select: Option<Select>,
    pub agents: Vec<usize>,
    /// Ids in the order of Alt 1 to 9.
    pub numbers: Vec<String>,
    pub now: f64,
    /// When the last key was pressed.
    pub key_at: Instant,
    pub safe: crate::safe::Safe,
    /// When the vault was started again.
    pub safe_at: f64,
    pub awake: bool,
    pub window_focus: bool,
    pub voice: Voice,
    pub pause: Option<Pause>,
    pub check: Option<Check>,
    pub level: Spring,
    /// The download of the local speech model: percent, and how to stop it.
    pub loading: Option<(u8, Arc<AtomicBool>)>,
    /// A new version of this program, and how far it is: percent while it is made ready.
    pub news: Option<News>,
    pub news_o: Spring,
    pub built: Option<u8>,
    pub bar: f32,
    /// It is ready, and the main loop may change into it.
    ready: bool,
    pub change: bool,
    pressed: f64,
    copied: Option<String>,
    pub sounds: Player,
    going: Vec<Going>,
    boosts: u64,
    /// Sessions that just finished, and when that is sure. Some stop for a moment and go on.
    ended: Vec<(String, f64)>,
    /// Sessions that just asked something, and when to tell about it.
    asked: Vec<(String, f64)>,
    /// How full each limit was at the last look.
    pub filled: HashMap<String, u32>,
    heard: u64,
    said: Option<Arc<Vec<u8>>>,
    epoch: Instant,
    last: f64,
    moving: bool,
    small_list: Arc<Mutex<Vec<(String, bool)>>>,
    pub gen: u64,
    want: Option<(String, Option<(String, Side)>)>,
    clip: Option<arboard::Clipboard>,
    wheel: f32,
    scrolled: f64,
    sized: f64,
    clicked: (f64, f32, f32, u8),
    /// After a click on what moves the window: the session that was in focus before.
    gripped: Option<Option<String>>,
    slashed: f64,
}

impl App {
    pub fn new(g: Gfx, cfg: Config, host: Host, send: Send) -> Self {
        let small_list = Arc::new(Mutex::new(vec![]));
        host.watch(send.clone());
        host.read_small(small_list.clone(), send.clone());
        let running = runs::Agents::default();
        runs::watch(host.clone(), running.clone(), send.clone());
        let models = models::Lists::default();
        models::watch(host.clone(), running.clone(), models.clone(), send.clone());
        let limits_to = limits::watch(send.clone());
        let _ = limits_to.send(Order::Plan(Plan::of(&cfg)));
        update::watch(send.clone());
        let agents = installed();
        let lang = lang::pick(&cfg.language);
        let frame_o = Spring::unit(cfg.field.frame as u8 as f32, 150.0, 1.0);
        let glass_o = Spring::unit(cfg.glass.on as u8 as f32, 150.0, 1.0);
        let mut app = Self {
            g,
            t: Text::new(),
            b: Batch::new(),
            cfg,
            lang,
            host,
            send,
            w: 1280.0,
            h: 800.0,
            scale: 1.0,
            sessions: vec![],
            known: false,
            offline: None,
            tree: None,
            order: vec![],
            focus: None,
            stage: Rect::default(),
            side: 0.0,
            share: None,
            dividers: vec![],
            tools: RectSpring::new(Rect::default(), 200.0, 0.95),
            slots: HashMap::new(),
            tools_were: vec![],
            field: RectSpring::new(Rect::default(), 260.0, 0.95),
            field_h: 56.0,
            lines_h: 56.0,
            above_h: 0.0,
            ask_card: AskCard::default(),
            pills: vec![],
            pill_x: vec![],
            edit: Edit::default(),
            lines: vec![(0, 0)],
            speech: Speech::default(),
            hears: String::new(),
            told: (0, 0.0),
            post: None,
            first_line: 0,
            caret: (Spring::px(0.0, 1400.0, 1.0), Spring::px(0.0, 1400.0, 1.0)),
            hold: vec![],
            making: false,
            shape: 0,
            made: 0,
            light: Light::new(0.2, Tint::Field),
            ask: Light::new(0.0, Tint::Asks),
            ask_r: RectSpring::new(Rect::default(), 200.0, 0.95),
            ask_id: None,
            card: None,
            card_o: Spring::unit(0.0, 380.0, 0.85),
            card_r: Rect::default(),
            card_scroll: Spring::px(0.0, 500.0, 1.0),
            form: Form::new(),
            hits: vec![],
            hover: None,
            peek: true,
            warm: HashMap::new(),
            slide: HashMap::new(),
            lever: Lever::new(),
            lamp: (Spring::px(400.0, 90.0, 0.9), Spring::px(-60.0, 90.0, 0.9)),
            sway: (Spring::px(400.0, 90.0, 0.9), Spring::px(-60.0, 90.0, 0.9)),
            flow: 0.0,
            glass_o,
            frame_o,
            walls: Walls::default(),
            wall_o: Spring::unit(0.0, 150.0, 1.0),
            over: None,
            over_o: Spring::unit(0.0, 520.0, 1.0),
            told_over: None,
            rolled: 0.0,
            mouse: (-1.0, -1.0),
            mods: ModifiersState::empty(),
            drag: Drag::None,
            ghost: None,
            target: None,
            place: RectSpring::new(Rect::default(), 260.0, 0.95),
            place_o: Spring::unit(0.0, 260.0, 1.0),
            view: None,
            pics: HashMap::new(),
            limits: vec![],
            found: vec![],
            limits_to,
            running,
            models,
            find: String::new(),
            changes: vec![],
            untold: vec![],
            pill: 0.0,
            pill_text: None,
            mode_text: None,
            note: None,
            select: None,
            agents,
            numbers: vec![],
            now: 0.0,
            key_at: Instant::now(),
            safe: Default::default(),
            safe_at: -9.0,
            awake: true,
            window_focus: true,
            voice: Voice::Off,
            pause: None,
            check: None,
            level: Spring::unit(0.0, 420.0, 1.0),
            loading: None,
            news: None,
            news_o: Spring::unit(0.0, 190.0, 1.0),
            built: None,
            bar: 0.0,
            ready: false,
            change: false,
            pressed: -9.0,
            copied: None,
            sounds: Player::new(),
            going: vec![],
            boosts: 0,
            ended: vec![],
            filled: HashMap::new(),
            raise: None,
            bare: false,
            zoomed: false,
            wish: None,
            asked: vec![],
            heard: 0,
            said: None,
            epoch: Instant::now(),
            last: 0.0,
            moving: false,
            small_list,
            gen: 0,
            want: None,
            clip: None,
            wheel: 0.0,
            scrolled: -9.0,
            sized: -9.0,
            clicked: (-9.0, 0.0, 0.0, 0),
            gripped: None,
            slashed: -9.0,
        };
        app.share = app.saved().side;
        app.apply();
        app
    }
    pub fn play(&mut self, s: Sound) {
        self.sounds.play(&self.cfg, s);
    }

    // ── Sessions ──

    pub fn at(&self, id: &str) -> Option<usize> {
        self.sessions.iter().position(|s| s.id() == id && !s.gone)
    }
    pub fn session(&self, id: &str) -> Option<&Session> {
        self.at(id).map(|i| &self.sessions[i])
    }
    pub fn focused(&self) -> Option<&Session> {
        self.focus.as_ref().and_then(|f| self.session(f))
    }
    pub fn focused_mut(&mut self) -> Option<&mut Session> {
        let i = self.at(self.focus.as_ref()?)?;
        Some(&mut self.sessions[i])
    }
    pub fn big(&self) -> Vec<String> {
        self.tree.as_ref().map_or(vec![], Node::ids)
    }
    /// Sessions beside the stage, in their order.
    pub fn small(&self) -> Vec<String> {
        let big = self.big();
        self.order.iter().filter(|i| !big.contains(i)).cloned().collect()
    }
    pub fn narrow(&self) -> bool {
        self.w < 760.0
    }

    fn state_file(&self) -> PathBuf {
        config::state().join("arrangement.json")
    }
    fn saved(&self) -> Saved {
        std::fs::read_to_string(self.state_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    fn save(&self) {
        let s = Saved { side: self.share, session: self.host.session.clone().unwrap_or_default(), tree: self.tree.clone(), order: self.order.clone(), focus: self.focus.clone() };
        if let Ok(t) = serde_json::to_string(&s) {
            config::write(&self.state_file(), &t);
        }
    }

    // ── Updates ──

    fn kept_file(&self) -> PathBuf {
        config::state().join("kept.json")
    }
    /// Whether nothing is under way that would be lost with this process.
    fn quiet(&self) -> bool {
        // Not while the user is somewhere else: a new window would push itself in front there.
        self.window_focus
            && self.now - self.pressed > 1.0
            && matches!(self.drag, Drag::None)
            && !matches!(self.voice, Voice::Listening(_) | Voice::Writing(_))
            && self.loading.is_none()
            && self.host.quiet()
            && self.going.is_empty()
            && !self.sessions.iter().any(|s| s.shots.iter().any(|q| q.making.is_some()))
    }
    /// The last thing before the next version takes over.
    pub fn leave(&mut self) {
        self.save();
        let text = self.edit.text.clone();
        if let Some(s) = self.focused_mut() {
            s.draft = text;
        }
        // A copied text ends together with the program it was copied in.
        let clip = self.copied.take().filter(|c| *c == self.clip_text());
        let of = |s: &Session| Memory { draft: s.draft.clone(), past: s.past.clone(), seen: s.seen, direct: s.direct, made: s.shots.iter().filter(|q| q.row.is_none()).map(|q| (q.path.clone(), q.shape)).collect() };
        let k = Kept { sessions: self.sessions.iter().filter(|s| !s.gone).map(|s| (s.id().to_string(), of(s))).collect(), caret: self.edit.at, hold: self.hold.clone(), clip };
        if let Ok(t) = serde_json::to_vec(&k) {
            let _ = std::fs::create_dir_all(config::state());
            let _ = config::write_private(&self.kept_file(), &t);
        }
        self.sessions.iter_mut().filter_map(|s| s.live.as_mut()).for_each(Live::end);
    }
    /// Takes over what the version before has left.
    fn arrive(&mut self) {
        let file = self.kept_file();
        let Some(k) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Kept>(&t).ok()) else { return };
        let _ = std::fs::remove_file(file);
        for s in &mut self.sessions {
            let Some(m) = k.sessions.get(s.id()) else { continue };
            (s.draft, s.past, s.seen, s.direct) = (m.draft.clone(), m.past.clone(), m.seen, m.direct);
            s.shots = m.made.iter().map(|(p, shape)| Shot { path: p.clone(), row: None, making: None, shape: *shape, at: None, o: Spring::unit(1.0, 120.0, 1.0) }).collect();
        }
        for p in k.sessions.values().flat_map(|m| &m.made).map(|m| &m.0).chain(&k.hold) {
            self.want_picture(p);
        }
        if let Some(s) = self.focused_mut() {
            let draft = std::mem::take(&mut s.draft);
            self.edit.set(&draft);
            self.edit.at = if draft.is_char_boundary(k.caret) { k.caret } else { draft.len() };
            self.hold = k.hold;
        }
        if let Some(t) = k.clip {
            if self.clipboard().is_some_and(|c| c.set_text(t.clone()).is_ok()) {
                self.copied = Some(t);
            }
        }
    }
    /// Everything is where it belongs at once.
    pub fn settle(&mut self) {
        for s in &mut self.sessions {
            s.r.snap(s.r.goal());
            s.o.snap(s.o.t);
            s.m.snap(s.m.t);
        }
        self.arrange(true);
        self.sessions.iter_mut().for_each(|s| s.field_o.snap(s.field_o.t));
    }
    /// Whether the sessions in front stand there with their text.
    pub fn stands(&self) -> bool {
        self.known && self.sessions.iter().all(|s| s.role != Role::Big || (!s.fresh && s.screen.rows > 0))
    }

    /// The page of the break inside of its session.
    pub fn page(&self, r: &Rect) -> Rect {
        Rect::new(r.x + 10.0, r.y + HEAD - 4.0, r.w - 20.0, r.h - HEAD - 6.0)
    }
    /// How many of its own points the page has for one of the window. A narrow one shows it smaller instead of cut off.
    fn page_scale(&self, r: &Rect) -> f32 {
        (500.0 / r.w.max(1.0)).max(1.0)
    }
    fn page_size(&self, r: &Rect) -> web::Size {
        let k = self.page_scale(r);
        ((r.w * k) as u32, (r.h * k) as u32, self.scale / k)
    }
    /// Where the mouse is on the page.
    fn on_page(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let r = self.page(&self.session(web::ID)?.r.now());
        let k = self.page_scale(&r);
        Some(((x - r.x) * k, (y - r.y) * k))
    }
    fn open_pause(&mut self) {
        let at = match self.card.take() {
            Some(Card::New { at, .. }) => at,
            _ => None,
        };
        if self.pause.is_some() {
            return self.go(web::ID);
        }
        if !web::there() {
            return self.say(T::pause_needs, 5.0);
        }
        self.gen += 1;
        let size = self.page_size(&self.page(&self.stage));
        match Web::open(web::SITES[0].url, size, self.scale, false, self.gen, self.send.clone()) {
            Ok(web) => self.pause = Some(Pause { web, site: 0, tex: 0, shape: 1.0, signing: false }),
            Err(e) => return self.message(Msg::Note(e)),
        }
        self.want = Some((web::ID.into(), at));
        self.again();
    }
    fn end_pause(&mut self) {
        if let Some(p) = self.pause.take() {
            self.g.forget(p.tex);
        }
        self.again();
    }
    /// Takes the break into the list of sessions, or out of it.
    fn again(&mut self) {
        let l = self.sessions.iter().filter(|s| !s.gone && s.id() != web::ID).map(|s| s.pane.clone()).collect();
        self.panes(l);
    }
    fn on_break(&mut self, gen: u64, n: web::News) {
        let (send, next) = (self.send.clone(), self.gen + 1);
        let Some(p) = self.pause.as_mut().filter(|p| p.web.gen == gen) else { return };
        match n {
            web::News::Picture => {
                if let Some(i) = p.web.picture() {
                    p.tex = self.g.film(p.tex, i.w, i.h, &i.rgba);
                    p.shape = i.h as f32 / i.w.max(1) as f32;
                }
            }
            web::News::At(url) => p.web.url = url,
            web::News::SignedIn => {
                self.gen = next;
                match Web::open(&p.web.url.clone(), p.web.size(), self.scale, p.web.quiet, next, send) {
                    Ok(w) => (p.web, p.signing) = (w, false),
                    Err(e) => {
                        self.end_pause();
                        self.message(Msg::Note(e));
                    }
                }
            }
            web::News::Over if p.signing => {}
            web::News::Over => {
                self.end_pause();
                self.say(T::pause_over, 5.0);
            }
        }
    }

    fn panes(&mut self, mut list: Vec<Pane>) {
        self.offline = None;
        if let Some(p) = &self.pause {
            list.push(Pane { id: web::ID.into(), title: web::SITES[p.site].name.into(), ..Default::default() });
        }
        let ids: Vec<String> = list.iter().map(|p| p.id.clone()).collect();
        let mut old: Vec<Session> = std::mem::take(&mut self.sessions);
        let before: Vec<String> = old.iter().filter(|s| !s.gone).map(|s| s.id().to_string()).collect();
        let (mut changed, mut asks) = (before != ids, vec![]);
        for p in list {
            match old.iter().position(|s| s.id() == p.id && !s.gone) {
                Some(i) => {
                    let mut s = old.remove(i);
                    let (busy, asked) = (s.busy(), s.asks());
                    if s.update(p) {
                        changed = true;
                        s.read();
                    }
                    if s.asks() && !asked {
                        asks.push(s.id().to_string());
                    }
                    if s.busy() || s.asks() {
                        self.ended.retain(|e| e.0 != s.id());
                    } else if busy {
                        self.ended.push((s.id().into(), self.now + 0.6));
                    }
                    self.sessions.push(s);
                }
                None => self.sessions.push(Session::new(p)),
            }
        }
        for mut s in old {
            s.gone = true;
            s.live = None;
            s.o.t = 0.0;
            s.role = Role::Hidden;
            self.sessions.push(s);
        }
        if !asks.is_empty() {
            self.play(Sound::Asks);
            let now = self.now;
            // The question itself is on the screen a moment later.
            self.asked.extend(asks.into_iter().map(|id| (id, now + 0.6)));
        }
        // An agent that asks something wants an answer first.
        if matches!(&self.card, Some(Card::Models(id)) if self.session(id).is_none_or(Session::asks)) {
            self.card = None;
        }
        *self.running.lock().unwrap() = self.sessions.iter().filter(|s| !s.gone).filter_map(|s| Some((s.id().to_string(), s.pane.agent.clone()?))).collect();
        self.order.retain(|o| ids.contains(o));
        for i in &ids {
            if !self.order.contains(i) {
                self.order.push(i.clone());
            }
        }
        if !self.known {
            self.known = true;
            self.safe.catch_up();
            let saved = self.saved();
            if saved.session == self.host.session.clone().unwrap_or_default() {
                self.order.sort_by_key(|i| saved.order.iter().position(|o| o == i).unwrap_or(usize::MAX));
                self.tree = saved.tree;
                self.focus = saved.focus;
                self.arrive();
            }
            self.tell();
        }
        for id in self.big() {
            if !ids.contains(&id) {
                self.tree = self.tree.take().and_then(|t| t.without(&id));
            }
        }
        if let Some((id, at)) = self.want.clone() {
            if ids.contains(&id) {
                self.want = None;
                changed = true;
                match at.filter(|a| self.big().contains(&a.0)) {
                    Some((t, side)) => {
                        self.tree = self.tree.take().map(|n| n.dropped(&id, Some(&t), side));
                        self.focus_on(&id);
                    }
                    None => self.go(&id),
                }
            }
        }
        if self.tree.is_none() && !ids.is_empty() {
            let first = self.sessions.iter().find(|s| s.asks()).or(self.sessions.iter().find(|s| s.busy())).unwrap_or(&self.sessions[0]).id().to_string();
            self.tree = Some(tree::leaf(&first));
            changed = true;
        }
        let big = self.big();
        if self.focus.as_ref().is_none_or(|f| !big.contains(f)) {
            match big.first() {
                Some(f) => self.focus_on(&f.clone()),
                None => self.focus = None,
            }
        }
        if changed {
            // A question may have come or gone, and its answers need room in the text field.
            self.fold();
            self.arrange(false);
        }
        self.look();
    }

    /// A finished session counts as seen once it is in front of the user.
    fn look(&mut self) {
        if !self.window_focus {
            return;
        }
        let Some(s) = self.focused_mut().filter(|s| !s.seen) else { return };
        s.seen = true;
        if s.pane.status == Status::Done {
            let id = s.id().to_string();
            self.host.tell(&self.send, "seen", json!({"id": id}));
        }
    }

    pub fn focus_changed(&mut self) {
        // Whoever comes back may want to type right away.
        self.pressed = self.now;
        if self.window_focus {
            notify::clear();
        }
        self.look();
        self.wake();
    }

    /// Text from an input method.
    pub fn commit(&mut self, t: &str) {
        if self.card == Some(Card::Settings) {
            if self.form.at.is_some() {
                self.insert_field(t);
            }
            return;
        }
        if self.type_secret(t) {
            return;
        }
        if self.focused().is_some_and(Session::raw) {
            self.typing(t.as_bytes());
        } else {
            self.edit.insert(t);
            self.typed();
        }
    }

    pub fn focus_on(&mut self, id: &str) {
        if self.focus.as_deref() != Some(id) {
            let text = std::mem::take(&mut self.edit).text;
            if let Some(s) = self.focused_mut() {
                s.draft = text;
            }
            self.focus = Some(id.to_string());
            self.hold.clear();
            self.making = false;
            let draft = self.focused_mut().map(|s| std::mem::take(&mut s.draft)).unwrap_or_default();
            self.edit.set(&draft);
            // The folded lines still belong to the text of the session before.
            self.fold();
            self.flash(None);
        }
        self.look();
        self.wake();
    }

    /// Brings a session to the stage. A small one swaps places with the one in focus.
    pub fn go(&mut self, id: &str) {
        self.card = None;
        if !self.big().iter().any(|b| b == id) {
            match (self.focus.clone().filter(|f| self.big().contains(f)), &mut self.tree) {
                (Some(f), Some(t)) => {
                    t.swap(&f, id);
                    let (a, b) = (self.order.iter().position(|o| *o == f), self.order.iter().position(|o| o == id));
                    if let (Some(a), Some(b)) = (a, b) {
                        self.order.swap(a, b);
                    }
                }
                _ => self.tree = Some(tree::leaf(id)),
            }
        }
        self.focus_on(id);
        self.arrange(false);
        self.save();
        self.play(Sound::Session);
    }

    fn away(&mut self, id: &str) {
        if self.big().len() < 2 {
            let Some(n) = self.small().first().cloned() else { return };
            return self.go(&n);
        }
        self.tree = self.tree.take().and_then(|t| t.without(id));
        if self.focus.as_deref() == Some(id) {
            if let Some(f) = self.big().first().cloned() {
                self.focus_on(&f);
            }
        }
        self.arrange(false);
        self.save();
    }

    fn step(&mut self, d: i32) {
        let ids: Vec<String> = self.sessions.iter().filter(|s| !s.gone).map(|s| s.id().to_string()).collect();
        let Some(i) = self.focus.as_ref().and_then(|f| ids.iter().position(|i| i == f)) else { return };
        let n = (i as i32 + d).rem_euclid(ids.len() as i32) as usize;
        self.go(&ids[n].clone());
    }

    /// The next session that waits for the user.
    fn waiting(&self) -> Option<String> {
        let me = self.focus.as_deref();
        let mut l = self.sessions.iter().filter(|s| !s.gone && Some(s.id()) != me);
        l.clone().find(|s| s.asks()).or_else(|| l.find(|s| s.status() == Status::Done)).map(|s| s.id().to_string())
    }

    fn all(&mut self) {
        let ids: Vec<String> = self.order.clone();
        if ids.is_empty() {
            return;
        }
        self.tree = Some(if self.big().len() == ids.len() && ids.len() > 1 { tree::leaf(self.focus.as_deref().unwrap_or(&ids[0])) } else { tree::grid(&ids) });
        self.card = None;
        self.arrange(false);
        self.save();
    }

    /// The models that the agent of a session has.
    pub fn models_of(&self, id: &str) -> Vec<Model> {
        self.session(id).and_then(|s| models::known(s.pane.agent.as_deref()?)).map_or(vec![], |a| models::of(&self.models, a))
    }

    /// Changes the model or the effort of a session.
    fn use_model(&mut self, id: &str, to: Option<(String, String)>, effort: Option<String>) {
        let Some(i) = self.at(id) else { return };
        let s = &self.sessions[i];
        let Some(agent) = s.pane.agent.as_deref().and_then(models::known) else { return };
        if s.asks() {
            self.card = None;
            self.note = Some((self.lang.t(T::answer_first).into(), self.now + 5.0));
            return;
        }
        let used = s.uses();
        let list = models::of(&self.models, agent);
        let whole = to.is_some();
        let m = list.into_iter().find(|m| to.as_ref().map_or_else(|| models::same(m, &used.model), |t| m.id == t.0 && m.by == t.1));
        let Some(m) = m.filter(|m| !whole || !models::same(m, &used.model)) else { return };
        // The effort stays, if the new model has it. Otherwise the agent takes the one it finds right.
        let e = effort.unwrap_or(used.effort.clone());
        let e = if m.efforts.contains(&e) { e } else { String::new() };
        let s = &mut self.sessions[i];
        let new = Used { model: if whole { m.name.clone() } else { used.model.clone() }, effort: e.clone(), persistent: false, fast: used.fast && m.extras.contains(&Extra::Fast), ..used };
        let fast = new.fast;
        if whole {
            s.wanted = Some((new.clone(), s.uses()));
        }
        self.tell_agent(i, new, move |h, id| models::change(h, id, agent, &m, &e, fast, whole));
    }

    /// Turns something of the agent on or off, whichever it is not.
    fn use_extra(&mut self, id: &str, x: Extra) {
        let Some(i) = self.at(id) else { return };
        if self.sessions[i].asks() {
            self.card = None;
            self.note = Some((self.lang.t(T::answer_first).into(), self.now + 5.0));
            return;
        }
        let used = self.sessions[i].uses();
        let Some(m) = self.models_of(id).into_iter().find(|m| models::same(m, &used.model) && m.extras.contains(&x)) else { return };
        let Some(agent) = self.sessions[i].pane.agent.as_deref().and_then(models::known) else { return };
        let on = !used.has(x);
        self.tell_agent(i, used.with(x, on), move |h, id| models::turn(h, id, agent, &m, x, on));
    }

    /// Shows what was picked right away, while the agent is told.
    fn tell_agent(&mut self, i: usize, new: Used, how: impl FnOnce(&Host, &str) -> Result<(), String> + std::marker::Send + 'static) {
        let s = &mut self.sessions[i];
        s.picked = Some(new);
        s.held = s.busy();
        s.sent += 1;
        let (h, send, id, way) = (self.host.clone(), self.send.clone(), s.id().to_string(), self.host.way());
        std::thread::spawn(move || {
            let _way = way;
            if let Err(e) = how(&h, &id) {
                send(Msg::Note(e));
            } else {
                std::thread::sleep(std::time::Duration::from_secs(5));
            }
            // What the agent shows by now is what counts.
            send(Msg::Settled(id));
        });
    }

    /// Tells the server what a session would have to be started with to be as it is now. `new` says that it was just
    /// picked, so new sessions start with it too. Agents with a command of the user's own are left alone.
    fn keep_model(&self, id: &str, new: bool) {
        let Some(s) = self.session(id).filter(|s| s.pane.own.is_none()) else { return };
        let Some(agent) = s.pane.agent.as_deref().and_then(models::known) else { return };
        let u = s.used.clone().unwrap_or_default();
        let mut p = Last { effort: u.effort, ultra: u.ultra, ..Default::default() };
        if agent != "claude" {
            let Some(m) = models::of(&self.models, agent).into_iter().find(|m| models::same(m, &u.model)) else { return };
            // Codex always shows its effort. Without one, this is not the line that says what it uses.
            if agent == "codex" && p.effort.is_empty() && !m.efforts.is_empty() {
                return;
            }
            p.model = m.id;
        }
        let (h, id, with) = (self.host.clone(), id.to_string(), last::flags(agent, &p));
        std::thread::spawn(move || h.ask("with", json!({"id": id, "with": [agent, with]})));
        if new && ["codex", "hermes"].contains(&agent) {
            last::save(agent, p);
        }
    }

    // ── Places ──

    pub fn cell(&mut self, small: bool) -> (f32, f32, f32, f32) {
        let size = ((if small { 12.0 } else { self.cfg.text }) * self.scale).round();
        let (w, h, b) = self.t.cell(size, if small { 1.6 } else { 1.5 });
        (size, w, h, b)
    }
    pub fn pad(&self, r: &Rect) -> f32 {
        if self.narrow() { 16.0 } else if r.w > 900.0 { 40.0 } else { 28.0 }
    }
    /// How far the text field lies inside its session, so that its icons are in line with the text.
    pub fn inset(&self, r: &Rect) -> f32 {
        (self.pad(r) - EDGE).max(0.0)
    }
    /// Width that pictures take at the right of a large session.
    pub fn shot_width(&self, w: f32) -> f32 {
        if w >= 1000.0 { (w * 0.3).min(420.0).round() } else if w >= 560.0 { 150.0 } else { 84.0 }
    }

    /// Where a large session lies in its share of the stage.
    fn on_stage(&self, r: Rect) -> Rect {
        if self.cfg.glass.on { r.inset(G / 2.0) } else { r }
    }
    pub fn arrange(&mut self, snap: bool) {
        let (w, h) = (self.w, self.h);
        let small = self.small();
        let narrow = self.narrow();
        self.side = if small.is_empty() || narrow { 520f32.min(w - 2.0 * G) } else if w >= 2300.0 { (w * 0.4).round() } else { (w * 0.29).clamp(340.0, 580.0).round() };
        if let Some(k) = self.share.filter(|_| !small.is_empty() && !narrow) {
            // The stage keeps room to work in, and the small ones keep room for a line of text.
            self.side = (w * k).min(w - 440.0).clamp(240.0, w * 0.7).round();
        }
        self.stage = if narrow {
            Rect::new(0.0, 66.0, w, h - 66.0)
        } else if small.is_empty() {
            Rect::new(0.0, 0.0, w, h - 56.0 - 2.0 * G)
        } else {
            Rect::new(0.0, 0.0, w - self.side - G, h)
        };
        if self.cfg.glass.on && !narrow {
            // Plates of glass keep the same gap everywhere, so half of it goes around the stage and half around each.
            let s = self.stage;
            self.stage = Rect::new(G / 2.0, G / 2.0, s.w - G, if small.is_empty() { s.h } else { s.h - G });
        }
        let mut place: HashMap<String, (Rect, Role)> = HashMap::new();
        self.dividers.clear();
        if narrow {
            if let Some(f) = &self.focus {
                place.insert(f.clone(), (self.on_stage(self.stage), Role::Big));
            }
        } else if let Some(t) = &self.tree {
            let mut o = HashMap::new();
            t.place(self.stage, &mut o, &mut self.dividers, &mut vec![]);
            place.extend(o.into_iter().map(|(k, r)| (k, (self.on_stage(r), Role::Big))));
        }
        if !narrow && !small.is_empty() {
            let n = small.len();
            let room = h - 56.0 - 2.0 * G;
            let one = room / n as f32;
            let cols = if n > 1 && (self.side >= 800.0 || (one < 150.0 && self.side >= 440.0)) { 2 } else { 1 };
            let rows = n.div_ceil(cols);
            let ch = (room / rows as f32 - G).max(50.0);
            let cw = (self.side - (cols - 1) as f32 * G) / cols as f32;
            for (k, id) in small.iter().enumerate() {
                let alone = cols > 1 && k == n - 1 && n % 2 == 1;
                let r = Rect::new(w - self.side - G + (k % cols) as f32 * (cw + G), G + (k / cols) as f32 * (ch + G), if alone { self.side } else { cw }, ch);
                place.insert(id.clone(), (r, Role::Small));
            }
        }
        let wide = self.tools_width();
        let t = if narrow { Rect::new(w - G - wide, G, wide, 54.0) } else { Rect::new(w - G - wide, h - G - 56.0, wide, 56.0) };
        if snap { self.tools.snap(t) } else { self.tools.to(t) }

        let dragged = match &self.drag {
            Drag::Pane { id, .. } => Some(id.clone()),
            _ => None,
        };
        let (px, cw, chh, _) = self.cell(false);
        let (cw, chh) = (cw / self.scale, chh / self.scale);
        let _ = px;
        let mut ss = std::mem::take(&mut self.sessions);
        for s in ss.iter_mut().filter(|s| !s.gone) {
            let id = s.id().to_string();
            let Some(&(r, role)) = place.get(&id) else {
                s.role = Role::Hidden;
                s.o.t = 0.0;
                s.live = None;
                continue;
            };
            if s.role == Role::Hidden && s.o.x < 0.02 {
                s.r.snap(r);
                s.m.snap((role == Role::Small) as u8 as f32);
            } else if snap {
                s.r.snap(r);
            }
            s.r.to(r);
            s.role = role;
            s.m.t = (role == Role::Small) as u8 as f32;
            s.o.t = if dragged.as_deref() == Some(id.as_str()) { 0.35 } else { 1.0 };
            if id == web::ID {
                let size = self.page_size(&self.page(&r));
                if let Some(p) = &mut self.pause {
                    p.web.resize(size);
                }
                continue;
            }
            if role == Role::Small {
                s.live = None;
                continue;
            }
            // The live terminal always has the size it will have when the movement ends.
            let p = self.pad(&r);
            let pics = if s.shots.is_empty() { 0.0 } else { self.shot_width(r.w) + 24.0 };
            let cols = (((r.w - 2.0 * p - pics) / cw).floor() as i64).clamp(20, 400) as usize;
            let (foot, hide) = if s.raw() && s.slash == 0 { (18.0, 0) } else { (FOOT, s.hide) };
            let rows = (((r.h - HEAD - foot) / chh).floor() as i64).clamp(4, 300) as usize + hide;
            match &mut s.live {
                Some(l) if matches!(self.drag, Drag::Divider { .. } | Drag::Side { .. }) && l.size != (cols, rows) => {}
                Some(l) => {
                    if l.size != (cols, rows) {
                        l.resize(cols, rows);
                        self.sized = self.now;
                    }
                }
                None => {
                    self.gen += 1;
                    s.gen = self.gen;
                    s.fresh = true;
                    if s.screen.rows == 0 {
                        s.screen = s.source.clone();
                        s.end = s.end_of(&s.screen).unwrap_or(s.screen.last_row());
                    }
                    s.live = Live::open(&self.host, &id, s.gen, (cols, rows), self.send.clone()).ok();
                }
            }
        }
        self.sessions = ss;
        *self.small_list.lock().unwrap() = self.sessions.iter().filter(|s| s.role != Role::Big && !s.gone && s.id() != web::ID).map(|s| (s.id().to_string(), s.busy())).collect();
        self.place_field(snap);
        self.ask_id = self.sessions.iter().find(|s| s.asks() && s.role == Role::Small && !s.gone).map(|s| s.id().to_string());
        self.wake();
    }

    pub fn place_field(&mut self, snap: bool) {
        for s in &mut self.sessions {
            s.field_o.t = (self.focus.as_deref() == Some(s.id()) && !s.bare()) as u8 as f32;
        }
        let Some((r, o)) = self.focused().map(|s| (s.r.goal(), s.field_o.x)) else { return };
        let side = if self.cfg.field.frame { G } else { self.inset(&r) };
        let wide = r.w - 2.0 * side;
        // The lines have to fit the width, and the answers the height of the session, which it may only have since now.
        if std::mem::replace(&mut self.field.w.t, wide) != wide || self.above() != self.above_h {
            self.fold();
        }
        let f = Rect::new(r.x + side, r.bottom() - G - self.field_h, r.w - 2.0 * side, self.field_h);
        if snap || o < 0.02 { self.field.snap(f) } else { self.field.to(f) }
        self.rest_light();
        if snap && !self.light.busy() {
            self.light.gx.snap(self.light.gx.t);
        }
    }

    pub fn resize(&mut self, w: f32, h: f32, scale: f32) {
        (self.w, self.h, self.scale) = (w, h, scale);
        self.arrange(true);
    }

    // ── Light ──

    pub fn wake(&mut self) {
        self.awake = true;
    }
    /// Whether the light of the text field stays with what is written there.
    fn holds_light(&self) -> bool {
        self.light.power > 0.01 && !self.edit.text.is_empty()
    }
    /// As long as something stands in the text field the light stays at the caret, bright. After that it lies in the
    /// middle, dim.
    fn rest_light(&mut self) {
        let held = self.holds_light();
        self.light.calm(if held { self.light.at(0.92) } else { 0.2 });
        if !self.light.busy() {
            let w = self.field.goal().w;
            (self.light.gx.t, self.light.half.t) = if held { (56.0 + self.caret.0.t, 230.0) } else { (w / 2.0, (w * 0.42).min(460.0)) };
        }
    }
    /// The text field flares where it was touched.
    fn flash(&mut self, x: Option<f32>) {
        let w = self.field.goal().w.max(200.0);
        if self.light.power < 0.01 {
            return;
        }
        self.light.gx.snap(x.unwrap_or(w / 2.0).clamp(60.0, w - 60.0));
        self.light.half.snap(70.0);
        (self.light.gx.t, self.light.half.t) = if self.holds_light() { (56.0 + self.caret.0.t, 230.0) } else { (w / 2.0, w * 0.6) };
        self.light.flare(1.0, self.now, 0.95);
        self.wake();
    }
    /// While typing the light follows the caret.
    fn typed(&mut self) {
        let (id, text) = (self.focus.clone(), self.edit.text.trim());
        // Whoever goes on writing does not want the message to leave yet.
        self.going.retain(|g| Some(&g.id) != id.as_ref() || g.text == text);
        if text.is_empty() {
            if let Some(s) = self.focused_mut() {
                s.boosted = None;
            }
        }
        self.fold();
        if self.light.power > 0.01 {
            self.light.gx.t = 56.0 + self.caret.0.t;
            self.light.half.t = 230.0;
            self.light.flare(0.92, self.now, 0.62);
        }
        self.arrange(false);
    }

    // ── Text field ──

    pub fn field_text_width(&mut self) -> f32 {
        (self.field.goal().w - 156.0 - self.pill).max(60.0)
    }
    /// Folds the message into lines and finds the caret.
    pub fn fold(&mut self) {
        let max = self.field_text_width();
        let mut out = vec![];
        self.speech = self.with_speech();
        let text = std::mem::take(&mut self.speech.text);
        let mut start = 0;
        for para in text.split('\n') {
            let (mut a, mut x, mut gap, mut last) = (start, 0.0, None, ' ');
            for (i, c) in para.char_indices() {
                let at = start + i;
                if text::may_break(last, c) {
                    gap = Some(at);
                }
                last = c;
                let w = self.t.advance(&self.b, c, 16.0, 420);
                if x + w > max && at > a {
                    let cut = gap.filter(|g| *g > a).unwrap_or(at);
                    out.push((a, cut));
                    a = cut;
                    x = text[a..at].chars().map(|c| self.t.advance(&self.b, c, 16.0, 420)).sum();
                    gap = None;
                }
                x += w;
            }
            out.push((a, start + para.len()));
            start += para.len() + 1;
        }
        let at = self.speech.caret(self.edit.at);
        let row = out.iter().rposition(|l| l.0 <= at).unwrap_or(0);
        let (from, to) = out[row];
        let x = self.t.caret(&self.b, &text[from..to], at.clamp(from, to) - from, 16.0, 420);
        self.speech.text = text;
        self.caret.0.t = x;
        self.caret.1.t = row as f32 * 24.0;
        let show = out.len().min(8);
        self.first_line = self.first_line.min(out.len() - show).max((row + 1).saturating_sub(show)).min(row);
        self.lines = out;
        self.lines_h = 32.0 + 24.0 * show as f32;
        self.above_h = self.above();
        self.field_h = self.lines_h + self.above_h;
        self.pills = self.quick_row();
        self.pill_x.truncate(self.pills.len());
        for (i, p) in self.pills.iter().enumerate() {
            match self.pill_x.get_mut(i) {
                Some(x) => x.t = p.0,
                None => self.pill_x.push(Spring::px(p.0, 260.0, 0.9)),
            }
        }
    }
    /// The room for all that stands above the lines in the text field.
    fn above(&mut self) -> f32 {
        let mut h = if self.hold.is_empty() { 0.0 } else { 78.0 };
        if self.making {
            h += 44.0;
        }
        let ask = self.focused().and_then(Session::waiting);
        h += self.boosted_lines(ask).map_or(0.0, |l| 20.0 * l.0.len() as f32 + 18.0);
        if !self.quick_row().is_empty() {
            h += 42.0;
        }
        h + self.ask_height(self.lines_h + h)
    }
    /// Looks before each picture whether that room is still right. A question comes, changes and goes in many ways, and a
    /// session gets another size, and nothing of it may ever end up on top of the lines.
    pub fn settle_field(&mut self) {
        if self.above() != self.above_h {
            self.fold();
            self.place_field(false);
        }
    }
    /// The line above a message that was rewritten: what it says, and the width of the button that takes it back.
    pub fn boosted_lines(&mut self, ask: Option<String>) -> Option<(Vec<String>, f32)> {
        let ask = ask?;
        let button = self.t.width(&self.b, self.lang.t(T::boost_undo), 14.0, 600) + 28.0;
        let text = if ask.is_empty() { self.lang.t(T::boost_look).to_string() } else { ask };
        let mut l = self.t.wrap(&self.b, &text, (self.field.goal().w - 48.0 - button).max(80.0), 14.0, 420);
        l.truncate(4);
        Some((l, button))
    }
    /// Places answer buttons in rows: (x, row, width, text).
    pub fn flow(&mut self, o: &[(u8, String)], w: f32) -> Vec<(f32, f32, f32, String)> {
        let (mut x, mut row, mut out) = (0.0, 0.0, vec![]);
        for (_, s) in o {
            let s = self.t.fit(&self.b, s, (w - 32.0).min(420.0), 15.0, 600);
            let bw = self.t.width(&self.b, &s, 15.0, 600) + 32.0;
            if x > 0.0 && x + bw > w {
                x = 0.0;
                row += 1.0;
            }
            out.push((x, row, bw, s));
            x += bw + 8.0;
        }
        out
    }

    fn caret_at(&mut self, x: f32, y: f32) -> usize {
        let f = self.field.now();
        let top = f.bottom() - 16.0 - 24.0 * self.lines.len().min(8) as f32;
        let row = (self.first_line as f32 + ((y - top) / 24.0).floor()).clamp(0.0, self.lines.len() as f32 - 1.0) as usize;
        let (a, b) = self.lines[row];
        self.speech.back(a + self.t.nearest(&self.b, &self.speech.text[a..b], x - f.x - 56.0, 16.0, 420))
    }

    pub fn full(&self) -> bool {
        !self.edit.text.trim().is_empty() || (!self.hold.is_empty() && !self.making)
    }

    fn submit(&mut self) {
        if self.waits_for_words() {
            return;
        }
        // A command stands in the agent's box already.
        if let Some(s) = self.focused_mut().filter(|s| s.slash > 0) {
            s.slash = 2;
            return self.typing(b"\r");
        }
        let text = self.edit.text.trim().to_string();
        if !self.full() {
            return;
        }
        let now = self.now;
        if self.making {
            if !pictures::ready(&self.cfg.pictures) {
                return self.open(Card::Sources);
            }
            self.made += 1;
            let n = self.made;
            let from = self.hold.first().cloned();
            let shape = from.as_ref().and_then(|p| self.pics.get(p)?.as_ref()).map_or(SHAPES[self.shape].2, |p| p.w / p.h);
            pictures::make(n, &self.cfg, text, SHAPES[self.shape].1, from, self.send.clone());
            if let Some(s) = self.focused_mut() {
                s.shots.push(Shot { path: PathBuf::new(), row: None, making: Some(n), shape, at: None, o: Spring::unit(0.0, 120.0, 1.0) });
                s.shots.last_mut().unwrap().o.t = 1.0;
            }
            self.making = false;
        } else {
            let Some(id) = self.focus.clone() else { return };
            // Enter once more while it is being rewritten: then it goes out as it is.
            let waits = self.going.iter().position(|g| g.id == id).map(|i| self.going.remove(i)).is_some();
            if !waits && self.wants_boost(&id, &text) {
                return self.start_boost(id, text, self.hold.clone());
            }
            let hold = self.hold.clone();
            match self.say_answer(&id, &text, &hold) {
                Said::No => self.deliver(&id, &text, &text, &hold, false),
                Said::Done => {}
                Said::Later => {
                    if let Some(i) = self.at(&id) {
                        self.sessions[i].then = Some((text, hold, now));
                    }
                }
                Said::Not => return self.say(T::answer_first, 3.0),
            }
        }
        self.play(Sound::Sent);
        self.edit.set("");
        self.hold.clear();
        self.fold();
        self.flash(None);
        self.light.flare(1.1, now, 0.8);
        self.arrange(false);
    }

    /// Gives a message to a session. `typed` is what the user wrote, `text` what the agent gets, and `quick` says
    /// that it comes from a button.
    fn deliver(&mut self, id: &str, typed: &str, text: &str, hold: &[PathBuf], quick: bool) {
        let mut msg = text.to_string();
        for p in hold {
            let p = p.to_string_lossy();
            let p = if p.contains(' ') { format!("\"{p}\"") } else { p.to_string() };
            msg = if msg.is_empty() { p } else { format!("{msg} {p}") };
        }
        let (h, send, way, now) = (self.host.clone(), self.send.clone(), self.host.way(), self.now);
        let Some(i) = self.at(id) else { return };
        let s = &mut self.sessions[i];
        let (id, asks) = (id.to_string(), s.agent_asks());
        // What still stands in the agent's own box would be sent along, in front of this message.
        let wipe = match s.left.take_if(|l| !l.stuck()) {
            Some(l) if s.given.as_ref().is_none_or(|g| now - g.at > 1.0 || s.stopped > g.at) => {
                let (n, ours) = s.length(&l.text);
                if !ours && s.past.last() != Some(&l.text) {
                    s.past.push(l.text);
                }
                n
            }
            _ => 0,
        };
        s.given = Some(Given { sent: msg.clone(), typed: typed.into(), hold: hold.into(), quick, at: now });
        if !typed.is_empty() {
            s.past.push(typed.into());
        }
        s.back = 0;
        s.boosted = None;
        std::thread::spawn(move || {
            let _way = way;
            if wipe > 0 && h.ask("keys", json!({"id": id, "keys": vec!["backspace"; wipe]})).is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            // An agent that asks something takes the text as it is typed. Otherwise the server waits until the agent has
            // taken all of it before it presses Enter.
            let r = if asks { h.ask("text", json!({"id": id, "text": msg})).and_then(|_| h.ask("keys", json!({"id": id, "keys": ["enter"]}))) } else { h.ask("prompt", json!({"id": id, "text": msg})) };
            if let Err(e) = r {
                send(Msg::Note(e));
            }
        });
    }

    /// Moves a message from the agent's own box into ours. Agents put it back there when they are interrupted,
    /// and the next message would be added to it.
    fn fetch(&mut self) {
        let (now, front) = (self.now, self.window_focus);
        // The command that changes the model stands there for a moment too, and is no message.
        let Some(s) = self.focused_mut().filter(|s| front && s.live.is_some() && !s.raw() && !s.agent_asks() && s.sent == 0) else { return };
        let Some(text) = s.left.as_ref().filter(|l| !l.stuck() && now - l.since > s.patience(now)).map(|l| l.text.clone()) else { return };
        let (n, ours) = s.length(&text);
        let Some(l) = &mut s.left else { return };
        l.since = now;
        // Only the agent knows what its notes for a long text stand for.
        l.tries = if !ours && without_notes(&text) != text { u8::MAX } else { l.tries + 1 };
        if l.stuck() {
            s.end = s.end_of(&s.screen).unwrap_or(s.screen.last_row());
        } else if let Some(live) = &mut s.live {
            live.keys(&vec![0x7f; n]);
        }
    }
    /// The agent's box is empty now, so the message can come back into the text field.
    fn fetched(&mut self, id: &str, text: String) {
        let Some(i) = self.at(id) else { return };
        let s = &mut self.sessions[i];
        let given = if s.is_given(&text) { s.given.take() } else { None };
        let (typed, hold, quick) = given.map_or((text, vec![], false), |g| (g.typed, g.hold, g.quick));
        // The button is still there.
        if quick {
            return;
        }
        if !typed.is_empty() && s.past.last() != Some(&typed) {
            s.past.push(typed.clone());
        }
        if self.focus.as_deref() != Some(id) {
            if s.draft.is_empty() {
                s.draft = typed;
            }
        } else if self.edit.is_empty() && self.hold.is_empty() && !self.making {
            self.edit.set(&typed);
            self.hold = hold;
            self.fold();
            self.flash(None);
            self.arrange(false);
        }
    }

    // ── Quick commands ──

    /// The buttons above the text, as (left edge, width, text). Those that find no room stand behind the plus.
    fn quick_row(&mut self) -> Vec<(f32, f32, String)> {
        if self.cfg.quick.is_empty() || self.making || self.focused().is_none_or(|s| s.bare() || s.asks() || s.waiting().is_some()) {
            return vec![];
        }
        let (room, mut x, mut out) = (self.field.goal().w - 2.0 * EDGE, 0.0, vec![]);
        for q in self.cfg.quick.clone() {
            let label = self.t.fit(&self.b, q.label(), (room - 28.0).min(220.0), 14.0, 420);
            let w = self.t.width(&self.b, &label, 14.0, 420) + 28.0;
            if label.is_empty() || x + w > room {
                break;
            }
            out.push((x, w, label));
            x += w + 6.0;
        }
        out
    }
    /// Sends it, or only puts it into the text field to change it first.
    fn quick(&mut self, i: usize, put: bool) {
        let (Some(q), Some(id)) = (self.cfg.quick.get(i).cloned(), self.focus.clone()) else { return };
        let Some(s) = self.focused().filter(|s| !s.raw() && !q.text.trim().is_empty()) else { return };
        let written = self.edit.text.trim().to_string();
        if s.asks() {
            return self.say(T::answer_first, 4.0);
        }
        self.card = None;
        let text = q.text.trim();
        if let Some((a, b)) = text.split_once(config::SLOT) {
            if !q.send || put || written.is_empty() {
                // The caret waits where the own words belong.
                self.edit.set(&format!("{a}{written}{b}"));
                self.edit.go(a.len() + written.len(), false);
                return self.typed();
            }
            let (text, hold) = (format!("{a}{written}{b}"), std::mem::take(&mut self.hold));
            self.going.retain(|g| g.id != id);
            self.deliver(&id, &text, &text, &hold, false);
            self.edit.set("");
            self.fold();
            self.arrange(false);
        } else if !q.send || put {
            let gap = self.edit.text[..self.edit.at].chars().next_back().is_some_and(|c| !c.is_whitespace());
            self.edit.insert(&if gap { format!(" {text}") } else { text.into() });
            return self.typed();
        } else {
            self.deliver(&id, text, text, &[], true);
        }
        self.play(Sound::Sent);
        self.flash(None);
        self.light.flare(1.1, self.now, 0.8);
    }

    // ── Notifications ──

    /// Tells the desktop that an agent asks something or is done.
    fn notify(&self, id: &str, asks: bool) {
        let Some(s) = self.session(id).filter(|s| !s.gone && (s.pane.agent.is_some() || !s.requests.is_empty()) && s.asks() == asks) else { return };
        let title = self.lang.t(if asks { T::asks_you } else { T::is_done }).replace("{}", &s.name);
        let text = s.asked().filter(|_| asks).map_or(String::new(), |q| q.ask.clone());
        notify::show(notify::Notice { id: id.into(), title, text, open: self.lang.t(T::open) }, self.send.clone());
    }

    // ── Prompt Boost ──

    /// Whether what stands in the text field is being rewritten right now.
    pub fn boosting(&self) -> bool {
        self.going.iter().any(|g| self.focus.as_ref() == Some(&g.id) && g.text == self.edit.text.trim())
    }
    fn wants_boost(&self, id: &str, text: &str) -> bool {
        let Some(s) = self.session(id) else { return false };
        let Some(agent) = s.pane.agent.as_deref() else { return false };
        self.cfg.boost.on && s.boosted.is_none() && !s.asks() && !boost::plain(text) && boost::who(&self.cfg.boost).is_some() && !boost::by_itself(agent)
    }
    fn start_boost(&mut self, id: String, text: String, hold: Vec<PathBuf>) {
        self.boosts += 1;
        let about = self.session(&id).filter(|_| self.cfg.boost.context).map_or(String::new(), Session::about);
        boost::run(self.boosts, self.cfg.boost.clone(), text.clone(), about, self.send.clone());
        self.going.push(Going { n: self.boosts, id, text, hold });
        self.wake();
    }
    fn boosted(&mut self, n: u64, r: Result<boost::Out, String>) {
        let Some(g) = self.going.iter().position(|g| g.n == n).map(|i| self.going.remove(i)) else { return };
        let Some(i) = self.at(&g.id) else { return };
        let here = self.focus.as_ref() == Some(&g.id);
        let now = if here { &self.edit.text } else { &self.sessions[i].draft };
        // Changed in the meantime, or the agent asks something by now and would take it for the answer.
        if now.trim() != g.text || self.sessions[i].agent_asks() {
            return;
        }
        let new = match r {
            Ok(boost::Out::Keep) => g.text.clone(),
            Ok(boost::Out::New(t, ask)) if self.cfg.boost.review || !ask.is_empty() => {
                self.sessions[i].boosted = Some(Boosted { was: g.text, ask });
                if !here {
                    self.sessions[i].draft = t;
                    return;
                }
                self.edit.set(&t);
                self.fold();
                self.flash(None);
                return self.arrange(false);
            }
            Ok(boost::Out::New(t, _)) => t,
            Err(e) => {
                self.play(Sound::Error);
                self.note = Some((format!("{}. {e}", self.lang.t(T::boost_failed)).trim_end_matches(". ").into(), self.now + 8.0));
                g.text.clone()
            }
        };
        self.deliver(&g.id, &g.text, &new, &g.hold, false);
        self.play(Sound::Sent);
        if !here {
            return self.sessions[i].draft.clear();
        }
        self.edit.set("");
        self.hold.clear();
        self.fold();
        self.flash(None);
        self.light.flare(1.1, self.now, 0.8);
        self.arrange(false);
    }
    /// The user's own words again. They go out without another try.
    fn own_words(&mut self) {
        let Some(b) = self.focused_mut().and_then(|s| s.boosted.as_mut()) else { return };
        b.ask.clear();
        let was = std::mem::take(&mut b.was);
        self.edit.set(&was);
        self.typed();
    }

    pub fn attach(&mut self, p: PathBuf) {
        if self.hold.len() < 6 && !self.hold.contains(&p) {
            self.want_picture(&p);
            self.hold.push(p);
            self.fold();
            self.arrange(false);
        }
    }
    pub fn want_picture(&mut self, p: &Path) {
        if !self.pics.contains_key(p) {
            self.pics.insert(p.to_path_buf(), None);
            pictures::load(p.to_path_buf(), self.send.clone());
        }
    }

    fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clip.is_none() {
            self.clip = arboard::Clipboard::new().ok();
        }
        self.clip.as_mut()
    }
    pub fn clip_clear(&mut self) {
        if let Some(c) = self.clipboard() {
            let _ = c.clear();
        }
    }
    pub fn clip_text(&mut self) -> String {
        self.clipboard().and_then(|c| c.get_text().ok()).unwrap_or_default()
    }
    /// What was just selected in a terminal, if the settings want it copied right away.
    fn copy_selected(&mut self) {
        if self.cfg.copy_on_select {
            if let Some(t) = self.selected_text() {
                self.copy(t);
            }
        }
    }
    pub fn copy(&mut self, s: String) {
        if let Some(c) = self.clipboard() {
            let _ = c.set_text(s.clone());
        }
        self.copied = Some(s);
        self.note = Some((self.lang.t(T::copied).into(), self.now + 1.2));
        self.wake();
    }
    fn paste(&mut self) {
        let raw = self.focused().is_some_and(Session::raw);
        let Some(c) = self.clipboard() else { return };
        if let Ok(t) = c.get_text() {
            self.put(&t.replace("\r\n", "\n"), raw);
        } else if let Ok(i) = c.get_image() {
            pictures::save_clip(i.width, i.height, i.bytes.into_owned(), self.send.clone());
        }
    }

    /// Text from somewhere else goes into the text field, or into the terminal if that has the keys.
    fn put(&mut self, t: &str, raw: bool) {
        if !raw {
            self.edit.insert(t);
            return self.typed();
        }
        if let Some(l) = self.focused_mut().and_then(|s| s.live.as_mut()) {
            l.keys(format!("\x1b[200~{t}\x1b[201~").as_bytes());
        }
    }

    // ── Voice ──

    pub fn say(&mut self, t: T, secs: f64) {
        self.note = Some((self.lang.t(t).into(), self.now + secs));
    }

    /// The language that is spoken, as far as anybody knows.
    pub fn says(&self) -> voice::Says {
        voice::Says { chosen: lang::spoken(&self.cfg.spoken), window: self.lang }
    }

    /// The microphone button: listen, and stop listening.
    fn talk(&mut self) {
        let l = self.says();
        let by = voice::used(&self.cfg.voice, l).to_string();
        match std::mem::replace(&mut self.voice, Voice::Off) {
            Voice::Listening(r) => self.heard_all(r),
            Voice::Writing(n) => self.voice = Voice::Writing(n),
            v if by == voice::OLDER && self.cfg.voice != by && self.loading.is_none() => {
                self.voice = v;
                self.toggle(Card::Newer);
            }
            v if !voice::ready(&by, l) => {
                self.voice = v;
                self.toggle(Card::Voice);
            }
            Voice::Failed(s) => self.write_down(s),
            Voice::Off => {
                self.card = None;
                self.note = None;
                (self.hears, self.told) = (String::new(), (0, 0.0));
                let rec = if let Some(w) = voice::live(&by, l) {
                    self.heard += 1;
                    Rec::start_live(self.heard, l, w, self.send.clone())
                } else {
                    Rec::start_buffered()
                };
                match rec {
                    Some(r) => {
                        self.voice = Voice::Listening(r);
                        self.play(Sound::MicOn);
                        self.show_speech();
                    }
                    None => self.say(T::no_mic, 6.0),
                }
            }
        }
    }
    fn heard_all(&mut self, r: Rec) {
        let stopped = r.stop();
        self.play(Sound::MicOff);
        match stopped {
            Stopped::Streaming(id) => {
                self.said = None;
                self.voice = Voice::Writing(id);
            }
            Stopped::Buffered(sound) => {
                if voice::silent(&sound) {
                    self.post = None;
                    self.show_speech();
                    self.say(T::heard_nothing, 4.0);
                } else {
                    self.write_down(Arc::new(sound));
                }
            }
        }
    }
    fn write_down(&mut self, sound: Arc<Vec<u8>>) {
        self.heard += 1;
        self.said = Some(sound.clone());
        self.voice = Voice::Writing(self.heard);
        voice::write_down(self.heard, &self.cfg, self.says(), sound, self.send.clone());
    }
    fn heard(&mut self, r: Result<String, Fail>) {
        let (said, mut post) = (self.said.take(), self.post.take());
        self.voice = Voice::Off;
        (self.hears, self.told) = (String::new(), (0, 0.0));
        self.show_speech();
        let e = match r {
            Ok(t) if t.is_empty() => return self.say(T::heard_nothing, 4.0),
            Ok(t) => {
                let here = post.as_ref().is_none_or(|p| self.focus.as_ref() == Some(&p.id) || self.session(&p.id).is_none());
                if let Some(p) = post.take_if(|_| !here) {
                    return self.post_there(p, &t);
                }
                let raw = self.focused().is_some_and(Session::raw);
                let t = if raw { t } else { speech::between(self.edit.before_caret(), &t, self.edit.after_caret()) };
                self.put(&t, raw);
                // An agent that asks something by now would take it for the answer.
                if !raw && post.is_some_and(|p| self.focus == Some(p.id) && (p.asked || !self.focused().is_some_and(Session::asks))) {
                    self.submit();
                }
                return;
            }
            Err(e) => e,
        };
        self.voice = said.map_or(Voice::Off, Voice::Failed);
        self.play(Sound::Error);
        match e {
            Fail::Key => {
                self.say(T::key_wrong, 6.0);
                if let Some(a) = voice::api(&self.cfg.voice) {
                    self.open(Card::Key(a.id));
                }
            }
            Fail::Says(e) => self.note = Some((format!("{}. {e}", self.lang.t(T::not_heard)), self.now + 8.0)),
        }
    }
    fn paste_key(&mut self) {
        let id = match (&self.card, &self.form.page) {
            (Some(Card::Key(id)), _) | (Some(Card::Settings), Some(Page::Key(id))) => *id,
            _ => return,
        };
        let text = self.clip_text();
        let Some(k) = config::as_key(&text) else { return self.say(T::key_none, 4.0) };
        match config::save_key(id, k) {
            Ok(()) => {
                self.use_voice(id);
                self.say(T::key_saved, 5.0);
            }
            Err(e) => self.note = Some((e.to_string(), self.now + 6.0)),
        }
    }
    /// The message that was sent while somebody spoke is written down, and its session is not the one in front any more.
    fn post_there(&mut self, p: Post, words: &str) {
        let Some(s) = self.sessions.iter_mut().find(|s| s.id() == p.id) else { return };
        let mut e = p.was;
        if e.text != s.draft {
            e.set(&s.draft);
        }
        e.insert(&speech::between(e.before_caret(), words, e.after_caret()));
        let text = e.text.trim().to_string();
        s.draft = text.clone();
        // Here, too. So it waits there, like everything that was begun.
        if p.making || (!p.asked && Session::asks(s)) {
            return;
        }
        if self.wants_boost(&p.id, &text) {
            return self.start_boost(p.id, text, p.hold);
        }
        self.deliver(&p.id, &text, &text, &p.hold, false);
        self.play(Sound::Sent);
        if let Some(s) = self.sessions.iter_mut().find(|s| s.id() == p.id) {
            s.draft.clear();
        }
    }
    pub fn use_voice(&mut self, id: &str) {
        self.cfg.voice = id.into();
        self.cfg.save();
        if self.card == Some(Card::Settings) { self.form.page = None } else { self.card = None }
    }

    // ── What the threads report ──

    pub fn message(&mut self, m: Msg) {
        self.wake();
        match m {
            Msg::Panes(p) => self.panes(p),
            Msg::Offline(e) => {
                self.offline = Some(e);
                self.known = false;
                self.sessions.clear();
                self.tree = None;
                self.order.clear();
                self.focus = None;
            }
            Msg::Text(id, text) => {
                let (_, _, ch, _) = self.cell(true);
                let (now, words) = (self.now as f32, self.words());
                let Some(i) = self.at(&id) else { return };
                let s = &mut self.sessions[i];
                let longest = text.lines().map(|l| l.len()).max().unwrap_or(0).clamp(20, 400);
                let mut n = Screen::new(longest, 0);
                n.feed(text.as_bytes(), true);
                let first = s.source.rows == 0;
                s.source = n.beside().unwrap_or(n);
                if let Some(b) = s.source.input_box().filter(|b| b.text.is_empty()) {
                    s.mode = s.source.mode(s.pane.agent.as_deref().unwrap_or(""), &b);
                }
                let (asked, form) = (s.question.clone(), s.form);
                s.read();
                let rings = s.form && !form && !first;
                if s.small_cols > 0 {
                    let mut f = term::small(&s.source, s.small_cols, s.question.is_none());
                    let k = f.follow(&s.small, now, words && s.busy());
                    let d = (f.rows as i32 - s.small.rows as i32 + k) as f32 * ch / self.scale;
                    s.small_off.x = if d.abs() < 260.0 { s.small_off.x + d } else { 0.0 };
                    s.small = f;
                }
                if rings {
                    self.ring(&id);
                }
                if asked != self.sessions[i].question {
                    self.fold();
                    self.arrange(false);
                }
            }
            Msg::Request(r) => self.requested(*r),
            Msg::RequestGone(n) => self.request_gone(n),
            Msg::Vault(v) => self.vault_said(v),
            Msg::Frame(id, gen, w, h, bytes) => self.live_frame(id, gen, w, h, bytes),
            Msg::Place(id, gen, mut p) => {
                if let Some(s) = self.at(&id).map(|i| &mut self.sessions[i]).filter(|s| s.gen == gen) {
                    let top = |p: &crate::parts::Place| p.above as i32 - p.up as i32;
                    s.went = if p.up != s.place.up && !s.fresh { top(&p) - top(&s.place) } else { 0 };
                    if let Some(l) = p.parts.take() {
                        s.parts = l;
                    }
                    s.place = p;
                }
            }
            Msg::Ended(id, gen) => {
                if let Some(i) = self.at(&id) {
                    let s = &mut self.sessions[i];
                    if s.gen == gen {
                        s.live = None;
                        // Once more by itself; after that only when the user touches it, because
                        // another window may have taken the terminal over on purpose.
                        if s.tries == 0 {
                            s.tries = 1;
                            self.arrange(false);
                        }
                    }
                }
            }
            Msg::Runs(l) => {
                for s in &mut self.sessions {
                    s.runs = l.iter().find(|r| r.0 == s.id()).map_or(vec![], |r| r.1.clone());
                    s.runs_o.t = !s.runs.is_empty() as u8 as f32;
                }
            }
            Msg::Used(id, mut u) => {
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id() == id) {
                    // Hermes shows its model, but not the effort: the last one picked here stays.
                    let before = s.uses().effort;
                    let new = std::mem::replace(&mut s.known, true);
                    if new && !before.is_empty() && s.pane.agent.as_deref() == Some("hermes") {
                        u.effort = before;
                    }
                    s.used = Some(u);
                    if !s.held && s.sent < 2 {
                        s.picked = None;
                    }
                    self.keep_model(&id, new);
                }
            }
            Msg::Picked(id, p) => {
                if self.session(&id).is_some_and(|s| s.pane.own.is_none()) {
                    last::save("claude", p);
                }
            }
            Msg::Full(id, f) => {
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id() == id) {
                    s.full = f;
                }
            }
            Msg::Anew(id) => self.anew(&id),
            Msg::Open(id, token) => {
                self.raise = Some(token);
                if self.session(&id).is_some_and(|s| !s.gone) {
                    self.go(&id);
                }
            }
            Msg::Models => {}
            Msg::Settled(id) => {
                if let Some(s) = self.sessions.iter_mut().find(|s| s.id() == id) {
                    if !s.agent_asks() {
                        s.wanted = None;
                    }
                    s.sent = s.sent.saturating_sub(1);
                    let p = if s.held || s.sent > 0 { None } else { s.picked.take() };
                    if let (Some(p), Some(u), Some("hermes")) = (p, &mut s.used, s.pane.agent.as_deref()) {
                        u.effort = p.effort;
                        self.keep_model(&id, true);
                    }
                }
            }
            Msg::Limits(s, r) => self.found(s, r),
            Msg::Picture(p, w, h, data) => {
                let tex = self.g.add_picture(w, h, &data);
                self.pics.insert(p, Some(Pic { tex, w: w as f32, h: h as f32 }));
                self.arrange(false);
            }
            Msg::NoPicture(p) => {
                self.hold.retain(|h| *h != p);
                for s in &mut self.sessions {
                    s.shots.retain(|q| q.path != p);
                }
                self.fold();
                self.arrange(false);
            }
            Msg::Wall(n) => self.on_wall(n),
            Msg::Break(gen, n) => self.on_break(gen, n),
            Msg::Check(gen, n) => self.on_check(gen, n),
            Msg::Attach(p) => self.attach(p),
            Msg::Made(n, r) => {
                let ok = r.as_ref().ok().cloned();
                if let Some(p) = &ok {
                    self.want_picture(p);
                }
                self.play(if ok.is_some() { Sound::Picture } else { Sound::Error });
                for s in &mut self.sessions {
                    match &ok {
                        Some(p) => {
                            for q in s.shots.iter_mut().filter(|q| q.making == Some(n)) {
                                q.making = None;
                                q.path = p.clone();
                            }
                        }
                        None => s.shots.retain(|q| q.making != Some(n)),
                    }
                }
                if let Err(e) = r {
                    self.note = Some((format!("{}. {e}", self.lang.t(T::no_picture)), self.now + 6.0));
                }
                self.arrange(false);
            }
            Msg::HeardPart(n, text) => {
                // The last words come while the rest is being written down already.
                if match &self.voice {
                    Voice::Listening(r) => r.stream_id() == Some(n),
                    Voice::Writing(m) => *m == n,
                    _ => false,
                } {
                    self.hears = text;
                    self.show_speech();
                }
            }
            Msg::Learns(n, l, mb) => {
                if matches!(&self.voice, Voice::Listening(r) if r.stream_id() == Some(n)) || matches!(self.voice, Voice::Writing(m) if m == n) {
                    let name = if self.t.can(l.name()) { l.name() } else { l.english() };
                    self.note = Some((self.lang.t(T::voice_learns).replace("{}", &format!("{name}, {mb} MB")), self.now + 12.0));
                }
            }
            Msg::Heard(n, r) => {
                // Not if it was thrown away in the meantime.
                if matches!(self.voice, Voice::Writing(m) if m == n) {
                    self.heard(r);
                }
            }
            Msg::Boosted(n, r) => self.boosted(n, r),
            Msg::Loading(p) => {
                if let Some(l) = &mut self.loading {
                    l.0 = p;
                }
            }
            Msg::Installed(r) => {
                self.loading = None;
                match r {
                    Some(Ok(())) => {
                        self.cfg.voice = voice::LOCAL.into();
                        self.cfg.save();
                        self.say(T::voice_ready, 6.0);
                    }
                    Some(Err(e)) => self.note = Some((format!("{}. {e}", self.lang.t(T::voice_failed)), self.now + 8.0)),
                    None => {}
                }
            }
            Msg::Folder(f) => {
                if let Some(Card::New { cwd, .. }) = &mut self.card {
                    *cwd = f;
                } else {
                    self.open(Card::New { cwd: f, at: None });
                }
            }
            Msg::Created(id) => {
                self.has_started(&id);
                let at = self.want.take().and_then(|w| w.1);
                self.want = Some((id, at));
            }
            Msg::Agents(a) => self.agents = a,
            Msg::News(n) => {
                self.news = n;
                self.arrange(false);
            }
            Msg::Building(p) => self.built = Some(p),
            Msg::Built(Ok(())) => (self.built, self.ready) = (Some(100), true),
            Msg::Built(Err(e)) => {
                self.built = None;
                self.form.internal = update::internal();
                self.note = Some((format!("{}. {e}", self.lang.t(T::no_update)).trim_end_matches(". ").into(), self.now + 8.0));
            }
            Msg::Note(n) => self.note = Some((n, self.now + 5.0)),
        }
    }

    fn live_frame(&mut self, id: String, gen: u64, w: usize, h: usize, bytes: Vec<u8>) {
        let (_, _, ch, _) = self.cell(false);
        let ch = ch / self.scale;
        let calm = self.now - self.scrolled > 0.5 && self.now - self.sized > 0.8;
        let (now, words) = (self.now, self.words());
        let Some(i) = self.at(&id) else { return };
        let s = &mut self.sessions[i];
        if s.gen != gen {
            return;
        }
        let same = s.screen.cols == w && s.screen.rows == h && !s.fresh;
        let mut n = if same { s.screen.clone() } else { Screen::new(w, h) };
        n.feed(&bytes, false);
        // What stands there now was said before: no box and no question of the agent.
        let away = s.place.up > 0;
        let went = std::mem::take(&mut s.went);
        s.first = s.place.above.saturating_sub(s.place.up);
        let own = if away { None } else { n.input_box() };
        // The agent may not have drawn the first character yet.
        if own.as_ref().is_some_and(|b| !b.text.is_empty()) {
            self.slashed = -9.0;
        }
        let begun = now - self.slashed <= 0.5;
        let (hid, was) = (s.cut.is_some(), s.cut.is_some() && s.slash > 0);
        if s.slash > 0 && !begun && own.as_ref().is_some_and(|b| b.text.is_empty()) {
            s.slash = 0;
        }
        let raw = s.raw();
        // While a command is typed, our text field shows it, and the box itself stays out of sight here too.
        let echo = own.as_ref().filter(|b| s.slash > 0 && !s.direct && !(begun && b.text.is_empty()));
        // The spaces behind the text are not in it, but the caret stands after them.
        let typed = echo.map(|b| (b.text.clone() + &" ".repeat(b.at.saturating_sub(b.text.chars().count())), b.at));
        let begins = begun && echo.is_none() && own.is_some();
        // OpenCode's own list of models opens when one is picked here. Nobody has to see that.
        let list = s.sent > 0 && !raw && !away && !s.agent_asks() && matches!(s.pane.agent.as_deref(), Some("opencode" | "kilo")) && own.as_ref().is_none_or(|b| !b.text.is_empty()) && s.shown().rows > 0;
        if let Some(b) = own.as_ref().filter(|b| !raw && b.text.is_empty()) {
            s.mode = n.mode(s.pane.agent.as_deref().unwrap_or(""), b);
            s.foot = (b.low..b.to).map(|r| n.line(r)).collect();
        }
        let mut shift = 0;
        if same {
            shift = n.follow(&s.screen, now as f32, words && calm && !raw && !hid);
            if went != 0 {
                shift = went;
            }
        }
        let back = if away { None } else { s.look(&n, now) };
        // What was in sight until now is another picture than the one before this.
        if list || hid && !raw {
            shift = 0;
        }
        s.cut = if list {
            Some(s.shown().clone())
        } else if begins && raw && !s.direct {
            Some(n.clone())
        } else {
            echo.map(|b| n.without(b, &s.foot))
        };
        let bare = s.bare();
        let shown = s.cut.as_ref().unwrap_or(&n);
        // The rows of the box stay out of sight, so that the text goes on without a jump.
        let end = match &own {
            _ if list => s.end,
            _ if bare => h,
            _ if away => if same { s.end } else { h.saturating_sub(s.hide).max(1) },
            Some(b) if begins => b.from,
            _ if echo.is_some() => shown.last_row().max(1),
            _ => s.end_of(&n).unwrap_or(n.last_row()),
        };
        // One or two blank lines above the hidden box are only air. More of them belong to the layout of the
        // agent: cutting those would make everything jump whenever its status line comes and goes.
        let end = if bare || away || list { end } else { (0..2).fold(end, |e, _| if e > 1 && shown.blank(e - 1) { e - 1 } else { e }) };
        if same && (!bare || went != 0) {
            // On its way to a line, `glide` says where the text stands.
            let by = if s.glide.is_some() { 0 } else { shift };
            let d = (end as i32 - s.end as i32 + by) as f32 * ch;
            // A leap only slides in from the side that it came from.
            let slide = went.signum() as f32 * h as f32 * ch * 0.1;
            s.off.x = if d.abs() < h as f32 * ch * 0.7 { s.off.x + d } else { slide };
        }
        s.end = end;
        s.screen = n;
        s.fresh = false;
        if let Some(sel) = self.select.as_mut().filter(|x| x.id == id && shift != 0) {
            sel.a.0 -= shift;
            sel.b.0 -= shift;
        }
        let s = &mut self.sessions[i];
        let asked = (s.question.clone(), s.queue.clone());
        let form = s.form;
        if !away {
            s.read();
        }
        // What already stood there when the window came needs no bell.
        let rings = s.form && !form && same;
        let mut again = asked != (s.question.clone(), s.queue.clone());
        if let Some(b) = s.screen.input_box().filter(|b| !raw && !away && b.text.is_empty()) {
            // An agent that begins in the middle of its screen leaves room below, which would only grow with this.
            let rows = (b.from..b.to).take_while(|&r| !s.screen.blank(r)).count();
            if rows != s.hide && calm {
                s.hide = rows;
                again = true;
            }
        }
        again |= bare != (s.field_o.t < 0.5) && self.focus.as_deref() == Some(s.id());
        let had = !s.shots.is_empty();
        if let Some(t) = back {
            self.fetched(&id, t);
        }
        // It is gone from our field together with the command.
        if let Some((text, at)) = typed.or_else(|| (was && !begins).then(Default::default)) {
            self.echo(&id, text, at);
        }
        let new = self.find_shots(i);
        for p in new {
            self.want_picture(&p);
        }
        if had == self.sessions[i].shots.is_empty() {
            again = true;
        }
        if rings {
            self.ring(&id);
        }
        if again {
            self.fold();
            self.arrange(false);
        }
    }
    /// An agent asks something that only its screen tells.
    pub fn ring(&mut self, id: &str) {
        self.play(Sound::Asks);
        self.asked.push((id.into(), self.now + 0.6));
    }

    /// Shows in the text field what the user types into the agent's own box.
    fn echo(&mut self, id: &str, text: String, at: usize) {
        if self.focus.as_deref() != Some(id) {
            if let Some(i) = self.at(id) {
                self.sessions[i].draft = text;
            }
            return;
        }
        let at = text.char_indices().nth(at).map_or(text.len(), |c| c.0);
        if self.edit.text != text || self.edit.at != at || self.edit.mark.is_some() {
            self.edit.set(&text);
            self.edit.at = at;
            self.typed();
        }
    }

    /// Looks for picture files in the visible text and keeps each beside its line.
    fn find_shots(&mut self, i: usize) -> Vec<PathBuf> {
        let s = &mut self.sessions[i];
        if s.raw() {
            return vec![];
        }
        let cwd = s.cwd().to_string();
        let mut seen: Vec<(PathBuf, usize)> = vec![];
        for r in 0..s.end.min(s.screen.rows) {
            for p in pictures::paths_in(&s.screen.line(r), &cwd) {
                seen.retain(|q| q.0 != p);
                seen.push((p, r));
            }
        }
        let mut new = vec![];
        s.place_shots(&mut seen, self.now);
        for (p, r) in seen {
            if p.is_file() && !matches!(self.pics.get(&p), Some(None)) || !self.pics.contains_key(&p) && p.is_file() {
                s.shots.push(Shot { path: p.clone(), row: Some(r), making: None, shape: 1.5, at: None, o: Spring::unit(0.0, 120.0, 1.0) });
                new.push(p);
            }
        }
        s.shots.sort_by_key(|q| q.row.unwrap_or(usize::MAX));
        while s.shots.len() > 6 {
            s.shots.remove(0);
        }
        new
    }

    /// The agent has begun another conversation: the pictures of the one before go with it.
    fn anew(&mut self, id: &str) {
        let Some(i) = self.at(id) else { return };
        let had = !self.sessions[i].shots.is_empty();
        self.sessions[i].begin_anew(self.now);
        let live = self.sessions[i].live.is_some() && self.sessions[i].role == Role::Big;
        for p in if live { self.find_shots(i) } else { vec![] } {
            self.want_picture(&p);
        }
        if had == self.sessions[i].shots.is_empty() {
            self.fold();
            self.arrange(false);
        }
        self.wake();
    }

    // ── Doing things ──

    pub fn open(&mut self, c: Card) {
        self.card_o.snap(0.0);
        self.card_o.t = 1.0;
        self.card_scroll.snap(0.0);
        if matches!(c, Card::Limits | Card::Settings) {
            let _ = self.limits_to.send(Order::Look);
        }
        // One that was installed since the start is found without a new start.
        if matches!(c, Card::New { .. } | Card::Settings) {
            let send = self.send.clone();
            std::thread::spawn(move || send(Msg::Agents(installed())));
        }
        self.card = Some(c);
        self.play(Sound::Window);
        self.wake();
    }
    fn toggle(&mut self, c: Card) {
        if self.card.as_ref().is_some_and(|k| std::mem::discriminant(k) == std::mem::discriminant(&c)) { self.card = None } else { self.open(c) }
        self.wake();
    }
    fn folder(&self) -> String {
        self.focused().map(|s| s.cwd().to_string()).unwrap_or_else(|| config::home().to_string_lossy().into())
    }

    pub fn act(&mut self, a: Act, x: f32, y: f32) {
        match a {
            // While a command stands there, everything typed goes to the agent.
            Act::Plus | Act::Voice | Act::Models(_) | Act::Mode(_) if self.focused().is_some_and(|s| s.slash > 0) => {}
            Act::Mode(id) => {
                if self.focus.as_deref() == Some(id.as_str()) {
                    self.typing(b"\x1b[Z");
                }
            }
            Act::Nothing | Act::Field | Act::Divider(_) | Act::Lever(_) | Act::Side | Act::Shade(_) | Act::Full(_) => {}
            // The second click of a double click would send it twice.
            Act::Quick(_) if self.clicked.3 > 1 => {}
            Act::Quick(i) => {
                self.peek = false;
                self.quick(i, self.mods.shift_key())
            }
            Act::QuickPage => {
                self.open(Card::Settings);
                self.set(Act::Tab(Tab::Quick));
            }
            Act::KeepQuick => {
                let text = self.edit.text.trim().to_string();
                let i = self.cfg.quick.iter().position(|q| q.text.trim() == text).unwrap_or_else(|| {
                    self.cfg.quick.push(Quick { text, ..Default::default() });
                    self.cfg.quick.len() - 1
                });
                self.quick_changed();
                self.quick_page_of(i);
                self.edit_field(Field::Button);
            }
            Act::OwnWords => self.own_words(),
            Act::Grip(Some(id)) if !self.big().contains(&id) => self.go(&id),
            Act::Body(id) | Act::Head(id) | Act::Grip(Some(id)) => self.focus_on_and_place(&id),
            Act::Grip(None) => {}
            Act::Zoom => self.wish = Some(Wish::Zoom),
            Act::Small(id) | Act::Mark(id) => self.go(&id),
            Act::Part(id, i) => {
                let Some(s) = self.session(&id) else { return };
                if s.parts.is_empty() {
                    return self.hold_bar(&id, self.mouse.1);
                }
                let Some((_, b)) = self.bar_of(s) else { return };
                let Some(p) = b.pieces.get(i) else { return };
                let answer = p.part.and_then(|k| s.parts.get(k)).map_or(0, |q| self.stop(s, q));
                // Whoever is at the answer already wants to see its question. At the end several answers are in sight
                // at once, so only the white piece counts as the one that is there.
                let there = self.reads(s, &b) == Some(i) && self.top_of(s) == answer.min(s.place.above);
                self.seek(&id, if there { p.from.saturating_sub(1) } else { answer }, Some(p.from));
            }
            Act::Away(id) => {
                self.card = None;
                self.away(&id)
            }
            // Nothing in there gets lost.
            Act::AskClose(id) | Act::Close(id) if id == web::ID => {
                self.card = None;
                self.end_pause();
            }
            Act::AskClose(id) => self.open(Card::Sure { id, x, y }),
            Act::Pause => self.open_pause(),
            Act::Check(d) => self.check_do(d),
            Act::ViewCheck => {
                let p = self.view.as_ref().map(|v| v.path.clone());
                self.unshow();
                self.open_check(p);
            }
            Act::Site(i) if web::SITES[i].outside => browse(web::SITES[i].url),
            Act::Site(i) => {
                if let Some(p) = &mut self.pause {
                    p.site = i;
                    p.web.go(web::SITES[i].url);
                }
                self.again();
            }
            Act::WebBack => {
                if let Some(p) = &self.pause {
                    p.web.back();
                }
            }
            Act::Hush => {
                if let Some(p) = &mut self.pause {
                    p.web.hush(!p.web.quiet);
                }
            }
            Act::SignIn => {
                if let Some(p) = self.pause.as_mut().filter(|p| !p.signing) {
                    p.signing = true;
                    p.web.sign_in(self.send.clone());
                }
            }
            Act::Runs(id) => self.toggle(Card::Runs { id, x, y }),
            Act::Models(id) => {
                self.find.clear();
                if let Some(a) = self.session(&id).and_then(|s| models::known(s.pane.agent.as_deref()?)) {
                    models::load(&self.models, a, &self.send);
                    self.toggle(Card::Models(id))
                } else if let Some(s) = self.session(&id).filter(|s| s.pane.agent.is_some()) {
                    if s.asks() {
                        self.card = None;
                        self.note = Some((self.lang.t(T::answer_first).into(), self.now + 5.0));
                    } else {
                        self.card = None;
                        self.host.tell(&self.send, "prompt", json!({"id": id, "text": "/model"}));
                    }
                }
            }
            Act::Model(id, m, by) => self.use_model(&id, Some((m, by)), None),
            Act::Extra(id, x) => self.use_extra(&id, x),
            Act::Close(id) => {
                self.card = None;
                self.host.tell(&self.send, "close", json!({"id": id}));
            }
            Act::Onward(id) => self.onward(&id),
            Act::More(id) => self.more(&id),
            Act::Turn(id, to) => self.turn(&id, to),
            Act::Dismiss(id) => self.dismiss(&id),
            Act::SendNow(id) => self.send_now(&id),
            Act::TakeBack(id) => self.take_back(&id),
            Act::Answer(id, n) => self.answer(&id, n),
            Act::Send => self.submit(),
            Act::Update => {
                if let (Some(n), None) = (self.news, self.built) {
                    self.built = Some(0);
                    update::prepare(n, self.send.clone());
                }
            }
            Act::Plus => {
                if self.making {
                    self.making = false;
                    self.fold();
                    self.arrange(false);
                } else {
                    self.toggle(Card::Plus);
                }
            }
            Act::Attach => {
                self.card = None;
                pictures::choose(self.lang.t(T::attach), self.lang.t(T::no_dialog), self.send.clone());
            }
            Act::Make => {
                self.card = None;
                self.making = true;
                self.fold();
                self.arrange(false);
            }
            Act::Sources => self.toggle(Card::Sources),
            Act::Source(s) => {
                if pictures::ready(s) {
                    self.cfg.pictures = s.into();
                    self.cfg.save();
                    self.card = None;
                }
            }
            Act::Shape(i) => self.shape = i,
            Act::Drop(i) => {
                if i < self.hold.len() {
                    self.hold.remove(i);
                }
                self.fold();
                self.arrange(false);
            }
            Act::Limits => self.toggle(Card::Limits),
            Act::New => {
                let cwd = self.folder();
                self.toggle(Card::New { cwd, at: None });
            }
            Act::In(f) => {
                if let Some(Card::New { cwd, .. }) = &mut self.card {
                    *cwd = f;
                }
            }
            Act::OtherFolder => pictures::choose_folder(self.lang.t(T::other_folder), self.lang.t(T::no_dialog), self.send.clone()),
            Act::Start(_) | Act::StartOwn(_) => {
                let what = match a {
                    Act::StartOwn(i) => match self.cfg.agents.get(i) {
                        Some(o) => Start::Own { name: o.name.trim().into(), command: o.command.trim().into() },
                        None => return,
                    },
                    Act::Start(Some(k)) => match self.starts_with(AGENTS[k].0) {
                        Some(key) => Start::Keyed(AGENTS[k].1, key),
                        None => Start::Kind(AGENTS[k].1),
                    },
                    _ => Start::Shell,
                };
                let with = if let Act::Start(Some(k)) = a { Some((AGENTS[k].0, last::start(AGENTS[k].0))) } else { None };
                let Some(Card::New { cwd, at }) = self.card.take() else { return };
                self.want = Some((String::new(), at));
                self.host.create(&self.send, cwd, what, with);
            }
            Act::Settings => self.toggle(Card::Settings),
            Act::Changes | Act::Told => self.changes_do(),
            Act::Versions => browse(crate::update::PAGE),
            Act::Missing => {
                self.open(Card::Settings);
                self.set(Act::Tab(Tab::Agents));
                self.set(Act::Page(Some(Page::Missing)));
            }
            Act::ShowLimit(n) => self.show_limit(n),
            Act::Shot(p) => self.show(p),
            Act::NewAt(id, side) => {
                let cwd = self.session(&id).map_or_else(|| self.folder(), |s| s.cwd().into());
                self.open(Card::New { cwd, at: Some((id, if side == 0 { Side::Right } else { Side::Below })) });
            }
            Act::Only(id) => {
                self.card = None;
                self.tree = Some(tree::leaf(&id));
                self.focus_on(&id);
                self.arrange(false);
                self.save();
            }
            Act::All => self.all(),
            Act::Direct(id) if id == web::ID => self.card = None,
            Act::Direct(id) => {
                self.card = None;
                if let Some(i) = self.at(&id) {
                    self.sessions[i].direct = !self.sessions[i].direct;
                    self.sessions[i].fresh = true;
                    let s = &mut self.sessions[i];
                    s.end = if s.direct { s.screen.rows } else { s.end_of(&s.screen).unwrap_or(s.screen.last_row()) };
                    if s.cut.take().is_some() {
                        self.echo(&id, String::new(), 0);
                    }
                }
                self.arrange(false);
            }
            Act::Voice => self.talk(),
            Act::VoiceUse(id) => {
                if id == voice::LOCAL && !voice::ready(id, self.says()) {
                    if self.card == Some(Card::Newer) {
                        // Here one sees how far it is.
                        self.card = Some(Card::Voice);
                    }
                    // Whoever clicks once more wants it, too.
                    if self.loading.is_none() {
                        let stop = Arc::new(AtomicBool::new(false));
                        self.loading = Some((0, stop.clone()));
                        let l = self.says();
                        tiny::install(l.chosen, l.window, stop, self.send.clone());
                    }
                } else if voice::api(id).is_some() && (self.cfg.voice == id || !voice::ready(id, self.says())) {
                    // No second window over the settings: the key gets a page there.
                    if self.card == Some(Card::Settings) { self.set(Act::Page(Some(Page::Key(id)))) } else { self.open(Card::Key(id)) }
                } else {
                    self.use_voice(id);
                }
            }
            Act::VoiceKeep => {
                self.use_voice(voice::OLDER);
                self.talk();
            }
            Act::VoiceStop => {
                if let Some((_, stop)) = &self.loading {
                    stop.store(true, Relaxed);
                }
            }
            Act::KeyPage(u) => browse(u),
            Act::KeyPaste => self.paste_key(),
            Act::ViewClose => self.unshow(),
            Act::ViewInsert | Act::ViewChange => {
                if let Some(v) = &self.view {
                    let p = v.path.clone();
                    self.making = a == Act::ViewChange;
                    if self.making {
                        self.hold.clear();
                    }
                    self.attach(p);
                }
                self.unshow();
            }
            a => self.set(a),
        }
        self.wake();
    }
    fn focus_on_and_place(&mut self, id: &str) {
        if self.focus.as_deref() != Some(id) {
            self.focus_on(id);
            self.fold();
            self.arrange(false);
        }
    }

    fn show(&mut self, p: PathBuf) {
        if self.pics.get(&p).is_none_or(|p| p.is_none()) {
            return;
        }
        let from = self.sessions.iter().flat_map(|s| &s.shots).find(|q| q.path == p).and_then(|q| q.at).unwrap_or(Rect::new(self.w / 2.0, self.h / 2.0, 10.0, 10.0));
        let mut r = RectSpring::new(self.view.as_ref().map_or(from, |v| v.r.now()), 190.0, 0.92);
        r.to(self.view_place(&p));
        let mut o = Spring::unit(self.view.as_ref().map_or(0.0, |v| v.o.x), 190.0, 1.0);
        o.t = 1.0;
        self.view = Some(View { path: p, from, r, o, closing: false });
    }
    fn view_place(&self, p: &Path) -> Rect {
        let k = self.pics.get(p).and_then(|p| p.as_ref()).map_or(1.5, |p| p.w / p.h);
        let h = (self.h - 150.0).min((self.w - 80.0) / k);
        Rect::new((self.w - h * k) / 2.0, (self.h - 60.0 - h) / 2.0, h * k, h)
    }
    fn unshow(&mut self) {
        if let Some(v) = &mut self.view {
            v.closing = true;
            v.r.to(v.from);
            v.o.t = 0.0;
        }
    }
    fn leaf_through(&mut self, d: i32) {
        let Some(v) = &self.view else { return };
        let l: Vec<PathBuf> = self.sessions.iter().filter(|s| s.shots.iter().any(|q| q.path == v.path)).flat_map(|s| s.shots.iter().filter(|q| q.making.is_none()).map(|q| q.path.clone())).collect();
        if let Some(p) = l.iter().position(|p| *p == v.path).and_then(|i| l.get((i as i32 + d) as usize)).cloned() {
            self.show(p);
        }
    }

    // ── Mouse ──

    pub fn hit(&self, x: f32, y: f32) -> Option<Act> {
        self.hits.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.1.clone())
    }

    /// Row and column of the large terminal under the mouse.
    pub fn cell_under(&mut self, id: &str, x: f32, y: f32) -> Option<(i32, i32)> {
        let (_, cw, ch, _) = self.cell(false);
        let (cw, ch) = (cw / self.scale, ch / self.scale);
        let s = self.session(id)?;
        let r = s.r.now();
        let (left, top) = (r.x + self.pad(&r), self.text_top(s, ch));
        Some((((y - top) / ch).floor() as i32, ((x - left) / cw).floor() as i32))
    }
    /// Height of the first terminal row in the window.
    pub fn text_top(&self, s: &Session, ch: f32) -> f32 {
        let r = s.r.now();
        if s.bare() && s.slash > 0 {
            return r.bottom() - 16.0 - s.end as f32 * ch;
        }
        if s.bare() {
            return r.y + HEAD + 4.0 + s.off.x + s.behind() * ch;
        }
        self.text_end(s) - s.end as f32 * ch + s.off.x + s.behind() * ch
    }
    /// Where the text of a large session ends: above the text field, or above its answers.
    pub fn text_end(&self, s: &Session) -> f32 {
        let (k, alone) = (s.field_o.x.clamp(0.0, 1.0), s.below.max(20.0));
        s.r.now().bottom() - alone - (self.field.now().h + G + 22.0 - alone) * k
    }

    pub fn moved(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        self.wake();
        let web = matches!(self.drag, Drag::Web) || matches!(self.drag, Drag::None) && self.card.is_none() && self.hit(x, y) == Some(Act::Web);
        if let (true, Some((x, y)), Some(p)) = (web, self.on_page(x, y), &mut self.pause) {
            p.web.mouse(Mouse::Move, x, y);
        }
        match &self.drag {
            Drag::Press { act, x: x0, y: y0, right } if (x - x0).hypot(y - y0) > 5.0 => {
                let (act, right, x0, y0) = (act.clone(), *right, *x0, *y0);
                self.begin(act, right, x0, y0);
                if !matches!(self.drag, Drag::None | Drag::Press { .. }) {
                    self.moved(x, y);
                }
            }
            Drag::Pane { id, .. } => {
                let id = id.clone();
                self.target = self.aim(&id, x, y);
                if let Some(t) = self.target.clone() {
                    let mut o = HashMap::new();
                    let tree = self.tree.clone().map_or(tree::leaf(&id), |n| n.dropped(&id, t.0.as_deref(), t.1));
                    tree.place(self.stage, &mut o, &mut vec![], &mut vec![]);
                    if let Some(r) = o.get(&id) {
                        let r = if self.cfg.glass.on { self.on_stage(*r) } else { Rect::new(r.x + 8.0, r.y + G, r.w - 16.0, r.h - 2.0 * G) };
                        if self.place_o.x < 0.03 { self.place.snap(r) } else { self.place.to(r) }
                    }
                }
                self.place_o.t = self.target.is_some() as u8 as f32;
                if let Some(g) = &mut self.ghost {
                    (g.x.t, g.y.t) = (x, y);
                }
            }
            Drag::Shot { .. } => {
                if let Some(g) = &mut self.ghost {
                    (g.x.t, g.y.t) = (x, y);
                }
            }
            Drag::Bar(id) => {
                let id = id.clone();
                self.hold_bar(&id, y);
            }
            Drag::Divider { d, x: x0, y: y0, a, b, sum } => {
                let by = (if d.across { x - x0 } else { y - y0 }) / d.total * sum;
                let m = sum * 0.14;
                let v = (a + by).clamp(m.min(*a), a + b - m.min(*b));
                let (d, rest) = (d.clone(), a + b - v);
                if let Some(t) = &mut self.tree {
                    t.shares(&d, Some((v, rest)));
                }
                self.arrange(true);
            }
            Drag::Side { x: x0, side } => {
                self.share = Some((side + x0 - x) / self.w.max(1.0));
                self.arrange(true);
                // So that the hand can turn around at once at the end of the way.
                self.share = Some(self.side / self.w.max(1.0));
            }
            Drag::Shade(all) => self.shade_to(*all, x, y),
            Drag::CheckCut | Drag::CheckTime | Drag::CheckMove { .. } => self.check_drag(x, y),
            Drag::Select => {
                let Some(id) = self.select.as_ref().map(|s| s.id.clone()) else { return };
                if let (Some(c), Some(s)) = (self.cell_under(&id, x, y), &mut self.select) {
                    s.b = c;
                }
            }
            Drag::Field => {
                let at = self.caret_at(x, y);
                self.edit.go(at, true);
                self.fold();
            }
            Drag::Quick { i, by } => {
                let (mut i, by) = (*i, *by);
                let left = (x - by).max(0.0);
                // It takes the place of a neighbour once it covers half of it.
                loop {
                    let half = |j: usize| self.pills.get(j).map(|p| p.0 + p.1 * 0.5);
                    let to = match (half(i + 1), i.checked_sub(1).and_then(half)) {
                        (Some(m), _) if left + self.pills[i].1 > m => i + 1,
                        (_, Some(m)) if left < m => i - 1,
                        _ => break,
                    };
                    self.cfg.quick.swap(i, to);
                    self.pill_x.swap(i, to);
                    self.fold();
                    i = to;
                    if i >= self.pills.len() {
                        self.drag = Drag::None;
                        return;
                    }
                }
                self.pill_x[i].snap(left);
                self.drag = Drag::Quick { i, by };
            }
            Drag::Tool { t, by } => {
                let (t, by) = (*t, *by);
                self.move_tool(t, x - by);
            }
            Drag::Slide(s) => self.slide_to(*s, x),
            Drag::Lever => self.lever.pull(x),
            Drag::Input => {
                if let Some(f) = self.form.at.clone() {
                    let at = self.caret_in(&f, x);
                    self.form.edit.go(at, true);
                }
            }
            _ => {}
        }
    }

    fn begin(&mut self, act: Act, right: bool, x: f32, y: f32) {
        if !right && self.lift_tool(&act, x, y) {
            return;
        }
        match act {
            Act::Small(id) => self.lift(id, true, x, y),
            Act::Head(id) => self.lift(id, false, x, y),
            // The whole line at the top of a session moves the session. Only a single one leaves nothing to sort.
            Act::Grip(Some(id)) if right || self.sessions.iter().filter(|s| !s.gone).count() > 1 => {
                let small = !self.big().contains(&id);
                self.lift(id, small, x, y)
            }
            Act::Grip(_) if !right => {
                // From here on the desktop has the mouse, and nobody says when the button is let go.
                self.drag = Drag::None;
                self.wish = Some(Wish::Move);
            }
            Act::Body(id) if right => self.lift(id, false, x, y),
            Act::Part(id, _) if !right => self.drag = Drag::Bar(id),
            Act::Quick(i) if !right && i < self.pills.len() => {
                self.drag = Drag::Quick { i, by: x - self.pills[i].0 };
            }
            Act::Shot(path) if !right => {
                let k = |v| Spring::px(v, 420.0, 0.9);
                self.ghost = Some(Ghost { id: None, path: Some(path.clone()), x: k(x), y: k(y) });
                self.drag = Drag::Shot { path };
            }
            _ => {}
        }
    }
    fn lift(&mut self, id: String, small: bool, x: f32, y: f32) {
        self.card = None;
        self.select = None;
        let k = |v| Spring::px(v, 420.0, 0.9);
        self.ghost = Some(Ghost { id: Some(id.clone()), path: None, x: k(x), y: k(y) });
        self.drag = Drag::Pane { id, small };
        self.arrange(false);
    }

    fn aim(&self, id: &str, x: f32, y: f32) -> Option<Target> {
        let f = self.stage;
        if self.narrow() || !f.has(x, y) {
            return None;
        }
        let big = self.big();
        if big.len() > 1 && !(big.len() == 2 && big.iter().any(|b| b == id)) {
            let k = 22.0;
            let edge = if x < f.x + k {
                Some(Side::Left)
            } else if x > f.right() - k {
                Some(Side::Right)
            } else if y < f.y + k {
                Some(Side::Above)
            } else if y > f.bottom() - k {
                Some(Side::Below)
            } else {
                None
            };
            if let Some(s) = edge {
                return Some((None, s));
            }
        }
        let t = self.sessions.iter().find(|s| s.role == Role::Big && s.r.goal().has(x, y))?;
        if t.id() == id {
            return None;
        }
        let r = t.r.goal();
        let (u, v) = ((x - r.x) / r.w, (y - r.y) / r.h);
        let d = [(u, Side::Left), (1.0 - u, Side::Right), (v, Side::Above), (1.0 - v, Side::Below)];
        let m = d.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
        Some((Some(t.id().to_string()), if m.0 > 0.32 { Side::Swap } else { m.1 }))
    }

    pub fn press(&mut self, right: bool) {
        let (x, y) = self.mouse;
        let act = self.hit(x, y);
        self.wake();
        let inside = self.card.is_some() && self.card_r.has(x, y);
        if self.card.is_some() && !inside {
            let keep = matches!(act, Some(Act::Plus | Act::Sources | Act::Voice | Act::Limits | Act::New | Act::Settings));
            // While one arranges the bar, its page stays open beside it.
            let keep = keep || self.card == Some(Card::Settings) && self.form.tab == Tab::Tools && self.on_tools(x, y);
            if !keep {
                self.card = None;
            }
        }
        if self.form.at.is_some() && !matches!(&act, Some(Act::Input(f)) if self.form.at.as_ref() == Some(f)) {
            self.leave_field();
        }
        let twice = self.now - self.clicked.0 < 0.35 && (x - self.clicked.1).hypot(y - self.clicked.2) < 5.0;
        // The first click may have set the sessions in motion, so what is under the mouse now does not count.
        if let Some(focus) = self.gripped.take().filter(|_| twice && !right) {
            self.clicked.0 = -9.0;
            if let Some(id) = focus.filter(|id| !self.big().contains(id)) {
                self.go(&id);
            }
            self.wish = Some(Wish::Zoom);
            return;
        }
        let Some(act) = act else { return };
        self.clicked = (self.now, x, y, if twice { self.clicked.3 + 1 } else { 1 });
        if !right {
            match &act {
                Act::Grip(_) => self.gripped = Some(self.focus.clone()),
                Act::Slide(s) => {
                    self.drag = Drag::Slide(*s);
                    return self.slide_to(*s, x);
                }
                Act::Side => {
                    if twice {
                        self.share = None;
                        self.arrange(false);
                        self.save();
                    } else {
                        self.drag = Drag::Side { x, side: self.side };
                    }
                    return;
                }
                Act::Shade(all) => {
                    self.drag = Drag::Shade(*all);
                    return self.shade_to(*all, x, y);
                }
                Act::Lever(_) => {
                    self.drag = Drag::Lever;
                    return self.lever.grab(x);
                }
                Act::Input(f) => {
                    if self.form.at.as_ref() != Some(f) {
                        self.edit_field(f.clone());
                    }
                    let at = self.caret_in(f, x);
                    if twice { self.form.edit.all() } else { self.form.edit.go(at, self.mods.shift_key()) }
                    self.drag = Drag::Input;
                    return;
                }
                Act::Field => {
                    let at = self.caret_at(x, y);
                    if twice { self.edit.all() } else { self.edit.go(at, self.mods.shift_key()) }
                    self.fold();
                    self.flash(Some(x - self.field.now().x));
                    self.drag = Drag::Field;
                    return;
                }
                Act::Divider(i) => {
                    let (Some(d), Some(t)) = (self.dividers.get(*i).cloned(), &mut self.tree) else { return };
                    let (a, b, sum) = t.shares(&d, None);
                    if twice {
                        t.shares(&d, Some(((a + b) / 2.0, (a + b) / 2.0)));
                        self.arrange(false);
                    } else {
                        self.drag = Drag::Divider { d, x, y, a, b, sum };
                    }
                    return;
                }
                Act::Check(d) => {
                    if let Some(g) = self.check_press(d, twice) {
                        self.drag = g;
                        return;
                    }
                }
                Act::Web => {
                    self.focus_on_and_place(web::ID);
                    let n = self.clicked.3;
                    if let (Some((x, y)), Some(p)) = (self.on_page(x, y), &mut self.pause) {
                        p.web.mouse(Mouse::Down(n), x, y);
                        self.drag = Drag::Web;
                    }
                    return;
                }
                Act::Body(id) if id == web::ID => return self.focus_on_and_place(web::ID),
                Act::Body(id) => {
                    let id = id.clone();
                    self.focus_on_and_place(&id);
                    self.revive();
                    if let Some(c) = self.cell_under(&id, x, y) {
                        let mut s = Select { id: id.clone(), a: c, b: c, done: false };
                        if twice {
                            if let Some(t) = self.session(&id).filter(|s| c.0 >= 0 && (c.0 as usize) < s.screen.rows) {
                                let row = t.shown().row(c.0 as usize);
                                let word = |i: i32| i >= 0 && (i as usize) < row.len() && !(row[i as usize].c.is_whitespace() || "()[]{}\"'`│,;".contains(row[i as usize].c));
                                let whole = self.clicked.3 > 2;
                                while if whole { s.a.1 > 0 } else { word(s.a.1 - 1) } {
                                    s.a.1 -= 1;
                                }
                                while if whole { s.b.1 < row.len() as i32 } else { word(s.b.1 + 1) } {
                                    s.b.1 += 1;
                                }
                            }
                            s.b.1 += 1;
                            s.done = true;
                        }
                        self.select = Some(s);
                        self.drag = if twice { Drag::None } else { Drag::Select };
                        if twice {
                            self.copy_selected();
                        }
                    }
                    return;
                }
                _ => {}
            }
        }
        self.drag = Drag::Press { act, x, y, right };
    }

    pub fn release(&mut self) {
        let (x, y) = self.mouse;
        self.wake();
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Press { act, right, .. } => {
                if right {
                    if self.on_tools(x, y) {
                        self.open(Card::Settings);
                        return self.set(Act::Tab(Tab::Tools));
                    }
                    let id = match act {
                        Act::Small(id) | Act::Head(id) | Act::Body(id) | Act::Mark(id) | Act::Grip(Some(id)) => id,
                        Act::Voice => return self.open(Card::Voice),
                        Act::Quick(i) => return self.quick_page_of(i),
                        _ => return,
                    };
                    self.open(Card::Menu { id, x, y });
                } else if self.hit(x, y).as_ref() == Some(&act) {
                    if !matches!(act, Act::Nothing | Act::Send | Act::Small(_) | Act::Head(_) | Act::Mark(_) | Act::Grip(_)) {
                        self.play(Sound::Button);
                    }
                    self.act(act, x, y);
                }
            }
            Drag::Pane { id, small } => {
                self.ghost = None;
                self.place_o.t = 0.0;
                match self.target.take() {
                    Some((t, side)) => {
                        if let (Some(t), Side::Swap, true) = (&t, side, small) {
                            let (a, b) = (self.order.iter().position(|o| o == t), self.order.iter().position(|o| *o == id));
                            if let (Some(a), Some(b)) = (a, b) {
                                self.order.swap(a, b);
                            }
                        }
                        self.tree = Some(self.tree.take().map_or(tree::leaf(&id), |n| n.dropped(&id, t.as_deref(), side)));
                        self.focus_on(&id);
                        self.fold();
                        self.arrange(false);
                        self.save();
                        self.play(Sound::Session);
                    }
                    None if !small && x > self.stage.right() => {
                        self.away(&id);
                        self.arrange(false);
                    }
                    None => self.arrange(false),
                }
            }
            Drag::Divider { .. } | Drag::Side { .. } => {
                self.arrange(false);
                self.save();
            }
            Drag::Web => {
                let n = self.clicked.3;
                if let (Some((x, y)), Some(p)) = (self.on_page(x, y), &mut self.pause) {
                    p.web.mouse(Mouse::Up(n), x, y);
                }
            }
            Drag::Select => {
                if let Some(s) = &mut self.select {
                    s.done = true;
                    let (id, at, one) = (s.id.clone(), s.a, s.a == s.b);
                    // A hand that shakes a little still clicks.
                    let still = (x - self.clicked.1).hypot(y - self.clicked.2) < 6.0;
                    if one || still && self.link_at(&id, at).is_some() {
                        self.select = None;
                        self.follow_link(&id, at);
                    }
                }
                self.copy_selected();
            }
            Drag::Quick { .. } => {
                self.fold();
                self.cfg.save();
            }
            Drag::Tool { .. } => self.cfg.save(),
            Drag::Slide(s) => self.slid(s),
            Drag::Shade(_) => self.cfg.save(),
            Drag::Lever => self.lever.let_go(self.now),
            Drag::Shot { path } => {
                self.ghost = None;
                let over = self.sessions.iter().find(|s| s.role != Role::Hidden && s.r.goal().has(x, y)).map(|s| s.id().to_string());
                if let Some(id) = over {
                    if self.focus.as_deref() != Some(&id) {
                        self.go(&id);
                    }
                    self.attach(path);
                }
            }
            _ => {}
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        let s = self.select.as_ref()?;
        let t = self.session(&s.id)?.shown();
        let (a, b) = if s.a <= s.b { (s.a, s.b) } else { (s.b, s.a) };
        let mut out = vec![];
        for r in a.0.max(0)..=b.0.min(t.rows as i32 - 1) {
            let row = t.row(r as usize);
            let from = if r == a.0 { a.1.clamp(0, t.cols as i32) as usize } else { 0 };
            let to = if r == b.0 { b.1.clamp(0, t.cols as i32) as usize } else { t.cols };
            let l: String = row[from.min(to)..to].iter().filter(|c| c.at & term::TAIL == 0).map(|c| c.c).collect();
            out.push(l.trim_end().to_string());
        }
        let t = out.join("\n");
        (!t.trim().is_empty()).then_some(t)
    }

    /// The bar beside a session: where it is, and its pieces.
    pub fn bar_of(&self, s: &Session) -> Option<(Rect, Bar)> {
        if s.role != Role::Big || s.place.above == 0 {
            return None;
        }
        let r = s.r.now();
        let field = !s.bare() && self.focus.as_deref() == Some(s.id());
        let (y, low) = (r.y + HEAD + 12.0, if field { self.field.now().y - 16.0 } else { r.bottom() - 24.0 });
        if low - y < 80.0 {
            return None;
        }
        let b = Bar::new(y, low - y, s.place.above + s.end.max(1), &s.parts);
        Some((Rect::new(r.right() - if self.narrow() { 9.0 } else { 14.0 }, y, 0.0, low - y), b))
    }
    /// Whether the mouse is close enough to the bar to bring it out, or holds it.
    fn near_bar(&self, s: &Session, at: Rect) -> bool {
        const NEAR: f32 = 72.0;
        let ((x, y), right) = (self.mouse, s.r.now().right() + G);
        match &self.drag {
            Drag::Bar(id) => id == s.id(),
            Drag::None | Drag::Press { .. } => self.card.is_none() && Rect::new(at.x - NEAR, at.y - 24.0, right - at.x + NEAR, at.h + 48.0).has(x, y),
            _ => false,
        }
    }
    /// The piece of the bar that is being read, or the one that was asked for as long as nobody goes on from there.
    pub fn reads(&self, s: &Session, b: &Bar) -> Option<usize> {
        let top = self.top_of(s);
        b.at(s.pick.filter(|p| p.1 == top).map_or_else(|| crate::parts::read(top, s.place.above, s.end.max(1)) as usize, |p| p.0))
    }
    /// The line to show for a question and its answer: both if there is room, otherwise the answer.
    fn stop(&self, s: &Session, p: &Part) -> usize {
        if p.1 - p.0 <= s.end / 3 { p.0 } else { p.1 }.saturating_sub(1)
    }
    /// The first line in sight, or the one that it is about to be: quick steps do not wait for each other.
    fn top_of(&self, s: &Session) -> usize {
        s.aim.filter(|_| s.glide.is_some() || self.now - self.scrolled < 0.4).map_or(s.place.above.saturating_sub(s.place.up), |a| a.min(s.place.above))
    }
    /// Glides to this line. `pick` is the line that was asked for, if it is another one.
    fn seek(&mut self, id: &str, line: usize, pick: Option<usize>) {
        self.scrolled = self.now;
        self.wheel = 0.0;
        if let Some(s) = self.at(id).map(|i| &mut self.sessions[i]) {
            let to = line.min(s.place.above);
            s.off.t = 0.0;
            // The end stays the end, also when more is written meanwhile.
            s.aim = Some(if to == s.place.above { usize::MAX } else { to });
            s.pick = pick.map(|l| (l, to));
            let mut g = s.glide.unwrap_or(Spring::px(s.first as f32, 210.0, 1.0));
            g.t = to as f32;
            // Of a long way only the last bit is there to see, so that every way takes the same short time.
            let far = s.end.max(1) as f32 * 1.5;
            g.x = g.x.clamp(g.t - far, g.t + far);
            s.glide = Some(g);
        }
        self.wake();
    }
    /// Goes to the place at this height of the bar. What is under the mouse is what one reads then, so the white piece
    /// is always the one that the mouse holds.
    fn hold_bar(&mut self, id: &str, y: f32) {
        let Some(s) = self.session(id) else { return };
        let Some((_, b)) = self.bar_of(s) else { return };
        let l = b.line(y);
        let to = crate::parts::top(l, s.place.above, s.end.max(1));
        self.seek(id, to, Some(l as usize));
    }
    /// Goes to the answer before or after this one, and after the last one to the end.
    fn leap(&mut self, id: &str, d: i32) {
        let Some(s) = self.session(id).filter(|s| s.place.above > 0) else { return };
        let top = self.top_of(s);
        let mut stops = s.parts.iter().map(|p| (self.stop(s, p), Some(p.0)));
        let (to, pick) = if d < 0 { stops.rfind(|l| l.0 < top).unwrap_or((0, None)) } else { stops.find(|l| l.0 > top).unwrap_or((s.place.above, None)) };
        self.seek(id, to, pick);
    }
    /// Moves by almost a whole screen. Returns false if there is nothing above it.
    fn leaf(&mut self, d: i32) -> bool {
        let Some(s) = self.focused().filter(|s| s.place.above > 0) else { return false };
        let (id, by) = (s.id().to_string(), s.end.saturating_sub(3).max(1) as i32);
        let top = (self.top_of(s) as i32 + d * by).max(0);
        self.seek(&id, top as usize, None);
        true
    }

    pub fn scroll(&mut self, dy: f32, lines: bool) {
        let (x, y) = self.mouse;
        if self.card.is_some() && self.card_r.has(x, y) {
            // A list that is being scrolled does not catch on the lever when it comes by.
            if self.now - self.rolled > 0.4 && matches!(self.hit(x, y), Some(Act::Lever(_))) {
                self.lever.turn(if lines { dy } else { dy / 40.0 }, self.now);
                return self.wake();
            }
            self.rolled = self.now;
            let s = &mut self.card_scroll;
            // A wheel glides from notch to notch, a touchpad is followed at once.
            if lines { s.t -= dy * 64.0 } else { s.snap(s.t - dy) }
            return self.wake();
        }
        if self.check.is_some() {
            return self.check_scroll(dy, lines);
        }
        if self.ask_scroll(dy, lines) {
            return;
        }
        if self.hit(x, y) == Some(Act::Web) {
            if let (Some((x, y)), Some(p)) = (self.on_page(x, y), &self.pause) {
                p.web.scroll(x, y, 0.0, -dy * if lines { 120.0 } else { 1.0 });
            }
            return;
        }
        let (_, _, ch, _) = self.cell(false);
        let ch = ch / self.scale;
        self.wheel += if lines { dy * 3.0 } else { dy / ch };
        let n = self.wheel.trunc();
        if let Some(Act::Part(id, _)) = self.hit(x, y) {
            // Over the bar it goes through the text as well, from piece to piece without a step between them.
            if let Some(top) = self.session(&id).map(|s| self.top_of(s)).filter(|_| n != 0.0) {
                let rest = self.wheel - n;
                self.seek(&id, (top as f32 - n).max(0.0) as usize, None);
                self.wheel = rest;
            }
            return;
        }
        if let Some(s) = self.sessions.iter_mut().find(|s| s.role == Role::Big && s.place.above > 0 && s.r.now().has(x, y)) {
            if if dy > 0.0 { s.place.up >= s.place.above } else { s.place.up == 0 } {
                (self.wheel, s.off.t) = (0.0, 0.0);
                return;
            }
            self.scrolled = self.now;
            s.halt(ch);
            if !lines {
                // The text stays under the fingers. What is less than a line waits in `off`.
                s.off.x += dy;
                s.off.t = (self.wheel - n) * ch;
                self.awake = true;
            }
        }
        if n == 0.0 {
            return;
        }
        self.wheel -= n;
        let Some(id) = self.sessions.iter().find(|s| s.role == Role::Big && s.r.now().has(x, y)).map(|s| s.id().to_string()) else { return };
        let Some((r, c)) = self.cell_under(&id, x, y) else { return };
        self.scrolled = self.now;
        if let Some(i) = self.at(&id) {
            let s = &mut self.sessions[i];
            let (r, c) = (r.clamp(0, s.end.max(1) as i32 - 1), c.clamp(0, s.screen.cols.max(1) as i32 - 1));
            if let Some(l) = &mut s.live {
                l.scroll(n > 0.0, n.abs() as u16, c as u16, r as u16);
            }
        }
    }

    // ── Keys ──

    pub fn key(&mut self, key: &Key, plain: &Key, digit: Option<u8>, text: Option<&str>) {
        self.wake();
        self.pressed = self.now;
        let m = self.mods;
        let (ctrl, alt, shift) = (m.control_key(), m.alt_key(), m.shift_key());
        let named = if let Key::Named(n) = key { Some(*n) } else { None };
        let letter = if let Key::Character(c) = plain { c.chars().next().map(|c| c.to_ascii_lowercase()) } else { None };
        if cfg!(target_os = "macos") && m.super_key() {
            // The command key does what Ctrl does elsewhere, but never reaches a terminal as such.
            let field = self.card == Some(Card::Settings) || !self.focused().is_some_and(Session::raw);
            let ours = match letter {
                Some('c') => self.select.is_some() || self.edit.picked().is_some() || self.form.at.is_some(),
                Some('v') => true,
                Some('a' | 'x') => field,
                _ => field && (digit.is_some() || matches!(named, Some(NamedKey::Enter | NamedKey::Backspace))),
            };
            if ours {
                let clip = matches!(letter, Some('c' | 'v'));
                self.mods = ModifiersState::CONTROL | if clip { ModifiersState::SHIFT } else { ModifiersState::empty() };
                self.key(key, plain, digit, None);
                self.mods = m;
            }
            return;
        }
        if self.check.as_ref().is_some_and(|c| !c.closing) {
            return self.check_key(key, digit);
        }
        if self.view.is_some() {
            match named {
                Some(NamedKey::Escape) => self.unshow(),
                Some(NamedKey::ArrowRight) => self.leaf_through(1),
                Some(NamedKey::ArrowLeft) => self.leaf_through(-1),
                _ => {}
            }
            return;
        }
        if self.card == Some(Card::Settings) {
            return match named {
                _ if self.form.at.is_some() => self.field_key(key, letter, text),
                Some(NamedKey::Escape) if self.form.page.is_some() => self.set(Act::Page(self.form.from.clone())),
                Some(NamedKey::Escape) => self.card = None,
                _ if ctrl && letter == Some('v') => self.paste_key(),
                _ => {}
            };
        }
        if named == Some(NamedKey::Escape) && (self.card.is_some() || self.making || !matches!(self.drag, Drag::None)) {
            if matches!(self.drag, Drag::Pane { .. }) {
                self.drag = Drag::None;
                self.ghost = None;
                self.target = None;
                self.place_o.t = 0.0;
            } else if self.card.is_some() {
                self.card = None;
            } else {
                self.making = false;
                self.fold();
            }
            return self.arrange(false);
        }
        if ctrl && letter == Some('v') && matches!(self.card, Some(Card::Key(_))) {
            return self.paste_key();
        }
        // While the models are open, letters look for one.
        if let Some(Card::Models(id)) = self.card.clone().filter(|_| !ctrl && !alt) {
            if named == Some(NamedKey::Enter) && !self.find.is_empty() {
                let first = self.card_rows(&Card::Models(id)).into_iter().find_map(|r| if let crate::view::Row::Item { act, .. } = r { Some(act) } else { None });
                self.card = None;
                return if let Some(a) = first { self.act(a, 0.0, 0.0) };
            }
            if named == Some(NamedKey::Backspace) {
                self.find.pop();
            } else if let Some(t) = text.filter(|t| !t.chars().any(char::is_control)) {
                self.find.push_str(t);
            }
            self.card_scroll.snap(0.0);
            return;
        }
        let raw = self.focused().is_some_and(Session::raw);
        if !raw && self.card.is_none() && !matches!(self.voice, Voice::Off) {
            if named == Some(NamedKey::Escape) {
                match std::mem::replace(&mut self.voice, Voice::Off) {
                    Voice::Listening(r) => {
                        r.cancel();
                        self.play(Sound::MicOff);
                    }
                    Voice::Writing(n) => voice::cancel_live(n),
                    _ => {}
                }
                (self.said, self.post) = (None, None);
                self.note = None;
                (self.hears, self.told) = (String::new(), (0, 0.0));
                return self.show_speech();
            }
            if named == Some(NamedKey::Enter) && !shift && !ctrl {
                match self.voice {
                    Voice::Listening(_) => return self.talk(),
                    // Once more: then it goes out as soon as it is written down.
                    Voice::Writing(_) => return self.submit(),
                    _ => {}
                }
            }
        }
        if !raw && self.card.is_none() && named == Some(NamedKey::Escape) && self.boosting() {
            let id = self.focus.clone();
            return self.going.retain(|g| Some(&g.id) != id.as_ref());
        }
        // A terminal gets Alt V itself, unless it ends the listening.
        if alt && !ctrl && letter == Some('v') && (!raw || matches!(self.voice, Voice::Listening(_))) {
            return self.talk();
        }
        if alt && !ctrl {
            if let Some(d) = digit {
                if d == 0 {
                    return self.all();
                }
                let id = self.sessions.iter().filter(|s| !s.gone).nth(d as usize - 1).map(|s| s.id().to_string());
                return if let Some(id) = id { self.go(&id) };
            }
            match (named, letter) {
                (Some(NamedKey::ArrowRight | NamedKey::ArrowDown), _) => return self.step(1),
                (Some(NamedKey::ArrowLeft | NamedKey::ArrowUp), _) => return self.step(-1),
                (Some(k @ (NamedKey::PageUp | NamedKey::PageDown)), _) => {
                    if let Some(id) = self.focus.clone() {
                        self.leap(&id, if k == NamedKey::PageUp { -1 } else { 1 });
                    }
                    return;
                }
                (_, Some('n')) => return self.act(Act::New, 0.0, 0.0),
                (_, Some('t')) => {
                    if let Some(id) = self.focus.clone() {
                        self.act(Act::Direct(id), 0.0, 0.0);
                    }
                    return;
                }
                _ => {}
            }
        }
        if ctrl && letter == Some('c') && (shift || self.select.is_some()) {
            if let Some(t) = self.selected_text() {
                self.select = None;
                return self.copy(t);
            }
        }
        if self.request_key(named, letter, digit, text) {
            return;
        }
        let Some(f) = self.focused() else { return };
        let (raw, asks, menu) = (f.raw(), f.agent_asks(), f.place.up == 0 && f.end_of(&f.screen).is_none() && f.pane.status != Status::Working);
        if ctrl && letter == Some('v') && (shift || !raw) {
            return self.paste();
        }
        if f.id() == web::ID {
            if let (Some((name, code, own)), Some(p)) = (web::named(key), &self.pause) {
                let held = alt as u8 | (ctrl as u8) << 1 | (shift as u8) << 3;
                p.web.key(&name, code, if ctrl || alt { None } else { text.filter(|t| !t.chars().any(char::is_control)).map(String::from).or(own) }.as_deref(), held);
            }
            return;
        }
        if raw {
            if let Some(mut b) = keys::bytes(key, text, m) {
                self.select = None;
                if let Some(s) = self.focused_mut().filter(|s| s.slash == 1) {
                    if named == Some(NamedKey::Enter) {
                        s.slash = 2;
                    } else if named == Some(NamedKey::Escape) {
                        // Leaves nothing behind in the agent's box.
                        b = vec![0x15];
                    }
                }
                self.typing(&b);
            }
            return;
        }
        self.write(key, letter, digit, text, asks, menu);
    }

    /// Opens the terminal of the focused session again if it was closed.
    fn revive(&mut self) {
        if self.focused().is_some_and(|s| s.id() != web::ID && s.live.is_none() && s.role == Role::Big) {
            self.arrange(false);
        }
    }

    fn typing(&mut self, b: &[u8]) {
        if let Some(p) = self.pause.as_ref().filter(|_| self.focus.as_deref() == Some(web::ID)) {
            return p.web.text(&String::from_utf8_lossy(b));
        }
        self.revive();
        let now = self.now;
        // Esc stops an agent. Grok only says then that it wants Ctrl+C for that.
        let b = if b == [0x1b] && self.focused().is_some_and(|s| matches!(s.pane.agent.as_deref(), Some("grok" | "cursor")) && s.busy() && !s.raw() && !s.agent_asks()) { &[3] } else { b };
        if let Some(s) = self.focused_mut().filter(|_| b == [0x1b] || b == [3]) {
            s.stopped = now;
        }
        if let Some(l) = self.focused_mut().and_then(|s| s.live.as_mut()) {
            l.keys(b);
        }
    }

    /// Keys while the text field has them.
    fn write(&mut self, key: &Key, letter: Option<char>, digit: Option<u8>, text: Option<&str>, asks: bool, menu: bool) {
        let m = self.mods;
        let (ctrl, shift) = (m.control_key(), m.shift_key());
        let empty = self.edit.is_empty() && self.hold.is_empty() && !self.making;
        let on = |s: &mut Self| {
            if let Some(b) = keys::bytes(key, text, m) {
                s.typing(&b);
            }
        };
        let Key::Named(n) = key else {
            if ctrl {
                if let Some(d) = digit.filter(|d| *d > 0 && !shift && (*d as usize) <= self.cfg.quick.len()) {
                    return self.quick(d as usize - 1, false);
                }
                match letter {
                    Some('a') => self.edit.all(),
                    Some('c') if self.edit.picked().is_some() => return self.copy(self.edit.picked_text().unwrap_or("").into()),
                    Some('x') if self.edit.picked().is_some() => {
                        let t = self.edit.picked_text().unwrap_or("").to_string();
                        self.edit.cut();
                        self.copy(t);
                    }
                    Some('c') if !self.edit.is_empty() => self.edit.set(""),
                    Some('w') if !empty => self.edit.backspace(true),
                    Some('u') if !empty => self.edit.set(""),
                    _ => return on(self),
                }
                return self.typed();
            }
            if let (Some(d), true, true, Some(id)) = (digit.filter(|d| *d > 0), empty, asks, self.focus.clone()) {
                if self.focused().and_then(|s| s.question.as_ref()).is_some_and(|q| q.list.iter().any(|c| c.n == d && !c.own)) {
                    return self.answer(&id, d);
                }
            }
            if empty && text == Some("/") && self.focused().is_some_and(|s| s.screen.input_box().is_some_and(|b| b.text.is_empty()) && s.live.is_some()) {
                self.slashed = self.now;
                if let Some(s) = self.focused_mut() {
                    s.slash = 1;
                    s.cut = Some(s.screen.clone());
                }
                self.typing(b"/");
                self.play(Sound::Key(0));
                self.edit.set("/");
                return self.typed();
            }
            if let Some(t) = text.filter(|t| !t.chars().any(char::is_control)) {
                self.edit.insert(t);
                self.play(Sound::Key(0));
                self.typed();
            }
            return;
        };
        // Where more than one answer can be ticked, the space bar does that, and Enter sends them.
        let ticks = self.focus.clone().filter(|_| asks && self.focused().and_then(|s| s.question.as_ref()).is_some_and(|q| q.many()));
        match n {
            NamedKey::Enter if shift || ctrl => {
                self.edit.insert("\n");
                self.typed();
            }
            NamedKey::Enter if empty => {
                if let Some(id) = ticks {
                    self.onward(&id);
                } else if asks || menu {
                    on(self);
                }
            }
            NamedKey::Enter => self.submit(),
            NamedKey::Space if empty && ticks.is_some() => {
                let id = ticks.unwrap_or_default();
                if let Some(n) = self.session(&id).and_then(|s| s.question.as_ref()).and_then(|q| q.marked) {
                    self.answer(&id, n);
                }
            }
            NamedKey::Space => {
                self.edit.insert(" ");
                self.play(Sound::Key(0));
                self.typed();
            }
            NamedKey::Backspace | NamedKey::Delete => {
                if self.edit.is_empty() {
                    self.hold.pop();
                    if empty && menu {
                        on(self);
                    }
                } else if *n == NamedKey::Delete {
                    self.edit.delete(ctrl);
                } else {
                    self.edit.backspace(ctrl);
                }
                self.play(Sound::Key(0));
                self.typed();
            }
            NamedKey::Escape => on(self),
            NamedKey::Tab if empty && !shift => match self.waiting() {
                Some(id) => self.go(&id),
                None => on(self),
            },
            NamedKey::Tab if shift => on(self),
            NamedKey::Tab => {}
            NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown if empty && (asks || menu) => on(self),
            NamedKey::ArrowLeft => {
                self.edit.left(ctrl, shift);
                self.fold();
            }
            NamedKey::ArrowRight => {
                self.edit.right(ctrl, shift);
                self.fold();
            }
            NamedKey::ArrowUp | NamedKey::ArrowDown => self.up_down(*n == NamedKey::ArrowUp, shift),
            NamedKey::Home | NamedKey::End => {
                let at = self.speech.caret(self.edit.at);
                let row = self.lines.iter().rposition(|l| l.0 <= at).unwrap_or(0);
                let l = self.lines[row];
                self.edit.go(if ctrl && *n == NamedKey::Home { 0 } else if ctrl { self.edit.text.len() } else { self.speech.back(if *n == NamedKey::Home { l.0 } else { l.1 }) }, shift);
                self.fold();
            }
            NamedKey::PageUp | NamedKey::PageDown if self.leaf(if *n == NamedKey::PageUp { -1 } else { 1 }) => {}
            _ => on(self),
        }
    }

    fn up_down(&mut self, up: bool, pick: bool) {
        let at = self.speech.caret(self.edit.at);
        let row = self.lines.iter().rposition(|l| l.0 <= at).unwrap_or(0);
        let to = if up { row.checked_sub(1) } else { Some(row + 1).filter(|r| *r < self.lines.len()) };
        if let Some(to) = to {
            let (want, (a, b)) = (self.caret.0.t, self.lines[to]);
            let at = a + self.t.nearest(&self.b, &self.speech.text[a..b], want, 16.0, 420);
            self.edit.go(self.speech.back(at), pick);
            return self.fold();
        }
        // Past messages of this session.
        let Some(s) = self.focused_mut() else { return };
        let n = if up { (s.back + 1).min(s.past.len()) } else { s.back.saturating_sub(1) };
        if n == s.back {
            return;
        }
        s.back = n;
        s.boosted = None;
        let t = if n == 0 { String::new() } else { s.past[s.past.len() - n].clone() };
        self.edit.set(&t);
        self.fold();
        self.arrange(false);
    }

    // ── Time ──

    /// Whether new text lights up.
    fn words(&self) -> bool {
        self.cfg.words && self.cfg.motion.strength > 0.01
    }

    /// How far the mouse has moved the light behind the glass.
    pub fn shift(&self) -> (f32, f32) {
        let k = 0.035 * self.cfg.motion.sway.clamp(0.0, 4.0);
        ((self.sway.0.x - self.w / 2.0) * k, (self.sway.1.x - self.h / 2.0) * k)
    }

    /// Moves everything on. Returns when the next picture is needed.
    pub fn tick(&mut self) -> Next {
        self.now = self.epoch.elapsed().as_secs_f64();
        if self.now > 9000.0 {
            // The birth times of words are short numbers, so the clock starts over now and then.
            self.epoch = Instant::now();
            let gone = self.now;
            for s in &mut self.sessions {
                s.stopped -= gone;
                s.answered.iter_mut().for_each(|a| a.1 -= gone);
                s.then.iter_mut().for_each(|t| t.2 -= gone);
                s.anew -= gone;
                s.left.iter_mut().for_each(|l| l.since -= gone);
                s.given.iter_mut().for_each(|g| g.at -= gone);
                s.screen.cells.iter_mut().chain(&mut s.small.cells).for_each(|c| c.born = term::OLD);
            }
            let gone = std::mem::replace(&mut self.now, 0.0);
            self.last = 0.0;
            self.note = None;
            (self.scrolled, self.sized, self.slashed, self.pressed, self.rolled) = (self.scrolled - gone, self.sized - gone, self.slashed - gone, self.pressed - gone, self.rolled - gone);
            self.light.flare(self.light.rest, 0.0, 0.01);
        }
        let dt = ((self.now - self.last) as f32).clamp(0.001, if self.moving { 0.05 } else { 0.012 });
        self.last = self.now;
        if self.card != Some(Card::Settings) && (self.form.at.is_some() || self.form.page.is_some()) {
            self.leave_field();
            self.form.page = None;
            self.prune();
        }
        // The settings decide what moves and how fast. `real` is for what is no decoration.
        let (real, mo) = (dt, &self.cfg.motion);
        let (follow, pace) = (mo.follow, mo.pace.clamp(0.1, 6.0));
        let (dt, big, soft) = (mo.step(dt, true), mo.step(dt, mo.windows), mo.step(dt, mo.hover));
        let mut m = self.t.tick();
        if m {
            self.choose_language();
        }
        let since = self.now - self.scrolled;
        if since > 0.25 && self.sessions.iter().any(|s| s.off.t != 0.0) {
            // Nobody scrolls any more, so the text comes to rest on whole lines.
            self.wheel = 0.0;
            self.sessions.iter_mut().for_each(|s| s.off.t = 0.0);
        }
        // Only the session in focus has a bar, and it stays out of sight until the mouse comes near it.
        let bar = self.focused().and_then(|s| {
            let (at, b) = self.bar_of(s)?;
            Some((self.near_bar(s, at), self.reads(s, &b)))
        });
        let lit = bar.and_then(|b| b.1);
        for s in &mut self.sessions {
            let main = self.focus.as_deref() == Some(s.id());
            s.bar_o.t = (main && bar.is_some_and(|b| b.0)) as u8 as f32;
            s.more_o.t = (s.place.up > 0) as u8 as f32;
            if let Some(i) = lit.filter(|_| main) {
                if s.bar_o.x < 0.03 { s.lit.snap(i as f32) } else { s.lit.t = i as f32 }
            }
            if let Some(g) = &mut s.glide {
                g.t = s.aim.unwrap_or(0).min(s.place.above) as f32;
                let goes = g.step(dt);
                let at = g.x.round().max(0.0) as usize;
                if let Some(l) = s.live.as_mut().filter(|_| at != s.first) {
                    l.seek(if at >= s.place.above { usize::MAX } else { at });
                }
                m |= goes;
                if !goes {
                    s.glide = None;
                }
            }
            m |= s.bar_o.step(soft) | s.lit.step(dt) | s.field_o.step(big) | s.more_o.step(soft);
            let c = s.r.step(big) | s.o.step(big) | s.m.step(big) | s.off.step(dt) | s.small_off.step(dt) | s.pop.step(dt) | s.runs_o.step(big);
            m |= c;
            for q in &mut s.shots {
                q.o.t = 1.0;
                m |= q.o.step(dt);
            }
        }
        self.sessions.retain(|s| !s.gone || s.o.x > 0.01);
        m |= self.step_tools(big, soft);
        m |= self.tools.step(big) | self.field.step(big) | self.caret.0.step(dt) | self.caret.1.step(dt) | self.card_o.step(big) | self.place.step(big) | self.place_o.step(big);
        m |= self.card_scroll.step(dt) | self.ask_card.up.step(dt);
        m |= self.check_tick(big);
        let held = if let Drag::Quick { i, .. } = self.drag { Some(i) } else { None };
        for (_, x) in self.pill_x.iter_mut().enumerate().filter(|p| Some(p.0) != held) {
            m |= x.step(big);
        }
        self.rest_light();
        m |= self.light.step(self.now, dt);
        let asking = self.ask_id.as_ref().and_then(|i| self.session(i)).map(|s| s.r.goal());
        self.ask.calm(if asking.is_some() { 0.7 } else { 0.0 });
        if let Some(r) = asking {
            if self.ask.l.x < 0.03 { self.ask_r.snap(r) } else { self.ask_r.to(r) }
            self.ask.gx.t = r.w / 2.0;
            self.ask.half.t = (r.w * 0.44).max(34.0);
        }
        m |= self.ask_r.step(dt) | self.ask.step(self.now, dt);
        for s in self.warm.values_mut() {
            m |= s.step(soft);
        }
        let open = matches!(self.card, Some(Card::Models(_)));
        if let Some((id, effort)) = self.lever.due(self.now, open) {
            self.use_model(&id, None, Some(effort));
        }
        m |= self.lever.step(dt, self.cfg.motion.strength);
        let wanders = self.cfg.glass.on && self.cfg.glass.wander && self.cfg.glass.backdrop * self.wall_light() > 0.0 && self.window_focus && dt.is_finite();
        self.glass_o.t = self.cfg.glass.on as u8 as f32;
        m |= self.glass_o.step(dt);
        self.frame_o.t = self.cfg.field.frame as u8 as f32;
        m |= self.frame_o.step(dt);
        self.walls_tick(self.card == Some(Card::Settings));
        m |= self.wall_o.step(dt) | self.over_o.step(dt);
        if self.cfg.glass.on {
            // Without a mouse the light hangs over the upper edge.
            (self.lamp.0.t, self.lamp.1.t) = if self.mouse.0 < 0.0 { (self.w * 0.3, -60.0) } else { self.mouse };
            m |= self.lamp.0.step(dt) | self.lamp.1.step(dt);
            (self.sway.0.t, self.sway.1.t) = if follow { (self.lamp.0.t, self.lamp.1.t) } else { (self.w / 2.0, self.h / 2.0) };
            m |= self.sway.0.step(dt * pace) | self.sway.1.step(dt * pace);
            if wanders {
                self.flow += dt;
            }
        }
        for s in self.slide.values_mut() {
            m |= s.0.step(dt) | s.1.step(dt);
        }
        if let Some(g) = &mut self.ghost {
            m |= g.x.step(dt) | g.y.step(dt);
        }
        if let Some(v) = &mut self.view {
            m |= v.r.step(big) | v.o.step(big);
            if v.closing && v.o.x < 0.02 {
                self.view = None;
            }
        }
        if self.note.as_ref().is_some_and(|n| n.1 < self.now) {
            self.note = None;
        }
        if let Some((id, text, hold)) = self.ask_tick() {
            self.deliver(&id, &text, &text, &hold, false);
        }
        self.fetch();
        let now = self.now;
        let sure: Vec<String> = self.ended.iter().filter(|e| e.1 <= now).map(|e| e.0.clone()).collect();
        self.ended.retain(|e| e.1 > now);
        let mut heard: Vec<Sound> = self.sessions.iter_mut().filter_map(|s| s.alarm.take()).collect();
        if !self.window_focus && self.cfg.notify.done {
            sure.iter().for_each(|id| self.notify(id, false));
        }
        let told: Vec<String> = self.asked.iter().filter(|e| e.1 <= now).map(|e| e.0.clone()).collect();
        self.asked.retain(|e| e.1 > now);
        if !self.window_focus && self.cfg.notify.asks {
            told.iter().for_each(|id| self.notify(id, true));
        }
        // What ended with an error has made its own sound.
        if sure.iter().filter_map(|id| self.session(id)).any(|s| !s.failed()) {
            heard.push(Sound::Done);
        }
        heard.into_iter().for_each(|s| self.play(s));
        if matches!(&self.voice, Voice::Listening(r) if r.over()) {
            self.talk();
        }
        self.news_o.t = (self.news.is_some() || self.built.is_some()) as u8 as f32;
        m |= self.news_o.step(big);
        let near = |pace: f32| 1.0 - (-real * pace).exp();
        match self.built {
            None => self.bar = 0.0,
            Some(p) => {
                self.bar += (p as f32 / 100.0 - self.bar).max(0.0) * near(4.0);
                // Nobody knows how long a package takes, so the bar comes slowly closer to its end by itself.
                self.bar += (0.97 - self.bar).max(0.0) * near(if p >= update::LAST { 0.07 } else { 0.015 });
            }
        }
        self.change = self.ready && self.quiet();
        self.reveal();
        self.level.t = if let Voice::Listening(r) = &self.voice { r.level() } else { 0.0 };
        m |= self.level.step(real);
        let talking = matches!(self.voice, Voice::Listening(_) | Voice::Writing(_));
        let fresh = self.now as f32 - 1.6;
        let words = self.words() && self.sessions.iter().any(|s| s.screen.cells.iter().chain(&s.small.cells).any(|c| c.born > fresh));
        self.moving = m || words;
        self.awake = false;
        let making = self.sessions.iter().any(|s| s.shots.iter().any(|q| q.making.is_some()));
        if self.moving {
            Next::Now
        } else if wanders || (open && (self.lever.alive() || self.lever.waits())) || making || talking || !self.going.is_empty() || self.built.is_some_and(|p| p < 100) || self.sessions.iter().any(|s| s.busy() && s.role != Role::Hidden) {
            Next::In(1.0 / 30.0)
        } else if self.window_focus && self.focused().is_some_and(|s| s.left.as_ref().is_some_and(|l| !l.stuck())) || self.now - self.scrolled < 1.3 {
            Next::In(0.1)
        } else if self.note.is_some() || self.ready || self.sessions.iter().any(|s| s.answered.is_some() || s.then.is_some()) || !self.ended.is_empty() || !self.asked.is_empty() {
            Next::In(0.3)
        } else if self.window_focus && (self.focused().is_some_and(|s| s.field_o.x > 0.5) || self.form.at.is_some()) {
            Next::In(0.53)
        } else if self.sessions.iter().any(|s| !s.runs.is_empty()) {
            // Their time goes on.
            Next::In(1.0)
        } else {
            Next::Rest
        }
    }
}
