// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod launcher;

use std::{
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        Mutex,
    },
    thread,
    time::Duration,
};
use tauri::{window::Color, Emitter, Manager};

#[cfg(target_os = "windows")]
use windows::Win32::{
    Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Dwm::{
        DwmExtendFrameIntoClientArea, DwmGetWindowAttribute, DwmSetWindowAttribute,
        DWMNCRP_DISABLED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_NCRENDERING_POLICY,
    },
    Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    },
    System::StationsAndDesktops::{
        OpenDesktopW, OpenWindowStationW, SetProcessWindowStation, SetThreadDesktop,
        DESKTOP_CONTROL_FLAGS,
    },
    UI::{
        Controls::MARGINS,
        Input::KeyboardAndMouse::{GetAsyncKeyState, SetFocus, VK_LBUTTON},
        Shell::{
            SHAppBarMessage, SHQueryUserNotificationState, APPBARDATA, ABE_BOTTOM, ABE_LEFT,
            ABE_RIGHT, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS,
            QUNS_RUNNING_D3D_FULL_SCREEN,
        },
        WindowsAndMessaging::{
            CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows,
            GetAncestor, GetClassNameW, GetDesktopWindow, GetForegroundWindow,
            GetShellWindow, GetSystemMetrics, GetWindowLongW, GetWindowRect, GetWindowTextW,
            GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, PostMessageW, SendNotifyMessageW, SetForegroundWindow,
            SetWindowLongW, SetWindowPos, ShowWindow, SystemParametersInfoW, GA_ROOT, GWLP_WNDPROC,
            GWL_EXSTYLE, GWL_STYLE, HMENU, HWND_BOTTOM, HWND_BROADCAST, HWND_NOTOPMOST,
            HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SPIF_UPDATEINIFILE, SPI_GETWORKAREA,
            SPI_SETWORKAREA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            SW_MAXIMIZE, SW_RESTORE, WM_CLOSE, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCPAINT,
            WM_SETTINGCHANGE, WNDPROC, WS_BORDER, WS_CAPTION, WS_CHILD, WS_DLGFRAME,
            WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            WS_SYSMENU, WS_THICKFRAME,
        },
    },
};

#[cfg(target_os = "windows")]
static PREV_WND_PROC: AtomicIsize = AtomicIsize::new(0);
#[cfg(target_os = "windows")]
static OUR_HWND: AtomicIsize = AtomicIsize::new(0);
#[cfg(target_os = "windows")]
static PREV_FG_HWND: AtomicIsize = AtomicIsize::new(0);
static LAUNCHER_OPEN: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "windows")]
unsafe fn set_window_long_ptr(
    hwnd: HWND,
    index: windows::Win32::UI::WindowsAndMessaging::WINDOW_LONG_PTR_INDEX,
    new_long: isize,
) -> isize {
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    {
        windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(hwnd, index, new_long)
    }
    #[cfg(target_arch = "x86")]
    {
        SetWindowLongW(hwnd, index, new_long as i32) as isize
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn custom_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCPAINT => LRESULT(0),
        WM_NCACTIVATE => LRESULT(1),
        WM_ERASEBKGND => LRESULT(1),

        WM_MOUSEACTIVATE => {
            if LAUNCHER_OPEN.load(Ordering::Relaxed) {
                LRESULT(1) 
            } else {
                LRESULT(3)
            }
        }
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                LRESULT(0)
            } else {
                let prev = PREV_WND_PROC.load(Ordering::Relaxed);
                if prev != 0 {
                    let prev_fn: WNDPROC = std::mem::transmute(prev);
                    CallWindowProcW(prev_fn, hwnd, msg, wparam, lparam)
                } else {
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                }
            }
        }

        _ => {
            let prev = PREV_WND_PROC.load(Ordering::Relaxed);
            if prev != 0 {
                let prev_fn: WNDPROC = std::mem::transmute(prev);
                CallWindowProcW(prev_fn, hwnd, msg, wparam, lparam)
            } else {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
    }
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct InteractiveRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct WorkAreaRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

static INTERACTIVE_REGIONS: Mutex<Vec<InteractiveRect>> = Mutex::new(Vec::new());
static ORIGINAL_WORK_AREA: Mutex<Option<RECT>> = Mutex::new(None);
static CURRENT_WORK_AREA: Mutex<Option<RECT>> = Mutex::new(None);
static REGISTERED_APPBARS: Mutex<Vec<HWND>> = Mutex::new(Vec::new());

#[tauri::command]
fn update_interactive_regions(regions: Vec<InteractiveRect>) {
    if let Ok(mut lock) = INTERACTIVE_REGIONS.lock() {
        *lock = regions;
    }
}

#[tauri::command]
fn set_click_through(window: tauri::WebviewWindow, ignore: bool) {
    let _ = window.set_ignore_cursor_events(ignore);
}

#[tauri::command]
fn set_launcher_open(window: tauri::WebviewWindow, open: bool, restore_focus: Option<bool>) {
    LAUNCHER_OPEN.store(open, Ordering::Relaxed);

    #[cfg(target_os = "windows")]
    if let Ok(raw_hwnd) = window.hwnd() {
        let hwnd = HWND(raw_hwnd.0 as isize);
        unsafe {
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            if open {
                let fg = GetForegroundWindow();
                if fg.0 != 0 && fg != hwnd {
                    PREV_FG_HWND.store(fg.0, Ordering::Relaxed);
                }

                // Allow window activation temporarily so the Spotlight search input accepts keyboard focus
                let new_ex_style = ex_style & !(WS_EX_NOACTIVATE.0 as i32);
                SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex_style);
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED,
                );
                let _ = window.set_ignore_cursor_events(false);
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(hwnd);
                let _ = window.set_focus();
            } else {
                // Restore non-activating background tool behavior
                let new_ex_style = ex_style | (WS_EX_NOACTIVATE.0 as i32);
                SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex_style);
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                let _ = window.set_ignore_cursor_events(true);

                if restore_focus.unwrap_or(false) {
                    let prev = HWND(PREV_FG_HWND.swap(0, Ordering::Relaxed));
                    if prev.0 != 0 && prev != hwnd && IsWindowVisible(prev).as_bool() {
                        let _ = SetForegroundWindow(prev);
                    }
                } else {
                    PREV_FG_HWND.store(0, Ordering::Relaxed);
                }
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = restore_focus;
        let _ = window.set_ignore_cursor_events(!open);
        if open {
            let _ = window.set_focus();
        }
    }
}

