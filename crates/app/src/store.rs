//! Snippets and settings on disk: `snippets.json` and `settings.json` in the data dir.
//!
//! Writes go to a `.tmp` file first, the previous file is kept as `.bak`, then the `.tmp`
//! replaces it, so a crash mid-write never leaves a half-written library. A file that
//! doesn't parse is renamed to `.corrupt` (never overwritten) and the `.bak` is tried.
//! Settings are more forgiving: only the values we don't know are skipped, and the file as it
//! was is kept as `.skipped`. All of these copies go in the `backups` folder.
//!
//! A file that can't be read, or that a newer Yadda wrote, stops Yadda from starting: going
//! on without it would end in saving over it.

pub mod share;

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{Context, Task};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use yadda_core::{Field, lift_options, option_fields};

use crate::backup::stamp;
use crate::id::Id;
use crate::settings::Settings;

const LIBRARY_FILE: &str = "snippets.json";
const SETTINGS_FILE: &str = "settings.json";
const BACKUPS_DIR: &str = "backups";
/// Starts the names of the copies kept of libraries that a restored backup replaced.
const REPLACED_PREFIX: &str = "before-restore-";
/// The same, for the library as it was before the last update.
const UPDATED_PREFIX: &str = "before-update-";
/// Goes up when an older Yadda would misread the file. Stays 1 until the first release.
const LIBRARY_VERSION: u32 = 1;
/// Typing in the editor changes the library on every keystroke; batch the writes.
const SAVE_DELAY: Duration = Duration::from_millis(500);
/// Virus scanners and sync apps lock files for a moment, so reading is tried again.
const READ_TRIES: u32 = 10;
const READ_RETRY_DELAY: Duration = Duration::from_millis(100);

