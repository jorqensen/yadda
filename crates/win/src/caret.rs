use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
};

/// A rectangle in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretSource {
    /// The foreground app reported its caret via `GetGUIThreadInfo`.
    Caret,
    /// No caret was available; this is the mouse position (zero-size rect).
    Mouse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaretPos {
    pub rect: Rect,
    pub source: CaretSource,
}

/// Where to place a popup: the caret of the foreground window, else the mouse.
///
/// Many apps (Chrome, Electron, Office, UWP) draw their own caret and don't report it here.
/// A UI Automation fallback for those is planned with the form window.
pub fn caret_position() -> Option<CaretPos> {
    gui_thread_caret()
        .map(|rect| CaretPos {
            rect,
            source: CaretSource::Caret,
        })
        .or_else(|| {
            let mut p = POINT::default();
            unsafe { GetCursorPos(&mut p) }.ok()?;
            Some(CaretPos {
                rect: Rect {
                    left: p.x,
                    top: p.y,
                    right: p.x,
                    bottom: p.y,
                },
                source: CaretSource::Mouse,
            })
        })
}

fn gui_thread_caret() -> Option<Rect> {
    let thread = unsafe { GetWindowThreadProcessId(GetForegroundWindow(), None) };
    if thread == 0 {
        return None;
    }
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(thread, &mut info) }.ok()?;
    if info.hwndCaret.is_invalid() {
        return None;
    }
    let r = info.rcCaret;
    let mut points = [
        POINT {
            x: r.left,
            y: r.top,
        },
        POINT {
            x: r.right,
            y: r.bottom,
        },
    ];
    unsafe { MapWindowPoints(Some(info.hwndCaret), None, &mut points) };
    Some(Rect {
        left: points[0].x,
        top: points[0].y,
        right: points[1].x,
        bottom: points[1].y,
    })
}
