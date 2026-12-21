use snippets_core::{Date, DateTime};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// The current local date and time.
pub fn local_now() -> Option<DateTime> {
    let t = unsafe { GetLocalTime() };
    let date = Date::new(i32::from(t.wYear), t.wMonth as u8, t.wDay as u8)?;
    DateTime::new(date, t.wHour as u8, t.wMinute as u8, t.wSecond as u8)
}
