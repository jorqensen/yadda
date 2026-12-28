pub mod backup;
pub mod body_edit;
pub mod chips;
pub mod chrome;
pub mod form;
pub mod icons;
pub mod library;
pub mod main_window;
pub mod palette;
pub mod settings_view;
pub mod share;

pub mod spotlight;
pub mod tag_editor;
pub mod text_input;

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Rems, Window, rems};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use yadda_win::{CaretLookup, Rect, Spot, Target};

use crate::settings::{SearchPosition, Settings};

/// `px` logical pixels at the default text size; larger or smaller with the setting.
pub fn em(px: f32) -> Rems {
    rems(px / 16.)
}

/// One of our pre-created popup windows, shown and hidden with Win32 calls. Shared between
/// the shell's hotkey handler and the GPUI view; everything runs on the UI thread.
///
/// Windows tells a window right away when it's shown, moved, hidden or loses focus, and GPUI
/// drops what arrives during an update. So what takes a `cx` is done once the update is over.
/// The rest is for the hotkey, which isn't handled in one.
#[derive(Default)]
pub struct Popup {
    hwnd: Cell<isize>,
    target: Cell<Option<Target>>,
    /// The caret of the target, looked up when the popup was shown.
    caret: Cell<CaretLookup>,
    shown_at: Cell<Option<Instant>>,
    visible: Cell<bool>,
    /// Logical size, applied for the target monitor's scale on every show.
    size: Cell<(f32, f32)>,
    position: Cell<Option<SearchPosition>>,
}

impl Popup {
    /// `size` is in logical pixels. It's applied on every show: GPUI only sizes a window it
    /// shows itself, and a hidden one keeps Windows' (large) default size.
    pub fn attach(&self, window: &Window, size: (f32, f32)) {
        self.size.set(size);
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(h) = handle.as_raw()
        {
            self.hwnd.set(h.hwnd.get());
        }
    }

    /// Sizes and places the search as the settings say, from the next show on.
    pub fn set_search_layout(&self, settings: &Settings) {
        self.size.set(spotlight::window_size(settings));
        self.position.set(Some(settings.search_position));
    }

    pub fn is_visible(&self) -> bool {
        self.visible.get()
    }

    pub fn target(&self) -> Option<Target> {
        self.target.get()
    }

    /// What was read about the target's caret when the popup was shown.
    pub fn caret(&self) -> CaretLookup {
        self.caret.get()
    }

    /// Where the popup is on the screen, or was before it was hidden.
    pub fn rect(&self) -> Option<Rect> {
        yadda_win::window_rect(self.ready()?)
    }

    fn ready(&self) -> Option<isize> {
        let hwnd = self.hwnd.get();
        if hwnd == 0 {
            log::warn!("popup window isn't ready yet");
            return None;
        }
        Some(hwnd)
    }

    /// Captures the foreground window as the insert target, then shows the popup. Not for use
    /// in an update.
    pub fn show(&self) {
        let Some(hwnd) = self.ready() else {
            return;
        };
        let target = Target::foreground();
        self.target.set(target);
        // Before our window takes focus: the target hides its caret once it loses focus.
        self.caret.set(yadda_win::locate_caret(target));
        self.shown_at.set(Some(Instant::now()));
        self.visible.set(true);
        let caret = self.caret.get();
        let anchor = match self.position.get() {
            Some(SearchPosition::Caret) => caret.quick(),
            Some(SearchPosition::Mouse) => caret.mouse(),
            Some(SearchPosition::Center) | None => None,
        };
        let (width, height) = self.size.get();
        yadda_win::show_popup(hwnd, target, anchor.map(|a| a.rect), width, height);
    }

    /// Shows the popup at `spot`, sized `size` in logical pixels, inserting into `target`.
    pub fn show_form(
        self: &Rc<Self>,
        target: Target,
        spot: Spot,
        size: (f32, f32),
        topmost: bool,
        cx: &App,
    ) {
        let Some(hwnd) = self.ready() else {
            return;
        };
        self.target.set(Some(target));
        self.size.set(size);
        self.visible.set(true);
        let popup = self.clone();
        after_update(cx, move || {
            if popup.visible.get() {
                let (width, height) = popup.size.get();
                yadda_win::show_form(hwnd, spot, width, height, topmost);
            }
        });
    }

    /// Resizes the form and keeps it on the screen.
    pub fn resize_form(self: &Rc<Self>, size: (f32, f32), cx: &App) {
        self.size.set(size);
        let popup = self.clone();
        after_update(cx, move || {
            let (width, height) = popup.size.get();
            yadda_win::resize_form(popup.hwnd.get(), width, height);
        });
    }

    /// Brings a visible popup back to the front, e.g. after the user clicked elsewhere. Not for
    /// use in an update.
    pub fn bring_to_front(&self) {
        if self.visible.get() {
            yadda_win::bring_to_front(self.hwnd.get());
        }
    }

    /// Hides the popup, optionally giving focus back to the target.
    pub fn hide(self: &Rc<Self>, restore_focus: bool, cx: &App) {
        self.hide_then(restore_focus, cx, || {});
    }

    /// Hides the popup, then does `then`.
    pub fn hide_then(
        self: &Rc<Self>,
        restore_focus: bool,
        cx: &App,
        then: impl FnOnce() + 'static,
    ) {
        let was_visible = self.visible.replace(false);
        let popup = self.clone();
        after_update(cx, move || {
            // Unless the hotkey showed it again.
            if was_visible && !popup.visible.get() {
                popup.hide_window(restore_focus);
            }
            then();
        });
    }

    /// Hides the popup right away. Not for use in an update.
    pub fn hide_now(&self, restore_focus: bool) {
        if self.visible.replace(false) {
            self.hide_window(restore_focus);
        }
    }

    fn hide_window(&self, restore_focus: bool) {
        yadda_win::hide_popup(self.hwnd.get());
        if restore_focus
            && let Some(target) = self.target.get()
            && let Err(e) = target.activate(Duration::from_millis(300))
        {
            log::warn!("couldn't restore focus: {e}");
        }
    }

    /// Logs hotkey-to-render time once per show.
    pub fn log_first_render(&self) {
        if let Some(t) = self.shown_at.take() {
            log::info!(
                "hotkey → render: {:.1} ms",
                t.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
}

/// Does `f` once GPUI is done with the current update, in the order asked.
pub fn after_update(cx: &App, f: impl FnOnce() + 'static) {
    cx.foreground_executor().spawn(async move { f() }).detach();
}
