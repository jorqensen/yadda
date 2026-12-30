//! App-wide state on the UI thread, and the actions the tray and windows share.

use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Sender;

use gpui::{
    App, AsyncApp, Bounds, Context, Entity, Global, Hsla, Rgba, TitlebarOptions, Window,
    WindowBounds, WindowHandle, WindowOptions, font, prelude::*, px, size,
};
use gpui_component::{Root, Theme, ThemeMode, ThemeRegistry};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use yadda_win::{EdgeTab, Hotkey, HotkeyError, NAMES, Shell, ShellEvent, TabEvent, TabStyle};

use crate::backup::Backups;
use crate::engine::Command;
use crate::id::Id;
use crate::mcp;
use crate::settings::{Animations, Settings, ThemePref};
use crate::store::Store;
use crate::themes::Themes;
use crate::ui::form::{self, Form};
use crate::ui::library::{Library, Page};
use crate::ui::main_window::MainWindow;
use crate::ui::palette::{self, Palette};
use crate::update::{self, Updates};

pub struct AppState {
    pub store: Entity<Store>,
    pub backups: Entity<Backups>,
    pub updates: Entity<Updates>,
    /// The user's own color themes.
    pub themes: Themes,
    pub engine: Sender<Command>,
    pub shell: Rc<Shell>,
    /// What the hotkey does: opens the search, or closes it if it's open.
    toggle_search: Rc<dyn Fn()>,
    /// Only while it's turned on and the app isn't paused.
    edge_tab: Option<EdgeTab>,
    paused: bool,
    /// Only while AI apps are turned on. An error if that didn't work.
    ai: Option<io::Result<mcp::Server>>,
    main_window: Option<WindowHandle<Root>>,
    /// The pre-created placeholder form; set once its window exists.
    pub form: Option<WindowHandle<Root>>,
    /// Whether Windows asks for fewer animations, as read when the app started.
    system_reduces_motion: bool,
}

impl Global for AppState {}

impl AppState {
    pub fn init(
        store: Entity<Store>,
        engine: Sender<Command>,
        shell: Rc<Shell>,
        toggle_search: Rc<dyn Fn()>,
        cx: &mut App,
    ) {
        let backups = cx.new(|cx| Backups::new(store.clone(), cx));
        let updates = cx.new(|cx| Updates::new(store.clone(), cx));
        let themes = load_themes(&store, cx);
        cx.set_global(Self {
            store,
            backups,
            updates,
            themes,
            engine,
            shell,
            toggle_search,
            edge_tab: None,
            paused: false,
            ai: None,
            main_window: None,
            form: None,
            system_reduces_motion: cx.reduce_motion(),
        });
    }
}

/// Tray events other than the hotkey (which never waits for GPUI).
pub fn handle_shell_event(event: ShellEvent, cx: &mut App) {
    match event {
        ShellEvent::Open => open_main_window(Page::Snippets, cx),
        ShellEvent::Settings => open_main_window(Page::Settings, cx),
        ShellEvent::Update => show_main_window(Page::Settings, Library::open_about, cx),
        ShellEvent::Quit => quit(None, cx),
        ShellEvent::Paused(paused) => {
            log::info!("paused: {paused}");
            cx.global_mut::<AppState>().paused = paused;
            sync_edge_tab(cx);
        }
        ShellEvent::Hotkey => {}
    }
}

/// Changes the edge tab's settings, and saves them.
pub fn change_edge_tab(f: impl FnOnce(&mut Settings), cx: &mut App) {
    let store = cx.global::<AppState>().store.clone();
    store.update(cx, |store, cx| store.update_settings(f, cx));
    sync_edge_tab(cx);
}

/// Turns AI apps on or off, and saves it.
pub fn set_ai(enabled: bool, cx: &mut App) {
    let store = cx.global::<AppState>().store.clone();
    store.update(cx, |store, cx| {
        store.update_settings(|s| s.ai = enabled, cx)
    });
    sync_ai(cx);
}