#[cfg(target_os = "windows")]
fn attach_to_default_desktop() {
    unsafe {
        if let Ok(hw) = OpenWindowStationW(windows::core::w!("WinSta0"), false, 0x02000000) {
            let _ = SetProcessWindowStation(hw);
        }
        if let Ok(hd) = OpenDesktopW(windows::core::w!("Default"), DESKTOP_CONTROL_FLAGS(0), false, 0x02000000) {
            let _ = SetThreadDesktop(hd);
        }
    }
}

#[cfg(target_os = "windows")]
unsafe fn clear_appbars() {
    attach_to_default_desktop();
    if let Ok(mut lock) = REGISTERED_APPBARS.lock() {
        for hwnd in lock.drain(..) {
            let mut abd = APPBARDATA {
                cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                hWnd: hwnd,
                ..Default::default()
            };
            let _ = SHAppBarMessage(ABM_REMOVE, &mut abd);
            let _ = DestroyWindow(hwnd);
            let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

#[cfg(target_os = "windows")]
unsafe fn register_edge_appbar(edge: u32, thickness: i32, screen_w: i32, screen_h: i32) -> Option<HWND> {
    if thickness <= 0 {
        return None;
    }

    attach_to_default_desktop();

    let (x, y, w, h) = match edge {
        ABE_LEFT => (0, 0, thickness, screen_h),
        ABE_TOP => (0, 0, screen_w, thickness),
        ABE_RIGHT => (screen_w - thickness, 0, thickness, screen_h),
        ABE_BOTTOM => (0, screen_h - thickness, screen_w, thickness),
        _ => return None,
    };

    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        windows::core::w!("STATIC"),
        windows::core::w!("CosmicAppBarEdge"),
        WS_POPUP,
        x,
        y,
        w,
        h,
        HWND(0),
        HMENU(0),
        HINSTANCE(0),
        None,
    );

    if hwnd.0 == 0 {
        return None;
    }

    let mut abd = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: 0x8001,
        uEdge: edge,
        rc: RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        },
        lParam: LPARAM(0),
    };

    let _ = SHAppBarMessage(ABM_NEW, &mut abd);
    let _ = SHAppBarMessage(ABM_QUERYPOS, &mut abd);

    match edge {
        ABE_LEFT => abd.rc.right = abd.rc.left + thickness,
        ABE_TOP => abd.rc.bottom = abd.rc.top + thickness,
        ABE_RIGHT => abd.rc.left = abd.rc.right - thickness,
        ABE_BOTTOM => abd.rc.top = abd.rc.bottom - thickness,
        _ => {}
    }

    let _ = SHAppBarMessage(ABM_SETPOS, &mut abd);
    let _ = SetWindowPos(
        hwnd,
        HWND(0),
        abd.rc.left,
        abd.rc.top,
        abd.rc.right - abd.rc.left,
        abd.rc.bottom - abd.rc.top,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );

    Some(hwnd)
}

#[cfg(target_os = "windows")]
unsafe fn should_confine_window(hwnd: HWND, our_hwnd: HWND) -> bool {
    if hwnd.0 == 0 || hwnd == our_hwnd {
        return false;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == std::process::id() {
        return false;
    }
    if hwnd == GetDesktopWindow() || hwnd == GetShellWindow() {
        return false;
    }
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return false;
    }

    if let Ok(lock) = REGISTERED_APPBARS.lock() {
        if lock.contains(&hwnd) {
            return false;
        }
    }

    let mut class_buf = [0u16; 256];
    let len = GetClassNameW(hwnd, &mut class_buf);
    if len > 0 {
        let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
        if class_name == "Shell_TrayWnd"
            || class_name == "Shell_SecondaryTrayWnd"
            || class_name == "Progman"
            || class_name == "WorkerW"
            || class_name == "#32768"
            || class_name == "NotifyIconOverflowWindow"
            || class_name.starts_with("Windows.UI.Core.CoreWindow")
            || class_name.contains("Tooltip")
            || class_name.contains("CosmicAppBarEdge")
        {
            return false;
        }
    }

    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;

    if (style & WS_CHILD.0 != 0) || (ex_style & WS_EX_TOOLWINDOW.0 != 0) {
        return false;
    }

    true
}

