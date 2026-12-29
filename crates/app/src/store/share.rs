//! Exporting snippets to a file and importing them, to share them or move them to another
//! PC. The file is a library like `snippets.json`, with only what was exported in it.
//!
//! Importing only adds, beside what's already there: it never changes, removes or adds to
//! the user's own snippets and folders.

use std::path::Path;
use std::{fmt, fs, io};

use super::{
    FolderRecord, LIBRARY_VERSION, LibraryFile, LibraryVersion, SnippetRecord, Store, now,
};
use crate::id::Id;
use gpui::Context;

/// Far more than any library. Anything bigger was picked by mistake, and isn't read into
/// memory.
const MAX_FILE_SIZE: u64 = 64 * 1024 * 1024;

/// What to export.
#[derive(Debug, Clone, Copy)]
pub enum Selection {
    All,
    Folder(Id),
    Snippet(Id),
}

/// What importing a file did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub snippets: usize,
    pub folders: usize,
    /// Snippets that were already in the library.
    pub skipped: usize,
}

/// Why a file can't be imported. Shown to the user.
#[derive(Debug)]
pub enum ImportError {
    /// A newer Yadda exported it.
    Newer,
    /// It's not a file with snippets, or it's damaged.
    Invalid,
    Unreadable(io::Error),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Newer => f.write_str(
                "This file is from a newer version of Yadda. Update Yadda to import it.",
            ),
            Self::Invalid => f.write_str("This isn't a Yadda file, or it's damaged."),
            Self::Unreadable(e) => write!(f, "The file couldn't be read: {e}"),
        }
    }
}

/// Reads an exported file.
pub fn read_export(path: &Path) -> Result<LibraryFile, ImportError> {
    let size = fs::metadata(path).map_err(ImportError::Unreadable)?.len();
    if size > MAX_FILE_SIZE {
        return Err(ImportError::Invalid);
    }
    parse(&fs::read(path).map_err(ImportError::Unreadable)?)
}

/// The same, from the file's contents.
pub fn parse(bytes: &[u8]) -> Result<LibraryFile, ImportError> {
    let invalid = |e| {
        log::warn!("couldn't import a file: {e}");
        ImportError::Invalid
    };
    // Checked first, as the rest of a newer file may not parse.
    let version: LibraryVersion = serde_json::from_slice(bytes).map_err(invalid)?;
    if version.version > LIBRARY_VERSION {
        return Err(ImportError::Newer);
    }
    serde_json::from_slice(bytes).map_err(invalid)
}

impl Store {
    /// The contents of a file with the selected snippets, as saved. `None` if the selected
    /// folder or snippet doesn't exist.
    pub fn export(&self, selection: Selection) -> Option<serde_json::Result<String>> {
        let (mut folders, mut snippets) = match selection {
            Selection::All => (self.folders.clone(), self.snippets.clone()),
            Selection::Folder(id) => {
                let inside = self.snippets.iter().filter(|s| s.folder == Some(id));
                (vec![self.folder(id)?.clone()], inside.cloned().collect())
            }
            Selection::Snippet(id) => {
                let mut snippet = self.get(id)?.clone();
                snippet.folder = None;
                (Vec::new(), vec![snippet])
            }
        };
        // Of no use to others.
        folders.iter_mut().for_each(|f| f.edited = None);
        snippets.iter_mut().for_each(|s| s.edited = None);
        Some(serde_json::to_string_pretty(&LibraryFile {
            version: LIBRARY_VERSION,
            folders,
            snippets,
        }))
    }

    /// Adds what's in an exported file.
    pub fn import(&mut self, file: LibraryFile, cx: &mut Context<Self>) -> Imported {
        let imported = self.add_copies(file);
        if imported.snippets + imported.folders > 0 {
            self.library_changed(cx);
        }
        imported
    }

