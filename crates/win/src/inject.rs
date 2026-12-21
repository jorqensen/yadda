use std::fmt;
use std::thread;
use std::time::Duration;

use snippets_core::{Rendered, caret_steps};

use crate::clipboard::{self, Snapshot};
use crate::focus::Target;
use crate::input;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// Clipboard for text longer than [`Options::clipboard_above`] chars, typing otherwise.
    Auto,
    /// Put the text on the clipboard, send Ctrl+V, then restore the clipboard. The default:
    /// it inserts in one shot. Falls back to typing if the clipboard can't be saved.
    Clipboard,
    /// Type the text with Unicode key events.
    Type,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub strategy: Strategy,
    pub clipboard_above: usize,
    /// How long to wait after Ctrl+V before restoring the clipboard. Slow apps read the
    /// clipboard late; restoring too early pastes the old content.
    pub paste_settle: Duration,
    /// Chars per SendInput batch when typing. Smaller batches let slow apps keep up.
    pub type_chunk: usize,
    pub focus_timeout: Duration,
    pub modifier_timeout: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            strategy: Strategy::Clipboard,
            clipboard_above: 200,
            paste_settle: Duration::from_millis(250),
            type_chunk: 32,
            focus_timeout: Duration::from_millis(500),
            modifier_timeout: Duration::from_secs(1),
        }
    }
}

#[derive(Debug)]
pub enum InjectError {
    /// The target window was closed.
    TargetGone,
    /// The target window couldn't be brought to the foreground.
    FocusFailed,
    /// Focus moved to another window while inserting.
    FocusLost,
    /// The target runs elevated (as admin) and we don't, so Windows blocks our input (UIPI).
    Elevated,
    /// SendInput didn't deliver every event.
    Blocked,
    Clipboard(windows::core::Error),
}

impl fmt::Display for InjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TargetGone => write!(f, "the target window was closed"),
            Self::FocusFailed => write!(f, "couldn't focus the target window"),
            Self::FocusLost => write!(f, "focus moved to another window while inserting"),
            Self::Elevated => write!(
                f,
                "the target window runs as administrator; Windows blocks input to it"
            ),
            Self::Blocked => write!(f, "Windows blocked the simulated input"),
            Self::Clipboard(e) => write!(f, "clipboard error: {e}"),
        }
    }
}

impl std::error::Error for InjectError {}

impl From<windows::core::Error> for InjectError {
    fn from(e: windows::core::Error) -> Self {
        Self::Clipboard(e)
    }
}

/// Focuses `target`, inserts the rendered text, and moves the caret to `{{@cursor}}`.
///
/// Blocks for the duration of the insert (up to `paste_settle` longer for the clipboard).
pub fn insert(target: Target, rendered: &Rendered, opts: &Options) -> Result<(), InjectError> {
    if target.is_elevated_above_us() {
        return Err(InjectError::Elevated);
    }
    target.activate(opts.focus_timeout)?;
    if !input::wait_for_modifiers_released(opts.modifier_timeout) {
        log::warn!("modifier keys still held; inserting anyway");
    }

    let text = rendered.text.as_str();
    let left = rendered
        .cursor
        .and_then(|c| text.get(c..))
        .map_or(0, caret_steps);

    let use_clipboard = match opts.strategy {
        Strategy::Clipboard => true,
        Strategy::Type => false,
        Strategy::Auto => text.chars().count() > opts.clipboard_above,
    };
    if use_clipboard && !text.is_empty() {
        match Snapshot::take() {
            Ok(snapshot) => return paste(target, text, left, &snapshot, opts),
            // Typing is slower but leaves the user's clipboard alone.
            Err(e) => log::warn!("couldn't save the clipboard, typing instead: {e}"),
        }
    }
    type_text(target, text, opts)?;
    input::send(&input::left(left))
}

fn paste(
    target: Target,
    text: &str,
    left: usize,
    snapshot: &Snapshot,
    opts: &Options,
) -> Result<(), InjectError> {
    let seq = clipboard::set_text(&to_crlf(text))?;
    let result = if target.is_foreground() {
        input::send(&input::ctrl_v()).and_then(|()| input::send(&input::left(left)))
    } else {
        Err(InjectError::FocusLost)
    };
    if result.is_ok() {
        thread::sleep(opts.paste_settle);
    }
    // Don't clobber something copied in the meantime.
    if clipboard::sequence_number() == seq {
        if let Err(e) = snapshot.restore() {
            log::error!("couldn't restore the clipboard: {e}");
        }
    } else {
        log::warn!("clipboard changed during paste; not restoring it");
    }
    result
}

fn type_text(target: Target, text: &str, opts: &Options) -> Result<(), InjectError> {
    let chars: Vec<char> = text.chars().collect();
    for (i, chunk) in chars.chunks(opts.type_chunk.max(1)).enumerate() {
        if !target.is_foreground() {
            return Err(InjectError::FocusLost);
        }
        if i > 0 {
            thread::sleep(Duration::from_millis(5));
        }
        let chunk: String = chunk.iter().collect();
        input::send(&input::typing(&chunk))?;
    }
    Ok(())
}

/// Windows text on the clipboard uses CRLF line endings.
fn to_crlf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

#[cfg(test)]
mod tests {
    use super::to_crlf;

    #[test]
    fn crlf() {
        assert_eq!(to_crlf("a\nb\r\nc"), "a\r\nb\r\nc");
        assert_eq!(to_crlf("none"), "none");
    }
}
