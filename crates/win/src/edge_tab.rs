//! A small tab on the edge of a screen, to open the search with the mouse.
//!
//! It never takes focus, so the window the user works in stays active while they click it. It
//! only exists while it's turned on, and hides itself while a fullscreen window is in front.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC,
    CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, HMONITOR,
    MONITOR_DEFAULTTONEAREST, MonitorFromPoint, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::Shell::{ABM_NEW, ABM_REMOVE, APPBARDATA, SHAppBarMessage};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GWL_EXSTYLE, GWL_STYLE, GWLP_USERDATA, GetClassNameW, GetCursorPos, GetForegroundWindow,
    GetMessagePos, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, IDC_HAND,
    IsWindowVisible, IsZoomed, KillTimer, LoadCursorW, MA_NOACTIVATE, MF_STRING, PostMessageW,
    RegisterClassExW, RegisterWindowMessageW, SM_CXDRAG, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, ULW_ALPHA,
    UpdateLayeredWindow, WM_APP, WM_CAPTURECHANGED, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NULL, WM_RBUTTONUP,
    WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{Result, w};

use crate::apps::{ForegroundWatch, is_cloaked, top_level_windows};
use crate::screens;

// Sizes are in logical pixels.
const RADIUS: f32 = 10.;
const BUTTON_RADIUS: f32 = 12.;
/// How far the shadow reaches. Clicks on it count as on the tab, so it's kept small.
const SHADOW: f32 = 6.;
/// How much it grows on every side under the mouse.
const GROW: f32 = 1.5;
const GROW_TIME: Duration = Duration::from_millis(140);
/// How close to a corner a dragged tab snaps into it.
const SNAP: f32 = 32.;