/// Starts or stops serving AI apps to match the settings.
pub fn sync_ai(cx: &mut App) {
    let enabled = cx.global::<AppState>().store.read(cx).settings().ai;
    // Stopped before it's started again: there can only be one.
    cx.global_mut::<AppState>().ai = None;
    if enabled {
        let server = mcp::Server::start(cx);
        if let Err(e) = &server {
            log::error!("couldn't start serving AI apps: {e}");
        }
        cx.global_mut::<AppState>().ai = Some(server);
    }
}

/// Why AI apps can't connect though they're turned on.
pub fn ai_error(cx: &App) -> Option<String> {
    match &cx.global::<AppState>().ai {
        Some(Err(e)) => Some(e.to_string()),
        _ => None,
    }
}

/// Whether the main window has changes to the snippet `id` that aren't saved.
pub fn is_being_edited(id: Id, cx: &mut App) -> bool {
    with_library(|library, _, cx| library.is_editing(id, cx), cx).unwrap_or(false)
}

/// Shows the snippet `id` as it's saved now, if it's open in the main window.
pub fn reload_snippet(id: Id, cx: &mut App) {
    with_library(|library, window, cx| library.reload(id, window, cx), cx);
}

/// Runs `f` if the main window is open.
fn with_library<R>(
    f: impl FnOnce(&mut Library, &mut Window, &mut Context<Library>) -> R,
    cx: &mut App,
) -> Option<R> {
    let handle = cx.global::<AppState>().main_window?;
    let done = handle.update(cx, |root, window, cx| {
        let view = root.view().clone().downcast::<MainWindow>().ok()?;
        let library = view.read(cx).library().clone();
        Some(library.update(cx, |library, cx| f(library, window, cx)))
    });
    // Fails once the window was closed.
    done.ok().flatten()
}

/// Creates, updates or removes the edge tab to match the settings and theme.
fn sync_edge_tab(cx: &mut App) {
    let state = cx.global::<AppState>();
    let settings = state.store.read(cx).settings();
    if !settings.edge_tab || state.paused {
        cx.global_mut::<AppState>().edge_tab = None;
        return;
    }
    let theme = Theme::global(cx);
    let style = TabStyle {
        shape: settings.edge_tab_look.shape(),
        surface: rgb(theme.popover),
        border: rgb(theme.border),
        mark: rgb(theme.ring),
        animate: !cx.reduce_motion(),
    };
    let place = settings.tab_place();
    if let Some(tab) = &state.edge_tab {
        tab.update(style, place);
        return;
    }
    let toggle_search = state.toggle_search.clone();
    let async_cx = cx.to_async();
    let tab = EdgeTab::new(style, place, move |event| match event {
        // Right away, like the hotkey: only while handling the click may we take focus.
        TabEvent::Clicked => toggle_search(),
        // Later, since hiding removes the tab that's calling.
        event => async_cx
            .spawn(async move |cx: &mut AsyncApp| {
                cx.update(|cx| handle_tab_event(event, cx));
            })
            .detach(),
    });
    match tab {
        Ok(tab) => cx.global_mut::<AppState>().edge_tab = Some(tab),
        Err(e) => log::error!("couldn't create the edge tab: {e}"),
    }
}

/// As `0xRRGGBB`.
fn rgb(color: Hsla) -> u32 {
    let color = Rgba::from(color);
    [color.r, color.g, color.b]
        .into_iter()
        .fold(0, |rgb, c| rgb << 8 | (c * 255.).round() as u32)
}

fn handle_tab_event(event: TabEvent, cx: &mut App) {
    match event {
        TabEvent::Moved(place) => change_edge_tab(
            |s| {
                s.set_tab_spot(place.spot);
                s.edge_tab_screen = place.screen;
            },
            cx,
        ),
        TabEvent::Hide => change_edge_tab(|s| s.edge_tab = false, cx),
        TabEvent::Clicked => {}
    }
}

