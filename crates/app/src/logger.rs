//! Minimal `log` backend: one line per record to `yadda.log` in the data dir, and to
//! stderr in debug builds. The file is rotated to `yadda.old.log` at startup once it
//! passes 1 MB.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use log::{LevelFilter, Log, Metadata, Record};

pub const FILE_NAME: &str = "yadda.log";
const MAX_SIZE: u64 = 1024 * 1024;

struct Logger {
    file: Option<Mutex<File>>,
    console: bool,
}

impl Log for Logger {
    fn enabled(&self, _: &Metadata) -> bool {
        true // The level is filtered by log::set_max_level.
    }

    fn log(&self, record: &Record) {
        let time = yadda_win::local_now().map_or_else(String::new, |t| {
            let d = t.date();
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                d.year(),
                d.month(),
                d.day(),
                t.hour(),
                t.minute(),
                t.second()
            )
        });
        let line = format!(
            "{time} {:<5} [{}] {}\n",
            record.level(),
            record.target(),
            record.args()
        );
        if self.console {
            eprint!("{line}");
        }
        if let Some(file) = &self.file
            && let Ok(mut file) = file.lock()
        {
            let _ = file.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {
        if let Some(file) = &self.file
            && let Ok(mut file) = file.lock()
        {
            let _ = file.flush();
        }
    }
}

pub fn init(dir: &Path) {
    let path = dir.join(FILE_NAME);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = fs::rename(&path, dir.join("yadda.old.log"));
    }
    let (file, error) = match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(f) => (Some(Mutex::new(f)), None),
        Err(e) => (None, Some(e)),
    };
    let logger = Logger {
        file,
        console: cfg!(debug_assertions),
    };
    if log::set_logger(Box::leak(Box::new(logger))).is_ok() {
        log::set_max_level(if cfg!(debug_assertions) {
            LevelFilter::Debug
        } else {
            LevelFilter::Info
        });
    }
    if let Some(e) = error {
        log::warn!("couldn't open log file {}: {e}", path.display());
    }
}