#[cfg(target_os = "windows")]
unsafe fn confine_window_to_rect(hwnd: HWND, target_area: &RECT, is_maximized: bool) {
    let mut win_rect = RECT::default();
    if GetWindowRect(hwnd, &mut win_rect).is_err() {
        return;
    }

    let mut frame_rect = RECT::default();
    let has_frame = DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        &mut frame_rect as *mut RECT as *mut std::ffi::c_void,
        std::mem::size_of::<RECT>() as u32,
    )
    .is_ok();

    let (f_left, f_top, f_right, f_bottom) = if has_frame {
        (frame_rect.left, frame_rect.top, frame_rect.right, frame_rect.bottom)
    } else {
        (win_rect.left, win_rect.top, win_rect.right, win_rect.bottom)
    };

    let diff_left = f_left - win_rect.left;
    let diff_top = f_top - win_rect.top;
    let diff_right = win_rect.right - f_right;
    let diff_bottom = win_rect.bottom - f_bottom;

    let target_left = target_area.left;
    let target_top = target_area.top;
    let target_right = target_area.right;
    let target_bottom = target_area.bottom;

    if is_maximized {
        let tolerance = 4;
        let is_misaligned = (f_left - target_left).abs() > tolerance
            || (f_top - target_top).abs() > tolerance
            || (f_right - target_right).abs() > tolerance
            || (f_bottom - target_bottom).abs() > tolerance;

        if is_misaligned {
            let new_x = target_left - diff_left;
            let new_y = target_top - diff_top;
            let new_w = (target_right - target_left) + diff_left + diff_right;
            let new_h = (target_bottom - target_top) + diff_top + diff_bottom;

            let _ = SetWindowPos(
                hwnd,
                HWND(0),
                new_x,
                new_y,
                new_w,
                new_h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    } else {
        let w = f_right - f_left;
        let h = f_bottom - f_top;
        let max_w = target_right - target_left;
        let max_h = target_bottom - target_top;

        let clamped_w = w.min(max_w);
        let clamped_h = h.min(max_h);

        let mut clamped_x = f_left;
        let mut clamped_y = f_top;

        if clamped_x < target_left {
            clamped_x = target_left;
        }
        if clamped_y < target_top {
            clamped_y = target_top;
        }
        if clamped_x + clamped_w > target_right {
            clamped_x = target_right - clamped_w;
        }
        if clamped_y + clamped_h > target_bottom {
            clamped_y = target_bottom - clamped_h;
        }

        if clamped_x != f_left || clamped_y != f_top || clamped_w != w || clamped_h != h {
            let new_win_x = clamped_x - diff_left;
            let new_win_y = clamped_y - diff_top;
            let new_win_w = clamped_w + diff_left + diff_right;
            let new_win_h = clamped_h + diff_top + diff_bottom;

            let _ = SetWindowPos(
                hwnd,
                HWND(0),
                new_win_x,
                new_win_y,
                new_win_w,
                new_win_h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

#[cfg(target_os = "windows")]
unsafe fn confine_all_windows(target_area: &RECT) {
    unsafe extern "system" fn enum_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let (target_area, our_hwnd) = *(lparam.0 as *const (&RECT, HWND));
        if should_confine_window(hwnd, our_hwnd) {
            let is_max = IsZoomed(hwnd).as_bool();
            if is_max {
                let mut frame_rect = RECT::default();
                let has_frame = DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    &mut frame_rect as *mut RECT as *mut std::ffi::c_void,
                    std::mem::size_of::<RECT>() as u32,
                )
                .is_ok();
                let mut win_rect = RECT::default();
                let _ = GetWindowRect(hwnd, &mut win_rect);
                let check_rect = if has_frame { frame_rect } else { win_rect };

                if (check_rect.left - target_area.left).abs() > 4
                    || (check_rect.top - target_area.top).abs() > 4
                    || (check_rect.right - target_area.right).abs() > 4
                    || (check_rect.bottom - target_area.bottom).abs() > 4
                {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = ShowWindow(hwnd, SW_MAXIMIZE);
                }
            } else {
                confine_window_to_rect(hwnd, target_area, false);
            }
        }
        BOOL(1)
    }

    let our_hwnd = HWND(OUR_HWND.load(Ordering::Relaxed));
    let data = (target_area, our_hwnd);
    let _ = EnumWindows(Some(enum_callback), LPARAM(&data as *const _ as isize));
}

#[tauri::command]
fn set_work_area(rect: WorkAreaRect) {
    #[cfg(target_os = "windows")]
    unsafe {
        attach_to_default_desktop();

        let mut orig_lock = match ORIGINAL_WORK_AREA.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let orig = if let Some(saved) = *orig_lock {
            saved
        } else {
            let mut current_orig = RECT::default();
            if SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(&mut current_orig as *mut RECT as *mut std::ffi::c_void),
                Default::default(),
            )
            .is_ok()
            {
                *orig_lock = Some(current_orig);
                current_orig
            } else {
                let default_rect = RECT {
                    left: 0,
                    top: 0,
                    right: GetSystemMetrics(SM_CXSCREEN),
                    bottom: GetSystemMetrics(SM_CYSCREEN),
                };
                *orig_lock = Some(default_rect);
                default_rect
            }
        };
        let mut new_rect = RECT {
            left: rect.left.max(orig.left),
            top: rect.top.max(orig.top),
            right: rect.right.min(orig.right),
            bottom: rect.bottom.min(orig.bottom),
        };

        if let Ok(mut current_lock) = CURRENT_WORK_AREA.lock() {
            if let Some(cur) = *current_lock {
                if cur.left == new_rect.left
                    && cur.top == new_rect.top
                    && cur.right == new_rect.right
                    && cur.bottom == new_rect.bottom
                {
                    return;
                }
            }
            *current_lock = Some(new_rect);
        }
        clear_appbars();

        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);

        let left_thickness = new_rect.left;
        let top_thickness = new_rect.top;
        let right_thickness = screen_w - new_rect.right;
        let bottom_thickness = screen_h - new_rect.bottom;

        let mut appbars = Vec::new();
        if let Some(h) = register_edge_appbar(ABE_LEFT, left_thickness, screen_w, screen_h) {
            appbars.push(h);
        }
        if let Some(h) = register_edge_appbar(ABE_TOP, top_thickness, screen_w, screen_h) {
            appbars.push(h);
        }
        if let Some(h) = register_edge_appbar(ABE_RIGHT, right_thickness, screen_w, screen_h) {
            appbars.push(h);
        }
        if let Some(h) = register_edge_appbar(ABE_BOTTOM, bottom_thickness, screen_w, screen_h) {
            appbars.push(h);
        }

        if let Ok(mut lock) = REGISTERED_APPBARS.lock() {
            *lock = appbars;
        }
        let _ = SystemParametersInfoW(
            SPI_SETWORKAREA,
            0,
            Some(&mut new_rect as *mut RECT as *mut std::ffi::c_void),
            SPIF_UPDATEINIFILE,
        );
        let _ = SendNotifyMessageW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(SPI_SETWORKAREA.0 as usize),
            LPARAM(0),
        );
        confine_all_windows(&new_rect);
    }
}

