//! Global hotkeys as text, e.g. `Ctrl+Shift+F10`, for settings.

use std::fmt;
use std::str::FromStr;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};

/// A global hotkey: modifiers plus a virtual-key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    pub vk: u16,
}

impl Hotkey {
    pub(crate) fn modifiers(self) -> HOT_KEY_MODIFIERS {
        let mut m = MOD_NOREPEAT;
        for (on, flag) in [
            (self.ctrl, MOD_CONTROL),
            (self.shift, MOD_SHIFT),
            (self.alt, MOD_ALT),
            (self.win, MOD_WIN),
        ] {
            if on {
                m |= flag;
            }
        }
        m
    }

    /// The combination being held down, for recording a hotkey while a key press is handled.
    /// `None` if the key isn't one that hotkeys support.
    pub fn pressed() -> Option<Self> {
        // The state as of the message being handled, on this thread.
        let down = |vk: u16| unsafe { GetKeyState(i32::from(vk)) } < 0;
        let vk = (0x30..=0x39)
            .chain(0x41..=0x5A)
            .chain(VK_F1..VK_F1 + 24)
            .chain(NAMED.iter().map(|&(_, vk)| vk))
            .find(|&vk| down(vk))?;
        Some(Self {
            ctrl: down(VK_CONTROL.0),
            shift: down(VK_SHIFT.0),
            alt: down(VK_MENU.0),
            win: down(VK_LWIN.0) || down(VK_RWIN.0),
            vk,
        })
    }

    /// Whether it can be registered without swallowing normal typing.
    pub fn check(self) -> Result<Self, HotkeyError> {
        let function_key = (VK_F1..VK_F1 + 24).contains(&self.vk);
        if self.ctrl || self.alt || self.win || function_key {
            Ok(self)
        } else {
            Err(HotkeyError::NeedsModifier)
        }
    }
}

/// Named keys besides letters, digits and F1–F24. Punctuation is left out: its virtual-key
/// codes depend on the keyboard layout.
const NAMED: &[(&str, u16)] = &[
    ("Space", 0x20),
    ("Enter", 0x0D),
    ("Tab", 0x09),
    ("Backspace", 0x08),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Home", 0x24),
    ("End", 0x23),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Pause", 0x13),
];

const VK_F1: u16 = 0x70;

fn key_from_name(name: &str) -> Option<u16> {
    let upper = name.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    if bytes.len() == 1 && bytes[0].is_ascii_alphanumeric() {
        // Letters and digits map to their ASCII codes.
        return Some(u16::from(bytes[0]));
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u16>().ok())
        && (1..=24).contains(&n)
    {
        return Some(VK_F1 + n - 1);
    }
    NAMED
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|&(_, vk)| vk)
}

fn key_name(vk: u16) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some(char::from(vk as u8).to_string()),
        v if (VK_F1..VK_F1 + 24).contains(&v) => Some(format!("F{}", v - VK_F1 + 1)),
        v => NAMED
            .iter()
            .find(|&&(_, code)| code == v)
            .map(|(n, _)| (*n).to_owned()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyError {
    Empty,
    UnknownKey(String),
    /// Two keys that aren't modifiers, e.g. `Ctrl+A+B`.
    TwoKeys,
    NoKey,
    /// A plain key (or Shift+key) would swallow normal typing. Function keys are allowed.
    NeedsModifier,
}

impl fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "enter a hotkey, e.g. Ctrl+Shift+Space"),
            Self::UnknownKey(k) => write!(f, "unknown key '{k}'"),
            Self::TwoKeys => write!(f, "use one key plus modifiers"),
            Self::NoKey => write!(f, "add a key after the modifiers"),
            Self::NeedsModifier => write!(f, "add Ctrl, Alt or Win (or use a function key)"),
        }
    }
}

impl std::error::Error for HotkeyError {}

impl FromStr for Hotkey {
    type Err = HotkeyError;

    /// Parses `Ctrl+Shift+F10`. Case-insensitive; spaces around `+` are ignored.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.trim().is_empty() {
            return Err(HotkeyError::Empty);
        }
        let mut hk = Hotkey {
            ctrl: false,
            shift: false,
            alt: false,
            win: false,
            vk: 0,
        };
        for part in s.split('+').map(str::trim) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => hk.ctrl = true,
                "shift" => hk.shift = true,
                "alt" => hk.alt = true,
                "win" | "super" | "meta" => hk.win = true,
                _ => {
                    let vk = key_from_name(part)
                        .ok_or_else(|| HotkeyError::UnknownKey(part.to_owned()))?;
                    if hk.vk != 0 {
                        return Err(HotkeyError::TwoKeys);
                    }
                    hk.vk = vk;
                }
            }
        }
        if hk.vk == 0 {
            return Err(HotkeyError::NoKey);
        }
        hk.check()
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [
            (self.ctrl, "Ctrl+"),
            (self.shift, "Shift+"),
            (self.alt, "Alt+"),
            (self.win, "Win+"),
        ] {
            if on {
                f.write_str(name)?;
            }
        }
        match key_name(self.vk) {
            Some(name) => f.write_str(&name),
            None => write!(f, "0x{:02X}", self.vk),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats() {
        let hk: Hotkey = "ctrl + shift+f10".parse().unwrap();
        assert_eq!(
            hk,
            Hotkey {
                ctrl: true,
                shift: true,
                alt: false,
                win: false,
                vk: 0x79
            }
        );
        assert_eq!(hk.to_string(), "Ctrl+Shift+F10");
        for s in [
            "Alt+Space",
            "Shift+Win+S",
            "Ctrl+Alt+9",
            "F13",
            "Ctrl+PageDown",
        ] {
            assert_eq!(s.parse::<Hotkey>().unwrap().to_string(), s);
        }
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!("".parse::<Hotkey>(), Err(HotkeyError::Empty));
        assert_eq!("Ctrl+Shift".parse::<Hotkey>(), Err(HotkeyError::NoKey));
        assert_eq!("Ctrl+A+B".parse::<Hotkey>(), Err(HotkeyError::TwoKeys));
        assert_eq!("Shift+A".parse::<Hotkey>(), Err(HotkeyError::NeedsModifier));
        assert_eq!("A".parse::<Hotkey>(), Err(HotkeyError::NeedsModifier));
        assert_eq!(
            "Ctrl+Foo".parse::<Hotkey>(),
            Err(HotkeyError::UnknownKey("Foo".into()))
        );
        assert_eq!(
            "Ctrl+F25".parse::<Hotkey>(),
            Err(HotkeyError::UnknownKey("F25".into()))
        );
    }
}
