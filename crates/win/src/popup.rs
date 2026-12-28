//! Showing and hiding our own pre-created popup windows (spotlight, form).

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, GetWindowRect, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, IsIconic,
    SW_HIDE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SetForegroundWindow, SetWindowPos, ShowWindow,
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

/// Where [`show_form`] puts the window, in physical screen pixels.
#[derive(Debug, Clone, Copy)]
pub enum Spot {
    /// Below this (usually the caret), or above it if there's no room below.
    Near(Rect),
    /// Centered on this.
    Over(Rect),
}

/// Where the window is, in physical screen pixels. Also works while it's hidden.
pub fn window_rect(window: isize) -> Option<Rect> {
    let mut r = RECT::default();
    if let Err(e) = unsafe { GetWindowRect(hwnd(window), &mut r) } {
        log::warn!("GetWindowRect failed: {e}");
        return None;
    }
    Some(Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    })
}

/// Shows the window at `spot`, inside that monitor's work area, sized `width`×`height` in
/// logical pixels for that monitor's scale without its frame, and gives it focus.
///
/// Unless `topmost`, another window comes to the front as usual once the user clicks it.
pub fn show_form(window: isize, spot: Spot, width: f32, height: f32, topmost: bool) {
    let window = hwnd(window);
    let point = match spot {
        Spot::Near(anchor) => corner(anchor),
        Spot::Over(rect) => center(rect),
    };
    let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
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
        let frame = frame(window);
        let w = (width * scale).round() as i32 + frame.0;
        let h = (height * scale).round() as i32 + frame.1;
        let gap = (CARET_GAP * scale).round() as i32;
        let (x, y) = match (spot, work) {
            (Spot::Near(anchor), Some(work)) => place(anchor, w, h, gap, work),
            (Spot::Near(anchor), None) => (anchor.left, anchor.bottom + gap),
            (Spot::Over(_), Some(work)) => place_over(point, w, h, work),
            (Spot::Over(_), None) => (point.x - w / 2, point.y - h / 2),
        };
        let order = if topmost {
            HWND_TOPMOST
        } else {
            // HWND_TOP alone leaves a window topmost if it was shown that way before.
            let _ = SetWindowPos(
                window,
                Some(HWND_NOTOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            HWND_TOP
        };
        if let Err(e) = SetWindowPos(window, Some(order), x, y, w, h, SWP_SHOWWINDOW) {
            log::warn!("SetWindowPos failed: {e}");
        }
        if !SetForegroundWindow(window).as_bool() {
            log::warn!("couldn't bring the window to the foreground");
        }
    }
}

/// Resizes the window, in logical pixels without its frame. It's moved if it would go past
/// the bottom or right of its monitor's work area, and never gets higher than that.
pub fn resize_form(window: isize, width: f32, height: f32) {
    let window = hwnd(window);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut at = RECT::default();
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let work = GetMonitorInfoW(monitor, &mut info)
            .as_bool()
            .then_some(info.rcWork);
        if let Err(e) = GetWindowRect(window, &mut at) {
            log::warn!("couldn't read where the window is: {e}");
            return;
        }
        let scale = match GetDpiForWindow(window) {
            0 => 1.0,
            dpi => dpi as f32 / 96.0,
        };
        let frame = frame(window);
        let w = (width * scale).round() as i32 + frame.0;
        let mut h = (height * scale).round() as i32 + frame.1;
        let (mut x, mut y) = (at.left, at.top);
        if let Some(work) = work {
            h = h.min(work.bottom - work.top);
            // Only as far as it's needed: the user may have put it partly off the screen.
            if w > at.right - at.left {
                x = x.min((work.right - w).max(work.left));
            }
            if h > at.bottom - at.top {
                y = y.min(work.bottom - h);
            }
        }
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        if let Err(e) = SetWindowPos(window, None, x, y, w, h, flags) {
            log::warn!("couldn't resize the window: {e}");
        }
    }
}

/// How much wider and higher the window is than what's drawn in it.
fn frame(window: HWND) -> (i32, i32) {
    let (mut outer, mut inner) = (RECT::default(), RECT::default());
    let read = unsafe {
        GetWindowRect(window, &mut outer).and_then(|()| GetClientRect(window, &mut inner))
    };
    if let Err(e) = read {
        log::warn!("couldn't read the window's frame: {e}");
        return (0, 0);
    }
    (
        (outer.right - outer.left) - (inner.right - inner.left),
        (outer.bottom - outer.top) - (inner.bottom - inner.top),
    )
}

/// The corner of `anchor` that says which monitor it's on.
fn corner(anchor: Rect) -> POINT {
    POINT {
        x: anchor.left,
        y: anchor.bottom,
    }
}

fn center(rect: Rect) -> POINT {
    POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    }
}

/// Top-left corner for a `w`×`h` window centered on `center`, inside `work`.
fn place_over(center: POINT, w: i32, h: i32, work: RECT) -> (i32, i32) {
    let x = (center.x - w / 2).min(work.right - w).max(work.left);
    let y = (center.y - h / 2).min(work.bottom - h).max(work.top);
    (x, y)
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
    fn centered_over_a_window() {
        let at = |x, y| place_over(POINT { x, y }, 400, 300, WORK);
        assert_eq!(at(960, 520), (760, 370));
        assert_eq!(at(50, 50), (0, 0));
        assert_eq!(at(1900, 1000), (1520, 740));
        // Taller than the work area: the top stays reachable.
        let tall = place_over(POINT { x: 960, y: 520 }, 400, 2000, WORK);
        assert_eq!(tall, (760, 0));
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
