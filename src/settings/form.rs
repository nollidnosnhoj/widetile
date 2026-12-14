use super::Settings;
use crate::{Result, config};
use gpui_kit::{
    component::{
        ActiveTheme, IndexPath, h_flex,
        input::{Input, InputEvent, InputState},
        searchable_list::{SearchableListItem, SearchableVec},
        select::{Select, SelectEvent, SelectState},
        switch::Switch,
        v_flex,
    },
    *,
};
use toml::Value;

#[derive(Clone, Copy)]
pub enum Kind {
    Toggle,
    Text,
    Number(i64, i64),
    Ratio,
    Color,
    Choice(&'static [&'static str]),
    OptionalBool,
}
use Kind::*;
pub type Spec = (&'static str, &'static str, &'static str, Kind);

const LAYOUTS: &[&str] = &["master", "dwindle", "columns"];
const POSITIONS: &[&str] = &["left", "center", "right"];
pub const GENERAL: &[Spec] = &[
    (
        "start_with_windows",
        "Start with Windows",
        "Launch the manager when you sign in.",
        Toggle,
    ),
    (
        "start_paused",
        "Start paused",
        "Wait for Resume before tiling windows.",
        Toggle,
    ),
    (
        "workspaces",
        "Workspaces per monitor",
        "Choose between 1 and 9.",
        Number(1, 9),
    ),
    (
        "focus_follows_mouse",
        "Focus follows mouse",
        "Focus the window under the pointer.",
        Toggle,
    ),
    (
        "mouse_follows_focus",
        "Mouse follows focus",
        "Move the pointer when focus changes.",
        Toggle,
    ),
];
pub const APPEARANCE: &[Spec] = &[
    (
        "inner_gap",
        "Inner gap",
        "Space between tiles, 0–256 px.",
        Number(0, 256),
    ),
    (
        "outer_gap",
        "Outer gap",
        "Space around the layout, 0–256 px.",
        Number(0, 256),
    ),
    (
        "border_width",
        "Border width",
        "0–32 px. Set to zero to hide borders.",
        Number(0, 32),
    ),
    (
        "focused_color",
        "Focused tile",
        "Border color in #RRGGBB.",
        Color,
    ),
    (
        "floating_color",
        "Floating window",
        "Border color in #RRGGBB.",
        Color,
    ),
];
pub const LAYOUT: &[Spec] = &[
    (
        "default",
        "Default layout",
        "Used unless a workspace overrides it.",
        Choice(LAYOUTS),
    ),
    ("master.position", "Master position", "", Choice(POSITIONS)),
    (
        "master.width",
        "Master width",
        "For example 50%, 2560px or 16:9.",
        Text,
    ),
    (
        "master.master_count",
        "Master windows",
        "1–128 windows in the primary stack.",
        Number(1, 128),
    ),
    (
        "master.first_side",
        "First side",
        "Where the first secondary tile opens.",
        Choice(&["left", "right"]),
    ),
    (
        "master.new_window_as_master",
        "Promote new windows",
        "Make each new tile the master.",
        Toggle,
    ),
    (
        "dwindle.ratio",
        "Dwindle ratio",
        "Split the longest side, from 0.05 to 0.95.",
        Ratio,
    ),
    (
        "columns.max_columns",
        "Maximum columns",
        "1–128 columns before wrapping.",
        Number(1, 128),
    ),
    (
        "monocle.aspect_ratio",
        "Centered monocle",
        "Aspect ratio, for example 16:9.",
        Text,
    ),
];
pub const WORKSPACE: &[Spec] = &[
    (
        "id",
        "Workspace number",
        "Use each number only once.",
        Number(1, 9),
    ),
    ("name", "Name", "", Text),
    ("layout", "Layout", "", Choice(LAYOUTS)),
    ("position", "Master position", "", Choice(POSITIONS)),
    (
        "width",
        "Master width",
        "Percentage, pixels or aspect ratio.",
        Text,
    ),
    ("master_count", "Master windows", "1–128", Number(1, 128)),
];
pub const RULE: &[Spec] = &[
    (
        "process",
        "Process",
        "Executable name or re: pattern.",
        Text,
    ),
    ("title", "Window title", "Regular expression.", Text),
    ("class", "Window class", "Regular expression.", Text),
    ("action", "Action", "", Choice(&["tile", "float", "ignore"])),
    (
        "workspace",
        "Workspace",
        "Destination on the current monitor.",
        Number(1, 9),
    ),
    ("master", "Make master", "", OptionalBool),
    (
        "sticky",
        "Keep floating",
        "Stay floating after a title change.",
        OptionalBool,
    ),
    ("position", "Anchor", "", Choice(&config::ANCHORS)),
    ("width", "Width", "1–65535 px", Number(1, 65535)),
    ("height", "Height", "1–65535 px", Number(1, 65535)),
    (
        "x",
        "Horizontal offset",
        "Pixels from the left edge.",
        Number(-65535, 65535),
    ),
    (
        "y",
        "Vertical offset",
        "Pixels from the top edge.",
        Number(-65535, 65535),
    ),
];

#[derive(Clone)]
pub struct OptionItem(String);
impl SearchableListItem for OptionItem {
    type Value = String;
    fn title(&self) -> SharedString {
        match self.0.as_str() {
            "" => "Use default".into(),
            "true" => "Yes".into(),
            "false" => "No".into(),
            value => {
                let mut label = value.replace('_', " ");
                label[..1].make_ascii_uppercase();
                label.into()
            }
        }
    }
    fn value(&self) -> &String {
        &self.0
    }
}

pub type Picker = Entity<SelectState<SearchableVec<OptionItem>>>;
pub fn picker(
    options: Vec<String>,
    selected: &str,
    window: &mut Window,
    cx: &mut Context<Settings>,
) -> Picker {
    let index = options
        .iter()
        .position(|v| v == selected)
        .map(IndexPath::new);
    let search = options.len() > 10;
    let items = options.into_iter().map(OptionItem).collect::<Vec<_>>();
    let state = cx.new(|cx| {
        SelectState::new(SearchableVec::new(items), index, window, cx).searchable(search)
    });
    cx.subscribe(&state, |this, _, _: &SelectEvent<_>, cx| this.changed(cx))
        .detach();
    state
}

fn input(
    value: &str,
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut Context<Settings>,
) -> Entity<InputState> {
    let state = cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(value.to_owned())
            .placeholder(placeholder)
    });
    cx.subscribe(&state, |this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            this.changed(cx);
        }
    })
    .detach();
    state
}

