//! The settings window: what stands in it, its sliders, colours and input fields, and what they change.

use crate::app::{Act, App, Card, Drag, AGENTS, G};
use crate::boost::{self, Way};
use crate::config::{self, Own, Quick};
use crate::edit::Edit;
use crate::gfx::{fade, mix, rgb};
use crate::icons;
use crate::lang::{self, Lang, T};
use crate::known;
use crate::limits::{self, Needs, Order, Plan, Problem, Source, SERVICES};
use crate::models;
use crate::safe;
use crate::sounds::{self, Sound};
use crate::spring::{self, Rect, Spring};
use crate::theme::{self, ground, ink, veil};
use crate::tools::Tool;
use crate::update;
use crate::voice;
use crate::view::{blue, item, t1, t2, t3, tx, Row, CLEAR, RED};
use std::hash::{Hash, Hasher};
use winit::keyboard::{Key, NamedKey};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    General,
    Look,
    Glass,
    Motion,
    Sounds,
    Tools,
    Agents,
    Limits,
    Voice,
    Vault,
    Boost,
    Quick,
}
/// Sections that belong together stand behind one name in the list, which folds open. Only one of them is open at a time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Group {
    Feel,
    Agents,
    Features,
}
const GROUPS: [(Group, T, &str); 3] = [(Group::Feel, T::feel, icons::POINTER), (Group::Agents, T::agents, icons::ROBOT), (Group::Features, T::features, icons::GRID)];
/// In the order of the list, those of a group one after the other.
const TABS: [(Tab, T, &str, Option<Group>); 12] = [
    (Tab::General, T::general, icons::TUNE, None),
    (Tab::Look, T::looks, icons::DROP, Some(Group::Feel)),
    (Tab::Glass, T::glass, icons::GLASS, Some(Group::Feel)),
    (Tab::Motion, T::motion, icons::WAVE, Some(Group::Feel)),
    (Tab::Sounds, T::sounds, icons::SPEAKER, Some(Group::Feel)),
    (Tab::Tools, T::toolbar, icons::BAR, Some(Group::Feel)),
    (Tab::Agents, T::agents, icons::TERMINAL, Some(Group::Agents)),
    (Tab::Limits, T::limits_tab, icons::GAUGE, Some(Group::Agents)),
    (Tab::Voice, T::voice, icons::MIC, Some(Group::Features)),
    (Tab::Boost, T::boost, icons::PEN, Some(Group::Features)),
    (Tab::Quick, T::quick, icons::BOLT, Some(Group::Features)),
    (Tab::Vault, T::vault, icons::LOCK, None),
];
fn group_of(t: Tab) -> Option<Group> {
    TABS.iter().find(|k| k.0 == t).and_then(|k| k.3)
}
/// How tall a section of a group is, compared to one that stands alone, and the size of its name.
const SUB: f32 = 0.87;
const SMALL: f32 = 14.0;

/// How tall a line of the list is, so that it finds room with any of the groups open and never jumps.
fn line_height(room: f32) -> f32 {
    let of = |g: Group| TABS.iter().filter(|t| t.3 == Some(g)).count();
    let lines = TABS.iter().filter(|t| t.3.is_none()).count() + GROUPS.len();
    46f32.min(room / (lines as f32 + SUB * GROUPS.iter().map(|g| of(g.0)).max().unwrap_or(0) as f32))
}

/// Quick commands to start with: what the button says, and what is sent.
pub const SUGGESTED: [(T, T); 8] = [
    (T::q_go, T::q_go_2),
    (T::q_check, T::q_check_2),
    (T::q_tests, T::q_tests_2),
    (T::q_simple, T::q_simple_2),
    (T::q_plan, T::q_plan_2),
    (T::q_open, T::q_open_2),
    (T::q_commit, T::q_commit_2),
    (T::q_compact, T::q_compact_2),
];

