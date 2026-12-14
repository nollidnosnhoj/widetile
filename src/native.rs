use crate::{
    Result,
    layout::{Id, Rect},
};
use serde::Serialize;
use std::{
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Diagnostics::ToolHelp::*, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn string(buf: &[u16]) -> String {
    String::from_utf16_lossy(buf.split(|v| *v == 0).next().unwrap_or_default())
}
pub fn dpi() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}
fn rect(r: RECT) -> Rect {
    Rect {
        x: r.left,
        y: r.top,
        w: r.right - r.left,
        h: r.bottom - r.top,
    }
}
#[derive(Debug, Serialize, Clone)]
pub struct Monitor {
    pub name: String,
    pub work: Rect,
    pub bounds: Rect,
}
fn monitor(handle: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(handle, &mut info.monitorInfo) } == 0 {
        return None;
    }
    Some(Monitor {
        name: string(&info.szDevice),
        work: rect(info.monitorInfo.rcWork),
        bounds: rect(info.monitorInfo.rcMonitor),
    })
}
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn add(h: HMONITOR, _: HDC, _: *mut RECT, p: isize) -> i32 {
        if let Some(m) = monitor(h) {
            unsafe {
                (*(p as *mut Vec<Monitor>)).push(m);
            }
        }
        1
    }
    let mut v = Vec::new();
    unsafe {
        EnumDisplayMonitors(null_mut(), null(), Some(add), &mut v as *mut _ as isize);
    }
    v
}
pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p);
    }
    (p.x, p.y)
}
pub fn at_cursor() -> Id {
    unsafe {
        let (x, y) = cursor();
        GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) as Id
    }
}
pub fn foreground() -> Id {
    unsafe { GetForegroundWindow() as Id }
}
pub fn focus(id: Id, warp: bool) {
    unsafe {
        if SetForegroundWindow(id as HWND) != 0
            && warp
            && let Some(r) = frame(id)
        {
            let (x, y) = r.center();
            SetCursorPos(x, y);
        }
    }
}
pub fn pressed(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}
#[derive(Serialize)]
pub struct Process {
    pub pid: u32,
    pub process: String,
}
pub fn processes() -> Result<Vec<Process>> {
    let mut result = vec![];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error().into());
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut entry);
        while ok != 0 {
            result.push(Process {
                pid: entry.th32ProcessID,
                process: string(&entry.szExeFile),
            });
            ok = Process32NextW(snap, &mut entry)
        }
        CloseHandle(snap);
    }
    result.sort_by_key(|p| p.process.to_ascii_lowercase());
    Ok(result)
}
fn executable(pid: u32) -> String {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 2048];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(handle);
        if ok == 0 {
            return String::new();
        }
        string(&buf[..n as usize])
            .rsplit('\\')
            .next()
            .unwrap_or_default()
            .to_owned()
    }
}
fn dwm<T: Default>(id: Id, attr: i32) -> Option<T> {
    let mut v = T::default();
    (unsafe {
        DwmGetWindowAttribute(
            id as HWND,
            attr as u32,
            (&mut v as *mut T).cast(),
            size_of::<T>() as u32,
        )
    } >= 0)
        .then_some(v)
}
fn outer(id: Id) -> Option<Rect> {
    let mut r = RECT::default();
    (unsafe { GetWindowRect(id as HWND, &mut r) } != 0).then(|| rect(r))
}
pub fn frame(id: Id) -> Option<Rect> {
    dwm::<RECT>(id, DWMWA_EXTENDED_FRAME_BOUNDS)
        .map(rect)
        .filter(|r| r.w > 0 && r.h > 0)
        .or_else(|| outer(id))
}
pub fn place(id: Id, target: Rect) {
    let (Some(raw), Some(r)) = (outer(id), frame(id)) else {
        return;
    };
    if r == target {
        return;
    }
    let mut flags = SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    if r.w == target.w && r.h == target.h {
        flags |= SWP_NOSIZE
    }
    unsafe {
        SetWindowPos(
            id as HWND,
            null_mut(),
            target.x + raw.x - r.x,
            target.y + raw.y - r.y,
            (target.w + raw.w - r.w).max(1),
            (target.h + raw.h - r.h).max(1),
            flags,
        );
    }
}
pub fn pid(id: Id) -> u32 {
    let mut p = 0;
    unsafe {
        GetWindowThreadProcessId(id as HWND, &mut p);
    }
    p
}
pub fn enumerate() -> Vec<Id> {
    unsafe extern "system" fn add(h: HWND, p: isize) -> i32 {
        unsafe {
            (*(p as *mut Vec<Id>)).push(h as Id);
        }
        1
    }
    let mut v = Vec::new();
    unsafe {
        EnumWindows(Some(add), &mut v as *mut _ as isize);
    }
    v
}

