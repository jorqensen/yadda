use std::fmt;
use std::thread;
use std::time::{Duration, Instant};

use yadda_core::{Rendered, caret_steps};

use crate::clipboard::Snapshot;
use crate::focus::Target;
use crate::input;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// Clipboard for text longer than [`Options::clipboard_above`] chars, typing otherwise.
    Auto,
    /// Put the text on the clipboard, send Ctrl+V, then restore the clipboard. The default:
    /// it inserts in one shot. Falls back to typing if the clipboard can't be saved or set.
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
    /// How long to wait for Shift, Ctrl, Alt and Win to be released before giving up.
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
            modifier_timeout: Duration::from_secs(3),
        }
    }
}

/// How long to keep trying to restore the clipboard while another app has it open.
const RESTORE_TIMEOUT: Duration = Duration::from_secs(2);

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
    /// Shift, Ctrl, Alt or Win stayed down, and would turn our keys into other shortcuts.
    ModifiersHeld,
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
            Self::ModifiersHeld => write!(f, "a modifier key was held down"),
        }
    }
}

impl std::error::Error for InjectError {}

/// Focuses `target`, inserts the rendered text, and moves the caret to `{{@cursor}}`.
///
/// Blocks for the duration of the insert (up to `paste_settle` longer for the clipboard).
pub fn insert(target: Target, rendered: &Rendered, opts: &Options) -> Result<(), InjectError> {
    if target.is_elevated_above_us() {
        return Err(InjectError::Elevated);
    }
    target.activate(opts.focus_timeout)?;
    if !input::wait_for_modifiers_released(opts.modifier_timeout) {
        return Err(InjectError::ModifiersHeld);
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
        let replaced = Snapshot::take().and_then(|snapshot| {
            let seq = snapshot.replace(&to_crlf(text))?;
            Ok((snapshot, seq))
        });
        match replaced {
            Ok((snapshot, seq)) => return paste(target, left, &snapshot, seq, opts),
            // Typing is slower but leaves the user's clipboard alone.
            Err(e) => log::warn!("couldn't save or set the clipboard, typing instead: {e}"),
        }
    }
    type_text(target, text, opts)?;
    input::send(&input::left(left))
}

/// Pastes what's on the clipboard, then restores `snapshot` if that's still `seq`.
fn paste(
    target: Target,
    left: usize,
    snapshot: &Snapshot,
    seq: u32,
    opts: &Options,
) -> Result<(), InjectError> {
    let result = if target.is_foreground() {
        input::send(&input::ctrl_v()).and_then(|()| input::send(&input::left(left)))
    } else {
        Err(InjectError::FocusLost)
    };
    if result.is_ok() {
        thread::sleep(opts.paste_settle);
    }
    restore(snapshot, seq);
    result
}

fn restore(snapshot: &Snapshot, seq: u32) {
    let start = Instant::now();
    loop {
        match snapshot.restore(seq) {
            Ok(true) => return,
            // Don't clobber something copied in the meantime.
            Ok(false) => {
                log::warn!("clipboard changed during paste; not restoring it");
                return;
            }
            Err(e) if start.elapsed() >= RESTORE_TIMEOUT => {
                log::error!("couldn't restore the clipboard: {e}");
                return;
            }
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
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
