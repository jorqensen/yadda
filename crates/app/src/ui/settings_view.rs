//! The settings page: its areas in a sidebar, and the settings of the open one. Every change
//! applies right away.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, FontWeight, IntoElement, KeystrokeEvent,
    SharedString, Subscription, Window, div, prelude::*, relative,
};
use gpui_component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::notification::Notification;
use gpui_component::searchable_list::SearchableVec;
use gpui_component::select::{Select, SelectEvent, SelectState};
use gpui_component::switch::Switch;
use gpui_component::tooltip::Tooltip;
use gpui_component::{
    ActiveTheme, Disableable, Icon, IconName, IndexPath, Sizable, ThemeMode, WindowExt, h_flex,
    v_flex,
};
use yadda_win::{Edge, Hotkey, HotkeyError, Screen, Shell, TabSpot};

use super::backup::{self as backup_ui, when};
use super::em;
use super::icons::AppIcon;
use super::palette::{self, Palette, color};
use super::share;
use crate::backup::{Backups, DAYS_KEPT, Place};
use crate::logger;
use crate::mcp;
use crate::settings::{
    Accent, Animations, FormPosition, HotkeyMode, InsertMethod, SearchPosition, Settings, TabLook,
    TextSize, ThemePref, apply_autostart,
};
use crate::state::{self, AppState, SetHotkeyError};
use crate::store::Store;
use crate::store::share::Selection;

type Fonts = SelectState<SearchableVec<SharedString>>;

/// The first choice of font: no font of its own.
const WINDOWS_FONT: &str = "Windows default";
const THEME_COLUMNS: u16 = 4;
const SOURCE_URL: &str = "https://github.com/jorqensen/yadda";

/// What a setting belongs to. The first three follow the use of a snippet, from the hotkey to
/// the text in the other app; the rest is about Yadda itself.
#[derive(Clone, Copy, PartialEq)]
enum Area {
    /// The ways to open the search.
    Shortcuts,
    /// Where the search opens and what it lists.
    Layout,
    /// From picking a snippet to its text being in the other app.
    Inserting,
    Appearance,
    /// The snippets on disk: moving them in and out, and where they are.
    Data,
    /// What AI apps can do with the snippets.
    Ai,
    /// How Yadda runs on this PC, and about Yadda.
    System,
}

impl Area {
    const GROUPS: [(&'static str, &'static [Self]); 2] = [
        (
            "Spotlight",
            &[Self::Shortcuts, Self::Layout, Self::Inserting],
        ),
        (
            "General",
            &[Self::Appearance, Self::Data, Self::Ai, Self::System],
        ),
    ];

