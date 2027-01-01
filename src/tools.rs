//! The bar at the bottom right: which buttons stand in it and in which order, and moving them with the mouse.

use crate::app::{Act, App, Drag};
use crate::icons;
use crate::lang::T;
use crate::limits::Limit;
use crate::safe::Do;
use crate::spring::{Rect, Spring};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tool {
    Limits,
    Vault,
    Zoom,
    New,
}

impl Tool {
    /// As designed, from left to right. The settings always stand at the right end, and cannot be hidden: they lead back.
    pub const ALL: [Tool; 4] = [Tool::Limits, Tool::Vault, Tool::Zoom, Tool::New];

    /// What it is called in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            Tool::Limits => "limits",
            Tool::Vault => "vault",
            Tool::Zoom => "size",
            Tool::New => "new",
        }
    }
    pub fn name(self) -> T {
        match self {
            Tool::Limits => T::limits_tab,
            Tool::Vault => T::vault,
            Tool::Zoom => T::tool_size,
            Tool::New => T::tool_new,
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Tool::Limits => icons::GAUGE,
            Tool::Vault => icons::LOCK,
            Tool::Zoom => icons::LARGER,
            Tool::New => icons::PLUS,
        }
    }
    pub fn act(self) -> Act {
        match self {
            Tool::Limits => Act::Limits,
            Tool::Vault => Act::Vault(Do::Show),
            Tool::Zoom => Act::Zoom,
            Tool::New => Act::New,
        }
    }
}

/// How wide a round button is, what the settings take at the right end, and what stays free at the left one.
const ONE: f32 = 44.0;
const END: f32 = 50.0;
const START: f32 = 6.0;

/// Where a button stands in the bar: its left edge, and how wide it is.
type Place = (Tool, f32, f32);

/// How a button moves: how far it still is from its place, how far it is there at all, and where it was seen last, from
/// the right end of the bar.
pub struct Slot {
    off: Spring,
    o: Spring,
    at: f32,
    w: f32,
}

/// The limits that find room, how wide each one is, and whether they stand there without their numbers.
pub struct Fit {
    pub list: Vec<Limit>,
    pub ws: Vec<f32>,
    pub tight: bool,
    pub w: f32,
}

/// All buttons in the order of the user. One that the file does not know stands beside its neighbour in the design.
fn order(saved: &[String]) -> Vec<Tool> {
    let mut v: Vec<Tool> = vec![];
    for t in saved.iter().filter_map(|n| Tool::ALL.into_iter().find(|t| t.id() == n)) {
        if !v.contains(&t) {
            v.push(t);
        }
    }
    for (i, t) in Tool::ALL.into_iter().enumerate() {
        if !v.contains(&t) {
            let at = i.checked_sub(1).and_then(|b| v.iter().position(|o| *o == Tool::ALL[b])).map_or(0, |p| p + 1);
            v.insert(at, t);
        }
    }
    v
}

/// The same for the file. A button that only another version knows keeps its place there.
fn written(saved: &[String], order: &[Tool]) -> Vec<String> {
    let mut left = order.iter().map(|t| t.id().to_string());
    let mut v: Vec<String> = saved.iter().filter_map(|n| if Tool::ALL.iter().any(|t| t.id() == n) { left.next() } else { Some(n.clone()) }).collect();
    v.extend(left);
    v
}

/// Everything up to the limits stands at the left end, everything after them at the right one.
fn placed(l: &[(Tool, f32)], w: f32) -> Vec<Place> {
    let cut = l.iter().position(|t| t.0 == Tool::Limits).map_or(0, |i| i + 1);
    let after = |mut x: f32, l: &[(Tool, f32)]| {
        l.iter()
            .map(|&(t, w)| {
                x += w;
                (t, x - w, w)
            })
            .collect::<Vec<_>>()
    };
    let mut v = after(START, &l[..cut]);
    v.extend(after(w - END - l[cut..].iter().map(|t| t.1).sum::<f32>(), &l[cut..]));
    v
}

/// The neighbour that a button covers half of when its left edge is held at `left`, and whether that one is at its right.
fn covers(row: &[Place], i: usize, left: f32) -> Option<(Tool, bool)> {
    let half = |p: &Place| p.1 + p.2 / 2.0;
    let next = row.get(i + 1).filter(|n| left + row[i].2 > half(n)).map(|n| (n.0, true));
    next.or_else(|| row.get(i.checked_sub(1)?).filter(|p| left < half(p)).map(|p| (p.0, false)))
}

