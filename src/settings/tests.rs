use super::{Document, Settings};
use crate::config;
use gpui_kit::{
    AppContext, TestAppContext,
    base::Root,
    px, size,
    test::{TestQueryExt, TestWindowExt},
};
use std::fs;

#[test]
fn save_patches_partial_settings_and_preserves_comments() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.toml");
    let original = "\u{feff}# Custom\r\n[layout.master]\r\ncount = 2 # legacy\r\n[general]\r\nignore_apps = ['Camera Hub.exe']\r\n";
    fs::write(&file, original).unwrap();
    let mut doc = Document::open(file.clone()).unwrap();
    let mut values = doc.values.clone();
    values["layout"]["master"]["master_count"] = 3.into();
    values["appearance"]["border_width"] = 0.into();
    values["keybindings"]["Alt+Enter"] = "".into();
    doc.save(values).unwrap();
    let written = fs::read_to_string(&file).unwrap();
    assert!(written.starts_with(&original.replace("count = 2", "count = 3")));
    assert!(!written.contains("Alt+Space"));
    let settings = config::parse(&written).unwrap();
    assert_eq!(settings.layout.master.master_count, 3);
    assert_eq!(settings.appearance.border_width, 0);
    assert_eq!(settings.keybindings["Alt+Enter"], "");
}

#[test]
fn moving_rules_keeps_order_and_comments_and_deleting_all_clears_rules() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.toml");
    fs::write(
        &file,
        "[[rules]]\nprocess='first.exe' # Notes\n[[rules]]\nprocess='second.exe'\n",
    )
    .unwrap();
    let mut doc = Document::open(file.clone()).unwrap();
    let mut values = doc.values.clone();
    values["rules"].as_array_mut().unwrap().swap(0, 1);
    doc.save(values).unwrap();
    let written = fs::read_to_string(&file).unwrap();
    assert!(written.contains("process='first.exe' # Notes"));
    assert_eq!(
        config::parse(&written).unwrap().rules[0].process.as_deref(),
        Some("second.exe")
    );
    let mut values = doc.values.clone();
    values["rules"] = toml::Value::Array(vec![]);
    doc.save(values).unwrap();
    assert!(
        config::parse(&fs::read_to_string(file).unwrap())
            .unwrap()
            .rules
            .is_empty()
    );
}

#[test]
fn invalid_or_stale_edits_leave_file_intact() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.toml");
    let mut doc = Document::open(file.clone()).unwrap();
    let mut values = doc.values.clone();
    values["general"]["workspaces"] = 0.into();
    assert!(doc.save(values).is_err());
    assert!(!file.exists());
    fs::write(&file, "# updated externally").unwrap();
    assert!(doc.save(doc.values.clone()).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "# updated externally");
    fs::write(&file, "[broken").unwrap();
    assert!(Document::open(file).is_err());
}

