use crate::config::{self, Config, Layout, Position};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub type Id = usize;
pub type Tiles = HashMap<Id, Rect>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn center(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    pub fn contains(self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn inset(self, n: i32) -> Self {
        let d = n.min((self.w.min(self.h) - 1) / 2).max(0);
        Self {
            x: self.x + d,
            y: self.y + d,
            w: self.w - 2 * d,
            h: self.h - 2 * d,
        }
    }
    pub fn anchor(self, area: Rect, anchor: &str) -> Self {
        let i = config::ANCHORS
            .iter()
            .position(|a| *a == anchor)
            .unwrap_or(4) as i32;
        let offset = |outer: i32, inner: i32, p: i32| match p {
            0 => 0,
            1 => outer / 2 - inner / 2,
            _ => outer - inner,
        };
        Self {
            x: area.x + offset(area.w, self.w, i % 3),
            y: area.y + offset(area.h, self.h, 2 - i / 3),
            ..self
        }
    }
    pub fn neighbor(self, dir: &str, tiles: &Tiles) -> Option<Id> {
        let (cx, cy) = self.center();
        tiles
            .iter()
            .filter_map(|(&id, r)| {
                let (x, y) = r.center();
                let (along, across) = match dir {
                    "left" => (cx - x, y - cy),
                    "right" => (x - cx, y - cy),
                    "up" => (cy - y, x - cx),
                    _ => (y - cy, x - cx),
                };
                (along > 0).then_some((along + across.abs() * 2, id))
            })
            .min()
            .map(|(_, id)| id)
    }
}

// The last pane absorbs rounding error so adjacent tiles always share one exact gap.
fn divide(area: Rect, horizontal: bool, weights: &[f64], gap: i32) -> Vec<Rect> {
    let n = weights.len() as i32;
    if n == 0 {
        return vec![];
    }
    let len = if horizontal { area.w } else { area.h };
    let gap = gap.min(((len - n) / ((n - 1).max(1))).max(0));
    let usable = len - gap * (n - 1);
    let sum = weights.iter().sum::<f64>();
    let mut total = 0.;
    let mut start = 0;
    weights
        .iter()
        .enumerate()
        .map(|(i, weight)| {
            total += weight;
            let end = ((usable as f64 * total / sum).round() as i32).clamp(
                (start + 1).min(usable),
                (usable - n + i as i32 + 1).max((start + 1).min(usable)),
            );
            let size = (end - start).max(1);
            let offset = (start + gap * i as i32).min(len - 1);
            start = end;
            if horizontal {
                Rect {
                    x: area.x + offset,
                    w: size,
                    ..area
                }
            } else {
                Rect {
                    y: area.y + offset,
                    h: size,
                    ..area
                }
            }
        })
        .collect()
}
#[derive(Debug, Serialize, Deserialize)]
enum Node {
    Leaf(Id),
    Split {
        horizontal: bool,
        ratio: f64,
        a: Box<Node>,
        b: Box<Node>,
    },
}
impl Node {
    fn visible(&self, ids: &[Id]) -> bool {
        match self {
            Self::Leaf(i) => ids.contains(i),
            Self::Split { a, b, .. } => a.visible(ids) || b.visible(ids),
        }
    }
    fn place(&self, r: Rect, ids: &[Id], gap: i32, out: &mut Tiles) {
        match self {
            Self::Leaf(id) => {
                if ids.contains(id) {
                    out.insert(*id, r);
                }
            }
            Self::Split {
                horizontal,
                ratio,
                a,
                b,
            } => match (a.visible(ids), b.visible(ids)) {
                (true, true) => {
                    let parts = divide(r, *horizontal, &[*ratio, 1. - ratio], gap);
                    a.place(parts[0], ids, gap, out);
                    b.place(parts[1], ids, gap, out);
                }
                (true, false) => a.place(r, ids, gap, out),
                (false, true) => b.place(r, ids, gap, out),
                _ => (),
            },
        }
    }
    fn split(&mut self, target: Id, id: Id, r: Rect, ratio: f64) -> bool {
        match self {
            Self::Leaf(x) if *x == target => {
                *self = Self::Split {
                    horizontal: r.w >= r.h,
                    ratio,
                    a: Box::new(Self::Leaf(target)),
                    b: Box::new(Self::Leaf(id)),
                };
                true
            }
            Self::Split { a, b, .. } => {
                a.split(target, id, r, ratio) || b.split(target, id, r, ratio)
            }
            _ => false,
        }
    }
    fn remove(self, id: Id) -> Option<Self> {
        match self {
            Self::Leaf(x) => (x != id).then_some(self),
            Self::Split {
                horizontal,
                ratio,
                a,
                b,
            } => match (a.remove(id), b.remove(id)) {
                (Some(a), Some(b)) => Some(Self::Split {
                    horizontal,
                    ratio,
                    a: Box::new(a),
                    b: Box::new(b),
                }),
                (a, b) => a.or(b),
            },
        }
    }
    fn swap(&mut self, x: Id, y: Id) {
        match self {
            Self::Leaf(i) => {
                if *i == x {
                    *i = y
                } else if *i == y {
                    *i = x
                }
            }
            Self::Split { a, b, .. } => {
                a.swap(x, y);
                b.swap(x, y);
            }
        }
    }
    fn resize(&mut self, id: Id, axis: bool, delta: f64, ids: &[Id]) -> bool {
        let Self::Split {
            horizontal,
            ratio,
            a,
            b,
        } = self
        else {
            return false;
        };
        let in_a = a.visible(&[id]);
        if (if in_a { &mut *a } else { &mut *b }).resize(id, axis, delta, ids) {
            return true;
        }
        if *horizontal != axis || !a.visible(ids) || !b.visible(ids) {
            return false;
        }
        *ratio = (*ratio + if in_a { delta } else { -delta }).clamp(0.05, 0.95);
        true
    }
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Space {
    pub layout: Layout,
    pub position: Position,
    pub width: String,
    pub count: usize,
    pub order: Vec<Id>,
    pub focused: Option<Id>,
    #[serde(skip)]
    pub monocle: Option<(Id, bool)>,
    tree: Option<Node>,
    columns: Vec<f64>,
    heights: HashMap<Id, f64>,
}
impl Space {
    pub fn new(cfg: &Config, index: usize) -> Self {
        let m = &cfg.layout.master;
        let ws = cfg.workspaces.iter().find(|w| w.id == index);
        Self {
            layout: ws.and_then(|w| w.layout).unwrap_or(cfg.layout.default),
            position: ws.and_then(|w| w.position).unwrap_or(m.position),
            width: ws
                .and_then(|w| w.width.clone())
                .unwrap_or_else(|| m.width.clone()),
            count: ws.and_then(|w| w.master_count).unwrap_or(m.master_count),
            order: vec![],
            focused: None,
            monocle: None,
            tree: None,
            columns: vec![],
            heights: HashMap::new(),
        }
    }
    pub fn insert(&mut self, id: Id, area: Rect, visible: &[Id], cfg: &Config, master: bool) {
        if self.order.contains(&id) {
            return;
        }
        if let Some(tree) = &mut self.tree {
            let mut current = Tiles::new();
            tree.place(
                area.inset(cfg.appearance.outer_gap),
                visible,
                cfg.appearance.inner_gap,
                &mut current,
            );
            let target = self
                .focused
                .filter(|i| current.contains_key(i))
                .or_else(|| visible.last().copied())
                .unwrap_or(*self.order.last().unwrap());
            let r = current.get(&target).copied().unwrap_or(area);
            tree.split(target, id, r, cfg.layout.dwindle.ratio);
        } else {
            self.tree = Some(Node::Leaf(id))
        }
        if master {
            self.order.insert(0, id)
        } else {
            self.order.push(id)
        }
    }
    pub fn remove(&mut self, id: Id) {
        self.order.retain(|x| *x != id);
        self.heights.remove(&id);
        self.tree = self.tree.take().and_then(|t| t.remove(id));
        if self.focused == Some(id) {
            self.focused = None
        }
        if self.monocle.is_some_and(|(x, _)| x == id) {
            self.monocle = None
        }
    }
    pub fn swap(&mut self, x: Id, y: Id) {
        if let (Some(i), Some(j)) = (
            self.order.iter().position(|v| *v == x),
            self.order.iter().position(|v| *v == y),
        ) {
            self.order.swap(i, j);
            if let Some(t) = &mut self.tree {
                t.swap(x, y)
            }
        }
    }
    pub fn rename(&mut self, old: Id, new: Id) {
        if let Some(i) = self.order.iter_mut().find(|v| **v == old) {
            *i = new
        }
        if let Some(t) = &mut self.tree {
            t.swap(old, new)
        }
        if self.focused == Some(old) {
            self.focused = Some(new)
        }
        if let Some(h) = self.heights.remove(&old) {
            self.heights.insert(new, h);
        }
    }
    pub fn resize(&mut self, id: Id, dx: i32, dy: i32, area: Rect, ids: &[Id], tiles: &Tiles) {
        let Some(tile) = tiles.get(&id) else { return };
        if self.layout == Layout::Dwindle {
            if let Some(t) = &mut self.tree {
                if dx != 0 {
                    t.resize(id, true, dx as f64 / (2. * tile.w as f64), ids);
                }
                if dy != 0 {
                    t.resize(id, false, dy as f64 / (2. * tile.h as f64), ids);
                }
            }
            return;
        }
        if dx != 0 {
            if self.layout == Layout::Master {
                let main = ids.iter().take(self.count).any(|x| *x == id);
                let change = if main {
                    dx
                } else if self.position == Position::Center {
                    -2 * dx
                } else {
                    -dx
                };
                let w = config::width(&self.width, area.w, area.h).unwrap_or(area.w / 2);
                self.width = format!(
                    "{}%",
                    (100. * (w + change) as f64 / area.w as f64).clamp(5., 95.)
                );
            } else {
                let mut xs: Vec<_> = tiles.values().map(|r| r.x).collect();
                xs.sort();
                xs.dedup();
                self.columns.resize(xs.len(), 1.);
                if let Some(i) = xs.iter().position(|x| *x == tile.x) {
                    adjust(&mut self.columns[i], dx, tile.w)
                }
            }
        }
        if dy != 0 {
            adjust(self.heights.entry(id).or_insert(1.), dy, tile.h)
        }
    }
    pub fn arrange(&self, area: Rect, ids: &[Id], cfg: &Config) -> Tiles {
        let mut out = Tiles::new();
        if ids.is_empty() {
            return out;
        }
        let gap = cfg.appearance.inner_gap;
        let area = area.inset(cfg.appearance.outer_gap);
        if let Some((id, centered)) = self.monocle
            && ids.contains(&id)
        {
            let w = if centered {
                config::width(&cfg.layout.monocle.aspect_ratio, area.w, area.h)
                    .unwrap_or(area.w)
                    .min(area.w)
            } else {
                area.w
            };
            out.insert(id, Rect { w, ..area }.anchor(area, "center"));
            return out;
        }
        let mut stack = |rect: Rect, group: &[Id]| {
            let weights: Vec<_> = group
                .iter()
                .map(|i| self.heights.get(i).copied().unwrap_or(1.))
                .collect();
            for (&id, r) in group.iter().zip(divide(rect, false, &weights, gap)) {
                out.insert(id, r);
            }
        };
        match self.layout {
            Layout::Dwindle => {
                if let Some(t) = &self.tree {
                    t.place(area, ids, gap, &mut out)
                }
            }
            Layout::Columns => {
                let n = ids.len().min(cfg.layout.columns.max_columns);
                let weights: Vec<_> = (0..n)
                    .map(|i| self.columns.get(i).copied().unwrap_or(1.))
                    .collect();
                for (i, r) in divide(area, true, &weights, gap).into_iter().enumerate() {
                    stack(
                        r,
                        &ids.iter().skip(i).step_by(n).copied().collect::<Vec<_>>(),
                    )
                }
            }
            Layout::Master => {
                let (masters, sides) = ids.split_at(ids.len().min(self.count));
                let centered = self.position == Position::Center;
                let gap = gap.min(area.w / 6);
                let room = if centered { 2 } else { 1 };
                let max = (area.w - room * (gap + 1)).max(1);
                let w = if sides.is_empty() && !centered {
                    area.w
                } else {
                    config::width(&self.width, area.w, area.h)
                        .unwrap_or(area.w / 2)
                        .clamp(1, max)
                };
                let main = Rect { w, ..area }.anchor(
                    area,
                    match self.position {
                        Position::Left => "left",
                        Position::Right => "right",
                        Position::Center => "center",
                    },
                );
                stack(main, masters);
                let left = Rect {
                    w: (main.x - area.x - gap).max(1),
                    ..area
                };
                let x = (main.x + w + gap).min(area.x + area.w - 1);
                let right = Rect {
                    x,
                    w: area.x + area.w - x,
                    ..area
                };
                match self.position {
                    Position::Left => stack(right, sides),
                    Position::Right => stack(left, sides),
                    Position::Center => {
                        let flip = usize::from(cfg.layout.master.first_side == Position::Right);
                        for (i, rect) in [left, right].into_iter().enumerate() {
                            stack(
                                rect,
                                &sides
                                    .iter()
                                    .skip(i ^ flip)
                                    .step_by(2)
                                    .copied()
                                    .collect::<Vec<_>>(),
                            )
                        }
                    }
                }
            }
        }
        out
    }
}
fn adjust(weight: &mut f64, delta: i32, size: i32) {
    *weight = (*weight * (1. + delta as f64 / size.max(1) as f64)).clamp(0.1, 10.)
}
