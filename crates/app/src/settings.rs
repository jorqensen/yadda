//! User settings, stored as `settings.json` in the data dir.

use serde::{Deserialize, Serialize};
use snippets_win::{Hotkey, Options, Strategy};

/// Deliberately obscure while in development; the real default is decided before release.
pub const DEFAULT_HOTKEY: Hotkey = Hotkey {
    ctrl: true,
    shift: true,
    alt: false,
    win: false,
    vk: 0x79, // VK_F10
};

/// Name of the "Start with Windows" entry in the Run key.
pub const AUTOSTART_NAME: &str = "snippets-rust";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Text form, e.g. `Ctrl+Shift+F10`, so the file stays readable and hand-editable.
    pub hotkey: String,
    pub theme: ThemePref,
    pub insert_method: InsertMethod,
    pub start_with_windows: bool,
    /// The language last picked for a snippet with translations; preferred from then on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preferred_language: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.to_string(),
            theme: ThemePref::System,
            insert_method: InsertMethod::Paste,
            start_with_windows: false,
            preferred_language: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InsertMethod {
    /// Clipboard + Ctrl+V, then restore the clipboard.
    Paste,
    /// Unicode key events.
    Type,
    /// Type short snippets, paste long ones.
    Auto,
}

impl Settings {
    /// The configured hotkey, or the default if the stored text doesn't parse.
    pub fn hotkey(&self) -> Hotkey {
        self.hotkey.parse().unwrap_or_else(|e| {
            log::warn!(
                "invalid hotkey '{}' in settings ({e}); using the default",
                self.hotkey
            );
            DEFAULT_HOTKEY
        })
    }

    pub fn insert_options(&self) -> Options {
        let strategy = match self.insert_method {
            InsertMethod::Paste => Strategy::Clipboard,
            InsertMethod::Type => Strategy::Type,
            InsertMethod::Auto => Strategy::Auto,
        };
        Options {
            strategy,
            ..Options::default()
        }
    }
}

/// Writes or removes the Run entry to match `enabled`, pointing at the current exe.
pub fn apply_autostart(enabled: bool) {
    let command = if enabled {
        match std::env::current_exe() {
            Ok(exe) => Some(format!("\"{}\"", exe.display())),
            Err(e) => {
                log::error!("couldn't find our own exe for autostart: {e}");
                return;
            }
        }
    } else {
        None
    };
    if let Err(e) = snippets_win::set_autostart(AUTOSTART_NAME, command.as_deref()) {
        log::error!("couldn't update autostart: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults() {
        let s: Settings = serde_json::from_str(r#"{ "theme": "dark" }"#).unwrap();
        assert_eq!(s.theme, ThemePref::Dark);
        assert_eq!(s.hotkey, "Ctrl+Shift+F10");
        assert_eq!(s.insert_method, InsertMethod::Paste);
    }

    #[test]
    fn bad_hotkey_falls_back() {
        let s = Settings {
            hotkey: "nope".into(),
            ..Settings::default()
        };
        assert_eq!(s.hotkey(), DEFAULT_HOTKEY);
    }
}
