//! Showing and hiding our own pre-created popup windows (spotlight, form).

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, HWND_TOPMOST, IsIconic, SW_HIDE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos, ShowWindow,
};

use crate::Target;

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

/// Shows the window centered on the work area of the monitor that holds `near` (or the
/// mouse), sized `width`×`height` in logical pixels for that monitor's scale, and gives it
/// focus.
///
/// Call it while handling the hotkey, so Windows allows us to take the foreground.
pub fn show_popup(window: isize, near: Option<Target>, width: f32, height: f32) {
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
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        log::warn!("couldn't read monitor geometry; showing in place");
        unsafe {
            let _ = ShowWindow(window, windows::Win32::UI::WindowsAndMessaging::SW_SHOW);
            let _ = SetForegroundWindow(window);
        }
        return;
    }
    let work = info.rcWork;
    unsafe {
        // Move onto the target monitor first, still hidden. If its scale differs, Windows
        // tells the window now (WM_DPICHANGED), so the DPI read below is the right one.
        let _ = SetWindowPos(
            window,
            None,
            work.left,
            work.top,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let scale = match GetDpiForWindow(window) {
            0 => 1.0,
            dpi => dpi as f32 / 96.0,
        };
        let w = (width * scale).round() as i32;
        let h = (height * scale).round() as i32;
        let x = work.left + (work.right - work.left - w) / 2;
        let y = work.top + (work.bottom - work.top - h) / 2;
        if let Err(e) = SetWindowPos(window, Some(HWND_TOPMOST), x, y, w, h, SWP_SHOWWINDOW) {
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

/// Restores a normal window if minimized and brings it to the front. Works while we may
/// take the foreground, e.g. right after a tray click.
pub fn bring_to_front(window: isize) {
    let window = hwnd(window);
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        if !SetForegroundWindow(window).as_bool() {
            log::warn!("couldn't bring the window to the foreground");
        }
    }
}
