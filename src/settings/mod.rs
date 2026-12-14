mod document;
mod form;
#[cfg(test)]
mod tests;

use crate::{
    Result, config,
    layout::{Rect, Space},
    native,
};
use document::Document;
use form::{Form, Picker};
use gpui_kit::{
    component::{
        ActiveTheme, Disableable, IconName, Sizable,
        button::{Button, ButtonVariants},
        h_flex,
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        scroll::ScrollableElement,
        select::Select,
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};
use toml::Value;
use windows_sys::{
    Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
    core::w,
};

fn show_error(message: &str) {
    eprintln!("{message}");
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            native::wide(message).as_ptr(),
            w!("WideTile Settings"),
            MB_ICONERROR,
        );
    }
}

fn load() -> Result<Document> {
    let path = config::directory()?.join("config.toml");
    Document::open(path.clone())
        .map_err(|e| format!("Could not load {}.\n\n{e}", path.display()).into())
}

fn ignored_names(values: &Value) -> String {
    values["general"]["ignore_apps"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn run() {
    let doc = match load() {
        Ok(doc) => doc,
        Err(e) => return show_error(&e.to_string()),
    };
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(940.), px(700.)),
                    cx,
                ))),
                window_min_size: Some(size(px(780.), px(500.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("WideTile Settings".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opening = gpui_kit::open_window(options, cx, move |window, cx| {
                let view = cx.new(|cx| Settings::new(doc, window, cx));
                let weak = view.downgrade();
                window.on_window_should_close(cx, move |_, cx| {
                    weak.update(cx, |this, cx| {
                        if this.dirty {
                            this.confirm = Some(Discard::Close);
                            cx.notify();
                        }
                        !this.dirty
                    })
                    .unwrap_or(true)
                });
                view
            });
            cx.spawn(async move |cx| {
                if let Err(e) = opening.await {
                    show_error(&format!("Could not open settings.\n\n{e}"));
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    General,
    Appearance,
    Layouts,
    Workspaces,
    Shortcuts,
    Rules,
    Ignored,
}

impl Page {
    const ALL: [Self; 7] = [
        Self::General,
        Self::Appearance,
        Self::Layouts,
        Self::Workspaces,
        Self::Shortcuts,
        Self::Rules,
        Self::Ignored,
    ];
    fn details(self) -> (&'static str, IconName, &'static str) {
        match self {
            Self::General => (
                "General",
                IconName::Settings2,
                "Configure startup, workspaces and pointer behavior.",
            ),
            Self::Appearance => (
                "Appearance",
                IconName::Palette,
                "Adjust tile spacing and the border around the active window.",
            ),
            Self::Layouts => (
                "Layouts",
                IconName::LayoutDashboard,
                "Choose how WideTile arranges tiled windows.",
            ),
            Self::Workspaces => (
                "Workspaces",
                IconName::GalleryVerticalEnd,
                "Name a workspace or override its layout. Blank fields inherit your defaults.",
            ),
            Self::Shortcuts => (
                "Shortcuts",
                IconName::SquareTerminal,
                "Choose Disabled to turn off a shortcut. To reassign it, add a new combination.",
            ),
            Self::Rules => (
                "Window rules",
                IconName::SortAscending,
                "The first matching rule wins. Set a process, title or class. All supplied fields must match.",
            ),
            Self::Ignored => (
                "Ignored apps",
                IconName::Ban,
                "Enter one executable name per line. Ignored apps stay visible across workspaces and skip all window rules.",
            ),
        }
    }
}

#[derive(Clone, Copy)]
enum Discard {
    Close,
    Reload,
}

struct Binding {
    key: String,
    action: Picker,
    builtin: bool,
}
impl Binding {
    fn new(
        key: String,
        action: &str,
        builtin: bool,
        window: &mut Window,
        cx: &mut Context<Settings>,
    ) -> Self {
        let mut options = config::commands();
        options.sort();
        options.insert(0, "disabled".into());
        let selected = if action.is_empty() {
            "disabled".into()
        } else {
            action.replace(['-', ' '], "_")
        };
        Self {
            key,
            builtin,
            action: form::picker(options, &selected, window, cx),
        }
    }
}

struct Settings {
    document: Document,
    page: Page,
    general: Form,
    appearance: Form,
    layout: Form,
    workspaces: Vec<Form>,
    rules: Vec<Form>,
    expanded: Option<usize>,
    ignored: Entity<TextareaState>,
    bindings: Vec<Binding>,
    new_key: Entity<InputState>,
    dirty: bool,
    confirm: Option<Discard>,
    status: String,
    error: bool,
}

impl Settings {
    fn new(document: Document, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let values = &document.values;
        let names = ignored_names(values);
        let ignored = cx.new(|cx| TextareaState::new(window, cx).rows(16).default_value(names));
        cx.subscribe(&ignored, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.changed(cx);
            }
        })
        .detach();
        let defaults = config::parse("").expect("valid bundled settings");
        let bindings = values["keybindings"]
            .as_table()
            .unwrap()
            .iter()
            .map(|(key, action)| {
                Binding::new(
                    key.clone(),
                    action.as_str().unwrap(),
                    defaults.keybindings.contains_key(key),
                    window,
                    cx,
                )
            })
            .collect();
        let mut rows = |key, specs: &[form::Spec]| {
            values
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|v| Form::new(specs, v, true, window, cx))
                .collect()
        };
        Self {
            workspaces: rows("workspaces", form::WORKSPACE),
            rules: rows("rules", form::RULE),
            general: Form::new(form::GENERAL, &values["general"], false, window, cx),
            appearance: Form::new(form::APPEARANCE, &values["appearance"], false, window, cx),
            layout: Form::new(form::LAYOUT, &values["layout"], false, window, cx),
            new_key: cx.new(|cx| InputState::new(window, cx).placeholder("e.g. Ctrl+Alt+T")),
            bindings,
            ignored,
            document,
            page: Page::General,
            expanded: None,
            dirty: false,
            confirm: None,
            status: String::new(),
            error: false,
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.dirty = true;
        self.confirm = None;
        self.status.clear();
        self.error = false;
        cx.notify();
    }

    fn add_default_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let mut covered = std::collections::HashSet::new();
        for (i, rule) in self.rules.iter().enumerate() {
            let mut row = Value::Table(toml::Table::new());
            rule.write(&mut row, cx)
                .map_err(|e| format!("Window rule #{} — {e}", i + 1))?;
            // Let a title- or class-specific rule take priority over the fallback.
            if row.get("title").is_none()
                && row.get("class").is_none()
                && let Some(process) = row.get("process").and_then(Value::as_str)
            {
                covered.insert(process.to_lowercase());
            }
        }
        let before = self.rules.len();
        for rule in config::defaults()?["rules"].as_array().unwrap() {
            if covered.insert(rule["process"].as_str().unwrap().to_lowercase()) {
                self.rules
                    .push(Form::new(form::RULE, rule, true, window, cx));
            }
        }
        if self.rules.len() > before {
            self.changed(cx);
        } else {
            self.status = "All default utilities already have rules.".into();
            self.error = false;
            cx.notify();
        }
        Ok(())
    }

    // Use a sample ultrawide work area, independent of the user's current
    // monitor, running session and per-workspace overrides.
    fn preview(&self, cx: &App) -> Result<Div> {
        let mut values = self.document.values.clone();
        self.appearance.write(&mut values["appearance"], cx)?;
        self.layout.write(&mut values["layout"], cx)?;
        let cfg: config::Config = values.try_into()?;
        let area = Rect {
            x: 0,
            y: 0,
            w: 5120,
            h: 1440,
        };
        let mut space = Space::new(&cfg, 0);
        for id in 1..=5 {
            space.insert(
                id,
                area,
                &space.order.clone(),
                &cfg,
                cfg.layout.master.new_window_as_master,
            );
        }
        let scale = |n: i32| px(n as f32 / 12.);
        let mut screen = div()
            .relative()
            .w(scale(area.w))
            .h(scale(area.h))
            .bg(rgb(0x101827))
            .overflow_hidden()
            .rounded_md();
        let focus = rgb(u32::from_str_radix(&cfg.appearance.focused_color[1..], 16)?);
        for (id, tile) in space.arrange(area, &space.order, &cfg) {
            let active = id == space.order[0];
            let mut pane = h_flex()
                .absolute()
                .justify_center()
                .overflow_hidden()
                .left(scale(tile.x))
                .top(scale(tile.y))
                .w(scale(tile.w))
                .h(scale(tile.h))
                .bg(if active { rgb(0x155075) } else { rgb(0x364762) })
                .text_color(rgb(0xf1f5f9))
                .rounded_sm();
            if active && cfg.appearance.border_width > 0 {
                pane = pane
                    .border(px((cfg.appearance.border_width as f32 / 6.).max(1.)))
                    .border_color(focus);
            }
            if tile.w > 240 && tile.h > 240 {
                pane = pane.child(id.to_string());
            }
            screen = screen.child(pane);
        }
        Ok(v_flex().items_center().gap_2().py_2().child(screen).child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Default layout at 5120 × 1440"),
        ))
    }

    fn save(&mut self, cx: &App) -> Result<()> {
        let mut values = self.document.values.clone();
        self.general.write(&mut values["general"], cx)?;
        self.appearance.write(&mut values["appearance"], cx)?;
        self.layout.write(&mut values["layout"], cx)?;
        let names = self.ignored.read(cx).value();
        if names.as_str() != ignored_names(&values) {
            values["general"]["ignore_apps"] = Value::Array(
                names
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(Value::from)
                    .collect(),
            );
        }
        for (name, rows) in [("rules", &self.rules), ("workspaces", &self.workspaces)] {
            if rows.is_empty() && values.get(name).is_none() {
                continue;
            }
            let mut entries = Vec::new();
            for (i, row) in rows.iter().enumerate() {
                let mut data = Value::Table(toml::Table::new());
                row.write(&mut data, cx)
                    .map_err(|e| format!("{name} #{} — {e}", i + 1))?;
                entries.push(data);
            }
            values
                .as_table_mut()
                .unwrap()
                .insert(name.into(), Value::Array(entries));
        }
        let mut keys = toml::Table::new();
        for binding in &self.bindings {
            let action = binding
                .action
                .read(cx)
                .selected_value()
                .ok_or("Choose an action")?;
            let action = if action == "disabled" { "" } else { action };
            let old = values["keybindings"]
                .get(&binding.key)
                .and_then(Value::as_str);
            let unchanged = old.filter(|s| s.replace(['-', ' '], "_") == action);
            keys.insert(
                binding.key.clone(),
                Value::from(unchanged.unwrap_or(action)),
            );
        }
        values["keybindings"] = Value::Table(keys);
        self.document.save(values)?;
        self.dirty = false;
        self.status = "Settings saved".into();
        self.error = false;
        Ok(())
    }

    fn discard(&mut self, action: Discard, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm = None;
        match action {
            Discard::Close => window.remove_window(),
            Discard::Reload => match self.document.reload() {
                Ok(doc) => {
                    let page = self.page;
                    *self = Self::new(doc, window, cx);
                    self.page = page;
                    self.status = "Settings reloaded".into();
                }
                Err(e) => self.fail(e),
            },
        }
        cx.notify();
    }

    fn fail(&mut self, e: Box<dyn std::error::Error>) {
        self.error = true;
        self.status = e.to_string();
    }

    fn add_binding(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let key = self.new_key.read(cx).value().trim().to_owned();
        let chord = config::shortcut(&key)?;
        if let Some(existing) = self
            .bindings
            .iter()
            .find(|b| config::shortcut(&b.key).ok() == Some(chord))
        {
            return Err(format!("Edit the existing shortcut {}.", existing.key).into());
        }
        self.bindings
            .insert(0, Binding::new(key, "", false, window, cx));
        self.new_key
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.changed(cx);
        Ok(())
    }

    fn shortcuts(&self, cx: &mut Context<Self>) -> Div {
        let mut list = v_flex().gap_2().child(
            h_flex()
                .gap_2()
                .mb_2()
                .child(
                    Input::new(&self.new_key)
                        .id("new-key")
                        .aria_label("New shortcut")
                        .w(px(235.)),
                )
                .child(
                    Button::new("add-key")
                        .icon(IconName::Plus)
                        .label("Add shortcut")
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Err(e) = this.add_binding(window, cx) {
                                this.fail(e);
                                cx.notify();
                            }
                        })),
                ),
        );
        for (i, binding) in self.bindings.iter().enumerate() {
            list = list.child(
                h_flex()
                    .gap_2()
                    .flex_shrink_0()
                    .child(div().flex_1().child(binding.key.clone()))
                    .child(
                        Select::new(&binding.action)
                            .id(("shortcut", i))
                            .accessibility_label(binding.key.clone())
                            .w(px(256.)),
                    )
                    .child(div().w_8().when(!binding.builtin, |slot| {
                        slot.child(
                            Button::new(("remove-key", i))
                                .small()
                                .ghost()
                                .icon(IconName::Close)
                                .tooltip("Remove shortcut")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.bindings.remove(i);
                                    this.changed(cx);
                                })),
                        )
                    })),
            );
        }
        list
    }

    fn entries(&mut self) -> &mut Vec<Form> {
        if self.page == Page::Rules {
            &mut self.rules
        } else {
            &mut self.workspaces
        }
    }

    fn add_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut data = toml::Table::new();
        let specs = if self.page == Page::Rules {
            form::RULE
        } else {
            let id = (1..=9)
                .find(|id| {
                    !self.workspaces.iter().any(|form| {
                        let mut row = Value::Table(toml::Table::new());
                        form.write(&mut row, cx).is_ok() && row["id"].as_integer() == Some(*id)
                    })
                })
                .unwrap_or(1);
            data.insert("id".into(), Value::Integer(id));
            form::WORKSPACE
        };
        self.entries()
            .insert(0, Form::new(specs, &Value::Table(data), true, window, cx));
        self.expanded = Some(0);
        self.changed(cx);
    }

    fn collection(&self, cx: &mut Context<Self>) -> Div {
        let rules = self.page == Page::Rules;
        let entries = if rules { &self.rules } else { &self.workspaces };
        let mut list = v_flex().gap_2().child(
            h_flex()
                .gap_2()
                .mb_2()
                .child(
                    Button::new("add")
                        .icon(IconName::Plus)
                        .label(if rules {
                            "Add rule"
                        } else {
                            "Add workspace override"
                        })
                        .disabled(!rules && entries.len() >= 9)
                        .on_click(cx.listener(|this, _, window, cx| this.add_entry(window, cx))),
                )
                .when(rules, |bar| {
                    bar.child(
                        Button::new("add-default-rules")
                            .label("Add default rules")
                            .tooltip("Append missing utility rules after your existing rules")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Err(e) = this.add_default_rules(window, cx) {
                                    this.fail(e);
                                    cx.notify();
                                }
                            })),
                    )
                }),
        );
        for (i, form) in entries.iter().enumerate() {
            let expanded = self.expanded == Some(i);
            let summary = form.summary(cx);
            let title = if rules {
                format!("{}.  {summary}", i + 1)
            } else {
                format!("Workspace {summary}")
            };
            let mut header = h_flex().gap_1().child(
                h_flex()
                    .id(("entry", i))
                    .role(Role::Button)
                    .aria_label(title.clone())
                    .tab_index(0)
                    .cursor_pointer()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .py_2()
                    .child(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .child(div().truncate().child(title))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.expanded = (!expanded).then_some(i);
                        cx.notify();
                    })),
            );
            if rules {
                for (up, icon, label) in [
                    (true, IconName::ArrowUp, "Move up"),
                    (false, IconName::ArrowDown, "Move down"),
                ] {
                    header = header.child(
                        Button::new((label, i))
                            .small()
                            .ghost()
                            .icon(icon)
                            .tooltip(label)
                            .disabled(if up { i == 0 } else { i + 1 == entries.len() })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let next = if up { i - 1 } else { i + 1 };
                                this.rules.swap(i, next);
                                this.expanded = None;
                                this.changed(cx);
                            })),
                    );
                }
            }
            header = header.child(
                Button::new(("delete", i))
                    .small()
                    .ghost()
                    .icon(IconName::Close)
                    .tooltip("Remove")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.entries().remove(i);
                        this.expanded = None;
                        this.changed(cx);
                    })),
            );
            let mut row = v_flex()
                .flex_shrink_0()
                .px_3()
                .py_1()
                .border_1()
                .rounded_lg()
                .border_color(cx.theme().border)
                .child(header);
            if expanded {
                row = row.child(form.render(cx));
            }
            list = list.child(row);
        }
        list
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let bar = h_flex()
            .flex_shrink_0()
            .gap_3()
            .p_4()
            .border_t_1()
            .border_color(cx.theme().border);
        if let Some(action) = self.confirm {
            return bar
                .child(div().flex_1().child("Discard unsaved changes?"))
                .child(
                    Button::new("cancel")
                        .label("Keep editing")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirm = None;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("discard")
                        .danger()
                        .label("Discard")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.discard(action, window, cx);
                        })),
                );
        }
        let text = if self.status.is_empty() && self.dirty {
            "Unsaved changes".into()
        } else {
            self.status.clone()
        };
        bar.child(
            div()
                .flex_1()
                .min_w_0()
                .max_h(px(88.))
                .text_sm()
                .text_color(if self.error {
                    cx.theme().danger
                } else {
                    cx.theme().muted_foreground
                })
                .child(text)
                .overflow_y_scrollbar(),
        )
        .child(
            Button::new("reload")
                .label("Reload")
                .icon(IconName::RefreshCw)
                .on_click(cx.listener(|this, _, window, cx| {
                    if this.dirty {
                        this.confirm = Some(Discard::Reload);
                        cx.notify();
                    } else {
                        this.discard(Discard::Reload, window, cx);
                    }
                })),
        )
        .child(
            Button::new("save")
                .primary()
                .label("Save changes")
                .disabled(!self.dirty)
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Err(e) = this.save(cx) {
                        this.fail(e);
                    }
                    cx.notify();
                })),
        )
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut sidebar = v_flex()
            .w(px(202.))
            .h_full()
            .flex_shrink_0()
            .gap_1()
            .p_3()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .px_2()
                    .py_4()
                    .gap_2()
                    .child(
                        h_flex()
                            .size_8()
                            .justify_center()
                            .rounded_lg()
                            .bg(rgb(0x0284c7))
                            .text_color(rgb(0xffffff))
                            .font_weight(FontWeight::BOLD)
                            .child("W"),
                    )
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("WideTile")),
            );
        for page in Page::ALL {
            let (name, icon, _) = page.details();
            let active = self.page == page;
            let hover = cx.theme().sidebar_accent;
            sidebar = sidebar.child(
                h_flex()
                    .id(name)
                    .role(Role::Button)
                    .aria_label(name)
                    .tab_index(0)
                    .cursor_pointer()
                    .gap_3()
                    .py_2()
                    .px_3()
                    .rounded_md()
                    .hover(move |s| s.bg(hover))
                    .when(active, |row| {
                        row.bg(hover).font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(icon)
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.page = page;
                        this.expanded = None;
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        let (title, _, description) = self.page.details();
        let content = match self.page {
            Page::General => self.general.render(cx),
            Page::Appearance | Page::Layouts => {
                let form = if self.page == Page::Appearance {
                    &self.appearance
                } else {
                    &self.layout
                };
                let preview = self.preview(cx).unwrap_or_else(|e| {
                    v_flex()
                        .h(px(158.))
                        .justify_center()
                        .items_center()
                        .text_color(cx.theme().danger)
                        .child(e.to_string())
                });
                v_flex().child(preview).child(form.render(cx))
            }
            Page::Workspaces | Page::Rules => self.collection(cx),
            Page::Shortcuts => self.shortcuts(cx),
            Page::Ignored => v_flex().child(
                Textarea::new(&self.ignored)
                    .aria_label("Ignored apps")
                    .h(px(400.)),
            ),
        };
        h_flex()
            .size_full()
            .text_sm()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(sidebar)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        v_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .px_8()
                            .pt_7()
                            .pb_4()
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(description),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .px_8()
                            .pb_6()
                            .child(content)
                            .overflow_y_scrollbar()
                            .id(title),
                    )
                    .child(self.footer(cx)),
            )
    }
}