// A property belongs to the HWND lifetime. It disappears if the handle gets recycled.
// Keep the existing name so recovery can also find windows hidden by WinWideMan.
const HIDDEN: *const u16 = w!("WinWideMan.Hidden.1");
pub fn hidden(id: Id) -> bool {
    unsafe { !GetPropW(id as HWND, HIDDEN).is_null() }
}
pub fn hide(id: Id) -> bool {
    unsafe {
        let h = id as HWND;
        if hidden(id) {
            return true;
        }
        if SetPropW(h, HIDDEN, 1usize as HANDLE) == 0 {
            return false;
        }
        if ShowWindowAsync(h, SW_HIDE) == 0 {
            RemovePropW(h, HIDDEN);
            return false;
        }
        true
    }
}
pub fn show(id: Id) {
    unsafe {
        let h = id as HWND;
        if hidden(id) && ShowWindowAsync(h, SW_SHOWNA) == 0 {
            return;
        }
        RemovePropW(h, HIDDEN);
    }
}
pub fn recover() {
    for id in enumerate() {
        if hidden(id) {
            show(id)
        }
    }
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Normal,
    Borderless,
    Dialog,
    Fullscreen,
    Maximized,
    Minimized,
    Cloaked,
    System,
}
#[derive(Debug, Serialize, Clone)]
pub struct Window {
    pub hwnd: Id,
    pub pid: u32,
    pub process: String,
    pub title: String,
    pub class: String,
    pub monitor: String,
    pub rect: Rect,
    pub kind: Kind,
    pub hidden: bool,
}
pub fn inspect(id: Id) -> Option<Window> {
    unsafe {
        let h = id as HWND;
        let ours = hidden(id);
        if IsWindowVisible(h) == 0 && !ours {
            return None;
        }
        let pid = pid(id);
        if pid == 0 || pid == std::process::id() || h == GetShellWindow() || h == GetDesktopWindow()
        {
            return None;
        }
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if style & WS_CHILD != 0 || ex & WS_EX_NOACTIVATE != 0 {
            return None;
        }
        let mut class = [0; 256];
        GetClassNameW(h, class.as_mut_ptr(), 256);
        let class = string(&class);
        if matches!(
            class.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "#32768"
                | "tooltips_class32"
                | "SysShadow"
                | "TaskSwitcherWnd"
                | "MultitaskingViewFrame"
                | "Windows.UI.Core.CoreWindow"
                | "WinWideMan.Control"
        ) {
            return None;
        }
        let mut title = vec![0; (GetWindowTextLengthW(h) + 1).clamp(1, 4096) as usize];
        GetWindowTextW(h, title.as_mut_ptr(), title.len() as i32);
        let title = string(&title);
        let rect = frame(id)?;
        if rect.w <= 0 || rect.h <= 0 {
            return None;
        }
        let screen = monitor(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST))?;
        let b = screen.bounds;
        let process = executable(pid);
        // A game's outer bounds can span the display while DWM reports a
        // slightly smaller frame after excluding invisible resize borders.
        let covers =
            |r: Rect| r.x <= b.x && r.y <= b.y && r.x + r.w >= b.x + b.w && r.y + r.h >= b.y + b.h;
        let cover = covers(rect) || outer(id).is_some_and(covers);
        let kind = if process.is_empty()
            || matches!(
                process.to_ascii_lowercase().as_str(),
                "shellexperiencehost.exe"
                    | "startmenuexperiencehost.exe"
                    | "searchhost.exe"
                    | "textinputhost.exe"
                    | "lockapp.exe"
                    | "sihost.exe"
                    | "widgets.exe"
                    | "systemsettingsbroker.exe"
            ) {
            Kind::System
        } else if IsIconic(h) != 0 {
            Kind::Minimized
        } else if dwm::<u32>(id, DWMWA_CLOAKED).unwrap_or_default() != 0 {
            Kind::Cloaked
        } else if IsZoomed(h) != 0 {
            Kind::Maximized
        } else if cover {
            Kind::Fullscreen
        } else if ex & WS_EX_TOOLWINDOW != 0
            || class == "#32770"
            || !GetWindow(h, GW_OWNER).is_null()
        {
            Kind::Dialog
        } else if style & WS_CAPTION != WS_CAPTION {
            Kind::Borderless
        } else if style & WS_THICKFRAME == 0 {
            Kind::Dialog
        } else {
            Kind::Normal
        };
        Some(Window {
            hwnd: id,
            pid,
            process,
            title,
            class,
            monitor: screen.name,
            rect,
            kind,
            hidden: ours,
        })
    }
}
pub fn windows() -> Vec<Window> {
    enumerate().into_iter().filter_map(inspect).collect()
}