#[gpui_kit::test]
fn edit_settings_in_a_window(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.toml");
    let doc = Document::open(file.clone()).unwrap();
    cx.update(gpui_kit::init);
    let handle = cx.open_window(size(px(940.), px(700.)), |window, cx| {
        let settings = cx.new(|cx| Settings::new(doc, window, cx));
        Root::new(settings, window, cx)
    });
    // Dropdown confirmation and search updates are deferred by GPUI Kit.
    let mut step = |f: fn(&mut gpui_kit::Window, &mut gpui_kit::App)| {
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            f(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    step(|window, cx| {
        window.click("start_paused", cx);
        window.click("Appearance", cx);
        window.click("inner_gap", cx);
        window.press("ctrl-a", cx);
        window.input("300", cx);
        window.click("save", cx);
    });
    assert!(!file.exists());
    step(|window, cx| {
        window.click("inner_gap", cx);
        window.press("ctrl-a", cx);
        window.input("12", cx);
        window.click("Layouts", cx);
        window.within("default").click("input", cx);
    });
    step(|window, cx| {
        window.press("down", cx);
        window.press("enter", cx);
    });
    step(|window, cx| {
        window.click("Workspaces", cx);
        window.click("add", cx);
        window.click("name", cx);
        window.input("Design", cx);
        window.click("Window rules", cx);
        window.click("add", cx);
        window.click("process", cx);
        window.input("example.exe", cx);
        window.click("Shortcuts", cx);
        window.click("new-key", cx);
        window.input("Win+F11", cx);
        window.click("add-key", cx);
        window.within(("shortcut", 0usize)).click("input", cx);
    });
    step(|window, cx| {
        window.input("toggle float", cx);
    });
    step(|window, cx| {
        window.press("enter", cx);
    });
    step(|window, cx| {
        window.click("Ignored apps", cx);
        let apps = window
            .find_all_by_label("Ignored apps")
            .into_iter()
            .find(|element| element.value().is_some())
            .unwrap();
        let names = apps.value().unwrap().lines().collect::<Vec<_>>();
        assert!(names.contains(&"PrintDialog.exe"));
        assert!(names.contains(&"ScreenClippingHost.exe"));
        assert!(!names.contains(&"SnippingTool.exe"));
        assert!(!names.contains(&"Taskmgr.exe"));
        window.click(apps.path().last().unwrap().clone(), cx);
        window.press("ctrl-a", cx);
        window.input("Camera Hub.exe\nExampleTool.exe", cx);
        window.click("save", cx);
        window.click("General", cx);
        window.click("start_paused", cx);
    });
    step(|window, cx| {
        window.click("reload", cx);
        window.click("discard", cx);
        window.click("mouse_follows_focus", cx);
        window.click("save", cx);
    });
    let config = config::parse(&fs::read_to_string(file).unwrap()).unwrap();
    assert!(config.general.start_paused);
    assert!(config.general.mouse_follows_focus);
    assert_eq!(config.general.ignore_apps.len(), 2);
    assert!(config.general.ignores("exampletool.exe"));
    assert_eq!(config.layout.default, config::Layout::Dwindle);
    assert_eq!(config.appearance.inner_gap, 12);
    assert_eq!(config.workspaces[0].name.as_deref(), Some("Design"));
    assert_eq!(config.rules[0].process.as_deref(), Some("example.exe"));
    assert_eq!(config.keybindings["Win+F11"], "toggle_float");
}

#[gpui_kit::test]
fn adding_default_rules_preserves_custom_priority_and_skips_duplicates(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.toml");
    fs::write(
        &file,
        r#"
        [general]
        ignore_apps = ["Custom.exe"]
        [[rules]]
        process = "TASKMGR.EXE"
        action = "tile"
        [[rules]]
        process = "SnippingTool.exe"
        title = "Editor"
        action = "tile"
        "#,
    )
    .unwrap();
    let doc = Document::open(file.clone()).unwrap();
    cx.update(gpui_kit::init);
    let handle = cx.open_window(size(px(940.), px(700.)), |window, cx| {
        let settings = cx.new(|cx| Settings::new(doc, window, cx));
        Root::new(settings, window, cx)
    });
    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("Window rules", cx);
        window.click("add-default-rules", cx);
        window.click("add-default-rules", cx);
        window.click("save", cx);
    })
    .unwrap();
    let saved = config::parse(&fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!(saved.general.ignore_apps.len(), 1);
    assert!(saved.general.ignores("Custom.exe"));
    assert_eq!(saved.rules.len(), 11);
    assert_eq!(saved.rules[0].process.as_deref(), Some("TASKMGR.EXE"));
    assert_eq!(saved.rules[0].action, Some(config::Action::Tile));
    assert_eq!(saved.rules[1].title.as_deref(), Some("Editor"));
    assert!(
        saved.rules[2..]
            .iter()
            .any(|r| r.matches("SnippingTool.exe", "", "")
                && r.action == Some(config::Action::Float))
    );
    assert!(
        !saved.rules[2..]
            .iter()
            .any(|r| r.matches("Taskmgr.exe", "", ""))
    );
}
