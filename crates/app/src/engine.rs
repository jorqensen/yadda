//! The engine thread: renders snippets and inserts them, off the UI thread.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Receiver;

use snippets_core::{Context, Values, parse};
use snippets_win::{Options, Target, clipboard, insert, local_now};

pub enum Command {
    Insert {
        target: Target,
        body: String,
        options: Options,
    },
    Shutdown,
}

pub fn run(commands: Receiver<Command>) {
    for command in commands {
        match command {
            Command::Shutdown => break,
            Command::Insert {
                target,
                body,
                options,
            } => {
                if catch_unwind(AssertUnwindSafe(|| insert_snippet(target, &body, &options)))
                    .is_err()
                {
                    log::error!("engine panicked while inserting");
                }
            }
        }
    }
    log::debug!("engine stopped");
}

fn insert_snippet(target: Target, body: &str, options: &Options) {
    let template = match parse(body) {
        Ok(t) => t,
        Err(e) => {
            log::error!("snippet doesn't parse: {e}");
            return;
        }
    };
    if template.needs_form() {
        // The form arrives in M9; until then fields use their defaults.
        log::info!("snippet has fields; inserting defaults for now");
    }
    let Some(now) = local_now() else {
        log::error!("couldn't read the local time");
        return;
    };
    let ctx = Context {
        now,
        clipboard: clipboard::get_text(),
    };
    let rendered = template.render(&Values::new(), &ctx);
    match insert(target, &rendered, options) {
        Ok(()) => log::info!("inserted {} chars", rendered.text.chars().count()),
        Err(e) => log::warn!("insert failed: {e}"),
    }
}