/// Something may have become, or stopped being, fullscreen.
const WM_CHECK: u32 = WM_APP + 1;
/// Looks again once a window has finished changing.
const RECHECK_TIMER: usize = 1;
const RECHECK_MS: u32 = 500;
/// Only runs during the animation.
const ANIMATION_TIMER: usize = 2;
const ANIMATION_MS: u32 = 10;
const MENU_HIDE: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabShape {
    /// Attached to the edge with the mark on it; a quarter circle in a corner.
    Bookmark,
    /// A rounded square with the mark on it, just off the edge.
    Button,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabStyle {
    pub shape: TabShape,
    /// Colors as `0xRRGGBB`.
    pub surface: u32,
    pub border: u32,
    pub mark: u32,
    /// Whether it eases into how it looks under the mouse, instead of changing at once.
    pub animate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

/// Where on a screen the tab sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabSpot {
    pub edge: Edge,
    /// How far along the edge, in thousandths from its left or top end. The ends are the
    /// corners of the screen.
    pub along: u16,
}

impl TabSpot {
    /// The same spot, with a corner always given as the end of the top or bottom edge.
    pub fn normalized(self) -> Self {
        let along = self.along.min(1000);
        let (edge, along) = match (self.edge, along) {
            (Edge::Left, 0) => (Edge::Top, 0),
            (Edge::Left, 1000) => (Edge::Bottom, 0),
            (Edge::Right, 0) => (Edge::Top, 1000),
            (Edge::Right, 1000) => (Edge::Bottom, 1000),
            other => other,
        };
        Self { edge, along }
    }

    /// The screen edges it touches: whether left, top, right and bottom.
    fn sides(self) -> [bool; 4] {
        let upright = matches!(self.edge, Edge::Left | Edge::Right);
        let (start, end) = (self.along == 0, self.along == 1000);
        [
            self.edge == Edge::Left || (!upright && start),
            self.edge == Edge::Top || (upright && start),
            self.edge == Edge::Right || (!upright && end),
            self.edge == Edge::Bottom || (upright && end),
        ]
    }

    fn in_corner(self) -> bool {
        self.along == 0 || self.along == 1000
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabPlace {
    /// A [`crate::Screen::id`]. `None` is the main screen, which also stands in for one that
    /// isn't connected.
    pub screen: Option<String>,
    pub spot: TabSpot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabEvent {
    Clicked,
    /// The user dragged it here.
    Moved(TabPlace),
    /// The user asked to turn it off.
    Hide,
}

#[derive(Clone, Copy)]
struct Press {
    at: POINT,
    /// From the middle of the tab to the mouse.
    grab: POINT,
    dragging: bool,
}

/// Cells, since Windows calls the window procedure again in the middle of many calls.
struct State {
    hwnd: HWND,
    style: Cell<TabStyle>,
    spot: Cell<TabSpot>,
    /// The screen that was asked for, and the one the tab is on.
    screen: RefCell<Option<String>>,
    monitor: Cell<HMONITOR>,
    hovered: Cell<bool>,
    /// How far the animation is, from at rest (0) to under the mouse (1).
    growth: Cell<f32>,
    stepped: Cell<Instant>,
    press: Cell<Option<Press>>,
    visible: Cell<bool>,
    taskbar_created: u32,
    _watch: Option<ForegroundWatch>,
    handler: Box<dyn Fn(TabEvent)>,
}

/// The tab, on screen for as long as this exists. Not `Send`: keep it on the thread that
/// created it, which needs a message loop. Don't drop it from inside its own handler.
pub struct EdgeTab {
    state: *mut State,
}

impl EdgeTab {
    pub fn new(
        style: TabStyle,
        place: TabPlace,
        handler: impl Fn(TabEvent) + 'static,
    ) -> Result<Self> {
        let instance = unsafe { GetModuleHandleW(None) }?;
        let class = w!("snippets-edge-tab");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_HAND) }.unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        };
        // Fails harmlessly if the class already exists.
        unsafe { RegisterClassExW(&wc) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class,
                w!("Open Snippets"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
        }?;
        let watch = ForegroundWatch::new(hwnd, WM_CHECK)
            .inspect_err(|e| log::warn!("the edge tab can't follow the active window: {e}"))
            .ok();
        let state = Box::into_raw(Box::new(State {
            hwnd,
            style: Cell::new(style),
            spot: Cell::new(place.spot.normalized()),
            screen: RefCell::new(place.screen),
            monitor: Cell::new(screens::main_monitor()),
            hovered: Cell::new(false),
            growth: Cell::new(0.),
            stepped: Cell::new(Instant::now()),
            press: Cell::new(None),
            visible: Cell::new(false),
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            _watch: watch,
            handler: Box::new(handler),
        }));
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize) };
        // SAFETY: just created, and only ever shared.
        let s = unsafe { &*state };
        s.listen_for_fullscreen();
        s.find_monitor();
        s.draw();
        s.check_fullscreen();
        Ok(Self { state })
    }

    /// Changes how it looks and where it is.
    pub fn update(&self, style: TabStyle, place: TabPlace) {
        // SAFETY: created in `new` and only ever shared.
        let s = unsafe { &*self.state };
        s.style.set(style);
        s.spot.set(place.spot.normalized());
        s.screen.replace(place.screen);
        s.find_monitor();
        s.draw();
        s.check_fullscreen();
    }
}

impl Drop for EdgeTab {
    fn drop(&mut self) {
        // SAFETY: created in `new`, freed only here.
        let state = unsafe { Box::from_raw(self.state) };
        unsafe {
            SetWindowLongPtrW(state.hwnd, GWLP_USERDATA, 0);
            SHAppBarMessage(ABM_REMOVE, &mut state.appbar());
            let _ = DestroyWindow(state.hwnd);
        }
    }
}

