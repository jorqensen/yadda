//! Where the user's caret is, for placing the form next to it.
//!
//! [`locate_caret`] runs while the hotkey is handled, before our own window takes focus:
//! apps hide their caret when they lose focus, so `GetGUIThreadInfo` has to be read first.
//! Apps that draw their own caret (Chrome, Electron, Office) don't report it there; for
//! those, [`CaretLookup::resolve`] asks UI Automation later, off the UI thread, and only
//! when a form needs the position. Failing both, the mouse position stands in.

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    SAFEARRAY,
};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement, IUIAutomationTextPattern,
    IUIAutomationTextPattern2, IUIAutomationTextRange, TextPatternRangeEndpoint_Start,
    TextUnit_Character, UIA_TextPattern2Id, UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetCursorPos, GetGUIThreadInfo, GetWindowThreadProcessId,
};
use windows::core::{BOOL, Interface};

use crate::Target;

/// A rectangle in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    fn point(p: POINT) -> Self {
        Self {
            left: p.x,
            top: p.y,
            right: p.x,
            bottom: p.y,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaretSource {
    /// The app reported its caret via `GetGUIThreadInfo`.
    Caret,
    /// Found through UI Automation.
    Automation,
    /// No caret was found; this is the mouse position (zero-size rect).
    Mouse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaretPos {
    pub rect: Rect,
    pub source: CaretSource,
}

/// What [`locate_caret`] could read at once. See [`CaretLookup::resolve`] for the rest.
#[derive(Debug, Clone, Copy, Default)]
pub struct CaretLookup {
    /// From `GetGUIThreadInfo`.
    caret: Option<CaretPos>,
    mouse: Option<CaretPos>,
    /// The focused window (HWND as an integer, so it's Send), to ask UI Automation, if the
    /// app didn't report a caret.
    focus: Option<isize>,
}

impl CaretLookup {
    /// The caret, or the mouse position, without asking UI Automation.
    pub fn quick(&self) -> Option<CaretPos> {
        self.caret.or(self.mouse)
    }

    /// The mouse position.
    pub fn mouse(&self) -> Option<CaretPos> {
        self.mouse
    }

    /// Whether [`Self::resolve`] would ask UI Automation, which may take a while.
    pub fn needs_automation(&self) -> bool {
        self.caret.is_none() && self.focus.is_some()
    }

    /// The caret, asking UI Automation if the app didn't report it, else the mouse position.
    /// Blocks for up to about a second if the target app is slow: call it off the UI thread.
    ///
    /// Querying UI Automation makes Chrome and Electron turn on their accessibility tree,
    /// which costs them some speed, so only call this when the caret is really needed.
    pub fn resolve(&self) -> Option<CaretPos> {
        if let Some(caret) = self.caret {
            return Some(caret);
        }
        let found = self.focus.and_then(automation_caret).map(|rect| CaretPos {
            rect,
            source: CaretSource::Automation,
        });
        if found.is_none() {
            log::debug!("UI Automation found no caret");
        }
        found.or(self.mouse)
    }
}

/// Reads what it can about the caret of `target` right away (it's cheap). Call it before
/// showing any of our windows: apps hide their caret once they lose focus.
pub fn locate_caret(target: Option<Target>) -> CaretLookup {
    let mut p = POINT::default();
    let mouse = unsafe { GetCursorPos(&mut p) }.ok().map(|()| CaretPos {
        rect: Rect::point(p),
        source: CaretSource::Mouse,
    });
    let mut lookup = CaretLookup {
        mouse,
        ..Default::default()
    };
    let Some(target) = target else {
        return lookup;
    };
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let thread = unsafe { GetWindowThreadProcessId(target.hwnd(), None) };
    if thread == 0 || unsafe { GetGUIThreadInfo(thread, &mut info) }.is_err() {
        return lookup;
    }
    lookup.caret = gui_thread_caret(&info).map(|rect| CaretPos {
        rect,
        source: CaretSource::Caret,
    });
    // The focused child window, or the target itself.
    let focus = if info.hwndFocus.is_invalid() {
        target.hwnd()
    } else {
        info.hwndFocus
    };
    lookup.focus = Some(focus.0 as isize);
    lookup
}

fn gui_thread_caret(info: &GUITHREADINFO) -> Option<Rect> {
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

/// How long UI Automation may wait on the target app, in ms. A hung app would otherwise
/// keep the lookup thread alive for a long time.
const AUTOMATION_TIMEOUT_MS: u32 = 400;

/// Asks the focused window's UI Automation element for its caret, or the end of its
/// selection. Doesn't depend on keyboard focus, which has moved to our window by now.
fn automation_caret(focus: isize) -> Option<Rect> {
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
        return None;
    }
    // In a closure so every COM object is released before CoUninitialize.
    let rect = (|| {
        let uia: IUIAutomation =
            unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.ok()?;
        if let Ok(uia2) = uia.cast::<IUIAutomation2>() {
            unsafe {
                let _ = uia2.SetConnectionTimeout(AUTOMATION_TIMEOUT_MS);
                let _ = uia2.SetTransactionTimeout(AUTOMATION_TIMEOUT_MS);
            }
        }
        let element = unsafe { uia.ElementFromHandle(HWND(focus as *mut c_void)) }.ok()?;
        element_caret(&element)
    })();
    unsafe { CoUninitialize() };
    rect
}

fn element_caret(element: &IUIAutomationElement) -> Option<Rect> {
    let caret = unsafe {
        element
            .GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
            .and_then(|pattern| {
                let mut active = BOOL::default();
                pattern.GetCaretRange(&mut active)
            })
    };
    if let Some(rect) = caret.ok().as_ref().and_then(range_rect) {
        return Some(rect);
    }
    let selection = unsafe {
        let pattern = element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .ok()?;
        pattern.GetSelection().ok()?
    };
    let count = unsafe { selection.Length() }.ok()?;
    // The caret sits at the end of the last selected range.
    let last = unsafe { selection.GetElement(count.checked_sub(1)?) }.ok()?;
    range_rect(&last)
}

/// The caret position for a text range: the end of its last line. An empty range (a bare
/// caret) has no rectangle, so the character before it is measured instead.
fn range_rect(range: &IUIAutomationTextRange) -> Option<Rect> {
    if let Some(r) = bounding_rects(range).last() {
        return Some(Rect {
            left: r.right,
            right: r.right,
            ..*r
        });
    }
    let before = unsafe { range.Clone() }.ok()?;
    let moved = unsafe {
        before.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1)
    };
    if moved.ok()? == 0 {
        return None; // At the very start of an empty field.
    }
    bounding_rects(&before).last().map(|r| Rect {
        left: r.right,
        right: r.right,
        ..*r
    })
}

/// The range's line rectangles. UI Automation reports them as `[left, top, width, height]`
/// doubles in physical screen pixels.
fn bounding_rects(range: &IUIAutomationTextRange) -> Vec<Rect> {
    let Ok(array) = (unsafe { range.GetBoundingRectangles() }) else {
        return Vec::new();
    };
    if array.is_null() {
        return Vec::new();
    }
    let rects = unsafe { read_doubles(array) }
        .unwrap_or_default()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|r| r[2] > 0.0 || r[3] > 0.0)
        .map(|r| Rect {
            left: r[0].round() as i32,
            top: r[1].round() as i32,
            right: (r[0] + r[2]).round() as i32,
            bottom: (r[1] + r[3]).round() as i32,
        })
        .collect();
    let _ = unsafe { SafeArrayDestroy(array) };
    rects
}

/// Copies a one-dimensional `SAFEARRAY` of `VT_R8`.
unsafe fn read_doubles(array: *mut SAFEARRAY) -> Option<Vec<f64>> {
    unsafe {
        let lower = SafeArrayGetLBound(array, 1).ok()?;
        let upper = SafeArrayGetUBound(array, 1).ok()?;
        let len = usize::try_from(upper - lower + 1).ok()?;
        let mut data = std::ptr::null_mut();
        SafeArrayAccessData(array, &mut data).ok()?;
        let values = if data.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(data.cast::<f64>(), len).to_vec()
        };
        let _ = SafeArrayUnaccessData(array);
        Some(values)
    }
}