    fn icon(self) -> AppIcon {
        match self {
            Self::Shortcuts => AppIcon::Keyboard,
            Self::Layout => AppIcon::LayoutGrid,
            Self::Inserting => AppIcon::TextCursorInput,
            Self::Appearance => AppIcon::Palette,
            Self::Data => AppIcon::HardDrive,
            Self::Ai => AppIcon::Bot,
            Self::System => AppIcon::Monitor,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Shortcuts => "Shortcuts",
            Self::Layout => "Layout",
            Self::Inserting => "Inserting",
            Self::Appearance => "Appearance",
            Self::Data => "Data",
            Self::Ai => "AI",
            Self::System => "System",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Shortcuts => "Open Spotlight from any app, by keyboard or mouse.",
            Self::Layout => "Where Spotlight opens and what it shows.",
            Self::Inserting => "How forms open, and how snippets get into your app.",
            Self::Appearance => "How Yadda looks in all its windows.",
            Self::Data => "Move, share and back up your snippets.",
            Self::Ai => "Let AI apps like Claude find and write snippets for you.",
            Self::System => "How Yadda runs on this PC, and which version you have.",
        }
    }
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
    backups: Entity<Backups>,
    area: Area,
    recording: Option<Recording>,
    /// Result of the last hotkey change: (is_error, message).
    hotkey_status: Option<(bool, SharedString)>,
    /// The installed fonts, listed once the Appearance area is opened.
    fonts: Option<Entity<Fonts>>,
    /// Why deleting all snippets didn't finish the last time.
    erase_error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.global::<AppState>();
        let (store, backups) = (state.store.clone(), state.backups.clone());
        let subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe(&backups, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.stop_recording(cx);
                }
            }),
        ];
        Self {
            store,
            backups,
            area: Area::Shortcuts,
            recording: None,
            hotkey_status: None,
            fonts: None,
            erase_error: None,
            _subscriptions: subscriptions,
        }
    }

    fn open_area(&mut self, area: Area, window: &mut Window, cx: &mut Context<Self>) {
        self.area = area;
        if area == Area::Appearance && self.fonts.is_none() {
            self.fonts = Some(self.list_fonts(window, cx));
        }
        if area == Area::Data {
            self.backups.update(cx, |b, cx| b.refresh(cx));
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
                    (
                        false,
                        format!("Saved. Press {hotkey} to open Spotlight.").into(),
                    )
                }
                // Not a full combination yet: keep listening.
                Err(SetHotkeyError::Invalid(HotkeyError::NeedsModifier)) => (
                    true,
                    "Add Ctrl, Alt or Win, or use a function key like F8.".into(),
                ),
                Err(SetHotkeyError::Invalid(e)) => {
                    (true, format!("That doesn't work: {e}.").into())
                }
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

    /// The areas, in their groups.
    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        v_flex()
            .id("settings-areas")
            .flex_none()
            .w(em(208.))
            .h_full()
            .overflow_y_scroll()
            .px_3()
            .py_5()
            .gap_6()
            .border_r_1()
            .border_color(theme.border.opacity(0.6))
            .children(Area::GROUPS.map(|(group, areas)| {
                v_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .px_2p5()
                            .pb_1p5()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.muted_foreground)
                            .child(group),
                    )
                    .children(areas.iter().map(|&area| self.area_link(area, cx)))
            }))
    }

    fn area_link(&self, area: Area, cx: &Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let selected = area == self.area;
        let color = if selected {
            theme.accent_foreground
        } else {
            theme.muted_foreground
        };
        h_flex()
            .id(area.title())
            .h(em(34.))
            .px_2p5()
            .gap_2p5()
            .rounded(theme.radius)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .cursor_pointer()
            .when(selected, |d| d.bg(theme.accent))
            .when(!selected, |d| d.hover(|d| d.bg(theme.accent.opacity(0.5))))
            .child(Icon::new(area.icon()).small().text_color(color))
            .child(area.title())
            .on_click(cx.listener(move |this, _, window, cx| this.open_area(area, window, cx)))
    }

    fn inserting(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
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
        let method = row(
            "Method",
            "Paste is the fastest, and what you've copied stays on your clipboard. Type is for apps that block pasting. Auto types short snippets and pastes long ones.",
            false,
            insert_picker,
            cx,
        );
        section("Snippet text", vec![method], cx).into_any_element()
    }

    fn startup(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let store = self.store.clone();
        let autostart = Switch::new("autostart")
            .checked(settings.start_with_windows)
            .on_click(move |&checked, _, cx| {
                change(&store, |s| s.start_with_windows = checked, cx);
                apply_autostart(checked);
            });
        let autostart = row(
            "Start with Windows",
            "Opens Yadda in the background when you sign in.",
            false,
            autostart,
            cx,
        );
        card(vec![autostart], cx).into_any_element()
    }

    fn about(&self, cx: &mut Context<Self>) -> AnyElement {
        let source = Button::new("source-code")
            .icon(IconName::ExternalLink)
            .label("GitHub")
            .outline()
            .small()
            .on_click(|_, _, cx| cx.open_url(SOURCE_URL));
        let log_file = self.store.read(cx).data_dir().join(logger::FILE_NAME);
        let log = Button::new("open-log")
            .icon(AppIcon::FileText)
            .label("Open")
            .outline()
            .small()
            .on_click(move |_, _, cx| cx.open_with_system(&log_file));

        let version = row("Version", env!("CARGO_PKG_VERSION"), false, div(), cx);
        let source = row(
            "Source code",
            "Yadda is free and open source.",
            false,
            source,
            cx,
        );
        let log = row(
            "Log file",
            "Shows what went wrong, for when you report a problem.",
            false,
            log,
            cx,
        );
        section("About", vec![version, source, log], cx).into_any_element()
    }

    /// Whether AI apps can use the snippets; what they can do and how to connect one only while
    /// they can.
    fn ai(&self, settings: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let enabled = Switch::new("ai")
            .checked(settings.ai)
            .on_click(|&checked, _, cx| state::set_ai(checked, cx));
        let (enabled_text, failed) = match state::ai_error(cx) {
            Some(error) => (
                format!("AI apps can't connect. Turn this off and on to try again. {error}"),
                true,
            ),
            None => (
                "What they read is sent to the company behind the AI. They can never delete your snippets.".to_owned(),
                false,
            ),
        };
        let mut rows = vec![row(
            "Let AI apps use my snippets",
            enabled_text,
            failed,
            enabled,
            cx,
        )];
        if settings.ai {
            rows.push(connect_ai(cx));
        }
        let mut sections = vec![card(rows, cx).into_any_element()];
        if settings.ai {
            sections.push(ai_tools(&self.store, settings, cx));
        }
        sections
    }

    fn import_export(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = self.store.read(cx);
        let empty = store.snippets().is_empty() && store.folders().is_empty();

        let store = self.store.clone();
        let export = Button::new("export-all")
            .icon(AppIcon::Upload)
            .label("Export")
            .outline()
            .small()
            .disabled(empty)
            .on_click(move |_, window, cx| share::export(&store, Selection::All, window, cx));

        let store = self.store.clone();
        let import = Button::new("import")
            .icon(AppIcon::Download)
            .label("Import")
            .outline()
            .small()
            .on_click(move |_, window, cx| share::import(&store, window, cx));

        let export = row(
            "Export all snippets",
            "Saves your snippets and folders to one file, for another PC or as a backup.",
            false,
            export,
            cx,
        );
        let import = row(
            "Import snippets",
            "Adds the snippets from a Yadda file. The ones you have won't change.",
            false,
            import,
            cx,
        );
        section("Import and export", vec![export, import], cx).into_any_element()
    }

    fn backup(&self, cx: &mut Context<Self>) -> AnyElement {
        let places = self.backups.update(cx, |b, cx| b.places(cx));
        let now = yadda_win::local_now();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, place) in places.into_iter().enumerate() {
            let status = self.backups.read(cx).status(&place);
            let (name, detail) = match &place {
                Place::Folder { path } => ("Local folder", path.display().to_string()),
            };
            let state = match (&status.error, &status.last) {
                _ if status.busy => "Backing up…".to_owned(),
                (Some(error), _) => error.clone(),
                (None, Some(last)) => format!("Last backup: {}", when(last.at, now)),
                (None, None) => "Not backed up yet".to_owned(),
            };
            let failed = status.error.is_some() && !status.busy;
            let controls = self.place_controls(i, place, status.busy);
            let text = format!("{detail}\n{state}");
            rows.push(row(name, text, failed, controls, cx));
        }

        let backups = self.backups.clone();
        let add = Button::new("add-backup-place")
            .icon(AppIcon::Plus)
            .label("Add")
            .outline()
            .small()
            .dropdown_menu(move |menu, _, _| {
                let backups = backups.clone();
                menu.item(
                    PopupMenuItem::new("Local folder…")
                        .icon(AppIcon::Folder)
                        .on_click(move |_, window, cx| backup_ui::add_folder(&backups, window, cx)),
                )
            });
        rows.push(row(
            "Add a backup place",
            format!(
                "Yadda saves a copy of your snippets there shortly after you change them, and keeps the last {DAYS_KEPT} days."
            ),
            false,
            add,
            cx,
        ));
        section("Backup", rows, cx).into_any_element()
    }

    /// The buttons for the backup place at `i`.
    fn place_controls(&self, i: usize, place: Place, busy: bool) -> impl IntoElement + use<> {
        let (backups, from) = (self.backups.clone(), place.clone());
        let restore = Button::new(("restore-backup", i))
            .icon(IconName::Undo2)
            .label("Restore")
            .outline()
            .small()
            .on_click(move |_, window, cx| backup_ui::restore(&backups, from.clone(), window, cx));
        let backups = self.backups.clone();
        let more = Button::new(("backup-options", i))
            .icon(IconName::Ellipsis)
            .ghost()
            .small()
            .dropdown_menu(move |menu, _, _| {
                let (now, remove) = (backups.clone(), backups.clone());
                let (to, removed) = (place.clone(), place.clone());
                let Place::Folder { path } = place.clone();
                menu.item(
                    PopupMenuItem::new("Back up now")
                        .icon(AppIcon::Upload)
                        .disabled(busy)
                        .on_click(move |_, window, cx| {
                            backup_ui::back_up(&now, to.clone(), false, window, cx)
                        }),
                )
                .item(
                    PopupMenuItem::new("Open folder")
                        .icon(AppIcon::FolderOpen)
                        .on_click(move |_, _, cx| cx.open_with_system(&path)),
                )
                .separator()
                .item(
                    PopupMenuItem::new("Remove, keep its backups")
                        .icon(AppIcon::Trash)
                        .on_click(move |_, _, cx| {
                            remove.update(cx, |b, cx| b.remove(&removed, cx))
                        }),
                )
            });
        h_flex().gap_1().child(restore).child(more)
    }

    fn storage(&self, cx: &mut Context<Self>) -> AnyElement {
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
            0 => "You have all the examples.".to_owned(),
            1 => "Brings back the missing example. Your own snippets won't change.".to_owned(),
            n => {
                format!("Brings back the {n} missing examples. Your own snippets won't change.")
            }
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
                "Deletes your folders too, but keeps your settings.".into(),
                false,
            ),
        };

        let folder = row("Saved in", data_dir_text, false, open_dir, cx);
        let examples = row("Example snippets", restore_text, false, restore, cx);
        let everything = row("Delete all snippets", erase_text, erase_failed, erase, cx);
        section("Storage", vec![folder, examples, everything], cx).into_any_element()
    }

    fn confirm_erase(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let store = self.store.clone();
        let description = if store.read(cx).settings().backup_places.is_empty() {
            "This deletes all your snippets and folders, and Yadda's own copies of them. You can't undo it."
        } else {
            "This deletes all your snippets and folders, and Yadda's own copies of them. The backups in your backup places are kept."
        };
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (this, store) = (this.clone(), store.clone());
            alert
                .title("Delete all snippets?")
                .description(description)
                .ok_text("Delete all")
                .ok_variant(ButtonVariant::Danger)
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    let erased = store.update(cx, |store, cx| store.erase_library(cx));
                    let error = erased.err().map(|e| {
                        log::error!("couldn't delete all snippets: {e}");
                        format!("Some files couldn't be deleted: {e}").into()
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

        let mut theme = vec![row(
            "Mode",
            "System switches between light and dark along with Windows.",
            false,
            mode_picker,
            cx,
        )];
        // Only the themes that can be in use.
        if settings.theme != ThemePref::Dark {
            theme.push(self.themes(ThemeMode::Light, &settings.light_theme, cx));
        }
        if settings.theme != ThemePref::Light {
            theme.push(self.themes(ThemeMode::Dark, &settings.dark_theme, cx));
        }
        theme.push(row(
            "Accent color",
            "Used for buttons and highlights. The first color comes with your theme.",
            false,
            self.accents(settings.accent, cx),
            cx,
        ));

        let animations = row(
            "Animations",
            "System uses your Windows setting.",
            false,
            animations_picker,
            cx,
        );
        let font = row(
            "Font",
            "Choose any font installed on this PC.",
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
            "Size",
            "Applies to every window, including Spotlight and forms.",
            false,
            size_picker,
            cx,
        );
        vec![
            section("Theme", theme, cx).into_any_element(),
            section("Text", vec![font, size], cx).into_any_element(),
            section("Effects", vec![animations], cx).into_any_element(),
        ]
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
            .px_5()
            .py_4()
            .gap_3()
            .child(label(title))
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
            None if self.recording.is_some() => ("Press Esc to cancel.".into(), false),
            None => ("Click to choose new keys.".into(), false),
        };

        let hotkey_button = self.hotkey_button(settings.hotkey(), cx);

        let mode_picker = segmented(
            "hotkey-mode",
            &[
                (HotkeyMode::Everywhere, None, "All apps"),
                (HotkeyMode::Only, None, "Only these"),
                (HotkeyMode::Except, None, "All but these"),
            ],
            settings.hotkey_mode,
            move |mode, cx| state::change_hotkey_apps(|s| s.hotkey_mode = mode, cx),
            cx,
        );

        let scope_text = match settings.hotkey_mode {
            HotkeyMode::Everywhere => {
                "You can limit the hotkey to certain apps, or leave some out."
            }
            HotkeyMode::Only => "The hotkey only opens Spotlight in the apps below.",
            HotkeyMode::Except => {
                "The hotkey does nothing in the apps below, so they can use the keys themselves."
            }
        };
        let scope = row("Works in", scope_text, false, mode_picker, cx);
        // The apps belong to the choice above them, so they share its row.
        let scope = v_flex()
            .child(scope)
            .when(settings.hotkey_mode != HotkeyMode::Everywhere, |d| {
                d.child(div().px_5().pb_4().child(hotkey_apps(settings, cx)))
            })
            .into_any_element();

        let rows = vec![
            row("Keys", hotkey_text, hotkey_error, hotkey_button, cx),
            scope,
        ];
        section("Hotkey", rows, cx).into_any_element()
    }

    fn layout(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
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
                "Text cursor opens it where you're typing. In some apps, like browsers, it opens at the mouse instead.",
                false,
                position_picker,
                cx,
            ),
            row(
                "Number of results",
                "The most snippets Spotlight shows at once.",
                false,
                results_picker,
                cx,
            ),
            row(
                "Preview text",
                "Shows the start of each snippet next to its name. Turn it off to keep the text private when you share your screen.",
                false,
                shows_text,
                cx,
            ),
        ];
        card(rows, cx).into_any_element()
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
                "Center opens the form where Spotlight was. Text cursor opens it next to where you're typing.",
                false,
                position_picker,
                cx,
            ),
            row(
                "Always on top",
                "Keeps the form in front when you click on another window.",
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

/// Everything AI apps can do, each allowed on its own.
fn ai_tools(store: &Entity<Store>, settings: &Settings, cx: &App) -> AnyElement {
    let rows = mcp::TOOLS.iter().map(|tool| {
        let store = store.clone();
        let allowed = Switch::new(tool.id)
            .checked(settings.ai_allows(tool.id))
            .on_click(move |&checked, _, cx| {
                change(&store, |s| s.allow_ai_tool(tool.id, checked), cx)
            });
        row(tool.title, tool.description, false, allowed, cx)
    });
    section("What AI apps can do", rows.collect(), cx).into_any_element()
}

/// Copies what the user gives an AI app to connect it.
fn connect_ai(cx: &App) -> AnyElement {
    let exe = mcp::exe();
    let text = if exe.is_some() {
        "Copy the setup and add it to the app's MCP settings, then restart the app. You only do this once for each app."
    } else {
        "yadda-mcp.exe is missing from the folder Yadda is in. Install Yadda again to get it back."
    };
    let missing = exe.is_none();
    let copy = Button::new("copy-ai-setup")
        .icon(AppIcon::Copy)
        .label("Copy setup")
        .outline()
        .small()
        .dropdown_caret(true)
        .disabled(missing)
        .dropdown_menu(move |menu, _, _| {
            let Some(exe) = &exe else {
                return menu;
            };
            let setups = [
                ("For Claude Desktop, Cursor and similar", mcp::config(exe)),
                ("For Claude Code", mcp::claude_code_command(exe)),
            ];
            setups.into_iter().fold(menu, |menu, (name, setup)| {
                menu.item(PopupMenuItem::new(name).on_click(move |_, window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(setup.clone()));
                    window.push_notification(Notification::success("Setup copied."), cx);
                }))
            })
        });
    row("Connect an app", text, missing, copy, cx)
}