impl State {
    fn appbar(&self) -> APPBARDATA {
        APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.hwnd,
            uCallbackMessage: WM_CHECK,
            ..Default::default()
        }
    }

    /// Windows tells app bars when a fullscreen window opens or closes. We register as one
    /// but never ask for a position, so no screen space is set aside.
    fn listen_for_fullscreen(&self) {
        if unsafe { SHAppBarMessage(ABM_NEW, &mut self.appbar()) } == 0 {
            log::warn!("the edge tab won't be told about fullscreen windows");
        }
    }

    /// Finds the screen that was asked for.
    fn find_monitor(&self) {
        let screen = self.screen.borrow().clone();
        let monitor = screen.and_then(|id| screens::find_monitor(&id));
        self.monitor
            .set(monitor.unwrap_or_else(screens::main_monitor));
    }

    /// Hides the tab while a fullscreen window is in front on its screen, and shows it again.
    fn check_fullscreen(&self) {
        let Some(area) = screens::area(self.monitor.get()) else {
            return;
        };
        let visible = !fullscreen_in_front(&area.full);
        if self.visible.replace(visible) == visible {
            return;
        }
        if visible {
            let result = unsafe {
                SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            };
            if let Err(e) = result {
                log::warn!("couldn't show the edge tab: {e}");
            }
        } else {
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    /// Places the tab at its spot and draws it.
    fn draw(&self) {
        let Some(area) = screens::area(self.monitor.get()) else {
            return;
        };
        let (style, spot) = (self.style.get(), self.spot.get());
        let size = size_of_tab(style.shape, spot, area.scale);
        let at = place(spot, size, margin(style.shape, area.scale), &area.work);
        let [left, top, ..] = shadow_room(style.shape, spot, area.scale);
        let at = POINT {
            x: at.x - left,
            y: at.y - top,
        };
        let result = paint(style, spot, size, area.scale, self.growth.get())
            .and_then(|canvas| canvas.present(self.hwnd, at));
        if let Err(e) = result {
            log::warn!("couldn't draw the edge tab: {e}");
        }
    }

    /// Starts changing to how it looks with or without the mouse on it.
    fn animate(&self) {
        self.stepped.set(Instant::now());
        if self.style.get().animate {
            unsafe { SetTimer(Some(self.hwnd), ANIMATION_TIMER, ANIMATION_MS, None) };
        } else {
            self.step();
        }
    }

    fn step(&self) {
        let growth = if self.hovered.get() || self.press.get().is_some() {
            1.
        } else {
            0.
        };
        let elapsed = self.stepped.replace(Instant::now()).elapsed();
        let now = if self.style.get().animate {
            approach(self.growth.get(), growth, elapsed)
        } else {
            growth
        };
        if now == growth {
            let _ = unsafe { KillTimer(Some(self.hwnd), ANIMATION_TIMER) };
        }
        if self.growth.replace(now) != now {
            self.draw();
        }
    }

    fn mouse_moved(&self) {
        if !self.hovered.replace(true) {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            if let Err(e) = unsafe { TrackMouseEvent(&mut track) } {
                log::warn!("couldn't follow the mouse over the edge tab: {e}");
                self.hovered.set(false);
            }
            self.animate();
        }
        let (Some(mut press), Some(mouse)) = (self.press.get(), cursor()) else {
            return;
        };
        if !press.dragging {
            let threshold = unsafe { GetSystemMetrics(SM_CXDRAG) }.max(4);
            if (mouse.x - press.at.x)
                .abs()
                .max((mouse.y - press.at.y).abs())
                < threshold
            {
                return;
            }
            press.dragging = true;
            self.press.set(Some(press));
        }
        let monitor = unsafe { MonitorFromPoint(mouse, MONITOR_DEFAULTTONEAREST) };
        let Some(area) = screens::area(monitor) else {
            return;
        };
        let middle = POINT {
            x: mouse.x - press.grab.x,
            y: mouse.y - press.grab.y,
        };
        let shape = self.style.get().shape;
        let spot = spot_at(mouse, middle, shape, area.scale, &area.work);
        let moved = self.monitor.replace(monitor) != monitor;
        if self.spot.replace(spot) != spot || moved {
            self.draw();
        }
    }

    fn pressed(&self) {
        // Where the button went down. By now the mouse may have moved on.
        let pos = unsafe { GetMessagePos() };
        let at = POINT {
            x: i32::from(pos as i16),
            y: i32::from((pos >> 16) as i16),
        };
        let Some(area) = screens::area(self.monitor.get()) else {
            return;
        };
        let (shape, spot) = (self.style.get().shape, self.spot.get());
        let size = size_of_tab(shape, spot, area.scale);
        let tab = place(spot, size, margin(shape, area.scale), &area.work);
        self.press.set(Some(Press {
            at,
            grab: POINT {
                x: at.x - tab.x - size.cx / 2,
                y: at.y - tab.y - size.cy / 2,
            },
            dragging: false,
        }));
        unsafe { SetCapture(self.hwnd) };
    }

    fn released(&self) {
        // Taken first: releasing the mouse counts as losing it, which cancels the press.
        let Some(press) = self.press.take() else {
            return;
        };
        let _ = unsafe { ReleaseCapture() };
        self.animate();
        if !press.dragging {
            self.emit(TabEvent::Clicked);
            return;
        }
        // The main screen isn't named, so the tab follows if another becomes the main one.
        let screen = screens::screen(self.monitor.get())
            .filter(|s| !s.main)
            .map(|s| s.id);
        self.screen.replace(screen.clone());
        self.emit(TabEvent::Moved(TabPlace {
            screen,
            spot: self.spot.get(),
        }));
    }

    fn emit(&self, event: TabEvent) {
        if catch_unwind(AssertUnwindSafe(|| (self.handler)(event))).is_err() {
            log::error!("edge tab handler panicked");
        }
    }
}

/// Shows the tab's menu and returns the chosen command, if any.
fn show_menu(hwnd: HWND) -> usize {
    let (Ok(menu), Some(pos)) = (unsafe { CreatePopupMenu() }, cursor()) else {
        return 0;
    };
    unsafe {
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            MENU_HIDE,
            w!("Hide (turn it on again in Settings)"),
        );
        // Required so the menu closes when clicking elsewhere; the user's window gets the
        // focus back below.
        let previous = GetForegroundWindow();
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            pos.x,
            pos.y,
            None,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        if GetForegroundWindow() == hwnd && !previous.is_invalid() {
            let _ = SetForegroundWindow(previous);
        }
        cmd.0 as usize
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let state = || {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const State;
        // SAFETY: set in EdgeTab::new and cleared before the state is freed; only ever shared.
        unsafe { ptr.as_ref() }
    };
    let Some(s) = state() else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => s.mouse_moved(),
        WM_MOUSELEAVE => {
            s.hovered.set(false);
            s.animate();
        }
        WM_LBUTTONDOWN => s.pressed(),
        WM_LBUTTONUP => s.released(),
        // Something else took the mouse, e.g. the user switched windows while dragging.
        WM_CAPTURECHANGED => {
            if unsafe { GetCapture() } != hwnd && s.press.take().is_some() {
                s.animate();
            }
        }
        WM_RBUTTONUP if s.press.get().is_none() => {
            let cmd = show_menu(hwnd);
            // Looked up again: the menu ran a message loop, which may have removed the tab.
            if cmd == MENU_HIDE
                && let Some(s) = state()
            {
                s.emit(TabEvent::Hide);
            }
        }
        WM_CHECK => {
            s.check_fullscreen();
            unsafe { SetTimer(Some(hwnd), RECHECK_TIMER, RECHECK_MS, None) };
        }
        WM_TIMER if wparam.0 == RECHECK_TIMER => {
            let _ = unsafe { KillTimer(Some(hwnd), RECHECK_TIMER) };
            s.check_fullscreen();
        }
        WM_TIMER if wparam.0 == ANIMATION_TIMER => s.step(),
        // The size is right already: it's drawn for the screen's scale.
        WM_DPICHANGED => s.draw(),
        // A screen, its scale or the taskbar changed.
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
            if msg == WM_DISPLAYCHANGE {
                s.find_monitor();
            }
            s.draw();
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        // Explorer restarted and forgot about us.
        m if m == s.taskbar_created => s.listen_for_fullscreen(),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

fn cursor() -> Option<POINT> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok().map(|()| p)
}

/// Whether the frontmost window on `screen` fills all of it.
fn fullscreen_in_front(screen: &RECT) -> bool {
    for hwnd in top_level_windows() {
        let mut rect = RECT::default();
        if !unsafe { IsWindowVisible(hwnd) }.as_bool()
            || unsafe { GetWindowRect(hwnd, &mut rect) }.is_err()
            || !overlaps(&rect, screen)
        {
            continue;
        }
        let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        // Overlays, like those of graphics drivers, cover the screen but show nothing.
        if ex_style & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0) != 0 || is_cloaked(hwnd) {
            continue;
        }
        if covers(&rect, screen) {
            // With a taskbar that hides itself, a maximized window covers the screen too.
            let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
            let maximized =
                unsafe { IsZoomed(hwnd) }.as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0;
            return !maximized && !is_desktop(hwnd);
        }
        // Small windows that float over everything don't say what's in front.
        if ex_style & (WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0) == 0 {
            return false;
        }
    }
    false
}

