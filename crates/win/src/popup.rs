//! Showing and hiding our own pre-created popup windows (spotlight, form).

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, HWND_TOP, HWND_TOPMOST, IsIconic, SW_HIDE, SW_RESTORE, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos, ShowWindow,
};

use crate::{Rect, Target};

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

/// Shows the window next to `anchor` (physical screen pixels), or without one centered on
/// the work area of the monitor that holds `near` (or the mouse). It's sized
/// `width`×`height` in logical pixels for that monitor's scale, topmost, and gets focus.
///
/// Call it while handling the hotkey, so Windows allows us to take the foreground.
pub fn show_popup(
    window: isize,
    near: Option<Target>,
    anchor: Option<Rect>,
    width: f32,
    height: f32,
) {
    let window = hwnd(window);
    let monitor = unsafe {
        match (anchor, near) {
            (Some(anchor), _) => MonitorFromPoint(corner(anchor), MONITOR_DEFAULTTONEAREST),
            (None, Some(target)) => MonitorFromWindow(target.hwnd(), MONITOR_DEFAULTTONEAREST),
            (None, None) => {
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
        let (x, y) = match anchor {
            Some(anchor) => place(anchor, w, h, (CARET_GAP * scale).round() as i32, work),
            None => (
                work.left + (work.right - work.left - w) / 2,
                work.top + (work.bottom - work.top - h) / 2,
            ),
        };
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

/// Gap between the caret and the window, in logical pixels.
const CARET_GAP: f32 = 6.0;

/// Shows the window next to `anchor` (physical screen pixels, usually the caret), sized
/// `width`×`height` in logical pixels for that monitor's scale, and gives it focus.
///
/// It goes below the anchor, or above it if there's no room below, and stays inside the
/// monitor's work area. Unlike [`show_popup`] it isn't topmost: once the user clicks
/// another window, that window comes to the front as usual.
pub fn show_near(window: isize, anchor: Rect, width: f32, height: f32) {
    let window = hwnd(window);
    let monitor = unsafe { MonitorFromPoint(corner(anchor), MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let work = unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then_some(info.rcWork);
    unsafe {
        if let Some(work) = work {
            // Onto the right monitor first, still hidden, so the DPI read below is its own.
            let _ = SetWindowPos(
                window,
                None,
                work.left,
                work.top,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let scale = match GetDpiForWindow(window) {
            0 => 1.0,
            dpi => dpi as f32 / 96.0,
        };
        let w = (width * scale).round() as i32;
        let h = (height * scale).round() as i32;
        let gap = (CARET_GAP * scale).round() as i32;
        let (x, y) = match work {
            Some(work) => place(anchor, w, h, gap, work),
            None => (anchor.left, anchor.bottom + gap),
        };
        if let Err(e) = SetWindowPos(window, Some(HWND_TOP), x, y, w, h, SWP_SHOWWINDOW) {
            log::warn!("SetWindowPos failed: {e}");
        }
        if !SetForegroundWindow(window).as_bool() {
            log::warn!("couldn't bring the window to the foreground");
        }
    }
}

/// The corner of `anchor` that says which monitor it's on.
fn corner(anchor: Rect) -> POINT {
    POINT {
        x: anchor.left,
        y: anchor.bottom,
    }
}

/// Top-left corner for a `w`×`h` window next to `anchor`, inside `work`.
fn place(anchor: Rect, w: i32, h: i32, gap: i32, work: RECT) -> (i32, i32) {
    let below = anchor.bottom + gap;
    let above = anchor.top - gap - h;
    let y = if below + h <= work.bottom {
        below
    } else if above >= work.top {
        above
    } else {
        work.bottom - h
    };
    let x = anchor.left.min(work.right - w).max(work.left);
    (x, y.max(work.top))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };

    fn at(x: i32, y: i32) -> Rect {
        Rect {
            left: x,
            top: y,
            right: x,
            bottom: y + 20,
        }
    }

    #[test]
    fn below_the_caret() {
        assert_eq!(place(at(100, 100), 400, 300, 6, WORK), (100, 126));
    }

    #[test]
    fn above_when_no_room_below() {
        assert_eq!(place(at(100, 900), 400, 300, 6, WORK), (100, 594));
    }

    #[test]
    fn clamped_to_the_work_area() {
        assert_eq!(place(at(1800, 100), 400, 300, 6, WORK), (1520, 126));
        assert_eq!(place(at(-50, 100), 400, 300, 6, WORK), (0, 126));
        // Taller than the room on either side.
        assert_eq!(place(at(100, 500), 400, 900, 6, WORK), (100, 140));
        assert_eq!(place(at(100, 500), 400, 2000, 6, WORK), (100, 0));
    }
}