    /// Adds each folder in the file as a new one, whole, and the snippets outside them to the
    /// top level. What's already in the library in full is skipped.
    pub fn add_copies(&mut self, file: LibraryFile) -> Imported {
        let mut imported = Imported::default();
        // Only names we had before the import clash: two in the file may well be the same.
        let mut folder_names = Names::new(
            self.folders.iter().map(|f| &f.name),
            file.folders.iter().map(|f| &f.name),
        );
        let mut snippet_names = Names::new(
            self.snippets.iter().map(|s| &s.name),
            file.snippets.iter().map(|s| &s.name),
        );
        let is_known = |s: &SnippetRecord| self.snippets.iter().any(|ours| is_copy(ours, s));
        let known: Vec<bool> = file.snippets.iter().map(is_known).collect();

        // The folders in the file, and the new ones for them; `None` for one to skip.
        let mut folders: Vec<(Id, Option<Id>)> = Vec::new();
        for folder in file.folders {
            let mut inside = file
                .snippets
                .iter()
                .zip(&known)
                .filter(|(s, _)| s.folder == Some(folder.id))
                .map(|(_, known)| *known)
                .peekable();
            let skip = if inside.peek().is_some() {
                inside.all(|known| known)
            } else {
                folder_names.has(&folder.name)
            };
            let new = (!skip).then(Id::random);
            folders.push((folder.id, new));
            if let Some(id) = new {
                self.folders.push(FolderRecord {
                    id,
                    name: folder_names.unique(folder.name),
                    edited: now(),
                });
                imported.folders += 1;
            }
        }

        for (mut snippet, known) in file.snippets.into_iter().zip(known) {
            let folder = snippet
                .folder
                .and_then(|id| folders.iter().find(|(theirs, _)| *theirs == id))
                .map(|&(_, new)| new);
            let skip = match folder {
                Some(new) => new.is_none(),
                None => known,
            };
            if skip {
                imported.skipped += 1;
                continue;
            }
            snippet.id = Id::random();
            snippet.name = snippet_names.unique(snippet.name);
            snippet.folder = folder.flatten();
            snippet.edited = now();
            self.snippets.push(snippet);
            imported.snippets += 1;
        }
        imported
    }
}

/// The names in use during an import.
struct Names {
    ours: Vec<String>,
    /// Ours, the file's, and those made up since.
    taken: Vec<String>,
}

