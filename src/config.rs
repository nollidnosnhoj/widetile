use crate::Result;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::PathBuf,
};

pub const DEFAULT: &str = include_str!("../config.toml");
pub const ANCHORS: [&str; 9] = [
    "bottom-left",
    "bottom",
    "bottom-right",
    "left",
    "center",
    "right",
    "top-left",
    "top",
    "top-right",
];
pub const DIRS: [&str; 4] = ["left", "down", "up", "right"];

#[derive(Debug, Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Master,
    Dwindle,
    Columns,
}
#[derive(Debug, Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    Left,
    Center,
    Right,
}
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Tile,
    Float,
    Ignore,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub general: General,
    pub appearance: Appearance,
    pub layout: Layouts,
    pub keybindings: BTreeMap<String, String>,
    #[serde(default)]
    pub workspaces: Vec<Workspace>,
    #[serde(default)]
    pub rules: Vec<Rule>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct General {
    pub start_paused: bool,
    pub start_with_windows: bool,
    pub focus_follows_mouse: bool,
    pub mouse_follows_focus: bool,
    pub workspaces: usize,
    pub ignore_apps: HashSet<String>,
}
impl General {
    pub fn ignores(&self, process: &str) -> bool {
        self.ignore_apps.contains(&process.to_lowercase())
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    pub inner_gap: i32,
    pub outer_gap: i32,
    pub border_width: i32,
    pub focused_color: String,
    pub floating_color: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layouts {
    pub default: Layout,
    pub master: Master,
    pub dwindle: Dwindle,
    pub columns: Columns,
    pub monocle: Monocle,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Master {
    pub position: Position,
    pub width: String,
    #[serde(alias = "count")]
    pub master_count: usize,
    pub first_side: Position,
    pub new_window_as_master: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dwindle {
    pub split: String,
    pub ratio: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Columns {
    pub max_columns: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Monocle {
    pub aspect_ratio: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub id: usize,
    pub name: Option<String>,
    pub layout: Option<Layout>,
    pub position: Option<Position>,
    pub width: Option<String>,
    pub master_count: Option<usize>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub process: Option<String>,
    pub title: Option<String>,
    pub class: Option<String>,
    pub workspace: Option<usize>,
    pub action: Option<Action>,
    pub master: Option<bool>,
    pub sticky: Option<bool>,
    pub position: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    #[serde(skip)]
    patterns: Vec<(usize, Regex)>,
}
impl Rule {
    pub fn matches(&self, process: &str, title: &str, class: &str) -> bool {
        self.patterns
            .iter()
            .all(|(i, p)| p.is_match([process, title, class][*i]))
    }
    fn compile(&mut self, limit: usize) -> Result<()> {
        for (i, value) in [&self.process, &self.title, &self.class]
            .into_iter()
            .enumerate()
        {
            if let Some(v) = value {
                let expr = if i == 0 && !v.starts_with("re:") {
                    format!("^{}$", regex::escape(v))
                } else {
                    v.strip_prefix("re:").unwrap_or(v).to_string()
                };
                self.patterns.push((
                    i,
                    RegexBuilder::new(&expr).case_insensitive(i == 0).build()?,
                ));
            }
        }
        if self.patterns.is_empty() {
            return Err("a rule requires a process, title or class".into());
        }
        if self.workspace.is_some_and(|w| !(1..=limit).contains(&w))
            || self
                .position
                .as_ref()
                .is_some_and(|a| !ANCHORS.contains(&a.as_str()))
            || [self.width, self.height]
                .into_iter()
                .flatten()
                .any(|p| !(1..=65535).contains(&p))
            || [self.x, self.y]
                .into_iter()
                .flatten()
                .any(|p| !(-65535..=65535).contains(&p))
        {
            return Err("invalid rule workspace, anchor or size".into());
        }
        Ok(())
    }
}
pub fn directory() -> Result<PathBuf> {
    let root = PathBuf::from(std::env::var_os("APPDATA").ok_or("APPDATA is unavailable")?);
    profile_directory(&root)
}

pub(crate) fn profile_directory(root: &std::path::Path) -> Result<PathBuf> {
    let dir = root.join("WideTile");
    let previous = root.join("WinWideMan");
    if !dir.try_exists()? && previous.is_dir() {
        // Publish a complete profile once. Leave the original and all backups
        // intact, and never re-import a file the user subsequently removed.
        let staging = tempfile::tempdir_in(root)?;
        for name in ["config.toml", "state.json"] {
            let file = previous.join(name);
            if file.try_exists()? {
                fs::copy(file, staging.path().join(name))?;
            }
        }
        if let Err(e) = fs::rename(staging.path(), &dir)
            && !dir.is_dir()
        {
            return Err(e.into());
        }
    }
    Ok(dir)
}
pub fn load() -> Result<Config> {
    let path = directory()?.join("config.toml");
    if !path.try_exists()? {
        return parse("");
    }
    parse(&fs::read_to_string(path)?)
}
fn merge(base: &mut toml::Value, changes: toml::Value) {
    if let (toml::Value::Table(a), toml::Value::Table(b)) = (&mut *base, &changes) {
        for (k, v) in b {
            if let Some(old) = a.get_mut(k) {
                merge(old, v.clone())
            } else {
                a.insert(k.clone(), v.clone());
            }
        }
    } else {
        *base = changes
    }
}
pub fn width(spec: &str, w: i32, h: i32) -> Option<i32> {
    let number = |v: &str| v.parse::<f64>().ok().filter(|f| f.is_finite() && *f > 0.);
    let v = if let Some(p) = spec.strip_suffix('%') {
        let n = number(p)?;
        if n > 100. {
            return None;
        }
        w as f64 * n / 100.
    } else if let Some(p) = spec.strip_suffix("px") {
        number(p)?
    } else {
        let (a, b) = spec.split_once(':')?;
        h as f64 * number(a)? / number(b)?
    };
    (0.5..=1e7).contains(&v).then(|| v.round() as i32)
}
pub fn color(s: &str) -> Result<u32> {
    let v = s
        .strip_prefix('#')
        .filter(|s| s.len() == 6)
        .ok_or("use #RRGGBB")?;
    Ok(u32::from_str_radix(v, 16)?.swap_bytes() >> 8)
}
// The editor uses the same ordered rules when restoring missing utility rules.
pub fn defaults() -> Result<toml::Value> {
    Ok(toml::from_str(DEFAULT)?)
}

pub fn merged(input: &str) -> Result<toml::Value> {
    let mut base = defaults()?;
    let mut changes: toml::Value = toml::from_str(input.trim_start_matches('\u{feff}'))?;
    if let Some(m) = changes
        .get_mut("layout")
        .and_then(|v| v.get_mut("master"))
        .and_then(toml::Value::as_table_mut)
        && let Some(n) = m.remove("count")
    {
        m.insert("master_count".into(), n);
    }
    merge(&mut base, changes);
    Ok(base)
}
pub fn parse(input: &str) -> Result<Config> {
    let mut c: Config = merged(input)?.try_into()?;
    let mut ignored = HashSet::new();
    for name in c.general.ignore_apps.drain() {
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
            return Err(
                format!("general.ignore_apps expects executable names, got {name:?}").into(),
            );
        }
        ignored.insert(name.to_lowercase());
    }
    c.general.ignore_apps = ignored;
    let g = &c.general;
    let l = &c.layout;
    let a = &c.appearance;
    if !(1..=9).contains(&g.workspaces)
        || !(1..=128).contains(&l.master.master_count)
        || l.master.first_side == Position::Center
        || !(1..=128).contains(&l.columns.max_columns)
        || !(0.05..=0.95).contains(&l.dwindle.ratio)
        || l.dwindle.split != "longest"
        || width(&l.master.width, 5120, 1440).is_none()
        || !l.monocle.aspect_ratio.contains(':')
        || width(&l.monocle.aspect_ratio, 5120, 1440).is_none()
        || !(0..=256).contains(&a.inner_gap)
        || !(0..=256).contains(&a.outer_gap)
        || !(0..=32).contains(&a.border_width)
    {
        return Err("invalid workspace count, layout, width, gap or border setting".into());
    }
    color(&a.focused_color)?;
    color(&a.floating_color)?;
    let mut ids = HashSet::new();
    for ws in &c.workspaces {
        if !ids.insert(ws.id)
            || !(1..=g.workspaces).contains(&ws.id)
            || ws
                .width
                .as_ref()
                .is_some_and(|w| width(w, 5120, 1440).is_none())
            || ws.master_count.is_some_and(|v| !(1..=128).contains(&v))
        {
            return Err(format!(
                "Invalid or duplicate workspace {} (configured range 1–{}).",
                ws.id, g.workspaces
            )
            .into());
        }
    }
    for (i, rule) in c.rules.iter_mut().enumerate() {
        rule.compile(g.workspaces)
            .map_err(|e| format!("Window rule #{} — {e}", i + 1))?
    }
    let mut used = HashSet::new();
    let commands = commands();
    for (key, action) in &mut c.keybindings {
        if commands.contains(key) {
            return Err(format!(
                "expected a quoted shortcut instead of {key} as the key in [keybindings], e.g. \"Alt+Space\" = \"toggle_float\""
            )
            .into());
        }
        if !used.insert(shortcut(key)?) {
            return Err(format!("duplicate shortcut {key}").into());
        }
        *action = action.replace(['-', ' '], "_");
        if !action.is_empty() && !commands.contains(action) {
            return Err(format!("unknown action {action} for {key}").into());
        }
    }
    Ok(c)
}
pub fn commands() -> Vec<String> {
    let mut out:Vec<_>="stop pause resume toggle_pause reload promote_master toggle_float monocle centered_monocle cycle_master master_more master_less cycle_layout layout_master layout_columns layout_dwindle master_position_left master_position_center master_position_right".split_whitespace().map(String::from).collect();
    for d in DIRS {
        for verb in ["focus", "move", "resize"] {
            out.push(format!("{verb}_{d}"));
        }
    }
    for a in ANCHORS {
        out.push(format!("anchor_{}", a.replace('-', "_")))
    }
    for n in 1..=9 {
        out.push(format!("workspace_switch_{n}"));
        out.push(format!("workspace_send_{n}"))
    }
    out
}
pub fn workspace_action(name: &str) -> Option<(&str, usize)> {
    let (verb, number) = name.rsplit_once('_')?;
    match verb {
        "workspace_switch" | "workspace_send" => Some((verb, number.parse().ok()?)),
        _ => None,
    }
}
pub fn shortcut(s: &str) -> Result<(u32, u32)> {
    let mut mods = 0;
    let mut key = 0;
    for part in s.to_ascii_uppercase().split('+') {
        match part.trim() {
            "ALT" => mods |= 1,
            "CTRL" | "CONTROL" => mods |= 2,
            "SHIFT" => mods |= 4,
            "WIN" => mods |= 8,
            k if key == 0 => {
                key = match k {
                    "ENTER" => 13,
                    "SPACE" => 32,
                    "ESCAPE" | "ESC" => 27,
                    "SLASH" | "/" => 191,
                    "BRACKETLEFT" | "[" => 219,
                    "BRACKETRIGHT" | "]" => 221,
                    "LEFT" => 37,
                    "UP" => 38,
                    "RIGHT" => 39,
                    "DOWN" => 40,
                    "TAB" => 9,
                    "COMMA" => 188,
                    "PERIOD" => 190,
                    "MINUS" => 189,
                    "EQUAL" => 187,
                    "HOME" => 36,
                    "END" => 35,
                    k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => {
                        k.as_bytes()[0] as u32
                    }
                    k if k.starts_with("NUMPAD") => {
                        96 + k[6..]
                            .parse::<u32>()
                            .ok()
                            .filter(|n| *n <= 9)
                            .ok_or("invalid numpad key")?
                    }
                    k if k.starts_with('F') => {
                        111 + k[1..]
                            .parse::<u32>()
                            .ok()
                            .filter(|n| (1..=24).contains(n))
                            .ok_or("invalid function key")?
                    }
                    _ => return Err(format!("invalid key in {s}").into()),
                }
            }
            _ => return Err(format!("invalid shortcut {s}").into()),
        }
    }
    if key == 0 || mods == 0 {
        return Err(format!("expected modifier and key in {s}").into());
    }
    Ok((mods, key))
}
