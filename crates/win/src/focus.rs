use std::ffi::c_void;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcess, GetCurrentThreadId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow, SW_RESTORE,
    SetForegroundWindow, ShowWindow,
};

use crate::InjectError;

/// The window to insert into. Capture it with [`Target::foreground`] *before* showing any of
/// our own windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Target(isize); // HWND as an integer, so it's Send.

impl Target {
    pub fn foreground() -> Option<Self> {
        let hwnd = unsafe { GetForegroundWindow() };
        (!hwnd.is_invalid()).then_some(Self(hwnd.0 as isize))
    }

    pub(crate) fn hwnd(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    pub fn is_alive(self) -> bool {
        unsafe { IsWindow(Some(self.hwnd())) }.as_bool()
    }

    pub fn is_foreground(self) -> bool {
        (unsafe { GetForegroundWindow() }) == self.hwnd()
    }

    /// Brings the window back to the foreground and waits until it is.
    pub fn activate(self, timeout: Duration) -> Result<(), InjectError> {
        if self.is_foreground() {
            return Ok(());
        }
        if !self.is_alive() {
            return Err(InjectError::TargetGone);
        }
        let hwnd = self.hwnd();
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            if !SetForegroundWindow(hwnd).as_bool() {
                // Attaching to the foreground thread's input lifts the foreground lock.
                let current = GetCurrentThreadId();
                let fg_thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
                let attached = fg_thread != 0
                    && fg_thread != current
                    && AttachThreadInput(current, fg_thread, true).as_bool();
                let _ = SetForegroundWindow(hwnd);
                if attached {
                    let _ = AttachThreadInput(current, fg_thread, false);
                }
            }
        }
        let start = Instant::now();
        while !self.is_foreground() {
            if start.elapsed() > timeout {
                return Err(InjectError::FocusFailed);
            }
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    /// True if the window belongs to an elevated process and we aren't elevated, so UIPI
    /// will block our input. Unknown counts as false.
    pub fn is_elevated_above_us(self) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(self.hwnd(), Some(&mut pid)) };
        if pid == 0 {
            return false;
        }
        let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return false;
        };
        let target = is_elevated(process);
        let _ = unsafe { CloseHandle(process) };
        target == Some(true) && is_elevated(unsafe { GetCurrentProcess() }) == Some(false)
    }
}

fn is_elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    let mut elevation = TOKEN_ELEVATION::default();
    let mut len = 0;
    let result = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    };
    let _ = unsafe { CloseHandle(token) };
    result.ok()?;
    Some(elevation.TokenIsElevated != 0)
}
