//! All Win32 code: text injection, focus, clipboard, caret, hotkey, tray and autostart.

mod autostart;
mod caret;
pub mod clipboard;
mod focus;
mod hotkey;
mod inject;
mod input;
mod popup;
mod process;
mod shell;
mod time;

pub use autostart::set_autostart;
pub use caret::{CaretPos, CaretSource, Rect, caret_position};
pub use focus::Target;
pub use hotkey::{Hotkey, HotkeyError};
pub use inject::{InjectError, Options, Strategy, insert};
pub use input::INJECTED_TAG;
pub use popup::{bring_to_front, hide_popup, show_popup};
pub use process::{InstanceGuard, single_instance};
pub use shell::{Shell, ShellEvent, quit};
pub use time::local_now;