fn is_desktop(hwnd: HWND) -> bool {
    let mut name = [0u16; 32];
    let len = unsafe { GetClassNameW(hwnd, &mut name) };
    let name = String::from_utf16_lossy(name.get(..len as usize).unwrap_or_default());
    name == "Progman" || name == "WorkerW"
}

fn overlaps(a: &RECT, b: &RECT) -> bool {
    a.left.max(b.left) < a.right.min(b.right) && a.top.max(b.top) < a.bottom.min(b.bottom)
}

fn covers(a: &RECT, b: &RECT) -> bool {
    a.left <= b.left && a.top <= b.top && a.right >= b.right && a.bottom >= b.bottom
}

fn size_of_tab(shape: TabShape, spot: TabSpot, scale: f32) -> SIZE {
    // Along the edge, and away from it.
    let (along, depth) = match shape {
        TabShape::Bookmark if spot.in_corner() => (46., 46.),
        TabShape::Bookmark => (52., 28.),
        TabShape::Button => (40., 40.),
    };
    let (along, depth) = (
        (along * scale).round() as i32,
        (depth * scale).round() as i32,
    );
    match spot.edge {
        Edge::Left | Edge::Right => SIZE {
            cx: depth,
            cy: along,
        },
        Edge::Top | Edge::Bottom => SIZE {
            cx: along,
            cy: depth,
        },
    }
}

