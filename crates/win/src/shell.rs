//! The app's hidden window: global hotkey and tray icon.
//!
//! The window is never shown. It lives on the UI thread, whose message loop must run for
//! hotkey and tray messages to arrive (the UI toolkit's loop dispatches them).

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_NOSOUND, NIIF_RESPECT_QUIET_TIME, NIIF_USER,
    NIM_ADD, NIM_DELETE, NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyMenu, DestroyWindow, FindWindowW, GWLP_USERDATA, GetCursorPos, GetForegroundWindow,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowThreadProcessId, HICON, IDI_APPLICATION,
    IMAGE_ICON, KillTimer, LR_SHARED, LoadIconW, LoadImageW, MF_SEPARATOR, MF_STRING, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, WM_APP, WM_HOTKEY, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::apps::{ForegroundWatch, WindowApp, app_of};
use crate::{Hotkey, HotkeyScope, NAMES};

const HOTKEY_ID: i32 = 1;
const TRAY_ID: u32 = 1;
const WM_TRAY: u32 = WM_APP + 1;
/// Another window became active.
const WM_FOREGROUND: u32 = WM_APP + 2;
/// A Windows setting changed, maybe the taskbar's color.
const WM_SETTINGS: u32 = WM_APP + 3;
/// A [`Notifier`] has something to show.
const WM_NOTIFY_USER: u32 = WM_APP + 5;
/// Yadda was started again. Comes from another process, maybe of another version.
const WM_OPEN: u32 = WM_APP + 4;
/// Looks again at a Store app that was still starting.
const RECHECK_TIMER: usize = 1;
const RECHECK_MS: u32 = 200;
const MAX_RECHECKS: u8 = 15;
const MENU_OPEN: usize = 1;
const MENU_SETTINGS: usize = 2;
const MENU_PAUSE: usize = 3;
const MENU_QUIT: usize = 4;
const MENU_UPDATE: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellEvent {
    Hotkey,
    /// Open the main window (tray click, "Open Yadda" or starting Yadda again).
    Open,
    /// Open the main window on its settings page.
    Settings,
    /// Show the available update (a click on it in the menu, or on its notification).
    Update,
    Paused(bool),
    Quit,
}

/// The tray icons, as ids of icon resources in the exe.
#[derive(Debug, Clone, Copy)]
pub struct TrayIcons {
    pub on_dark: u16,
    pub on_light: u16,
}

struct State {
    hwnd: HWND,
    hotkey: Hotkey,
    hotkey_registered: bool,
    paused: bool,
    /// Given up while a new hotkey is recorded.
    suspended: bool,
    scope: HotkeyScope,
    /// Whether `scope` allows the active app.
    in_scope: bool,
    /// Only while `scope` limits the hotkey.
    watch: Option<ForegroundWatch>,
    rechecks: u8,
    tooltip: String,
    /// The version that the menu offers to update to.
    update: Option<String>,
    /// What a click on the last notification does.
    on_click: Option<ShellEvent>,
    notices: Notices,
    icons: TrayIcons,
    icon: HICON,
    taskbar_created: u32,
    handler: Box<dyn FnMut(ShellEvent)>,
}

/// Titles and texts of notifications to show.
type Notices = Arc<Mutex<Vec<(String, String)>>>;

/// Shows Windows notifications from any thread. A click on one does nothing.
pub struct Notifier {
    hwnd: isize, // As an integer, so it's Send.
    notices: Notices,
}

impl Notifier {
    pub fn notify(&self, title: &str, text: &str) {
        self.notices
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((title.to_owned(), text.to_owned()));
        let hwnd = HWND(self.hwnd as *mut c_void);
        let posted = unsafe { PostMessageW(Some(hwnd), WM_NOTIFY_USER, WPARAM(0), LPARAM(0)) };
        if let Err(e) = posted {
            log::warn!("couldn't ask for a notification: {e}");
        }
    }
}

