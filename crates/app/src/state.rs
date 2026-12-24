//! App-wide state on the UI thread, and the actions the tray and windows share.

use std::rc::Rc;
use std::sync::mpsc::Sender;

use gpui::{
    App, Bounds, Entity, Global, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions, font,
    prelude::*, px, size,
};
use gpui_component::{Root, Theme, ThemeMode, ThemeRegistry};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use snippets_win::{Hotkey, HotkeyError, Shell, ShellEvent};

use crate::engine::Command;
use crate::settings::{Animations, Settings, ThemePref};
use crate::store::Store;
use crate::ui::form::{self, Form};
use crate::ui::library::Page;
use crate::ui::main_window::MainWindow;
use crate::ui::palette::{self, Palette};

pub struct AppState {
    pub store: Entity<Store>,
    pub engine: Sender<Command>,
    pub shell: Rc<Shell>,
    main_window: Option<WindowHandle<Root>>,
    /// The pre-created placeholder form; set once its window exists.
    pub form: Option<WindowHandle<Root>>,
    /// Whether Windows asks for fewer animations, as read when the app started.
    system_reduces_motion: bool,
}

impl Global for AppState {}

impl AppState {
    pub fn init(store: Entity<Store>, engine: Sender<Command>, shell: Rc<Shell>, cx: &mut App) {
        cx.set_global(Self {
            store,
            engine,
            shell,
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
        ShellEvent::Quit => quit(cx),
        ShellEvent::Hotkey | ShellEvent::Paused(_) => {}
    }
}

/// Quits, after asking about unsaved edits in the main window (Cancel keeps running).
pub fn quit(cx: &mut App) {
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
                lib.confirm_leave(|_, _, cx| finish_quit(cx), window, cx)
            });
            true
        });
        if asked.unwrap_or(false) {
            return;
        }
    }
    finish_quit(cx);
}

/// Brings a window to the front once GPUI is done with the current update. Windows sends the
/// activation to the window during the call, and GPUI drops events that arrive mid-update.
fn bring_to_front(hwnd: isize, cx: &mut App) {
    cx.spawn(async move |_| snippets_win::bring_to_front(hwnd))
        .detach();
}

/// Saves pending changes, removes the tray icon and ends the message loop.
fn finish_quit(cx: &mut App) {
    let store = cx.global::<AppState>().store.clone();
    store.update(cx, |store, _| store.flush());
    cx.global::<AppState>().shell.remove_icon();
    snippets_win::quit();
}

/// Opens the main window on `page`, or brings it to the front and switches to `page`.
/// It's created on demand and freed when closed: it's rarely open, so it shouldn't cost
/// memory while idle.
pub fn open_main_window(page: Page, cx: &mut App) {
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
        Ok(handle) => cx.update(|cx| cx.global_mut::<AppState>().main_window = Some(handle)),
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
pub fn current_palette(cx: &App) -> (ThemeMode, &'static Palette) {
    let settings = cx.global::<AppState>().store.read(cx).settings();
    let mode = match settings.theme {
        ThemePref::System => ThemeMode::from(cx.window_appearance()),
        ThemePref::Light => ThemeMode::Light,
        ThemePref::Dark => ThemeMode::Dark,
    };
    let palette = if mode.is_dark() {
        palette::find(palette::DARK, &settings.dark_theme)
    } else {
        palette::find(palette::LIGHT, &settings.light_theme)
    };
    (mode, palette)
}

/// Applies the appearance settings: theme, accent, font, text size and animations.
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
        if mode.is_dark() || palette.id != palette::DEFAULT {
            // The config makes this nearly transparent; our grays are meant to be solid.
            theme.tokens.list_active = theme.tokens.accent;
            theme.colors.list_active = theme.colors.accent;
        }
        theme.font_family = family.into();
        theme.font_size = px(settings.text_size.px());
    });
    let reduce = match settings.animations {
        Animations::System => cx.global::<AppState>().system_reduces_motion,
        Animations::On => false,
        Animations::Off => true,
    };
    cx.set_reduce_motion(reduce);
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
