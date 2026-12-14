use super::{config::*, layout::*};
const AREA: Rect = Rect {
    x: -5120,
    y: 32,
    w: 5120,
    h: 1408,
};
fn setup(n: usize) -> (Config, Space) {
    let cfg = parse("[appearance]\ninner_gap=0\nouter_gap=0").unwrap();
    let mut s = Space::new(&cfg, 1);
    for id in 1..=n {
        s.insert(id, AREA, &s.order.clone(), &cfg, false);
    }
    (cfg, s)
}
#[test]
fn master_stays_centered() {
    let (c, s) = setup(5);
    for n in 1..=5 {
        let t = s.arrange(AREA, &s.order[..n], &c);
        assert_eq!(
            t[&1],
            Rect {
                x: -3840,
                y: 32,
                w: 2560,
                h: 1408
            }
        );
        if n > 1 {
            assert_eq!(t[&2].x, -5120)
        }
        if n > 2 {
            assert_eq!(t[&3].x, -1280)
        }
    }
}
#[test]
fn configurable_master() {
    let (mut c, mut s) = setup(5);
    c.layout.master.first_side = Position::Right;
    s.count = 2;
    let t = s.arrange(AREA, &s.order, &c);
    assert_eq!(t[&2].y, 736);
    assert_eq!(t[&3].x, -1280);
    for p in [Position::Left, Position::Right] {
        s.position = p;
        s.width = "1800px".into();
        let t = s.arrange(AREA, &s.order, &c);
        assert_eq!(t[&1].w, 1800);
        assert_eq!(t[&3].w, 3320);
        assert_eq!(t[&1].x, if p == Position::Left { -5120 } else { -1800 });
    }
    assert_eq!(width("16:9", 5120, 1440), Some(2560));
}
#[test]
fn columns_balance() {
    let (c, mut s) = setup(5);
    s.layout = Layout::Columns;
    let t = s.arrange(AREA, &s.order, &c);
    assert_eq!(t[&1].x, t[&4].x);
    assert_eq!(t[&2].x, t[&5].x);
    assert_eq!(t[&3].h, 1408);
}
#[test]
fn dwindle_targets_focused_leaf_and_collapses() {
    let (c, mut s) = setup(2);
    s.layout = Layout::Dwindle;
    s.focused = Some(1);
    s.insert(3, AREA, &[1, 2], &c, false);
    s.insert(4, AREA, &[1, 2, 3], &c, false);
    let t = s.arrange(AREA, &s.order, &c);
    assert_eq!(t[&2].w, 2560);
    assert_eq!(t[&1].w, 1280);
    assert_eq!(t[&4].h, 704);
    assert_eq!(s.arrange(AREA, &[1, 2], &c)[&1].w, 2560);
    s.remove(2);
    assert_eq!(s.arrange(AREA, &s.order, &c)[&3].w, 2560);
}
#[test]
fn shortcuts_are_keys_and_actions_can_repeat() {
    let defaults = parse("").unwrap();
    assert_eq!(defaults.keybindings["Alt+Enter"], "promote_master");
    assert_eq!(defaults.keybindings["Alt+Space"], "toggle_float");

    let cfg = parse(
        r#"
        [keybindings]
        "Alt+Enter" = "toggle_float"
        "Alt+Space" = ""
        "Win+T" = "toggle_float"
    "#,
    )
    .unwrap();
    assert_eq!(cfg.keybindings["Alt+Enter"], "toggle_float");
    assert_eq!(cfg.keybindings["Win+T"], "toggle_float");
    assert_eq!(cfg.keybindings["Alt+Space"], "");
    assert_eq!(cfg.keybindings["Alt+H"], "focus_left");
}
#[test]
fn invalid_bindings_are_rejected() {
    for binding in [
        "'Alt+Enter' = 'missing_action'",
        "'Alt+Unknown' = 'toggle_float'",
        "'Alt+Unknown' = ''",
        "'Ctrl+Alt+H' = 'toggle_float'", // Same as the default Alt+Ctrl+H.
        "toggle_float = 'Alt+Space'",
    ] {
        assert!(
            parse(&format!("[keybindings]\n{binding}")).is_err(),
            "{binding}"
        );
    }
}
#[test]
fn rules_and_settings() {
    let cfg =
        parse("[[rules]]\nprocess='Firefox.exe'\ntitle='(?i)bitwarden'\naction='float'").unwrap();
    let r = &cfg.rules[0];
    assert!(!r.matches("firefox.exe", "Loading", ""));
    assert!(r.matches("FIREFOX.EXE", "Bitwarden passkey", ""));
    assert!(!r.matches("firefox2exe", "Bitwarden", ""));
    for bad in [
        "[general]\nworkspaces=0",
        "[[rules]]\ntitle='('",
        "[layout.master]\nwidth='1:0'",
        "[unknown]",
    ] {
        assert!(parse(bad).is_err(), "{bad}")
    }
}
#[test]
fn bounds_and_gaps() {
    let (mut c, mut s) = setup(8);
    c.appearance.inner_gap = 7;
    c.appearance.outer_gap = 9;
    for layout in [Layout::Master, Layout::Columns, Layout::Dwindle] {
        s.layout = layout;
        let t = s.arrange(AREA, &s.order, &c);
        for (&i, r) in &t {
            assert!(r.x >= AREA.x + 9 && r.y >= AREA.y + 9 && r.x + r.w <= -9 && r.y + r.h <= 1431);
            for (&j, q) in &t {
                assert!(
                    i == j
                        || r.x + r.w + 7 <= q.x
                        || q.x + q.w + 7 <= r.x
                        || r.y + r.h + 7 <= q.y
                        || q.y + q.h + 7 <= r.y
                )
            }
        }
    }
}

