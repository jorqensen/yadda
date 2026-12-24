//! The settings page: its tabs, and the settings of the open one. Every change applies right
//! away.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, KeystrokeEvent, SharedString, Subscription,
    Window, div, prelude::*, relative,
};
use gpui_component::button::Button;
use gpui_component::searchable_list::SearchableVec;
use gpui_component::select::{Select, SelectEvent, SelectState};
use gpui_component::switch::Switch;
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, Icon, IndexPath, Sizable, ThemeMode, h_flex, v_flex};
use snippets_win::{Hotkey, HotkeyError, Shell};

use super::em;
use super::icons::AppIcon;
use super::palette::{self, Palette, color};
use crate::settings::{
    Accent, Animations, FormPosition, InsertMethod, SearchPosition, Settings, TextSize, ThemePref,
    apply_autostart,
};
use crate::state::{self, AppState, SetHotkeyError};
use crate::store::Store;

type Fonts = SelectState<SearchableVec<SharedString>>;

/// The first choice of font: no font of its own.
const WINDOWS_FONT: &str = "Windows default";
const THEME_COLUMNS: u16 = 4;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    General,
    Appearance,
}

impl Tab {
    const ALL: [(Self, AppIcon, &'static str); 2] = [
        (Self::General, AppIcon::Settings, "General"),
        (Self::Appearance, AppIcon::Palette, "Appearance"),
    ];
}

/// Recording a hotkey: takes every key press until it's dropped.
struct Recording {
    _keys: Subscription,
    _suspended: Suspended,
}

/// The hotkey is given up while this exists. Otherwise pressing it would open the search.
struct Suspended(Rc<Shell>);

impl Drop for Suspended {
    fn drop(&mut self) {
        self.0.resume_hotkey();
    }
}

pub struct SettingsView {
    store: Entity<Store>,
    tab: Tab,
    recording: Option<Recording>,
    /// Result of the last hotkey change: (is_error, message).
    hotkey_status: Option<(bool, SharedString)>,
    /// The installed fonts, listed once the Appearance tab is opened.
    fonts: Option<Entity<Fonts>>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = cx.global::<AppState>().store.clone();
        let subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.stop_recording(cx);
                }
            }),
        ];
        Self {
            store,
            tab: Tab::General,
            recording: None,
            hotkey_status: None,
            fonts: None,
            _subscriptions: subscriptions,
        }
    }

    fn open_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab;
        if tab == Tab::Appearance && self.fonts.is_none() {
            self.fonts = Some(self.list_fonts(window, cx));
        }
        cx.notify();
    }

    fn list_fonts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Fonts> {
        let mut names = vec![SharedString::from(WINDOWS_FONT)];
        names.extend(
            cx.text_system()
                .all_font_names()
                .into_iter()
                // Rotated for vertical text, or GPUI's own names.
                .filter(|name| !name.starts_with(['@', '.']))
                .map(SharedString::from),
        );
        let selected = match &self.store.read(cx).settings().font {
            None => Some(0),
            Some(font) => names.iter().position(|n| n.eq_ignore_ascii_case(font)),
        };
        let fonts = cx.new(|cx| {
            let selected = selected.map(|i| IndexPath::default().row(i));
            SelectState::new(SearchableVec::new(names), selected, window, cx).searchable(true)
        });
        self._subscriptions.push(cx.subscribe(
            &fonts,
            |this, _, event: &SelectEvent<SearchableVec<SharedString>>, cx| {
                let SelectEvent::Confirm(Some(name)) = event else {
                    return;
                };
                let font = (name != WINDOWS_FONT).then(|| name.to_string());
                change_appearance(&this.store, |s| s.font = font, cx);
            },
        ));
        fonts
    }

    fn record(&mut self, cx: &mut Context<Self>) {
        let shell = cx.global::<AppState>().shell.clone();
        shell.suspend_hotkey();
        let this = cx.weak_entity();
        self.recording = Some(Recording {
            _keys: cx.intercept_keystrokes(move |event, _, cx| {
                cx.stop_propagation();
                let _ = this.update(cx, |this, cx| this.key_pressed(event, cx));
            }),
            _suspended: Suspended(shell),
        });
        self.hotkey_status = None;
        cx.notify();
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        if self.recording.take().is_some() {
            self.hotkey_status = None;
            cx.notify();
        }
    }

    /// A key pressed while recording; modifiers alone don't count.
    fn key_pressed(&mut self, event: &KeystrokeEvent, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
            self.stop_recording(cx);
            return;
        }
        let status = match Hotkey::pressed() {
            None => (true, "That key can't be used. Try another one.".into()),
            Some(hotkey) => match state::set_hotkey(hotkey, cx) {
                Ok(()) => {
                    self.recording = None;
                    (false, format!("Saved. Press {hotkey} to search.").into())
                }
                // Not a full combination yet: keep listening.
                Err(SetHotkeyError::Invalid(HotkeyError::NeedsModifier)) => (
                    true,
                    "Hold Ctrl, Alt or Win too, or use a function key.".into(),
                ),
                Err(SetHotkeyError::Invalid(e)) => (true, format!("Invalid hotkey: {e}.").into()),
                Err(SetHotkeyError::Register) => {
                    self.recording = None;
                    (
                        true,
                        format!("{hotkey} is taken by another app. Try another one.").into(),
                    )
                }
            },
        };
        self.hotkey_status = Some(status);
        cx.notify();
    }

    /// The tabs, as a pill floating over the content that scrolls under it.
    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        h_flex()
            .block_mouse_except_scroll()
            .p_1()
            .gap_1()
            .rounded_full()
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_md()
            .children(Tab::ALL.map(|(tab, icon, label)| {
                let selected = tab == self.tab;
                let color = if selected {
                    theme.accent_foreground
                } else {
                    theme.muted_foreground
                };
                h_flex()
                    .id(label)
                    .h(em(30.))
                    .px_3p5()
                    .gap_2()
                    .rounded_full()
                    .text_sm()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(color)
                    .cursor_pointer()
                    .when(selected, |d| d.bg(theme.accent))
                    .when(!selected, |d| d.hover(|d| d.bg(theme.accent.opacity(0.5))))
                    .child(Icon::new(icon).small().text_color(color))
                    .child(label)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_tab(tab, window, cx)),
                    )
            }))
    }

    fn general(&self, settings: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let store = self.store.clone();
        let autostart = Switch::new("autostart")
            .checked(settings.start_with_windows)
            .on_click(move |&checked, _, cx| {
                change(&store, |s| s.start_with_windows = checked, cx);
                apply_autostart(checked);
            });

        let store = self.store.clone();
        let insert_picker = segmented(
            "insert",
            &[
                (InsertMethod::Paste, Some(AppIcon::Copy), "Paste"),
                (InsertMethod::Type, Some(AppIcon::Keyboard), "Type"),
                (InsertMethod::Auto, Some(AppIcon::TextCursorInput), "Auto"),
            ],
            settings.insert_method,
            move |method, cx| change(&store, |s| s.insert_method = method, cx),
            cx,
        );

        let data_dir = self.store.read(cx).data_dir().to_owned();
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

        let startup = row(
            "Start with Windows",
            "Run in the tray when you sign in.",
            false,
            autostart,
            cx,
        );
        let inserting = row(
            "Insert method",
            "Paste is instant and keeps your clipboard. Type works where pasting is blocked. Auto types short snippets and pastes long ones.",
            false,
            insert_picker,
            cx,
        );
        let storage = row("Data folder", data_dir_text, false, open_dir, cx);
        vec![
            self.search(settings, cx),
            self.forms(settings, cx),
            section("Inserting", vec![inserting], cx).into_any_element(),
            section("App", vec![startup, storage], cx).into_any_element(),
        ]
    }

    fn appearance(&self, settings: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let store = self.store.clone();
        let mode_picker = segmented(
            "mode",
            &[
                (ThemePref::System, Some(AppIcon::Monitor), "System"),
                (ThemePref::Light, Some(AppIcon::Sun), "Light"),
                (ThemePref::Dark, Some(AppIcon::Moon), "Dark"),
            ],
            settings.theme,
            move |pref, cx| change_appearance(&store, |s| s.theme = pref, cx),
            cx,
        );

        let store = self.store.clone();
        let size_picker = segmented(
            "text-size",
            &[
                (TextSize::Small, None, "Small"),
                (TextSize::Default, None, "Default"),
                (TextSize::Large, None, "Large"),
            ],
            settings.text_size,
            move |size, cx| change_appearance(&store, |s| s.text_size = size, cx),
            cx,
        );

        let store = self.store.clone();
        let animations_picker = segmented(
            "animations",
            &[
                (Animations::System, None, "System"),
                (Animations::On, None, "On"),
                (Animations::Off, None, "Off"),
            ],
            settings.animations,
            move |animations, cx| change_appearance(&store, |s| s.animations = animations, cx),
            cx,
        );

        let mut groups = vec![
            section(
                "Mode",
                vec![row(
                    "Light or dark",
                    "System follows Windows, with a theme for each.",
                    false,
                    mode_picker,
                    cx,
                )],
                cx,
            )
            .into_any_element(),
        ];
        // Only the themes that can be in use.
        if settings.theme != ThemePref::Dark {
            groups.push(self.themes(ThemeMode::Light, &settings.light_theme, cx));
        }
        if settings.theme != ThemePref::Light {
            groups.push(self.themes(ThemeMode::Dark, &settings.dark_theme, cx));
        }
        let accent = row(
            "Accent color",
            "For buttons, focus and matches. The first is the theme's own.",
            false,
            self.accents(settings.accent, cx),
            cx,
        );
        let animations = row(
            "Animations",
            "System follows Windows' animation effects.",
            false,
            animations_picker,
            cx,
        );
        groups.push(section("Details", vec![accent, animations], cx).into_any_element());

        let font = row(
            "Font",
            "Any font installed on this PC.",
            false,
            div().w(em(220.)).children(self.fonts.as_ref().map(|fonts| {
                Select::new(fonts)
                    .small()
                    .search_placeholder("Search fonts")
                    .placeholder("Not installed")
            })),
            cx,
        );
        let size = row(
            "Text size",
            "Also scales the search and the form.",
            false,
            size_picker,
            cx,
        );
        groups.push(section("Text", vec![font, size], cx).into_any_element());
        groups
    }

    /// A grid of the themes for `mode` to pick from, each drawn in its own colors.
    fn themes(&self, mode: ThemeMode, current: &str, cx: &App) -> AnyElement {
        let (title, themes) = if mode.is_dark() {
            ("Dark theme", palette::DARK)
        } else {
            ("Light theme", palette::LIGHT)
        };
        let current = palette::find(themes, current).id;
        v_flex()
            .gap_3()
            .child(heading(title, cx))
            .child(
                div()
                    .grid()
                    .grid_cols(THEME_COLUMNS)
                    .gap_4()
                    .children(themes.iter().map(|p| {
                        let store = self.store.clone();
                        theme_tile(title, p, p.id == current, cx).on_click(move |_, _, cx| {
                            change_appearance(
                                &store,
                                |s| {
                                    let id = p.id.to_owned();
                                    if mode.is_dark() {
                                        s.dark_theme = id;
                                    } else {
                                        s.light_theme = id;
                                    }
                                },
                                cx,
                            )
                        })
                    })),
            )
            .into_any_element()
    }

    fn accents(&self, current: Accent, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (_, palette) = state::current_palette(cx);
        h_flex().gap_1().children(Accent::ALL.map(|accent| {
            let store = self.store.clone();
            let name = match accent {
                Accent::Theme => "Theme",
                Accent::Blue => "Blue",
                Accent::Cyan => "Cyan",
                Accent::Green => "Green",
                Accent::Yellow => "Yellow",
                Accent::Red => "Red",
                Accent::Purple => "Purple",
            };
            div()
                .id(name)
                .p(em(3.))
                .rounded_full()
                .border_2()
                .border_color(if accent == current {
                    theme.foreground
                } else {
                    theme.transparent
                })
                .cursor_pointer()
                .child(
                    div()
                        .size(em(18.))
                        .rounded_full()
                        .bg(color(palette.accent(accent))),
                )
                .tooltip(move |window, cx| Tooltip::new(name).build(window, cx))
                .on_click(move |_, _, cx| change_appearance(&store, |s| s.accent = accent, cx))
        }))
    }

    fn search(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let (hotkey_text, hotkey_error) = match &self.hotkey_status {
            Some((error, message)) => (message.clone(), *error),
            None if self.recording.is_some() => ("Esc cancels.".into(), false),
            None => (
                "Opens the search from anywhere. Click to change it.".into(),
                false,
            ),
        };

        let hotkey_button = self.hotkey_button(settings.hotkey(), cx);

        let store = self.store.clone();
        let position_picker = segmented(
            "position",
            &[
                (SearchPosition::Center, None, "Center"),
                (SearchPosition::Caret, None, "Text cursor"),
                (SearchPosition::Mouse, None, "Mouse"),
            ],
            settings.search_position,
            move |position, cx| change(&store, |s| s.search_position = position, cx),
            cx,
        );

        let store = self.store.clone();
        let results_picker = segmented(
            "results",
            &[(6, None, "6"), (8, None, "8"), (10, None, "10")],
            settings.search_results(),
            move |results, cx| change(&store, |s| s.search_results = results, cx),
            cx,
        );

        let store = self.store.clone();
        let shows_text = Switch::new("shows-text")
            .checked(settings.search_shows_text)
            .on_click(move |&checked, _, cx| {
                change(&store, |s| s.search_shows_text = checked, cx);
            });

        let rows = vec![
            row("Hotkey", hotkey_text, hotkey_error, hotkey_button, cx),
            row(
                "Position",
                "Text cursor uses the mouse instead in apps that don't report theirs, like browsers.",
                false,
                position_picker,
                cx,
            ),
            row(
                "Number of results",
                "The search is as tall as this many.",
                false,
                results_picker,
                cx,
            ),
            row(
                "Show snippet text",
                "The start of each snippet, beside its name. Turn it off to keep texts private while sharing your screen.",
                false,
                shows_text,
                cx,
            ),
        ];
        section("Search", rows, cx).into_any_element()
    }

    fn forms(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let store = self.store.clone();
        let position_picker = segmented(
            "form-position",
            &[
                (FormPosition::Center, None, "Center"),
                (FormPosition::Caret, None, "Text cursor"),
            ],
            settings.form_position,
            move |position, cx| change(&store, |s| s.form_position = position, cx),
            cx,
        );

        let store = self.store.clone();
        let always_on_top = Switch::new("form-always-on-top")
            .checked(settings.form_always_on_top)
            .on_click(move |&checked, _, cx| {
                change(&store, |s| s.form_always_on_top = checked, cx);
            });

        let rows = vec![
            row(
                "Position",
                "Center keeps the form where the search was. Text cursor opens it next to where you type.",
                false,
                position_picker,
                cx,
            ),
            row(
                "Always on top",
                "Keep the form above other windows while you fill it out.",
                false,
                always_on_top,
                cx,
            ),
        ];
        section("Forms", rows, cx).into_any_element()
    }

    /// Shows the hotkey; a click records a new one.
    fn hotkey_button(&self, hotkey: Hotkey, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let recording = self.recording.is_some();
        h_flex()
            .id("hotkey")
            .min_w(em(180.))
            .h(em(30.))
            .px_3()
            .justify_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(if recording { theme.ring } else { theme.input })
            .text_sm()
            .cursor_pointer()
            .hover(|d| d.bg(theme.muted))
            .when(recording, |d| {
                d.text_color(theme.muted_foreground)
                    .child("Press the new keys…")
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| this.stop_recording(cx)))
            })
            .when(!recording, |d| {
                d.child(hotkey.to_string())
                    .on_click(cx.listener(|this, _, _, cx| this.record(cx)))
            })
    }
}

