use crate::{
    Result,
    config::{self, Config},
    manager::Manager,
    native::{self, Kind, wide},
};
use std::{
    mem::size_of,
    os::windows::process::CommandExt,
    process::Command,
    ptr::{null, null_mut},
    sync::atomic::{AtomicU32, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Storage::FileSystem::*,
        System::{LibraryLoader::GetModuleHandleW, Registry::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub const TRAY: u32 = WM_APP + 10;
pub const FILE_CHANGE: u32 = WM_APP + 11;
pub fn tray(hwnd: HWND, add: bool) {
    unsafe {
        let mut icon = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: TRAY,
            hIcon: LoadIconW(null_mut(), IDI_APPLICATION),
            ..Default::default()
        };
        let tip = wide("WideTile");
        icon.szTip[..tip.len()].copy_from_slice(&tip);
        Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &icon);
    }
}
pub fn menu(hwnd: HWND, paused: bool) -> Option<&'static str> {
    unsafe {
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return None;
        }
        for (i, name) in [
            if paused { "Resume" } else { "Pause" },
            "Settings...",
            "Reload configuration",
            "Exit",
        ]
        .iter()
        .enumerate()
        {
            AppendMenuW(popup, MF_STRING, i + 1, wide(name).as_ptr());
        }
        let (x, y) = native::cursor();
        SetForegroundWindow(hwnd);
        let n = TrackPopupMenu(
            popup,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            x,
            y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(popup);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        match n {
            1 => Some("toggle_pause"),
            2 => Some("settings"),
            3 => Some("reload"),
            4 => Some("stop"),
            _ => None,
        }
    }
}
pub fn startup(enabled: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    startup_entry(w!("WideTile"), &exe, enabled)?;
    // Only retire an older registration from this same installation directory.
    startup_entry(
        w!("WinWideMan"),
        &exe.with_file_name("winwideman.exe"),
        false,
    )
}
fn startup_entry(name: *const u16, exe: &std::path::Path, enabled: bool) -> Result<()> {
    let path = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let cmd = wide(&format!("\"{}\" start", exe.display()));
    if !enabled {
        let mut current = vec![0u16; cmd.len()];
        let mut size = (cmd.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                path,
                name,
                RRF_RT_REG_SZ,
                null_mut(),
                current.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != 0 || current != cmd {
            return Ok(());
        }
    }
    let err = unsafe {
        if enabled {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                path,
                name,
                REG_SZ,
                cmd.as_ptr().cast(),
                (cmd.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, path, name)
        }
    };
    if err != 0 && err != ERROR_FILE_NOT_FOUND {
        return Err(std::io::Error::from_raw_os_error(err as i32).into());
    }
    Ok(())
}
pub fn watch(hwnd: usize) -> Result<()> {
    let dir = wide(&config::directory()?.to_string_lossy());
    std::thread::spawn(move || unsafe {
        let handle = FindFirstChangeNotificationW(
            dir.as_ptr(),
            0,
            FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME,
        );
        if handle == INVALID_HANDLE_VALUE {
            return;
        }
        while WaitForSingleObject(handle, INFINITE) == WAIT_OBJECT_0 {
            if FindNextChangeNotification(handle) == 0
                || PostMessageW(hwnd as HWND, FILE_CHANGE, 0, 0) == 0
            {
                break;
            }
        }
        FindCloseChangeNotification(handle);
    });
    Ok(())
}
pub fn spawn(args: &[&str]) -> Result<std::process::Child> {
    Ok(Command::new(std::env::current_exe()?)
        .args(args)
        .creation_flags(DETACHED_PROCESS)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?)
}
pub fn guard(pid: u32) {
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !process.is_null() {
            WaitForSingleObject(process, INFINITE);
            CloseHandle(process);
        }
        if super::runtime::find().is_null() {
            native::recover()
        }
    }
}

// One hollow, non-activating window avoids changing clients' own DWM decorations.
static COLOR: AtomicU32 = AtomicU32::new(0);
unsafe extern "system" fn paint(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        if msg == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let brush = CreateSolidBrush(COLOR.load(Ordering::Relaxed));
            FillRect(dc, &ps.rcPaint, brush);
            DeleteObject(brush);
            EndPaint(h, &ps);
            return 0;
        }
        DefWindowProcW(h, msg, w, l)
    }
}
pub struct Border {
    h: HWND,
    last: Option<(crate::layout::Rect, i32, u32)>,
}
impl Border {
    pub fn new() -> Self {
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = w!("WideTile.Border");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(paint),
                hInstance: instance,
                lpszClassName: class,
                ..Default::default()
            });
            let h = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                class,
                null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
            Self { h, last: None }
        }
    }
    pub fn refresh(&mut self, m: &Manager) {
        if self.h.is_null() {
            return;
        }
        let id = native::foreground();
        let Config { appearance: a, .. } = &m.cfg;
        let t = a.border_width;
        let target = m.info(id).and_then(|(_, float, _, _)| {
            let w = m.windows.get(&id)?;
            if m.paused || m.drag.is_some() || w.kind != Kind::Normal || w.hidden || t == 0 {
                return None;
            }
            let color = config::color(if float {
                &a.floating_color
            } else {
                &a.focused_color
            })
            .ok()?;
            Some((native::frame(id)?, t, color))
        });
        if target == self.last {
            return;
        }
        self.last = target;
        unsafe {
            let Some((r, t, color)) = target else {
                ShowWindow(self.h, SW_HIDE);
                return;
            };
            COLOR.store(color, Ordering::Relaxed);
            let region = CreateRectRgn(0, 0, r.w, r.h);
            let hole = CreateRectRgn(t, t, r.w - t, r.h - t);
            CombineRgn(region, region, hole, RGN_DIFF);
            DeleteObject(hole);
            if SetWindowRgn(self.h, region, 1) == 0 {
                DeleteObject(region);
            }
            SetWindowPos(
                self.h,
                HWND_TOPMOST,
                r.x,
                r.y,
                r.w,
                r.h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(self.h, null(), 1);
        }
    }
}