/// Owns the hidden window, hotkey registration and tray icon. Not `Send`: keep it on the
/// thread that created it. Dropping it removes everything.
pub struct Shell {
    state: *mut State,
}

impl Shell {
    /// Creates the window and tray icon and registers the hotkey for the apps in `scope`.
    /// A hotkey that's taken by another app is logged, not fatal.
    pub fn new(
        hotkey: Hotkey,
        scope: HotkeyScope,
        tooltip: &str,
        icons: TrayIcons,
        handler: impl FnMut(ShellEvent) + 'static,
    ) -> Result<Self> {
        let instance = unsafe { GetModuleHandleW(None) }?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: NAMES.shell_class,
            ..Default::default()
        };
        // Fails harmlessly if the class already exists.
        unsafe { RegisterClassExW(&wc) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                NAMES.shell_class,
                w!("Yadda"),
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
        let state = Box::into_raw(Box::new(State {
            hwnd,
            hotkey,
            hotkey_registered: false,
            paused: false,
            suspended: false,
            scope: HotkeyScope::Everywhere,
            in_scope: true,
            watch: None,
            rechecks: 0,
            tooltip: tooltip.to_owned(),
            update: None,
            on_click: None,
            notices: Notices::default(),
            icons,
            icon: load_icon(icons),
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            handler: Box::new(handler),
        }));
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize) };
        // SAFETY: `state` was just created and is only used on this thread.
        let s = unsafe { &mut *state };
        s.set_scope(scope);
        s.tray(NIM_ADD);
        Ok(Self { state })
    }

    /// Replaces the hotkey. On failure (usually: another app owns that combination) the
    /// previous hotkey stays registered. While paused or in an app without the hotkey, it's
    /// only remembered.
    pub fn set_hotkey(&self, hotkey: Hotkey) -> Result<()> {
        // SAFETY: created in `new`, used only on this thread, and no other reference is
        // alive here (this isn't called from inside the window procedure).
        let s = unsafe { &mut *self.state };
        s.suspended = false;
        let previous = s.hotkey;
        s.unregister_hotkey();
        s.hotkey = hotkey;
        if let Err(e) = s.try_sync_hotkey() {
            s.hotkey = previous;
            s.sync_hotkey();
            return Err(e);
        }
        Ok(())
    }

    /// Changes which apps the hotkey works in.
    pub fn set_scope(&self, scope: HotkeyScope) {
        // SAFETY: as in `set_hotkey`.
        unsafe { &mut *self.state }.set_scope(scope);
    }

    /// Gives the hotkey back to other apps, so its keys can be pressed to record a new one.
    /// Undone by [`Self::resume_hotkey`] or a successful [`Self::set_hotkey`].
    pub fn suspend_hotkey(&self) {
        // SAFETY: as in `set_hotkey`.
        let s = unsafe { &mut *self.state };
        s.suspended = true;
        s.sync_hotkey();
    }

    pub fn resume_hotkey(&self) {
        // SAFETY: as in `set_hotkey`.
        let s = unsafe { &mut *self.state };
        s.suspended = false;
        s.sync_hotkey();
    }

    /// Offers an update to `version` in the tray menu, or none.
    pub fn set_update(&self, version: Option<&str>) {
        // SAFETY: as in `set_hotkey`.
        unsafe { &mut *self.state }.update = version.map(str::to_owned);
    }

    /// Shows a Windows notification. A click on it is `on_click`.
    pub fn notify(&self, title: &str, text: &str, on_click: ShellEvent) {
        // SAFETY: as in `set_hotkey`.
        unsafe { &mut *self.state }.notify(title, text, Some(on_click));
    }

    /// For showing notifications from other threads.
    pub fn notifier(&self) -> Notifier {
        // SAFETY: created in `new` and used only on this thread.
        let state = unsafe { &*self.state };
        Notifier {
            hwnd: state.hwnd.0 as isize,
            notices: state.notices.clone(),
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
    /// Registers the hotkey if it should work right now, or gives it back to other apps.
    fn try_sync_hotkey(&mut self) -> Result<()> {
        if self.paused || self.suspended || !self.in_scope {
            self.unregister_hotkey();
            return Ok(());
        }
        if self.hotkey_registered {
            return Ok(());
        }
        let h = self.hotkey;
        unsafe { RegisterHotKey(Some(self.hwnd), HOTKEY_ID, h.modifiers(), u32::from(h.vk)) }?;
        self.hotkey_registered = true;
        Ok(())
    }

    fn sync_hotkey(&mut self) {
        if let Err(e) = self.try_sync_hotkey() {
            log::error!(
                "couldn't register hotkey {} (taken by another app?): {e}",
                self.hotkey
            );
        }
    }

    fn set_scope(&mut self, scope: HotkeyScope) {
        if scope == HotkeyScope::Everywhere {
            self.watch = None;
        } else if self.watch.is_none() {
            match ForegroundWatch::new(self.hwnd, WM_FOREGROUND) {
                Ok(watch) => self.watch = Some(watch),
                Err(e) => {
                    log::error!("can't follow the active app; the hotkey works everywhere: {e}");
                    self.scope = HotkeyScope::Everywhere;
                    self.foreground_changed();
                    return;
                }
            }
        }
        self.scope = scope;
        self.foreground_changed();
    }

    fn foreground_changed(&mut self) {
        self.rechecks = 0;
        self.check_foreground();
    }

    /// Matches the hotkey to the active app.
    fn check_foreground(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), RECHECK_TIMER) };
        if self.scope == HotkeyScope::Everywhere {
            self.in_scope = true;
            self.sync_hotkey();
            return;
        }
        let foreground = unsafe { GetForegroundWindow() };
        // Nothing is active in the middle of a switch; that one is reported next.
        let app = if foreground.is_invalid() {
            WindowApp::Unknown
        } else {
            app_of(foreground)
        };
        self.in_scope = match &app {
            WindowApp::Ours => true,
            WindowApp::Exe(exe) => self.scope.allows(Some(exe)),
            WindowApp::Starting | WindowApp::Unknown => self.scope.allows(None),
        };
        if app == WindowApp::Starting && self.rechecks < MAX_RECHECKS {
            self.rechecks += 1;
            unsafe { SetTimer(Some(self.hwnd), RECHECK_TIMER, RECHECK_MS, None) };
        }
        self.sync_hotkey();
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
        copy_text(&mut data.szTip, &tip);
        data
    }

    fn tray(&self, message: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) {
        if !unsafe { Shell_NotifyIconW(message, &self.tray_data()) }.as_bool() {
            log::warn!("tray icon update failed ({message:?})");
        }
    }

    /// Shows a Windows notification, without a sound.
    fn notify(&mut self, title: &str, text: &str, on_click: Option<ShellEvent>) {
        self.on_click = on_click;
        let mut data = self.tray_data();
        data.uFlags |= NIF_INFO;
        data.dwInfoFlags = NIIF_USER | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
        copy_text(&mut data.szInfoTitle, title);
        copy_text(&mut data.szInfo, text);
        if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
            log::warn!("couldn't show a notification");
        }
    }

    fn show_notices(&mut self) {
        let notices =
            std::mem::take(&mut *self.notices.lock().unwrap_or_else(PoisonError::into_inner));
        for (title, text) in notices {
            self.notify(&title, &text, None);
        }
    }

    /// Matches the icon to the taskbar, which can turn light or dark at any time.
    fn update_icon(&mut self) {
        let icon = load_icon(self.icons);
        if icon != self.icon {
            self.icon = icon;
            self.tray(NIM_MODIFY);
        }
    }

    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        // Unregister while paused so the key combination goes back to other apps.
        self.sync_hotkey();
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
            if let Some(version) = &self.update {
                let text = HSTRING::from(format!("Update to {version}…"));
                let _ = AppendMenuW(menu, MF_STRING, MENU_UPDATE, &text);
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            }
            let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, w!("Open Yadda"));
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

