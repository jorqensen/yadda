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

use snippets_core::{Field, lift_options, option_fields, uses_option};

use crate::settings::Settings;

const LIBRARY_FILE: &str = "snippets.json";
const SETTINGS_FILE: &str = "settings.json";
/// 2: options are kept beside the text. In version 1 they were tags inside it.
/// 3: each language has its own options. In version 2 they shared the snippet's.
const LIBRARY_VERSION: u32 = 3;
/// Typing in the editor changes the library on every keystroke; batch the writes.
const SAVE_DELAY: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnippetRecord {
    pub id: u64,
    pub name: String,
    pub body: String,
    /// The folder it's in; `None` for the top level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<u64>,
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

    /// Moves options written as tags in the text (library version 1) beside it.
    fn lift_options(&mut self) -> bool {
        let mut changed = false;
        let texts = std::iter::once((&mut self.body, &mut self.options)).chain(
            self.translations
                .iter_mut()
                .map(|t| (&mut t.body, &mut t.options)),
        );
        for (body, options) in texts {
            if let Some((lifted, text)) = lift_options(body) {
                options.extend(lifted);
                *body = text;
                changed = true;
            }
        }
        changed
    }

    /// Gives each translation its own copy of the options it uses, which were shared in
    /// library version 2.
    fn split_options(&mut self) -> bool {
        let shared = self.option_fields();
        let mut changed = false;
        for translation in &mut self.translations {
            translation.options = shared
                .iter()
                .filter(|o| uses_option(&shared, &translation.body, &o.name))
                .map(Field::to_tag)
                .collect();
            changed |= !translation.options.is_empty();
        }
        changed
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
    pub id: u64,
    pub name: String,
}

#[derive(Serialize, Deserialize)]
struct LibraryFile {
    version: u32,
    /// Added after version 1 shipped; older files have none.
    #[serde(default)]
    folders: Vec<FolderRecord>,
    snippets: Vec<SnippetRecord>,
}

/// The folder the starter snippets go in on first run.
pub const EXAMPLES_FOLDER: &str = "Examples";

/// All persistent state. Lives in a GPUI entity on the UI thread; views observe it.
pub struct Store {
    dir: PathBuf,
    snippets: Vec<SnippetRecord>,
    folders: Vec<FolderRecord>,
    settings: Settings,
    next_id: u64,
    next_folder_id: u64,
    library_dirty: bool,
    save_task: Option<Task<()>>,
}

impl Store {
    /// Loads both files, seeding the starter snippets on first run.
    pub fn load(dir: &Path) -> Self {
        let library_path = dir.join(LIBRARY_FILE);
        let mut first_run = false;
        let (snippets, folders, changed) = match load_json::<LibraryFile>(&library_path) {
            Some(mut lib) => {
                if lib.version > LIBRARY_VERSION {
                    log::warn!(
                        "{LIBRARY_FILE} is version {}, newer than this build understands",
                        lib.version
                    );
                }
                let mut changed = false;
                for snippet in &mut lib.snippets {
                    changed |= match lib.version {
                        ..2 => snippet.lift_options(),
                        2 => snippet.split_options(),
                        _ => false,
                    };
                }
                if changed {
                    // Kept for good, unlike the `.bak` that the next save replaces.
                    let old = with_suffix(&library_path, &format!(".v{}", lib.version));
                    if let Err(e) = fs::copy(&library_path, &old) {
                        log::warn!("couldn't keep a copy of the old library: {e}");
                    }
                    log::info!("converted the library from version {}", lib.version);
                }
                (lib.snippets, lib.folders, changed)
            }
            None if library_path.exists() || backup(&library_path).exists() => {
                // Unreadable files were set aside; start empty rather than seeding demo data
                // over what the user may want to recover.
                (Vec::new(), Vec::new(), false)
            }
            None => {
                log::info!("first run: adding the examples");
                first_run = true;
                (Vec::new(), Vec::new(), true)
            }
        };
        let settings = load_json::<Settings>(&dir.join(SETTINGS_FILE)).unwrap_or_default();
        let next_id = snippets.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let next_folder_id = folders.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let mut store = Self {
            dir: dir.to_owned(),
            snippets,
            folders,
            next_folder_id,
            settings,
            next_id,
            library_dirty: changed,
            save_task: None,
        };
        if first_run {
            store.add_examples();
        }
        if changed {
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

    /// Every language used in the library, the most used first.
    pub fn languages(&self) -> Vec<String> {
        languages(&self.snippets)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn data_dir(&self) -> &Path {
        &self.dir
    }

    pub fn folders(&self) -> &[FolderRecord] {
        &self.folders
    }

    pub fn folder(&self, id: u64) -> Option<&FolderRecord> {
        self.folders.iter().find(|f| f.id == id)
    }

    /// Adds a snippet at the end of `folder` (or the top level) and returns its id.
    pub fn add(
        &mut self,
        name: String,
        body: String,
        folder: Option<u64>,
        cx: &mut Context<Self>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let folder = folder.filter(|f| self.folder(*f).is_some());
        self.snippets.push(SnippetRecord {
            id,
            name,
            body,
            folder,
            language: None,
            translations: Vec::new(),
            options: Vec::new(),
        });
        self.library_changed(cx);
        id
    }

    /// Replaces a snippet's text and options in every language.
    pub fn set_content(&mut self, id: u64, versions: Vec<Version>, cx: &mut Context<Self>) {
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
            self.library_changed(cx);
        }
    }

    pub fn set_name(&mut self, id: u64, name: String, cx: &mut Context<Self>) {
        if let Some(s) = self.snippets.iter_mut().find(|s| s.id == id)
            && s.name != name
        {
            s.name = name;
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

    pub fn set_folder(&mut self, id: u64, folder: Option<u64>, cx: &mut Context<Self>) {
        let folder = folder.filter(|f| self.folder(*f).is_some());
        if let Some(s) = self.snippets.iter_mut().find(|s| s.id == id)
            && s.folder != folder
        {
            s.folder = folder;
            self.library_changed(cx);
        }
    }

    /// Adds an empty folder at the end and returns its id.
    pub fn add_folder(&mut self, name: String, cx: &mut Context<Self>) -> u64 {
        let id = self.next_folder_id;
        self.next_folder_id += 1;
        self.folders.push(FolderRecord { id, name });
        self.library_changed(cx);
        id
    }

    pub fn rename_folder(&mut self, id: u64, name: String, cx: &mut Context<Self>) {
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == id)
            && f.name != name
        {
            f.name = name;
            self.library_changed(cx);
        }
    }

    /// Removes a folder. Its snippets are deleted with it, or moved to the top level.
    pub fn remove_folder(&mut self, id: u64, delete_snippets: bool, cx: &mut Context<Self>) {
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
            let id = self.next_folder_id;
            self.next_folder_id += 1;
            self.folders.push(FolderRecord {
                id,
                name: EXAMPLES_FOLDER.to_owned(),
            });
            id
        });
        for mut example in missing {
            example.id = self.next_id;
            example.folder = Some(folder);
            self.next_id += 1;
            self.snippets.push(example);
        }
    }

    fn examples_folder(&self) -> Option<u64> {
        self.folders
            .iter()
            .find(|f| f.name == EXAMPLES_FOLDER)
            .map(|f| f.id)
    }

    /// Deletes every snippet and folder, along with the older copies on disk. An error means
    /// some of it may still be in the data dir.
    pub fn erase_library(&mut self, cx: &mut Context<Self>) -> io::Result<()> {
        cx.notify();
        self.erase()
    }

    fn erase(&mut self) -> io::Result<()> {
        // Ids aren't reused, so nothing that remembers one finds another snippet.
        self.snippets.clear();
        self.folders.clear();
        self.save_task = None;
        self.library_dirty = true;
        // An empty library, not a missing one: that would bring the examples back.
        self.save_library()?;
        // Last, as saving makes a backup of what was there.
        remove_copies(&self.dir.join(LIBRARY_FILE))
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
        let file = LibraryFile {
            version: LIBRARY_VERSION,
            folders: self.folders.clone(),
            snippets: self.snippets.clone(),
        };
        save_json(&self.dir.join(LIBRARY_FILE), &file)?;
        self.library_dirty = false;
        Ok(())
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

/// The starter snippets, without an id or folder yet.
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
                id: 0,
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

fn backup(path: &Path) -> PathBuf {
    with_suffix(path, ".bak")
}

/// Removes everything kept next to `path`: its backup, unreadable files that were set aside
/// and libraries from before a conversion.
fn remove_copies(path: &Path) -> io::Result<()> {
    let old_versions = (1..LIBRARY_VERSION).map(|v| format!(".v{v}"));
    let suffixes = [".tmp", ".bak", ".corrupt", ".bak.corrupt"].map(str::to_owned);
    for suffix in suffixes.into_iter().chain(old_versions) {
        match fs::remove_file(with_suffix(path, &suffix)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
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
    fn examples_need_no_source_editing() {
        use crate::ui::body_edit::{is_plain, is_simple};
        for example in examples() {
            for version in example.versions() {
                let (options, body) = (&version.options, &version.body);
                let blocks = snippets_core::placed(options, body);
                let all = snippets_core::tags_with(options, body);
                let fields = crate::ui::chips::fields(options, &all);
                assert!(
                    blocks.iter().all(|p| is_simple(&p.inserts, &fields)),
                    "{}",
                    example.name
                );
                assert!(is_plain(body) || !blocks.is_empty(), "{}", example.name);
            }
        }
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
    fn reads_libraries_without_folders() {
        let old = r#"{"version":1,"snippets":[{"id":3,"name":"a","body":"b"}]}"#;
        let lib: LibraryFile = serde_json::from_str(old).unwrap();
        assert!(lib.folders.is_empty());
        assert_eq!(lib.snippets[0].folder, None);
        // Top-level snippets don't write a folder key.
        assert!(
            !serde_json::to_string(&lib.snippets[0])
                .unwrap()
                .contains("folder")
        );
    }

    fn record(json: &str) -> SnippetRecord {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn only_languages_with_text_are_insertable() {
        let s = record(
            r#"{"id":1,"name":"a","body":"Hi","language":"English","translations":[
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
            record(r#"{"id":1,"name":"a","body":""}"#)
                .insertable()
                .len(),
            1
        );
    }

    #[test]
    fn old_options_move_out_of_the_text() {
        let dir = temp_dir("lift");
        let old = r#"{"version":1,"snippets":[
            {"id":1,"name":"a","body":"Hi\n{{ps:toggle}}\n{{#if ps}}x{{/if}}"},
            {"id":2,"name":"b","body":"Hi {{name}}"}]}"#;
        fs::write(dir.join(LIBRARY_FILE), old).unwrap();
        let store = Store::load(&dir);
        assert_eq!(store.snippets[0].options, ["{{ps:toggle}}"]);
        assert_eq!(store.snippets[0].body, "Hi\n{{#if ps}}x{{/if}}");
        assert!(store.snippets[1].options.is_empty());
        // The old file is kept, and the converted one is written.
        let kept = fs::read_to_string(dir.join("snippets.json.v1")).unwrap();
        assert_eq!(kept, old);
        let again = Store::load(&dir);
        assert_eq!(again.snippets, store.snippets);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shared_options_are_split_by_language() {
        let dir = temp_dir("split");
        let old = r#"{"version":2,"snippets":[
            {"id":1,"name":"a","body":"{{#if ps}}x{{/if}}","language":"English",
             "options":["{{ps:toggle}}","{{b:toggle}}"],
             "translations":[{"language":"Dansk","body":"{{#if b}}y{{/if}}"},
                             {"language":"Deutsch","body":"z"}]}]}"#;
        fs::write(dir.join(LIBRARY_FILE), old).unwrap();
        let store = Store::load(&dir);
        let snippet = &store.snippets[0];
        assert_eq!(snippet.options, ["{{ps:toggle}}", "{{b:toggle}}"]);
        assert_eq!(snippet.translations[0].options, ["{{b:toggle}}"]);
        assert!(snippet.translations[1].options.is_empty());
        let kept = fs::read_to_string(dir.join("snippets.json.v2")).unwrap();
        assert_eq!(kept, old);
        assert_eq!(Store::load(&dir).snippets, store.snippets);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_missing_examples_are_restored() {
        let dir = temp_dir("examples");
        let mut store = Store::load(&dir);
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
        let mut store = Store::load(&dir);
        for name in [
            "snippets.json.bak",
            "snippets.json.v1",
            "snippets.json.corrupt",
            SETTINGS_FILE,
        ] {
            fs::write(dir.join(name), "old").unwrap();
        }
        store.erase().unwrap();

        let mut files: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        assert_eq!(files, [SETTINGS_FILE, LIBRARY_FILE]);
        assert_eq!(fs::read_to_string(dir.join(SETTINGS_FILE)).unwrap(), "old");
        let mut again = Store::load(&dir);
        assert!(again.snippets.is_empty() && again.folders.is_empty());
        // The examples can still be brought back.
        again.add_examples();
        assert_eq!(again.snippets.len(), examples().len());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn languages_by_use() {
        let a = record(
            r#"{"id":1,"name":"a","body":"","language":"English","translations":[{"language":"Dansk","body":""}]}"#,
        );
        let b = record(r#"{"id":2,"name":"b","body":"","language":"dansk"}"#);
        let c = record(r#"{"id":3,"name":"c","body":""}"#);
        assert_eq!(languages(&[a, b, c]), ["Dansk", "English"]);
    }

    #[test]
    fn missing_file_is_none() {
        let dir = temp_dir("missing");
        assert_eq!(load_json::<Vec<i32>>(&dir.join("nope.json")), None);
        fs::remove_dir_all(dir).unwrap();
    }
}