/// Why Yadda can't start. Shown to the user.
#[derive(Debug)]
pub enum LoadError {
    /// A newer Yadda wrote the library.
    Newer,
    Unreadable(PathBuf, io::Error),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Newer => f.write_str(
                "Your snippets were saved by a newer version of Yadda. Update Yadda to open them.",
            ),
            Self::Unreadable(path, e) => write!(
                f,
                "Yadda couldn't read this file, so it didn't start:\n{}\n\nAnother app may be using it. Try again in a moment.\n\n{e}",
                path.display()
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnippetRecord {
    pub id: Id,
    pub name: String,
    pub body: String,
    /// The folder it's in; `None` for the top level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<Id>,
    /// The language `body` is written in, e.g. "English". Optional, even with translations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The same snippet in other languages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub translations: Vec<Translation>,
    /// What the form asks for `body` without inserting it, e.g. a checkbox that turns a
    /// P.S. on: one field tag each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// When it was last changed, in Unix milliseconds. `None` if it never was, like
    /// an untouched example.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Translation {
    pub language: String,
    pub body: String,
    /// The same as [`SnippetRecord::options`], for this language's text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

/// A snippet in one language: its text, and the options that uses. All of a snippet's
/// languages are equal and independent; the first is only stored differently (as `body`).
#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    /// `None` until the snippet gets a translation: only then does its language matter.
    pub language: Option<String>,
    pub body: String,
    pub options: Vec<Field>,
}

impl Version {
    /// The name shown on a tab or in the language list.
    pub fn label(&self) -> &str {
        self.language.as_deref().unwrap_or("Original")
    }

    pub fn is_in(&self, language: &str) -> bool {
        self.language
            .as_deref()
            .is_some_and(|l| same_language(l, language))
    }
}

/// Languages are typed by hand, so `dansk` and `Dansk` are the same one.
pub fn same_language(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl SnippetRecord {
    pub fn option_fields(&self) -> Vec<Field> {
        option_fields(&self.options)
    }

    /// Moves options written as tags in the text, as in the examples, beside it.
    fn lift_options(&mut self) {
        let texts = std::iter::once((&mut self.body, &mut self.options)).chain(
            self.translations
                .iter_mut()
                .map(|t| (&mut t.body, &mut t.options)),
        );
        for (body, options) in texts {
            if let Some((lifted, text)) = lift_options(body) {
                options.extend(lifted);
                *body = text;
            }
        }
    }

    /// The snippet in every language.
    pub fn versions(&self) -> Vec<Version> {
        std::iter::once(Version {
            language: self.language.clone(),
            body: self.body.clone(),
            options: self.option_fields(),
        })
        .chain(self.translations.iter().map(|t| Version {
            language: Some(t.language.clone()),
            body: t.body.clone(),
            options: option_fields(&t.options),
        }))
        .collect()
    }

    /// The languages to choose from when inserting: those with text. Never empty.
    pub fn insertable(&self) -> Vec<Version> {
        let mut versions = self.versions();
        if versions.iter().any(|v| !v.body.trim().is_empty()) {
            versions.retain(|v| !v.body.trim().is_empty());
        } else {
            versions.truncate(1);
        }
        versions
    }
}

/// Every language used in `snippets`, the most used first.
fn languages(snippets: &[SnippetRecord]) -> Vec<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for language in snippets.iter().flat_map(|s| {
        s.language
            .iter()
            .chain(s.translations.iter().map(|t| &t.language))
    }) {
        match counts.iter_mut().find(|(l, _)| same_language(l, language)) {
            Some((_, n)) => *n += 1,
            None => counts.push((language.clone(), 1)),
        }
    }
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    counts.into_iter().map(|(l, _)| l).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderRecord {
    pub id: Id,
    pub name: String,
    /// The same as [`SnippetRecord::edited`], for the folder itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited: Option<u64>,
}

#[derive(Serialize, Deserialize)]
pub struct LibraryFile {
    version: u32,
    folders: Vec<FolderRecord>,
    snippets: Vec<SnippetRecord>,
}

/// Only the version, which can be read from a library of any version.
#[derive(Deserialize)]
struct LibraryVersion {
    version: u32,
}

/// The folder the starter snippets go in on first run.
pub const EXAMPLES_FOLDER: &str = "Examples";

/// All persistent state. Lives in a GPUI entity on the UI thread; views observe it.
pub struct Store {
    dir: PathBuf,
    snippets: Vec<SnippetRecord>,
    folders: Vec<FolderRecord>,
    settings: Settings,
    /// Whether there was no library yet when it was loaded.
    first_run: bool,
    /// Goes up when the library changes, but not for the settings.
    revision: u64,
    library_dirty: bool,
    save_task: Option<Task<()>>,
}

impl Store {
    /// Loads both files, seeding the starter snippets on first run.
    pub fn load(dir: &Path) -> Result<Self, LoadError> {
        let library_path = dir.join(LIBRARY_FILE);
        let mut first_run = false;
        // Checked first, as the rest of a newer library may not parse.
        if load_json::<LibraryVersion>(&library_path)?.is_some_and(|l| l.version > LIBRARY_VERSION)
        {
            return Err(LoadError::Newer);
        }
        let (snippets, folders) = match load_json::<LibraryFile>(&library_path)? {
            Some(lib) => (lib.snippets, lib.folders),
            None if library_path.exists() || backup(&library_path).exists() => {
                // Unreadable files were set aside; start empty rather than seeding demo data
                // over what the user may want to recover.
                (Vec::new(), Vec::new())
            }
            None => {
                log::info!("first run: adding the examples");
                first_run = true;
                (Vec::new(), Vec::new())
            }
        };
        let settings = load_settings(&dir.join(SETTINGS_FILE))?;
        let mut store = Self {
            dir: dir.to_owned(),
            snippets,
            folders,
            settings,
            first_run,
            revision: 0,
            library_dirty: first_run,
            save_task: None,
        };
        if first_run {
            store.add_examples();
            store.flush();
        }
        Ok(store)
    }

    pub fn first_run(&self) -> bool {
        self.first_run
    }

    pub fn snippets(&self) -> &[SnippetRecord] {
        &self.snippets
    }

    pub fn get(&self, id: Id) -> Option<&SnippetRecord> {
        self.snippets.iter().find(|s| s.id == id)
    }

    /// Every language used in the library, the most used first.
    pub fn languages(&self) -> Vec<String> {
        languages(&self.snippets)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The whole library, as it's saved.
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(&self.to_file())
    }

    fn to_file(&self) -> LibraryFile {
        LibraryFile {
            version: LIBRARY_VERSION,
            folders: self.folders.clone(),
            snippets: self.snippets.clone(),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.dir
    }

    pub fn folders(&self) -> &[FolderRecord] {
        &self.folders
    }

    pub fn folder(&self, id: Id) -> Option<&FolderRecord> {
        self.folders.iter().find(|f| f.id == id)
    }

    /// Adds a snippet at the end of `folder` (or the top level) and returns its id.
    pub fn add(
        &mut self,
        name: String,
        body: String,
        folder: Option<Id>,
        cx: &mut Context<Self>,
    ) -> Id {
        let id = Id::random();
        let folder = folder.filter(|f| self.folder(*f).is_some());
        self.snippets.push(SnippetRecord {
            id,
            name,
            body,
            folder,
            language: None,
            translations: Vec::new(),
            options: Vec::new(),
            edited: now(),
        });
        self.library_changed(cx);
        id
    }

    /// Replaces a snippet's text and options in every language.
    pub fn set_content(&mut self, id: Id, versions: Vec<Version>, cx: &mut Context<Self>) {
        let tags = |options: &[Field]| options.iter().map(Field::to_tag).collect::<Vec<_>>();
        let mut versions = versions.into_iter();
        let Some(first) = versions.next() else {
            return;
        };
        let options = tags(&first.options);
        let translations: Vec<Translation> = versions
            .map(|v| Translation {
                language: v.language.unwrap_or_default(),
                body: v.body,
                options: tags(&v.options),
            })
            .collect();
        if let Some(s) = self.snippets.iter_mut().find(|s| s.id == id)
            && (s.body != first.body
                || s.language != first.language
                || s.translations != translations
                || s.options != options)
        {
            s.body = first.body;
            s.language = first.language;
            s.translations = translations;
            s.options = options;
            s.edited = now();
            self.library_changed(cx);
        }
    }

    pub fn set_name(&mut self, id: Id, name: String, cx: &mut Context<Self>) {
        if let Some(s) = self.snippets.iter_mut().find(|s| s.id == id)
            && s.name != name
        {
            s.name = name;
            s.edited = now();
            self.library_changed(cx);
        }
    }

    pub fn remove(&mut self, id: Id, cx: &mut Context<Self>) {
        let before = self.snippets.len();
        self.snippets.retain(|s| s.id != id);
        if self.snippets.len() != before {
            self.library_changed(cx);
        }
    }

    pub fn set_folder(&mut self, id: Id, folder: Option<Id>, cx: &mut Context<Self>) {
        let folder = folder.filter(|f| self.folder(*f).is_some());
        if let Some(s) = self.snippets.iter_mut().find(|s| s.id == id)
            && s.folder != folder
        {
            s.folder = folder;
            s.edited = now();
            self.library_changed(cx);
        }
    }

    /// Adds an empty folder at the end and returns its id.
    pub fn add_folder(&mut self, name: String, cx: &mut Context<Self>) -> Id {
        let id = Id::random();
        self.folders.push(FolderRecord {
            id,
            name,
            edited: now(),
        });
        self.library_changed(cx);
        id
    }

    pub fn rename_folder(&mut self, id: Id, name: String, cx: &mut Context<Self>) {
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == id)
            && f.name != name
        {
            f.name = name;
            f.edited = now();
            self.library_changed(cx);
        }
    }

    /// Removes a folder. Its snippets are deleted with it, or moved to the top level.
    pub fn remove_folder(&mut self, id: Id, delete_snippets: bool, cx: &mut Context<Self>) {
        let before = self.folders.len();
        self.folders.retain(|f| f.id != id);
        if self.folders.len() == before {
            return;
        }
        if delete_snippets {
            self.snippets.retain(|s| s.folder != Some(id));
        } else {
            for s in self.snippets.iter_mut().filter(|s| s.folder == Some(id)) {
                s.folder = None;
                s.edited = now();
            }
        }
        self.library_changed(cx);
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

    /// The examples that aren't in the library. One that was edited still counts as there
    /// while it keeps its name and folder, and one that was moved while it keeps its text.
    pub fn missing_examples(&self) -> Vec<SnippetRecord> {
        let folder = self.examples_folder();
        let mut missing = examples();
        missing.retain(|example| {
            !self.snippets.iter().any(|s| {
                s.name == example.name
                    && (s.body == example.body || (folder.is_some() && s.folder == folder))
            })
        });
        missing
    }

    /// Adds the missing examples back, in the Examples folder. Changes nothing else.
    pub fn restore_examples(&mut self, cx: &mut Context<Self>) {
        self.add_examples();
        self.library_changed(cx);
    }

    fn add_examples(&mut self) {
        let missing = self.missing_examples();
        if missing.is_empty() {
            return;
        }
        let folder = self.examples_folder().unwrap_or_else(|| {
            let id = Id::random();
            self.folders.push(FolderRecord {
                id,
                name: EXAMPLES_FOLDER.to_owned(),
                edited: None,
            });
            id
        });
        for mut example in missing {
            example.folder = Some(folder);
            self.snippets.push(example);
        }
    }

    fn examples_folder(&self) -> Option<Id> {
        self.folders
            .iter()
            .find(|f| f.name == EXAMPLES_FOLDER)
            .map(|f| f.id)
    }

    /// Replaces the whole library with `file`, after saving a copy of it on disk. Changes
    /// nothing if that fails.
    pub fn replace(&mut self, file: LibraryFile, cx: &mut Context<Self>) -> io::Result<()> {
        self.replace_library(file)?;
        self.library_changed(cx);
        Ok(())
    }

    fn replace_library(&mut self, file: LibraryFile) -> io::Result<()> {
        self.keep_copy(REPLACED_PREFIX)?;
        self.folders = file.folders;
        self.snippets = file.snippets;
        for snippet in &mut self.snippets {
            let exists = |id: &Id| self.folders.iter().any(|f| f.id == *id);
            snippet.folder = snippet.folder.filter(exists);
        }
        Ok(())
    }

    /// Saves a copy of the library on disk, in a new file. Not if it's empty.
    fn keep_copy(&self, prefix: &str) -> io::Result<()> {
        if self.snippets.is_empty() && self.folders.is_empty() {
            return Ok(());
        }
        let time = yadda_win::local_now().map(stamp).unwrap_or_default();
        let copy = self.dir.join(BACKUPS_DIR);
        let copy = copy.join(format!("{prefix}{time}.yadda"));
        create_parent(&copy)?;
        fs::write(copy, self.to_json()?)
    }

    /// Saves a copy of the library before an update, instead of the one from the last update.
    pub fn copy_before_update(&self) -> io::Result<()> {
        remove_kept(&self.dir.join(BACKUPS_DIR), &[UPDATED_PREFIX])?;
        self.keep_copy(UPDATED_PREFIX)
    }

    /// Deletes every snippet and folder, along with the older copies on disk. An error means
    /// some of it may still be in the data dir.
    pub fn erase_library(&mut self, cx: &mut Context<Self>) -> io::Result<()> {
        self.revision += 1;
        cx.notify();
        self.erase()
    }

    fn erase(&mut self) -> io::Result<()> {
        self.snippets.clear();
        self.folders.clear();
        self.save_task = None;
        self.library_dirty = true;
        // An empty library, not a missing one: that would bring the examples back.
        self.save_library()?;
        // Last, as saving makes a backup of what was there.
        remove_copies(&self.dir.join(LIBRARY_FILE))?;
        remove_kept(
            &self.dir.join(BACKUPS_DIR),
            &[REPLACED_PREFIX, UPDATED_PREFIX],
        )
    }

    /// Writes pending library changes now. Called on quit.
    pub fn flush(&mut self) {
        self.save_task = None;
        if !self.library_dirty {
            return;
        }
        if let Err(e) = self.save_library() {
            log::error!("couldn't save snippets: {e}");
        }
    }

    fn save_library(&mut self) -> io::Result<()> {
        save_json(&self.dir.join(LIBRARY_FILE), &self.to_file())?;
        self.library_dirty = false;
        Ok(())
    }

    fn library_changed(&mut self, cx: &mut Context<Self>) {
        self.library_dirty = true;
        self.revision += 1;
        cx.notify();
        // Replacing the task cancels the previous timer.
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = this.update(cx, |store, _| store.flush());
        }));
    }
}

/// The time for `edited`.
fn now() -> Option<u64> {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since_epoch.as_millis()).ok()
}

