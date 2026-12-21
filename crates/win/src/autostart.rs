//! "Start with Windows" through the per-user Run key. No admin rights needed.

use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, Result, w};

const RUN_KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

/// Adds (`command` is `Some`) or removes the Run entry called `name`. Removing an entry
/// that doesn't exist succeeds.
pub fn set_autostart(name: &str, command: Option<&str>) -> Result<()> {
    let name = HSTRING::from(name);
    match command {
        Some(command) => {
            let data: Vec<u16> = command.encode_utf16().chain([0]).collect();
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    RUN_KEY,
                    &name,
                    REG_SZ.0,
                    Some(data.as_ptr().cast()),
                    (data.len() * 2) as u32,
                )
            }
            .ok()
        }
        None => {
            let err = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, &name) };
            if err == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                err.ok()
            }
        }
    }
}
