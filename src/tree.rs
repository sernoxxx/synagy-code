//! The split tree of the stage: which sessions are large, and how they share the space.

use crate::spring::Rect;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Node {
    Leaf { id: String, g: f32 },
    Split { across: bool, g: f32, k: Vec<Node> },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
    Swap,
}

/// A border between two neighbours. `path` leads to the split, `i` is the first of the two.
#[derive(Clone, Debug)]
pub struct Divider {
    pub path: Vec<usize>,
    pub i: usize,
    pub across: bool,
    pub at: Rect,
    pub total: f32,
}

pub fn leaf(id: &str) -> Node {
    Node::Leaf { id: id.into(), g: 1.0 }
}

impl Node {
    fn g(&self) -> f32 {
        match self {
            Node::Leaf { g, .. } | Node::Split { g, .. } => *g,
        }
    }
    fn set_g(&mut self, v: f32) {
        match self {
            Node::Leaf { g, .. } | Node::Split { g, .. } => *g = v,
        }
    }
    pub fn ids(&self) -> Vec<String> {
        match self {
            Node::Leaf { id, .. } => vec![id.clone()],
            Node::Split { k, .. } => k.iter().flat_map(Node::ids).collect(),
        }
    }
    pub fn without(self, id: &str) -> Option<Node> {
        match self {
            Node::Leaf { id: ref i, .. } => (i != id).then_some(self),
            Node::Split { across, g, k } => {
                let mut k: Vec<Node> = k.into_iter().filter_map(|c| c.without(id)).collect();
                match k.len() {
                    0 => None,
                    1 => {
                        let mut c = k.pop()?;
                        c.set_g(g);
                        Some(c)
                    }
                    _ => Some(Node::Split { across, g, k }),
                }
            }
        }
    }
    pub fn swap(&mut self, a: &str, b: &str) {
        match self {
            Node::Leaf { id, .. } => {
                if id == a {
                    *id = b.into()
                } else if id == b {
                    *id = a.into()
                }
            }
            Node::Split { k, .. } => k.iter_mut().for_each(|c| c.swap(a, b)),
        }
    }
    fn beside(self, target: &str, side: Side, new: &str) -> Node {
        let across = matches!(side, Side::Left | Side::Right);
        let first = matches!(side, Side::Left | Side::Above);
        match self {
            Node::Leaf { id, g } if id == target => {
                let (a, b) = (leaf(new), Node::Leaf { id, g: 1.0 });
                Node::Split { across, g, k: if first { vec![a, b] } else { vec![b, a] } }
            }
            Node::Leaf { .. } => self,
            Node::Split { across: d, g, mut k } => {
                if d == across {
                    if let Some(i) = k.iter().position(|c| matches!(c, Node::Leaf { id, .. } if id == target)) {
                        let half = k[i].g() / 2.0;
                        k[i].set_g(half);
                        let mut n = leaf(new);
                        n.set_g(half);
                        k.insert(if first { i } else { i + 1 }, n);
                        return Node::Split { across: d, g, k };
                    }
                }
                Node::Split { across: d, g, k: k.into_iter().map(|c| c.beside(target, side, new)).collect() }
            }
        }
    }
    /// The tree after dropping `id` at `target` (None = the outer edge of everything).
    pub fn dropped(mut self, id: &str, target: Option<&str>, side: Side) -> Node {
        if let (Some(t), Side::Swap) = (target, side) {
            self.swap(t, id);
            return self;
        }
        let rest = if self.ids().iter().any(|i| i == id) { self.without(id) } else { Some(self) };
        let Some(mut rest) = rest else { return leaf(id) };
        if let Some(t) = target {
            return rest.beside(t, side, id);
        }
        let across = matches!(side, Side::Left | Side::Right);
        let first = matches!(side, Side::Left | Side::Above);
        if let Node::Split { across: d, k, .. } = &mut rest {
            if *d == across {
                let mut n = leaf(id);
                n.set_g(k.iter().map(Node::g).sum::<f32>() / k.len() as f32);
                k.insert(if first { 0 } else { k.len() }, n);
                return rest;
            }
        }
        rest.set_g(1.0);
        Node::Split { across, g: 1.0, k: if first { vec![leaf(id), rest] } else { vec![rest, leaf(id)] } }
    }
    pub fn place(&self, r: Rect, out: &mut HashMap<String, Rect>, div: &mut Vec<Divider>, path: &mut Vec<usize>) {
        match self {
            Node::Leaf { id, .. } => {
                out.insert(id.clone(), r);
            }
            Node::Split { across, k, .. } => {
                let sum: f32 = k.iter().map(Node::g).sum();
                let total = if *across { r.w } else { r.h };
                let mut p = 0.0;
                for (i, c) in k.iter().enumerate() {
                    let l = c.g() / sum * total;
                    let q = if *across { Rect::new(r.x + p, r.y, l, r.h) } else { Rect::new(r.x, r.y + p, r.w, l) };
                    path.push(i);
                    c.place(q, out, div, path);
                    path.pop();
                    p += l;
                    if i + 1 < k.len() {
                        let at = if *across { Rect::new(r.x + p, r.y, 0.0, r.h) } else { Rect::new(r.x, r.y + p, r.w, 0.0) };
                        div.push(Divider { path: path.clone(), i, across: *across, at, total });
                    }
                }
            }
        }
    }
    /// Shares of the two neighbours of a divider: (first, second, sum of all).
    pub fn shares(&mut self, d: &Divider, set: Option<(f32, f32)>) -> (f32, f32, f32) {
        let mut n = self;
        for &i in &d.path {
            match n {
                Node::Split { k, .. } => n = &mut k[i],
                Node::Leaf { .. } => return (1.0, 1.0, 2.0),
            }
        }
        let Node::Split { k, .. } = n else { return (1.0, 1.0, 2.0) };
        if let Some((a, b)) = set {
            k[d.i].set_g(a);
            k[d.i + 1].set_g(b);
        }
        (k[d.i].g(), k[d.i + 1].g(), k.iter().map(Node::g).sum())
    }
}