impl App {
    /// Whether there is anything for it to show.
    pub fn has_tool(&self, t: Tool) -> bool {
        match t {
            Tool::Limits => self.limits.iter().any(|l| self.shown(&l.name)),
            Tool::Vault => self.vault_lock().is_some(),
            Tool::Zoom => self.bare,
            Tool::New => true,
        }
    }
    pub fn tool_on(&self, t: Tool) -> bool {
        !self.cfg.toolbar.hidden.iter().any(|h| h == t.id())
    }
    pub fn switch_tool(&mut self, t: Tool) {
        if self.tool_on(t) { self.cfg.toolbar.hidden.push(t.id().into()) } else { self.cfg.toolbar.hidden.retain(|h| h != t.id()) }
        self.arrange(false);
    }
    /// All of them for the settings, as they stand in the bar.
    pub fn all_tools(&self) -> Vec<Tool> {
        order(&self.cfg.toolbar.order).into_iter().filter(|t| self.has_tool(*t)).collect()
    }
    fn tools_seen(&self) -> Vec<Tool> {
        self.all_tools().into_iter().filter(|t| self.tool_on(*t) && !(self.narrow() && *t == Tool::Limits)).collect()
    }
    fn tool_width(&mut self, t: Tool) -> f32 {
        match t {
            Tool::Limits => 0.0,
            Tool::Vault | Tool::Zoom | Tool::New => ONE,
        }
    }
    /// Whether the bar has no room for words.
    pub fn tight(&self) -> bool {
        self.narrow() || self.side < 480.0
    }
    /// How wide the bar is. Without the limits nothing in it needs the whole width of the small sessions.
    pub fn tools_width(&mut self) -> f32 {
        if !self.narrow() && self.tool_on(Tool::Limits) {
            return self.side;
        }
        let there = (self.news.is_some() || self.built.is_some()) as u8 as f32;
        self.tools_seen().into_iter().map(|t| self.tool_width(t)).sum::<f32>() + self.update_room(there) + END + 4.0
    }

    /// Where these buttons stand in a bar of this width.
    fn tool_places(&mut self, l: &[Tool], w: f32) -> (Vec<Place>, Option<Fit>) {
        let mut v: Vec<(Tool, f32)> = l.iter().map(|&t| (t, self.tool_width(t))).collect();
        let taken = START + END + 4.0 + v.iter().map(|t| t.1).sum::<f32>() + self.update_room(self.news_o.x);
        let fit = if l.contains(&Tool::Limits) { self.limits_fit(w - taken) } else { None };
        for t in v.iter_mut().filter(|t| t.0 == Tool::Limits) {
            t.1 = fit.as_ref().map_or(0.0, |f| f.w);
        }
        (placed(&v, w), fit)
    }

    /// Draws the buttons, and returns where the ones at the right end begin.
    pub fn paint_tools(&mut self, r: Rect) -> f32 {
        let seen = self.tools_seen();
        let (row, mut fit) = self.tool_places(&seen, r.w);
        // Whatever changes the row, the buttons glide from where they were.
        if seen != self.tools_were {
            let were = std::mem::replace(&mut self.tools_were, seen.clone());
            let (old, _) = self.tool_places(&were, r.w);
            for (t, x, _) in &row {
                if let (Some(o), Some(s)) = (old.iter().find(|o| o.0 == *t), self.slots.get_mut(t)) {
                    s.off.x += o.1 - x;
                }
            }
            self.awake = true;
        }
        let held = if let Drag::Tool { t, by } = self.drag { Some((t, self.mouse.0 - by - r.x)) } else { None };
        // Those that go lie at the bottom, the one in the hand on top.
        let mut all = Tool::ALL.to_vec();
        all.sort_by_key(|t| if held.is_some_and(|h| h.0 == *t) { 2 } else { seen.contains(t) as u8 });
        for t in all {
            let place = row.iter().find(|p| p.0 == t).copied();
            let new = Slot { off: Spring::px(0.0, 260.0, 0.9), o: Spring::unit(0.0, 260.0, 1.0), at: 0.0, w: 0.0 };
            let s = self.slots.entry(t).or_insert(new);
            s.o.t = place.is_some() as u8 as f32;
            self.awake |= s.o.x != s.o.t;
            if let Some((_, x, w)) = place {
                if let Some((_, left)) = held.filter(|h| h.0 == t) {
                    s.off.x = left.clamp(START, (r.w - END - w).max(START)) - x;
                }
                (s.at, s.w) = (x + s.off.x - r.w, w);
            }
            let (o, at) = (s.o.x.clamp(0.0, 1.0), Rect::new(r.right() + s.at, r.y, s.w, r.h));
            if o < 0.01 {
                continue;
            }
            if t == Tool::Limits && fit.is_none() {
                fit = self.limits_fit(at.w);
            }
            let hits = self.hits.len();
            self.b.alpha = o;
            match t {
                Tool::Limits => {
                    if let Some(f) = &fit {
                        self.limits_button(at, f);
                    }
                }
                Tool::Vault => self.round(at.cx(), at.cy(), ONE, self.vault_lock().unwrap_or(t.icon()), 19.0, t.act()),
                Tool::Zoom => self.round(at.cx(), at.cy(), ONE, if self.zoomed { icons::SMALLER } else { icons::LARGER }, 19.0, t.act()),
                Tool::New => self.round(at.cx(), at.cy(), ONE, t.icon(), 19.0, t.act()),
            }
            self.b.alpha = 1.0;
            if place.is_none() {
                self.hits.truncate(hits);
            }
        }
        let cut = row.iter().position(|p| p.0 == Tool::Limits).map_or(0, |i| i + 1);
        r.x + row.get(cut).map_or(r.w - END, |p| p.1)
    }

