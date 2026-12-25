//! The settings page: its tabs, and the settings of the open one. Every change applies right
//! away.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, IntoElement, KeystrokeEvent, SharedString, Subscription,
    Window, div, prelude::*, relative,
};
use gpui_component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::searchable_list::SearchableVec;
use gpui_component::select::{Select, SelectEvent, SelectState};
use gpui_component::switch::Switch;
use gpui_component::tooltip::Tooltip;
use gpui_component::{
    ActiveTheme, Disableable, Icon, IconName, IndexPath, Sizable, ThemeMode, WindowExt, h_flex,
    v_flex,
};
use snippets_win::{Edge, Hotkey, HotkeyError, Screen, Shell, TabSpot};

use super::em;
use super::icons::AppIcon;
use super::palette::{self, Palette, color};
use crate::settings::{
    Accent, Animations, FormPosition, HotkeyMode, InsertMethod, SearchPosition, Settings, TabLook,
    TextSize, ThemePref, apply_autostart,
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
    /// How the search and form windows open and behave.
    Windows,
    Appearance,
    /// What's on disk.
    Storage,
}

impl Tab {
    const ALL: [(Self, AppIcon, &'static str); 4] = [
        (Self::General, AppIcon::Settings, "General"),
        (Self::Windows, AppIcon::Search, "Search & forms"),
        (Self::Appearance, AppIcon::Palette, "Appearance"),
        (Self::Storage, AppIcon::HardDrive, "Storage"),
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
    /// Why deleting all snippets didn't finish the last time.
    erase_error: Option<SharedString>,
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
            erase_error: None,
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
        vec![
            self.hotkey(settings, cx),
            section("Inserting", vec![inserting], cx).into_any_element(),
            section("App", vec![startup], cx).into_any_element(),
        ]
    }

    fn storage(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let store = self.store.read(cx);
        let data_dir = store.data_dir().to_owned();
        let data_dir_text = data_dir.display().to_string();
        let missing = store.missing_examples().len();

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

        let store = self.store.clone();
        let restore = Button::new("restore-examples")
            .icon(IconName::Undo2)
            .label("Restore")
            .outline()
            .small()
            .disabled(missing == 0)
            .on_click(move |_, _, cx| store.update(cx, |store, cx| store.restore_examples(cx)));
        let restore_text = match missing {
            0 => "All the examples are in your library.".to_owned(),
            1 => {
                "Adds back the example you deleted. Your own snippets stay as they are.".to_owned()
            }
            n => format!(
                "Adds back the {n} examples that are missing. Your own snippets stay as they are."
            ),
        };

        let erase = Button::new("delete-all-snippets")
            .icon(AppIcon::Trash)
            .label("Delete")
            .danger()
            .small()
            .on_click(cx.listener(|this, _, window, cx| this.confirm_erase(window, cx)));
        let (erase_text, erase_failed) = match &self.erase_error {
            Some(error) => (error.clone(), true),
            None => (
                "Folders are deleted too. Your settings stay as they are.".into(),
                false,
            ),
        };

        let folder = row("Data folder", data_dir_text, false, open_dir, cx);
        let examples = row("Restore examples", restore_text, false, restore, cx);
        let everything = row("Delete all snippets", erase_text, erase_failed, erase, cx);
        vec![
            section("Data", vec![folder, examples], cx).into_any_element(),
            section("Reset", vec![everything], cx).into_any_element(),
        ]
    }

    fn confirm_erase(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let store = self.store.clone();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (this, store) = (this.clone(), store.clone());
            alert
                .title("Delete all snippets?")
                .description(
                    "All your snippets and folders are deleted, including the backup files. This can't be undone.",
                )
                .ok_text("Delete all")
                .ok_variant(ButtonVariant::Danger)
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    let erased = store.update(cx, |store, cx| store.erase_library(cx));
                    let error = erased.err().map(|e| {
                        log::error!("couldn't delete all snippets: {e}");
                        format!("Some files in the data folder couldn't be deleted: {e}").into()
                    });
                    let _ = this.update(cx, |this, cx| {
                        this.erase_error = error;
                        cx.notify();
                    });
                    true
                })
        });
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

    fn hotkey(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let (hotkey_text, hotkey_error) = match &self.hotkey_status {
            Some((error, message)) => (message.clone(), *error),
            None if self.recording.is_some() => ("Esc cancels.".into(), false),
            None => ("Click the keys to change them.".into(), false),
        };

        let hotkey_button = self.hotkey_button(settings.hotkey(), cx);

        let mode_picker = segmented(
            "hotkey-mode",
            &[
                (HotkeyMode::Everywhere, None, "Everywhere"),
                (HotkeyMode::Only, None, "Only in"),
                (HotkeyMode::Except, None, "Except in"),
            ],
            settings.hotkey_mode,
            move |mode, cx| state::change_hotkey_apps(|s| s.hotkey_mode = mode, cx),
            cx,
        );

        let scope = row(
            "Where it works",
            "Everywhere, only in the apps you pick, or everywhere except in them. Other apps get the keys themselves.",
            false,
            mode_picker,
            cx,
        );
        // The apps belong to the choice above them, so they share its row.
        let scope = v_flex()
            .child(scope)
            .when(settings.hotkey_mode != HotkeyMode::Everywhere, |d| {
                d.child(div().px_5().pb_4().child(hotkey_apps(settings, cx)))
            })
            .into_any_element();

        let rows = vec![
            row(
                "Open the search",
                hotkey_text,
                hotkey_error,
                hotkey_button,
                cx,
            ),
            scope,
        ];
        section("Hotkey", rows, cx).into_any_element()
    }

    fn search(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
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

/// The tab on the screen edge; how it looks and where it is only while it's on.
fn edge_tab(settings: &Settings, cx: &App) -> AnyElement {
    let enabled = Switch::new("edge-tab")
        .checked(settings.edge_tab)
        .on_click(|&checked, _, cx| state::change_edge_tab(|s| s.edge_tab = checked, cx));
    let mut rows = vec![row(
        "Show a tab",
        "Click it to open the search without the keyboard. It hides while something is fullscreen.",
        false,
        enabled,
        cx,
    )];
    if settings.edge_tab {
        let look = segmented(
            "tab-look",
            &[
                (TabLook::Bookmark, None, "Bookmark"),
                (TabLook::Button, None, "Button"),
            ],
            settings.edge_tab_look,
            |look, cx| state::change_edge_tab(|s| s.edge_tab_look = look, cx),
            cx,
        );
        rows.push(row(
            "Look",
            "A tab on the edge, or a button just off it.",
            false,
            look,
            cx,
        ));
        rows.push(row(
            "Position",
            "Pick an edge or a corner, or drag the tab itself to anywhere along an edge.",
            false,
            tab_spots(settings.tab_spot(), cx),
            cx,
        ));
        let screens = snippets_win::screens();
        if screens.len() > 1 {
            rows.push(row(
                "Screen",
                "The main screen is used while the one you pick isn't connected.",
                false,
                tab_screen(settings, screens),
                cx,
            ));
        }
    }
    section("Tab on the screen edge", rows, cx).into_any_element()
}

/// A small screen with a button at each edge and corner.
fn tab_spots(current: TabSpot, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let spots = [
        [
            Some(("Top left", Edge::Top, 0)),
            Some(("Top", Edge::Top, 500)),
            Some(("Top right", Edge::Top, 1000)),
        ],
        [
            Some(("Left", Edge::Left, 500)),
            None,
            Some(("Right", Edge::Right, 500)),
        ],
        [
            Some(("Bottom left", Edge::Bottom, 0)),
            Some(("Bottom", Edge::Bottom, 500)),
            Some(("Bottom right", Edge::Bottom, 1000)),
        ],
    ];
    v_flex()
        .w(em(148.))
        .h(em(88.))
        .p_1()
        .justify_between()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.input)
        .children(spots.map(|line| {
            h_flex().justify_between().children(line.map(|spot| {
                let size = div().w(em(40.)).h(em(22.));
                let Some((name, edge, along)) = spot else {
                    return size.into_any_element();
                };
                // Dragged somewhere along an edge, it's still on that edge.
                let on = |along: u16| (along == 0, along == 1000);
                let selected = current.edge == edge && on(current.along) == on(along);
                size.id(name)
                    .rounded(theme.radius)
                    .cursor_pointer()
                    .bg(if selected { theme.primary } else { theme.muted })
                    .when(!selected, |d| d.hover(|d| d.bg(theme.primary.opacity(0.4))))
                    .tooltip(move |window, cx| Tooltip::new(name).build(window, cx))
                    .on_click(move |_, _, cx| {
                        state::change_edge_tab(|s| s.set_tab_spot(TabSpot { edge, along }), cx)
                    })
                    .into_any_element()
            }))
        }))
}

