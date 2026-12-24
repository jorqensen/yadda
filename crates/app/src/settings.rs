//! User settings, stored as `settings.json` in the data dir.

use serde::{Deserialize, Serialize};
use snippets_win::{Hotkey, HotkeyScope, Options, Strategy};

use crate::ui::palette::DEFAULT;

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
    pub hotkey_mode: HotkeyMode,
    /// The apps for each `hotkey_mode`, by exe name, e.g. `chrome.exe`.
    pub hotkey_only_in: Vec<String>,
    pub hotkey_except_in: Vec<String>,
    /// Light or dark; which themes those are is set below.
    pub theme: ThemePref,
    /// Ids from `ui::palette`. An unknown one means the default.
    pub light_theme: String,
    pub dark_theme: String,
    pub accent: Accent,
    /// A font family; `None` is the Windows one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    pub text_size: TextSize,
    pub animations: Animations,
    pub library_view: LibraryView,
    pub search_position: SearchPosition,
    /// How many snippets the search lists.
    pub search_results: usize,
    /// Whether the search shows the start of each snippet's text.
    pub search_shows_text: bool,
    pub form_position: FormPosition,
    /// Whether the form stays above other windows while the user works in them.
    pub form_always_on_top: bool,
    pub insert_method: InsertMethod,
    pub start_with_windows: bool,
    /// The language last picked when inserting; preselected the next time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preferred_language: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.to_string(),
            hotkey_mode: HotkeyMode::Everywhere,
            hotkey_only_in: Vec::new(),
            hotkey_except_in: Vec::new(),
            theme: ThemePref::System,
            light_theme: DEFAULT.to_owned(),
            dark_theme: DEFAULT.to_owned(),
            accent: Accent::Theme,
            font: None,
            text_size: TextSize::Default,
            animations: Animations::System,
            library_view: LibraryView::Grid,
            search_position: SearchPosition::Center,
            search_results: 6,
            search_shows_text: true,
            form_position: FormPosition::Center,
            form_always_on_top: false,
            insert_method: InsertMethod::Paste,
            start_with_windows: false,
            preferred_language: None,
        }
    }
}

/// Where the hotkey works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HotkeyMode {
    Everywhere,
    /// Only while one of the listed apps is active.
    Only,
    /// Everywhere but in the listed apps.
    Except,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    System,
    Light,
    Dark,
}

/// The highlight color. Each theme has its own shade of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    /// The theme's own.
    Theme,
    Blue,
    Cyan,
    Green,
    Yellow,
    Red,
    Purple,
}

impl Accent {
    pub const ALL: [Self; 7] = [
        Self::Theme,
        Self::Blue,
        Self::Cyan,
        Self::Green,
        Self::Yellow,
        Self::Red,
        Self::Purple,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSize {
    Small,
    Default,
    Large,
}

impl TextSize {
    /// The base font size in logical pixels. Everything sized in rems follows it.
    pub fn px(self) -> f32 {
        match self {
            Self::Small => 14.,
            Self::Default => 16.,
            Self::Large => 18.,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Animations {
    /// Windows' "Animation effects" setting.
    System,
    On,
    Off,
}

/// How the main window shows folders and snippets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LibraryView {
    Grid,
    /// One per line.
    List,
}

/// Where the search opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchPosition {
    Center,
    Caret,
    Mouse,
}

/// Where the form opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormPosition {
    /// Centered on where the search was.
    Center,
    Caret,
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

    pub fn hotkey_scope(&self) -> HotkeyScope {
        match self.hotkey_mode {
            HotkeyMode::Everywhere => HotkeyScope::Everywhere,
            HotkeyMode::Only => HotkeyScope::Only(self.hotkey_only_in.clone()),
            HotkeyMode::Except => HotkeyScope::Except(self.hotkey_except_in.clone()),
        }
    }

    /// The apps for the current mode.
    pub fn hotkey_apps(&self) -> &[String] {
        match self.hotkey_mode {
            HotkeyMode::Everywhere => &[],
            HotkeyMode::Only => &self.hotkey_only_in,
            HotkeyMode::Except => &self.hotkey_except_in,
        }
    }

    pub fn hotkey_apps_mut(&mut self) -> Option<&mut Vec<String>> {
        match self.hotkey_mode {
            HotkeyMode::Everywhere => None,
            HotkeyMode::Only => Some(&mut self.hotkey_only_in),
            HotkeyMode::Except => Some(&mut self.hotkey_except_in),
        }
    }

    /// The number of results, kept to what fits on a screen if the file was edited by hand.
    pub fn search_results(&self) -> usize {
        self.search_results.clamp(1, 12)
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
        assert_eq!(s.hotkey_scope(), HotkeyScope::Everywhere);
        assert_eq!(s.insert_method, InsertMethod::Paste);
        assert_eq!(s.dark_theme, DEFAULT);
        assert_eq!(s.search_results(), 6);
        assert!(s.search_shows_text);
        assert_eq!(s.form_position, FormPosition::Center);
        assert!(!s.form_always_on_top);
        assert_eq!(s.library_view, LibraryView::Grid);
    }

    #[test]
    fn hotkey_modes_have_their_own_apps() {
        let mut s = Settings::default();
        assert!(s.hotkey_apps_mut().is_none());
        s.hotkey_mode = HotkeyMode::Only;
        s.hotkey_apps_mut().unwrap().push("chrome.exe".into());
        assert_eq!(
            s.hotkey_scope(),
            HotkeyScope::Only(vec!["chrome.exe".into()])
        );
        s.hotkey_mode = HotkeyMode::Except;
        assert!(s.hotkey_apps().is_empty());
        assert_eq!(s.hotkey_scope(), HotkeyScope::Except(Vec::new()));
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
