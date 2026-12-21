#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod logger;
mod paths;

use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;

use snippets_win::{Hotkey, Shell, ShellEvent, Target, caret_position};

use crate::engine::Command;

/// Deliberately obscure while in development; the real default is decided before release.
const HOTKEY: Hotkey = Hotkey {
    ctrl: true,
    shift: true,
    alt: false,
    win: false,
    vk: 0x79, // VK_F10
};

fn main() -> ExitCode {
    snippets_win::enable_dpi_awareness();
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

    let shell = Shell::new(HOTKEY, "Snippets", move |event| match event {
        ShellEvent::Hotkey => {
            // Capture the target first, before any of our windows could take focus.
            let Some(target) = Target::foreground() else {
                log::warn!("hotkey pressed but there's no foreground window");
                return;
            };
            log::info!("hotkey: target {target:?}, caret {:?}", caret_position());
            if tx.send(Command::Insert(target)).is_err() {
                log::error!("engine thread is gone");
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

    snippets_win::run_message_loop();

    // Dropping the shell drops the handler and its sender, which stops the engine.
    drop(shell);
    if engine.join().is_err() {
        log::error!("engine thread panicked");
    }
    log::info!("exited cleanly");
    ExitCode::SUCCESS
}
