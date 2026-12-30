//! What Windows and other programs know Yadda by. A development build has names of its own, so
//! it runs next to an installed Yadda and leaves that one's data alone.

use windows::core::{PCWSTR, w};

pub struct Names {
    /// The data folder in `%APPDATA%`, the "Start with Windows" entry, and what's shown.
    pub app: &'static str,
    /// The mutex that keeps a second Yadda from starting.
    pub instance: &'static str,
    /// The pipe between Yadda and `yadda-mcp.exe`.
    pub ai_pipe: &'static str,
    /// The class of the hidden window, which a second Yadda finds it by.
    pub(crate) shell_class: PCWSTR,
}

impl Names {
    /// Installed Yaddas, the installer and AI apps rely on these: they can't change.
    pub const RELEASE: Self = Self {
        app: "Yadda",
        instance: "yadda-single-instance",
        ai_pipe: "yadda-ai",
        shell_class: w!("yadda-shell"),
    };

    const DEVELOPMENT: Self = Self {
        app: "Yadda-Dev",
        instance: "yadda-dev-single-instance",
        ai_pipe: "yadda-ai-dev",
        shell_class: w!("yadda-dev-shell"),
    };
}

/// The names of this build. The `fast` profile turns debug assertions on for this crate, so
/// only `--release` has the real ones.
pub const NAMES: Names = if cfg!(debug_assertions) {
    Names::DEVELOPMENT
} else {
    Names::RELEASE
};
