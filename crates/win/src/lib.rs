//! All Win32 code: text injection, focus, clipboard, caret, hotkey and tray.

mod caret;
pub mod clipboard;
mod focus;
mod inject;
mod input;
mod popup;
mod process;
mod shell;
mod time;

pub use caret::{CaretPos, CaretSource, Rect, caret_position};
pub use focus::Target;
pub use inject::{InjectError, Options, Strategy, insert};
pub use input::INJECTED_TAG;
pub use popup::{hide_popup, show_popup};
pub use process::{InstanceGuard, enable_dpi_awareness, single_instance};
pub use shell::{Hotkey, Shell, ShellEvent, quit, run_message_loop};
pub use time::local_now;
