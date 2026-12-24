//! Our own title bar, drawn in the same tone as the window around the card. Its areas are
//! marked for Windows, which then moves the window, shows the snap layouts and handles the
//! buttons like it does for its own.

use gpui::{App, MouseButton, Window, WindowControlArea, div, prelude::*, px, svg};
use gpui_component::{ActiveTheme, GlobalState, h_flex};

const HEIGHT: f32 = 48.;
/// Same as the other icon buttons.
const BUTTON: f32 = 32.;
/// The card's distance from the window's sides.
const MARGIN: f32 = 12.;

/// Whatever can be clicked in `content` has to `occlude()`, or Windows takes it for the part
/// that moves the window.
pub fn title_bar(content: impl IntoElement, window: &Window, cx: &App) -> impl IntoElement {
    let (size_icon, size_label) = if window.is_maximized() {
        ("icons/minimize.svg", "Restore")
    } else {
        ("icons/maximize.svg", "Maximize")
    };
    h_flex()
        .flex_none()
        .w_full()
        .h(px(HEIGHT))
        .bg(cx.theme().sidebar)
        .child(
            h_flex()
                .id("title-bar")
                .flex_1()
                .min_w_0()
                .h_full()
                .pl(px(MARGIN))
                .window_control_area(WindowControlArea::Drag)
                // Windows keeps the release of a press here, so a text selection it started
                // would go on after it.
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    GlobalState::suppress_text_selection(cx)
                })
                .child(content),
        )
        // Sets the window's buttons apart from ours.
        .child(
            div()
                .flex_none()
                .mx_2()
                .w(px(1.))
                .h_4()
                .bg(cx.theme().border),
        )
        .child(control(
            WindowControlArea::Min,
            "Minimize",
            "icons/minus.svg",
            cx,
        ))
        .child(control(WindowControlArea::Max, size_label, size_icon, cx))
        .child(control(
            WindowControlArea::Close,
            "Close",
            "icons/close.svg",
            cx,
        ))
}

/// A window button. All of the bar's height can be clicked, and for the last one also the
/// space beside it, so the corner of the screen closes a maximized window.
fn control(
    area: WindowControlArea,
    label: &'static str,
    icon: &'static str,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let is_close = area == WindowControlArea::Close;
    let (hover, active, icon_hover) = if is_close {
        (theme.danger, theme.danger_active, theme.danger_foreground)
    } else {
        (
            theme.secondary_hover,
            theme.secondary_active,
            theme.foreground,
        )
    };
    h_flex()
        .id(label)
        .group(label)
        .aria_label(label)
        .flex_none()
        .h_full()
        .pr(px(if is_close { MARGIN } else { 4. }))
        .window_control_area(area)
        .child(
            div()
                .id("button")
                .flex()
                .items_center()
                .justify_center()
                .size(px(BUTTON))
                .rounded(theme.radius)
                .group_hover(label, |d| d.bg(hover))
                .group_active(label, |d| d.bg(active))
                .child(
                    svg()
                        .path(icon)
                        .size_4()
                        .text_color(theme.muted_foreground)
                        .group_hover(label, |d| d.text_color(icon_hover)),
                ),
        )
}