/// A page below a section: one agent, or a key.
#[derive(Clone, PartialEq, Debug)]
pub enum Page {
    Known(usize),
    Own(usize),
    /// The key for a service that writes down speech.
    Key(&'static str),
    Vault(safe::Nook),
    /// Everything about one colour.
    Color(Hue),
    Terminal,
    /// The pictures behind the sessions.
    Walls,
    /// Who rewrites messages, and how.
    Writer,
    How,
    Quick(usize),
    /// Agents that were not found, and what was looked for.
    Missing,
    /// The language of the window, and the one that is spoken.
    Language,
    Spoken,
}

/// What a colour belongs to.
#[derive(Clone, PartialEq, Debug)]
pub enum Hue {
    Accent,
    Field,
    Behind,
    Asks,
    Ground,
    Text,
    Quiet,
    Cards,
    Link,
    Agent(String),
    /// One of the sixteen of the terminal.
    Sixteen(usize),
}
const LINKS: [u32; 8] = [0x5b9dff, 0x2f7bff, 0x6fd3e6, 0x86d79a, 0xf0c674, 0xff8a83, 0xc79bff, 0xffffff];
const SIXTEEN: [T; 8] = [T::c_black, T::c_red, T::c_green, T::c_yellow, T::c_blue, T::c_magenta, T::c_cyan, T::c_white];

/// What can be picked for Prompt Boost and the sounds.
#[derive(Clone, PartialEq, Debug)]
pub enum Pick {
    Gate(&'static str),
    Writer(&'static str),
    Model(String),
    Effort(String),
    Mode(&'static str),
    Level(&'static str),
    /// Versions from the other repository, or the published ones.
    Internal(bool),
    English(bool),
    /// Whether all of a picture is seen.
    Whole(bool),
    Sound(usize),
    /// A button of the bar at the bottom right.
    Tool(Tool),
    /// Which limit window is shown in the bar at the bottom right.
    LimitBar(&'static str),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Field {
    Hex(Hue),
    Name,
    Command,
    Limits,
    /// The model of a service that writes down speech.
    Voice(&'static str),
    Vault(safe::Slot),
    /// For Prompt Boost: the model that decides, the one that writes, wishes, and names to spell right.
    Decider,
    Writer,
    Wishes,
    Names,
    /// Of a quick command: its button and its message.
    Button,
    Message,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slide {
    Glow,
    Corners,
    Size,
    Speed,
    Strength,
    Blur,
    Bend,
    Tint,
    Shine,
    Backdrop,
    Fade,
    Sway,
    Pace,
    /// Of the picture behind the sessions.
    Zoom,
    Across,
    Down,
    Opacity,
    Soft,
    Colour,
    Cover,
    Over,
    Volume,
    Sure,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Toggle {
    Copy,
    Programs,
    Vault,
    Words,
    Windows,
    Field,
    Hover,
    AgentColors,
    Glass,
    Frame,
    Wander,
    Follow,
    Sounds,
    Boost,
    Context,
    Review,
    Full,
    NotifyAsks,
    NotifyDone,
}

pub struct Form {
    pub tab: Tab,
    /// The group that is open in the list.
    pub open: Option<Group>,
    pub page: Option<Page>,
    /// Where the page was opened from, if that was another page.
    pub from: Option<Page>,
    /// The input field that has the keys.
    pub at: Option<Field>,
    pub edit: Edit,
    /// An agent is only removed by a second click.
    pub sure: bool,
    /// Where the painted fields and sliders are: with the shift of a text that is too long.
    pub inputs: Vec<(Field, Rect, f32)>,
    pub tracks: Vec<(Slide, Rect)>,
    /// The colour that is being picked, by hue: a grey has none of its own, and it must not get lost on the way.
    hsv: [f32; 3],
    /// The field of shades and the strip of hues.
    shades: [Rect; 2],
    /// Agents that rewrite messages by themselves.
    hooked: Vec<&'static str>,
    /// Whether the versions come from another repository. Nothing if there is none to choose.
    pub internal: Option<bool>,
}

impl Form {
    pub fn new() -> Self {
        Self { tab: Tab::General, open: None, page: None, from: None, at: None, edit: Edit::default(), sure: false, inputs: vec![], tracks: vec![], hsv: [0.0; 3], shades: [Rect::default(); 2], hooked: vec![], internal: update::internal() }
    }
}

/// Runs evenly from half to twice, with the normal value in the middle.
fn speed_at(t: f32) -> f32 {
    ((0.5 * 4f32.powf(t)) * 20.0).round() / 20.0
}
/// The same from a quarter to four times.
fn pace_at(t: f32) -> f32 {
    ((0.25 * 16f32.powf(t)) * 20.0).round() / 20.0
}
fn step(v: f32, by: f32) -> f32 {
    (v / by).round() * by
}

/// What stands there for a letter that nobody shall see.
const DOT: &str = "•";
fn dots(t: &str) -> String {
    DOT.repeat(t.chars().count())
}

/// The value of a picture that a slider sets, and what it is to be.
fn wall_slide(w: &mut config::Wall, s: Slide, t: f32) -> Option<(&mut f32, f32)> {
    Some(match s {
        Slide::Zoom => (&mut w.zoom, step(1.0 + 3.0 * t, 0.05)),
        Slide::Across => (&mut w.x, step(t, 0.01)),
        Slide::Down => (&mut w.y, step(t, 0.01)),
        Slide::Opacity => (&mut w.opacity, step(t, 0.05)),
        Slide::Soft => (&mut w.blur, step(t, 0.05)),
        Slide::Colour => (&mut w.colour, step(t * 2.0, 0.05)),
        Slide::Cover => (&mut w.cover, step(t, 0.05)),
        Slide::Over => (&mut w.light, step(t, 0.05)),
        _ => return None,
    })
}

fn language(name: &str, sub: &str, tick: bool, act: Act) -> Row {
    Row::Item { icon: None, logo: None, text: name.into(), sub: sub.into(), right: String::new(), tick, act }
}

impl App {
    /// Puts the settings into effect.
    pub fn apply(&mut self) {
        let m = &self.cfg.motion;
        theme::set(&self.cfg.colors);
        spring::set_swing(m.strength);
        self.light.power = if m.field { m.strength } else { 0.0 };
        self.ask.power = m.strength;
        self.choose_language();
        self.wake();
    }
    /// The one that is set, or English as long as there is no font for it.
    pub fn choose_language(&mut self) {
        let l = lang::pick(&self.cfg.language);
        self.lang = if self.t.lacks(l.name()) { Lang::En } else { l };
        self.t.speak(self.lang);
    }
    fn changed(&mut self) {
        self.apply();
        self.cfg.save();
    }
    fn follow_plan(&mut self) {
        let _ = self.limits_to.send(Order::Plan(Plan::of(&self.cfg)));
        self.gather();
    }

    // ── Limits ──

    /// Puts together what the sources reported. What the command for all prints wins over a service of that name.
    pub fn gather(&mut self) {
        let plan = Plan::of(&self.cfg);
        self.found.retain(|(s, _)| match s {
            Source::All => !plan.all.is_empty(),
            Source::Service(i) => plan.services.contains(&SERVICES[*i].id),
            Source::Own(n) => plan.own.iter().any(|o| o.0 == *n),
        });
        self.found.sort_by(|a, b| a.0.cmp(&b.0));
        self.limits.clear();
        for l in self.found.iter().filter_map(|f| f.1.as_ref().ok()).flatten() {
            if !self.limits.iter().any(|k| k.name.eq_ignore_ascii_case(&l.name)) {
                self.limits.push(l.clone());
            }
        }
        limits::sort(&mut self.limits);
        let now: Vec<(String, u32)> = self.limits.iter().flat_map(|l| l.bars.iter().map(|b| (format!("{} {}", l.name, b.label), b.used))).collect();
        // Not for one that was full already when the window opened.
        if now.iter().any(|(k, used)| *used >= 100 && self.filled.get(k).is_some_and(|b| *b < 100)) {
            self.play(Sound::Limit);
        }
        self.filled.extend(now);
    }
    pub fn found(&mut self, s: Source, r: Result<Vec<limits::Limit>, Problem>) {
        let at = self.found.iter().position(|f| f.0 == s);
        match (at, r) {
            // After a failure the last good answer is better than nothing, except when the sign-in is gone.
            (Some(i), Err(Problem::Says(_))) if self.found[i].1.is_ok() => {}
            (_, Ok(l)) if l.is_empty() => {}
            (Some(i), r) => self.found[i].1 = r,
            (None, r) => self.found.push((s, r)),
        }
        self.gather();
    }
    /// A service has another key, so it is asked again.
    pub fn key_is_new(&mut self, id: &str) {
        self.found.retain(|f| !matches!(f.0, Source::Service(i) if SERVICES[i].id == id));
        if let Some(s) = limits::service(id) {
            let _ = self.limits_to.send(Order::Again(s.id));
        }
    }
    /// Whether the command for all reports a service of this name.
    fn told(&self, name: &str) -> bool {
        self.found.iter().any(|(s, r)| *s == Source::All && r.as_ref().is_ok_and(|l| l.iter().any(|l| l.name.eq_ignore_ascii_case(name))))
    }
    pub fn shown(&self, name: &str) -> bool {
        !self.cfg.hidden_limits.iter().any(|h| h.eq_ignore_ascii_case(name))
    }
    fn subscribed(&self, id: &str, name: &str) -> bool {
        if self.told(name) { self.shown(name) } else { self.cfg.subscriptions.iter().any(|s| s == id) || self.cfg.agents.iter().any(|a| a.limits == id) }
    }
    fn subscribe(&mut self, id: &'static str) {
        let Some(s) = limits::service(id) else { return };
        if self.told(s.name) {
            return self.show_limit(s.name.into());
        }
        if self.subscribed(id, s.name) {
            self.cfg.subscriptions.retain(|x| x != id);
            for a in self.cfg.agents.iter_mut().filter(|a| a.limits == id) {
                a.limits.clear();
            }
        } else {
            self.cfg.subscriptions.push(id.into());
            self.cfg.hidden_limits.retain(|h| !h.eq_ignore_ascii_case(s.name));
        }
        self.cfg.save();
        self.follow_plan();
    }
    pub fn show_limit(&mut self, name: String) {
        if self.shown(&name) { self.cfg.hidden_limits.push(name) } else { self.cfg.hidden_limits.retain(|h| !h.eq_ignore_ascii_case(&name)) }
        self.cfg.save();
    }

    pub fn offered(&self, i: usize) -> bool {
        !self.cfg.hidden_agents.iter().any(|a| a == AGENTS[i].0)
    }

    // ── Colours ──

    /// The colour of an agent, a service, or an agent of the user's own.
    pub fn color_of(&self, name: &str) -> Option<u32> {
        let own = self.cfg.agents.iter().any(|a| a.name == name);
        theme::agent(&self.cfg.colors, if own { name.to_string() } else { name.to_lowercase() }.as_str())
    }
    fn hue(&self, h: &Hue) -> String {
        let c = &self.cfg.colors;
        match h {
            Hue::Accent => c.accent.clone(),
            Hue::Field => c.light.clone(),
            Hue::Behind => c.backdrop.clone(),
            Hue::Asks => c.asks.clone(),
            Hue::Quiet => c.quiet.clone(),
            Hue::Sixteen(i) => c.sixteen.get(theme::SIXTEEN[*i]).cloned().unwrap_or_default(),
            Hue::Ground => c.background.clone(),
            Hue::Text => c.text.clone(),
            Hue::Cards => c.cards.clone(),
            Hue::Link => c.links.clone(),
            Hue::Agent(n) => c.agent.get(n).cloned().unwrap_or_default(),
        }
    }
    fn hue_name(&self, h: &Hue) -> String {
        let l = self.lang;
        l.t(match h {
            Hue::Accent => T::accent,
            Hue::Field => T::light_field,
            Hue::Behind => T::light_behind,
            Hue::Asks => T::light_asks,
            Hue::Ground => T::background,
            Hue::Text => T::writing,
            Hue::Quiet => T::quiet,
            Hue::Cards => T::cards,
            Hue::Link => T::links,
            Hue::Agent(n) => return AGENTS.iter().find(|a| a.0 == *n).map_or(n.clone(), |a| a.2.into()),
            Hue::Sixteen(i) if *i > 7 => return format!("{} ({})", l.t(SIXTEEN[i - 8]), l.t(T::bright)),
            Hue::Sixteen(i) => SIXTEEN[*i],
        })
        .into()
    }
    /// What it looks like right now, whether it was picked or not.
    fn shown_hue(&self, h: &Hue) -> Option<u32> {
        theme::read(&self.hue(h)).or(self.hues(h).0)
    }
    fn set_hue(&mut self, h: &Hue, to: String) {
        self.put_hue(h, to);
        self.changed();
    }
    fn put_hue(&mut self, h: &Hue, to: String) {
        let c = &mut self.cfg.colors;
        match h {
            Hue::Accent => c.accent = to,
            Hue::Field => c.light = to,
            Hue::Behind => c.backdrop = to,
            Hue::Asks => c.asks = to,
            Hue::Quiet => c.quiet = to,
            Hue::Sixteen(i) if to.is_empty() => {
                c.sixteen.remove(theme::SIXTEEN[*i]);
            }
            Hue::Sixteen(i) => {
                c.sixteen.insert(theme::SIXTEEN[*i].into(), to);
            }
            Hue::Ground => c.background = to,
            Hue::Text => c.text = to,
            Hue::Cards => c.cards = to,
            Hue::Link => c.links = to,
            Hue::Agent(n) if to.is_empty() => {
                c.agent.remove(n);
            }
            Hue::Agent(n) => {
                c.agent.insert(n.clone(), to);
            }
        }
    }
    /// Picks a shade, or with `all` a hue, where the mouse is. It is written down once the button is let go.
    pub fn shade_to(&mut self, all: bool, x: f32, y: f32) {
        let Some(Page::Color(h)) = self.form.page.clone() else { return };
        let r = self.form.shades[all as usize];
        let (u, v) = (((x - r.x) / r.w.max(1.0)).clamp(0.0, 1.0), ((y - r.y) / r.h.max(1.0)).clamp(0.0, 1.0));
        let c = &mut self.form.hsv;
        // The right end is the same red as the left one, but it has to stay on the right.
        if all { c[0] = u.min(0.9999) } else { (c[1], c[2]) = (u, 1.0 - v) }
        let to = theme::write(theme::of_hsv(*c));
        self.put_hue(&h, to);
        self.apply();
    }
    /// The colour that stands for "standard", if there is one, and those to choose from.
    fn hues(&self, h: &Hue) -> (Option<u32>, Vec<u32>) {
        match h {
            Hue::Accent => (Some(theme::STANDARD), theme::ACCENTS[1..].to_vec()),
            Hue::Field | Hue::Behind | Hue::Asks => {
                let accent = theme::read(&self.cfg.colors.accent).unwrap_or(theme::STANDARD);
                (Some(accent), theme::ACCENTS.into_iter().filter(|c| *c != accent).collect())
            }
            Hue::Quiet => (Some(theme::whole(ink(theme::QUIET[0], 1.0))), theme::QUIET[1..].to_vec()),
            Hue::Sixteen(i) => {
                let set = config::Colors { sixteen: Default::default(), ..self.cfg.colors.clone() };
                let plain = theme::sixteen(&set)[*i];
                let mut l: Vec<u32> = vec![];
                for c in theme::TERMINALS.iter().map(|t| t.1[*i]) {
                    if c != plain && !l.contains(&c) {
                        l.push(c);
                    }
                }
                (Some(plain), l)
            }
            Hue::Ground => (Some(theme::GROUNDS[0]), theme::GROUNDS[1..].to_vec()),
            Hue::Text => {
                let l = if theme::light() { theme::DARK_TEXTS } else { theme::TEXTS };
                (Some(l[0]), l[1..].to_vec())
            }
            Hue::Link => {
                let plain = theme::cell(theme::NAMED | 4);
                (Some(plain), LINKS.into_iter().filter(|c| *c != plain).collect())
            }
            Hue::Cards => (None, if theme::light() { theme::LIGHT_CARDS } else { theme::CARDS }.to_vec()),
            Hue::Agent(n) => {
                let plain = config::Colors { agent: Default::default(), agents: true, ..self.cfg.colors.clone() };
                (theme::agent(&plain, n), theme::ACCENTS.to_vec())
            }
        }
    }

    // ── What the buttons do ──

    pub fn set(&mut self, a: Act) {
        match a {
            Act::Tab(t) => {
                self.form.tab = t;
                self.form.open = group_of(t).or(self.form.open);
                self.form.page = None;
                self.form.from = None;
                self.card_scroll.snap(0.0);
                self.prune();
                if t == Tab::Limits {
                    let _ = self.limits_to.send(Order::Look);
                }
                if t == Tab::Boost {
                    self.form.hooked = ["claude", "codex"].into_iter().filter(|a| boost::by_itself(a)).collect();
                }
            }
            Act::Fold(g) => self.form.open = Some(g).filter(|g| self.form.open != Some(*g)),
            Act::Page(p) => {
                self.safe.others.clear();
                // A colour can be opened from the page of an agent or that of the terminal, and leads back there.
                let one = |p: &Option<Page>| matches!(p, Some(Page::Vault(safe::Nook::Find(_))));
                if one(&p) {
                    self.safe.scroll = self.card_scroll.x;
                }
                // Back in the list, where it was before.
                let to = if one(&self.form.page) && !one(&p) { self.safe.scroll } else { 0.0 };
                self.form.from = if one(&p) || matches!(p, Some(Page::Color(_))) { self.form.page.take() } else { None };
                if p == Some(Page::Writer) {
                    for a in ["claude", "codex", "agy"].into_iter().filter(|a| config::find(a).is_some()) {
                        models::load(&self.models, a, &self.send);
                    }
                }
                self.form.page = p;
                self.card_scroll.snap(to);
                self.prune();
            }
            Act::Paint(h, c) => {
                self.form.at = None;
                self.set_hue(&h, c.map_or(String::new(), theme::write));
            }
            Act::Terminal(i) => {
                self.cfg.colors.terminal = theme::TERMINALS[i].0.into();
                self.changed();
            }
            Act::Plain => {
                let (agents, agent) = (self.cfg.colors.agents, self.cfg.colors.agent.clone());
                self.cfg.colors = config::Colors { agents, agent, ..Default::default() };
                self.changed();
            }
            Act::PlainSixteen => {
                self.cfg.colors.sixteen.clear();
                self.changed();
            }
            Act::PlainGlass => {
                self.cfg.glass = config::Glass::default();
                self.changed();
            }
            Act::Language(code) => {
                self.cfg.language = code.into();
                self.changed();
                self.fold();
            }
            Act::Spoken(code) => {
                self.cfg.spoken = code.into();
                self.changed();
            }
            Act::Toggle(t) => {
                let m = &mut self.cfg.motion;
                let b = match t {
                    Toggle::Copy => &mut self.cfg.copy_on_select,
                    Toggle::Vault => &mut self.cfg.vault_auto,
                    Toggle::Programs => &mut self.cfg.programs_ask,
                    Toggle::Words => &mut self.cfg.words,
                    Toggle::Windows => &mut m.windows,
                    Toggle::Field => &mut m.field,
                    Toggle::Hover => &mut m.hover,
                    Toggle::AgentColors => &mut self.cfg.colors.agents,
                    Toggle::Glass => &mut self.cfg.glass.on,
                    Toggle::Frame => &mut self.cfg.field.frame,
                    Toggle::Wander => &mut self.cfg.glass.wander,
                    Toggle::Follow => &mut m.follow,
                    Toggle::Sounds => &mut self.cfg.sounds.on,
                    Toggle::Boost => &mut self.cfg.boost.on,
                    Toggle::Context => &mut self.cfg.boost.context,
                    Toggle::Review => &mut self.cfg.boost.review,
                    Toggle::Full => &mut self.cfg.context,
                    Toggle::NotifyAsks => &mut self.cfg.notify.asks,
                    Toggle::NotifyDone => &mut self.cfg.notify.done,
                };
                *b = !*b;
                self.changed();
                if matches!(t, Toggle::Glass | Toggle::Frame) {
                    // Plates need a gap around them, and a frame does too.
                    self.arrange(false);
                }
            }
            Act::Choose(p) => self.choose(p),
            Act::Wall(_) | Act::AddWall | Act::PlainWall | Act::RemoveWall => self.wall_do(a),
            Act::Subscribe(id) => self.subscribe(id),
            Act::Offer(i) => {
                let id = AGENTS[i].0;
                if self.offered(i) { self.cfg.hidden_agents.push(id.into()) } else { self.cfg.hidden_agents.retain(|a| a != id) }
                self.cfg.save();
            }
            Act::KeyFor(id) => {
                let text = self.clip_text();
                let Some(k) = config::as_key(&text) else { return self.say(T::key_none, 4.0) };
                match config::save_key(id, k) {
                    Ok(()) => {
                        self.key_is_new(id);
                        self.say(T::key_kept, 4.0);
                    }
                    Err(e) => self.note = Some((e.to_string(), self.now + 6.0)),
                }
            }
            Act::Vault(d) => self.vault_do(d),
            Act::AddAgent => {
                self.cfg.agents.push(Own::default());
                self.form.sure = false;
                self.form.page = Some(Page::Own(self.cfg.agents.len() - 1));
                self.card_scroll.snap(0.0);
                self.edit_field(Field::Name);
            }
            Act::RemoveAgent(_) if !self.form.sure => self.form.sure = true,
            Act::RemoveAgent(i) => {
                self.form.sure = false;
                self.form.page = None;
                self.form.at = None;
                if i < self.cfg.agents.len() {
                    let a = self.cfg.agents.remove(i);
                    self.cfg.colors.agent.remove(&a.name);
                }
                self.changed();
                self.follow_plan();
            }
            Act::AddQuick(from) => {
                self.form.sure = false;
                match from {
                    // A suggestion is finished already.
                    Some(i) => self.cfg.quick.push(Quick { name: self.lang.t(SUGGESTED[i].0).into(), text: self.lang.t(SUGGESTED[i].1).into(), send: true }),
                    None => {
                        self.cfg.quick.push(Quick::default());
                        self.form.page = Some(Page::Quick(self.cfg.quick.len() - 1));
                        self.card_scroll.snap(0.0);
                        self.edit_field(Field::Message);
                    }
                }
                self.quick_changed();
            }
            Act::RemoveQuick(_) if !self.form.sure => self.form.sure = true,
            Act::RemoveQuick(i) => {
                (self.form.sure, self.form.page, self.form.at) = (false, None, None);
                if i < self.cfg.quick.len() {
                    self.cfg.quick.remove(i);
                }
                self.quick_changed();
            }
            Act::QuickSend(i) => {
                if let Some(q) = self.cfg.quick.get_mut(i) {
                    q.send = !q.send;
                }
                self.cfg.save();
            }
            Act::PlanOf(i, id) => {
                if let Some(a) = self.cfg.agents.get_mut(i) {
                    a.limits = id.into();
                }
                self.cfg.save();
                self.follow_plan();
                if id == "command" {
                    self.edit_field(Field::Limits);
                }
            }
            _ => {}
        }
    }

    /// Opens the settings at one quick command.
    pub fn quick_page_of(&mut self, i: usize) {
        self.open(Card::Settings);
        self.set(Act::Tab(Tab::Quick));
        self.set(Act::Page(Some(Page::Quick(i))));
    }
    /// Their buttons take room in the text field.
    pub fn quick_changed(&mut self) {
        self.cfg.save();
        self.fold();
        self.arrange(false);
    }

    fn choose(&mut self, p: Pick) {
        let b = &mut self.cfg.boost;
        match p {
            Pick::Gate(g) => b.gate = g.into(),
            Pick::Writer(w) => {
                b.by = w.into();
                self.form.at = None;
            }
            Pick::Model(m) => {
                if let Some(w) = boost::who(b) {
                    b.models.insert(w.id.into(), m);
                }
                self.form.at = None;
            }
            Pick::Effort(e) => b.effort = e,
            Pick::Mode(m) => b.mode = m.into(),
            Pick::Level(l) => b.level = l.into(),
            Pick::English(e) => b.english = e,
            Pick::Whole(on) => {
                if let Some(w) = self.wall_mut() {
                    w.whole = on;
                }
            }
            Pick::Internal(on) => {
                if self.form.internal != Some(on) && self.built.is_none() {
                    (self.form.internal, self.built) = (Some(on), Some(0));
                    update::switch(on, self.send.clone());
                }
                return;
            }
            Pick::Tool(t) => self.switch_tool(t),
            Pick::LimitBar(v) => self.cfg.limits_show = v.into(),
            Pick::Sound(i) => {
                let (name, .., sound) = sounds::ALL[i];
                let on = !sounds::on(&self.cfg.sounds, name);
                self.cfg.sounds.each.insert(name.into(), on);
                // What was just switched on is heard at once.
                if on {
                    self.sounds.always(&self.cfg, sound);
                }
            }
        }
        self.cfg.save();
    }

    /// An agent without a name and a command was only looked at.
    pub fn prune(&mut self) {
        self.form.at = None;
        self.form.sure = false;
        self.vault_forget();
        if !matches!(self.form.page, Some(Page::Quick(_))) && self.cfg.quick.iter().any(|q| q.text.trim().is_empty()) {
            self.cfg.quick.retain(|q| !q.text.trim().is_empty());
            self.quick_changed();
        }
        if matches!(self.form.page, Some(Page::Own(_))) || matches!(self.form.from, Some(Page::Own(_))) {
            return;
        }
        let n = self.cfg.agents.len();
        self.cfg.agents.retain(|a| !(a.name.trim().is_empty() && a.command.trim().is_empty()));
        if n != self.cfg.agents.len() {
            self.cfg.save();
        }
    }

    pub fn slide_to(&mut self, s: Slide, x: f32) {
        let Some(r) = self.form.tracks.iter().find(|t| t.0 == s).map(|t| t.1) else { return };
        let t = ((x - r.x) / r.w.max(1.0)).clamp(0.0, 1.0);
        if let Some((v, to)) = self.wall_mut().and_then(|w| wall_slide(w, s, t)) {
            if *v != to {
                *v = to;
                self.wake();
            }
            return;
        }
        let (m, g) = (&mut self.cfg.motion, &mut self.cfg.glass);
        let (v, to) = match s {
            Slide::Glow => (&mut self.cfg.glow, step(t, 0.05)),
            Slide::Corners => (&mut self.cfg.corners, step(t, 0.05)),
            Slide::Size => (&mut self.cfg.text, (10.0 + t * 10.0).round()),
            Slide::Speed => (&mut m.speed, speed_at(t)),
            Slide::Strength => (&mut m.strength, step(t * 2.0, 0.05)),
            Slide::Blur => (&mut g.blur, step(t, 0.05)),
            Slide::Bend => (&mut g.bend, step(t, 0.05)),
            Slide::Tint => (&mut g.tint, step(t, 0.05)),
            Slide::Shine => (&mut g.shine, step(t, 0.05)),
            Slide::Backdrop => (&mut g.backdrop, step(t, 0.05)),
            Slide::Fade => (&mut self.cfg.field.fade, step(t * 2.0, 0.05)),
            Slide::Sway => (&mut m.sway, step(t * 3.0, 0.05)),
            Slide::Pace => (&mut m.pace, pace_at(t)),
            Slide::Volume => (&mut self.cfg.sounds.volume, step(t, 0.05)),
            Slide::Sure => (&mut self.cfg.boost.from, step(t, 0.05)),
            _ => return,
        };
        if *v != to {
            *v = to;
            self.apply();
            if s == Slide::Glow {
                self.light.flare(1.0, self.now, 0.7);
            }
        }
    }
    /// A slider was let go: now the terminals may take their new size.
    pub fn slid(&mut self, s: Slide) {
        self.cfg.save();
        if s == Slide::Volume {
            self.sounds.always(&self.cfg, Sound::Done);
        }
        self.arrange(false);
    }
    fn slide_value(&self, s: Slide) -> (f32, String) {
        let percent = |v: f32| format!("{} %", (v * 100.0).round());
        let (m, g) = (&self.cfg.motion, &self.cfg.glass);
        let w = self.wall().cloned().unwrap_or_default();
        match s {
            Slide::Zoom => ((w.zoom - 1.0) / 3.0, percent(w.zoom)),
            Slide::Across => (w.x, percent(w.x)),
            Slide::Down => (w.y, percent(w.y)),
            Slide::Opacity => (w.opacity, percent(w.opacity)),
            Slide::Soft => (w.blur, percent(w.blur)),
            Slide::Colour => (w.colour / 2.0, percent(w.colour)),
            Slide::Cover => (w.cover, percent(w.cover)),
            Slide::Over => (w.light, percent(w.light)),
            Slide::Glow => (self.cfg.glow, percent(self.cfg.glow)),
            Slide::Corners => (self.cfg.corners, percent(self.cfg.corners)),
            Slide::Size => ((self.cfg.text - 10.0) / 10.0, format!("{}", self.cfg.text)),
            Slide::Speed => ((m.speed / 0.5).max(1.0).log(4.0), percent(m.speed)),
            Slide::Strength => (m.strength / 2.0, percent(m.strength)),
            Slide::Blur => (g.blur, percent(g.blur)),
            Slide::Bend => (g.bend, percent(g.bend)),
            Slide::Tint => (g.tint, percent(g.tint)),
            Slide::Shine => (g.shine, percent(g.shine)),
            Slide::Backdrop => (g.backdrop, percent(g.backdrop)),
            Slide::Fade => (self.cfg.field.fade / 2.0, percent(self.cfg.field.fade)),
            Slide::Sway => (m.sway / 3.0, percent(m.sway)),
            Slide::Pace => ((m.pace / 0.25).max(1.0).log(16.0), percent(m.pace)),
            Slide::Volume => (self.cfg.sounds.volume, percent(self.cfg.sounds.volume)),
            Slide::Sure => (self.cfg.boost.from, percent(self.cfg.boost.from)),
        }
    }

    // ── Input fields ──

    fn own(&self) -> Option<&Own> {
        if let Some(Page::Own(i)) = self.form.page { self.cfg.agents.get(i) } else { None }
    }
    fn quick_page(&self) -> Option<&Quick> {
        if let Some(Page::Quick(i)) = self.form.page { self.cfg.quick.get(i) } else { None }
    }
    fn text_of(&self, f: &Field) -> String {
        match f {
            Field::Button => self.quick_page().map_or(String::new(), |q| q.name.clone()),
            Field::Message => self.quick_page().map_or(String::new(), |q| q.text.clone()),
            Field::Hex(h) => self.hue(h),
            Field::Name => self.own().map_or(String::new(), |a| a.name.clone()),
            Field::Command => self.own().map_or(String::new(), |a| a.command.clone()),
            Field::Limits => self.own().map_or(String::new(), |a| a.limits_command.clone()),
            Field::Vault(s) => self.safe.text(*s),
            Field::Voice(id) => self.cfg.voice_models.get(*id).cloned().unwrap_or_default(),
            Field::Decider => self.cfg.boost.gate_model.clone(),
            Field::Writer => boost::who(&self.cfg.boost).and_then(|w| self.cfg.boost.models.get(w.id)).cloned().unwrap_or_default(),
            Field::Wishes => self.cfg.boost.style.clone(),
            Field::Names => self.cfg.boost.names.clone(),
        }
    }
    pub fn edit_field(&mut self, f: Field) {
        let t = self.text_of(&f);
        self.form.edit.set(&t);
        self.form.at = Some(f);
        self.wake();
    }
    /// Takes over what stands in the input field.
    fn typed_field(&mut self) {
        let Some(f) = self.form.at.clone() else { return };
        let t = self.form.edit.text.clone();
        // An empty field means the standard model.
        let put = |to: &mut std::collections::BTreeMap<String, String>, id: &str| {
            if t.trim().is_empty() { to.remove(id) } else { to.insert(id.into(), t.trim().into()) };
        };
        let b = &mut self.cfg.boost;
        match f {
            Field::Vault(s) => return self.safe.type_in(s, t),
            Field::Voice(id) => put(&mut self.cfg.voice_models, id),
            Field::Writer => {
                if let Some(w) = boost::who(b) {
                    put(&mut b.models, w.id);
                }
            }
            Field::Decider => b.gate_model = t.trim().into(),
            Field::Wishes => b.style = t,
            Field::Names => b.names = t,
            Field::Button | Field::Message => {
                let Some(Page::Quick(i)) = self.form.page else { return };
                let Some(q) = self.cfg.quick.get_mut(i) else { return };
                if f == Field::Button { q.name = t } else { q.text = t }
                return self.quick_changed();
            }
            Field::Hex(h) => {
                // Half a colour is not one yet.
                if t.trim().is_empty() || theme::read(&t).is_some() {
                    self.set_hue(&h, theme::read(&t).map_or(String::new(), theme::write));
                }
                return;
            }
            _ => {
                let Some(Page::Own(i)) = self.form.page else { return };
                let Some(a) = self.cfg.agents.get_mut(i) else { return };
                match f {
                    Field::Name => {
                        let old = std::mem::replace(&mut a.name, t.clone());
                        if let Some(c) = self.cfg.colors.agent.remove(&old) {
                            self.cfg.colors.agent.insert(t, c);
                        }
                    }
                    Field::Command => a.command = t,
                    _ => a.limits_command = t,
                }
            }
        }
        self.cfg.save();
    }
    /// Leaves the field. A command for limits runs only now, not after every letter.
    pub fn leave_field(&mut self) {
        match self.form.at.take() {
            Some(Field::Limits | Field::Name) => self.follow_plan(),
            _ => {}
        }
    }
    pub fn insert_field(&mut self, t: &str) {
        let t: String = t.trim_matches(['\n', '\r']).chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        self.form.edit.insert(&t);
        self.typed_field();
    }
    pub fn caret_in(&mut self, f: &Field, x: f32) -> usize {
        let Some((r, shift)) = self.form.inputs.iter().find(|i| i.0 == *f).map(|i| (i.1, i.2)) else { return 0 };
        let text = &self.form.edit.text;
        if matches!(f, Field::Vault(s) if s.hidden()) {
            let i = self.t.nearest(&self.b, &dots(text), x - r.x - 12.0 + shift, 14.0, 420) / DOT.len();
            return text.char_indices().nth(i).map_or(text.len(), |c| c.0);
        }
        self.t.nearest(&self.b, text, x - r.x - 12.0 + shift, 14.0, 420)
    }

    /// Keys while an input field has them.
    pub fn field_key(&mut self, key: &Key, letter: Option<char>, text: Option<&str>) {
        let (ctrl, shift) = (self.mods.control_key(), self.mods.shift_key());
        let e = &mut self.form.edit;
        match key {
            Key::Named(NamedKey::Enter) if matches!(self.form.at, Some(Field::Vault(_))) => {
                self.leave_field();
                return self.vault_enter();
            }
            Key::Named(NamedKey::Escape | NamedKey::Enter) => return self.leave_field(),
            Key::Named(NamedKey::Tab) => {
                let l: Vec<Field> = self.form.inputs.iter().map(|i| i.0.clone()).collect();
                let i = l.iter().position(|f| Some(f) == self.form.at.as_ref()).unwrap_or(0);
                self.leave_field();
                if let Some(f) = l.get((i + if shift { l.len().max(1) - 1 } else { 1 }) % l.len().max(1)) {
                    self.edit_field(f.clone());
                    self.form.edit.all();
                }
                return;
            }
            Key::Named(NamedKey::ArrowLeft) => return e.left(ctrl, shift),
            Key::Named(NamedKey::ArrowRight) => return e.right(ctrl, shift),
            Key::Named(NamedKey::Home) => return e.go(0, shift),
            Key::Named(NamedKey::End) => {
                let n = e.text.len();
                return e.go(n, shift);
            }
            Key::Named(NamedKey::Backspace) => e.backspace(ctrl),
            Key::Named(NamedKey::Delete) => e.delete(ctrl),
            Key::Named(NamedKey::Space) => e.insert(" "),
            _ if ctrl => match letter {
                Some('a') => return e.all(),
                Some('c' | 'x') if matches!(self.form.at, Some(Field::Vault(s)) if s.hidden()) => return,
                Some('c' | 'x') => {
                    let Some(t) = e.picked_text().map(String::from) else { return };
                    if letter == Some('x') {
                        e.cut();
                    }
                    self.copy(t);
                }
                Some('v') => {
                    let t = self.clip_text();
                    return self.insert_field(&t);
                }
                Some('u') => e.set(""),
                Some('w') => e.backspace(true),
                _ => return,
            },
            _ => match text.filter(|t| !t.chars().any(char::is_control)) {
                Some(t) => e.insert(t),
                None => return,
            },
        }
        self.typed_field();
    }

    // ── What stands in the window ──

    fn title(&self) -> String {
        match self.form.page {
            Some(Page::Known(i)) => AGENTS[i].2.into(),
            Some(Page::Color(ref h)) => self.hue_name(h),
            Some(Page::Terminal) => self.lang.t(T::terminal_colors).into(),
            Some(Page::Walls) => self.lang.t(T::walls).into(),
            Some(Page::Writer) => self.lang.t(T::writer).into(),
            Some(Page::How) => self.lang.t(T::how).into(),
            Some(Page::Missing) => self.lang.t(T::missing).into(),
            Some(Page::Language) => self.lang.t(T::language).into(),
            Some(Page::Spoken) => self.lang.t(T::spoken).into(),
            Some(Page::Key(id)) => format!("{} {}", self.lang.t(T::key_for), voice::api(id).map_or("", |a| a.name)),
            Some(Page::Vault(ref n)) => self.vault_title(n),
            Some(Page::Quick(_)) => self.quick_page().map(|q| q.label().to_string()).filter(|n| !n.is_empty()).unwrap_or(self.lang.t(T::quick_new).into()),
            Some(Page::Own(_)) => self.own().map(|a| a.name.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or(self.lang.t(T::new_agent).into()),
            None => TABS.iter().find(|t| t.0 == self.form.tab).map_or("", |t| self.lang.t(t.1)).into(),
        }
    }

    fn color_row(&self, h: Hue) -> Row {
        let text = if matches!(h, Hue::Agent(_)) { self.lang.t(T::color).into() } else { self.hue_name(&h) };
        Row::Color { text, h }
    }
    fn options(&self, text: T, l: Vec<(String, Pick, bool)>) -> Row {
        Row::Choice { text: self.lang.t(text).into(), options: l.into_iter().map(|(t, p, on)| (t, Act::Choose(p), on)).collect() }
    }
    pub fn limits_show_row(&self) -> Row {
        let l = self.lang;
        let now = match self.cfg.limits_show.as_str() {
            "5h" => "5h",
            "week" => "week",
            _ => "",
        };
        self.options(
            T::limits_show,
            vec![
                (l.t(T::highest).into(), Pick::LimitBar(""), now.is_empty()),
                ("5h".into(), Pick::LimitBar("5h"), now == "5h"),
                (l.t(T::week).into(), Pick::LimitBar("week"), now == "week"),
            ],
        )
    }
    fn toggle_row(&self, text: T, on: bool, t: Toggle) -> Row {
        Row::Switch { logo: None, text: self.lang.t(text).into(), on, act: Act::Toggle(t) }
    }
    pub fn slider(&self, text: T, s: Slide) -> Row {
        Row::Slider { text: self.lang.t(text).into(), s }
    }

    fn settings_rows(&mut self) -> Vec<Row> {
        let l = self.lang;
        let mut rows = match (&self.form.page, self.form.tab) {
            (Some(Page::Known(i)), _) => {
                let mut v = vec![Row::Switch { logo: None, text: l.t(T::offer).into(), on: self.offered(*i), act: Act::Offer(*i) }];
                if self.cfg.colors.agents {
                    v.push(self.color_row(Hue::Agent(AGENTS[*i].0.into())));
                }
                v.extend(self.vault_key_rows(&format!("agent:{}", AGENTS[*i].0), known::wanted(AGENTS[*i].0), true));
                v
            }
            // The title of the window says already whose key it is.
            (Some(Page::Key(id)), _) => self.card_rows(&Card::Key(id)).split_off(1),
            (Some(Page::Vault(n)), _) => self.vault_page_rows(n),
            (None, Tab::Vault) => self.vault_rows(),
            (Some(Page::Own(i)), _) => self.agent_rows(*i),
            (Some(Page::Quick(i)), _) => {
                let Some(q) = self.cfg.quick.get(*i) else { return vec![] };
                vec![
                    Row::Input { text: l.t(T::quick_text).into(), f: Field::Message, hint: l.t(T::q_check_2).into() },
                    Row::Input { text: l.t(T::quick_name).into(), f: Field::Button, hint: if q.text.trim().is_empty() { l.t(T::q_check).into() } else { q.text.trim().into() } },
                    Row::Switch { logo: None, text: l.t(T::quick_send).into(), on: q.send, act: Act::QuickSend(*i) },
                    Row::Note(l.t(T::quick_slot).into()),
                    Row::Title(String::new()),
                    item(icons::X, l.t(if self.form.sure { T::remove_sure } else { T::quick_remove }), Act::RemoveQuick(*i)),
                ]
            }
            (Some(Page::Color(h)), _) => vec![Row::Picker(h.clone()), Row::Paint { text: l.t(T::ready_made).into(), h: h.clone() }],
            (Some(Page::Terminal), _) => {
                let now = theme::TERMINALS.iter().position(|p| p.0.eq_ignore_ascii_case(&self.cfg.colors.terminal)).unwrap_or(0);
                let mut v = vec![Row::Title(l.t(T::sets).into())];
                v.extend(theme::TERMINALS.iter().enumerate().map(|(i, p)| Row::Dots { text: p.0.into(), dots: p.1, tick: i == now, act: Act::Terminal(i) }));
                v.extend([Row::Title(l.t(T::single).into()), Row::Sixteen]);
                if !self.cfg.colors.sixteen.is_empty() {
                    v.push(item(icons::RESET, l.t(T::single_reset), Act::PlainSixteen));
                }
                v
            }
            (Some(Page::Walls), _) => self.wall_rows(),
            (Some(Page::Writer), _) => self.writer_rows(),
            (Some(Page::How), _) => self.how_rows(),
            (Some(Page::Missing), _) => {
                let mut v = vec![Row::Note(l.t(T::missing_why).into())];
                if cfg!(windows) {
                    v.push(Row::Note(l.t(T::missing_wsl).into()));
                }
                v.push(Row::Title(l.t(T::missing_list).into()));
                v.extend((0..AGENTS.len()).filter(|i| !self.agents.contains(i)).map(|i| Row::Item { icon: None, logo: icons::logo(AGENTS[i].0).or(Some("")), text: AGENTS[i].2.into(), sub: String::new(), right: AGENTS[i].1.into(), tick: false, act: Act::Nothing }));
                v
            }
            (Some(Page::Language), _) => {
                let set = self.cfg.language.trim().to_string();
                let mut v = vec![language(l.t(T::as_computer), lang::pick("").name(), set.is_empty(), Act::Language(""))];
                for k in Lang::all() {
                    // Without a font its own name would be a row of boxes, and so would be the window.
                    let can = self.t.can(k.name());
                    v.push(if can { language(k.name(), "", !set.is_empty() && k == l, Act::Language(k.code())) } else { language(k.english(), l.t(T::no_font), false, Act::Nothing) });
                }
                v
            }
            (Some(Page::Spoken), _) => {
                let set = lang::spoken(&self.cfg.spoken);
                let mut v = vec![Row::Note(l.t(T::spoken_why).into()), language(l.t(T::spoken_any), "", set.is_none(), Act::Spoken(""))];
                for k in Lang::all() {
                    let name = if self.t.can(k.name()) { k.name() } else { k.english() };
                    v.push(language(name, "", set == Some(k), Act::Spoken(k.code())));
                }
                v
            }
            (None, Tab::General) => vec![
                Row::Go { text: l.t(T::language).into(), logo: None, value: l.name().into(), page: Page::Language },
                self.toggle_row(T::copy_select, self.cfg.copy_on_select, Toggle::Copy),
                self.toggle_row(T::programs_ask, self.cfg.programs_ask, Toggle::Programs),
                self.toggle_row(T::show_context, self.cfg.context, Toggle::Full),
                self.slider(T::size, Slide::Size),
                Row::Title(l.t(T::notify).into()),
                self.toggle_row(T::sound_asks, self.cfg.notify.asks, Toggle::NotifyAsks),
                self.toggle_row(T::sound_done, self.cfg.notify.done, Toggle::NotifyDone),
            ],
            (None, Tab::Look) => {
                let line = || Row::Title(String::new());
                let mut v = vec![Row::Go { text: l.t(T::walls).into(), logo: None, value: self.wall_name(), page: Page::Walls }, line(), self.color_row(Hue::Accent), self.color_row(Hue::Field)];
                if self.cfg.glass.on {
                    v.push(self.color_row(Hue::Behind));
                }
                v.extend([self.color_row(Hue::Asks), self.slider(T::glow, Slide::Glow), self.slider(T::corners, Slide::Corners)]);
                v.extend([Row::Title(l.t(T::text_field).into()), self.toggle_row(T::field_frame, self.cfg.field.frame, Toggle::Frame)]);
                if !self.cfg.field.frame {
                    v.push(self.slider(T::field_fade, Slide::Fade));
                }
                v.push(line());
                v.extend([Hue::Ground, Hue::Cards, Hue::Text, Hue::Quiet, Hue::Link].map(|h| self.color_row(h)));
                v.push(Row::Dots { text: l.t(T::terminal_colors).into(), dots: theme::sixteen(&self.cfg.colors), tick: false, act: Act::Page(Some(Page::Terminal)) });
                v.extend([line(), item(icons::RESET, l.t(T::plain), Act::Plain)]);
                v
            }
            (None, Tab::Glass) => {
                let mut v = vec![self.toggle_row(T::glass_on, self.cfg.glass.on, Toggle::Glass)];
                if self.cfg.glass.on {
                    v.extend([(T::glass_bend, Slide::Bend), (T::glass_blur, Slide::Blur), (T::glass_tint, Slide::Tint), (T::glass_shine, Slide::Shine)].map(|(t, s)| self.slider(t, s)));
                    v.extend([Row::Title(String::new()), self.slider(T::glass_back, Slide::Backdrop), Row::Title(String::new()), item(icons::RESET, l.t(T::glass_plain), Act::PlainGlass)]);
                }
                v
            }
            (None, Tab::Motion) => {
                let mut v = vec![
                    self.slider(T::speed, Slide::Speed),
                    self.slider(T::strength, Slide::Strength),
                    Row::Title(String::new()),
                    self.toggle_row(T::move_windows, self.cfg.motion.windows, Toggle::Windows),
                    self.toggle_row(T::glow_words, self.cfg.words, Toggle::Words),
                    self.toggle_row(T::move_field, self.cfg.motion.field, Toggle::Field),
                    self.toggle_row(T::move_hover, self.cfg.motion.hover, Toggle::Hover),
                ];
                // Without glass there is no light behind it.
                if self.cfg.glass.on {
                    v.extend([Row::Title(l.t(T::light_behind).into()), self.toggle_row(T::glass_wander, self.cfg.glass.wander, Toggle::Wander), self.toggle_row(T::follow, self.cfg.motion.follow, Toggle::Follow)]);
                    if self.cfg.motion.follow {
                        v.extend([self.slider(T::sway, Slide::Sway), self.slider(T::pace, Slide::Pace)]);
                    }
                }
                v
            }
            (None, Tab::Sounds) => {
                let s = &self.cfg.sounds;
                let mut v = vec![self.toggle_row(T::sounds_on, s.on, Toggle::Sounds)];
                if s.on {
                    v.extend([self.slider(T::volume, Slide::Volume), Row::Title(String::new())]);
                    v.extend(sounds::ALL.iter().enumerate().map(|(i, a)| Row::Switch { logo: None, text: l.t(a.1).into(), on: sounds::on(s, a.0), act: Act::Choose(Pick::Sound(i)) }));
                }
                v
            }
            (None, Tab::Tools) => {
                let mut v = vec![Row::Note(l.t(T::tools_how).into())];
                v.extend(self.all_tools().into_iter().map(Row::Tool));
                v
            }
            (None, Tab::Boost) => self.boost_rows(),
            (None, Tab::Quick) => {
                let mut v = vec![Row::Note(l.t(if self.cfg.quick.is_empty() { T::quick_none } else { T::quick_how }).into())];
                if !self.cfg.quick.is_empty() {
                    v.push(Row::Title(l.t(T::quick_yours).into()));
                    v.extend(self.cfg.quick.iter().enumerate().map(|(i, q)| Row::Item {
                        icon: None,
                        logo: None,
                        text: q.label().into(),
                        sub: if q.name.trim().is_empty() { String::new() } else { q.text.trim().into() },
                        right: if i < 9 { format!("{} {}", l.t(T::ctrl), i + 1) } else { String::new() },
                        tick: false,
                        act: Act::Page(Some(Page::Quick(i))),
                    }));
                }
                v.push(item(icons::PLUS, l.t(T::quick_add), Act::AddQuick(None)));
                let left: Vec<usize> = (0..SUGGESTED.len()).filter(|i| !self.cfg.quick.iter().any(|q| Lang::all().any(|k| q.text == k.t(SUGGESTED[*i].1)))).collect();
                if !left.is_empty() {
                    v.push(Row::Title(l.t(T::ready_made).into()));
                    v.extend(left.into_iter().map(|i| Row::Item { icon: None, logo: None, text: l.t(SUGGESTED[i].0).into(), sub: l.t(SUGGESTED[i].1).into(), right: "+".into(), tick: false, act: Act::AddQuick(Some(i)) }));
                }
                v
            }
            (None, Tab::Agents) => {
                let mut v = vec![self.toggle_row(T::agent_colors, self.cfg.colors.agents, Toggle::AgentColors), Row::Title(l.t(T::own_agents).into())];
                v.extend(self.cfg.agents.iter().enumerate().map(|(i, a)| Row::Agent { logo: None, text: a.name.clone(), sub: a.command.clone(), color: self.color_of(&a.name), act: Act::Page(Some(Page::Own(i))) }));
                v.push(item(icons::PLUS, l.t(T::add_agent), Act::AddAgent));
                v.push(item(icons::HELP, l.t(T::missing), Act::Missing));
                if !self.agents.is_empty() {
                    v.push(Row::Title(l.t(T::installed).into()));
                    v.extend(self.agents.iter().map(|&i| Row::Agent { logo: icons::logo(AGENTS[i].0), text: AGENTS[i].2.into(), sub: self.vault_key(&format!("agent:{}", AGENTS[i].0)).unwrap_or_default(), color: self.color_of(AGENTS[i].0), act: Act::Page(Some(Page::Known(i))) }));
                }
                v
            }
            (None, Tab::Limits) => {
                let mut v = vec![self.limits_show_row(), Row::Title(String::new())];
                for s in &SERVICES {
                    let on = self.subscribed(s.id, s.name);
                    v.push(Row::Switch { logo: Some(icons::logo(s.id).unwrap_or("")), text: s.name.into(), on, act: Act::Subscribe(s.id) });
                    if on && !self.told(s.name) {
                        v.extend(self.help_rows(s.id));
                    }
                }
                let mine = |n: &str| SERVICES.iter().any(|s| s.name.eq_ignore_ascii_case(n)) || self.cfg.agents.iter().any(|a| a.name == n);
                v.extend(self.limits.iter().filter(|q| !mine(&q.name)).map(|q| Row::Switch { logo: Some(""), text: q.name.clone(), on: self.shown(&q.name), act: Act::ShowLimit(q.name.clone()) }));
                v
            }
            (None, Tab::Voice) => {
                let mut v = self.card_rows(&Card::Voice);
                // The model stands below the service that is in use.
                let at = v.iter().position(|r| matches!(r, Row::Item { tick: true, act: Act::VoiceUse(id), .. } if *id != voice::LOCAL));
                if let (Some(at), Some(a)) = (at, voice::api(&self.cfg.voice)) {
                    v.insert(at + 1, Row::Input { text: l.t(T::model_id).into(), f: Field::Voice(a.id), hint: a.model.into() });
                }
                let value = lang::spoken(&self.cfg.spoken).map_or(l.t(T::spoken_any), |k| if self.t.can(k.name()) { k.name() } else { k.english() });
                v.insert(0, Row::Go { text: l.t(T::spoken).into(), logo: None, value: value.into(), page: Page::Spoken });
                v
            }
        };
        if let (None, Tab::General, Some(on)) = (&self.form.page, self.form.tab, self.form.internal) {
            rows.push(Row::Title(String::new()));
            rows.push(self.options(T::version, vec![(l.t(T::internal).into(), Pick::Internal(true), on), (l.t(T::public).into(), Pick::Internal(false), !on)]));
        }
        rows
    }

    fn boost_rows(&self) -> Vec<Row> {
        let (l, b) = (self.lang, &self.cfg.boost);
        let mut v = vec![self.toggle_row(T::boost_on, b.on, Toggle::Boost)];
        if !b.on {
            return v;
        }
        let names: Vec<&str> = self.form.hooked.iter().filter_map(|h| AGENTS.iter().find(|a| a.0 == *h).map(|a| a.2)).collect();
        v.extend(names.iter().map(|n| Row::Note(l.t(T::boost_itself).replace("{}", n))));
        v.push(Row::Title(String::new()));
        v.push(self.options(T::boost_which, [("model", T::gate_model), ("rule", T::gate_rule), ("all", T::gate_all)].map(|(id, t)| (l.t(t).to_string(), Pick::Gate(id), b.gate == id)).into()));
        if b.gate == "model" && boost::can_decide() {
            v.push(Row::Input { text: l.t(T::decider).into(), f: Field::Decider, hint: boost::DECIDER.into() });
            v.push(self.slider(T::from, Slide::Sure));
        } else if b.gate == "model" {
            v.push(Row::Note(l.t(T::decider_key).into()));
            v.extend(self.need_key("openrouter", "OPENROUTER_API_KEY", boost::DECIDER_PAGE));
        }
        v.push(Row::Title(String::new()));
        let w = boost::who(b);
        let by = w.map_or(l.t(T::not_there).to_string(), |w| format!("{}  {}", w.name, boost::model(b, w)));
        let mode = boost::MODES.iter().find(|m| m.0 == b.mode).unwrap_or(&boost::MODES[0]);
        v.push(Row::Go { text: l.t(T::writer).into(), logo: w.and_then(|w| icons::logo(w.logo)), value: by, page: Page::Writer });
        v.push(Row::Go { text: l.t(T::how).into(), logo: None, value: l.t(mode.1).into(), page: Page::How });
        v.extend([Row::Title(String::new()), self.toggle_row(T::boost_context, b.context, Toggle::Context), self.toggle_row(T::boost_review, b.review, Toggle::Review)]);
        v
    }
    fn writer_rows(&self) -> Vec<Row> {
        let (l, b) = (self.lang, &self.cfg.boost);
        let now = boost::who(b);
        let mut v = vec![];
        for (title, plan) in [(T::by_plan, true), (T::by_api, false)] {
            v.push(Row::Title(l.t(title).into()));
            for w in boost::WRITERS.iter().filter(|w| matches!(w.way, Way::Plan(_)) == plan) {
                let tick = now.is_some_and(|n| n.id == w.id);
                let right = if w.ready() { String::new() } else { l.t(if plan { T::not_there } else { T::needs_key }).into() };
                v.push(Row::Item { icon: None, logo: icons::logo(w.logo).or(Some("")), text: w.name.into(), sub: String::new(), right, tick, act: Act::Choose(Pick::Writer(w.id)) });
                if let Some(Way::Key(env, page, _)) = tick.then_some(&w.way) {
                    v.extend(if w.ready() { self.vault_key_rows(w.id, &[env], false) } else { self.need_key(w.id, env, page) });
                }
            }
        }
        let Some(w) = now else { return v };
        let model = boost::model(b, w);
        let known = if matches!(w.way, Way::Plan(_)) { models::of(&self.models, w.id) } else { vec![] };
        v.push(Row::Title(l.t(T::model).into()));
        v.push(Row::Input { text: l.t(T::model_id).into(), f: Field::Writer, hint: w.model.into() });
        // The levels that this model has, or those that nearly every one has.
        let has = known.iter().find(|m| m.id == model).map(|m| m.efforts.clone()).filter(|e| !e.is_empty()).unwrap_or(["low", "medium", "high"].map(String::from).into());
        let mut o = vec![(l.t(T::effort_own).to_string(), Pick::Effort(String::new()), b.effort.is_empty())];
        o.extend(has.into_iter().map(|e| (models::label(&e), Pick::Effort(e.clone()), b.effort == e)));
        v.push(self.options(T::effort, o));
        v.extend(known.into_iter().map(|m| Row::Item { icon: None, logo: None, text: m.name, sub: String::new(), right: String::new(), tick: m.id == model, act: Act::Choose(Pick::Model(m.id)) }));
        v
    }
    fn how_rows(&self) -> Vec<Row> {
        let (l, b) = (self.lang, &self.cfg.boost);
        let mut v: Vec<Row> = boost::MODES.iter().map(|m| Row::Item { icon: None, logo: None, text: l.t(m.1).into(), sub: l.t(m.2).into(), right: String::new(), tick: b.mode == m.0, act: Act::Choose(Pick::Mode(m.0)) }).collect();
        v.push(Row::Title(String::new()));
        if boost::goes_far(&b.mode) {
            v.push(self.options(T::level, boost::LEVELS.iter().map(|k| (l.t(k.1).to_string(), Pick::Level(k.0), b.level == k.0)).collect()));
        }
        if b.mode != "english" {
            v.push(self.options(T::write_in, vec![("English".into(), Pick::English(true), b.english), (l.t(T::as_typed).into(), Pick::English(false), !b.english)]));
        }
        v.push(Row::Input { text: l.t(T::wishes).into(), f: Field::Wishes, hint: l.t(T::wishes_hint).into() });
        v.push(Row::Input { text: l.t(T::names).into(), f: Field::Names, hint: "Synagy Code, Tauri".into() });
        v
    }

    fn agent_rows(&self, i: usize) -> Vec<Row> {
        let l = self.lang;
        let Some(a) = self.cfg.agents.get(i) else { return vec![] };
        let mut v = vec![
            Row::Input { text: l.t(T::name).into(), f: Field::Name, hint: String::new() },
            Row::Input { text: l.t(T::command).into(), f: Field::Command, hint: "aider --model sonnet".into() },
        ];
        if self.cfg.colors.agents {
            v.push(self.color_row(Hue::Agent(a.name.clone())));
        }
        v.push(Row::Title(l.t(T::limits_of).into()));
        let pick = |logo: Option<&'static str>, text: &str, id: &'static str| Row::Item { icon: None, logo, text: text.into(), sub: String::new(), right: String::new(), tick: a.limits == id, act: Act::PlanOf(i, id) };
        v.push(pick(Some(" "), l.t(T::none), ""));
        v.push(pick(Some(" "), l.t(T::own_command), "command"));
        if a.limits == "command" {
            v.push(Row::Input { text: l.t(T::command).into(), f: Field::Limits, hint: "echo 5h 17% (3h02)".into() });
            if let Some((_, Err(_))) = self.found.iter().find(|f| f.0 == Source::Own(a.name.clone())) {
                v.push(Row::Note(l.t(T::no_numbers).into()));
            }
        }
        for s in &SERVICES {
            v.push(pick(Some(icons::logo(s.id).unwrap_or("")), s.name, s.id));
            if a.limits == s.id && !self.told(s.name) {
                v.extend(self.help_rows(s.id));
            }
        }
        v.push(Row::Title(String::new()));
        v.push(item(icons::X, l.t(if self.form.sure { T::remove_sure } else { T::remove_agent }), Act::RemoveAgent(i)));
        v
    }

    /// What is missing before the limits of a service can be shown.
    fn help_rows(&self, id: &'static str) -> Vec<Row> {
        let l = self.lang;
        let Some(s) = limits::service(id) else { return vec![] };
        let i = SERVICES.iter().position(|k| k.id == id).unwrap_or(0);
        let r = self.found.iter().find(|f| f.0 == Source::Service(i)).map(|f| &f.1);
        let mut v = vec![];
        match (s.needs, r) {
            (Needs::Program(p), Some(Err(e))) => {
                let t = if *e == Problem::Missing { T::install_it } else { T::sign_in };
                v.push(Row::Note(l.t(t).replace("{}", p)));
            }
            (Needs::Key(env, page), r) if !s.ready() || matches!(r, Some(Err(Problem::Refused | Problem::Missing))) => {
                if s.ready() {
                    v.push(Row::Note(l.t(T::key_wrong).into()));
                }
                v.extend(self.need_key(id, env, page));
            }
            (_, Some(Err(Problem::Says(t)))) => v.push(Row::Note(format!("{} {t}", l.t(T::no_answer)))),
            _ => {}
        }
        // The one from the vault stands there as long as it is used.
        if let (Needs::Key(env, _), false) = (s.needs, v.iter().any(|r| matches!(r, Row::Key { .. }))) {
            v.splice(0..0, self.vault_key_rows(id, &[env], false));
        }
        v
    }
    /// How a service gets its key: from the vault if a fitting one is in there, or else as a new one.
    pub fn need_key(&self, id: &'static str, env: &'static str, page: &'static str) -> Vec<Row> {
        let mut v = self.vault_key_rows(id, &[env], true);
        if v.is_empty() || self.safe.others == id {
            v.extend([item(icons::LINK, self.lang.t(T::key_get), Act::KeyPage(page)), item(icons::CLIP, self.lang.t(T::key_paste), Act::KeyFor(id))]);
        }
        v
    }

    // ── Drawing ──

    /// The sections at the left.
    fn paint_list(&mut self, r: Rect, tight: bool) {
        let step = line_height(r.h);
        let mut y = r.y;
        for (tab, text, icon, group) in TABS {
            let Some(g) = group else {
                self.section(Rect::new(r.x, y, r.w, step - 4.0), tab, text, icon, 15.0, tight);
                y += step;
                continue;
            };
            // The whole group is drawn at its first section.
            if TABS.iter().find(|t| t.3 == group).is_none_or(|t| t.0 != tab) {
                continue;
            }
            let l: Vec<_> = TABS.iter().filter(|t| t.3 == group).collect();
            let k = self.unfolded(g);
            let one = step * SUB;
            let more = k * (one * l.len() as f32 + 2.0);
            let body = Rect::new(r.x, y, r.w, step - 4.0 + more);
            self.b.boxed(body, 14.0, veil(0.045 * k));
            self.group(Rect { h: step - 4.0, ..body }, g, k, tight);
            if k > 0.01 {
                let alpha = self.b.alpha;
                self.b.clip = Rect { y: y + step - 4.0, h: more, ..body };
                self.b.alpha = alpha * k;
                for (i, t) in l.iter().enumerate() {
                    // They come out from below the name.
                    let at = y + step - 2.0 + one * (i as f32 - 1.0 + k);
                    self.section(Rect::new(r.x + 4.0, at, r.w - 8.0, one - 2.0), t.0, t.1, t.2, SMALL, tight);
                }
                self.b.free(self.w, self.h);
                self.b.alpha = alpha;
            }
            y += step + more;
        }
    }

    /// How far a group is open, on its way there.
    fn unfolded(&mut self, g: Group) -> f32 {
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        format!("group{g:?}").hash(&mut hs);
        let to = (self.form.open == Some(g)) as u8 as f32;
        let s = self.slide.entry(hs.finish()).or_insert((Spring::unit(to, 320.0, 1.0), Spring::unit(0.0, 1.0, 1.0)));
        if s.0.t != to {
            s.0.t = to;
            self.awake = true;
        }
        s.0.x.clamp(0.0, 1.0)
    }

    /// The name of a group. While it is closed, it shows that the open section is one of its own.
    fn group(&mut self, q: Rect, g: Group, open: f32, tight: bool) {
        let Some(&(_, text, icon)) = GROUPS.iter().find(|k| k.0 == g) else { return };
        let act = Act::Fold(g);
        let own = if group_of(self.form.tab) == Some(g) { 1.0 - open } else { 0.0 };
        let k = self.warm(&act);
        self.b.boxed(q, 14.0, veil(0.1 * own + 0.06 * k * (1.0 - own)));
        let c = mix(mix(t3(), t1(), k), t1(), own);
        let arrow = icons::TURN[(open * (icons::TURN.len() - 1) as f32).round() as usize];
        if tight {
            self.icon(q.x + 18.0, q.cy(), icon, 18.0, 1.9, c);
            self.icon(q.right() - 9.0, q.cy(), arrow, 10.0, 2.4, c);
        } else {
            self.icon(q.x + 23.0, q.cy(), icon, 18.0, 1.9, c);
            let text = self.t.fit(&self.b, self.lang.t(text), q.w - 80.0, 15.0, 420);
            self.txt(q.x + 46.0, q.cy(), &text, 15.0, 420, c);
            self.icon(q.right() - 18.0, q.cy(), arrow, 13.0, 2.2, c);
        }
        self.hot(q, act);
    }

    /// One section, smaller if it belongs to a group.
    fn section(&mut self, q: Rect, tab: Tab, text: T, icon: &'static str, size: f32, tight: bool) {
        let act = Act::Tab(tab);
        let on = self.form.tab == tab;
        let sub = size < 15.0;
        let k = self.warm(&act);
        self.b.boxed(q, if sub { 10.0 } else { 14.0 }, veil(if on { 0.1 } else { 0.06 * k }));
        let c = if on { t1() } else { mix(t3(), t1(), k) };
        let x = q.x + if !sub { 23.0 } else if tight { 19.0 } else { 29.0 };
        self.icon(x, q.cy(), icon, if sub { 16.0 } else { 18.0 }, 1.9, c);
        if !tight {
            let text = self.t.fit(&self.b, self.lang.t(text), q.right() - x - 35.0, size, 420);
            self.txt(x + 23.0, q.cy(), &text, size, 420, c);
        }
        self.hot(q, act);
    }

    pub fn paint_settings(&mut self) {
        let r = Rect::new(0.0, 0.0, (self.w - 2.0 * G).min(800.0), (self.h - 2.0 * G).min(620.0));
        let r = Rect { x: ((self.w - r.w) / 2.0).round(), y: ((self.h - r.h) / 2.0).round(), ..r };
        self.card_r = r;
        let tight = r.w < 640.0;
        let o = self.card_o.x;
        self.b.free(self.w, self.h);
        self.b.alpha = o.clamp(0.0, 1.0);
        // It opens out of its middle.
        let body = r.inset((1.0 - o) * 22.0 * self.cfg.motion.strength.min(1.5));
        self.b.halo(body, 24.0, 44.0, theme::shade(0.85), -1.0, 0.0);
        self.body(body, 24.0, 0.36, ground(0x0f1016, 1.0), 0.11);
        self.hot(r, Act::Nothing);

        // As wide as the longest name, which differs from language to language. A group also has its arrow.
        let names = TABS.iter().map(|t| (t.1, if t.3.is_some() { SMALL } else { 15.0 }, if t.3.is_some() { 8.0 } else { 0.0 })).chain(GROUPS.iter().map(|g| (g.1, 15.0, 22.0)));
        let wide = names.map(|(t, size, more)| self.t.width(&self.b, self.lang.t(t), size, 420) + more).fold(0.0, f32::max);
        let nav = if tight { 60.0 } else { (wide + 74.0).clamp(196.0, 250.0) };
        self.paint_list(Rect::new(r.x + 10.0, r.y + 14.0, nav - 14.0, r.h - 28.0 - 24.0), tight);
        // The version, small below the list. A click shows what is new in it.
        let (v, size) = (format!("Vers. {}", update::MINE), if tight { 10.0 } else { 12.0 });
        let x = if tight { r.x + 3.0 + (nav - self.t.width(&self.b, &v, size, 420)) / 2.0 } else { r.x + 24.0 };
        let w = self.t.width(&self.b, &v, size, 420);
        let k = self.warm(&Act::Changes);
        self.txt(x, r.bottom() - 22.0, &v, size, 420, mix(t3(), t1(), k));
        self.hot(Rect::new(x - 8.0, r.bottom() - 36.0, w + 16.0, 28.0), Act::Changes);

        let page = Rect::new(r.x + nav + 10.0, r.y, r.w - nav - 20.0, r.h);
        let cy = r.y + 35.0;
        let mut x = page.x + 14.0;
        if self.form.page.is_some() {
            self.round(x + 8.0, cy, 40.0, icons::BACK, 18.0, Act::Page(self.form.from.clone()));
            x += 36.0;
        }
        let t = self.title();
        let t = self.t.fit(&self.b, &t, page.right() - x - 56.0, 18.0, 650);
        self.txt(x, cy, &t, 18.0, 650, t1());
        self.round(r.right() - 34.0, cy, 40.0, icons::X, 17.0, Act::Settings);

        self.form.inputs.clear();
        self.form.tracks.clear();
        let rows = self.settings_rows();
        let hs: Vec<f32> = rows.iter().map(|q| self.row_height(q, page.w - 28.0)).collect();
        let view = Rect::new(page.x, r.y + 62.0, page.w, r.h - 62.0 - 12.0);
        let more = (hs.iter().sum::<f32>() + 8.0 - view.h).max(0.0);
        let scroll = self.scrolled(more);
        self.b.clip = view;
        let soft = |on: bool| if on { 22.0 } else { 0.0 };
        let edge = [view.y, view.y + soft(scroll > 0.5), view.bottom() - soft(scroll < more - 0.5), view.bottom()];
        let mut y = view.y - scroll;
        for (row, h) in rows.into_iter().zip(hs) {
            if y + h > view.y && y < view.bottom() {
                self.b.soft = edge;
                self.card_row(row, Rect::new(page.x, y, page.w, h));
            } else if let Row::Input { f, .. } = row {
                // Tab also reaches the fields that are scrolled away.
                self.form.inputs.push((f, Rect::default(), 0.0));
            }
            y += h;
        }
        self.b.free(self.w, self.h);
        self.b.alpha = 1.0;
    }

    /// Keeps the scrolling of a card within `more`, and returns where it is.
    pub fn scrolled(&mut self, more: f32) -> f32 {
        let s = &mut self.card_scroll;
        s.t = s.t.clamp(0.0, more);
        s.x = s.x.clamp(0.0, more);
        s.x
    }

    /// Height of the rows that only the settings have.
    pub fn own_row_height(&mut self, row: &Row, inner: f32) -> f32 {
        match row {
            Row::Picker(_) => 246.0,
            Row::Sixteen => 92.0,
            Row::Walls => self.walls_height(inner),
            Row::Choice { text, options } => {
                let room = self.t.width(&self.b, text, 15.0, 420) + options.iter().map(|o| self.t.width(&self.b, &o.0, 14.0, 420) + 26.0).sum::<f32>();
                if options.len() > 2 && inner < 540.0 || room > inner - 20.0 { 84.0 } else { 46.0 }
            }
            Row::Paint { .. } if inner < 470.0 => 84.0,
            Row::Input { .. } if inner < 400.0 => 72.0,
            Row::Agent { sub, .. } if !sub.is_empty() => 52.0,
            _ => 46.0,
        }
    }

    pub fn own_row(&mut self, row: Row, r: Rect) {
        let left = r.x + 14.0;
        let right = r.right() - 14.0;
        match row {
            Row::Tool(t) => {
                let act = Act::Choose(Pick::Tool(t));
                let on = self.tool_on(t);
                self.icon(left + 9.0, r.cy(), t.icon(), 18.0, 1.9, if on { t1() } else { t3() });
                let text = self.lang.t(t.name());
                self.short(left + 32.0, r.cy(), text, r.right() - 104.0 - left, 15.0, 420, tx());
                self.knob(r, on, &act);
                self.hot(r, act);
            }
            Row::Slider { text, s } => {
                let named = self.short(left, r.cy(), &text, r.w * 0.4, 15.0, 420, tx());
                let (v, label) = self.slide_value(s);
                let v = v.clamp(0.0, 1.0);
                let w = self.t.width(&self.b, &label, 14.0, 600);
                self.txt(right - w, r.cy(), &label, 14.0, 600, t2());
                let from = left + (named + 18.0).max(if r.w < 420.0 { 104.0 } else { 150.0 });
                let track = Rect::new(from, r.cy() - 2.0, right - 62.0 - from, 4.0);
                let k = if matches!(self.drag, Drag::Slide(d) if d == s) { 1.0 } else { self.warm(&Act::Slide(s)) };
                self.b.boxed(track, 2.0, veil(0.14));
                self.b.boxed(Rect { w: track.w * v, ..track }, 2.0, blue());
                let d = 16.0 + 4.0 * k;
                self.b.boxed(Rect::new(track.x + track.w * v - d / 2.0, r.cy() - d / 2.0, d, d), d / 2.0, t1());
                self.form.tracks.push((s, track));
                self.hot(Rect::new(track.x - 12.0, r.y, track.w + 24.0, r.h), Act::Slide(s));
            }
            Row::Paint { text, h } => {
                let two = r.h > 60.0;
                let cy = if two { r.y + 22.0 } else { r.cy() };
                self.short(left, cy, &text, if two { r.w - 140.0 } else { 146.0 }, 15.0, 420, tx());
                let now = theme::read(&self.hue(&h));
                let (plain, list) = self.hues(&h);
                let (mut x, y) = if two { (left + 12.0, r.y + 62.0) } else { (left + 162.0, r.cy()) };
                let mut hit = false;
                for (i, c) in std::iter::once(None).chain(list.into_iter().map(Some)).enumerate() {
                    let on = if i == 0 { now.is_none() || now == plain } else { !hit && now == c };
                    hit |= on;
                    let act = Act::Paint(h.clone(), c);
                    let k = self.warm(&act);
                    let d = 22.0 + 2.0 * k;
                    let q = self.swatch(x, y, d, c.or(plain));
                    if on {
                        self.b.framed(q.inset(-4.0), d / 2.0 + 4.0, CLEAR, t1(), 2.0);
                    }
                    self.hot(Rect::new(x - 15.0, y - 18.0, 30.0, 36.0), act);
                    x += 31.0;
                }
                let shown = now.or(plain).map_or("#".into(), theme::write);
                self.input(Field::Hex(h), Rect::new(right - 96.0, cy - 16.0, 96.0, 32.0), &shown);
            }
            Row::Color { text, h } => {
                let act = Act::Page(Some(Page::Color(h.clone())));
                let k = self.warm(&act);
                self.b.boxed(r, 16.0, veil(0.08 * k));
                self.short(left, r.cy(), &text, r.w - 170.0, 15.0, 420, mix(tx(), t1(), k));
                let c = self.shown_hue(&h);
                let own = theme::read(&self.hue(&h)).is_some();
                self.icon(right - 6.0, r.cy(), icons::NEXT, 15.0, 2.0, mix(t3(), t1(), k));
                self.swatch(right - 38.0, r.cy(), 22.0, c);
                if let Some(c) = c {
                    let t = theme::write(c);
                    let w = self.t.width(&self.b, &t, 14.0, 420);
                    self.txt(right - 60.0 - w, r.cy(), &t, 14.0, 420, if own { tx() } else { t3() });
                }
                self.hot(r, act);
            }
            Row::Go { text, logo, value, page } => {
                let act = Act::Page(Some(page));
                let k = self.warm(&act);
                self.b.boxed(r, 16.0, veil(0.08 * k));
                let w = self.short(left, r.cy(), &text, r.w * 0.6, 15.0, 420, mix(tx(), t1(), k));
                self.icon(right - 6.0, r.cy(), icons::NEXT, 15.0, 2.0, mix(t3(), t1(), k));
                let value = self.t.fit(&self.b, &value, right - left - w - 70.0, 14.0, 420);
                let w = self.t.width(&self.b, &value, 14.0, 420);
                self.txt(right - 28.0 - w, r.cy(), &value, 14.0, 420, mix(t2(), t1(), k));
                if let Some(l) = logo {
                    self.icon(right - 44.0 - w, r.cy(), l, 14.0, 0.0, mix(t2(), t1(), k));
                }
                self.hot(r, act);
            }
            Row::Picker(h) => {
                let c = self.shown_hue(&h).unwrap_or(0x1a1a1f);
                if theme::of_hsv(self.form.hsv) != c {
                    let new = theme::hsv(c);
                    // Grey has no hue, and black is not even grey: what was there before stays.
                    let old = self.form.hsv;
                    self.form.hsv = [if new[1] == 0.0 { old[0] } else { new[0] }, if new[2] == 0.0 { old[1] } else { new[1] }, new[2]];
                }
                let [hue, full, bright] = self.form.hsv;
                let field = Rect::new(left, r.y + 16.0, right - left, 176.0);
                let strip = Rect::new(left, field.bottom() + 16.0, right - left, 18.0);
                self.form.shades = [field, strip];
                self.b.shades(field, 14.0, Some(hue));
                self.b.shades(strip, 9.0, None);
                let spots = [(field.x + field.w * full, field.y + field.h * (1.0 - bright), c), (strip.x + strip.w * hue, strip.cy(), theme::of_hsv([hue, 1.0, 1.0]))];
                for (i, (x, y, c)) in spots.into_iter().enumerate() {
                    let act = Act::Shade(i == 1);
                    let held = matches!(self.drag, Drag::Shade(a) if a == (i == 1));
                    let d = 22.0 + 4.0 * if held { 1.0 } else { self.warm(&act) };
                    let at = Rect::new(x - d / 2.0, y - d / 2.0, d, d);
                    self.b.halo(at, d / 2.0, 6.0, rgb(0, 0.5), -1.0, 0.0);
                    self.b.framed(at, d / 2.0, rgb(c, 1.0), rgb(0xffffff, 1.0), 2.5);
                    self.hot(self.form.shades[i].inset(-8.0), act);
                }
            }
            Row::Walls => self.walls_row(r),
            Row::Sixteen => {
                let l = theme::sixteen(&self.cfg.colors);
                let step = ((right - left) / 8.0).min(56.0);
                for (i, c) in l.into_iter().enumerate() {
                    let act = Act::Page(Some(Page::Color(Hue::Sixteen(i))));
                    let k = self.warm(&act);
                    let (x, y) = (left + 13.0 + step * (i % 8) as f32, r.y + 24.0 + 42.0 * (i / 8) as f32);
                    self.swatch(x, y, 26.0 + 3.0 * k, Some(c));
                    self.hot(Rect::new(x - step / 2.0, y - 20.0, step, 40.0), act);
                }
            }
            Row::Input { text, f, hint } => {
                let two = r.h > 60.0;
                let named = self.short(left, if two { r.y + 16.0 } else { r.cy() }, &text, if two { r.w - 28.0 } else { r.w * 0.4 }, 15.0, 420, tx());
                let from = (named + 18.0).max(150.0);
                let q = if two { Rect::new(left, r.y + 32.0, right - left, 34.0) } else { Rect::new(left + from, r.cy() - 17.0, right - left - from, 34.0) };
                self.input(f, q, &hint);
            }
            Row::Dots { text, dots, tick, act } => {
                let k = self.warm(&act);
                self.b.boxed(r, 16.0, veil(0.08 * k));
                let named = self.short(left, r.cy(), &text, r.w * 0.45, 15.0, 420, if tick { t1() } else { mix(if matches!(act, Act::Page(_)) { tx() } else { t2() }, t1(), k) });
                let n = if r.w < 420.0 { 4 } else { 6 };
                for (i, c) in dots[1..=n].iter().enumerate() {
                    self.b.boxed(Rect::new(left + (named + 20.0).max(154.0) + 22.0 * i as f32, r.cy() - 6.0, 12.0, 12.0), 6.0, rgb(theme::cell(*c), 1.0));
                }
                if tick {
                    self.icon(r.right() - 20.0, r.cy(), icons::CHECK, 17.0, 2.4, blue());
                }
                if matches!(act, Act::Page(_)) {
                    self.icon(right - 6.0, r.cy(), icons::NEXT, 15.0, 2.0, mix(t3(), t1(), k));
                }
                self.hot(r, act);
            }
            Row::Agent { logo, text, sub, color, act } => {
                let k = self.warm(&act);
                self.b.boxed(r, 16.0, veil(0.08 * k));
                let c = color.map_or(mix(t2(), t1(), k), |c| rgb(c, 1.0));
                match logo {
                    Some(l) => self.icon(left + 9.0, r.cy(), l, 15.0, 0.0, c),
                    None => self.mid(left + 9.0, r.cy(), &text.chars().take(1).collect::<String>().to_uppercase(), 14.0, 700, c),
                }
                let room = right - left - 60.0;
                let name = if text.trim().is_empty() { self.lang.t(T::new_agent).to_string() } else { text };
                let name = self.t.fit(&self.b, &name, room, 15.0, 420);
                self.txt(left + 30.0, if sub.is_empty() { r.cy() } else { r.cy() - 9.0 }, &name, 15.0, 420, mix(tx(), t1(), k));
                if !sub.is_empty() {
                    let sub = self.t.fit(&self.b, &sub, room, 13.0, 420);
                    self.txt(left + 30.0, r.cy() + 10.0, &sub, 13.0, 420, t3());
                }
                self.icon(right - 6.0, r.cy(), icons::NEXT, 15.0, 2.0, mix(t3(), t1(), k));
                self.hot(r, act);
            }
            _ => {}
        }
    }

    fn swatch(&mut self, x: f32, y: f32, d: f32, c: Option<u32>) -> Rect {
        let q = Rect::new(x - d / 2.0, y - d / 2.0, d, d);
        match c {
            Some(c) => self.b.framed(q, d / 2.0, rgb(c, 1.0), veil(0.22), 1.0),
            // The standard card is glass, not a colour.
            None => self.b.framed(q, d / 2.0, veil(0.06), veil(0.3), 1.0),
        }
        q
    }

    /// One line to type in. `hint` stands there while it is empty.
    fn input(&mut self, f: Field, r: Rect, hint: &str) {
        let act = Act::Input(f.clone());
        let mine = self.form.at.as_ref() == Some(&f);
        let k = self.warm(&act);
        let mut text = if mine { self.form.edit.text.clone() } else { self.text_of(&f) };
        let hidden = matches!(f, Field::Vault(s) if s.hidden());
        if hidden {
            text = dots(&text);
        }
        // Where something is among the dots.
        let at = |s: &Self, i: usize| if hidden { s.form.edit.text[..i].chars().count() * DOT.len() } else { i };
        let wrong = matches!(f, Field::Hex(_)) && !text.trim().is_empty() && theme::read(&text).is_none();
        let line = if wrong { RED } else if mine { blue() } else { veil(0.1) };
        self.b.framed(r, 11.0, veil(0.05 + 0.03 * k), line, if mine || wrong { 1.5 } else { 1.0 });
        let clip = self.b.clip;
        self.b.clip = Rect::new(r.x + 8.0, r.y, r.w - 16.0, r.h).cut(&clip);
        let caret = if mine { self.t.caret(&self.b, &text, at(self, self.form.edit.at), 14.0, 420) } else { 0.0 };
        let shift = (caret - (r.w - 26.0)).max(0.0);
        let x = r.x + 12.0 - shift;
        if let Some((a, b)) = self.form.edit.picked().filter(|_| mine) {
            let [a, b] = [a, b].map(|i| self.t.caret(&self.b, &text, at(self, i), 14.0, 420));
            self.b.boxed(Rect::new(x + a.min(b), r.cy() - 10.0, (b - a).abs(), 20.0), 4.0, theme::glow(theme::ACCENT, 0.5));
        }
        if text.is_empty() {
            self.txt(x, r.cy(), hint, 14.0, 420, fade(t3(), if mine { 0.6 } else { 1.0 }));
        } else {
            self.txt(x, r.cy(), &text, 14.0, 420, if mine { t1() } else { tx() });
        }
        if mine && self.window_focus && (self.now / 0.53) as i64 % 2 == 0 {
            self.b.boxed(Rect::new(x + caret, r.cy() - 9.0, 1.5, 18.0), 0.5, ink(0xffffff, 1.0));
        }
        self.b.clip = clip;
        self.form.inputs.push((f, r, shift));
        self.hot(r, act);
    }

    /// The colour of an agent for its ring: the tail, and the light part before the white tip.
    pub fn ring_of(&self, name: Option<&str>) -> (crate::gfx::Rgba, crate::gfx::Rgba) {
        match name.and_then(|n| self.color_of(n)) {
            Some(c) => (rgb(c, 1.0), mix(rgb(c, 1.0), rgb(0xffffff, 1.0), 0.45)),
            None => (theme::glow(0x1c69ff, 1.0), theme::glow(0x80b5ff, 1.0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliders_meet_their_normal_value() {
        assert_eq!((speed_at(0.0), speed_at(0.5), speed_at(1.0)), (0.5, 1.0, 2.0));
        assert_eq!((pace_at(0.0), pace_at(0.5), pace_at(1.0)), (0.25, 1.0, 4.0));
        assert_eq!((step(0.52, 0.05) * 100.0).round(), 50.0);
    }

    #[test]
    fn the_list_finds_room_with_any_group_open() {
        for (g, ..) in GROUPS {
            let l: Vec<usize> = (0..TABS.len()).filter(|i| TABS[*i].3 == Some(g)).collect();
            assert!(l.len() > 1 && l[l.len() - 1] - l[0] == l.len() - 1, "{g:?} is torn apart");
        }
        for room in [270.0, 400.0, 568.0] {
            let step = line_height(room);
            let alone = TABS.iter().filter(|t| t.3.is_none()).count() + GROUPS.len();
            for (g, ..) in GROUPS {
                let own = TABS.iter().filter(|t| t.3 == Some(g)).count() as f32;
                assert!(step * (alone as f32 + SUB * own) <= room + 0.01, "{g:?} in {room}");
            }
        }
        assert_eq!(line_height(568.0), 46.0);
    }
}
