//! Our dark palette: zinc-tinted grays instead of gpui-component's near-black default.
//! Applied over its dark theme, so components we don't touch keep sensible colors.

use gpui::{Hsla, rgb};
use gpui_component::Theme;

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Darkest to lightest. Roughly Tailwind's zinc scale, nudged for screen contrast.
const CHROME: u32 = 0x18181b; // title bar, sidebar
const SURFACE: u32 = 0x1f1f23; // content card
const RAISED: u32 = 0x232328; // spotlight, popovers
const SUBTLE: u32 = 0x2a2a2f; // hover, muted fills
const SELECTED: u32 = 0x313137; // selected rows
const BORDER: u32 = 0x2e2e34;
const STRONG_BORDER: u32 = 0x3f3f46;
const MUTED_TEXT: u32 = 0xa1a1aa;
const SIDEBAR_TEXT: u32 = 0xd4d4d8;
const TEXT: u32 = 0xf4f4f5;

pub fn tint_dark(theme: &mut Theme) {
    let colors = &mut theme.colors;

    colors.background = c(SURFACE);
    colors.foreground = c(TEXT);
    colors.border = c(BORDER);
    colors.input = c(STRONG_BORDER);
    colors.ring = c(0x52525b);

    colors.title_bar = c(CHROME);
    colors.title_bar_border = c(CHROME);
    colors.window_border = c(BORDER);

    colors.sidebar = c(CHROME);
    colors.sidebar_foreground = c(SIDEBAR_TEXT);
    colors.sidebar_border = c(CHROME);
    colors.sidebar_accent = c(SUBTLE);
    colors.sidebar_accent_foreground = c(TEXT);

    colors.popover = c(RAISED);
    colors.popover_foreground = c(TEXT);

    colors.muted = c(SUBTLE);
    colors.muted_foreground = c(MUTED_TEXT);
    colors.accent = c(SELECTED);
    colors.accent_foreground = c(TEXT);

    colors.secondary = c(SUBTLE);
    colors.secondary_hover = c(SELECTED);
    colors.secondary_active = c(STRONG_BORDER);
    colors.secondary_foreground = c(TEXT);

    colors.list = c(SURFACE);
    colors.list_hover = c(SUBTLE);
    colors.list_active = c(SELECTED);
    colors.list_active_border = c(STRONG_BORDER);
    colors.list_even = c(SURFACE);
    colors.list_head = c(SURFACE);

    colors.switch = c(STRONG_BORDER);
    colors.scrollbar = c(SURFACE).opacity(0.);
    colors.scrollbar_thumb = c(STRONG_BORDER);
    colors.scrollbar_thumb_hover = c(0x52525b);
}