fn tab_screen(settings: &Settings, screens: Vec<Screen>) -> impl IntoElement + use<> {
    let main_name = screens.iter().find(|s| s.main).map_or_else(
        || "Main screen".to_owned(),
        |s| format!("{} (main)", s.name),
    );
    let current = settings.edge_tab_screen.clone();
    let picked = screens
        .iter()
        .find(|s| !s.main && Some(&s.id) == current.as_ref());
    let label = match (picked, &current) {
        (Some(screen), _) => screen.name.clone(),
        (None, Some(id)) if !screens.iter().any(|s| s.id == *id) => "Not connected".to_owned(),
        _ => main_name.clone(),
    };
    Button::new("tab-screen")
        .label(label)
        .outline()
        .small()
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| {
            let pick = |id: Option<String>| {
                move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                    let id = id.clone();
                    state::change_edge_tab(|s| s.edge_tab_screen = id, cx)
                }
            };
            let main = PopupMenuItem::new(main_name.clone())
                .checked(current.is_none())
                .on_click(pick(None));
            screens
                .iter()
                .filter(|s| !s.main)
                .fold(menu.item(main), |menu, screen| {
                    menu.item(
                        PopupMenuItem::new(screen.name.clone())
                            .checked(current.as_ref() == Some(&screen.id))
                            .on_click(pick(Some(screen.id.clone()))),
                    )
                })
        })
}

