//! All Win32 code: text injection, focus and clipboard helpers.

pub mod clipboard;
mod focus;
mod inject;
mod input;
mod time;

pub use focus::Target;
pub use inject::{InjectError, Options, Strategy, insert};
pub use input::INJECTED_TAG;
pub use time::local_now;