/// The space between the tab and the screen edge.
fn margin(shape: TabShape, scale: f32) -> i32 {
    match shape {
        TabShape::Button => (8. * scale).round() as i32,
        TabShape::Bookmark => 0,
    }
}

/// The tab's top left corner.
fn place(spot: TabSpot, size: SIZE, margin: i32, work: &RECT) -> POINT {
    let along = |start: i32, end: i32, len: i32| {
        let room = (end - start - len - 2 * margin).max(0);
        start + margin + room * i32::from(spot.along) / 1000
    };
    let x = along(work.left, work.right, size.cx);
    let y = along(work.top, work.bottom, size.cy);
    match spot.edge {
        Edge::Left => POINT {
            x: work.left + margin,
            y,
        },
        Edge::Top => POINT {
            x,
            y: work.top + margin,
        },
        Edge::Right => POINT {
            x: work.right - size.cx - margin,
            y,
        },
        Edge::Bottom => POINT {
            x,
            y: work.bottom - size.cy - margin,
        },
    }
}

/// The spot on the edge nearest to the mouse, for a tab with its middle at `middle`.
fn spot_at(mouse: POINT, middle: POINT, shape: TabShape, scale: f32, work: &RECT) -> TabSpot {
    let edge = [
        (Edge::Left, mouse.x - work.left),
        (Edge::Top, mouse.y - work.top),
        (Edge::Right, work.right - mouse.x),
        (Edge::Bottom, work.bottom - mouse.y),
    ]
    .into_iter()
    .min_by_key(|&(_, distance)| distance)
    .map_or(Edge::Right, |(edge, _)| edge);
    // Any spot that isn't a corner, for its size.
    let size = size_of_tab(shape, TabSpot { edge, along: 500 }, scale);
    let (middle, start, end, len) = match edge {
        Edge::Left | Edge::Right => (middle.y, work.top, work.bottom, size.cy),
        Edge::Top | Edge::Bottom => (middle.x, work.left, work.right, size.cx),
    };
    let start = start + margin(shape, scale);
    let room = (end - margin(shape, scale) - start - len).max(1);
    let snap = (SNAP * scale) as i32;
    let along = match middle - len / 2 - start {
        offset if offset < snap => 0,
        offset if offset > room - snap => 1000,
        offset => (offset * 1000 / room) as u16,
    };
    TabSpot { edge, along }.normalized()
}

