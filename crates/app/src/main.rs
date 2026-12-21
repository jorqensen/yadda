#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod logger;
mod paths;
mod snippets;
mod ui;

use std::process::ExitCode;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;

use gpui::{
    App, Bounds, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, prelude::*,
    px, size,
};
use snippets_win::{Hotkey, Shell, ShellEvent};

use crate::engine::Command;
use crate::ui::Popup;
use crate::ui::spotlight::Spotlight;

/// Deliberately obscure while in development; the real default is decided before release.
const HOTKEY: Hotkey = Hotkey {
    ctrl: true,
    shift: true,
    alt: false,
    win: false,
    vk: 0x79, // VK_F10
};

fn main() -> ExitCode {
    let data_dir = paths::data_dir();
    let dir_result = std::fs::create_dir_all(&data_dir);
    logger::init(&data_dir);
    log::info!(
        "snippets {} starting, data dir {}",
        env!("CARGO_PKG_VERSION"),
        data_dir.display()
    );
    if let Err(e) = dir_result {
        log::warn!("couldn't create the data dir: {e}");
    }

    let _instance = match snippets_win::single_instance("snippets-single-instance") {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            log::info!("already running; exiting");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            log::warn!("single-instance check failed, continuing: {e}");
            None
        }
    };

    let (tx, rx) = mpsc::channel();
    let engine = match thread::Builder::new()
        .name("engine".into())
        .spawn(move || engine::run(rx))
    {
        Ok(handle) => handle,
        Err(e) => {
            log::error!("couldn't start the engine thread: {e}");
            return ExitCode::FAILURE;
        }
    };

    // The shell's hidden window lives on this thread; GPUI's message loop dispatches to it.
    let spotlight = Rc::new(Popup::default());
    let hotkey_popup = spotlight.clone();
    let shell = Shell::new(HOTKEY, "Snippets", move |event| match event {
        ShellEvent::Hotkey => {
            if hotkey_popup.is_visible() {
                hotkey_popup.hide(true);
            } else {
                hotkey_popup.show();
            }
        }
        ShellEvent::Paused(paused) => log::info!("paused: {paused}"),
        ShellEvent::Quit => snippets_win::quit(),
    });
    let shell = match shell {
        Ok(shell) => shell,
        Err(e) => {
            log::error!("couldn't create the shell window: {e}");
            return ExitCode::FAILURE;
        }
    };

    let engine_tx = tx.clone();
    gpui_platform::application().run(move |cx: &mut App| {
        ui::text_input::bind_keys(cx);
        ui::spotlight::bind_keys(cx);
        open_spotlight(cx, spotlight, engine_tx);
    });

    drop(shell);
    let _ = tx.send(Command::Shutdown);
    if engine.join().is_err() {
        log::error!("engine thread panicked");
    }
    log::info!("exited cleanly");
    ExitCode::SUCCESS
}

/// Creates the spotlight window, hidden. It's shown on the hotkey.
fn open_spotlight(cx: &mut App, popup: Rc<Popup>, engine: mpsc::Sender<Command>) {
    let bounds = Bounds::centered(None, size(px(640.), px(400.)), cx);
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
        popup.attach(window);
        cx.new(|cx| Spotlight::new(popup, snippets::demo(), engine, window, cx))
    })
    .detach_and_log_err(cx);
}
