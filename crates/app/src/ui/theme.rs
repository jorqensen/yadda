//! Colors in one place. Placeholder palette; light/dark theming comes with the UI polish.

use gpui::{Rgba, rgb, rgba};

pub fn background() -> Rgba {
    rgb(0x1e1e2e)
}

pub fn border() -> Rgba {
    rgb(0x45475a)
}

pub fn divider() -> Rgba {
    rgb(0x313244)
}

pub fn row_selected() -> Rgba {
    rgb(0x313244)
}

pub fn text() -> Rgba {
    rgb(0xcdd6f4)
}

pub fn text_muted() -> Rgba {
    rgb(0x7f849c)
}

pub fn accent() -> Rgba {
    rgb(0x89b4fa)
}

pub fn selection() -> Rgba {
    rgba(0x89b4fa40)
}
