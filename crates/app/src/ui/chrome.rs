//! Shared window chrome: our title bar (with Windows' own min/max/close hit areas, so snap
//! layouts keep working) in the same tone as the window around the card.

use gpui::{App, IntoElement, ParentElement, SharedString, Styled};
use gpui_component::{ActiveTheme, Icon, Sizable, TitleBar, h_flex};

use super::icons::AppIcon;

pub fn title_bar(title: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    TitleBar::new()
        .bg(theme.sidebar)
        .border_color(theme.sidebar)
        .child(
            h_flex()
                .gap_2()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(
                    Icon::new(AppIcon::TextCursorInput)
                        .small()
                        .text_color(theme.muted_foreground),
                )
                .child(title.into()),
        )
}
