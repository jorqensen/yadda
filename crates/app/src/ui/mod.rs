pub mod chrome;
pub mod icons;
pub mod library;
pub mod main_window;
pub mod palette;
pub mod settings_view;

pub mod spotlight;
pub mod text_input;

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use snippets_win::Target;

/// One of our pre-created popup windows, shown and hidden with Win32 calls. Shared between
/// the shell's hotkey handler and the GPUI view; everything runs on the UI thread.
#[derive(Default)]
pub struct Popup {
    hwnd: Cell<isize>,
    target: Cell<Option<Target>>,
    shown_at: Cell<Option<Instant>>,
    visible: Cell<bool>,
    /// Logical size, applied for the target monitor's scale on every show.
    size: Cell<(f32, f32)>,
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

    pub fn is_visible(&self) -> bool {
        self.visible.get()
    }

    pub fn target(&self) -> Option<Target> {
        self.target.get()
    }

    /// Captures the foreground window as the insert target, then shows the popup.
    pub fn show(&self) {
        let hwnd = self.hwnd.get();
        if hwnd == 0 {
            log::warn!("popup window isn't ready yet");
            return;
        }
        let target = Target::foreground();
        self.target.set(target);
        self.shown_at.set(Some(Instant::now()));
        self.visible.set(true);
        let (width, height) = self.size.get();
        snippets_win::show_popup(hwnd, target, width, height);
    }

    /// Hides the popup, optionally giving focus back to the target.
    pub fn hide(&self, restore_focus: bool) {
        if !self.visible.replace(false) {
            return;
        }
        snippets_win::hide_popup(self.hwnd.get());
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