fn change(store: &Entity<Store>, f: impl FnOnce(&mut Settings), cx: &mut App) {
    store.update(cx, |store, cx| store.update_settings(f, cx));
}

/// For settings that change how the windows look.
fn change_appearance(store: &Entity<Store>, f: impl FnOnce(&mut Settings), cx: &mut App) {
    change(store, f, cx);
    state::apply_appearance(cx);
}

/// A small window in the colors of `p`, over its name.
fn theme_tile(
    group: &'static str,
    p: &Palette,
    selected: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let line = |width: f32, hex: u32| {
        div()
            .h(em(4.))
            .w(relative(width))
            .rounded_full()
            .bg(color(hex))
    };
    let dots = [p.primary, p.red, p.yellow, p.green, p.blue];
    v_flex()
        .id(SharedString::from(format!("{group}-{}", p.id)))
        .min_w_0()
        .gap_1p5()
        .cursor_pointer()
        .child(
            div()
                .h(em(72.))
                .p_1p5()
                .rounded_lg()
                .border_2()
                .border_color(if selected {
                    theme.primary
                } else {
                    theme.border
                })
                .when(!selected, |d| {
                    d.hover(|d| d.border_color(theme.muted_foreground.opacity(0.5)))
                })
                .bg(color(p.chrome))
                .child(
                    v_flex()
                        .size_full()
                        .p_2()
                        .gap_1p5()
                        .rounded_md()
                        .bg(color(p.surface))
                        .child(line(0.55, p.text))
                        .child(line(0.8, p.muted_text))
                        .child(div().flex_1())
                        .child(h_flex().gap_1().children(
                            dots.map(|hex| div().size(em(8.)).rounded_full().bg(color(hex))),
                        )),
                ),
        )
        .child(
            div()
                .px_1()
                .truncate()
                .text_xs()
                .when(selected, |d| d.font_weight(gpui::FontWeight::MEDIUM))
                .when(!selected, |d| d.text_color(theme.muted_foreground))
                .child(p.name),
        )
}