/// Quits, after asking about unsaved edits in the main window (Cancel keeps running). Then runs
/// `installer`, if any.
pub fn quit(installer: Option<PathBuf>, cx: &mut App) {
    let for_dialog = installer.clone();
    if let Some(handle) = cx.global::<AppState>().main_window {
        let asked = handle.update(cx, |root, window, cx| {
            let Ok(view) = root.view().clone().downcast::<MainWindow>() else {
                return false;
            };
            let library = view.read(cx).library().clone();
            if !library.read(cx).is_dirty(cx) {
                return false;
            }
            if let Some(hwnd) = hwnd(window) {
                bring_to_front(hwnd, cx);
            }
            library.update(cx, |lib, cx| {
                lib.confirm_leave(|_, _, cx| finish_quit(for_dialog, cx), window, cx)
            });
            true
        });
        if asked.unwrap_or(false) {
            return;
        }
    }
    finish_quit(installer, cx);
}

/// Brings a window to the front.
fn bring_to_front(hwnd: isize, cx: &mut App) {
    crate::ui::after_update(cx, move || yadda_win::bring_to_front(hwnd));
}

/// Saves pending changes, removes the tray icon and ends the message loop.
fn finish_quit(installer: Option<PathBuf>, cx: &mut App) {
    let store = cx.global::<AppState>().store.clone();
    store.update(cx, |store, _| store.flush());
    if let Some(installer) = installer {
        if let Err(e) = store.read(cx).copy_before_update() {
            log::error!("couldn't copy the library before updating: {e}");
            let updates = cx.global::<AppState>().updates.clone();
            updates.update(cx, |updates, cx| updates.copy_failed(cx));
            return;
        }
        update::install_on_exit(installer);
    }
    let state = cx.global_mut::<AppState>();
    state.shell.remove_icon();
    state.edge_tab = None;
    yadda_win::quit();
}

/// Opens the main window on `page`, or brings it to the front and switches to `page`.
/// It's created on demand and freed when closed: it's rarely open, so it shouldn't cost
/// memory while idle.
pub fn open_main_window(page: Page, cx: &mut App) {
    show_main_window(page, |_, _, _| {}, cx);
}

/// The same, and then runs `then`.
fn show_main_window(
    page: Page,
    then: fn(&mut Library, &mut Window, &mut Context<Library>),
    cx: &mut App,
) {
    if let Some(handle) = cx.global::<AppState>().main_window {
        // Fails once the window was closed.
        let shown = handle.update(cx, |root, window, cx| {
            if let Ok(view) = root.view().clone().downcast::<MainWindow>() {
                view.update(cx, |view, cx| view.set_page(page, window, cx));
            }
            hwnd(window)
        });
        if let Ok(Some(hwnd)) = shown {
            bring_to_front(hwnd, cx);
            with_library(then, cx);
            return;
        }
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1040.), px(700.)),
            cx,
        ))),
        window_min_size: Some(size(px(720.), px(480.))),
        // We draw our own.
        titlebar: Some(TitlebarOptions {
            title: Some(NAMES.app.into()),
            appears_transparent: true,
            ..Default::default()
        }),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| MainWindow::new(page, window, cx));
        cx.new(|cx| Root::new(view, window, cx))
    });
    cx.spawn(async move |cx| match opening.await {
        Ok(handle) => cx.update(|cx| {
            cx.global_mut::<AppState>().main_window = Some(handle);
            with_library(then, cx);
        }),
        Err(e) => log::error!("couldn't open the main window: {e}"),
    })
    .detach();
}

/// Fills the placeholder form for `request` and shows it.
pub fn open_form(request: form::Request, cx: &mut App) {
    let Some(handle) = cx.global::<AppState>().form else {
        log::warn!("form window isn't ready yet");
        return;
    };
    let opened = handle.update(cx, |root, window, cx| {
        if let Ok(view) = root.view().clone().downcast::<Form>() {
            view.update(cx, |form, cx| form.open(request, window, cx));
        }
    });
    if let Err(e) = opened {
        log::error!("couldn't open the form: {e}");
    }
}

/// The virtual family that GPUI maps to Windows' own font.
const SYSTEM_FONT: &str = ".SystemUIFont";