enum Control {
    Input(Entity<InputState>),
    Select(Picker),
    Switch(Entity<bool>),
}
struct Field {
    spec: Spec,
    control: Control,
    optional: bool,
}
pub struct Form(Vec<Field>);

fn lookup<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.').try_fold(value, |v, k| v.get(k))
}

impl Form {
    pub fn new(
        specs: &[Spec],
        data: &Value,
        optional: bool,
        window: &mut Window,
        cx: &mut Context<Settings>,
    ) -> Self {
        let mut fields = Vec::new();
        for &spec @ (key, _, _, kind) in specs {
            let optional = optional && key != "id";
            let current = lookup(data, key);
            let value = current
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                })
                .unwrap_or_default();
            let control = match kind {
                Toggle => {
                    Control::Switch(cx.new(|_| current.and_then(Value::as_bool).unwrap_or(false)))
                }
                Choice(_) | OptionalBool => {
                    let choices = match kind {
                        Choice(items) => items,
                        _ => &["true", "false"],
                    };
                    let options = optional
                        .then_some("")
                        .into_iter()
                        .chain(choices.iter().copied())
                        .map(str::to_owned)
                        .collect();
                    Control::Select(picker(options, &value, window, cx))
                }
                _ => Control::Input(input(
                    &value,
                    if optional { "Optional" } else { "" },
                    window,
                    cx,
                )),
            };
            fields.push(Field {
                spec,
                control,
                // An explicit empty regex is a valid match-all expression.
                optional: optional && current.and_then(Value::as_str) != Some(""),
            });
        }
        Self(fields)
    }

    pub fn summary(&self, cx: &App) -> String {
        self.0
            .iter()
            .take(3)
            .filter_map(|f| {
                if let Control::Input(state) = &f.control {
                    let text = state.read(cx).value();
                    if !text.is_empty() {
                        return Some(text.to_string());
                    }
                }
                None
            })
            .collect::<Vec<_>>()
            .join("  ·  ")
    }

    pub fn write(&self, data: &mut Value, cx: &App) -> Result<()> {
        for field in &self.0 {
            let (key, label, _, kind) = field.spec;
            let value = match &field.control {
                Control::Switch(state) => Value::Boolean(*state.read(cx)),
                Control::Select(state) => {
                    let selected = state
                        .read(cx)
                        .selected_value()
                        .ok_or_else(|| format!("Select {label}"))?;
                    if selected.is_empty() {
                        continue;
                    }
                    if matches!(kind, OptionalBool) {
                        Value::Boolean(selected == "true")
                    } else {
                        Value::String(selected.clone())
                    }
                }
                Control::Input(state) => {
                    let text = state.read(cx).value();
                    if field.optional && text.is_empty() {
                        continue;
                    }
                    match kind {
                        Number(low, high) => Value::Integer(
                            text.trim()
                                .parse::<i64>()
                                .ok()
                                .filter(|v| (low..=high).contains(v))
                                .ok_or_else(|| {
                                    format!("{label} must be a whole number from {low} to {high}.")
                                })?,
                        ),
                        Ratio => Value::Float(
                            text.trim()
                                .parse::<f64>()
                                .ok()
                                .filter(|v| (0.05..=0.95).contains(v))
                                .ok_or("Dwindle ratio must be between 0.05 and 0.95.")?,
                        ),
                        Color if config::color(&text).is_err() => {
                            return Err(format!("{label} needs a color like #38BDF8.").into());
                        }
                        Text if matches!(
                            key,
                            "master.width" | "monocle.aspect_ratio" | "width"
                        ) && (config::width(&text, 5120, 1440).is_none()
                            || key == "monocle.aspect_ratio" && !text.contains(':')) =>
                        {
                            return Err(format!("Check the format of {label}.").into());
                        }
                        _ => Value::String(text.to_string()),
                    }
                }
            };
            if let Some((group, name)) = key.split_once('.') {
                data[group][name] = value;
            } else {
                data.as_table_mut()
                    .ok_or("Expected a settings table")?
                    .insert(key.into(), value);
            }
        }
        Ok(())
    }

    pub fn render(&self, cx: &mut Context<Settings>) -> Div {
        let mut list = v_flex().w_full().flex_shrink_0();
        for field in &self.0 {
            let (key, label, hint, kind) = field.spec;
            let control = match &field.control {
                Control::Switch(state) => {
                    let state = state.clone();
                    Switch::new(key)
                        .checked(*state.read(cx))
                        .accessibility_label(label)
                        .on_change(cx.listener(move |this, value: &bool, _, cx| {
                            state.update(cx, |state, _| *state = *value);
                            this.changed(cx);
                        }))
                        .into_any_element()
                }
                Control::Select(state) => Select::new(state)
                    .id(key)
                    .accessibility_label(label)
                    .w(px(202.))
                    .into_any_element(),
                Control::Input(state) => {
                    let mut input = Input::new(state).id(key).aria_label(label);
                    if matches!(kind, Color)
                        && let Some(hex) = state.read(cx).value().strip_prefix('#')
                        && hex.len() == 6
                        && let Ok(color) = u32::from_str_radix(hex, 16)
                    {
                        input = input.prefix(div().size_4().rounded_sm().bg(rgb(color)));
                    }
                    input
                        .w(px(if field.optional { 260. } else { 168. }))
                        .into_any_element()
                }
            };
            let mut labels = v_flex().flex_1().gap_1().child(label);
            if !hint.is_empty() {
                labels = labels.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(hint),
                );
            }
            list = list.child(
                h_flex()
                    .gap_4()
                    .py_4()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(labels)
                    .child(control),
            );
        }
        list
    }
}
