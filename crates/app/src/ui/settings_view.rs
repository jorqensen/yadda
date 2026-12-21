//! The settings page: hotkey, autostart, theme, insert method, data folder.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, SharedString, Subscription, Window, div, prelude::*, px,
};
use gpui_component::button::Button;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme, Icon, Sizable, h_flex, v_flex};

use super::icons::AppIcon;
use crate::settings::{InsertMethod, ThemePref, apply_autostart};
use crate::state::{self, AppState, SetHotkeyError};
use crate::store::Store;

pub struct SettingsView {
    store: Entity<Store>,
    hotkey: Entity<InputState>,
    /// Result of the last hotkey change: (is_error, message).
    hotkey_status: Option<(bool, SharedString)>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = cx.global::<AppState>().store.clone();
        let current = store.read(cx).settings().hotkey().to_string();
        let hotkey = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Ctrl+Shift+Space")
                .default_value(current)
        });
        let subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &hotkey,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        this.apply_hotkey(window, cx);
                    }
                },
            ),
        ];
        Self {
            store,
            hotkey,
            hotkey_status: None,
            _subscriptions: subscriptions,
        }
    }

    fn apply_hotkey(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.hotkey.read(cx).value().to_string();
        let current = self.store.read(cx).settings().hotkey().to_string();
        if text.trim().eq_ignore_ascii_case(&current) {
            return;
        }
        self.hotkey_status = Some(match state::set_hotkey(&text, cx) {
            Ok(canonical) => {
                self.hotkey
                    .update(cx, |s, cx| s.set_value(canonical.clone(), window, cx));
                (false, format!("Saved. Press {canonical} to search.").into())
            }
            Err(SetHotkeyError::Invalid(e)) => (true, format!("Invalid hotkey: {e}.").into()),
            Err(SetHotkeyError::Register) => (
                true,
                "That combination is taken by another app. Try another one.".into(),
            ),
        });
        cx.notify();
    }
}

/// A rounded group of rows with a small heading above it.
fn section(title: &'static str, rows: Vec<AnyElement>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    v_flex()
        .gap_3()
        .child(
            div()
                .px_1()
                .text_sm()
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(title),
        )
        .child(
            v_flex()
                .rounded_xl()
                .border_1()
                .border_color(theme.border.opacity(0.6))
                .children(rows.into_iter().enumerate().map(|(i, row)| {
                    div()
                        .when(i > 0, |d| {
                            d.border_t_1().border_color(theme.border.opacity(0.6))
                        })
                        .child(row)
                })),
        )
}

/// One setting: label and description on the left, its control on the right.
fn row(
    label: &'static str,
    description: impl Into<SharedString>,
    description_is_error: bool,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .px_5()
        .py_4()
        .gap_8()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(label),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if description_is_error {
                            theme.danger
                        } else {
                            theme.muted_foreground
                        })
                        .child(description.into()),
                ),
        )
        .child(div().flex_none().child(control))
        .into_any_element()
}

/// A segmented control: one pill per option, the current one raised.
fn segmented<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: &[(T, AppIcon, &'static str)],
    current: T,
    on_select: impl Fn(T, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let on_select = Rc::new(on_select);
    h_flex()
        .p_0p5()
        .gap_0p5()
        .rounded_lg()
        .bg(theme.muted)
        .children(options.iter().map(|&(value, icon, label)| {
            let selected = value == current;
            let on_select = on_select.clone();
            let color = if selected {
                theme.foreground
            } else {
                theme.muted_foreground
            };
            h_flex()
                .id(SharedString::from(format!("{id}-{label}")))
                .px_2p5()
                .py_1()
                .gap_1p5()
                .rounded_md()
                .cursor_pointer()
                .text_sm()
                .text_color(color)
                .when(selected, |d| d.bg(theme.background).shadow_xs())
                .when(!selected, |d| d.hover(|s| s.text_color(theme.foreground)))
                .child(Icon::new(icon).small().text_color(color))
                .child(label)
                .on_click(move |_, _, cx| on_select(value, cx))
        }))
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let settings = self.store.read(cx).settings().clone();
        let data_dir = self.store.read(cx).data_dir().to_owned();

        let (hotkey_text, hotkey_error) = match &self.hotkey_status {
            Some((error, message)) => (message.clone(), *error),
            None => (
                SharedString::from("Opens the search from anywhere. Press Enter to apply."),
                false,
            ),
        };

        let store = self.store.clone();
        let autostart = Switch::new("autostart")
            .checked(settings.start_with_windows)
            .on_click(move |&checked, _, cx| {
                store.update(cx, |s, cx| {
                    s.update_settings(|s| s.start_with_windows = checked, cx)
                });
                apply_autostart(checked);
            });

        let store = self.store.clone();
        let theme_picker = segmented(
            "theme",
            &[
                (ThemePref::System, AppIcon::Monitor, "System"),
                (ThemePref::Light, AppIcon::Sun, "Light"),
                (ThemePref::Dark, AppIcon::Moon, "Dark"),
            ],
            settings.theme,
            move |pref, cx| {
                store.update(cx, |s, cx| s.update_settings(|s| s.theme = pref, cx));
                state::apply_theme(cx);
            },
            cx,
        );

        let store = self.store.clone();
        let insert_picker = segmented(
            "insert",
            &[
                (InsertMethod::Paste, AppIcon::Copy, "Paste"),
                (InsertMethod::Type, AppIcon::Keyboard, "Type"),
                (InsertMethod::Auto, AppIcon::TextCursorInput, "Auto"),
            ],
            settings.insert_method,
            move |method, cx| {
                store.update(cx, |s, cx| {
                    s.update_settings(|s| s.insert_method = method, cx)
                });
            },
            cx,
        );

        let data_dir_text = data_dir.display().to_string();
        let open_dir = Button::new("open-data-dir")
            .icon(AppIcon::FolderOpen)
            .label("Open")
            .outline()
            .small()
            .on_click(move |_, _, _| {
                if let Err(e) = std::process::Command::new("explorer")
                    .arg(&data_dir)
                    .spawn()
                {
                    log::warn!("couldn't open the data folder: {e}");
                }
            });

        let general = vec![
            row(
                "Search hotkey",
                hotkey_text,
                hotkey_error,
                div().w(px(200.)).child(Input::new(&self.hotkey).small()),
                cx,
            ),
            row(
                "Start with Windows",
                "Run in the tray when you sign in.",
                false,
                autostart,
                cx,
            ),
        ];
        let appearance = vec![row(
            "Theme",
            "System follows Windows' light or dark mode.",
            false,
            theme_picker,
            cx,
        )];
        let inserting = vec![row(
            "Insert method",
            "Paste is instant and keeps your clipboard. Type works where pasting is blocked. Auto types short snippets and pastes long ones.",
            false,
            insert_picker,
            cx,
        )];
        let storage = vec![row("Data folder", data_dir_text, false, open_dir, cx)];

        div()
            .id("settings-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(720.))
                    .mx_auto()
                    .px_10()
                    .pt_10()
                    .pb_12()
                    .gap_8()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child("Settings"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child("Changes apply right away."),
                            ),
                    )
                    .child(section("General", general, cx))
                    .child(section("Appearance", appearance, cx))
                    .child(section("Inserting", inserting, cx))
                    .child(section("Storage", storage, cx)),
            )
    }
}
