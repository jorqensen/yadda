//! Our icons, served by [`crate::assets::Assets`].

use gpui::SharedString;
use gpui_component::IconNamed;

#[derive(Debug, Clone, Copy)]
pub enum AppIcon {
    Braces,
    Copy,
    FileText,
    FolderOpen,
    Keyboard,
    Monitor,
    Moon,
    Plus,
    Search,
    Settings,
    Sun,
    TextCursorInput,
    Trash,
}

impl IconNamed for AppIcon {
    fn path(self) -> SharedString {
        let name = match self {
            AppIcon::Braces => "braces",
            AppIcon::Copy => "copy",
            AppIcon::FileText => "file-text",
            AppIcon::FolderOpen => "folder-open",
            AppIcon::Keyboard => "keyboard",
            AppIcon::Monitor => "monitor",
            AppIcon::Moon => "moon",
            AppIcon::Plus => "plus",
            AppIcon::Search => "search",
            AppIcon::Settings => "settings",
            AppIcon::Sun => "sun",
            AppIcon::TextCursorInput => "text-cursor-input",
            AppIcon::Trash => "trash",
        };
        format!("icons/{name}.svg").into()
    }
}