/// The space around the tab for its shadow: left, top, right and bottom. None on the side of
/// the screen edge, where it would fall on the next screen.
fn shadow_room(shape: TabShape, spot: TabSpot, scale: f32) -> [i32; 4] {
    let room = (SHADOW * scale).ceil() as i32;
    let sides = spot.sides();
    sides.map(|on| {
        if on && shape != TabShape::Button {
            0
        } else {
            room
        }
    })
}

/// Draws the tab, which is `size` without its shadow.
fn paint(style: TabStyle, spot: TabSpot, size: SIZE, scale: f32, growth: f32) -> Result<Canvas> {
    let (w, h) = (size.cx, size.cy);
    let mut middle = (w as f32 / 2., h as f32 / 2.);
    if style.shape == TabShape::Bookmark && spot.in_corner() {
        // A quarter circle has its middle nearer to the corner.
        let shift = 5. * scale;
        let [left, top, ..] = spot.sides();
        middle.0 += if left { -shift } else { shift };
        middle.1 += if top { -shift } else { shift };
    }

    // Slow at both ends.
    let growth = growth * growth * (3. - 2. * growth);
    let grown = GROW * scale * growth;
    let [left, top, right, bottom] = shadow_room(style.shape, spot, scale);
    let mut canvas = Canvas::new(SIZE {
        cx: left + w + right,
        cy: top + h + bottom,
    })?;
    let stride = canvas.size.cx;
    for (i, pixel) in canvas.pixels_mut().iter_mut().enumerate() {
        let (px, py) = (i as i32 % stride - left, i as i32 / stride - top);
        let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
        let edge = outside(x, y, style.shape, spot, size, scale) - grown;
        let shape = (0.5 - edge).clamp(0., 1.);
        let color = mix(
            style.surface,
            style.border,
            (edge + scale + 0.5).clamp(0., 1.),
        );
        let mark = mark((x - middle.0) / scale, (y - middle.1) / scale, scale);
        let color = mix(color, style.mark, mark);
        // It falls slightly down.
        let below = outside(x, y - scale, style.shape, spot, size, scale) - grown;
        // Gone at the edge of the window, however much the tab has grown.
        let fade = (1. - below / (SHADOW * scale - grown)).clamp(0., 1.);
        let shadow = 0.35 * fade * fade;
        let alpha = shape + (1. - shape) * shadow;
        *pixel = ((alpha * 255.).round() as u32) << 24 | mix(0, color, shape);
    }
    Ok(canvas)
}

/// `from`, moved towards `to` for as long as `elapsed`.
fn approach(from: f32, to: f32, elapsed: Duration) -> f32 {
    let step = elapsed.as_secs_f32() / GROW_TIME.as_secs_f32();
    from + (to - from).clamp(-step, step)
}