    pub fn step_tools(&mut self, big: f32, soft: f32) -> bool {
        let held = if let Drag::Tool { t, .. } = self.drag { Some(t) } else { None };
        self.slots.iter_mut().fold(false, |m, (t, s)| m | (held != Some(*t) && s.off.step(big)) | s.o.step(soft))
    }

    // ── With the mouse ──

    /// Whether the mouse is on the bar, and not on a card that lies over it.
    pub fn on_tools(&self, x: f32, y: f32) -> bool {
        self.tools.now().has(x, y) && !(self.card.is_some() && self.card_r.has(x, y))
    }
    /// Takes a button of the bar into the hand.
    pub fn lift_tool(&mut self, act: &Act, x: f32, y: f32) -> bool {
        let r = self.tools.now();
        let Some(t) = Tool::ALL.into_iter().find(|t| t.act() == *act).filter(|_| self.on_tools(x, y)) else { return false };
        let Some(s) = self.slots.get(&t) else { return false };
        self.drag = Drag::Tool { t, by: x - r.right() - s.at };
        true
    }
    /// It takes the place of a neighbour once it covers half of it.
    pub fn move_tool(&mut self, t: Tool, left: f32) {
        let (r, seen) = (self.tools.now(), self.tools_seen().len());
        for _ in 0..seen {
            let l = self.tools_seen();
            let (row, _) = self.tool_places(&l, r.w);
            let Some(i) = row.iter().position(|p| p.0 == t) else { return };
            let left = (left - r.x).clamp(START, (r.w - END - row[i].2).max(START));
            let Some((next, right)) = covers(&row, i, left) else { return };
            let mut o = order(&self.cfg.toolbar.order);
            o.retain(|k| *k != t);
            let at = o.iter().position(|k| *k == next).map_or(0, |p| p + right as usize);
            o.insert(at, t);
            self.cfg.toolbar.order = written(&self.cfg.toolbar.order, &o);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_file_gives_the_order_and_nothing_gets_lost() {
        use Tool::*;
        let these = |l: &[String]| order(l).into_iter().filter(|t| [Limits, Zoom, New].contains(t)).collect::<Vec<_>>();
        assert_eq!(order(&[]), Tool::ALL);
        assert_eq!(these(&names(&["new", "limits", "new", "size"])), [New, Limits, Zoom]);
        // One is missing: it comes behind its neighbour in the design.
        assert_eq!(these(&names(&["new", "limits"])), [New, Limits, Zoom]);
        assert_eq!(these(&names(&["new", "size"])), [Limits, New, Zoom]);
        assert_eq!(order(&names(&["nonsense"])), Tool::ALL);
        // What this version does not know stays where it is.
        let w = written(&names(&["new", "later", "limits"]), &[Limits, New, Zoom]);
        assert_eq!(w, names(&["limits", "later", "new", "size"]));
        assert_eq!(these(&w), [Limits, New, Zoom]);
        assert!([&w[..], &names(&["new"])].iter().all(|l| order(l).len() == Tool::ALL.len()));
    }

    #[test]
    fn the_limits_part_the_bar() {
        use Tool::*;
        let l = [(Limits, 200.0), (Zoom, 44.0), (New, 44.0)];
        assert_eq!(placed(&l, 520.0), [(Limits, 6.0, 200.0), (Zoom, 382.0, 44.0), (New, 426.0, 44.0)]);
        let l = [(New, 44.0), (Limits, 200.0), (Zoom, 44.0)];
        assert_eq!(placed(&l, 520.0), [(New, 6.0, 44.0), (Limits, 50.0, 200.0), (Zoom, 426.0, 44.0)]);
        // Without limits everything stands beside the settings.
        assert_eq!(placed(&l[2..], 520.0), [(Zoom, 426.0, 44.0)]);
        assert!(placed(&[], 520.0).is_empty());
    }

    /// A button that has just changed its place must not want to go back while the mouse stands still.
    #[test]
    fn a_held_button_comes_to_rest() {
        for start in [vec![(Tool::Limits, 200.0), (Tool::Zoom, 44.0), (Tool::New, 44.0)], vec![(Tool::Zoom, 44.0), (Tool::Limits, 130.0), (Tool::New, 90.0)]] {
            for held in [Tool::Limits, Tool::Zoom, Tool::New] {
                for left in 6..470 {
                    let mut l = start.clone();
                    let mut turns = 0;
                    loop {
                        let row = placed(&l, 520.0);
                        let i = row.iter().position(|p| p.0 == held).unwrap();
                        let Some((next, right)) = covers(&row, i, (left as f32).min(470.0 - row[i].2)) else { break };
                        let me = l.remove(i);
                        let at = l.iter().position(|p| p.0 == next).unwrap() + right as usize;
                        l.insert(at, me);
                        turns += 1;
                        assert!(turns < 4, "{held:?} at {left} never rests");
                    }
                }
            }
        }
    }
}
