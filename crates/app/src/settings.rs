//! User settings, stored as `settings.json` in the data dir.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use yadda_win::{Edge, Hotkey, HotkeyScope, Options, Strategy, TabPlace, TabShape, TabSpot};

use crate::backup::Place;
use crate::mcp::TOOLS;
use crate::ui::palette::DEFAULT;

/// Obscure, so it's unlikely to clash with another app. Not a letter: Ctrl+Alt is AltGr, which
/// types characters with those on many keyboards.
pub const DEFAULT_HOTKEY: Hotkey = Hotkey {
    ctrl: true,
    shift: true,
    alt: true,
    win: false,
    vk: 0x20, // VK_SPACE
};

/// Name of the "Start with Windows" entry in the Run key.
pub const AUTOSTART_NAME: &str = "Yadda";
/// From before the app was called Yadda.
const OLD_AUTOSTART_NAME: &str = "snippets-rust";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Text form, e.g. `Ctrl+Shift+F10`, so the file stays readable and hand-editable.
    pub hotkey: String,
    pub hotkey_mode: HotkeyMode,
    /// The apps for each `hotkey_mode`, by exe name, e.g. `chrome.exe`.
    pub hotkey_only_in: Vec<String>,
    pub hotkey_except_in: Vec<String>,
    /// Whether a tab on the screen edge opens the search on a click.
    pub edge_tab: bool,
    pub edge_tab_look: TabLook,
    pub edge_tab_edge: TabEdge,
    /// How far along the edge, from 0 to 1000 from its left or top end. The ends are corners.
    pub edge_tab_along: u16,
    /// A `yadda_win::Screen` id; `None` is the main screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_tab_screen: Option<String>,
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
    pub form_position: FormPosition,
    /// Whether the form stays above other windows while the user works in them.
    pub form_always_on_top: bool,
    pub insert_method: InsertMethod,
    pub start_with_windows: bool,
    /// Whether to look for a newer version every day.
    pub check_for_updates: bool,
    /// The version the user was last notified of, so it's only once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notified_update: Option<String>,
    /// The language last picked when inserting; preselected the next time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preferred_language: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub backup_places: Vec<Place>,
    /// Whether AI apps can connect.
    pub ai: bool,
    /// The ids of the tools they may use, from `mcp::TOOLS`.
    pub ai_tools: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.to_string(),
            hotkey_mode: HotkeyMode::Everywhere,
            hotkey_only_in: Vec::new(),
            hotkey_except_in: Vec::new(),
            edge_tab: false,
            edge_tab_look: TabLook::Bookmark,
            edge_tab_edge: TabEdge::Right,
            edge_tab_along: 500,
            edge_tab_screen: None,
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
            form_position: FormPosition::Center,
            form_always_on_top: false,
            insert_method: InsertMethod::Paste,
            start_with_windows: false,
            check_for_updates: true,
            notified_update: None,
            preferred_language: None,
            backup_places: Vec::new(),
            ai: false,
            ai_tools: TOOLS
                .iter()
                .filter(|t| !t.changes)
                .map(|t| t.id.to_owned())
                .collect(),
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

/// What the tab on the screen edge looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabLook {
    Bookmark,
    Button,
}

impl TabLook {
    pub fn shape(self) -> TabShape {
        match self {
            Self::Bookmark => TabShape::Bookmark,
            Self::Button => TabShape::Button,
        }
    }
}

/// The screen edge the tab is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabEdge {
    Left,
    Top,
    Right,
    Bottom,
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

/// Whether `value` is one that the setting `key` can have.
fn is_valid(key: &str, value: &Value) -> bool {
    let only_this = Map::from_iter([(key.to_owned(), value.clone())]);
    serde_json::from_value::<Settings>(only_this.into()).is_ok()
}

impl Settings {
    /// Reads each setting on its own: one with a value we don't know, e.g. from a newer Yadda,
    /// gets its default, and a list only loses the items we don't know. Also returns whether
    /// anything was left out.
    pub fn from_json(mut file: Map<String, Value>) -> (Self, bool) {
        let mut skipped = false;
        file.retain(|key, value| {
            if is_valid(key, value) {
                return true;
            }
            skipped = true;
            log::warn!("skipping what isn't valid in the setting '{key}'");
            let Value::Array(items) = value else {
                return false;
            };
            items.retain(|item| is_valid(key, &Value::Array(vec![item.clone()])));
            is_valid(key, value)
        });
        let settings = serde_json::from_value(file.into()).unwrap_or_else(|e| {
            log::error!("couldn't read the settings: {e}");
            skipped = true;
            Self::default()
        });
        (settings, skipped)
    }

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

