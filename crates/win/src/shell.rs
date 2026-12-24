//! The app's hidden window: global hotkey and tray icon.
//!
//! The window is never shown. It lives on the UI thread, whose message loop must run for
//! hotkey and tray messages to arrive (the UI toolkit's loop dispatches them).

use std::panic::{AssertUnwindSafe, catch_unwind};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GWLP_USERDATA, GetCursorPos, GetWindowLongPtrW, HICON, IDI_APPLICATION, LoadIconW,
    MF_SEPARATOR, MF_STRING, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetForegroundWindow, SetWindowLongPtrW, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_APP, WM_HOTKEY, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use crate::Hotkey;

const HOTKEY_ID: i32 = 1;
const TRAY_ID: u32 = 1;
const WM_TRAY: u32 = WM_APP + 1;
const MENU_OPEN: usize = 1;
const MENU_SETTINGS: usize = 2;
const MENU_PAUSE: usize = 3;
const MENU_QUIT: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellEvent {
    Hotkey,
    /// Open the main window (tray click or "Snippets…").
    Open,
    /// Open the main window on its settings page.
    Settings,
    Paused(bool),
    Quit,
}

struct State {
    hwnd: HWND,
    hotkey: Hotkey,
    hotkey_registered: bool,
    paused: bool,
    tooltip: String,
    icon: HICON,
    taskbar_created: u32,
    handler: Box<dyn FnMut(ShellEvent)>,
}

/// Owns the hidden window, hotkey registration and tray icon. Not `Send`: keep it on the
/// thread that created it. Dropping it removes everything.
pub struct Shell {
    state: *mut State,
}

impl Shell {
    /// Creates the window and tray icon and registers the hotkey. A hotkey that's taken by
    /// another app is logged, not fatal.
    pub fn new(
        hotkey: Hotkey,
        tooltip: &str,
        handler: impl FnMut(ShellEvent) + 'static,
    ) -> Result<Self> {
        let instance = unsafe { GetModuleHandleW(None) }?;
        let class = w!("snippets-shell");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Fails harmlessly if the class already exists.
        unsafe { RegisterClassExW(&wc) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class,
                w!("snippets"),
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
        let icon = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default();
        let state = Box::into_raw(Box::new(State {
            hwnd,
            hotkey,
            hotkey_registered: false,
            paused: false,
            tooltip: tooltip.to_owned(),
            icon,
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            handler: Box::new(handler),
        }));
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize) };
        // SAFETY: `state` was just created and is only used on this thread.
        let s = unsafe { &mut *state };
        if let Err(e) = s.register_hotkey() {
            log::error!("couldn't register hotkey {hotkey} (taken by another app?): {e}");
        }
        s.tray(NIM_ADD);
        Ok(Self { state })
    }

    /// Replaces the hotkey. On failure (usually: another app owns that combination) the
    /// previous hotkey stays registered. While paused, it's only remembered.
    pub fn set_hotkey(&self, hotkey: Hotkey) -> Result<()> {
        // SAFETY: created in `new`, used only on this thread, and no other reference is
        // alive here (this isn't called from inside the window procedure).
        let s = unsafe { &mut *self.state };
        if s.paused || hotkey == s.hotkey && s.hotkey_registered {
            s.hotkey = hotkey;
            return Ok(());
        }
        let previous = s.hotkey;
        s.unregister_hotkey();
        s.hotkey = hotkey;
        if let Err(e) = s.register_hotkey() {
            s.hotkey = previous;
            if let Err(e) = s.register_hotkey() {
                log::error!("couldn't restore hotkey {previous}: {e}");
            }
            return Err(e);
        }
        Ok(())
    }

    /// Gives the hotkey back to other apps, so its keys can be pressed to record a new one.
    /// Undone by [`Self::resume_hotkey`] or a successful [`Self::set_hotkey`].
    pub fn suspend_hotkey(&self) {
        // SAFETY: as in `set_hotkey`.
        unsafe { &mut *self.state }.unregister_hotkey();
    }

    pub fn resume_hotkey(&self) {
        // SAFETY: as in `set_hotkey`.
        let s = unsafe { &mut *self.state };
        if !s.paused
            && !s.hotkey_registered
            && let Err(e) = s.register_hotkey()
        {
            log::error!("couldn't register hotkey {} again: {e}", s.hotkey);
        }
    }

    /// Removes the tray icon. Call it once the app is certain to quit, in case it exits
    /// without dropping the `Shell`.
    pub fn remove_icon(&self) {
        // SAFETY: created in `new` and used only on this thread.
        unsafe { &*self.state }.tray(NIM_DELETE);
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        // SAFETY: created in `new`, freed only here.
        let state = unsafe { Box::from_raw(self.state) };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &state.tray_data());
            if state.hotkey_registered {
                let _ = UnregisterHotKey(Some(state.hwnd), HOTKEY_ID);
            }
            SetWindowLongPtrW(state.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(state.hwnd);
        }
    }
}