use crate::{
    manager::{Change, Manager},
    native::{Kind, Monitor, Window},
};
fn win(id: Id) -> Window {
    Window {
        hwnd: id,
        pid: id as u32,
        process: "firefox.exe".into(),
        title: "Starting".into(),
        class: "Mozilla".into(),
        monitor: "A".into(),
        rect: Rect {
            x: -900,
            y: 60,
            w: 500,
            h: 300,
        },
        kind: Kind::Normal,
        hidden: false,
    }
}
fn screens() -> Vec<Monitor> {
    let right = Rect { x: 0, ..AREA };
    vec![
        Monitor {
            name: "A".into(),
            work: AREA,
            bounds: AREA,
        },
        Monitor {
            name: "B".into(),
            work: right,
            bounds: right,
        },
    ]
}
fn manager(input: &str) -> Manager {
    Manager::new(parse(input).unwrap())
}
#[test]
fn widetile_imports_the_previous_profile_once() {
    use std::fs;
    let root = tempfile::tempdir().unwrap();
    let previous = root.path().join("WinWideMan");
    fs::create_dir(&previous).unwrap();
    let original = "[general]\nignore_apps = ['Manual.exe']\n";
    fs::write(previous.join("config.toml"), original).unwrap();
    fs::write(previous.join("state.json"), "{}").unwrap();
    fs::write(previous.join("last-error.txt"), "stale").unwrap();

    let current = profile_directory(root.path()).unwrap();
    assert_eq!(current, root.path().join("WideTile"));
    assert_eq!(
        fs::read_to_string(current.join("config.toml")).unwrap(),
        original
    );
    assert_eq!(
        fs::read_to_string(current.join("state.json")).unwrap(),
        "{}"
    );
    assert!(!current.join("last-error.txt").exists());

    fs::write(current.join("config.toml"), "# updated").unwrap();
    fs::remove_file(current.join("state.json")).unwrap();
    let next = profile_directory(root.path()).unwrap();
    assert_eq!(
        fs::read_to_string(next.join("config.toml")).unwrap(),
        "# updated"
    );
    assert!(!next.join("state.json").exists());
    assert_eq!(
        fs::read_to_string(previous.join("config.toml")).unwrap(),
        original
    );
}

#[test]
fn default_utilities_are_rules_and_the_ignore_list_is_opt_in() {
    for input in [DEFAULT, "", "[general]\nignore_apps = []"] {
        let cfg = parse(input).unwrap();
        assert!(cfg.general.ignore_apps.is_empty());
        assert_eq!(cfg.rules.len(), 10);
        assert!(
            cfg.rules
                .iter()
                .all(|rule| rule.action == Some(Action::Float))
        );
    }
}

