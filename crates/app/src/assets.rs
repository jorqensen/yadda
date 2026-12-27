//! Embedded SVG icons (Lucide, ISC licence: `assets/LICENSE-LUCIDE`). GPUI loads them by
//! path, e.g. `icons/settings.svg`. Only the icons we and gpui-component use are included.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        &[$((
            concat!("icons/", $name, ".svg"),
            include_bytes!(concat!("../assets/icons/", $name, ".svg")),
        )),*]
    };
}

const ICONS: &[(&str, &[u8])] = icons![
    "a-large-small",
    "arrow-down",
    "arrow-left",
    "arrow-right",
    "arrow-up",
    "asterisk",
    "ban",
    "battery-charging",
    "battery-full",
    "battery-low",
    "battery-medium",
    "battery-warning",
    "battery",
    "bell",
    "book-open",
    "bot",
    "building-2",
    "braces",
    "calendar",
    "case-sensitive",
    "chart-pie",
    "check",
    "chevron-down",
    "chevron-left",
    "chevron-right",
    "chevron-up",
    "chevrons-up-down",
    "circle-alert",
    "circle-check",
    "circle-user",
    "clipboard",
    "clock",
    "circle-x",
    "close",
    "copy",
    "corner-down-left",
    "corner-down-right",
    "cpu",
    "dash",
    "delete",
    "download",
    "ellipsis-vertical",
    "ellipsis",
    "external-link",
    "eye-off",
    "eye",
    "file",
    "file-text",
    "folder-closed",
    "folder-open",
    "folder-plus",
    "folder",
    "git-branch",
    "frame",
    "gallery-vertical-end",
    "github",
    "globe",
    "hard-drive",
    "heart-off",
    "heart",
    "inbox",
    "info",
    "inspector",
    "keyboard",
    "layout-dashboard",
    "layout-grid",
    "list",
    "list-checks",
    "loader-circle",
    "loader",
    "map",
    "maximize",
    "memory-stick",
    "menu",
    "mic",
    "minimize",
    "minus",
    "monitor",
    "moon",
    "network",
    "palette",
    "panel-bottom-open",
    "panel-bottom",
    "panel-left-close",
    "panel-left-open",
    "panel-left",
    "panel-right-close",
    "panel-right-open",
    "panel-right",
    "pause",
    "play",
    "plus",
    "redo-2",
    "redo",
    "refresh-cw",
    "replace",
    "resize-corner",
    "rotate-cw",
    "search",
    "settings-2",
    "settings",
    "sort-ascending",
    "sort-descending",
    "square-terminal",
    "square",
    "square-check",
    "star-fill",
    "star-off",
    "star",
    "sun",
    "text",
    "text-cursor-input",
    "thumbs-down",
    "thumbs-up",
    "trash",
    "triangle-alert",
    "type",
    "undo-2",
    "undo",
    "upload",
    "user",
    "whole-word",
    "window-close",
    "window-maximize",
    "window-minimize",
    "window-restore",
];

/// The bird of the logo.
const LOGO: &[(&str, &[u8])] = &[(
    "logo/symbol.svg",
    include_bytes!("../../../branding/kit/logo/yadda-symbol-black.svg"),
)];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ICONS
            .iter()
            .chain(LOGO)
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .chain(LOGO)
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}