/// The tab on the screen edge; how it looks and where it is only while it's on.
fn edge_tab(settings: &Settings, cx: &App) -> AnyElement {
    let enabled = Switch::new("edge-tab")
        .checked(settings.edge_tab)
        .on_click(|&checked, _, cx| state::change_edge_tab(|s| s.edge_tab = checked, cx));
    let mut rows = vec![row(
        "Enable",
        "Adds a small tab at the edge of your screen. Click it to open Spotlight. It hides when an app is fullscreen.",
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
            "Style",
            "Bookmark sits against the edge. Button sits just off it.",
            false,
            look,
            cx,
        ));
        rows.push(row(
            "Position",
            "Pick a spot, or drag the tab along any edge of the screen.",
            false,
            tab_position(settings.tab_spot()),
            cx,
        ));
        let screens = yadda_win::screens();
        if screens.len() > 1 {
            rows.push(row(
                "Screen",
                "If this screen isn't connected, the tab moves to your main one.",
                false,
                tab_screen(settings, screens),
                cx,
            ));
        }
    }
    section("Edge tab", rows, cx).into_any_element()
}

/// The edges and corners to pick from. Dragged somewhere along an edge, the tab counts as on
/// that edge.
fn tab_position(current: TabSpot) -> impl IntoElement {
    const SPOTS: [(&str, Edge, u16); 8] = [
        ("Top left", Edge::Top, 0),
        ("Top", Edge::Top, 500),
        ("Top right", Edge::Top, 1000),
        ("Left", Edge::Left, 500),
        ("Right", Edge::Right, 500),
        ("Bottom left", Edge::Bottom, 0),
        ("Bottom", Edge::Bottom, 500),
        ("Bottom right", Edge::Bottom, 1000),
    ];
    let is_current = move |edge: Edge, along: u16| {
        let corner = |along: u16| (along == 0, along == 1000);
        current.edge == edge && corner(current.along) == corner(along)
    };
    let label = SPOTS
        .iter()
        .find(|&&(_, edge, along)| is_current(edge, along))
        .map_or("Pick a spot", |&(name, ..)| name);
    Button::new("tab-position")
        .label(label)
        .outline()
        .small()
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| {
            SPOTS.into_iter().fold(menu, |menu, (name, edge, along)| {
                menu.item(
                    PopupMenuItem::new(name)
                        .checked(is_current(edge, along))
                        .on_click(move |_, _, cx| {
                            state::change_edge_tab(|s| s.set_tab_spot(TabSpot { edge, along }), cx)
                        }),
                )
            })
        })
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
                "Add an app. Until you do, the hotkey only works in Yadda.",
            )
        } else {
            (
                theme.muted_foreground,
                "No apps added yet, so it works everywhere.",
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
            let mut open = yadda_win::running_apps();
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
                .border_color(if selected { theme.ring } else { theme.border })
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
                .when(selected, |d| d.font_weight(FontWeight::MEDIUM))
                .when(!selected, |d| d.text_color(theme.muted_foreground))
                .child(p.name),
        )
}