/// The theme in use. "System" follows Windows' app mode (light/dark).
pub fn current_palette(cx: &App) -> (ThemeMode, &Palette) {
    let state = cx.global::<AppState>();
    let settings = state.store.read(cx).settings();
    let mode = match settings.theme {
        ThemePref::System => ThemeMode::from(cx.window_appearance()),
        ThemePref::Light => ThemeMode::Light,
        ThemePref::Dark => ThemeMode::Dark,
    };
    let id = if mode.is_dark() {
        &settings.dark_theme
    } else {
        &settings.light_theme
    };
    (mode, state.themes.find(mode, id))
}

fn load_themes(store: &Entity<Store>, cx: &App) -> Themes {
    let themes = Themes::load(store.read(cx).data_dir());
    for e in &themes.errors {
        log::warn!("couldn't load a theme: {e}");
    }
    themes
}

/// Reads the user's themes again, and applies what changed.
pub fn reload_themes(cx: &mut App) {
    let themes = load_themes(&cx.global::<AppState>().store, cx);
    if themes != cx.global::<AppState>().themes {
        cx.global_mut::<AppState>().themes = themes;
        apply_appearance(cx);
    }
}

/// Applies the appearance settings: theme, accent, font, text size and animations. The edge
/// tab has the theme's colors, so it follows.
pub fn apply_appearance(cx: &mut App) {
    let settings = cx.global::<AppState>().store.read(cx).settings().clone();
    let (mode, palette) = current_palette(cx);
    let registry = ThemeRegistry::global(cx);
    let stock = if mode.is_dark() {
        registry.default_dark_theme()
    } else {
        registry.default_light_theme()
    };
    let config = match palette::config(palette, settings.accent, stock) {
        Ok(config) => Rc::new(config),
        Err(e) => {
            log::error!("couldn't build the theme '{}': {e}", palette.id);
            stock.clone()
        }
    };
    let family = settings
        .font
        .filter(|name| {
            // A missing font resolves to another one, on every piece of text.
            let text = cx.text_system();
            let found = text
                .get_font_for_id(text.resolve_font(&font(name.clone())))
                .is_some_and(|f| f.family.eq_ignore_ascii_case(name));
            if !found {
                log::warn!("the font '{name}' isn't installed; using the Windows one");
            }
            found
        })
        .unwrap_or_else(|| SYSTEM_FONT.to_owned());
    Theme::update(cx, |theme| {
        theme.apply_config(&config);
        // The config makes this nearly transparent; our grays are meant to be solid.
        theme.tokens.list_active = theme.tokens.accent;
        theme.colors.list_active = theme.colors.accent;
        theme.font_family = family.into();
        theme.font_size = px(settings.text_size.px());
    });
    let reduce = match settings.animations {
        Animations::System => cx.global::<AppState>().system_reduces_motion,
        Animations::On => false,
        Animations::Off => true,
    };
    cx.set_reduce_motion(reduce);
    sync_edge_tab(cx);
}

#[derive(Debug)]
pub enum SetHotkeyError {
    Invalid(HotkeyError),
    /// Usually: another app owns that combination.
    Register,
}

/// Registers and saves a new hotkey.
pub fn set_hotkey(hotkey: Hotkey, cx: &mut App) -> Result<(), SetHotkeyError> {
    let hotkey = hotkey.check().map_err(SetHotkeyError::Invalid)?;
    let state = cx.global::<AppState>();
    state.shell.set_hotkey(hotkey).map_err(|e| {
        log::warn!("couldn't register hotkey {hotkey}: {e}");
        SetHotkeyError::Register
    })?;
    let store = state.store.clone();
    store.update(cx, |store, cx| {
        store.update_settings(|s| s.hotkey = hotkey.to_string(), cx)
    });
    Ok(())
}

/// Changes which apps the hotkey works in, and saves it.
pub fn change_hotkey_apps(f: impl FnOnce(&mut Settings), cx: &mut App) {
    let store = cx.global::<AppState>().store.clone();
    store.update(cx, |store, cx| store.update_settings(f, cx));
    let scope = store.read(cx).settings().hotkey_scope();
    cx.global::<AppState>().shell.set_scope(scope);
}

pub fn hwnd(window: &gpui::Window) -> Option<isize> {
    match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => Some(h.hwnd.get()),
        _ => None,
    }
}