    /// Whether AI apps may use the tool `id`.
    pub fn ai_allows(&self, id: &str) -> bool {
        self.ai_tools.iter().any(|t| t == id)
    }

    pub fn allow_ai_tool(&mut self, id: &str, allowed: bool) {
        self.ai_tools.retain(|t| t != id);
        if allowed {
            self.ai_tools.push(id.to_owned());
        }
    }

    pub fn tab_spot(&self) -> TabSpot {
        TabSpot {
            edge: match self.edge_tab_edge {
                TabEdge::Left => Edge::Left,
                TabEdge::Top => Edge::Top,
                TabEdge::Right => Edge::Right,
                TabEdge::Bottom => Edge::Bottom,
            },
            along: self.edge_tab_along,
        }
        .normalized()
    }

    pub fn tab_place(&self) -> TabPlace {
        TabPlace {
            screen: self.edge_tab_screen.clone(),
            spot: self.tab_spot(),
        }
    }

    pub fn set_tab_spot(&mut self, spot: TabSpot) {
        self.edge_tab_edge = match spot.edge {
            Edge::Left => TabEdge::Left,
            Edge::Top => TabEdge::Top,
            Edge::Right => TabEdge::Right,
            Edge::Bottom => TabEdge::Bottom,
        };
        self.edge_tab_along = spot.along;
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
    if let Err(e) = yadda_win::set_autostart(AUTOSTART_NAME, command.as_deref()) {
        log::error!("couldn't update autostart: {e}");
    }
}

/// Removes the entry under the app's old name, which starts an exe that's gone.
pub fn remove_old_autostart() {
    if let Err(e) = yadda_win::set_autostart(OLD_AUTOSTART_NAME, None) {
        log::error!("couldn't remove the old autostart entry: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults() {
        let s: Settings = serde_json::from_str(r#"{ "theme": "dark" }"#).unwrap();
        assert_eq!(s.theme, ThemePref::Dark);
        assert_eq!(s.hotkey, "Ctrl+Shift+Alt+Space");
        assert_eq!(s.hotkey_scope(), HotkeyScope::Everywhere);
        assert_eq!(s.insert_method, InsertMethod::Paste);
        assert_eq!(s.dark_theme, DEFAULT);
        assert_eq!(s.search_results(), 6);
        assert_eq!(s.form_position, FormPosition::Center);
        assert!(!s.form_always_on_top);
        assert_eq!(s.library_view, LibraryView::Grid);
        assert!(!s.edge_tab);
        assert!(!s.ai);
        assert!(s.check_for_updates);
    }

    #[test]
    fn unknown_values_only_reset_their_own_setting() {
        let file = r#"{
            "hotkey": "Ctrl+Alt+K", "theme": "sepia", "search_results": -1, "edge_tab": true,
            "hotkey_only_in": "chrome.exe", "from_the_future": {},
            "backup_places": [
                { "kind": "folder", "path": "D:/a" },
                { "kind": "cloud", "account": "me" },
                { "kind": "folder", "path": "D:/b" }
            ]
        }"#;
        let (s, skipped) = Settings::from_json(serde_json::from_str(file).unwrap());
        assert!(skipped);
        let folder = |path: &str| Place::Folder { path: path.into() };
        let expected = Settings {
            hotkey: "Ctrl+Alt+K".into(),
            edge_tab: true,
            backup_places: vec![folder("D:/a"), folder("D:/b")],
            ..Settings::default()
        };
        assert_eq!(s, expected);
    }

    #[test]
    fn valid_settings_are_read_in_full() {
        let settings = Settings {
            theme: ThemePref::Dark,
            font: Some("Arial".into()),
            backup_places: vec![Place::Folder {
                path: "D:/a".into(),
            }],
            ..Settings::default()
        };
        let Ok(Value::Object(file)) = serde_json::to_value(&settings) else {
            panic!("settings are saved as an object");
        };
        assert_eq!(Settings::from_json(file), (settings, false));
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
    fn ai_tools_are_allowed_one_by_one() {
        let mut s = Settings::default();
        assert!(s.ai_allows("get_snippet") && !s.ai_allows("update_snippet"));
        s.allow_ai_tool("update_snippet", true);
        s.allow_ai_tool("get_snippet", false);
        assert!(!s.ai_allows("get_snippet") && s.ai_allows("update_snippet"));
        assert!(!s.ai_allows("create_snippet"));
    }

    #[test]
    fn tab_spot_round_trips() {
        let mut s = Settings::default();
        let spot = TabSpot {
            edge: Edge::Bottom,
            along: 120,
        };
        s.set_tab_spot(spot);
        assert_eq!(s.tab_spot(), spot);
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
