//! Manual test for text injection (M2).
//!
//! ```text
//! cargo run -p snippets-win --example inject -- [auto|clipboard|type] ["template"]
//! ```
//!
//! Focus the target window within 3 seconds. Fields are filled with `<name>`.

use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use snippets_core::{Context, Value, Values, parse};
use snippets_win::{Options, Strategy, Target, clipboard, insert, local_now};

const DEFAULT: &str = "Hi {{name}}, today is {{@date format=\"%A %e %B\"}}.\n\
Clipboard: [{{@clipboard}}]\n\
Unicode: æøå ÆØÅ é 😀 👍🏽\n\
The caret should end up here ->{{@cursor}}<-";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let strategy = match args.first().map(String::as_str) {
        None | Some("auto") => Strategy::Auto,
        Some("clipboard") => Strategy::Clipboard,
        Some("type") => Strategy::Type,
        Some(other) => {
            eprintln!("unknown strategy '{other}'; use auto, clipboard or type");
            return ExitCode::FAILURE;
        }
    };
    let src = args.get(1).map_or(DEFAULT, String::as_str);
    let template = match parse(src) {
        Ok(t) => t,
        Err(e) => {
            let (line, col) = e.line_col(src);
            eprintln!("template error at {line}:{col}: {}", e.kind);
            return ExitCode::FAILURE;
        }
    };

    println!("Focus the target window. Inserting with {strategy:?} in 3 seconds...");
    thread::sleep(Duration::from_secs(3));

    let Some(target) = Target::foreground() else {
        eprintln!("no foreground window");
        return ExitCode::FAILURE;
    };
    let Some(now) = local_now() else {
        eprintln!("couldn't read the local time");
        return ExitCode::FAILURE;
    };
    let ctx = Context {
        now,
        clipboard: clipboard::get_text(),
    };
    let values: Values = template
        .fields()
        .iter()
        .map(|f| (f.name.clone(), Value::Text(format!("<{}>", f.name))))
        .collect();
    let rendered = template.render(&values, &ctx);
    let opts = Options {
        strategy,
        ..Options::default()
    };
    match insert(target, &rendered, &opts) {
        Ok(()) => {
            println!("Inserted.");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Insert failed: {e}");
            ExitCode::FAILURE
        }
    }
}