#[test]
fn custom_ignore_list_matches_exact_executables() {
    let cfg = parse("[general]\nignore_apps = ['Zoom.exe', 'Example Tool.exe']").unwrap();
    assert!(cfg.general.ignores("ZOOM.EXE"));
    assert!(cfg.general.ignores("Example Tool.exe"));
    assert!(!cfg.general.ignores("MyZoom.exe"));
    assert!(!cfg.general.ignores("Zoom.exe.bak"));
    for entry in ["", "  ", "*.exe", "C:/Tools/Zoom.exe"] {
        assert!(parse(&format!("[general]\nignore_apps = ['{entry}']")).is_err());
    }
}

#[test]
fn app_list_deduplicates_names_and_overrides_window_rules() {
    let mut m = manager(
        r#"
        [general]
        ignore_apps = ["Firefox.exe", "FIREFOX.EXE"]
        [[rules]]
        process = "firefox.exe"
        action = "float"
        position = "center"
        workspace = 2
    "#,
    );
    assert_eq!(m.cfg.general.ignore_apps.len(), 1);
    assert!(!m.cfg.general.ignores("Zoom.exe"));
    let apps = vec![
        win(1),
        Window {
            kind: Kind::Borderless,
            ..win(2)
        },
    ];
    for w in &apps {
        let info = super::window_info(w, &m.cfg, false);
        assert_eq!(info["reason"], "ignored by app list");
        assert!(info["rule"].is_null());
    }
    assert!(m.reconcile(apps.clone(), screens(), 1).is_empty());
    m.command("toggle_float", 1, AREA.center());
    m.command("workspace_send_2", 1, AREA.center());
    m.command("workspace_switch_3", 1, AREA.center());
    assert!(m.reconcile(apps, screens(), 1).is_empty());
    assert!(m.info(1).is_none() && m.info(2).is_none());
    assert!(m.tiles.is_empty());
}

#[test]
fn reloading_ignore_list_releases_hidden_windows_and_allows_reentry() {
    let mut m = manager("");
    let mut w = Window {
        process: "Zoom.exe".into(),
        ..win(1)
    };
    m.reconcile(vec![w.clone()], screens(), 1);
    assert!(m.tiles.contains_key(&1));
    m.command("workspace_switch_2", 1, AREA.center());
    assert_eq!(
        m.reconcile(vec![w.clone()], screens(), 0),
        vec![Change::Hide(1)]
    );
    w.hidden = true;
    m.reload(parse("[general]\nignore_apps = ['Zoom.exe']").unwrap());
    assert_eq!(
        m.reconcile(vec![w.clone()], screens(), 0),
        vec![Change::Reveal(1)]
    );
    assert!(m.info(1).is_none());
    w.hidden = false;
    m.reload(parse("[general]\nignore_apps = []").unwrap());
    m.reconcile(vec![w], screens(), 1);
    assert_eq!(m.info(1).unwrap().0, 2);
    assert!(m.tiles.contains_key(&1));
}

