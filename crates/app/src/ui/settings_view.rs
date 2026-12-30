//! The settings page: its areas in a sidebar, and the settings of the open one. Every change
//! applies right away.
//!
//! Pages are flat: headings and space hold them together, not boxes. What belongs to another
//! setting is set in under it, and only what the user has added is in a box.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, FontWeight, IntoElement, KeystrokeEvent,
    SharedString, Subscription, Window, div, prelude::*, relative, svg,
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
use yadda_core::DateTime;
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
use crate::themes;
use crate::update::{Busy, Updates};

type Fonts = SelectState<SearchableVec<SharedString>>;

/// The first choice of font: no font of its own.
const WINDOWS_FONT: &str = "Windows default";
const THEME_COLUMNS: u16 = 4;
const SOURCE_URL: &str = "https://github.com/jorqensen/yadda";
const WEBSITE_URL: &str = "https://yadda.jorqensen.cloud";

/// The pages of the settings, each named after what someone would look for.
#[derive(Clone, Copy, PartialEq)]
enum Area {
    /// Starting with Windows, forms and how snippets are inserted.
    General,
    Appearance,
    /// The ways to open the search, where it opens and what it lists.
    Spotlight,
    /// The snippets on disk: backing them up, moving them in and out, and where they are.
    Storage,
    /// The MCP server: whether it's on, connecting to it, and the tools it has.
    Mcp,
    About,
}

impl Area {
    const ALL: [Self; 6] = [
        Self::General,
        Self::Appearance,
        Self::Spotlight,
        Self::Storage,
        Self::Mcp,
        Self::About,
    ];

