//! The connected screens.

use std::ffi::c_void;

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    EDD_GET_DEVICE_INTERFACE_NAME, MONITORINFOF_PRIMARY,
};
use windows::core::{BOOL, PCWSTR};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// Stays the same when the screen is plugged in again.
    pub id: String,
    /// As in Windows' settings, e.g. `DELL U2720Q`. Screens of the same model are numbered.
    pub name: String,
    /// Windows' number for it, as in `DISPLAY2`.
    number: u32,
    pub main: bool,
}

/// The connected screens, by number.
pub fn screens() -> Vec<Screen> {
    let mut screens: Vec<Screen> = monitors().into_iter().filter_map(screen).collect();
    screens.sort_by_key(|s| s.number);
    let names = model_names();
    for screen in &mut screens {
        if let Some((_, name)) = names
            .iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(&screen.id))
        {
            screen.name = name.clone();
        }
    }
    number_duplicates(&mut screens);
    screens
}

fn number_duplicates(screens: &mut [Screen]) {
    let names: Vec<String> = screens.iter().map(|s| s.name.clone()).collect();
    for screen in screens {
        if names.iter().filter(|name| **name == screen.name).count() > 1 {
            screen.name = format!("{} ({})", screen.name, screen.number);
        }
    }
}

/// The model of each connected screen, by [`Screen::id`]. Left out if it doesn't report one.
fn model_names() -> Vec<(String, String)> {
    let (mut path_count, mut mode_count) = (0, 0);
    let flags = QDC_ONLY_ACTIVE_PATHS;
    let mut result =
        unsafe { GetDisplayConfigBufferSizes(flags, &mut path_count, &mut mode_count) };
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    if result == ERROR_SUCCESS {
        result = unsafe {
            QueryDisplayConfig(
                flags,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
    }
    if result != ERROR_SUCCESS {
        log::warn!("couldn't read the names of the screens: {result:?}");
        return Vec::new();
    }
    paths.truncate(path_count as usize);
    paths
        .iter()
        .filter_map(|path| {
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            // SAFETY: the request starts with its header, whose size covers all of it.
            let result = unsafe { DisplayConfigGetDeviceInfo((&raw mut target).cast()) };
            if result != 0 {
                return None;
            }
            let mut name = text(&target.monitorFriendlyDeviceName).trim().to_owned();
            if name.is_empty() {
                // Laptop screens rarely have a name.
                if target.outputTechnology != DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL {
                    return None;
                }
                name = "Built-in screen".to_owned();
            }
            Some((text(&target.monitorDevicePath), name))
        })
        .collect()
}

pub(crate) struct Area {
    pub full: RECT,
    /// Without the taskbar.
    pub work: RECT,
    pub scale: f32,
}

pub(crate) fn area(monitor: HMONITOR) -> Option<Area> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let (mut dpi, mut dpi_y) = (96, 96);
    if let Err(e) = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) } {
        log::warn!("couldn't read the scale of a screen: {e}");
    }
    Some(Area {
        full: info.rcMonitor,
        work: info.rcWork,
        scale: dpi as f32 / 96.,
    })
}

pub(crate) fn main_monitor() -> HMONITOR {
    unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }
}

/// The screen with this [`Screen::id`], if it's connected.
pub(crate) fn find_monitor(id: &str) -> Option<HMONITOR> {
    monitors()
        .into_iter()
        .find(|&m| screen(m).is_some_and(|s| s.id == id))
}

pub(crate) fn screen(monitor: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: MONITORINFOEXW starts with a MONITORINFO, and cbSize says which one this is.
    if !unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) }.as_bool() {
        return None;
    }
    // Such as \\.\DISPLAY2, which can go to another screen when they're plugged in again.
    let name = text(&info.szDevice);
    let mut device = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    let found = unsafe {
        EnumDisplayDevicesW(
            PCWSTR(info.szDevice.as_ptr()),
            0,
            &mut device,
            EDD_GET_DEVICE_INTERFACE_NAME,
        )
    };
    let id = text(&device.DeviceID);
    let digits = name.trim_start_matches(|c: char| !c.is_ascii_digit());
    let number = digits.parse().unwrap_or(0);
    Some(Screen {
        name: format!("Screen {number}"),
        number,
        id: if found.as_bool() && !id.is_empty() {
            id
        } else {
            name
        },
        main: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}

fn monitors() -> Vec<HMONITOR> {
    extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, lparam: LPARAM) -> BOOL {
        // SAFETY: the vector below, which outlives the enumeration.
        let monitors = unsafe { &mut *(lparam.0 as *mut c_void).cast::<Vec<HMONITOR>>() };
        monitors.push(m);
        true.into()
    }
    let mut monitors: Vec<HMONITOR> = Vec::new();
    let lparam = LPARAM(&raw mut monitors as isize);
    if !unsafe { EnumDisplayMonitors(None, None, Some(collect), lparam) }.as_bool() {
        log::warn!("couldn't list the screens");
    }
    monitors
}

/// Up to the first NUL.
fn text(utf16: &[u16]) -> String {
    let len = utf16.iter().position(|&c| c == 0).unwrap_or(utf16.len());
    String::from_utf16_lossy(&utf16[..len])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_screens_of_the_same_model() {
        let screen = |number: u32, name: &str| Screen {
            id: number.to_string(),
            name: name.to_owned(),
            number,
            main: number == 1,
        };
        let mut screens = [screen(1, "DELL"), screen(2, "LG"), screen(3, "DELL")];
        number_duplicates(&mut screens);
        assert_eq!(screens.map(|s| s.name), ["DELL (1)", "LG", "DELL (3)"]);
    }

    #[test]
    #[ignore = "prints the connected screens"]
    fn lists_screens() {
        println!("{:#?}", screens());
    }
}
