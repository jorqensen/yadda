//! Which app a window belongs to, and noticing when another one becomes active. Used to limit
//! the hotkey to some apps, and to hide the edge tab.

use std::cell::RefCell;
use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, EnumChildWindows, EnumWindows, GWL_EXSTYLE, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
    WINEVENT_OUTOFCONTEXT, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, Error, PWSTR, Result};

/// Owns the windows of Store apps, whose own process only has a child window in them.
const FRAME_HOST: &str = "ApplicationFrameHost.exe";

/// The apps the hotkey works in, by exe name (`chrome.exe`). It always works in our own windows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum HotkeyScope {
    #[default]
    Everywhere,
    Only(Vec<String>),
    Except(Vec<String>),
}

impl HotkeyScope {
    /// `exe` is `None` for an app that can't be identified, which counts as not listed.
    pub(crate) fn allows(&self, exe: Option<&str>) -> bool {
        let listed = |apps: &[String]| {
            exe.is_some_and(|exe| apps.iter().any(|app| app.eq_ignore_ascii_case(exe)))
        };
        match self {
            Self::Everywhere => true,
            Self::Only(apps) => listed(apps),
            Self::Except(apps) => !listed(apps),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WindowApp {
    Ours,
    Exe(String),
    /// A Store app whose own window isn't in its frame yet. Ask again shortly.
    Starting,
    Unknown,
}

pub(crate) fn app_of(hwnd: HWND) -> WindowApp {
    let pid = process_of(hwnd);
    if pid == unsafe { GetCurrentProcessId() } {
        return WindowApp::Ours;
    }
    let Some(exe) = exe_name(pid) else {
        return WindowApp::Unknown;
    };
    if !exe.eq_ignore_ascii_case(FRAME_HOST) {
        return WindowApp::Exe(exe);
    }
    match hosted_process(hwnd, pid) {
        Some(pid) => exe_name(pid).map_or(WindowApp::Unknown, WindowApp::Exe),
        None => WindowApp::Starting,
    }
}

/// All top-level windows, from front to back.
pub(crate) fn top_level_windows() -> Vec<HWND> {
    extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: the vector below, which outlives the enumeration.
        let windows = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        windows.push(hwnd);
        true.into()
    }
    let mut windows: Vec<HWND> = Vec::new();
    if let Err(e) = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut windows as isize)) } {
        log::warn!("couldn't list the open windows: {e}");
    }
    windows
}

/// The exe names of the apps with a window open, sorted, without our own.
pub fn running_apps() -> Vec<String> {
    let mut apps: Vec<String> = top_level_windows()
        .into_iter()
        .filter(|&hwnd| is_app_window(hwnd))
        .filter_map(|hwnd| match app_of(hwnd) {
            WindowApp::Exe(exe) => Some(exe),
            _ => None,
        })
        .collect();
    apps.sort_by_key(|app| app.to_ascii_lowercase());
    apps.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    apps
}

fn is_app_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
    }
    !is_cloaked(hwnd)
}

/// Whether Windows hides a window that counts as visible, as Store apps keep some.
pub(crate) fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let result = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
    result.is_ok() && cloaked != 0
}

fn process_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

/// The process of the first child window that isn't the frame's own.
fn hosted_process(frame: HWND, frame_pid: u32) -> Option<u32> {
    struct Search {
        frame_pid: u32,
        found: Option<u32>,
    }
    extern "system" fn check(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: the struct below, which outlives the enumeration.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let pid = process_of(hwnd);
        if pid != 0 && pid != search.frame_pid {
            search.found = Some(pid);
        }
        search.found.is_none().into()
    }
    let mut search = Search {
        frame_pid,
        found: None,
    };
    let _ = unsafe { EnumChildWindows(Some(frame), Some(check), LPARAM(&raw mut search as isize)) };
    search.found
}

fn exe_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let result = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        )
    };
    let _ = unsafe { CloseHandle(process) };
    result.ok()?;
    let path = String::from_utf16_lossy(path.get(..len as usize)?);
    path.rsplit('\\').next().map(str::to_owned)
}

thread_local! {
    /// Where the event callback, which gets no data of ours, posts to: window and message, by
    /// the hook that called it.
    static NOTIFY: RefCell<Vec<(HWINEVENTHOOK, HWND, u32)>> = const { RefCell::new(Vec::new()) };
}

/// Posts a message to a window whenever another window becomes active. This reports window
/// switches only, never input. Its thread needs a message loop.
pub(crate) struct ForegroundWatch(HWINEVENTHOOK);

impl ForegroundWatch {
    pub fn new(hwnd: HWND, message: u32) -> Result<Self> {
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(foreground_changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_invalid() {
            return Err(Error::from_thread());
        }
        NOTIFY.with_borrow_mut(|n| n.push((hook, hwnd, message)));
        Ok(Self(hook))
    }
}

impl Drop for ForegroundWatch {
    fn drop(&mut self) {
        NOTIFY.with_borrow_mut(|n| n.retain(|(hook, ..)| *hook != self.0));
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}

/// Only posts: this can run in the middle of other window calls on the thread.
extern "system" fn foreground_changed(
    hook: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let target = NOTIFY.with_borrow(|n| n.iter().find(|(h, ..)| *h == hook).copied());
    if let Some((_, hwnd, message)) = target {
        let _ = unsafe { PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_matches_exe_names() {
        let apps = vec!["chrome.exe".to_owned(), "Notepad.exe".to_owned()];
        let only = HotkeyScope::Only(apps.clone());
        assert!(only.allows(Some("Chrome.exe")));
        assert!(!only.allows(Some("WindowsTerminal.exe")));
        assert!(!only.allows(None));
        let except = HotkeyScope::Except(apps);
        assert!(!except.allows(Some("notepad.exe")));
        assert!(except.allows(Some("WindowsTerminal.exe")));
        assert!(except.allows(None));
        assert!(HotkeyScope::Everywhere.allows(None));
    }

    #[test]
    fn finds_exe_name() {
        let exe = exe_name(std::process::id()).unwrap();
        let path = std::env::current_exe().unwrap();
        assert_eq!(exe, path.file_name().unwrap().to_string_lossy());
        assert_eq!(exe_name(0), None);
    }
}
