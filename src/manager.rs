use crate::{
    Result,
    config::{self, Action, Config, Layout, Position},
    layout::{Id, Rect, Space, Tiles},
    native::{self, Kind, Monitor, Window},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
};

#[derive(Serialize, Deserialize, Default)]
struct Session {
    #[serde(default)]
    defaults: HashMap<usize, (Layout, Position, String, usize)>,
    active: HashMap<String, usize>,
    spaces: HashMap<String, Space>,
    clients: HashMap<Id, Client>,
}
#[derive(Serialize, Deserialize)]
struct Client {
    monitor: String,
    workspace: usize,
    pid: u32,
    process: String,
    class: String,
    original: Rect,
    floating: Option<Rect>,
    manual: Option<bool>,
    #[serde(skip)]
    rule: Option<usize>,
    #[serde(skip)]
    target: Option<Rect>,
    #[serde(skip)]
    pending: bool,
    #[serde(skip)]
    placed: bool,
}
impl Client {
    fn key(&self) -> String {
        key(&self.monitor, self.workspace)
    }
    fn same(&self, w: &Window) -> bool {
        self.process == w.process && self.class == w.class
    }
}
fn key(m: &str, index: usize) -> String {
    format!("{m}#{index}")
}
impl Session {
    fn forget(&mut self, id: Id) {
        if let Some(c) = self.clients.remove(&id)
            && let Some(s) = self.spaces.get_mut(&c.key())
        {
            s.remove(id)
        }
    }
    // HWNDs are not permanent identities. Reuse a changed handle only on an unambiguous match.
    fn restore(&mut self, windows: &[Window]) {
        let mut replacements = vec![];
        let mut stale = vec![];
        for (&id, c) in &self.clients {
            if windows
                .iter()
                .any(|w| w.hwnd == id && w.pid == c.pid && c.same(w))
            {
                continue;
            }
            let mut matching = windows.iter().filter(|w| c.same(w));
            if let Some(w) = matching.next()
                && matching.next().is_none()
                && !self.clients.contains_key(&w.hwnd)
                && self.clients.values().filter(|old| old.same(w)).count() == 1
            {
                replacements.push((id, w));
            } else {
                stale.push(id)
            }
        }
        for id in stale {
            self.forget(id)
        }
        for (old, w) in replacements {
            let mut c = self.clients.remove(&old).unwrap();
            if let Some(s) = self.spaces.get_mut(&c.key()) {
                s.rename(old, w.hwnd)
            }
            c.pid = w.pid;
            c.manual = None;
            c.original = w.rect;
            self.clients.insert(w.hwnd, c);
        }
    }
}
pub struct Manager {
    pub cfg: Config,
    pub paused: bool,
    pub screens: Vec<Monitor>,
    pub windows: HashMap<Id, Window>,
    state: Session,
    pub tiles: Tiles,
    pub drag: Option<(Id, Rect, bool)>,
    last_save: Vec<u8>,
    initial: bool,
    pub focus_next: Option<Id>,
}
#[derive(Debug, PartialEq)]
pub enum Change {
    Reveal(Id),
    Hide(Id),
    Move(Id, Rect),
}