impl Names {
    fn new<'a>(
        ours: impl Iterator<Item = &'a String>,
        theirs: impl Iterator<Item = &'a String>,
    ) -> Self {
        let ours: Vec<String> = ours.cloned().collect();
        let taken = ours
            .iter()
            .chain(theirs.collect::<Vec<_>>())
            .cloned()
            .collect();
        Self { ours, taken }
    }

    fn has(&self, name: &str) -> bool {
        self.ours.iter().any(|n| same(n, name))
    }

    /// `name`, with a number if we already had it, e.g. `Signature (2)`.
    fn unique(&mut self, name: String) -> String {
        if name.trim().is_empty() || !self.has(&name) {
            return name;
        }
        let mut number = 2;
        loop {
            let numbered = format!("{} ({number})", name.trim());
            if !self.taken.iter().any(|t| same(t, &numbered)) {
                self.taken.push(numbered.clone());
                return numbered;
            }
            number += 1;
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Whether `ours` is `theirs`, maybe numbered by an earlier import.
fn is_copy(ours: &SnippetRecord, theirs: &SnippetRecord) -> bool {
    ours.body == theirs.body
        && ours.language == theirs.language
        && ours.translations == theirs.translations
        && ours.options == theirs.options
        && (same(&ours.name, &theirs.name) || is_numbered(&ours.name, &theirs.name))
}

/// Whether `name` is `base` with a number from [`Names::unique`].
fn is_numbered(name: &str, base: &str) -> bool {
    name.strip_prefix(base.trim())
        .and_then(|rest| rest.strip_prefix(" (")?.strip_suffix(')'))
        .is_some_and(|n| n.parse::<u32>().is_ok())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::settings::Settings;

    fn store() -> Store {
        Store {
            dir: PathBuf::new(),
            snippets: Vec::new(),
            folders: Vec::new(),
            settings: Settings::default(),
            first_run: false,
            revision: 0,
            library_dirty: false,
            save_task: None,
        }
    }

    impl Store {
        fn put(&mut self, name: &str, body: &str, folder: Option<Id>) -> Id {
            let id = Id::random();
            self.snippets.push(SnippetRecord {
                id,
                name: name.into(),
                body: body.into(),
                folder,
                language: None,
                translations: Vec::new(),
                options: Vec::new(),
                edited: now(),
            });
            id
        }

        fn put_folder(&mut self, name: &str) -> Id {
            let id = Id::random();
            self.folders.push(FolderRecord {
                id,
                name: name.into(),
                edited: now(),
            });
            id
        }

        fn exported(&self, selection: Selection) -> LibraryFile {
            parse(self.export(selection).unwrap().unwrap().as_bytes()).unwrap()
        }

        /// Each snippet's folder, name and text.
        fn contents(&self) -> Vec<(&str, &str, &str)> {
            let folder = |s: &SnippetRecord| {
                s.folder
                    .map_or("", |id| self.folder(id).unwrap().name.as_str())
            };
            self.snippets
                .iter()
                .map(|s| (folder(s), s.name.as_str(), s.body.as_str()))
                .collect()
        }
    }

    fn imported(snippets: usize, folders: usize, skipped: usize) -> Imported {
        Imported {
            snippets,
            folders,
            skipped,
        }
    }

    #[test]
    fn exports_only_what_was_selected() {
        let mut from = store();
        let work = from.put_folder("Work");
        let home = from.put_folder("Home");
        let a = from.put("a", "1", Some(work));
        from.put("b", "2", Some(home));
        from.put("c", "3", None);

        let file = from.exported(Selection::Snippet(a));
        assert!(file.folders.is_empty());
        assert_eq!(file.snippets.len(), 1);
        assert_eq!(file.snippets[0].folder, None);
        assert_eq!(file.snippets[0].edited, None);

        let file = from.exported(Selection::Folder(home));
        assert_eq!((file.folders.len(), file.snippets.len()), (1, 1));
        assert_eq!(file.snippets[0].name, "b");
        assert!(from.export(Selection::Folder(a)).is_none());
    }

    #[test]
    fn a_whole_library_moves_as_it_is() {
        let mut from = store();
        let work = from.put_folder("Work");
        from.put_folder("Empty");
        from.put("a", "1", Some(work));
        // The same name twice, and an exact copy.
        from.put("a", "2", None);
        from.put("a", "2", None);
        from.put("", "3", None);
        let mut to = store();
        assert_eq!(
            to.add_copies(from.exported(Selection::All)),
            imported(4, 2, 0)
        );
        assert_eq!(to.contents(), from.contents());
        assert_ne!(to.snippets[0].id, from.snippets[0].id);
        // Again: nothing to add.
        assert_eq!(
            to.add_copies(from.exported(Selection::All)),
            imported(0, 0, 4)
        );
    }

    #[test]
    fn clashing_names_are_numbered() {
        let mut from = store();
        let theirs = from.put("Signature", "Bo", None);
        let mut to = store();
        let mine = to.put_folder("Mine");
        to.put("signature", "Al", Some(mine));
        assert_eq!(
            to.add_copies(from.exported(Selection::Snippet(theirs))),
            imported(1, 0, 0)
        );
        let expected = [("Mine", "signature", "Al"), ("", "Signature (2)", "Bo")];
        assert_eq!(to.contents(), expected);
        // The numbered one is recognized.
        assert_eq!(
            to.add_copies(from.exported(Selection::Snippet(theirs))),
            imported(0, 0, 1)
        );
        // An edited one is another snippet.
        from.snippets[0].body = "Bo B.".into();
        to.add_copies(from.exported(Selection::Snippet(theirs)));
        assert_eq!(to.contents()[..2], expected);
        assert_eq!(to.contents()[2], ("", "Signature (3)", "Bo B."));
    }

    #[test]
    fn folders_come_in_whole_beside_ours() {
        let mut from = store();
        let work = from.put_folder("Work");
        from.put("a", "1", Some(work));
        from.put("b", "2", Some(work));
        let mut to = store();
        let ours = to.put_folder("work");
        to.put("a", "1", Some(ours));
        to.put("c", "3", Some(ours));
        // One of its snippets is already there, but the folder isn't left incomplete.
        assert_eq!(
            to.add_copies(from.exported(Selection::Folder(work))),
            imported(2, 1, 0)
        );
        let expected = [
            ("work", "a", "1"),
            ("work", "c", "3"),
            ("Work (2)", "a (2)", "1"),
            ("Work (2)", "b", "2"),
        ];
        assert_eq!(to.contents(), expected);
        // The same file again adds nothing.
        assert_eq!(
            to.add_copies(from.exported(Selection::Folder(work))),
            imported(0, 0, 2)
        );
        // A newer version of the folder is another copy.
        from.put("d", "4", Some(work));
        assert_eq!(
            to.add_copies(from.exported(Selection::Folder(work))),
            imported(3, 1, 0)
        );
        assert_eq!(to.contents()[..4], expected);
        assert_eq!(to.contents()[6], ("Work (3)", "d", "4"));
    }

    #[test]
    fn empty_folders_are_added_once() {
        let mut from = store();
        let empty = from.put_folder("Empty");
        let mut to = store();
        let file = || from.exported(Selection::Folder(empty));
        assert_eq!(to.add_copies(file()), imported(0, 1, 0));
        assert_eq!(to.add_copies(file()), imported(0, 0, 0));
        assert_eq!(to.folders.len(), 1);
    }

    #[test]
    fn unknown_folders_mean_the_top_level() {
        let mut to = store();
        let mut from = store();
        from.put("a", "1", Some(Id::random()));
        to.add_copies(from.exported(Selection::All));
        assert_eq!(to.contents(), [("", "a", "1")]);
    }

    #[test]
    fn other_files_are_refused() {
        for bad in ["", "hi", "{}", "[]", r#"{"version":1}"#] {
            assert!(
                matches!(parse(bad.as_bytes()), Err(ImportError::Invalid)),
                "{bad}"
            );
        }
        let newer = br#"{"version":99,"snippets":"something else"}"#;
        assert!(matches!(parse(newer), Err(ImportError::Newer)));
    }
}