impl State {
    fn register_hotkey(&mut self) -> Result<()> {
        let h = self.hotkey;
        unsafe { RegisterHotKey(Some(self.hwnd), HOTKEY_ID, h.modifiers(), u32::from(h.vk)) }?;
        self.hotkey_registered = true;
        Ok(())
    }

    fn unregister_hotkey(&mut self) {
        if self.hotkey_registered {
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), HOTKEY_ID) };
            self.hotkey_registered = false;
        }
    }

    fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        let tip = if self.paused {
            format!("{} (paused)", self.tooltip)
        } else {
            self.tooltip.clone()
        };
        for (dst, src) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *dst = src;
        }
        data
    }

    fn tray(&self, message: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) {
        if !unsafe { Shell_NotifyIconW(message, &self.tray_data()) }.as_bool() {
            log::warn!("tray icon update failed ({message:?})");
        }
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        // Unregister while paused so the key combination goes back to other apps.
        if paused {
            self.unregister_hotkey();
        } else if !self.hotkey_registered
            && let Err(e) = self.register_hotkey()
        {
            log::error!("couldn't register hotkey {} on resume: {e}", self.hotkey);
        }
        self.tray(NIM_MODIFY);
        self.emit(ShellEvent::Paused(paused));
    }

    fn emit(&mut self, event: ShellEvent) {
        if catch_unwind(AssertUnwindSafe(|| (self.handler)(event))).is_err() {
            log::error!("shell event handler panicked on {event:?}");
        }
    }

    /// Shows the tray menu and returns the chosen command, if any.
    fn show_menu(&self) -> usize {
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return 0;
        };
        let pause = if self.paused {
            w!("Resume")
        } else {
            w!("Pause")
        };
        let mut pos = POINT::default();
        let cmd = unsafe {
            let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("Snippets…"));
            let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS, w!("Settings…"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_PAUSE, pause);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Quit"));
            let _ = GetCursorPos(&mut pos);
            // Required so the menu closes when clicking elsewhere.
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                pos.x,
                pos.y,
                None,
                self.hwnd,
                None,
            );
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            cmd
        };
        cmd.0 as usize
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut State;
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: set in Shell::new and cleared before the state is freed. Each branch takes
    // its own short-lived reference, and none is held across the modal menu loop.
    match msg {
        WM_HOTKEY if wparam.0 == HOTKEY_ID as usize => {
            unsafe { &mut *ptr }.emit(ShellEvent::Hotkey);
        }
        WM_TRAY if lparam.0 as u32 == WM_LBUTTONUP => {
            unsafe { &mut *ptr }.emit(ShellEvent::Open);
        }
        WM_TRAY if lparam.0 as u32 == WM_RBUTTONUP => {
            let cmd = unsafe { &*ptr }.show_menu();
            let state = unsafe { &mut *ptr };
            match cmd {
                MENU_OPEN => state.emit(ShellEvent::Open),
                MENU_SETTINGS => state.emit(ShellEvent::Settings),
                MENU_PAUSE => state.set_paused(!state.paused),
                // The icon stays: the user can still cancel quitting.
                MENU_QUIT => state.emit(ShellEvent::Quit),
                _ => {}
            }
        }
        // Explorer restarted: the tray icon is gone and must be added again.
        m if m == unsafe { &*ptr }.taskbar_created => unsafe { &*ptr }.tray(NIM_ADD),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

/// Ends the UI thread's message loop (posts `WM_QUIT`). Call it on the UI thread.
pub fn quit() {
    unsafe { PostQuitMessage(0) };
}
