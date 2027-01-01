#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod backup;
#[cfg(test)]
mod compat;
mod engine;
mod id;
mod logger;
mod mcp;
mod paths;
mod settings;
mod snippets;
mod state;
mod store;
mod themes;
mod ui;
mod update;

use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;

use gpui::{
    App, AsyncApp, Bounds, Entity, WindowBackgroundAppearance, WindowBounds, WindowKind,
    WindowOptions, prelude::*, px, size,
};
use gpui_component::Root;
use yadda_win::{NAMES, Shell, ShellEvent, TrayIcons};

use crate::engine::Command;
use crate::state::AppState;
use crate::store::Store;
use crate::ui::Popup;
use crate::ui::form::{self, Form};
use crate::ui::library::Page;
use crate::ui::spotlight::{self, Spotlight};

/// Put in the exe by `build.rs`.
const TRAY_ICONS: TrayIcons = TrayIcons {
    on_dark: 2,
    on_light: 3,
};

fn main() -> ExitCode {
    let data_dir = paths::data_dir();
    let dir_result = std::fs::create_dir_all(&data_dir);
    logger::init(&data_dir);
    log::info!(
        "Yadda {} starting, data dir {}",
        env!("CARGO_PKG_VERSION"),
        data_dir.display()
    );
    if let Err(e) = dir_result {
        log::warn!("couldn't create the data dir: {e}");
    }

    let instance = match yadda_win::single_instance(NAMES.instance) {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            log::info!("already running; opening that one instead");
            if let Err(e) = yadda_win::open_running() {
                log::warn!("couldn't open it: {e}");
            }
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            log::warn!("single-instance check failed, continuing: {e}");
            None
        }
    };

    let store = match Store::load(&data_dir) {
        Ok(store) => store,
        Err(e) => {
            log::error!("couldn't load the library or settings: {e}");
            yadda_win::show_error("Yadda", &e.to_string());
            return ExitCode::FAILURE;
        }
    };
    if store.settings().start_with_windows {
        // Refresh the entry in case the exe moved (portable mode).
        settings::apply_autostart(true);
    }

    // The shell's hidden window lives on this thread; GPUI's message loop dispatches to it.
    // The hotkey is handled right here with Win32 calls, so it never waits for GPUI. Other
    // tray events are queued onto GPUI's loop, since the handler can run while GPUI is busy.
    let search = Rc::new(Popup::default());
    let form = Rc::new(Popup::default());
    let toggle_search: Rc<dyn Fn()> = Rc::new({
        let (search, form) = (search.clone(), form.clone());
        move || {
            // An open form comes back first: it may be waiting on something the user went
            // to copy.
            if form.is_visible() {
                search.hide_now(false);
                form.bring_to_front();
            } else if search.is_visible() {
                search.hide_now(true);
            } else {
                search.show();
            }
        }
    });
    let on_hotkey = toggle_search.clone();
    let gpui_cx: Rc<RefCell<Option<AsyncApp>>> = Rc::default();
    let handler_cx = gpui_cx.clone();
    let shell = Shell::new(
        store.settings().hotkey(),
        store.settings().hotkey_scope(),
        NAMES.app,
        TRAY_ICONS,
        move |event| match event {
            ShellEvent::Hotkey => on_hotkey(),
            event => match handler_cx.borrow().as_ref() {
                Some(cx) => cx
                    .spawn(async move |cx: &mut AsyncApp| {
                        cx.update(|cx| state::handle_shell_event(event, cx))
                    })
                    .detach(),
                None if event == ShellEvent::Quit => yadda_win::quit(),
                None => {}
            },
        },
    );
    let shell = match shell {
        Ok(shell) => Rc::new(shell),
        Err(e) => {
            log::error!("couldn't create the shell window: {e}");
            return ExitCode::FAILURE;
        }
    };

    let (tx, rx) = mpsc::channel();
    let notifier = shell.notifier();
    let engine = match thread::Builder::new()
        .name("engine".into())
        .spawn(move || engine::run(rx, &notifier))
    {
        Ok(handle) => handle,
        Err(e) => {
            log::error!("couldn't start the engine thread: {e}");
            return ExitCode::FAILURE;
        }
    };

    let engine_tx = tx.clone();
    let app_shell = shell.clone();
    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            gpui_component::init(cx);
            ui::text_input::bind_keys(cx);
            ui::spotlight::bind_keys(cx);
            ui::form::bind_keys(cx);
            ui::library::bind_keys(cx);
            let first_run = store.first_run();
            let store = cx.new(|_| store);
            AppState::init(store.clone(), engine_tx, app_shell, toggle_search, cx);
            state::apply_appearance(cx);
            state::sync_ai(cx);
            open_spotlight(cx, search, store);
            open_form(cx, form);
            *gpui_cx.borrow_mut() = Some(cx.to_async());
            // Otherwise there would only be a tray icon to see.
            if first_run {
                state::open_main_window(Page::Snippets, cx);
            }
        });

    drop(shell);
    let _ = tx.send(Command::Shutdown);
    if engine.join().is_err() {
        log::error!("engine thread panicked");
    }
    log::info!("exited cleanly");
    // So the installer, or the Yadda it starts, doesn't find us running.
    drop(instance);
    update::run_installer();
    ExitCode::SUCCESS
}

/// Creates the spotlight window, hidden. It's shown on the hotkey.
fn open_spotlight(cx: &mut App, popup: Rc<Popup>, store: Entity<Store>) {
    let spotlight_size = spotlight::window_size(store.read(cx).settings());
    let (width, height) = spotlight_size;
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        popup.attach(window, spotlight_size);
        cx.new(|cx| Spotlight::new(popup, store, window, cx))
    })
    .detach_and_log_err(cx);
}

/// Creates the placeholder form window, hidden. It's a normal window (taskbar, Alt+Tab,
/// topmost only if the settings say) so it can wait in the background while the user copies values from elsewhere.
fn open_form(cx: &mut App, popup: Rc<Popup>) {
    let size = (form::WIDTH, 360.);
    let bounds = Bounds::centered(None, gpui::size(px(size.0), px(size.1)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::Normal,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        window.set_window_title("Yadda");
        popup.attach(window, size);
        let view = cx.new(|cx| Form::new(popup, window, cx));
        cx.new(|cx| Root::new(view, window, cx))
    });
    cx.spawn(async move |cx| match opening.await {
        Ok(handle) => cx.update(|cx| cx.global_mut::<AppState>().form = Some(handle)),
        Err(e) => log::error!("couldn't create the form window: {e}"),
    })
    .detach();
}