#[test]
fn default_utilities_float_without_displacing_the_master() {
    let mut m = manager(DEFAULT);
    let mut apps = vec![Window {
        title: "Task Manager".into(),
        ..win(1)
    }];
    m.reconcile(apps.clone(), screens(), 1);
    let master = m.tiles[&1];
    for (i, process) in [
        "TASKMGR.EXE",
        "resmon.exe",
        "SystemSettings.exe",
        "CalculatorApp.exe",
        "calc.exe",
        "SnippingTool.exe",
        "SndVol.exe",
        "charmap.exe",
        "Magnify.exe",
        "osk.exe",
    ]
    .iter()
    .enumerate()
    {
        apps.push(Window {
            process: process.to_string(),
            ..win(i + 2)
        });
    }
    assert!(m.reconcile(apps.clone(), screens(), 2).is_empty());
    assert_eq!(m.tiles.len(), 1);
    assert_eq!(m.tiles[&1], master);
    for w in &apps[1..] {
        assert!(m.info(w.hwnd).unwrap().1, "{}", w.process);
        let info = super::window_info(w, &m.cfg, false);
        assert_eq!(info["reason"], "floating rule");
        assert!(info["rule"].is_number());
    }
    apps[1].title = "Processes".into();
    apps.push(Window {
        process: "explorer.exe".into(),
        ..win(12)
    });
    m.reconcile(apps, screens(), 2);
    assert!(m.info(2).unwrap().1);
    assert!(m.tiles.contains_key(&12));
}
#[test]
fn utility_defaults_can_be_overridden_or_disabled() {
    let taskmgr = Window {
        process: "Taskmgr.exe".into(),
        ..win(1)
    };
    for input in [
        "rules = []",
        "[[rules]]\nprocess='Taskmgr.exe'\naction='tile'",
    ] {
        let mut m = manager(input);
        m.reconcile(vec![taskmgr.clone()], screens(), 1);
        assert!(m.tiles.contains_key(&1));
    }
    let mut m = manager("[general]\nignore_apps = ['Taskmgr.exe']");
    m.reconcile(vec![taskmgr], screens(), 1);
    assert!(m.info(1).is_none());
}
#[test]
fn dynamic_rules_respect_manual_overrides() {
    for sticky in [false, true] {
        let mut m = manager(&format!(
            "[[rules]]\ntitle='Bitwarden'\naction='float'\nposition='center'\nsticky={sticky}"
        ));
        let mut w = win(1);
        let original = w.rect;
        m.reconcile(vec![w.clone()], screens(), 1);
        w.rect = m.tiles[&1];
        w.title = "Bitwarden".into();
        let changes = m.reconcile(vec![w.clone()], screens(), 1);
        assert_eq!(
            changes,
            vec![Change::Move(1, original.anchor(AREA, "center"))]
        );
        assert!(m.tiles.is_empty());
        w.title = "Other".into();
        m.reconcile(vec![w.clone()], screens(), 1);
        assert_eq!(m.tiles.is_empty(), sticky);
        if sticky {
            m.command("toggle_float", 1, (0, 0));
            w.title = "Bitwarden".into();
            m.reconcile(vec![w], screens(), 1);
            assert!(m.tiles.contains_key(&1));
        }
    }
}
#[test]
fn protected_windows_are_never_automatically_tiled() {
    let mut m = manager("[[rules]]\nclass='Mozilla'\naction='tile'");
    for kind in [
        Kind::Borderless,
        Kind::Dialog,
        Kind::Fullscreen,
        Kind::Maximized,
        Kind::Cloaked,
        Kind::Minimized,
        Kind::System,
    ] {
        let w = Window { kind, ..win(1) };
        assert!(m.reconcile(vec![w], screens(), 1).is_empty());
        assert!(m.tiles.is_empty())
    }
    let mut m = manager("");
    m.reconcile(vec![win(1)], screens(), 1);
    for kind in [Kind::Borderless, Kind::Fullscreen, Kind::Maximized] {
        assert!(
            m.reconcile(vec![Window { kind, ..win(1) }], screens(), 1)
                .is_empty()
        );
    }
}
#[test]
fn cli_actions_and_workspace_bindings_agree() {
    let cfg = parse("").unwrap();
    assert_eq!(
        super::action_name(&["toggle-float".into()]).unwrap(),
        "toggle_float"
    );
    for n in 1..=9 {
        for (verb, modifier) in [("workspace-switch", ""), ("workspace-send", "Shift+")] {
            let name = super::action_name(&[verb.into(), n.to_string()]).unwrap();
            assert_eq!(cfg.keybindings[&format!("Alt+{modifier}{n}")], name);
            assert!(commands().contains(&name));
        }
    }
    let custom = parse(
        r#"[keybindings]
        "Win+3" = "workspace-switch 3"
        "Win+Shift+3" = "workspace-send 3"
    "#,
    )
    .unwrap();
    assert_eq!(custom.keybindings["Win+3"], "workspace_switch_3");
    assert_eq!(custom.keybindings["Win+Shift+3"], "workspace_send_3");
    for verb in ["workspace-switch", "workspace-send"] {
        assert!(super::action_name(&[verb.into()]).is_err());
        for bad in ["0", "10", "x"] {
            assert!(super::action_name(&[verb.into(), bad.into()]).is_err());
        }
    }
}
#[test]
fn workspace_send_moves_only_the_focused_window_without_switching() {
    let mut m = manager("");
    let apps = vec![win(1), win(2)];
    m.reconcile(apps.clone(), screens(), 1);
    m.command("workspace_send_3", 1, AREA.center());
    let changes = m.reconcile(apps.clone(), screens(), 2);
    assert!(changes.contains(&Change::Hide(1)));
    assert!(m.tiles.contains_key(&2));
    assert!(!m.tiles.contains_key(&1));
    m.command("workspace_switch_3", 2, AREA.center());
    m.reconcile(apps, screens(), 0);
    assert!(m.tiles.contains_key(&1));
    assert!(!m.tiles.contains_key(&2));
}
#[test]
fn workspaces_are_independent_and_monocle_restores() {
    let mut m = manager("");
    let apps = vec![
        win(1),
        win(2),
        Window {
            monitor: "B".into(),
            ..win(3)
        },
    ];
    m.reconcile(apps.clone(), screens(), 1);
    let previous = m.tiles.clone();
    m.command("workspace_switch_2", 1, (0, 0));
    let changes = m.reconcile(apps.clone(), screens(), 0);
    assert!(changes.contains(&Change::Hide(1)) && changes.contains(&Change::Hide(2)));
    assert_eq!(m.tiles[&3], previous[&3]);
    m.command("workspace_switch_1", 0, AREA.center());
    m.reconcile(apps.clone(), screens(), 1);
    assert_eq!(m.tiles, previous);
    m.command("centered_monocle", 2, AREA.center());
    let changes = m.reconcile(apps.clone(), screens(), 2);
    assert!(changes.contains(&Change::Hide(1)));
    assert_eq!(m.tiles[&2].center(), AREA.center());
    m.command("centered_monocle", 2, AREA.center());
    m.reconcile(apps, screens(), 2);
    assert_eq!(m.tiles, previous);
}
#[test]
fn minimize_restore_and_close() {
    let mut m = manager("");
    let mut apps = vec![win(1), win(2), win(3)];
    m.reconcile(apps.clone(), screens(), 1);
    let previous = m.tiles.clone();
    apps[0].kind = Kind::Minimized;
    m.reconcile(apps.clone(), screens(), 2);
    assert_eq!(m.tiles[&2], previous[&1]);
    apps[0].kind = Kind::Normal;
    m.reconcile(apps, screens(), 1);
    assert_eq!(m.tiles, previous);
    m.reconcile(vec![win(2), win(3)], screens(), 2);
    assert_eq!(m.tiles[&2], previous[&1]);
}
#[test]
fn resizing_swapping_and_detaching() {
    let mut m = manager("");
    let mut apps = vec![win(1), win(2), win(3)];
    m.reconcile(apps.clone(), screens(), 1);
    let r = m.tiles[&1];
    m.command("resize_right", 1, AREA.center());
    m.reconcile(apps.clone(), screens(), 1);
    assert!(m.tiles[&1].w > r.w);
    let new = m.tiles[&1];
    apps[0].rect = new;
    m.drag = Some((1, new, false));
    m.finish_drag(Some(apps[0].clone()), m.tiles[&2].center(), false);
    m.reconcile(apps.clone(), screens(), 1);
    assert_eq!(m.tiles[&2], new);
    m.drag = Some((1, new, true));
    m.finish_drag(Some(apps[0].clone()), (500, 0), false);
    m.reconcile(apps, screens(), 1);
    assert!(!m.tiles.contains_key(&1));
}
#[test]
fn assignments_and_ignored_windows() {
    let mut m = manager(
        "[[rules]]\ntitle='Ignore'\naction='ignore'\n[[rules]]\ntitle='Other'\nworkspace=4",
    );
    let changes = m.reconcile(
        vec![
            Window {
                title: "Other".into(),
                ..win(1)
            },
            Window {
                title: "Ignore".into(),
                ..win(2)
            },
        ],
        screens(),
        1,
    );
    assert_eq!(changes, vec![Change::Hide(1)]);
    assert!(m.info(2).is_none());
}
#[test]
fn no_resize_loop_on_rejection() {
    let mut m = manager("");
    assert_eq!(m.reconcile(vec![win(1)], screens(), 1).len(), 1);
    assert!(m.reconcile(vec![win(1)], screens(), 1).is_empty());
}
#[test]
fn anchors_preserve_size() {
    for (i, anchor) in ANCHORS.iter().enumerate() {
        let r = win(1).rect.anchor(AREA, anchor);
        assert_eq!((r.w, r.h), (500, 300));
        assert_eq!(r.x, [-5120, -2810, -500][i % 3]);
        assert_eq!(r.y, [1140, 586, 32][i / 3]);
    }
}
