//! Minimal `log` backend: one line per record to `yadda.log` in the data dir, and to
//! stderr in debug builds. The file is rotated to `yadda.old.log` at startup once it
//! passes 1 MB.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;

use log::{LevelFilter, Log, Metadata, Record};

pub const FILE_NAME: &str = "yadda.log";
const OLD_FILE_NAME: &str = "yadda.old.log";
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

/// Empties the log and removes the one from before it. What's logged next starts at the top.
pub fn clear(dir: &Path) -> io::Result<()> {
    // The logger only appends, so it goes on at the new end.
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(dir.join(FILE_NAME))?;
    match fs::remove_file(dir.join(OLD_FILE_NAME)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn init(dir: &Path) {
    let path = dir.join(FILE_NAME);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_SIZE) {
        let _ = fs::rename(&path, dir.join(OLD_FILE_NAME));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_keeps_the_log_going() {
        let dir = std::env::temp_dir().join(format!("yadda-log-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(FILE_NAME);
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        log.write_all(b"before\n").unwrap();
        fs::write(dir.join(OLD_FILE_NAME), "older").unwrap();
        clear(&dir).unwrap();
        log.write_all(b"after\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "after\n");
        assert!(!dir.join(OLD_FILE_NAME).exists());
        clear(&dir).unwrap();
        drop(log);
        fs::remove_dir_all(&dir).unwrap();
    }
}