/// How much of a pixel the mark covers: a few lines of text. `x` and `y` are in logical pixels
/// from its middle.
fn mark(x: f32, y: f32, scale: f32) -> f32 {
    // From and to where, how far down, and half the thickness.
    const LINES: [(f32, f32, f32, f32); 4] = [
        (-6., 1., -4., 1.),
        (-6., 6., 0., 1.),
        (-6., -1., 4., 1.),
        (2.5, 2.5, 4., 1.2),
    ];
    LINES
        .into_iter()
        .fold(0., |covered: f32, (from, to, down, half)| {
            let distance = (x - x.clamp(from, to)).hypot(y - down) - half;
            covered.max((0.5 - distance * scale).clamp(0., 1.))
        })
}

/// How far a point is outside the tab's shape; negative inside it.
fn outside(x: f32, y: f32, shape: TabShape, spot: TabSpot, size: SIZE, scale: f32) -> f32 {
    let (w, h) = (size.cx as f32, size.cy as f32);
    let [mut left, mut top, mut right, mut bottom] = [0., 0., w, h];
    let radius = match shape {
        TabShape::Button => BUTTON_RADIUS * scale,
        TabShape::Bookmark if spot.in_corner() => w,
        TabShape::Bookmark => RADIUS * scale,
    };
    if shape != TabShape::Button {
        // It goes on past the screen edges, so it's only rounded away from them.
        let past = spot.sides().map(|on| if on { radius } else { 0. });
        left -= past[0];
        top -= past[1];
        right += past[2];
        bottom += past[3];
    }
    let qx = (x - (left + right) / 2.).abs() - (right - left) / 2. + radius;
    let qy = (y - (top + bottom) / 2.).abs() - (bottom - top) / 2. + radius;
    qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - radius
}

/// `0xRRGGBB` colors, from `a` (0) to `b` (1).
fn mix(a: u32, b: u32, t: f32) -> u32 {
    [16, 8, 0].into_iter().fold(0, |color, shift| {
        let channel = |c: u32| ((c >> shift) & 0xff) as f32;
        let mixed = channel(a) + (channel(b) - channel(a)) * t;
        color | (mixed.round() as u32) << shift
    })
}

/// A bitmap in memory: premultiplied BGRA, top row first, black at the start.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u32,
    size: SIZE,
}

