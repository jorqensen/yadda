//! Showing and hiding our own pre-created popup windows (spotlight, form).

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowRect, HWND_TOPMOST, SW_HIDE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetForegroundWindow, SetWindowPos, ShowWindow,
};

use crate::Target;

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

/// Shows the window centered horizontally in the upper third of the work area of the
/// monitor that holds `near` (or the mouse), and gives it focus.
///
/// Call it while handling the hotkey, so Windows allows us to take the foreground.
pub fn show_popup(window: isize, near: Option<Target>) {
    let window = hwnd(window);
    let monitor = unsafe {
        match near {
            Some(target) => MonitorFromWindow(target.hwnd(), MONITOR_DEFAULTTONEAREST),
            None => {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
            }
        }
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut rect = RECT::default();
    unsafe {
        if !GetMonitorInfoW(monitor, &mut info).as_bool()
            || GetWindowRect(window, &mut rect).is_err()
        {
            log::warn!("couldn't read monitor or window geometry; showing in place");
            let _ = ShowWindow(window, windows::Win32::UI::WindowsAndMessaging::SW_SHOW);
            let _ = SetForegroundWindow(window);
            return;
        }
    }
    let work = info.rcWork;
    let width = rect.right - rect.left;
    let x = work.left + (work.right - work.left - width) / 2;
    let y = work.top + (work.bottom - work.top) / 5;
    unsafe {
        if let Err(e) = SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_SHOWWINDOW,
        ) {
            log::warn!("SetWindowPos failed: {e}");
        }
        if !SetForegroundWindow(window).as_bool() {
            log::warn!("couldn't bring the popup to the foreground");
        }
    }
}

pub fn hide_popup(window: isize) {
    let _ = unsafe { ShowWindow(hwnd(window), SW_HIDE) };
}
