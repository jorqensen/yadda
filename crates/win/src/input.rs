//! SendInput helpers. Every event we send carries [`INJECTED_TAG`].

use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW,
    SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT,
    VK_TAB, VK_V,
};

use crate::InjectError;

/// `dwExtraInfo` on every event we inject, so a keyboard hook can skip them.
pub const INJECTED_TAG: usize = 0x534E_4950; // "SNIP"

fn event(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INJECTED_TAG,
            },
        },
    }
}

/// Down and up events for a virtual key, with its scan code.
fn tap(vk: VIRTUAL_KEY) -> [INPUT; 2] {
    let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    let extended = if vk == VK_LEFT {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    [
        event(vk, scan, extended),
        event(vk, scan, extended | KEYEVENTF_KEYUP),
    ]
}

pub(crate) fn ctrl_v() -> Vec<INPUT> {
    let [ctrl_down, ctrl_up] = tap(VK_CONTROL);
    let [v_down, v_up] = tap(VK_V);
    vec![ctrl_down, v_down, v_up, ctrl_up]
}

pub(crate) fn left(times: usize) -> Vec<INPUT> {
    (0..times).flat_map(|_| tap(VK_LEFT)).collect()
}

/// Events that type `text`. Newlines and tabs are sent as Enter and Tab, which apps handle
/// more reliably than the Unicode characters.
pub(crate) fn typing(text: &str) -> Vec<INPUT> {
    let mut inputs = Vec::with_capacity(text.len() * 2);
    let mut prev = None;
    for c in text.chars() {
        match c {
            '\n' if prev == Some('\r') => {}
            '\n' | '\r' => inputs.extend(tap(VK_RETURN)),
            '\t' => inputs.extend(tap(VK_TAB)),
            c => {
                let mut buf = [0; 2];
                for &unit in c.encode_utf16(&mut buf).iter() {
                    inputs.push(event(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE));
                    inputs.push(event(
                        VIRTUAL_KEY(0),
                        unit,
                        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    ));
                }
            }
        }
        prev = Some(c);
    }
    inputs
}

pub(crate) fn send(inputs: &[INPUT]) -> Result<(), InjectError> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(InjectError::Blocked)
    }
}

/// Waits until Shift, Ctrl, Alt and Win are released (e.g. from the hotkey that triggered
/// us), so they don't combine with the keys we send. Returns false on timeout.
pub(crate) fn wait_for_modifiers_released(timeout: Duration) -> bool {
    let start = Instant::now();
    loop {
        let held = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
            .iter()
            .any(|vk| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0);
        if !held {
            return true;
        }
        if start.elapsed() > timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(inputs: &[INPUT]) -> Vec<(u16, u16, bool)> {
        inputs
            .iter()
            .map(|i| {
                let ki = unsafe { i.Anonymous.ki };
                (ki.wVk.0, ki.wScan, ki.dwFlags.contains(KEYEVENTF_KEYUP))
            })
            .collect()
    }

    #[test]
    fn typing_sends_unicode_pairs() {
        let k = keys(&typing("aø"));
        assert_eq!(
            k,
            [
                (0, 0x61, false),
                (0, 0x61, true),
                (0, 0xF8, false),
                (0, 0xF8, true)
            ]
        );
    }

    #[test]
    fn typing_splits_surrogates() {
        let k = keys(&typing("😀"));
        assert_eq!(k.len(), 4);
        assert_eq!(k[0].1, 0xD83D);
        assert_eq!(k[2].1, 0xDE00);
    }

    #[test]
    fn typing_newlines_and_tabs() {
        let vks: Vec<u16> = keys(&typing("a\r\nb\nc\rd\te"))
            .iter()
            .filter(|k| !k.2)
            .map(|k| k.0)
            .collect();
        let (ret, tab) = (VK_RETURN.0, VK_TAB.0);
        assert_eq!(vks, [0, ret, 0, ret, 0, ret, 0, tab, 0]);
    }

    #[test]
    fn every_event_is_tagged() {
        let mut all = typing("x\n");
        all.extend(ctrl_v());
        all.extend(left(2));
        assert!(
            all.iter()
                .all(|i| unsafe { i.Anonymous.ki }.dwExtraInfo == INJECTED_TAG)
        );
    }
}
