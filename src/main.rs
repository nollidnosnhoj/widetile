mod config;
mod desktop;
mod layout;
mod manager;
mod native;
mod runtime;
mod settings;
#[cfg(test)]
mod tests;
use native::Kind;
use serde_json::{Value, json};
use std::{
    env, fs,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const HELP: &str = r#"WideTile — automatic window tiling for Windows, tuned for ultrawide displays
  init                         Create the user configuration if missing
  settings                     Edit settings, window rules and ignored apps
  check [file]                 Validate TOML, including rules and shortcuts
  start [--paused]             Start the tray application
  run [--paused]               Run in this terminal
  pause | resume | reload | stop | recover
  windows [filter]             List desktop windows, including minimized windows
  processes [filter]           List running processes, including background apps
  inspect [HWND]               Explain a window (default is the foreground window)
  status                       Show monitor and workspace status
  bindings                     List configured keybindings
  action <name> [argument]     Run a window, layout or workspace action
  action toggle-float          Toggle floating for the focused window
  action workspace-switch 1..9 Switch workspace on the current monitor
  action workspace-send 1..9   Send the focused window to a workspace
  action --help                List all actions
Append --json to windows, processes, inspect, status or bindings for JSON output."#;

const ACTION_HELP: &str = r#"Usage: widetile action <name> [argument]
  action layout master|dwindle|columns
  action master-position left|center|right
  action workspace-switch 1..9
  action workspace-send 1..9
  action focus left|down|up|right
  action swap left|down|up|right
  action resize left|down|up|right
  action move center|left|top-right|...   Anchor a floating or borderless window

Any keybinding action can also be used directly after 'action', e.g. toggle-float."#;

fn action_name(args: &[String]) -> Result<String> {
    if let Some(verb @ ("workspace-switch" | "workspace-send")) = args.first().map(String::as_str) {
        let [_, number] = args else {
            return Err(format!("expected 'widetile action {verb} <1-9>'").into());
        };
        if !matches!(number.as_bytes(), [b'1'..=b'9']) {
            return Err(format!("{verb} requires a workspace number from 1 to 9").into());
        }
        return Ok(format!("{}_{number}", verb.replace('-', "_")));
    }
    let name = match args {
        [name] => name.clone(),
        [verb, arg] => {
            let prefix = match verb.as_str() {
                "move" => "anchor",
                "swap" => "move",
                "layout" | "master-position" | "focus" | "resize" => verb,
                _ => return Err(format!("unexpected argument '{arg}' for action '{verb}'").into()),
            };
            format!("{prefix}_{arg}")
        }
        _ => {
            return Err(
                "expected 'widetile action <name> [argument]', see 'widetile action --help'".into(),
            );
        }
    };
    Ok(name.replace('-', "_"))
}

fn window_info(w: &native::Window, cfg: &config::Config, running: bool) -> Value {
    let ignored = cfg.general.ignores(&w.process);
    let state = if running && !ignored {
        runtime::query(2, w.hwnd).unwrap_or(0)
    } else {
        0
    };
    let rule = if ignored {
        None
    } else if state >= 64 {
        Some(state / 64 - 1)
    } else {
        manager::matching(cfg, w)
    };
    let action = rule.and_then(|i| cfg.rules.get(i)).and_then(|r| r.action);
    let reason = match w.kind {
        _ if ignored => "ignored by app list",
        Kind::Fullscreen => "fullscreen",
        Kind::Maximized => "maximized",
        Kind::Minimized => "minimized",
        Kind::Cloaked => "cloaked",
        Kind::System => "system or inaccessible",
        _ if action == Some(config::Action::Ignore) => "ignored by rule",
        Kind::Borderless => "borderless",
        Kind::Dialog => "dialog or owned window",
        _ if state & 32 != 0 && state & 16 != 0 => "manual float",
        _ if state & 32 != 0 => "manual tile",
        _ if state & 16 != 0 || action == Some(config::Action::Float) => "floating rule",
        _ if state != 0 => "tiled",
        _ => "eligible for tiling",
    };
    let mut value = json!(w);
    value["reason"] = json!(reason);
    value["workspace"] = json!((state != 0).then_some(state % 16));
    value["rule"] = json!(rule.map(|i| i + 1));
    value
}
fn matches(filter: &str, fields: &[&str]) -> bool {
    fields.iter().any(|s| s.to_lowercase().contains(filter))
}
fn main() {
    if let Err(e) = cli() {
        eprintln!("widetile: {e}");
        std::process::exit(1)
    }
}
fn cli() -> Result<()> {
    native::dpi();
    let mut args = env::args().skip(1).collect::<Vec<_>>();
    let json = args.iter().any(|s| s == "--json");
    args.retain(|s| s != "--json");
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let arg = args.get(1).map(String::as_str);
    let filter = arg.unwrap_or_default().to_lowercase();
    let running = !runtime::find().is_null();
    match cmd {
        "help" | "-h" | "--help" => println!("{HELP}"),
        "--version" | "-V" => println!("widetile {}", env!("CARGO_PKG_VERSION")),
        "settings" => settings::run(),
        "init" => {
            let dir = config::directory()?;
            fs::create_dir_all(&dir)?;
            let path = dir.join("config.toml");
            if !path.try_exists()? {
                fs::write(&path, config::DEFAULT)?
            }
            println!("{}", path.display())
        }
        "check" => {
            let cfg = if let Some(p) = arg {
                config::parse(&fs::read_to_string(p)?)?
            } else {
                config::load()?
            };
            println!(
                "Valid configuration ({} workspaces, {} rules, {} ignored apps)",
                cfg.general.workspaces,
                cfg.rules.len(),
                cfg.general.ignore_apps.len()
            )
        }
        "run" => runtime::run(arg == Some("--paused"))?,
        "__guard" => desktop::guard(arg.ok_or("missing process")?.parse()?),
        "recover" => runtime::recover()?,
        "start" => {
            if running {
                return Err("already running".into());
            }
            config::load()?;
            let mut child = desktop::spawn(if arg == Some("--paused") {
                &["run", "--paused"]
            } else {
                &["run"]
            })?;
            let start = Instant::now();
            loop {
                if child.try_wait()?.is_some() {
                    return Err("could not start, use 'widetile run' for details".into());
                }
                if runtime::query(0, 0).is_ok() {
                    break;
                }
                if start.elapsed() > Duration::from_secs(8) {
                    return Err("startup has not completed".into());
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            println!("WideTile started (PID {})", child.id());
        }
        "processes" | "list-processes" => {
            let mut ps = native::processes()?;
            ps.retain(|p| matches(&filter, &[&p.process, &p.pid.to_string()]));
            if json {
                println!("{}", serde_json::to_string(&ps)?)
            } else {
                println!("{:>8}  PROCESS", "PID");
                for p in ps {
                    println!("{:>8}  {}", p.pid, p.process)
                }
            }
        }
        "windows" | "list-windows" | "inspect" => {
            let cfg = config::load().or_else(|_| config::parse(""))?;
            let single = cmd == "inspect";
            let windows = if single {
                let id = match arg {
                    None => native::foreground(),
                    Some(s) if s.starts_with("0x") => usize::from_str_radix(&s[2..], 16)?,
                    Some(s) => s.parse()?,
                };
                vec![native::inspect(id).ok_or("no visible top-level application window found")?]
            } else {
                native::windows()
            };
            let mut rows = vec![];
            if !json && !single {
                println!(
                    "{:>12} {:>7}  {:<24} {:<22} {:<24} TITLE",
                    "HWND", "PID", "PROCESS", "STATE", "CLASS"
                )
            }
            for w in windows {
                if !single
                    && !matches(
                        &filter,
                        &[&w.process, &w.title, &w.class, &w.pid.to_string()],
                    )
                {
                    continue;
                }
                let data = window_info(&w, &cfg, running);
                if single {
                    println!("{}", serde_json::to_string_pretty(&data)?)
                } else if json {
                    rows.push(data)
                } else {
                    println!(
                        "{:>12} {:>7}  {:<24} {:<22} {:<24} {}",
                        w.hwnd,
                        w.pid,
                        w.process,
                        data["reason"].as_str().unwrap(),
                        w.class,
                        w.title.replace(['\r', '\n'], " ")
                    )
                }
            }
            if json && !single {
                println!("{}", serde_json::to_string(&rows)?)
            }
        }
        "status" => {
            let cfg = config::load().or_else(|_| config::parse(""))?;
            let paused = running && runtime::query(0, 0)? == 2;
            if !json {
                println!(
                    "WideTile {}",
                    if !running {
                        "stopped"
                    } else if paused {
                        "paused"
                    } else {
                        "running"
                    }
                )
            }
            let mut monitors = vec![];
            for (i, m) in native::monitors().iter().enumerate() {
                let code = if running { runtime::query(1, i)? } else { 0 };
                let mut data = json!(m);
                if code != 0 {
                    let n = code % 16;
                    let name = cfg
                        .workspaces
                        .iter()
                        .find(|ws| ws.id == n)
                        .and_then(|ws| ws.name.as_deref());
                    let layout = ["master", "dwindle", "columns"][(code / 16) % 4];
                    let position = ["left", "center", "right"][(code / 64) % 4];
                    data["workspace"] = json!(n);
                    data["workspace_name"] = json!(name);
                    data["layout"] = json!(layout);
                    data["master_position"] = json!(position);
                    data["monocle"] = json!(code >= 256);
                    if !json {
                        println!(
                            "{}  workspace {} {}  {layout} ({position})",
                            m.name,
                            n,
                            name.unwrap_or("")
                        )
                    }
                }
                monitors.push(data);
            }
            if json {
                println!(
                    "{}",
                    json!({"running":running,"paused":paused,"monitors":monitors})
                )
            }
        }
        "bindings" => {
            let keys = config::load()?.keybindings;
            if json {
                println!("{}", serde_json::to_string(&keys)?)
            } else {
                for (key, action) in keys {
                    println!("{key:<24} {action}")
                }
            }
        }
        "action" if matches!(arg, Some("--help" | "-h" | "help")) => {
            println!("{ACTION_HELP}");
            for name in config::commands() {
                if config::workspace_action(&name).is_none() {
                    println!("  {}", name.replace('_', "-"));
                }
            }
        }
        "action" | "pause" | "resume" | "reload" | "stop" => {
            let action = if cmd == "action" {
                action_name(&args[1..])?
            } else {
                cmd.to_owned()
            };
            if action == "reload" {
                config::load()?;
            }
            runtime::send(&action)?;
        }
        _ => return Err(format!("unknown command '{cmd}', use 'widetile action <name> [argument]' for actions or 'widetile help'").into()),
    }
    Ok(())
}