/// The name of a setting.
fn label(text: &'static str) -> impl IntoElement {
    div().text_sm().font_weight(FontWeight::MEDIUM).child(text)
}

/// A card of rows with a heading above it.
fn section(title: &'static str, rows: Vec<AnyElement>, cx: &App) -> impl IntoElement {
    let heading = div().px_1().font_weight(FontWeight::SEMIBOLD).child(title);
    v_flex().gap_3().child(heading).child(card(rows, cx))
}

/// A rounded group of rows. On its own where a heading would only repeat what's in it.
fn card(rows: Vec<AnyElement>, cx: &App) -> impl IntoElement + use<> {
    let border = cx.theme().border.opacity(0.6);
    v_flex()
        .rounded_xl()
        .border_1()
        .border_color(border)
        .children(rows.into_iter().enumerate().map(|(i, row)| {
            div()
                .when(i > 0, |d| d.border_t_1().border_color(border))
                .child(row)
        }))
}

/// One setting: name and description on the left, its control on the right, or below them where
/// there's no room.
fn row(
    name: &'static str,
    description: impl Into<SharedString>,
    description_is_error: bool,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .px_5()
        .py_4()
        .flex_wrap()
        .gap_x_8()
        .gap_y_3()
        .child(
            v_flex()
                .flex_1()
                .min_w(em(200.))
                .gap_0p5()
                .child(label(name))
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
        let (scroll_id, sections) = match self.area {
            Area::Shortcuts => (
                "shortcuts",
                vec![self.hotkey(&settings, cx), edge_tab(&settings, cx)],
            ),
            Area::Layout => ("layout", vec![self.layout(&settings, cx)]),
            Area::Inserting => (
                "inserting",
                vec![self.forms(&settings, cx), self.inserting(&settings, cx)],
            ),
            Area::Appearance => ("appearance", self.appearance(&settings, cx)),
            Area::Data => (
                "data",
                vec![self.import_export(cx), self.backup(cx), self.storage(cx)],
            ),
            Area::Ai => ("ai", self.ai(&settings, cx)),
            Area::System => ("system", vec![self.startup(&settings, cx), self.about(cx)]),
        };
        let header = v_flex()
            .px_1()
            .gap_1()
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.area.title()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.area.description()),
            );
        // Not `h_flex`, which centers its children instead of stretching them.
        div().flex().size_full().child(self.sidebar(cx)).child(
            div()
                // Each area scrolls on its own.
                .id(scroll_id)
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_y_scroll()
                .child(
                    v_flex()
                        .w_full()
                        .max_w(em(760.))
                        .mx_auto()
                        .px_8()
                        .pt_8()
                        .pb_12()
                        .gap_8()
                        .child(header)
                        .children(sections),
                ),
        )
    }
}