    fn icon(self) -> AppIcon {
        match self {
            Self::General => AppIcon::Sliders,
            Self::Appearance => AppIcon::Palette,
            Self::Spotlight => AppIcon::Search,
            Self::Storage => AppIcon::HardDrive,
            Self::Mcp => AppIcon::Bot,
            Self::About => AppIcon::Info,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Spotlight => "Spotlight",
            Self::Storage => "Storage",
            Self::Mcp => "MCP",
            Self::About => "About",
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
    updates: Entity<Updates>,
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
        let updates = state.updates.clone();
        let subscriptions = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe(&backups, |_, _, cx| cx.notify()),
            cx.observe(&updates, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.stop_recording(cx);
                } else if this.area == Area::Appearance {
                    // The user may have been editing one of their themes.
                    state::reload_themes(cx);
                    cx.notify();
                }
            }),
        ];
        Self {
            store,
            backups,
            updates,
            area: Area::General,
            recording: None,
            hotkey_status: None,
            fonts: None,
            erase_error: None,
            _subscriptions: subscriptions,
        }
    }

    /// Opens the page with the updates.
    pub fn open_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_area(Area::About, window, cx);
    }

    fn open_area(&mut self, area: Area, window: &mut Window, cx: &mut Context<Self>) {
        self.area = area;
        if area == Area::Appearance {
            state::reload_themes(cx);
            if self.fonts.is_none() {
                self.fonts = Some(self.list_fonts(window, cx));
            }
        }
        if area == Area::Storage {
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
            None => (true, "That key can't be used.".into()),
            Some(hotkey) => match state::set_hotkey(hotkey, cx) {
                Ok(()) => {
                    self.recording = None;
                    (false, format!("Changed to {hotkey}.").into())
                }
                // Not a full combination yet: keep listening.
                Err(SetHotkeyError::Invalid(HotkeyError::NeedsModifier)) => (
                    true,
                    "Include Ctrl, Alt or Win, or use a function key.".into(),
                ),
                Err(SetHotkeyError::Invalid(e)) => (true, format!("Invalid hotkey: {e}.").into()),
                Err(SetHotkeyError::Register) => {
                    self.recording = None;
                    (true, format!("{hotkey} is in use by another app.").into())
                }
            },
        };
        self.hotkey_status = Some(status);
        cx.notify();
    }

    /// The list of areas.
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
            .gap_0p5()
            .border_r_1()
            .border_color(theme.border.opacity(0.6))
            .children(Area::ALL.map(|area| self.area_link(area, cx)))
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
        row(
            "Insert method",
            "Paste is fastest and restores your clipboard afterwards. Type works in apps that block pasting. Auto types short snippets and pastes long ones.",
            false,
            insert_picker,
            cx,
        )
    }

    fn startup(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let store = self.store.clone();
        let autostart = Switch::new("autostart")
            .checked(settings.start_with_windows)
            .on_click(move |&checked, _, cx| {
                change(&store, |s| s.start_with_windows = checked, cx);
                apply_autostart(checked);
            });
        row(
            "Start with Windows",
            "Runs in the background after you sign in.",
            false,
            autostart,
            cx,
        )
    }

    /// The app's icon, name and version, then updates and the log.
    fn about(&self, settings: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme();
        let (muted, fill, border) = (theme.muted_foreground, theme.muted, theme.border);
        let badge = || {
            h_flex()
                .h(em(28.))
                .px_3()
                .gap_1p5()
                .rounded_full()
                .border_1()
                .text_sm()
        };
        // Filled, as it can't be clicked; the links are outlined.
        let version = badge()
            .border_color(fill)
            .bg(fill)
            .text_color(muted)
            .child(concat!("Version ", env!("CARGO_PKG_VERSION")));
        let link = |icon: Icon, name: &'static str, url: &'static str| {
            badge()
                .id(name)
                .border_color(border)
                .cursor_pointer()
                .hover(|d| d.bg(fill))
                .child(icon.small().text_color(muted))
                .child(name)
                .on_click(move |_, _, cx| cx.open_url(url))
        };
        let details = h_flex()
            .flex_wrap()
            .gap_2()
            .child(version)
            .child(link(Icon::new(IconName::Github), "GitHub", SOURCE_URL))
            .child(link(Icon::new(AppIcon::Globe), "Website", WEBSITE_URL));
        let line = cx.theme().border.opacity(0.6);
        let top = h_flex()
            .pb_8()
            .border_b_1()
            .border_color(line)
            .gap_5()
            .child(app_icon(80.))
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_3xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Yadda"),
                    )
                    .child(details),
            );

        let data_dir = self.store.read(cx).data_dir().to_path_buf();
        let log_file = data_dir.join(logger::FILE_NAME);
        let clear = Button::new("clear-log")
            .icon(AppIcon::Trash)
            .label("Clear")
            .ghost()
            .small()
            .on_click(move |_, window, cx| {
                let note = match logger::clear(&data_dir) {
                    Ok(()) => Notification::success("Log cleared."),
                    Err(e) => {
                        log::warn!("couldn't clear the log: {e}");
                        Notification::error("Couldn't clear the log.")
                    }
                };
                window.push_notification(note, cx);
            });
        let open = Button::new("open-log")
            .icon(AppIcon::FileText)
            .label("Open")
            .outline()
            .small()
            .on_click(move |_, _, cx| cx.open_with_system(&log_file));
        let log = row(
            "Log file",
            "Useful when reporting a problem.",
            false,
            h_flex().gap_1().child(clear).child(open),
            cx,
        );
        let [check, automatic] = updates(&self.updates, settings, cx);
        vec![
            top.into_any_element(),
            group(vec![check, automatic, log]).into_any_element(),
        ]
    }

    /// The MCP server; how to connect to it and its tools only while it's on.
    fn mcp(&self, settings: &Settings, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let enabled = Switch::new("mcp-server")
            .checked(settings.ai)
            .on_click(|&checked, _, cx| state::set_ai(checked, cx));
        let (enabled_text, failed) = match state::ai_error(cx) {
            Some(error) => (
                format!("The server couldn't start. Turn it off and on to try again. {error}"),
                true,
            ),
            None => (
                "Gives AI apps like Claude and Cursor access to your snippets. What they read is sent to their AI provider.".to_owned(),
                false,
            ),
        };
        let enabled = row("Enable MCP server", enabled_text, failed, enabled, cx);
        let mut rows = vec![enabled];
        if settings.ai {
            rows.push(mcp_setup(cx));
        }
        let mut sections = vec![group(rows).into_any_element()];
        if settings.ai {
            sections.push(mcp_tools(&self.store, settings, cx));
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
            "Saves all snippets and folders to a .yadda file.",
            false,
            export,
            cx,
        );
        let import = row(
            "Import snippets",
            "Adds snippets from a .yadda file. Existing snippets aren't changed.",
            false,
            import,
            cx,
        );
        section("Import and export", vec![export, import], cx).into_any_element()
    }

    /// The folders backed up to. They're things the user added rather than settings, so they're
    /// the only thing in a box.
    fn backup(&self, cx: &mut Context<Self>) -> AnyElement {
        let places = self.backups.update(cx, |b, cx| b.places(cx));
        let now = yadda_win::local_now();
        let items: Vec<_> = places
            .into_iter()
            .enumerate()
            .map(|(i, place)| self.backup_place(i, place, now, cx))
            .collect();

        let backups = self.backups.clone();
        let add = Button::new("add-backup-folder")
            .icon(AppIcon::Plus)
            .label("Add folder")
            .outline()
            .small()
            .on_click(move |_, window, cx| backup_ui::add_folder(&backups, window, cx));

        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let intro = h_flex()
            .gap_8()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_xs().text_color(muted).child(format!(
                        "Backs up your snippets automatically when they change. The last {DAYS_KEPT} days of backups are kept."
                    ))),
            )
            .child(div().flex_none().child(add));
        let list = v_flex()
            .px_4()
            .py_2()
            .rounded_xl()
            .bg(theme.muted.opacity(0.4))
            .when(items.is_empty(), |d| {
                d.py_4().child(div().text_xs().text_color(muted).child(
                    "No backup folders. Choose one on another drive or in cloud storage such as OneDrive.",
                ))
            })
            .children(items);
        v_flex()
            .gap_3()
            .child(heading("Backup", cx))
            .child(intro)
            .child(list)
            .into_any_element()
    }

    /// Where a backup goes, and when it last did.
    fn backup_place(
        &self,
        i: usize,
        place: Place,
        now: Option<DateTime>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let status = self.backups.read(cx).status(&place);
        let Place::Folder { path } = &place;
        let path = path.display().to_string();
        let state = match (&status.error, &status.last) {
            _ if status.busy => "Backing up…".to_owned(),
            (Some(error), _) => error.clone(),
            (None, Some(last)) => format!("Last backup: {}", when(last.at, now)),
            (None, None) => "Not backed up yet".to_owned(),
        };
        let color = if status.error.is_some() && !status.busy {
            theme.danger
        } else {
            theme.muted_foreground
        };
        h_flex()
            .py_2()
            .gap_3()
            .child(
                Icon::new(AppIcon::Folder)
                    .small()
                    .flex_none()
                    .text_color(color),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().child(path))
                    .child(div().text_xs().text_color(color).child(state)),
            )
            .child(
                div()
                    .flex_none()
                    .child(self.place_controls(i, place, status.busy)),
            )
    }

    /// The buttons for the backup place at `i`.
    fn place_controls(&self, i: usize, place: Place, busy: bool) -> impl IntoElement + use<> {
        let (backups, from) = (self.backups.clone(), place.clone());
        let restore = Button::new(("restore-backup", i))
            .label("Restore")
            .ghost()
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

    fn library(&self, cx: &mut Context<Self>) -> AnyElement {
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
            0 => "No examples are missing.".to_owned(),
            1 => "Restores 1 missing example.".to_owned(),
            n => format!("Restores {n} missing examples."),
        };

        let erase = Button::new("delete-all-snippets")
            .icon(AppIcon::Trash)
            .label("Delete")
            .danger()
            .small()
            .on_click(cx.listener(|this, _, window, cx| this.confirm_erase(window, cx)));
        let (erase_text, erase_failed) = match &self.erase_error {
            Some(error) => (error.clone(), true),
            None => ("Also deletes all folders. Settings are kept.".into(), false),
        };

        let folder = row("Data folder", data_dir_text, false, open_dir, cx);
        let examples = row("Example snippets", restore_text, false, restore, cx);
        let everything = row("Delete all snippets", erase_text, erase_failed, erase, cx);
        section("Library", vec![folder, examples, everything], cx).into_any_element()
    }

    fn confirm_erase(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let store = self.store.clone();
        let description = if store.read(cx).settings().backup_places.is_empty() {
            "All snippets and folders will be permanently deleted, including the copies in Yadda's data folder. This can't be undone."
        } else {
            "All snippets and folders will be deleted, including the copies in Yadda's data folder. Backups in your backup folders are kept."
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

        let mode = row(
            "Color mode",
            "System follows your Windows setting.",
            false,
            mode_picker,
            cx,
        );
        let accent = row(
            "Accent color",
            "",
            false,
            self.accents(settings.accent, cx),
            cx,
        );
        let animations = row(
            "Animations",
            "System follows your Windows setting.",
            false,
            animations_picker,
            cx,
        );
        let font = row(
            "Font",
            "",
            false,
            div().w(em(220.)).children(self.fonts.as_ref().map(|fonts| {
                Select::new(fonts)
                    .small()
                    .search_placeholder("Search fonts")
                    .placeholder("Not installed")
            })),
            cx,
        );
        let size = row("Text size", "", false, size_picker, cx);
        let custom = self.custom_themes(cx);
        // The themes take the most room, so they come after everything else.
        let mut sections =
            vec![group(vec![mode, accent, font, size, animations, custom]).into_any_element()];
        // Only the themes that can be in use.
        if settings.theme != ThemePref::Dark {
            sections.push(self.themes(ThemeMode::Light, &settings.light_theme, cx));
        }
        if settings.theme != ThemePref::Light {
            sections.push(self.themes(ThemeMode::Dark, &settings.dark_theme, cx));
        }
        sections
    }

    /// The folder with the user's own themes, and what's wrong with those that don't load.
    fn custom_themes(&self, cx: &App) -> AnyElement {
        let data_dir = self.store.read(cx).data_dir().to_owned();
        let open_dir = Button::new("open-themes-dir")
            .icon(AppIcon::FolderOpen)
            .label("Open folder")
            .outline()
            .small()
            .on_click(move |_, _, _| {
                let opened = themes::create_folder(&data_dir)
                    .and_then(|dir| std::process::Command::new("explorer").arg(dir).spawn());
                if let Err(e) = opened {
                    log::warn!("couldn't open the themes folder: {e}");
                }
            });
        let errors = &cx.global::<AppState>().themes.errors;
        let (text, failed) = if errors.is_empty() {
            ("Each theme is a JSON file.".to_owned(), false)
        } else {
            (errors.join("\n"), true)
        };
        row("Custom themes", text, failed, open_dir, cx)
    }

    /// A grid of the themes for `mode` to pick from, each drawn in its own colors.
    fn themes(&self, mode: ThemeMode, current: &str, cx: &App) -> AnyElement {
        let title = if mode.is_dark() {
            "Dark theme"
        } else {
            "Light theme"
        };
        let themes = &cx.global::<AppState>().themes;
        let current = &themes.find(mode, current).id;
        let all = palette::built_in(mode).iter().chain(themes.custom(mode));
        v_flex()
            .gap_4()
            .child(heading(title, cx))
            .child(
                div()
                    .grid()
                    .grid_cols(THEME_COLUMNS)
                    .gap_4()
                    .children(all.map(|p| {
                        let store = self.store.clone();
                        let id = p.id.to_string();
                        theme_tile(title, p, p.id == *current, cx).on_click(move |_, _, cx| {
                            change_appearance(
                                &store,
                                |s| {
                                    let id = id.clone();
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
                Accent::Theme => "Theme default",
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
            None => ("Click to change.".into(), false),
        };

        let hotkey_button = self.hotkey_button(settings.hotkey(), cx);

        let mode_picker = segmented(
            "hotkey-mode",
            &[
                (HotkeyMode::Everywhere, None, "All apps"),
                (HotkeyMode::Only, None, "Only selected"),
                (HotkeyMode::Except, None, "All except selected"),
            ],
            settings.hotkey_mode,
            move |mode, cx| state::change_hotkey_apps(|s| s.hotkey_mode = mode, cx),
            cx,
        );

        let scope_text = match settings.hotkey_mode {
            HotkeyMode::Everywhere => "",
            HotkeyMode::Only => "The hotkey only works in the apps below.",
            HotkeyMode::Except => "The hotkey is ignored in the apps below.",
        };
        let scope = row("Active in", scope_text, false, mode_picker, cx);
        let apps = (settings.hotkey_mode != HotkeyMode::Everywhere).then(|| {
            div()
                .py_2()
                .child(hotkey_apps(settings, cx))
                .into_any_element()
        });
        let scope = with_options(scope, apps.into_iter().collect());

        let rows = vec![
            row(
                "Open Spotlight",
                hotkey_text,
                hotkey_error,
                hotkey_button,
                cx,
            ),
            scope,
        ];
        section("Hotkey", rows, cx).into_any_element()
    }

    fn spotlight_window(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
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

        let rows = vec![
            row(
                "Position",
                "Text cursor falls back to the mouse in apps that don't report where the cursor is, such as browsers.",
                false,
                position_picker,
                cx,
            ),
            row("Maximum results", "", false, results_picker, cx),
        ];
        section("Window", rows, cx).into_any_element()
    }

    fn forms(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let store = self.store.clone();
        let position_picker = segmented(
            "form-position",
            &[
                (FormPosition::Center, None, "Same as Spotlight"),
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
            row("Position", "", false, position_picker, cx),
            row(
                "Always on top",
                "Keeps the form above other windows.",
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
                    .child("Press a hotkey…")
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

/// The MCP server's tools, each allowed on its own.
fn mcp_tools(store: &Entity<Store>, settings: &Settings, cx: &App) -> AnyElement {
    let rows = mcp::TOOLS.iter().map(|tool| {
        let store = store.clone();
        let allowed = Switch::new(tool.id)
            .checked(settings.ai_allows(tool.id))
            .on_click(move |&checked, _, cx| {
                change(&store, |s| s.allow_ai_tool(tool.id, checked), cx)
            });
        option_row(tool.title, tool.description, false, allowed, cx)
    });
    section("Tools", rows.collect(), cx).into_any_element()
}

/// Copies the configuration that connects an MCP client.
fn mcp_setup(cx: &App) -> AnyElement {
    let exe = mcp::exe();
    let text = if exe.is_some() {
        "Add this to the MCP settings of each app you want to connect, then restart the app."
    } else {
        "yadda-mcp.exe is missing from Yadda's folder. Reinstall Yadda to restore it."
    };
    let missing = exe.is_none();
    let copy = Button::new("copy-mcp-config")
        .icon(AppIcon::Copy)
        .label("Copy")
        .outline()
        .small()
        .dropdown_caret(true)
        .disabled(missing)
        .dropdown_menu(move |menu, _, _| {
            let Some(exe) = &exe else {
                return menu;
            };
            let setups = [
                ("JSON (Claude Desktop, Cursor and others)", mcp::config(exe)),
                ("Command (Claude Code)", mcp::claude_code_command(exe)),
            ];
            setups.into_iter().fold(menu, |menu, (name, setup)| {
                menu.item(PopupMenuItem::new(name).on_click(move |_, window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(setup.clone()));
                    window.push_notification(Notification::success("Configuration copied."), cx);
                }))
            })
        });
    row("Client configuration", text, missing, copy, cx)
}

/// The tab on the screen edge; how it looks and where it is only while it's on.
fn edge_tab(settings: &Settings, cx: &App) -> AnyElement {
    let enabled = Switch::new("edge-tab")
        .checked(settings.edge_tab)
        .on_click(|&checked, _, cx| state::change_edge_tab(|s| s.edge_tab = checked, cx));
    let enabled = row(
        "Show edge tab",
        "A tab at the edge of the screen that opens Spotlight. Hidden while an app is fullscreen.",
        false,
        enabled,
        cx,
    );
    let mut options = Vec::new();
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
        options.push(option_row("Style", "", false, look, cx));
        options.push(option_row(
            "Position",
            "You can also drag the tab along the edges of the screen.",
            false,
            tab_position(settings.tab_spot()),
            cx,
        ));
        let screens = yadda_win::screens();
        if screens.len() > 1 {
            options.push(option_row(
                "Display",
                "The main display is used when this one isn't connected.",
                false,
                tab_screen(settings, screens),
                cx,
            ));
        }
    }
    let tab = with_options(enabled, options);
    section("Edge tab", vec![tab], cx).into_any_element()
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
        .map_or("Custom", |&(name, ..)| name);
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
        || "Main display".to_owned(),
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
                "No apps selected. The hotkey only works in Yadda.",
            )
        } else {
            (
                theme.muted_foreground,
                "No apps selected. The hotkey works everywhere.",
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
                return menu.label("No other apps are running");
            }
            open.into_iter().fold(
                menu.max_h(gpui::px(320.))
                    .scrollable(true)
                    .label("Running apps"),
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
                .child(SharedString::from(p.name.to_string())),
        )
}

/// Finding a newer version and installing it, and doing the first by itself.
fn updates(updates: &Entity<Updates>, settings: &Settings, cx: &App) -> [AnyElement; 2] {
    let state = updates.read(cx);
    let (name, text) = match (state.available(), state.checked()) {
        (Some(release), _) => (
            "Update available",
            match state.busy() {
                Some(Busy::Downloading) => format!("Downloading version {}…", release.version),
                _ => format!("Version {}", release.version),
            },
        ),
        (None, _) if state.busy().is_some() => ("Check for updates", "Checking…".to_owned()),
        (None, Some(at)) => (
            "Check for updates",
            format!(
                "You have the latest version. Last checked: {}",
                when(at, yadda_win::local_now())
            ),
        ),
        (None, None) => ("Check for updates", "Last checked: never".to_owned()),
    };
    let button = Button::new("update")
        .small()
        .disabled(state.busy().is_some());
    let entity = updates.clone();
    let button = if state.available().is_some() {
        let label = if state.is_installed() {
            "Update and restart"
        } else {
            "Download"
        };
        button
            .label(label)
            .primary()
            .on_click(move |_, _, cx| entity.update(cx, |u, cx| u.install(cx)))
    } else {
        button
            .label("Check")
            .outline()
            .on_click(move |_, _, cx| entity.update(cx, |u, cx| u.check(cx)))
    };
    let text = state.error().map_or(text, str::to_owned);
    let failed = state.error().is_some();

    let automatic = Switch::new("automatic-updates")
        .checked(settings.check_for_updates)
        .on_click(|&checked, _, cx| {
            let store = cx.global::<AppState>().store.clone();
            change(&store, |s| s.check_for_updates = checked, cx);
        });
    [
        row(name, text, failed, button, cx),
        row(
            "Check for updates automatically",
            "Looks for a new version on GitHub once a day and notifies you.",
            false,
            automatic,
            cx,
        ),
    ]
}

/// The app icon, laid out as in `branding/kit/icons/app-icon.svg`.
fn app_icon(size: f32) -> impl IntoElement {
    // A length in that file, which is 256 by 256.
    let at = |v: f32| em(v * size / 256.);
    div()
        .relative()
        .flex_none()
        .size(at(256.))
        .rounded(at(56.))
        .bg(color(palette::YELLOW))
        .child(
            // The bird, with the margin its own file has.
            svg()
                .path("logo/symbol.svg")
                .absolute()
                .left(at(39.3))
                .top(at(39.3))
                .size(at(177.4))
                .text_color(color(palette::INK)),
        )
}

/// The name of a setting.
fn label(text: &'static str) -> impl IntoElement {
    div().text_sm().font_weight(FontWeight::MEDIUM).child(text)
}

/// The name of a part of a page, over a line.
fn heading(title: &'static str, cx: &App) -> impl IntoElement + use<> {
    div()
        .pb_2()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.6))
        .font_weight(FontWeight::SEMIBOLD)
        .child(title)
}

/// Settings under a heading.
fn section(title: &'static str, rows: Vec<AnyElement>, cx: &App) -> impl IntoElement + use<> {
    v_flex()
        .gap_1()
        .child(heading(title, cx))
        .child(group(rows))
}

/// Settings that go together. On its own at the top of a page, where a heading would only repeat
/// the page's title.
fn group(rows: Vec<AnyElement>) -> impl IntoElement + use<> {
    v_flex().children(rows)
}

/// One setting. The description is left out if it's empty: only for what the name and the control
/// don't already say.
fn row(
    name: &'static str,
    description: impl Into<SharedString>,
    description_is_error: bool,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    setting(label(name), description, description_is_error, control, cx)
        .py_3()
        .into_any_element()
}

/// A smaller setting: one that belongs to another, or one of a list of the same kind.
fn option_row(
    name: &'static str,
    description: impl Into<SharedString>,
    description_is_error: bool,
    control: impl IntoElement,
    cx: &App,
) -> AnyElement {
    let name = div().text_sm().child(name);
    setting(name, description, description_is_error, control, cx)
        .py_2()
        .into_any_element()
}

/// A setting with those that belong to it set in below.
fn with_options(setting: AnyElement, options: Vec<AnyElement>) -> AnyElement {
    if options.is_empty() {
        return setting;
    }
    v_flex()
        .child(setting)
        .child(v_flex().mb_3().pl_4().children(options))
        .into_any_element()
}

/// Name and description on the left, the control on the right, or below them where there's no
/// room.
fn setting(
    name: impl IntoElement,
    description: impl Into<SharedString>,
    description_is_error: bool,
    control: impl IntoElement,
    cx: &App,
) -> gpui::Div {
    let theme = cx.theme();
    let description = description.into();
    h_flex()
        .flex_wrap()
        .gap_x_8()
        .gap_y_3()
        .child(
            v_flex()
                .flex_1()
                .min_w(em(200.))
                .gap_0p5()
                .child(name)
                .when(!description.is_empty(), |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(if description_is_error {
                                theme.danger
                            } else {
                                theme.muted_foreground
                            })
                            .child(description),
                    )
                }),
        )
        .child(div().flex_none().child(control))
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
            Area::General => (
                "general",
                vec![
                    group(vec![
                        self.startup(&settings, cx),
                        self.inserting(&settings, cx),
                    ])
                    .into_any_element(),
                    self.forms(&settings, cx),
                ],
            ),
            Area::Appearance => ("appearance", self.appearance(&settings, cx)),
            Area::Spotlight => (
                "spotlight",
                vec![
                    self.hotkey(&settings, cx),
                    self.spotlight_window(&settings, cx),
                    edge_tab(&settings, cx),
                ],
            ),
            Area::Storage => (
                "storage",
                vec![self.backup(cx), self.import_export(cx), self.library(cx)],
            ),
            Area::Mcp => ("mcp", self.mcp(&settings, cx)),
            Area::About => ("about", self.about(&settings, cx)),
        };
        let title = div()
            .text_xl()
            .font_weight(FontWeight::SEMIBOLD)
            .child(self.area.title());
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
                        // This one has the app's icon and name instead.
                        .when(self.area != Area::About, |d| d.child(title))
                        .children(sections),
                ),
        )
    }
}