impl Canvas {
    fn new(size: SIZE) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        unsafe {
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                size,
            })
        }
    }

    fn pixels_mut(&mut self) -> &mut [u32] {
        // SAFETY: the bitmap has 32 bits per pixel and lives as long as `self`.
        let len = self.size.cx as usize * self.size.cy as usize;
        unsafe { std::slice::from_raw_parts_mut(self.bits, len) }
    }

    /// Puts it on the screen as the whole window.
    fn present(&self, hwnd: HWND, at: POINT) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&at),
                Some(&self.size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT {
        left: -1920,
        top: 40,
        right: 0,
        bottom: 1080,
    };

    fn spot(edge: Edge, along: u16) -> TabSpot {
        TabSpot { edge, along }
    }

    #[test]
    fn stays_in_the_work_area() {
        let size = SIZE { cx: 40, cy: 40 };
        let at = |edge, along| {
            let p = place(spot(edge, along), size, 8, &WORK);
            (p.x, p.y)
        };
        assert_eq!(at(Edge::Top, 0), (-1912, 48));
        assert_eq!(at(Edge::Bottom, 1000), (-48, 1032));
        assert_eq!(at(Edge::Left, 500), (-1912, 540));
        assert_eq!(at(Edge::Right, 500), (-48, 540));
    }

    #[test]
    fn a_corner_has_one_name() {
        assert_eq!(spot(Edge::Left, 0).normalized(), spot(Edge::Top, 0));
        assert_eq!(spot(Edge::Right, 0).normalized(), spot(Edge::Top, 1000));
        assert_eq!(spot(Edge::Left, 1000).normalized(), spot(Edge::Bottom, 0));
        // Edited by hand.
        assert_eq!(
            spot(Edge::Right, 9999).normalized(),
            spot(Edge::Bottom, 1000)
        );
        assert_eq!(spot(Edge::Left, 1).normalized(), spot(Edge::Left, 1));
    }

    #[test]
    fn drags_to_the_nearest_edge_and_into_corners() {
        let at = |x, y| {
            let p = POINT { x, y };
            spot_at(p, p, TabShape::Bookmark, 1., &WORK)
        };
        assert_eq!(at(-1900, 560), spot(Edge::Left, 500));
        assert_eq!(at(-10, 560), spot(Edge::Right, 500));
        assert_eq!(at(-960, 45), spot(Edge::Top, 500));
        // Over the taskbar.
        assert_eq!(at(-960, 1100), spot(Edge::Bottom, 500));
        assert_eq!(at(-1915, 60), spot(Edge::Top, 0));
        assert_eq!(at(-3, 1070), spot(Edge::Bottom, 1000));
    }

    #[test]
    fn dragging_keeps_the_spot_it_shows() {
        for shape in [TabShape::Bookmark, TabShape::Button] {
            for edge in [Edge::Left, Edge::Top, Edge::Right, Edge::Bottom] {
                let start = spot(edge, 300);
                let size = size_of_tab(shape, start, 1.5);
                let p = place(start, size, margin(shape, 1.5), &WORK);
                let middle = POINT {
                    x: p.x + size.cx / 2,
                    y: p.y + size.cy / 2,
                };
                let end = spot_at(middle, middle, shape, 1.5, &WORK);
                assert_eq!(end.edge, edge);
                assert!(end.along.abs_diff(300) <= 2, "{shape:?} {end:?}");
            }
        }
    }

    #[test]
    fn covering_needs_every_edge() {
        let screen = RECT { top: 0, ..WORK };
        assert!(covers(&screen, &screen));
        assert!(!covers(&WORK, &screen));
        assert!(overlaps(&WORK, &screen));
        let beside = RECT {
            left: 0,
            right: 1920,
            ..screen
        };
        assert!(!overlaps(&beside, &screen));
    }

    #[test]
    fn rounds_only_away_from_the_screen_edge() {
        let filled = |shape, spot: TabSpot, right: bool, bottom: bool| {
            let size = size_of_tab(shape, spot, 1.);
            let x = if right { size.cx as f32 - 0.5 } else { 0.5 };
            let y = if bottom { size.cy as f32 - 0.5 } else { 0.5 };
            outside(x, y, shape, spot, size, 1.) < 0.
        };
        let left = spot(Edge::Left, 500);
        assert!(filled(TabShape::Bookmark, left, false, false));
        assert!(filled(TabShape::Bookmark, left, false, true));
        assert!(!filled(TabShape::Bookmark, left, true, false));
        let corner = spot(Edge::Bottom, 1000);
        assert!(filled(TabShape::Bookmark, corner, true, true));
        assert!(!filled(TabShape::Bookmark, corner, false, false));
        assert!(!filled(TabShape::Button, corner, true, true));
    }

    #[test]
    fn eases_both_ways_and_arrives() {
        let half = GROW_TIME / 2;
        assert!((approach(0., 1., half) - 0.5).abs() < 0.01);
        assert!((approach(1., 0., half) - 0.5).abs() < 0.01);
        assert_eq!(approach(0.4, 1., GROW_TIME), 1.);
        assert_eq!(approach(0.4, 0., GROW_TIME), 0.);
    }

    #[test]
    fn mixes_colors() {
        assert_eq!(mix(0x102030, 0xffffff, 0.), 0x102030);
        assert_eq!(mix(0x102030, 0xffffff, 1.), 0xffffff);
        assert_eq!(mix(0, 0x204060, 0.5), 0x102030);
    }
}