pub fn matching(cfg: &Config, w: &Window) -> Option<usize> {
    cfg.rules
        .iter()
        .position(|r| r.matches(&w.process, &w.title, &w.class))
}
fn placement(w: &Window, mut r: Rect, area: Rect, cfg: &Config, rule: Option<usize>) -> Rect {
    if let Some(i) = rule {
        let rule = &cfg.rules[i];
        // Position-only control for borderless windows.
        if w.kind != Kind::Borderless {
            r.w = rule.width.unwrap_or(r.w);
            r.h = rule.height.unwrap_or(r.h);
        }
        if let Some(p) = &rule.position {
            r = r.anchor(area, p)
        }
        if let Some(x) = rule.x {
            r.x = area.x + x
        }
        if let Some(y) = rule.y {
            r.y = area.y + y
        }
    }
    r
}
fn eligible(k: Kind) -> bool {
    matches!(k, Kind::Normal | Kind::Dialog | Kind::Borderless)
}
impl Manager {
    pub fn new(cfg: Config) -> Self {
        Self {
            paused: cfg.general.start_paused,
            cfg,
            screens: vec![],
            windows: HashMap::new(),
            state: Session::default(),
            tiles: Tiles::new(),
            drag: None,
            last_save: vec![],
            initial: true,
            focus_next: None,
        }
    }
    pub fn load_session(&mut self) {
        if let Ok(dir) = config::directory()
            && let Ok(bytes) = fs::read(dir.join("state.json"))
            && let Ok(state) = serde_json::from_slice::<Session>(&bytes)
        {
            self.state = state;
        }
    }
    pub fn save(&mut self) -> Result<()> {
        if self.initial {
            return Ok(());
        }
        let bytes = serde_json::to_vec(&self.state)?;
        if bytes != self.last_save {
            let dir = config::directory()?;
            fs::write(dir.join("state.tmp"), &bytes)?;
            fs::rename(dir.join("state.tmp"), dir.join("state.json"))?;
            self.last_save = bytes;
        }
        Ok(())
    }
    pub fn reload(&mut self, new: Config) {
        self.cfg = new;
        self.apply_defaults();
        for c in self.state.clients.values_mut() {
            c.rule = None;
            c.target = None;
        }
    }
    fn apply_defaults(&mut self) {
        for (k, s) in &mut self.state.spaces {
            let index = k.rsplit('#').next().unwrap().parse().unwrap_or(1);
            let after = Space::new(&self.cfg, index);
            if let Some((layout, position, width, count)) = self.state.defaults.get(&index) {
                if *layout != after.layout {
                    s.layout = after.layout
                }
                if *width != after.width {
                    s.width = after.width
                }
                if *position != after.position {
                    s.position = after.position
                }
                if *count != after.count {
                    s.count = after.count
                }
            }
        }
        for index in 1..=self.cfg.general.workspaces {
            let s = Space::new(&self.cfg, index);
            self.state
                .defaults
                .insert(index, (s.layout, s.position, s.width, s.count));
        }
    }
    fn active(&self, m: &str) -> usize {
        self.state.active.get(m).copied().unwrap_or(1)
    }
    fn ids(&self, k: &str) -> Vec<Id> {
        self.state
            .spaces
            .get(k)
            .map(|s| {
                s.order
                    .iter()
                    .copied()
                    .filter(|i| {
                        self.state
                            .clients
                            .get(i)
                            .is_some_and(|c| c.floating.is_none())
                            && self.windows.get(i).is_some_and(|w| w.kind == Kind::Normal)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    fn assign(&mut self, id: Id, monitor: &str, index: usize, master: bool) {
        let k = key(monitor, index);
        let area = self
            .screens
            .iter()
            .find(|m| m.name == monitor)
            .unwrap()
            .work;
        let c = self.state.clients.get_mut(&id).unwrap();
        let old = c.key();
        if old != k {
            if let Some(s) = self.state.spaces.get_mut(&old) {
                s.remove(id)
            }
            c.workspace = index;
            c.monitor = monitor.to_owned();
            c.target = None;
        }
        if self
            .state
            .spaces
            .get(&k)
            .is_some_and(|s| s.order.contains(&id))
        {
            return;
        }
        let visible = self.ids(&k);
        self.state
            .spaces
            .entry(k)
            .or_insert_with(|| Space::new(&self.cfg, index))
            .insert(id, area, &visible, &self.cfg, master);
    }
    pub fn info(&self, id: Id) -> Option<(usize, bool, Option<usize>, Option<bool>)> {
        let c = self.state.clients.get(&id)?;
        Some((c.workspace, c.floating.is_some(), c.rule, c.manual))
    }
    pub fn status(&self, screen: usize) -> usize {
        let Some(m) = self.screens.get(screen) else {
            return 0;
        };
        let index = self.active(&m.name);
        let Some(s) = self.state.spaces.get(&key(&m.name, index)) else {
            return 0;
        };
        index
            + 16 * (s.layout as usize)
            + 64 * (s.position as usize)
            + 256 * usize::from(s.monocle.is_some())
    }
    fn update(&mut self, id: Id, changes: &mut Vec<Change>) {
        let w = &self.windows[&id];
        if !eligible(w.kind) {
            if w.hidden {
                changes.push(Change::Reveal(id))
            }
            if let Some(c) = self.state.clients.get_mut(&id) {
                c.target = None
            }
            return;
        }
        let prev = self.state.clients.get(&id);
        let sticky = prev.and_then(|c| c.rule).filter(|&i| {
            let r = &self.cfg.rules[i];
            r.action == Some(Action::Float) && r.sticky.unwrap_or(true)
        });
        let matched = sticky.or_else(|| matching(&self.cfg, w));
        let rule = matched.map(|i| &self.cfg.rules[i]);
        let action = rule.and_then(|r| r.action);
        if action == Some(Action::Ignore) || (w.kind != Kind::Normal && matched.is_none()) {
            if w.hidden {
                changes.push(Change::Reveal(id))
            }
            if let Some(c) = prev
                && c.target.is_some()
                && w.kind == Kind::Normal
            {
                changes.push(Change::Move(id, c.original))
            }
            self.state.forget(id);
            return;
        }
        let Some(screen) = self.screens.iter().find(|m| m.name == w.monitor) else {
            return;
        };
        let changed = prev.is_none_or(|c| c.rule != matched);
        let moved = prev.is_some_and(|c| c.monitor != w.monitor);
        let mut index = prev
            .filter(|_| !moved)
            .map_or_else(|| self.active(&w.monitor), |c| c.workspace);
        if changed && let Some(i) = rule.and_then(|r| r.workspace) {
            index = i
        }
        index = index.clamp(1, self.cfg.general.workspaces);
        let is_new = prev.is_none();
        let c = self.state.clients.entry(id).or_insert_with(|| Client {
            monitor: w.monitor.clone(),
            workspace: index,
            pid: w.pid,
            process: w.process.clone(),
            class: w.class.clone(),
            original: w.rect,
            manual: None,
            floating: None,
            target: None,
            pending: false,
            placed: false,
            rule: None,
        });
        let floating = w.kind != Kind::Normal || c.manual.unwrap_or(action == Some(Action::Float));
        if floating {
            if c.floating.is_none() || (changed && c.manual.is_none()) {
                let base = if w.kind == Kind::Normal {
                    c.original
                } else {
                    w.rect
                };
                let r = placement(w, base, screen.work, &self.cfg, matched);
                c.floating = Some(r);
                c.pending = true;
            } else if !c.pending && !w.hidden {
                c.floating = Some(w.rect)
            }
            c.target = None;
        } else {
            c.floating = None;
            c.pending = false;
        }
        c.rule = matched;
        let promote = rule
            .and_then(|r| r.master)
            .unwrap_or(self.cfg.layout.master.new_window_as_master);
        let name = w.monitor.clone();
        let force = rule.is_some_and(|r| r.master == Some(true));
        self.assign(id, &name, index, promote);
        if changed && !is_new && force {
            let s = self.state.spaces.get_mut(&key(&name, index)).unwrap();
            if let Some(first) = s.order.first() {
                s.swap(id, *first)
            }
        }
    }
    pub fn reconcile(
        &mut self,
        mut windows: Vec<Window>,
        screens: Vec<Monitor>,
        focus: Id,
    ) -> Vec<Change> {
        self.screens = screens;
        let mut changes = vec![];
        if self.paused || self.drag.is_some() || self.screens.is_empty() {
            return changes;
        }
        // Filter before session restoration and rule matching. On live reload,
        // release hidden windows before forgetting their workspace assignments.
        windows.retain(|w| {
            if !self.cfg.general.ignores(&w.process) {
                return true;
            }
            if w.hidden {
                changes.push(Change::Reveal(w.hwnd));
            }
            false
        });
        if self.initial {
            self.state.restore(&windows);
            self.apply_defaults();
            self.initial = false;
        }
        let ids: Vec<_> = windows.iter().map(|w| w.hwnd).collect();
        self.windows = windows.into_iter().map(|w| (w.hwnd, w)).collect();
        let stale: Vec<_> = self
            .state
            .clients
            .iter()
            .filter(|(i, c)| {
                self.windows
                    .get(i)
                    .is_none_or(|w| w.pid != c.pid || !c.same(w))
            })
            .map(|(&i, _)| i)
            .collect();
        for id in stale {
            self.state.forget(id)
        }
        for m in &self.screens {
            let index = self.active(&m.name).clamp(1, self.cfg.general.workspaces);
            self.state.active.insert(m.name.clone(), index);
            self.state
                .spaces
                .entry(key(&m.name, index))
                .or_insert_with(|| Space::new(&self.cfg, index));
        }
        for id in ids {
            self.update(id, &mut changes);
        }
        if let Some(c) = self.state.clients.get(&focus)
            && self.active(&c.monitor) == c.workspace
            && let Some(s) = self.state.spaces.get_mut(&c.key())
            && c.floating.is_none()
            && self.windows[&focus].kind == Kind::Normal
        {
            s.focused = Some(focus)
        }
        self.tiles.clear();
        let mut active = HashSet::new();
        for m in &self.screens {
            let k = key(&m.name, self.active(&m.name));
            let ids = self.ids(&k);
            let s = self.state.spaces.get_mut(&k).unwrap();
            if s.monocle.is_some_and(|(i, _)| !ids.contains(&i)) {
                s.monocle = None
            }
            self.tiles.extend(s.arrange(m.work, &ids, &self.cfg));
            active.insert(k);
        }
        for (&id, c) in &mut self.state.clients {
            let w = &self.windows[&id];
            if !eligible(w.kind) {
                continue;
            }
            let tile = self.tiles.get(&id).copied();
            if !active.contains(&c.key()) || (tile.is_none() && c.floating.is_none()) {
                if !w.hidden {
                    changes.push(Change::Hide(id))
                }
                c.target = None;
                continue;
            }
            if w.hidden {
                changes.push(Change::Reveal(id))
            }
            if let Some(target) = tile {
                // Do not chase windows that enforce minimum sizes or reject a move.
                if c.target != Some(target) && target != w.rect {
                    c.placed = true;
                    changes.push(Change::Move(id, target))
                }
                c.target = Some(target);
            } else if c.pending
                && let Some(r) = c.floating
            {
                if r != w.rect {
                    c.placed = true;
                    changes.push(Change::Move(id, r))
                }
                c.pending = false;
            }
        }
        changes
    }
    pub fn refresh(&mut self) {
        if self.paused || self.drag.is_some() {
            return;
        }
        let changes = self.reconcile(native::windows(), native::monitors(), native::foreground());
        for change in changes {
            match change {
                Change::Reveal(i) => native::show(i),
                Change::Hide(i) => {
                    native::hide(i);
                }
                Change::Move(i, r) => native::place(i, r),
            }
        }
        if let Some(id) = self
            .focus_next
            .take()
            .filter(|id| self.state.clients.contains_key(id))
        {
            native::focus(id, self.cfg.general.mouse_follows_focus)
        }
        if let Err(e) = self.save() {
            eprintln!("Saving session failed: {e}")
        }
    }
    pub fn restore(&self) {
        for (&id, c) in &self.state.clients {
            if c.placed
                && !self.cfg.general.ignores(&c.process)
                && let Some(w) = native::inspect(id)
                && w.pid == c.pid
                && c.same(&w)
                && w.kind == Kind::Normal
            {
                native::place(id, c.original)
            }
        }
        native::recover();
    }
    pub fn command(&mut self, cmd: &str, id: Id, cursor: (i32, i32)) {
        if matches!(cmd, "pause" | "resume" | "toggle_pause") {
            self.paused = match cmd {
                "pause" => true,
                "resume" => false,
                _ => !self.paused,
            };
            if self.paused {
                self.drag = None
            } else {
                for c in self.state.clients.values_mut() {
                    c.target = None
                }
            }
            return;
        }
        if self.paused {
            return;
        }
        let w = self.windows.get(&id);
        let Some(m) = self
            .screens
            .iter()
            .find(|m| w.is_some_and(|w| w.monitor == m.name))
            .or_else(|| self.screens.iter().find(|m| m.bounds.contains(cursor)))
            .or(self.screens.first())
        else {
            return;
        };
        let area = m.work;
        let name = m.name.clone();
        let index = self.active(&name);
        let k = key(&name, index);
        let ids = self.ids(&k);
        if let Some((verb, n)) = config::workspace_action(cmd) {
            if !(1..=self.cfg.general.workspaces).contains(&n) {
                return;
            }
            if verb == "workspace_send" {
                if self.state.clients.contains_key(&id) && w.is_some_and(|v| eligible(v.kind)) {
                    self.assign(id, &name, n, false)
                }
            } else {
                self.state.active.insert(name.clone(), n);
                if let Some(s) = self.state.spaces.get(&key(&name, n)) {
                    self.focus_next = s
                        .monocle
                        .map(|v| v.0)
                        .or(s.focused)
                        .or_else(|| s.order.first().copied());
                }
            }
            return;
        }
        if let Some(a) = cmd.strip_prefix("anchor_") {
            if let Some(w) = w
                && eligible(w.kind)
                && matching(&self.cfg, w)
                    .is_none_or(|i| self.cfg.rules[i].action != Some(Action::Ignore))
                && (self.info(id).is_some_and(|v| v.1) || w.kind != Kind::Normal)
            {
                let r = w.rect.anchor(area, &a.replace('_', "-"));
                if let Some(c) = self.state.clients.get_mut(&id) {
                    c.floating = Some(r);
                    c.pending = true
                } else {
                    native::place(id, r)
                }
            }
            return;
        }
        if cmd == "toggle_float" {
            if let Some(c) = self.state.clients.get_mut(&id)
                && w.is_some_and(|v| v.kind == Kind::Normal)
            {
                let floating = c.floating.is_none();
                c.manual = Some(floating);
                c.floating = floating.then_some(c.original);
                c.pending = floating;
                c.target = None;
            }
            return;
        }
        let Some(s) = self.state.spaces.get_mut(&k) else {
            return;
        };
        match cmd {
            "cycle_master" => {
                s.position = match s.position {
                    Position::Center => Position::Right,
                    Position::Right => Position::Left,
                    Position::Left => Position::Center,
                }
            }
            "master_position_center" => s.position = Position::Center,
            "master_position_left" => s.position = Position::Left,
            "master_position_right" => s.position = Position::Right,
            "master_more" => s.count = (s.count + 1).min(128),
            "master_less" => s.count = s.count.saturating_sub(1).max(1),
            "cycle_layout" => {
                s.layout = match s.layout {
                    Layout::Master => Layout::Dwindle,
                    Layout::Dwindle => Layout::Columns,
                    Layout::Columns => Layout::Master,
                }
            }
            "layout_master" => s.layout = Layout::Master,
            "layout_columns" => s.layout = Layout::Columns,
            "layout_dwindle" => s.layout = Layout::Dwindle,
            "promote_master" if ids.contains(&id) => s.swap(ids[0], id),
            "monocle" | "centered_monocle" if ids.contains(&id) => {
                let mode = (id, cmd == "centered_monocle");
                s.monocle = (s.monocle != Some(mode)).then_some(mode);
            }
            _ => {
                if let Some((action, d)) = cmd.split_once('_')
                    && let Some(r) = self.tiles.get(&id)
                {
                    if action == "resize" {
                        let (dx, dy) = match d {
                            "left" => (-64, 0),
                            "right" => (64, 0),
                            "up" => (0, -48),
                            _ => (0, 48),
                        };
                        s.resize(id, dx, dy, area, &ids, &self.tiles);
                    } else if let Some(next) = r.neighbor(d, &self.tiles) {
                        if action == "focus" {
                            self.focus_next = Some(next)
                        } else if ids.contains(&next) {
                            s.swap(id, next)
                        }
                    }
                }
            }
        }
    }
    pub fn finish_drag(&mut self, window: Option<Window>, cursor: (i32, i32), shift: bool) {
        let Some((id, old, detach)) = self.drag.take() else {
            return;
        };
        let Some(w) = window.filter(|w| w.hwnd == id && w.kind == Kind::Normal) else {
            return;
        };
        let Some(c) = self.state.clients.get_mut(&id) else {
            return;
        };
        if c.floating.is_some() {
            c.floating = Some(w.rect);
            return;
        }
        c.target = None;
        if detach || shift {
            c.manual = Some(true);
            c.floating = Some(w.rect);
            return;
        }
        if c.monitor != w.monitor {
            return;
        }
        let k = c.key();
        let ids = self.ids(&k);
        let Some(s) = self.state.spaces.get_mut(&k) else {
            return;
        };
        if old.w != w.rect.w || old.h != w.rect.h {
            if let Some(m) = self.screens.iter().find(|m| m.name == w.monitor) {
                s.resize(
                    id,
                    w.rect.w - old.w,
                    w.rect.h - old.h,
                    m.work,
                    &ids,
                    &self.tiles,
                )
            }
        } else if let Some(&other) = ids
            .iter()
            .find(|&&i| i != id && self.tiles.get(&i).is_some_and(|r| r.contains(cursor)))
        {
            s.swap(id, other)
        }
    }
}
