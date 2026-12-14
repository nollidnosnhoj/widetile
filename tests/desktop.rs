//! Run with cargo test --test desktop -- --ignored. Never switch the input desktop.
#![cfg(windows)]
use std::{
    env, fs,
    mem::size_of,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{StationsAndDesktops::*, Threading::*},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
struct Child(HANDLE);
impl Drop for Child {
    fn drop(&mut self) {
        unsafe {
            if WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT {
                TerminateProcess(self.0, 1);
            }
            CloseHandle(self.0);
        }
    }
}
fn launch(desktop: &str, appdata: &str, args: &str) -> Child {
    let mut env: Vec<_> = env::vars()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("APPDATA"))
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    env.push(format!("APPDATA={appdata}"));
    env.sort_by_key(|s| s.to_uppercase());
    let mut block: Vec<u16> = env.iter().flat_map(|s| wide(s)).collect();
    block.push(0);
    let mut name = wide(desktop);
    let mut cmd = wide(&format!("\"{}\" {args}", env!("CARGO_BIN_EXE_widetile")));
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        lpDesktop: name.as_mut_ptr(),
        ..Default::default()
    };
    let mut p = PROCESS_INFORMATION::default();
    unsafe {
        assert_ne!(
            CreateProcessW(
                null(),
                cmd.as_mut_ptr(),
                null(),
                null(),
                0,
                CREATE_UNICODE_ENVIRONMENT | DETACHED_PROCESS,
                block.as_ptr().cast(),
                null(),
                &startup,
                &mut p
            ),
            0,
            "{}",
            std::io::Error::last_os_error()
        );
        CloseHandle(p.hThread);
    }
    Child(p.hProcess)
}
fn pump(ms: u64) {
    let then = Instant::now();
    while then.elapsed() < Duration::from_millis(ms) {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}
fn wait_for(label: &str, mut check: impl FnMut() -> bool) {
    for _ in 0..100 {
        pump(40);
        if check() {
            return;
        }
    }
    panic!("timed out: {label}")
}
fn report_memory(manager: HANDLE) {
    use windows_sys::Win32::System::{Diagnostics::ToolHelp::*, ProcessStatus::*};
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        assert_ne!(snap, INVALID_HANDLE_VALUE);
        let pid = GetProcessId(manager);
        let mut p = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snap, &mut p);
        while more != 0 {
            if p.th32ProcessID == pid || p.th32ParentProcessID == pid {
                let h = OpenProcess(
                    PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
                    0,
                    p.th32ProcessID,
                );
                let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
                let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
                if K32GetProcessMemoryInfo(
                    h,
                    (&mut mem as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                    size,
                ) != 0
                {
                    let role = if p.th32ProcessID == pid {
                        "manager"
                    } else {
                        "helper"
                    };
                    eprintln!(
                        "{role} ({}): working set {} KiB, private commit {} KiB",
                        String::from_utf16_lossy(&p.szExeFile).trim_end_matches('\0'),
                        mem.WorkingSetSize / 1024,
                        mem.PrivateUsage / 1024
                    );
                }
                CloseHandle(h);
            }
            more = Process32NextW(snap, &mut p);
        }
        CloseHandle(snap);
    }
}
fn bounds(h: HWND) -> (i32, i32, i32, i32) {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(h, &mut r);
    }
    (r.left, r.top, r.right - r.left, r.bottom - r.top)
}