#[tauri::command]
fn restore_work_area() {
    #[cfg(target_os = "windows")]
    unsafe {
        attach_to_default_desktop();
        clear_appbars();

        if let Ok(mut lock) = ORIGINAL_WORK_AREA.lock() {
            if let Some(mut orig) = lock.take() {
                let _ = SystemParametersInfoW(
                    SPI_SETWORKAREA,
                    0,
                    Some(&mut orig as *mut RECT as *mut std::ffi::c_void),
                    SPIF_UPDATEINIFILE,
                );
                let _ = SendNotifyMessageW(
                    HWND_BROADCAST,
                    WM_SETTINGCHANGE,
                    WPARAM(SPI_SETWORKAREA.0 as usize),
                    LPARAM(0),
                );
            }
        }
        if let Ok(mut current_lock) = CURRENT_WORK_AREA.lock() {
            *current_lock = None;
        }
    }
}

#[cfg(target_os = "windows")]
fn is_foreground_fullscreen(our_hwnd: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0 == 0 || fg == our_hwnd || fg == GetDesktopWindow() || fg == GetShellWindow() {
            return false;
        }

        let root_fg = GetAncestor(fg, GA_ROOT);
        let target = if root_fg.0 != 0 { root_fg } else { fg };
        if target == our_hwnd || target == GetDesktopWindow() || target == GetShellWindow() {
            return false;
        }
        let mut class_buf = [0u16; 256];
        let len = GetClassNameW(target, &mut class_buf);
        if len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
            if class_name == "Shell_TrayWnd"
                || class_name == "Shell_SecondaryTrayWnd"
                || class_name == "Progman"
                || class_name == "WorkerW"
                || class_name.contains("CosmicAppBarEdge")
            {
                return false;
            }
            if class_name.starts_with("Windows.UI.Core.CoreWindow") {
                let mut title_buf = [0u16; 256];
                let tlen = GetWindowTextW(target, &mut title_buf);
                if tlen > 0 {
                    let title = String::from_utf16_lossy(&title_buf[..tlen as usize]);
                    if title.contains("Text Input") || title.contains("Snipping") {
                        return false;
                    }
                }
            }
        }
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN {
                return true;
            }
        }
        let mut win_rect = RECT::default();
        if GetWindowRect(target, &mut win_rect).is_err() {
            return false;
        }

        let h_monitor = MonitorFromWindow(target, MONITOR_DEFAULTTONEAREST);
        if h_monitor.0 == 0 {
            return false;
        }

        let mut mon_info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };

        if GetMonitorInfoW(h_monitor, &mut mon_info).as_bool() {
            let m = mon_info.rcMonitor;

            let mut frame_rect = RECT::default();
            let has_frame = DwmGetWindowAttribute(
                target,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut frame_rect as *mut RECT as *mut std::ffi::c_void,
                std::mem::size_of::<RECT>() as u32,
            )
            .is_ok();

            let (l, t, r, b) = if has_frame {
                (frame_rect.left, frame_rect.top, frame_rect.right, frame_rect.bottom)
            } else {
                (win_rect.left, win_rect.top, win_rect.right, win_rect.bottom)
            };

            let covers = (l <= m.left + 2 && t <= m.top + 2 && r >= m.right - 2 && b >= m.bottom - 2)
                || (win_rect.left <= m.left + 2 && win_rect.top <= m.top + 2 && win_rect.right >= m.right - 2 && win_rect.bottom >= m.bottom - 2);

            if covers {
                return true;
            }
        }

        false
    }
}

#[cfg(target_os = "windows")]
use windows::Win32::NetworkManagement::WiFi::*;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct WifiInfo {
    pub status: String,
    pub ssid: Option<String>,
    pub error_code: Option<u32>,
}

#[cfg(target_os = "windows")]
struct WifiHandle(windows::Win32::Foundation::HANDLE);

#[cfg(target_os = "windows")]
impl Drop for WifiHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = WlanCloseHandle(self.0, None);
        }
    }
}

#[cfg(target_os = "windows")]
struct WifiMemory(*mut std::ffi::c_void);