/// Copies what fits, leaving the last one as the end.
fn copy_text<const N: usize>(to: &mut [u16; N], text: &str) {
    for (dst, src) in to.iter_mut().take(N - 1).zip(text.encode_utf16()) {
        *dst = src;
    }
}

/// The icon that shows on the taskbar as it is now. Shared, so it's never freed.
fn load_icon(icons: TrayIcons) -> HICON {
    let id = if taskbar_is_light() {
        icons.on_light
    } else {
        icons.on_dark
    };
    let icon = unsafe {
        GetModuleHandleW(None).and_then(|module| {
            LoadImageW(
                Some(module.into()),
                PCWSTR(usize::from(id) as *const u16),
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_SHARED,
            )
        })
    };
    match icon {
        Ok(icon) => HICON(icon.0),
        Err(e) => {
            log::warn!("couldn't load tray icon {id}: {e}");
            unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default()
        }
    }
}

/// Windows' own mode, which the taskbar follows; apps have a separate one.
fn taskbar_is_light() -> bool {
    let mut light = 0u32;
    let mut size = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        )
    };
    result.is_ok() && light != 0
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
        WM_FOREGROUND => unsafe { &mut *ptr }.foreground_changed(),
        WM_TIMER if wparam.0 == RECHECK_TIMER => unsafe { &mut *ptr }.check_foreground(),
        WM_TRAY if lparam.0 as u32 == WM_LBUTTONUP => {
            unsafe { &mut *ptr }.emit(ShellEvent::Open);
        }
        WM_TRAY if lparam.0 as u32 == NIN_BALLOONUSERCLICK => {
            let state = unsafe { &mut *ptr };
            if let Some(event) = state.on_click {
                state.emit(event);
            }
        }
        WM_TRAY if lparam.0 as u32 == WM_RBUTTONUP => {
            let cmd = unsafe { &*ptr }.show_menu();
            let state = unsafe { &mut *ptr };
            match cmd {
                MENU_OPEN => state.emit(ShellEvent::Open),
                MENU_SETTINGS => state.emit(ShellEvent::Settings),
                MENU_UPDATE => state.emit(ShellEvent::Update),
                MENU_PAUSE => state.set_paused(!state.paused),
                // The icon stays: the user can still cancel quitting.
                MENU_QUIT => state.emit(ShellEvent::Quit),
                _ => {}
            }
        }
        // Sent, so it can arrive while the state is in use. Handled once it isn't.
        WM_SETTINGCHANGE => {
            let _ = unsafe { PostMessageW(Some(hwnd), WM_SETTINGS, WPARAM(0), LPARAM(0)) };
        }
        WM_SETTINGS => unsafe { &mut *ptr }.update_icon(),
        WM_NOTIFY_USER => unsafe { &mut *ptr }.show_notices(),
        WM_OPEN => unsafe { &mut *ptr }.emit(ShellEvent::Open),
        // Explorer restarted: the tray icon is gone and must be added again.
        m if m == unsafe { &*ptr }.taskbar_created => unsafe { &*ptr }.tray(NIM_ADD),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

/// Asks the Yadda that's already running to open its main window.
pub fn open_running() -> Result<()> {
    unsafe {
        let hwnd = FindWindowW(NAMES.shell_class, None)?;
        let mut process = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut process));
        // The user just started us, so we may pass on the right to come to the front.
        if let Err(e) = AllowSetForegroundWindow(process) {
            log::warn!("the main window may open behind others: {e}");
        }
        PostMessageW(Some(hwnd), WM_OPEN, WPARAM(0), LPARAM(0))
    }
}

/// Ends the UI thread's message loop (posts `WM_QUIT`). Call it on the UI thread.
pub fn quit() {
    unsafe { PostQuitMessage(0) };
}