fn check_tray_menu(control: HWND) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_RETURN};
    const TRAY: u32 = WM_APP + 10;
    unsafe {
        let thread = GetWindowThreadProcessId(control, null_mut());
        let menu_open = || {
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            GetGUIThreadInfo(thread, &mut info) != 0
                && info.flags & GUI_INMENUMODE != 0
                && info.hwndMenuOwner == control
        };
        // The shell can deliver callbacks directly to the window procedure.
        assert_ne!(
            SendMessageTimeoutW(
                control,
                TRAY,
                1,
                WM_RBUTTONUP as isize,
                SMTO_ABORTIFHUNG,
                1500,
                null_mut()
            ),
            0
        );
        wait_for("tray menu after a sent right-click", menu_open);
        PostMessageW(control, WM_CANCELMODE, 0, 0);
        wait_for("dismiss tray menu", || !menu_open());
        assert_ne!(PostMessageW(control, TRAY, 1, WM_RBUTTONUP as isize), 0);
        wait_for("tray menu after a posted right-click", menu_open);
        // Select the second item without sending physical keyboard input.
        for key in [VK_DOWN, VK_DOWN, VK_RETURN] {
            assert_ne!(PostMessageW(control, WM_KEYDOWN, key as usize, 1), 0);
        }
        wait_for("dismiss tray menu", || !menu_open());
        let settings = || FindWindowW(null(), w!("WideTile Settings"));
        wait_for("settings launched from the tray", || !settings().is_null());
        assert_ne!(PostMessageW(settings(), WM_CLOSE, 0, 0), 0);
        wait_for("close tray settings", || settings().is_null());
    }
}
#[test]
#[ignore = "requires an interactive Windows session and no running WideTile or WinWideMan"]
fn windows_on_private_desktop() {
    let name = format!("WideTileTest{}", std::process::id());
    let temp = env::temp_dir().join(&name);
    fs::create_dir(&temp).unwrap();
    let dir = temp.join("WideTile");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("config.toml");
    let mut config: toml::Table = toml::from_str(include_str!("../config.toml")).unwrap();
    for (_, action) in config["keybindings"].as_table_mut().unwrap().iter_mut() {
        *action = toml::Value::String(String::new());
    }
    let config = toml::to_string(&config).unwrap();
    let config =
        format!("{config}\n[[rules]]\ntitle='^Prompt$'\naction='float'\nposition='center'\n");
    let mut ignored: toml::Table = toml::from_str(&config).unwrap();
    let exe = env::current_exe().unwrap();
    ignored["general"]["ignore_apps"] = toml::Value::Array(vec![toml::Value::String(
        exe.file_name().unwrap().to_string_lossy().into_owned(),
    )]);
    fs::write(&file, toml::to_string(&ignored).unwrap()).unwrap();
    let start = |args: &str| launch(&name, temp.to_str().unwrap(), args);
    let command = |args: &str| {
        let p = start(args);
        unsafe {
            let mut code = 1;
            wait_for(args, || WaitForSingleObject(p.0, 0) == WAIT_OBJECT_0);
            GetExitCodeProcess(p.0, &mut code);
            assert_eq!(code, 0, "{args}");
        }
    };
    unsafe {
        let old = GetThreadDesktop(GetCurrentThreadId());
        let desk = CreateDesktopW(wide(&name).as_ptr(), null(), null(), 0, GENERIC_ALL, null());
        assert!(!desk.is_null());
        assert_ne!(SetThreadDesktop(desk), 0);
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let editor = start("settings");
        let settings = || FindWindowW(null(), w!("WideTile Settings"));
        wait_for("settings window", || {
            !settings().is_null() && IsWindowVisible(settings()) != 0
        });
        assert_ne!(PostMessageW(settings(), WM_CLOSE, 0, 0), 0);
        wait_for("settings exit", || {
            WaitForSingleObject(editor.0, 0) == WAIT_OBJECT_0
        });
        let mut code = 1;
        GetExitCodeProcess(editor.0, &mut code);
        assert_eq!(code, 0);
        let class = w!("WWM.Test");
        let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null());
        assert_ne!(
            RegisterClassW(&WNDCLASSW {
                hInstance: module,
                lpszClassName: class,
                lpfnWndProc: Some(DefWindowProcW),
                ..Default::default()
            }),
            0
        );
        let create = |title: &str, style: u32| {
            CreateWindowExW(
                0,
                class,
                wide(title).as_ptr(),
                style | WS_VISIBLE,
                50,
                60,
                480,
                360,
                null_mut(),
                null_mut(),
                module,
                null(),
            )
        };
        let a = create("Loading", WS_OVERLAPPEDWINDOW);
        let b = create("Borderless", WS_POPUP);
        assert!(!a.is_null() && !b.is_null());
        let original = bounds(a);
        let borderless = bounds(b);
        let manager = start("run --paused");
        wait_for("control window on private desktop", || {
            !FindWindowW(w!("WinWideMan.Control"), null()).is_null()
        });
        check_tray_menu(FindWindowW(w!("WinWideMan.Control"), null()));
        assert_eq!(bounds(a), original);
        command("resume");
        command("action workspace-switch 2");
        pump(150);
        assert_eq!(bounds(a), original);
        assert_ne!(IsWindowVisible(a), 0);
        command("action workspace-switch 1");
        fs::write(&file, &config).unwrap();
        wait_for("tiling", || bounds(a).2 != original.2);
        assert_eq!(bounds(b), borderless);
        let tiled = bounds(a);
        pump(100);
        report_memory(manager.0);
        // A full-display window with ordinary resizable styles must stay put too.
        let screen = windows_sys::Win32::Graphics::Gdi::MonitorFromWindow(
            a,
            windows_sys::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
        );
        let mut info = windows_sys::Win32::Graphics::Gdi::MONITORINFO {
            cbSize: size_of::<windows_sys::Win32::Graphics::Gdi::MONITORINFO>() as u32,
            ..Default::default()
        };
        assert_ne!(
            windows_sys::Win32::Graphics::Gdi::GetMonitorInfoW(screen, &mut info),
            0
        );
        let full = create("Fullscreen", WS_OVERLAPPEDWINDOW);
        let r = info.rcMonitor;
        SetWindowPos(
            full,
            null_mut(),
            r.left - 16,
            r.top - 16,
            r.right - r.left + 32,
            r.bottom - r.top + 32,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
        let initial = bounds(full);
        pump(220);
        assert_eq!(bounds(full), initial);
        DestroyWindow(full);
        let secondary = create("Second", WS_OVERLAPPEDWINDOW);
        wait_for("new window enters left stack", || {
            bounds(secondary).2 != original.2
        });
        assert!(bounds(secondary).0 < bounds(a).0);
        command("action layout dwindle");
        wait_for("dwindle", || bounds(a).0 < tiled.0);
        DestroyWindow(secondary);
        command("action layout master");
        wait_for("promote after close", || bounds(a) == tiled);
        command("action layout columns");
        wait_for("column", || bounds(a).2 > tiled.2);
        command("action layout master");
        wait_for("master", || bounds(a) == tiled);
        fs::write(&file, "not valid toml =").unwrap();
        pump(400);
        assert_eq!(bounds(a), tiled);
        let reloaded = config.replace("50%", "60%").replace(
            "[keybindings]",
            "[keybindings]\n\"Ctrl+Shift+Alt+F23\" = \"layout_columns\"\n\"Ctrl+Shift+Alt+F24\" = \"layout_columns\"",
        );
        fs::write(&file, reloaded).unwrap();
        wait_for("live reload", || bounds(a).2 > tiled.2);
        let resized = bounds(a);
        let control = FindWindowW(w!("WinWideMan.Control"), null());
        // Exercise both registered IDs without sending physical keyboard input.
        for id in 0..2 {
            assert_ne!(PostMessageW(control, WM_HOTKEY, id, 0), 0);
            wait_for("reloaded shortcut", || bounds(a).2 > resized.2);
            command("action layout master");
            wait_for("CLI action after shortcut", || bounds(a) == resized);
        }
        assert_ne!(SetWindowTextW(a, w!("Prompt")), 0);
        wait_for("late title rule", || {
            bounds(a).2 == original.2 && bounds(a).0 != original.0
        });
        SetWindowTextW(a, w!("Changed"));
        pump(200);
        assert_eq!(bounds(a).2, original.2);
        command("action workspace-switch 2");
        wait_for("workspace hide", || IsWindowVisible(a) == 0);
        command("action workspace-switch 1");
        wait_for("workspace restore", || IsWindowVisible(a) != 0);
        command("action workspace-switch 2");
        wait_for("hide again", || IsWindowVisible(a) == 0);
        command("stop");
        wait_for("exit", || {
            WaitForSingleObject(manager.0, 0) == WAIT_OBJECT_0
        });
        wait_for("exit recovery", || IsWindowVisible(a) != 0);
        assert_eq!(bounds(b), borderless);
        assert_eq!(bounds(a), original);
        // The manager should restore workspace 2, then the guard must recover a
        // hidden client even when the manager cannot run its shutdown path.
        let restarted = start("run");
        wait_for("session restart", || IsWindowVisible(a) == 0);
        pump(180);
        assert_ne!(TerminateProcess(restarted.0, 99), 0);
        wait_for("watchdog recovery", || IsWindowVisible(a) != 0);
        DestroyWindow(a);
        DestroyWindow(b);
        SetThreadDesktop(old);
        CloseDesktop(desk);
    }
    fs::remove_dir_all(temp).unwrap();
}
