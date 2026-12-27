//! Our icons, served by [`crate::assets::Assets`].

use gpui::SharedString;
use gpui_component::IconNamed;

#[derive(Debug, Clone, Copy)]
pub enum AppIcon {
    Bot,
    Braces,
    Calendar,
    ChevronDown,
    Clipboard,
    Clock,
    Copy,
    CornerDownLeft,
    CornerDownRight,
    Download,
    FileText,
    Folder,
    FolderOpen,
    FolderPlus,
    GitBranch,
    Globe,
    HardDrive,
    Keyboard,
    LayoutGrid,
    List,
    ListChecks,
    Monitor,
    Moon,
    Palette,
    Plus,
    Search,
    Settings,
    SquareCheck,
    Sun,
    Text,
    TextCursorInput,
    Trash,
    Type,
    Upload,
}

impl IconNamed for AppIcon {
    fn path(self) -> SharedString {
        let name = match self {
            AppIcon::Bot => "bot",
            AppIcon::Braces => "braces",
            AppIcon::Calendar => "calendar",
            AppIcon::ChevronDown => "chevron-down",
            AppIcon::Clipboard => "clipboard",
            AppIcon::Clock => "clock",
            AppIcon::Copy => "copy",
            AppIcon::CornerDownLeft => "corner-down-left",
            AppIcon::CornerDownRight => "corner-down-right",
            AppIcon::Download => "download",
            AppIcon::FileText => "file-text",
            AppIcon::Folder => "folder",
            AppIcon::FolderOpen => "folder-open",
            AppIcon::FolderPlus => "folder-plus",
            AppIcon::GitBranch => "git-branch",
            AppIcon::Globe => "globe",
            AppIcon::HardDrive => "hard-drive",
            AppIcon::Keyboard => "keyboard",
            AppIcon::LayoutGrid => "layout-grid",
            AppIcon::List => "list",
            AppIcon::ListChecks => "list-checks",
            AppIcon::Monitor => "monitor",
            AppIcon::Moon => "moon",
            AppIcon::Palette => "palette",
            AppIcon::Plus => "plus",
            AppIcon::Search => "search",
            AppIcon::Settings => "settings",
            AppIcon::SquareCheck => "square-check",
            AppIcon::Sun => "sun",
            AppIcon::Text => "text",
            AppIcon::TextCursorInput => "text-cursor-input",
            AppIcon::Trash => "trash",
            AppIcon::Type => "type",
            AppIcon::Upload => "upload",
        };
        format!("icons/{name}.svg").into()
    }
}