/// The apps the hotkey is limited to, each with a button to remove it, and one to add more.
fn hotkey_apps(settings: &Settings, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let apps = settings.hotkey_apps();
    let hint = apps.is_empty().then(|| {
        let (color, text) = if settings.hotkey_mode == HotkeyMode::Only {
            (
                theme.danger,
                "Add an app, or the hotkey only works in Snippets itself.",
            )
        } else {
            (
                theme.muted_foreground,
                "No apps yet, so it works everywhere.",
            )
        };
        div().text_xs().text_color(color).child(text)
    });
    let listed = apps.to_vec();
    let add = Button::new("add-hotkey-app")
        .icon(AppIcon::Plus)
        .label("Add app")
        .outline()
        .small()
        .dropdown_menu(move |menu, _, _| {
            let mut open = snippets_win::running_apps();
            open.retain(|app| !listed.iter().any(|l| l.eq_ignore_ascii_case(app)));
            if open.is_empty() {
                return menu.label("No other apps are open");
            }
            open.into_iter().fold(
                menu.max_h(gpui::px(320.))
                    .scrollable(true)
                    .label("Open now"),
                |menu, app| {
                    menu.item(PopupMenuItem::new(app.clone()).on_click(move |_, _, cx| {
                        let app = app.clone();
                        state::change_hotkey_apps(
                            |s| {
                                if let Some(apps) = s.hotkey_apps_mut() {
                                    apps.push(app);
                                }
                            },
                            cx,
                        )
                    }))
                },
            )
        });
    h_flex()
        .flex_wrap()
        .gap_1p5()
        .children(apps.iter().enumerate().map(|(i, app)| {
            let name = app.clone();
            h_flex()
                .h(em(26.))
                .pl_2p5()
                .pr_1()
                .gap_1()
                .rounded(theme.radius)
                .bg(theme.muted)
                .text_sm()
                .child(app.clone())
                .child(
                    Button::new(("remove-hotkey-app", i))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .tooltip("Remove")
                        .on_click(move |_, _, cx| {
                            state::change_hotkey_apps(
                                |s| {
                                    if let Some(apps) = s.hotkey_apps_mut() {
                                        apps.retain(|app| *app != name);
                                    }
                                },
                                cx,
                            )
                        }),
                )
        }))
        .child(add)
        .children(hint)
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
            Tab::Windows => (
                "windows",
                vec![
                    self.search(&settings, cx),
                    edge_tab(&settings, cx),
                    self.forms(&settings, cx),
                ],
            ),
            Tab::Appearance => ("appearance", self.appearance(&settings, cx)),
            Tab::Storage => ("storage", self.storage(cx)),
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
