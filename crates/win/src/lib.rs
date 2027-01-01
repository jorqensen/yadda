//! All Win32 code: text injection, focus, clipboard, caret, hotkey, tray, edge tab,
//! autostart, downloads and the pipe for AI apps.

mod apps;
mod autostart;
mod caret;
pub mod clipboard;
mod crypto;
mod dialog;
mod edge_tab;
mod focus;
mod hotkey;
mod http;
mod inject;
mod input;
mod names;
mod pipe;
mod popup;
mod process;
mod random;
mod screens;
mod shell;
mod time;

pub use apps::{HotkeyScope, running_apps};
pub use autostart::set_autostart;
pub use caret::{CaretLookup, CaretPos, CaretSource, Rect, locate_caret};
pub use crypto::{sha256, verify};
pub use dialog::show_error;
pub use edge_tab::{Edge, EdgeTab, TabEvent, TabPlace, TabShape, TabSpot, TabStyle};
pub use focus::Target;
pub use hotkey::{Hotkey, HotkeyError};
pub use http::download;
pub use inject::{InjectError, Options, Strategy, insert};
pub use input::INJECTED_TAG;
pub use names::{NAMES, Names};
pub use pipe::{Pipe, PipeServer};
pub use popup::{
    Spot, bring_to_front, hide_popup, resize_form, show_form, show_popup, window_rect,
};
pub use process::{InstanceGuard, single_instance};
pub use random::random_u128;
pub use screens::{Screen, screens};
pub use shell::{Notifier, Shell, ShellEvent, TrayIcons, open_running, quit};
pub use time::local_now;