fn heading(title: &'static str, cx: &App) -> impl IntoElement + use<> {
    div()
        .px_1()
        .text_sm()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(cx.theme().muted_foreground)
        .child(title)
}

/// A rounded group of rows with a small heading above it.
fn section(title: &'static str, rows: Vec<AnyElement>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    v_flex().gap_3().child(heading(title, cx)).child(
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
    options: &[(T, Option<AppIcon>, &'static str)],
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
                .children(icon.map(|icon| Icon::new(icon).small().text_color(color)))
                .child(label)
                .on_click(move |_, _, cx| on_select(value, cx))
        }))
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.store.read(cx).settings().clone();
        let (scroll_id, content) = match self.tab {
            Tab::General => ("general", self.general(&settings, cx)),
            Tab::Appearance => ("appearance", self.appearance(&settings, cx)),
        };
        div()
            .relative()
            .size_full()
            .child(
                div()
                    // Each tab scrolls on its own.
                    .id(scroll_id)
                    .size_full()
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(em(760.))
                            .mx_auto()
                            .px_8()
                            // Starts below the tabs.
                            .pt(em(84.))
                            .pb_12()
                            .gap_8()
                            .children(content),
                    ),
            )
            .child(
                h_flex()
                    .absolute()
                    .top_5()
                    .left_0()
                    .right_0()
                    .justify_center()
                    .child(self.tab_bar(cx)),
            )
    }
}