/// The starter snippets, without a folder yet.
fn examples() -> Vec<SnippetRecord> {
    let plain = crate::snippets::STARTER
        .iter()
        .map(|&(name, body)| (name, None, body, &[][..]));
    let translated = crate::snippets::TRANSLATED
        .iter()
        .map(|&(name, language, body, translations)| (name, Some(language), body, translations));
    plain
        .chain(translated)
        .map(|(name, language, body, translations)| {
            let mut record = SnippetRecord {
                id: Id::random(),
                name: name.to_owned(),
                body: body.to_owned(),
                folder: None,
                language: language.map(str::to_owned),
                translations: translations
                    .iter()
                    .map(|&(language, body)| Translation {
                        language: language.to_owned(),
                        body: body.to_owned(),
                        options: Vec::new(),
                    })
                    .collect(),
                options: Vec::new(),
                edited: None,
            };
            record.lift_options();
            record
        })
        .collect()
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Where a copy of `path` is kept: in the backups folder next to it.
fn copy_path(path: &Path, suffix: &str) -> PathBuf {
    let name = path.file_name().unwrap_or_default();
    with_suffix(&path.with_file_name(BACKUPS_DIR).join(name), suffix)
}

fn backup(path: &Path) -> PathBuf {
    copy_path(path, ".bak")
}

fn create_parent(path: &Path) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)
}

