use crate::{
    Result, config, desktop,
    manager::Manager,
    native::{self, Kind},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    ptr::{null, null_mut},
    sync::atomic::{AtomicUsize, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CLASS: *const u16 = w!("WideTile.Control");
const ACTION: u32 = WM_APP + 1;
const QUERY: u32 = WM_APP + 2;
const EVENT: u32 = WM_APP + 3;
const RUN: u32 = WM_APP + 4;
const SHOW_TRAY_MENU: u32 = WM_APP + 5;
const REFRESH: usize = 1;
const RELOAD: usize = 2;
const HOVER: usize = 3;
static CONTROL: AtomicUsize = AtomicUsize::new(0);
// Only integer commands cross process boundaries. Answer synchronous requests
// from a snapshot so reentrant messages cannot borrow the manager mid-update.
#[derive(Default)]
struct Snapshot {
    paused: bool,
    screens: Vec<usize>,
    windows: HashMap<usize, usize>,
}
thread_local! {static SNAPSHOT:RefCell<Snapshot>=RefCell::default();}
fn publish(m: &Manager) {
    let mut s = Snapshot {
        paused: m.paused,
        screens: (0..m.screens.len()).map(|i| m.status(i)).collect(),
        ..Default::default()
    };
    for &id in m.windows.keys() {
        if let Some((n, f, r, manual)) = m.info(id) {
            s.windows.insert(
                id,
                n + 16 * usize::from(f)
                    + 32 * usize::from(manual.is_some())
                    + 64 * r.map_or(0, |i| i + 1),
            );
        }
    }
    SNAPSHOT.set(s);
}
pub fn find() -> HWND {
    unsafe { FindWindowW(CLASS, null()) }
}
fn request(msg: u32, w: usize, l: usize) -> Result<usize> {
    let h = find();
    if h.is_null() {
        return Err("WideTile is not running".into());
    }
    let mut result = 0;
    if unsafe {
        SendMessageTimeoutW(
            h,
            msg,
            w,
            l as isize,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            1500,
            &mut result,
        )
    } == 0
    {
        return Err("manager did not respond".into());
    }
    Ok(result)
}
pub fn query(which: usize, id: usize) -> Result<usize> {
    request(QUERY, which, id)
}
pub fn send(action: &str) -> Result<()> {
    let id = config::commands()
        .iter()
        .position(|a| a == action)
        .ok_or_else(|| {
            format!(
                "unknown action '{}', see 'widetile action --help'",
                action.replace('_', "-")
            )
        })?;
    if request(ACTION, id, 0)? == 0 {
        return Err("command was not accepted".into());
    }
    Ok(())
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe {
        match msg {
            // Explorer can send the callback directly, bypassing GetMessageW.
            // Return to Explorer before entering the popup's modal message loop.
            desktop::TRAY => {
                if matches!(
                    lp as u32 & 0xffff,
                    WM_RBUTTONUP | WM_LBUTTONUP | WM_CONTEXTMENU
                ) {
                    PostMessageW(h, SHOW_TRAY_MENU, 0, 0);
                }
                0
            }
            ACTION => PostMessageW(h, RUN, wp, 0) as isize,
            QUERY => SNAPSHOT.with_borrow(|s| match wp {
                0 => 1 + usize::from(s.paused),
                1 => s.screens.get(lp as usize).copied().unwrap_or(0),
                2 => s.windows.get(&(lp as usize)).copied().unwrap_or(0),
                _ => 0,
            }) as isize,
            WM_CLOSE | WM_ENDSESSION => {
                PostQuitMessage(0);
                0
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                SetTimer(h, REFRESH, 100, None);
                0
            }
            _ => DefWindowProcW(h, msg, wp, lp),
        }
    }
}
unsafe extern "system" fn event(
    _: HWINEVENTHOOK,
    kind: u32,
    h: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if h.is_null() || child != 0 || object != 0 {
        return;
    }
    if kind == EVENT_OBJECT_LOCATIONCHANGE && h as usize != native::foreground() {
        return;
    }
    let control = CONTROL.load(Ordering::Relaxed) as HWND;
    unsafe {
        PostMessageW(control, EVENT, kind as usize, h as isize);
    }
}
fn hook() -> Result<Vec<HWINEVENTHOOK>> {
    let mut hooks = vec![];
    for (start, end) in [
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ] {
        let h = unsafe {
            SetWinEventHook(
                start,
                end,
                null_mut(),
                Some(event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if h.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        hooks.push(h)
    }
    Ok(hooks)
}
// Hotkey IDs identify registered shortcuts. CLI command IDs identify actions.
fn register(h: HWND, m: &Manager, hotkeys: &mut Vec<String>) {
    let cfg = &m.cfg;
    let mut failed = vec![];
    unsafe {
        for i in 0..hotkeys.len() {
            UnregisterHotKey(h, i as i32);
        }
        hotkeys.clear();
        for (key, action) in &cfg.keybindings {
            if action.is_empty()
                || (m.paused
                    && !matches!(
                        action.as_str(),
                        "stop" | "toggle_pause" | "reload" | "resume"
                    ))
            {
                continue;
            }
            if config::workspace_action(action).is_some_and(|(_, i)| i > cfg.general.workspaces) {
                continue;
            }
            if let Ok((mods, vk)) = config::shortcut(key)
                && RegisterHotKey(h, hotkeys.len() as i32, mods | MOD_NOREPEAT, vk) != 0
            {
                hotkeys.push(action.clone());
            } else {
                failed.push(format!("{key} ({action})"))
            }
        }
        KillTimer(h, HOVER);
        if !m.paused && cfg.general.focus_follows_mouse {
            SetTimer(h, HOVER, 80, None);
        }
    }
    if !failed.is_empty() {
        log(&format!("Unavailable shortcuts: {}", failed.join(", ")))
    }
}
fn log(message: &str) {
    eprintln!("{message}");
    if let Ok(dir) = config::directory() {
        let _ = fs::write(dir.join("last-error.txt"), message);
    }
}
fn singleton() -> Result<HANDLE> {
    unsafe {
        // Share the lock with earlier builds so both cannot manage the desktop.
        let mutex = CreateMutexW(null(), 0, w!("Local\\WinWideMan.1"));
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return Err("WideTile already running or unable to acquire mutex".into());
        }
        Ok(mutex)
    }
}
pub fn recover() -> Result<()> {
    let _mutex = singleton()?;
    native::recover();
    Ok(())
}
pub fn run(paused: bool) -> Result<()> {
    let mutex = singleton()?;
    let dir = config::directory()?;
    fs::create_dir_all(&dir)?;
    let file = dir.join("config.toml");
    if !file.try_exists()? {
        fs::write(&file, config::DEFAULT)?
    }
    let mut source = fs::read_to_string(&file)?;
    let mut m = Manager::new(config::parse(&source)?);
    m.paused |= paused;
    let actions = config::commands();
    let h = unsafe {
        let instance = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        });
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            CLASS,
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if h.is_null() {
        return Err(std::io::Error::last_os_error().into());
    }
    CONTROL.store(h as usize, Ordering::Relaxed);
    let hooks = hook()?;
    desktop::watch(h as usize)?;
    native::recover();
    let _guard = desktop::spawn(&["__guard", &std::process::id().to_string()])?;
    if let Err(e) = desktop::startup(m.cfg.general.start_with_windows) {
        log(&e.to_string())
    }
    let mut border = desktop::Border::new();
    let taskbar = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    desktop::tray(h, true);
    let mut hotkeys = Vec::new();
    register(h, &m, &mut hotkeys);
    m.load_session();
    m.refresh();
    border.refresh(&m);
    publish(&m);
    let mut mouse = native::cursor();
    let mut scheduled = false;
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        let mut action = None;
        let mut refresh = false;
        let wp = msg.wParam;
        let lp = msg.lParam;
        match msg.message {
            WM_HOTKEY => action = hotkeys.get(wp).map(String::as_str),
            RUN => action = actions.get(wp).map(String::as_str),
            SHOW_TRAY_MENU => action = desktop::menu(h, m.paused),
            desktop::FILE_CHANGE => unsafe {
                SetTimer(h, RELOAD, 180, None);
            },
            WM_TIMER if wp == RELOAD => {
                unsafe {
                    KillTimer(h, RELOAD);
                }
                if fs::read_to_string(&file).is_ok_and(|s| s != source) {
                    action = Some("reload")
                }
            }
            WM_TIMER if wp == REFRESH => {
                unsafe {
                    KillTimer(h, REFRESH);
                }
                scheduled = false;
                refresh = true
            }
            WM_TIMER if wp == HOVER => {
                let pos = native::cursor();
                if mouse != pos && m.drag.is_none() && !native::pressed(VK_LBUTTON) {
                    let id = native::at_cursor();
                    if id != native::foreground()
                        && m.info(id).is_some()
                        && m.windows.get(&id).is_some_and(|w| w.kind == Kind::Normal)
                    {
                        native::focus(id, false)
                    }
                }
                mouse = pos;
            }
            EVENT if !m.paused => {
                let id = lp as usize;
                match wp as u32 {
                    EVENT_SYSTEM_MOVESIZESTART if m.info(id).is_some() => {
                        if let Some(r) = native::frame(id) {
                            m.drag = Some((id, r, native::pressed(VK_SHIFT)));
                            border.refresh(&m)
                        }
                    }
                    EVENT_SYSTEM_MOVESIZEEND if m.drag.is_some_and(|(i, _, _)| i == id) => {
                        m.finish_drag(
                            native::inspect(id),
                            native::cursor(),
                            native::pressed(VK_SHIFT),
                        );
                        refresh = true
                    }
                    EVENT_OBJECT_DESTROY if m.drag.is_some_and(|(i, _, _)| i == id) => {
                        m.drag = None;
                        refresh = true
                    }
                    _ => {
                        if !scheduled && m.drag.is_none() {
                            unsafe {
                                SetTimer(h, REFRESH, 45, None);
                            }
                            scheduled = true;
                        }
                    }
                }
            }
            n if n == taskbar => desktop::tray(h, true),
            _ => unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
        if let Some(cmd) = action {
            match cmd {
                "stop" => break,
                "settings" => {
                    if let Err(e) = desktop::spawn(&["settings"]) {
                        log(&format!("Cannot open settings: {e}"));
                    }
                    continue;
                }
                "reload" => {
                    let loaded = fs::read_to_string(&file)
                        .map_err(|e| e.to_string())
                        .and_then(|s| {
                            config::parse(&s)
                                .map(|cfg| (s, cfg))
                                .map_err(|e| e.to_string())
                        });
                    match loaded {
                        Ok((s, cfg)) => {
                            if cfg.general.start_with_windows != m.cfg.general.start_with_windows
                                && let Err(e) = desktop::startup(cfg.general.start_with_windows)
                            {
                                log(&e.to_string())
                            }
                            source = s;
                            m.reload(cfg);
                            register(h, &m, &mut hotkeys);
                        }
                        Err(e) => log(&format!("Configuration unchanged: {e}")),
                    }
                }
                _ => {
                    let paused = m.paused;
                    m.command(cmd, native::foreground(), native::cursor());
                    if paused != m.paused {
                        register(h, &m, &mut hotkeys)
                    }
                }
            }
            refresh = true;
        }
        if refresh {
            m.refresh();
            border.refresh(&m);
            publish(&m)
        }
    }
    unsafe {
        for hook in hooks {
            UnhookWinEvent(hook);
        }
    }
    m.restore();
    desktop::tray(h, false);
    unsafe {
        DestroyWindow(h);
        CloseHandle(mutex);
    }
    Ok(())
}
