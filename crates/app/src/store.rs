//! Snippets and settings on disk: `snippets.json` and `settings.json` in the data dir.
//!
//! Writes go to a `.tmp` file first, the previous file is kept as `.bak`, then the `.tmp`
//! replaces it, so a crash mid-write never leaves a half-written library. A file that
//! doesn't parse is renamed to `.corrupt` (never overwritten) and the `.bak` is tried.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{Context, Task};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::settings::Settings;

const LIBRARY_FILE: &str = "snippets.json";
const SETTINGS_FILE: &str = "settings.json";
const LIBRARY_VERSION: u32 = 1;
/// Typing in the editor changes the library on every keystroke; batch the writes.
const SAVE_DELAY: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnippetRecord {
    pub id: u64,
    pub name: String,
    pub body: String,
}

#[derive(Serialize, Deserialize)]
struct LibraryFile {
    version: u32,
    snippets: Vec<SnippetRecord>,
}

/// All persistent state. Lives in a GPUI entity on the UI thread; views observe it.
pub struct Store {
    dir: PathBuf,
    snippets: Vec<SnippetRecord>,
    settings: Settings,
    next_id: u64,
    library_dirty: bool,
    save_task: Option<Task<()>>,
}

impl Store {
    /// Loads both files, seeding the starter snippets on first run.
    pub fn load(dir: &Path) -> Self {
        let library_path = dir.join(LIBRARY_FILE);
        let (snippets, seeded) = match load_json::<LibraryFile>(&library_path) {
            Some(lib) => {
                if lib.version > LIBRARY_VERSION {
                    log::warn!(
                        "{LIBRARY_FILE} is version {}, newer than this build understands",
                        lib.version
                    );
                }
                (lib.snippets, false)
            }
            None if library_path.exists() || backup(&library_path).exists() => {
                // Unreadable files were set aside; start empty rather than seeding demo data
                // over what the user may want to recover.
                (Vec::new(), false)
            }
            None => (seed(), true),
        };
        let settings = load_json::<Settings>(&dir.join(SETTINGS_FILE)).unwrap_or_default();
        let next_id = snippets.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let mut store = Self {
            dir: dir.to_owned(),
            snippets,
            settings,
            next_id,
            library_dirty: seeded,
            save_task: None,
        };
        if seeded {
            log::info!("first run: wrote starter snippets");
            store.flush();
        }
        store
    }

    pub fn snippets(&self) -> &[SnippetRecord] {
        &self.snippets
    }

    pub fn get(&self, id: u64) -> Option<&SnippetRecord> {
        self.snippets.iter().find(|s| s.id == id)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn data_dir(&self) -> &Path {
        &self.dir
    }

    /// Adds a snippet at the end and returns its id.
    pub fn add(&mut self, name: String, body: String, cx: &mut Context<Self>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.snippets.push(SnippetRecord { id, name, body });
        self.library_changed(cx);
        id
    }

    pub fn set_name(&mut self, id: u64, name: String, cx: &mut Context<Self>) {
        if let Some(s) = self.snippets.iter_mut().find(|s| s.id == id)
            && s.name != name
        {
            s.name = name;
            self.library_changed(cx);
        }
    }

    pub fn set_body(&mut self, id: u64, body: String, cx: &mut Context<Self>) {
        if let Some(s) = self.snippets.iter_mut().find(|s| s.id == id)
            && s.body != body
        {
            s.body = body;
            self.library_changed(cx);
        }
    }

    pub fn remove(&mut self, id: u64, cx: &mut Context<Self>) {
        let before = self.snippets.len();
        self.snippets.retain(|s| s.id != id);
        if self.snippets.len() != before {
            self.library_changed(cx);
        }
    }

    /// Changes settings and saves them right away (they change rarely).
    pub fn update_settings(&mut self, f: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let before = self.settings.clone();
        f(&mut self.settings);
        if self.settings != before {
            if let Err(e) = save_json(&self.dir.join(SETTINGS_FILE), &self.settings) {
                log::error!("couldn't save settings: {e}");
            }
            cx.notify();
        }
    }

    /// Writes pending library changes now. Called on quit.
    pub fn flush(&mut self) {
        self.save_task = None;
        if !self.library_dirty {
            return;
        }
        let file = LibraryFile {
            version: LIBRARY_VERSION,
            snippets: self.snippets.clone(),
        };
        match save_json(&self.dir.join(LIBRARY_FILE), &file) {
            Ok(()) => self.library_dirty = false,
            Err(e) => log::error!("couldn't save snippets: {e}"),
        }
    }

    fn library_changed(&mut self, cx: &mut Context<Self>) {
        self.library_dirty = true;
        cx.notify();
        // Replacing the task cancels the previous timer.
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = this.update(cx, |store, _| store.flush());
        }));
    }
}

fn seed() -> Vec<SnippetRecord> {
    crate::snippets::STARTER
        .iter()
        .zip(1..)
        .map(|(&(name, body), id)| SnippetRecord {
            id,
            name: name.to_owned(),
            body: body.to_owned(),
        })
        .collect()
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn backup(path: &Path) -> PathBuf {
    with_suffix(path, ".bak")
}

/// Reads `path`, falling back to its `.bak`. A file that exists but doesn't parse is
/// renamed to `.corrupt` so it's kept for recovery and never overwritten.
fn load_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    for candidate in [path.to_owned(), backup(path)] {
        let text = match fs::read_to_string(&candidate) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => {
                log::error!("couldn't read {}: {e}", candidate.display());
                continue;
            }
        };
        match serde_json::from_str(&text) {
            Ok(value) => {
                if candidate != path {
                    log::warn!("loaded {} from its backup", path.display());
                }
                return Some(value);
            }
            Err(e) => {
                let corrupt = with_suffix(&candidate, ".corrupt");
                log::error!(
                    "{} doesn't parse ({e}); moved to {}",
                    candidate.display(),
                    corrupt.display()
                );
                if let Err(e) = fs::rename(&candidate, &corrupt) {
                    log::error!("couldn't move it aside: {e}");
                }
            }
        }
    }
    None
}

fn save_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let json = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
    let tmp = with_suffix(path, ".tmp");
    fs::write(&tmp, json)?;
    if path.exists()
        && let Err(e) = fs::copy(path, backup(path))
    {
        log::warn!("couldn't back up {}: {e}", path.display());
    }
    // Replaces the old file in one step (MoveFileEx with REPLACE_EXISTING).
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("snippets-store-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn round_trip_keeps_a_backup() {
        let dir = temp_dir("round-trip");
        let path = dir.join("x.json");
        save_json(&path, &vec![1, 2]).unwrap();
        save_json(&path, &vec![3]).unwrap();
        assert_eq!(load_json::<Vec<i32>>(&path), Some(vec![3]));
        assert_eq!(load_json::<Vec<i32>>(&backup(&path)), Some(vec![1, 2]));
        assert!(!with_suffix(&path, ".tmp").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_file_is_set_aside_and_backup_used() {
        let dir = temp_dir("corrupt");
        let path = dir.join("x.json");
        save_json(&path, &vec![1]).unwrap();
        save_json(&path, &vec![2]).unwrap();
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(load_json::<Vec<i32>>(&path), Some(vec![1]));
        assert!(with_suffix(&path, ".corrupt").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_file_is_none() {
        let dir = temp_dir("missing");
        assert_eq!(load_json::<Vec<i32>>(&dir.join("nope.json")), None);
        fs::remove_dir_all(dir).unwrap();
    }
}
