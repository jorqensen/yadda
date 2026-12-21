//! The engine thread: renders snippets and inserts them, off the UI thread.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Receiver;

use snippets_core::{Context, Template, Values, parse};
use snippets_win::{Options, Target, clipboard, insert, local_now};

/// Inserted on the hotkey until the spotlight exists.
const DEMO_SNIPPET: &str =
    "Hello from snippets! Today is {{@date format=\"%A %e %B\"}}.{{@cursor}}";

pub enum Command {
    Insert(Target),
}

pub fn run(commands: Receiver<Command>) {
    let template = match parse(DEMO_SNIPPET) {
        Ok(t) => t,
        Err(e) => {
            log::error!("demo snippet doesn't parse: {e}");
            return;
        }
    };
    // Ends when the sender is dropped.
    for command in commands {
        if catch_unwind(AssertUnwindSafe(|| handle(&template, command))).is_err() {
            log::error!("engine panicked while handling a command");
        }
    }
    log::debug!("engine stopped");
}

fn handle(template: &Template, command: Command) {
    match command {
        Command::Insert(target) => {
            let Some(now) = local_now() else {
                log::error!("couldn't read the local time");
                return;
            };
            let ctx = Context {
                now,
                clipboard: clipboard::get_text(),
            };
            let rendered = template.render(&Values::new(), &ctx);
            match insert(target, &rendered, &Options::default()) {
                Ok(()) => log::info!("inserted {} chars", rendered.text.chars().count()),
                Err(e) => log::warn!("insert failed: {e}"),
            }
        }
    }
}
