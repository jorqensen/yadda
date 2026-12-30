//! What AI apps start to use Yadda. Passes messages between the app that started it, on standard
//! input and output, and the running Yadda, on a pipe. Yadda does the rest: see its `mcp` module.
//!
//! Quits when either side does: the AI app, or Yadda when it closes or AI apps are turned off.

// Without a console window.
#![windows_subsystem = "windows"]

use std::io;
use std::process::{self, ExitCode};
use std::sync::Arc;
use std::thread;

use yadda_win::{NAMES, Pipe};

fn main() -> ExitCode {
    let pipe = match Pipe::connect(NAMES.ai_pipe) {
        Ok(pipe) => Arc::new(pipe),
        Err(e) => {
            eprintln!(
                "Couldn't reach Yadda. Check that it's running and that the MCP server is enabled in its settings. ({e})"
            );
            return ExitCode::FAILURE;
        }
    };
    let to_yadda = pipe.clone();
    thread::spawn(move || {
        let _ = io::copy(&mut io::stdin(), &mut &*to_yadda);
        process::exit(0);
    });
    match io::copy(&mut &*pipe, &mut io::stdout()) {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Lost the connection to Yadda: {e}");
            ExitCode::FAILURE
        }
    }
}