/// Removes every copy of `path`: its backup and unreadable files that were set aside.
fn remove_copies(path: &Path) -> io::Result<()> {
    let copies = [".bak", ".corrupt", ".bak.corrupt"].map(|suffix| copy_path(path, suffix));
    for copy in copies.into_iter().chain([with_suffix(path, ".tmp")]) {
        match fs::remove_file(copy) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Removes the copies of libraries whose names start with one of `prefixes`.
fn remove_kept(backups: &Path, prefixes: &[&str]) -> io::Result<()> {
    let entries = match fs::read_dir(backups) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if prefixes.iter().any(|prefix| name.starts_with(prefix)) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Reads the settings. If some were skipped, the file is copied first, as the next save drops them.
fn load_settings(path: &Path) -> Result<Settings, LoadError> {
    let Some(file) = load_json::<Map<String, Value>>(path)? else {
        return Ok(Settings::default());
    };
    let (settings, skipped) = Settings::from_json(file.clone());
    if skipped {
        let copy = copy_path(path, ".skipped");
        let json = serde_json::to_string_pretty(&file).map_err(io::Error::other);
        let copied = create_parent(&copy).and_then(|()| fs::write(&copy, json?));
        if let Err(e) = copied {
            log::error!("couldn't keep a copy of the settings: {e}");
        }
    }
    Ok(settings)
}

/// Reads `path`, falling back to its `.bak`. A file that exists but doesn't parse is
/// moved to the backups as `.corrupt` so it's kept for recovery and never overwritten. One that can't be
/// read is an error, as it may be fine.
fn load_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, LoadError> {
    let candidates = [
        (path.to_owned(), copy_path(path, ".corrupt")),
        (backup(path), copy_path(path, ".bak.corrupt")),
    ];
    for (candidate, corrupt) in candidates {
        let bytes = match read(&candidate) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(LoadError::Unreadable(candidate, e)),
        };
        match serde_json::from_slice(&bytes) {
            Ok(value) => {
                if candidate != path {
                    log::warn!("loaded {} from its backup", path.display());
                }
                return Ok(Some(value));
            }
            Err(e) => {
                log::error!(
                    "{} doesn't parse ({e}); moving it to {}",
                    candidate.display(),
                    corrupt.display()
                );
                let moved = create_parent(&corrupt).and_then(|()| fs::rename(&candidate, &corrupt));
                if let Err(e) = moved {
                    log::error!("couldn't move it aside: {e}");
                }
            }
        }
    }
    Ok(None)
}

/// Reads a file, waiting a little if another app has it locked.
fn read(path: &Path) -> io::Result<Vec<u8>> {
    let mut tries = 1;
    loop {
        match fs::read(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound && tries < READ_TRIES => {
                tries += 1;
                thread::sleep(READ_RETRY_DELAY);
            }
            result => return result,
        }
    }
}

fn save_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let json = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
    let tmp = with_suffix(path, ".tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(json.as_bytes())?;
    // Otherwise a power cut after the rename can leave an empty file.
    file.sync_all()?;
    drop(file);
    if path.exists() {
        let copy = backup(path);
        if let Err(e) = create_parent(&copy).and_then(|()| fs::copy(path, &copy)) {
            log::warn!("couldn't back up {}: {e}", path.display());
        }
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
    fn examples_need_no_source_editing() {
        for example in examples() {
            for version in example.versions() {
                assert!(
                    crate::ui::body_edit::is_simple(&version.options, &version.body),
                    "{}",
                    example.name
                );
            }
        }
    }

    #[test]
    fn round_trip_keeps_a_backup() {
        let dir = temp_dir("round-trip");
        let path = dir.join("x.json");
        save_json(&path, &vec![1, 2]).unwrap();
        save_json(&path, &vec![3]).unwrap();
        assert_eq!(load_json::<Vec<i32>>(&path).unwrap(), Some(vec![3]));
        assert_eq!(
            load_json::<Vec<i32>>(&dir.join("backups/x.json.bak")).unwrap(),
            Some(vec![1, 2])
        );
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
        assert_eq!(load_json::<Vec<i32>>(&path).unwrap(), Some(vec![1]));
        assert!(!path.exists());
        assert!(dir.join("backups/x.json.corrupt").exists());
        // With the backup broken too, both are kept.
        fs::write(backup(&path), "{ not json").unwrap();
        assert_eq!(load_json::<Vec<i32>>(&path).unwrap(), None);
        assert!(dir.join("backups/x.json.corrupt").exists());
        assert!(dir.join("backups/x.json.bak.corrupt").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    fn record(json: &str) -> SnippetRecord {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn only_languages_with_text_are_insertable() {
        let s = record(
            r#"{"id":"00000000-0000-4000-8000-000000000001","name":"a","body":"Hi","language":"English","translations":[
                {"language":"Dansk","body":"Hej"},{"language":"Deutsch","body":" \n"}]}"#,
        );
        let labels = |s: &SnippetRecord| -> Vec<String> {
            s.insertable()
                .iter()
                .map(|v| v.label().to_owned())
                .collect()
        };
        assert_eq!(labels(&s), ["English", "Dansk"]);
        // Nothing written yet: still one version, so the snippet can be picked.
        assert_eq!(
            record(r#"{"id":"00000000-0000-4000-8000-000000000001","name":"a","body":""}"#)
                .insertable()
                .len(),
            1
        );
    }

    #[test]
    fn newer_libraries_are_left_alone() {
        let dir = temp_dir("newer");
        let newer = r#"{"version":99,"snippets":"something else"}"#;
        fs::write(dir.join(LIBRARY_FILE), newer).unwrap();
        assert!(matches!(Store::load(&dir), Err(LoadError::Newer)));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(dir.join(LIBRARY_FILE)).unwrap(), newer);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn locked_libraries_are_left_alone() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = temp_dir("locked");
        let path = dir.join(LIBRARY_FILE);
        fs::write(&path, r#"{"version":1,"folders":[],"snippets":[]}"#).unwrap();
        create_parent(&backup(&path)).unwrap();
        fs::write(backup(&path), r#"{"version":1,"folders":[],"snippets":[]}"#).unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(matches!(
            Store::load(&dir),
            Err(LoadError::Unreadable(p, _)) if p == path
        ));
        drop(lock);
        assert!(Store::load(&dir).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_missing_examples_are_restored() {
        let dir = temp_dir("examples");
        let mut store = Store::load(&dir).unwrap();
        let all = examples().len();
        assert_eq!(store.snippets.len(), all);
        assert!(store.missing_examples().is_empty());

        store.snippets[0].body = "edited".into();
        store.snippets[1].folder = None;
        let removed = store.snippets.pop().unwrap();
        store.add_examples();
        assert_eq!(store.snippets.len(), all);
        assert_eq!(store.folders.len(), 1);
        assert_eq!(store.snippets[0].body, "edited");
        let restored = store.snippets.last().unwrap();
        assert_eq!(restored.name, removed.name);
        assert_eq!(restored.folder, Some(store.folders[0].id));
        assert_ne!(restored.id, removed.id);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn erasing_leaves_no_copies_and_no_examples() {
        let dir = temp_dir("erase");
        let mut store = Store::load(&dir).unwrap();
        assert!(store.first_run());
        let backups = dir.join(BACKUPS_DIR);
        fs::create_dir_all(&backups).unwrap();
        for name in [
            "snippets.json.bak",
            "snippets.json.corrupt",
            "settings.json.bak",
        ] {
            fs::write(backups.join(name), "old").unwrap();
        }
        fs::write(dir.join(SETTINGS_FILE), "old").unwrap();
        store.erase().unwrap();

        let files = |dir: &Path| {
            let mut files: Vec<_> = fs::read_dir(dir)
                .unwrap()
                .map(|f| f.unwrap().file_name().into_string().unwrap())
                .collect();
            files.sort();
            files
        };
        assert_eq!(files(&dir), [BACKUPS_DIR, SETTINGS_FILE, LIBRARY_FILE]);
        assert_eq!(files(&backups), ["settings.json.bak"]);
        assert_eq!(fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap(), "old");
        let mut again = Store::load(&dir).unwrap();
        assert!(!again.first_run());
        assert!(again.snippets.is_empty() && again.folders.is_empty());
        // The examples can still be brought back.
        again.add_examples();
        assert_eq!(again.snippets.len(), examples().len());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn replacing_keeps_a_copy_until_erased() {
        let dir = temp_dir("replace");
        let mut store = Store::load(&dir).unwrap();
        let before = store.to_json().unwrap();
        let file = r#"{"version":1,"folders":[],"snippets":[
            {"id":"00000000-0000-4000-8000-000000000001","name":"a","body":"b","edited":5,
             "folder":"00000000-0000-4000-8000-000000000009"}]}"#;
        store
            .replace_library(share::parse(file.as_bytes()).unwrap())
            .unwrap();
        assert!(store.folders.is_empty());
        assert_eq!(store.snippets.len(), 1);
        // The id and time stay; a folder that doesn't exist would hide the snippet.
        assert_eq!(store.snippets[0].id.short(), 0x8000_0000_0000_0001);
        assert_eq!(store.snippets[0].edited, Some(5));
        assert_eq!(store.snippets[0].folder, None);

        let copies = || -> Vec<PathBuf> {
            let files = fs::read_dir(dir.join(BACKUPS_DIR)).unwrap();
            files.map(|f| f.unwrap().path()).collect()
        };
        assert_eq!(copies().len(), 1);
        assert_eq!(fs::read_to_string(&copies()[0]).unwrap(), before);
        // Only one from before an update.
        store.copy_before_update().unwrap();
        store.copy_before_update().unwrap();
        assert_eq!(copies().len(), 2);
        store.erase().unwrap();
        assert!(copies().is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn languages_by_use() {
        let a = record(
            r#"{"id":"00000000-0000-4000-8000-000000000001","name":"a","body":"","language":"English","translations":[{"language":"Dansk","body":""}]}"#,
        );
        let b = record(
            r#"{"id":"00000000-0000-4000-8000-000000000002","name":"b","body":"","language":"dansk"}"#,
        );
        let c = record(r#"{"id":"00000000-0000-4000-8000-000000000003","name":"c","body":""}"#);
        assert_eq!(languages(&[a, b, c]), ["Dansk", "English"]);
    }

    #[test]
    fn skipped_settings_are_kept_in_a_copy() {
        let dir = temp_dir("settings");
        let path = dir.join(SETTINGS_FILE);
        let copy = copy_path(&path, ".skipped");
        assert_eq!(load_settings(&path).unwrap(), Settings::default());

        fs::write(&path, r#"{ "edge_tab": true }"#).unwrap();
        assert!(load_settings(&path).unwrap().edge_tab);
        assert!(!copy.exists());

        let file = r#"{ "edge_tab": true, "theme": "sepia" }"#;
        fs::write(&path, file).unwrap();
        assert!(load_settings(&path).unwrap().edge_tab);
        // The file itself stays until a setting is changed.
        assert_eq!(fs::read_to_string(&path).unwrap(), file);
        assert!(fs::read_to_string(&copy).unwrap().contains("sepia"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_file_is_none() {
        let dir = temp_dir("missing");
        assert_eq!(load_json::<Vec<i32>>(&dir.join("nope.json")).unwrap(), None);
        fs::remove_dir_all(dir).unwrap();
    }
}