/// Even rows of all given sessions.
pub fn grid(ids: &[String]) -> Node {
    let row = |q: &[String]| if q.len() == 1 { leaf(&q[0]) } else { Node::Split { across: true, g: 1.0, k: q.iter().map(|i| leaf(i)).collect() } };
    if ids.len() < 4 {
        return row(ids);
    }
    let per = if ids.len() > 8 { ids.len().div_ceil(3) } else { ids.len().div_ceil(2) };
    Node::Split { across: false, g: 1.0, k: ids.chunks(per).map(row).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects(n: &Node) -> HashMap<String, Rect> {
        let mut o = HashMap::new();
        n.place(Rect::new(0.0, 0.0, 100.0, 100.0), &mut o, &mut vec![], &mut vec![]);
        o
    }

    #[test]
    fn drop_below_then_beside() {
        let n = leaf("a").dropped("b", Some("a"), Side::Below).dropped("c", Some("a"), Side::Right);
        let r = rects(&n);
        assert_eq!(r["a"], Rect::new(0.0, 0.0, 50.0, 50.0));
        assert_eq!(r["c"], Rect::new(50.0, 0.0, 50.0, 50.0));
        assert_eq!(r["b"], Rect::new(0.0, 50.0, 100.0, 50.0));
    }

    #[test]
    fn moving_the_only_neighbour_collapses_the_split() {
        let n = leaf("a").dropped("b", Some("a"), Side::Right).without("a").unwrap();
        assert_eq!(rects(&n)["b"], Rect::new(0.0, 0.0, 100.0, 100.0));
    }

    #[test]
    fn swap_and_outer_edge() {
        let n = leaf("a").dropped("b", Some("a"), Side::Right).dropped("a", Some("b"), Side::Swap);
        assert_eq!(n.ids(), ["b", "a"]);
        let r = rects(&n.dropped("c", None, Side::Below));
        assert_eq!(r["c"], Rect::new(0.0, 50.0, 100.0, 50.0));
    }
}