#[cfg(target_os = "windows")]
impl Drop for WifiMemory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WlanFreeMemory(self.0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn get_wifi_status_native() -> WifiInfo {
    use std::ptr::null_mut;

    unsafe {
        let mut version = 0u32;
        let mut raw_handle =
            windows::Win32::Foundation::HANDLE::default();

        let result = WlanOpenHandle(
            2,
            None,
            &mut version,
            &mut raw_handle,
        );

        if result != 0 {
            return WifiInfo {
                status: "unknown".into(),
                ssid: None,
                error_code: Some(result),
            };
        }

        let handle = WifiHandle(raw_handle);

        let mut raw_list = null_mut();

        let result = WlanEnumInterfaces(
            handle.0,
            None,
            &mut raw_list,
        );

        if result != 0 {
            return WifiInfo {
                status: "unknown".into(),
                ssid: None,
                error_code: Some(result),
            };
        }

        if raw_list.is_null() {
            return WifiInfo {
                status: "unknown".into(),
                ssid: None,
                error_code: None,
            };
        }

        let list_memory = WifiMemory(raw_list.cast());

        let count = (*raw_list).dwNumberOfItems as usize;

        if count == 0 {
            return WifiInfo {
                status: "unknown".into(),
                ssid: None,
                error_code: None,
            };
        }

        let interfaces = std::ptr::addr_of!(
            (*raw_list).InterfaceInfo
        ).cast::<WLAN_INTERFACE_INFO>();

        let mut connected = false;
        let mut ssid_result = None;
        let mut radio_on = false;
        let mut radio_known = false;

        for i in 0..count {
            let interface = &*interfaces.add(i);
            if interface.isState == wlan_interface_state_connected {
                connected = true;

                let mut size = 0u32;
                let mut data = null_mut();
                let mut opcode_type = WLAN_OPCODE_VALUE_TYPE(0);

                let result = WlanQueryInterface(
                    handle.0,
                    &interface.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut size,
                    &mut data,
                    Some(&mut opcode_type),
                );

                if result == 0 && !data.is_null() {
                    let memory = WifiMemory(data.cast());

                    let connection =
                        &*(data as *const WLAN_CONNECTION_ATTRIBUTES);

                    let ssid = &connection
                        .wlanAssociationAttributes
                        .dot11Ssid;

                    let len = (ssid.uSSIDLength as usize).min(32);

                    ssid_result = Some(
                        String::from_utf8_lossy(
                            &ssid.ucSSID[..len]
                        ).into_owned()
                    );

                    drop(memory);
                }

                continue;
            }
            let mut size = 0u32;
            let mut data = null_mut();
            let mut opcode_type = WLAN_OPCODE_VALUE_TYPE(0);

            let result = WlanQueryInterface(
                handle.0,
                &interface.InterfaceGuid,
                wlan_intf_opcode_radio_state,
                None,
                &mut size,
                &mut data,
                Some(&mut opcode_type),
            );

            if result == 0 && !data.is_null() {
                let memory = WifiMemory(data.cast());

                let radio = &*(data as *const WLAN_RADIO_STATE);

                let phy_count =
                    (radio.dwNumberOfPhys as usize).min(64);

                for phy in radio.PhyRadioState.iter().take(phy_count) {
                    radio_known = true;

                    if phy.dot11SoftwareRadioState == dot11_radio_state_on
                        && phy.dot11HardwareRadioState == dot11_radio_state_on
                    {
                        radio_on = true;
                    }
                }

                drop(memory);
            }
        }

        let _keep_list_alive = list_memory;

        let status = if connected {
            "Connected"
        } else if radio_on {
            "Not Connected"
        } else if radio_known {
            "Off"
        } else {
            "Unknown"
        };

        WifiInfo {
            status: status.into(),
            ssid: ssid_result,
            error_code: None,
        }
    }
}

#[tauri::command]
fn get_wifi_status() -> WifiInfo {
    #[cfg(target_os = "windows")]
    return get_wifi_status_native();

    #[cfg(not(target_os = "windows"))]
    {
        return WifiInfo {
            status: "unknown".into(),
            ssid: None,
            error_code: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BluetoothInfo {
    status: String,
    device_name: Option<String>,
    connected_count: usize,
    error_code: Option<u32>,
}

#[cfg(target_os = "windows")]
fn get_bluetooth_status_native() -> BluetoothInfo {
    use windows::Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::DeviceInformation,
        Radios::{Radio, RadioKind, RadioState},
    };

    let mut radio_found = false;
    let mut radio_on = false;
    if let Ok(radios_op) = Radio::GetRadiosAsync() {
        if let Ok(radios) = radios_op.get() {
            for radio in radios {
                if radio.Kind() == Ok(RadioKind::Bluetooth) {
                    radio_found = true;
                    if radio.State() == Ok(RadioState::On) {
                        radio_on = true;
                    }
                }
            }
        }
    }

    if !radio_found {
        return BluetoothInfo {
            status: "Unavailable".into(),
            device_name: None,
            connected_count: 0,
            error_code: None,
        };
    }

    if !radio_on {
        return BluetoothInfo {
            status: "Off".into(),
            device_name: None,
            connected_count: 0,
            error_code: None,
        };
    }
    let mut connected_devices: Vec<String> = Vec::new();
    let selectors = [
        BluetoothDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected),
        BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected),
    ];

    for selector_res in selectors {
        if let Ok(selector) = selector_res {
            if let Ok(op) = DeviceInformation::FindAllAsyncAqsFilter(&selector) {
                if let Ok(devices) = op.get() {
                    for dev in devices {
                        if let Ok(name) = dev.Name() {
                            let name_str = name.to_string().trim().to_string();
                            if !name_str.is_empty() && !connected_devices.contains(&name_str) {
                                connected_devices.push(name_str);
                            }
                        }
                    }
                }
            }
        }
    }

    let connected_count = connected_devices.len();
    let first_device = connected_devices.into_iter().next();

    let status = if first_device.is_some() {
        "Connected"
    } else {
        "On"
    };

    BluetoothInfo {
        status: status.into(),
        device_name: first_device,
        connected_count,
        error_code: None,
    }
}

#[tauri::command]
fn get_bluetooth_status() -> BluetoothInfo {
    #[cfg(target_os = "windows")]
    return get_bluetooth_status_native();

    #[cfg(not(target_os = "windows"))]
    {
        return BluetoothInfo {
            status: "unknown".into(),
            device_name: None,
            connected_count: 0,
            error_code: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BatteryInfo {
    pub has_battery: bool,
    pub percentage: Option<u8>,
    pub is_charging: bool,
    pub is_plugged_in: bool,
    pub status: String,
    pub time_remaining: Option<String>,
}

#[cfg(target_os = "windows")]
fn get_battery_status_native() -> BatteryInfo {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut sps = SYSTEM_POWER_STATUS::default();
    let ok = unsafe { GetSystemPowerStatus(&mut sps) }.is_ok();
    if !ok {
        return BatteryInfo {
            has_battery: false,
            percentage: None,
            is_charging: false,
            is_plugged_in: false,
            status: "Unknown".into(),
            time_remaining: None,
        }
    }

    let has_battery = (sps.BatteryFlag & 128) == 0 && sps.BatteryLifePercent != 255;
    let is_plugged_in = sps.ACLineStatus == 1;
    let is_charging = (sps.BatteryFlag & 8) != 0;

    let percentage = if sps.BatteryLifePercent <= 100 {
        Some(sps.BatteryLifePercent)
    } else {
        None
    };

    let time_remaining = if sps.BatteryLifeTime != u32::MAX && sps.BatteryLifeTime > 0 {
        let hours = sps.BatteryLifeTime / 3600;
        let mins = (sps.BatteryLifeTime % 3600) / 60;
        Some(format!("{}h {}m remaining", hours, mins))
    } else {
        None
    };

    let status = if !has_battery {
        if is_plugged_in { "Wall Power" } else { "No Battery" }
    } else if is_charging {
        "Charging"
    } else if is_plugged_in {
        if percentage == Some(100) { "Full" } else { "Plugged In" }
    } else {
        "Discharging"
    };

    BatteryInfo {
        has_battery,
        percentage,
        is_charging,
        is_plugged_in,
        status: status.into(),
        time_remaining,
    }
}

#[tauri::command]
fn get_battery_status() -> BatteryInfo {
    #[cfg(target_os = "windows")]
    return get_battery_status_native();

    #[cfg(not(target_os = "windows"))]
    BatteryInfo {
        has_battery: false,
        percentage: None,
        is_charging: false,
        is_plugged_in: false,
        status: "Unavailable".into(),
        time_remaining: None,
    }
}

#[tauri::command]
fn run_power_action(app: tauri::AppHandle, action: String) -> Result<(), String> {
    if action == "quit" {
        restore_work_area();
        app.exit(0);
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        use windows::Win32::Foundation::BOOLEAN;
        use windows::Win32::System::Power::SetSuspendState;

        const CREATE_NO_WINDOW: u32 = 0x08000000;

        match action.as_str() {
            "shutdown" => {
                Command::new("shutdown")
                    .args(["/s", "/t", "0"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| format!("Failed to initiate shutdown: {}", e))?;
                Ok(())
            }
            "restart" => {
                Command::new("shutdown")
                    .args(["/r", "/t", "0"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| format!("Failed to initiate restart: {}", e))?;
                Ok(())
            }
            "sleep" => {
                use windows::Win32::System::Power::{GetPwrCapabilities, SYSTEM_POWER_CAPABILITIES};
                use windows::Win32::UI::WindowsAndMessaging::{SC_MONITORPOWER, WM_SYSCOMMAND};

                let mut caps = SYSTEM_POWER_CAPABILITIES::default();
                let is_modern_standby = unsafe { GetPwrCapabilities(&mut caps) }.as_bool()
                    && caps.AoAc.as_bool()
                    && !caps.SystemS3.as_bool();

                if is_modern_standby {
                    let raw_hwnd = OUR_HWND.load(Ordering::Relaxed);
                    thread::spawn(move || {
                        thread::sleep(Duration::from_millis(350));
                        let target = if raw_hwnd != 0 {
                            HWND(raw_hwnd)
                        } else {
                            HWND_BROADCAST
                        };
                        unsafe {
                            let _ = SendNotifyMessageW(
                                target,
                                WM_SYSCOMMAND,
                                WPARAM(SC_MONITORPOWER as usize),
                                LPARAM(2),
                            );
                        }
                    });
                    Ok(())
                } else {
                    let ok =
                        unsafe { SetSuspendState(BOOLEAN(0), BOOLEAN(0), BOOLEAN(0)) }.as_bool();
                    if ok {
                        Ok(())
                    } else {
                        Err("Failed to put system to sleep".into())
                    }
                }
            }
            "hibernate" => {
                let ok = unsafe { SetSuspendState(BOOLEAN(1), BOOLEAN(0), BOOLEAN(0)) }.as_bool();
                if ok {
                    Ok(())
                } else {
                    Err("Failed to hibernate system".into())
                }
            }
            other => Err(format!("Unknown power action: {}", other)),
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = action;
        Err("Power actions are only supported on Windows".into())
    }
}

#[tauri::command]
fn open_settings_page(page: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use windows::core::HSTRING;
        use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

        let uri = match page.as_str() {
            "wifi" => "ms-settings:network-wifi",
            "bluetooth" => "ms-settings:bluetooth",
            "battery" => "ms-settings:batterysaver-settings",
            other => return Err(format!("Unknown settings page: {}", other)),
        };

        let target = HSTRING::from(uri);
        let verb = windows::core::w!("open");
        let res = unsafe { ShellExecuteW(HWND(0), verb, &target, None, None, SW_SHOWNORMAL) };
        if res.0 <= 32 {
            Err(format!("Failed to open {}: code {}", uri, res.0))
        } else {
            Ok(())
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = page;
        Err("Settings shortcuts are only supported on Windows".into())
    }
}

const ALLOWED_START_ICONS: &[&str] = &[
    "/win10/blue_win10.svg",
    "/win10/white_win10.svg",
    "/win10/pride_win10.svg",
    "/win11/blue_win11.svg",
    "/win11/white_win11.svg",
    "/win11/pride_win11.svg",
];

#[cfg(target_os = "windows")]
fn detect_default_start_icon() -> &'static str {
    #[repr(C)]
    struct OsVersionInfoW {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
    }

    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetVersion(lp_version_information: *mut OsVersionInfoW) -> i32;
    }

    let mut info = OsVersionInfoW {
        dw_os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
        dw_major_version: 0,
        dw_minor_version: 0,
        dw_build_number: 0,
        dw_platform_id: 0,
        sz_csd_version: [0; 128],
    };

    let status = unsafe { RtlGetVersion(&mut info) };
    if status == 0 && info.dw_build_number >= 22000 {
        "/win11/blue_win11.svg"
    } else {
        "/win10/blue_win10.svg"
    }
}

#[cfg(not(target_os = "windows"))]
fn detect_default_start_icon() -> &'static str {
    "/win10/blue_win10.svg"
}

fn settings_file_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join("settings.json"))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct AppSettings {
    start_icon: String,
}

#[tauri::command]
fn get_default_start_icon() -> String {
    detect_default_start_icon().to_string()
}

#[tauri::command]
fn get_start_icon(app: tauri::AppHandle) -> String {
    if let Some(path) = settings_file_path(&app) {
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(settings) = serde_json::from_str::<AppSettings>(&content) {
                if ALLOWED_START_ICONS.contains(&settings.start_icon.as_str()) {
                    return settings.start_icon;
                }
            }
        }
    }
    detect_default_start_icon().to_string()
}

#[tauri::command]
fn save_start_icon(app: tauri::AppHandle, icon: String) -> Result<String, String> {
    if !ALLOWED_START_ICONS.contains(&icon.as_str()) {
        return Err(format!("Unsupported icon path: {}", icon));
    }
    let path = settings_file_path(&app)
        .ok_or_else(|| "Could not resolve app config directory".to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {}", e))?;
    }
    let settings = AppSettings {
        start_icon: icon.clone(),
    };
    let json = serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("Failed to serialize settings: {}", e))?;
    std::fs::write(&path, json).map_err(|e| format!("Failed to write settings: {}", e))?;
    Ok(icon)
}

#[cfg(target_os = "windows")]
struct InstanceGuard(windows::Win32::Foundation::HANDLE);

#[cfg(target_os = "windows")]
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(target_os = "windows")]
fn acquire_single_instance() -> Option<InstanceGuard> {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;

    unsafe {
        let mutex = CreateMutexW(
            None,
            false,
            windows::core::w!("Local\\CosmicDesktopShellSingleInstance"),
        )
        .ok()?;

        if let Err(err) = GetLastError() {
            if err.code() == ERROR_ALREADY_EXISTS.to_hresult() {
                let _ = windows::Win32::Foundation::CloseHandle(mutex);
                return None;
            }
        }

        Some(InstanceGuard(mutex))
    }
}

