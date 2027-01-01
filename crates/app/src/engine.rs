//! The engine thread: renders snippets and inserts them, off the UI thread. A notification tells
//! the user when that fails.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Receiver;

use yadda_core::{Context, Values, parse};
use yadda_win::{InjectError, Notifier, Options, Target, clipboard, insert, local_now};

pub enum Command {
    Insert {
        target: Target,
        body: String,
        /// Form values; empty for a snippet without fields.
        values: Values,
        options: Options,
    },
    Shutdown,
}

pub fn run(commands: Receiver<Command>, notifier: &Notifier) {
    for command in commands {
        match command {
            Command::Shutdown => break,
            Command::Insert {
                target,
                body,
                values,
                options,
            } => {
                let insert = || insert_snippet(target, &body, &values, &options);
                let result = catch_unwind(AssertUnwindSafe(insert)).unwrap_or_else(|_| {
                    log::error!("engine panicked while inserting");
                    Err("Something went wrong in Yadda.")
                });
                if let Err(reason) = result {
                    notifier.notify("Couldn't insert the snippet", reason);
                }
            }
        }
    }
    log::debug!("engine stopped");
}

/// An error is why it failed, for the user.
fn insert_snippet(
    target: Target,
    body: &str,
    values: &Values,
    options: &Options,
) -> Result<(), &'static str> {
    let template = match parse(body) {
        Ok(t) => t,
        Err(e) => {
            log::error!("snippet doesn't parse: {e}");
            return Err("There's a mistake in its text. Open Yadda to fix it.");
        }
    };
    let Some(now) = local_now() else {
        log::error!("couldn't read the local time");
        return Err("Yadda couldn't read the time. Try again.");
    };
    let ctx = Context {
        now,
        clipboard: clipboard::get_text(),
    };
    let rendered = template.render(values, &ctx);
    match insert(target, &rendered, options) {
        Ok(()) => {
            log::info!("inserted {} chars", rendered.text.chars().count());
            Ok(())
        }
        Err(e) => {
            log::warn!("insert failed: {e}");
            Err(reason(&e))
        }
    }
}

fn reason(error: &InjectError) -> &'static str {
    match error {
        InjectError::TargetGone => "The window it was for is closed.",
        InjectError::FocusFailed => "Yadda couldn't switch back to the app. Try again.",
        InjectError::FocusLost => "Another window became active before it was done.",
        InjectError::Elevated => {
            "This app runs as administrator, and Windows doesn't let Yadda type in it."
        }
        InjectError::Blocked => "Windows blocked it. Try again.",
        InjectError::ModifiersHeld => {
            "Shift, Ctrl, Alt or Win was held down. Let go and try again."
        }
    }
}