fn main() {
    #[cfg(target_os = "windows")]
    let _instance_guard = match acquire_single_instance() {
        Some(guard) => guard,
        None => return,
    };

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            set_click_through,
            set_launcher_open,
            update_interactive_regions,
            set_work_area,
            restore_work_area,
            get_wifi_status,
            get_bluetooth_status,
            get_battery_status,
            launcher::get_installed_apps,
            launcher::get_app_icons,
            launcher::launch_app,
            run_power_action,
            open_settings_page,
            get_default_start_icon,
            get_start_icon,
            save_start_icon
        ])
        .on_window_event(|_window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                restore_work_area();
            }
        })
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_background_color(Some(Color(0, 0, 0, 0)));
                let _ = window.set_ignore_cursor_events(true);
                let _ = window.set_decorations(false);
                let _ = window.set_shadow(false);
                let _ = window.set_always_on_top(true);

                #[cfg(target_os = "windows")]
                if let Ok(raw_hwnd) = window.hwnd() {
                    let hwnd = HWND(raw_hwnd.0 as isize);
                    OUR_HWND.store(raw_hwnd.0 as isize, Ordering::Relaxed);

                    unsafe {
                        let style = GetWindowLongW(hwnd, GWL_STYLE);
                        let clean_style = (style
                            & !(WS_CAPTION.0 as i32
                                | WS_THICKFRAME.0 as i32
                                | WS_BORDER.0 as i32
                                | WS_DLGFRAME.0 as i32
                                | WS_SYSMENU.0 as i32))
                            | WS_POPUP.0 as i32;
                        SetWindowLongW(hwnd, GWL_STYLE, clean_style);
                        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
                        let clean_ex_style = (ex_style & !(WS_EX_APPWINDOW.0 as i32))
                            | WS_EX_TOOLWINDOW.0 as i32
                            | WS_EX_NOACTIVATE.0 as i32;
                        SetWindowLongW(hwnd, GWL_EXSTYLE, clean_ex_style);
                        let policy = DWMNCRP_DISABLED;
                        let _ = DwmSetWindowAttribute(
                            hwnd,
                            DWMWA_NCRENDERING_POLICY,
                            &policy as *const _ as *const std::ffi::c_void,
                            std::mem::size_of_val(&policy) as u32,
                        );
                        let margins = MARGINS {
                            cxLeftWidth: 0,
                            cxRightWidth: 0,
                            cyTopHeight: 0,
                            cyBottomHeight: 0,
                        };
                        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
                        let prev = set_window_long_ptr(
                            hwnd,
                            GWLP_WNDPROC,
                            custom_wnd_proc as *const () as usize as isize,
                        );
                        PREV_WND_PROC.store(prev, Ordering::Relaxed);
                        let (x, y, w, h) = if let Ok(Some(mon)) = window.current_monitor() {
                            let p = mon.position();
                            let s = mon.size();
                            (p.x, p.y, s.width as i32, s.height as i32)
                        } else {
                            (0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
                        };
                        let _ = SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            x,
                            y,
                            w,
                            h,
                            SWP_NOACTIVATE | SWP_FRAMECHANGED,
                        );
                    }
                }
                let win_clone = window.clone();
                thread::spawn(move || {
                    #[cfg(target_os = "windows")]
                    attach_to_default_desktop();

                    let mut is_interactive_state = false;
                    let mut last_fg = HWND(0);
                    let _ = win_clone.set_ignore_cursor_events(true);

                    #[cfg(target_os = "windows")]
                    let raw_hwnd = win_clone.hwnd().ok().map(|h| HWND(h.0 as isize));

                    loop {
                        #[cfg(target_os = "windows")]
                        let has_fullscreen_app = if let Some(hwnd) = raw_hwnd {
                            is_foreground_fullscreen(hwnd)
                        } else {
                            false
                        };
                        #[cfg(not(target_os = "windows"))]
                        let has_fullscreen_app = false;

                        let launcher_open = LAUNCHER_OPEN.load(Ordering::Relaxed);
                        if launcher_open {
                            if !is_interactive_state {
                                is_interactive_state = true;
                                let _ = win_clone.set_ignore_cursor_events(false);
                            }
                        } else if !has_fullscreen_app {
                            if let Ok(pos) = win_clone.cursor_position() {
                                let scale = win_clone.scale_factor().unwrap_or(1.0);
                                let logical_x = pos.x / scale;
                                let logical_y = pos.y / scale;

                                let regions = if let Ok(lock) = INTERACTIVE_REGIONS.lock() {
                                    lock.clone()
                                } else {
                                    Vec::new()
                                };

                                let is_inside = regions.iter().any(|r| {
                                    logical_x >= r.x
                                        && logical_x <= (r.x + r.width)
                                        && logical_y >= r.y
                                        && logical_y <= (r.y + r.height)
                                });

                                if is_inside != is_interactive_state {
                                    is_interactive_state = is_inside;
                                    let _ = win_clone.set_ignore_cursor_events(!is_inside);
                                }
                            }
                        } else if is_interactive_state {
                            is_interactive_state = false;
                            let _ = win_clone.set_ignore_cursor_events(true);
                        }
                        #[cfg(target_os = "windows")]
                        if let Some(hwnd) = raw_hwnd {
                            let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 };
                            let is_actually_topmost = (ex_style & WS_EX_TOPMOST.0) != 0;
                            let fg = unsafe { GetForegroundWindow() };

                            if has_fullscreen_app && !launcher_open {
                                if is_actually_topmost {
                                    let _ = win_clone.set_always_on_top(false);
                                    unsafe {
                                        let _ = SetWindowPos(
                                            hwnd,
                                            HWND_NOTOPMOST,
                                            0,
                                            0,
                                            0,
                                            0,
                                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                                        );
                                        let _ = SetWindowPos(
                                            hwnd,
                                            HWND_BOTTOM,
                                            0,
                                            0,
                                            0,
                                            0,
                                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                                        );
                                    }
                                }
                            } else if !launcher_open {
                                if !is_actually_topmost || (fg != last_fg && fg != hwnd && fg.0 != 0) {
                                    let _ = win_clone.set_always_on_top(true);
                                    unsafe {
                                        let _ = SetWindowPos(
                                            hwnd,
                                            HWND_TOPMOST,
                                            0,
                                            0,
                                            0,
                                            0,
                                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                                        );
                                    }
                                }
                            }
                            last_fg = fg;
                            unsafe {
                                let mut our_rect = RECT::default();
                                if GetWindowRect(hwnd, &mut our_rect).is_ok() {
                                    let sw = GetSystemMetrics(SM_CXSCREEN);
                                    let sh = GetSystemMetrics(SM_CYSCREEN);
                                    if our_rect.left != 0 || our_rect.top != 0 || (our_rect.right - our_rect.left) != sw || (our_rect.bottom - our_rect.top) != sh {
                                        let style = GetWindowLongW(hwnd, GWL_STYLE);
                                        let clean_style = (style
                                            & !(WS_CAPTION.0 as i32
                                                | WS_THICKFRAME.0 as i32
                                                | WS_BORDER.0 as i32
                                                | WS_DLGFRAME.0 as i32
                                                | WS_SYSMENU.0 as i32))
                                            | WS_POPUP.0 as i32;
                                        if style != clean_style {
                                            SetWindowLongW(hwnd, GWL_STYLE, clean_style);
                                        }
                                        let _ = SetWindowPos(
                                            hwnd,
                                            HWND_TOPMOST,
                                            0,
                                            0,
                                            sw,
                                            sh,
                                            SWP_NOACTIVATE | SWP_FRAMECHANGED,
                                        );
                                    }
                                }
                            }
                            if !has_fullscreen_app && !launcher_open {
                                if let Ok(work_lock) = CURRENT_WORK_AREA.lock() {
                                    if let Some(target_area) = *work_lock {
                                        unsafe {
                                            let is_mouse_down = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
                                            let fg = GetForegroundWindow();
                                            if fg.0 != 0 && fg != hwnd && should_confine_window(fg, hwnd) {
                                                let is_maximized = IsZoomed(fg).as_bool();
                                                if is_maximized || !is_mouse_down {
                                                    confine_window_to_rect(fg, &target_area, is_maximized);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        thread::sleep(Duration::from_millis(25));
                    }
                });
                let app_handle = app.handle().clone();
                thread::spawn(move || {
                    let mut last_wifi: Option<WifiInfo> = None;
                    let mut last_bt: Option<BluetoothInfo> = None;
                    let mut last_bat: Option<BatteryInfo> = None;

                    loop {
                        let wifi = get_wifi_status();
                        if last_wifi.as_ref() != Some(&wifi) {
                            let _ = app_handle.emit("wifi-updated", &wifi);
                            last_wifi = Some(wifi);
                        }

                        let bt = get_bluetooth_status();
                        if last_bt.as_ref() != Some(&bt) {
                            let _ = app_handle.emit("bluetooth-updated", &bt);
                            last_bt = Some(bt);
                        }

                        let bat = get_battery_status();
                        if last_bat.as_ref() != Some(&bat) {
                            let _ = app_handle.emit("battery-updated", &bat);
                            last_bat = Some(bat);
                        }

                        thread::sleep(Duration::from_secs(2));
                    }
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
