//! The dialogs for exporting snippets to a file and importing them, and the messages after.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use gpui::{App, Entity, PathPromptOptions, Result, Window};
use gpui_component::WindowExt;
use gpui_component::notification::Notification;

use crate::store::share::{ImportError, Imported, Selection, read_export};
use crate::store::{LibraryFile, Store};

const EXTENSION: &str = "yadda";
/// Names can be long; file names can't.
const MAX_NAME_CHARS: usize = 80;

/// Asks where to save the selected snippets, and saves them there.
pub fn export(store: &Entity<Store>, selection: Selection, window: &mut Window, cx: &mut App) {
    let saved = store.read(cx);
    let name = match selection {
        Selection::All => Some("My snippets"),
        Selection::Folder(id) => saved.folder(id).map(|f| f.name.as_str()),
        Selection::Snippet(id) => saved.get(id).map(|s| s.name.as_str()),
    };
    let (Some(name), Some(contents)) = (name, saved.export(selection)) else {
        return;
    };
    let contents = match contents {
        Ok(contents) => contents,
        Err(e) => {
            log::error!("couldn't export: {e}");
            return;
        }
    };
    // No folder: Windows opens the last one used.
    let picked = cx.prompt_for_new_path(Path::new(""), Some(&file_name(name)));
    window
        .spawn(cx, async move |cx| {
            let Some(path) = chosen(picked.await) else {
                return;
            };
            let path = with_extension(path);
            let written = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    async move { fs::write(path, contents) }
                })
                .await;
            let note = match written {
                Ok(()) => {
                    let file = path.file_name().unwrap_or_default().to_string_lossy();
                    Notification::success(format!("Exported to \u{201c}{file}\u{201d}."))
                }
                Err(e) => {
                    log::error!("couldn't export to {}: {e}", path.display());
                    Notification::error(format!("The file couldn't be saved: {e}"))
                }
            };
            let _ = cx.update(|window, cx| window.push_notification(note, cx));
        })
        .detach();
}

/// Asks for an exported file, and adds what's in it.
pub fn import(store: &Entity<Store>, window: &mut Window, cx: &mut App) {
    let store = store.clone();
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Import".into()),
    });
    window
        .spawn(cx, async move |cx| {
            let Some(path) = chosen(picked.await).and_then(|paths| paths.into_iter().next()) else {
                return;
            };
            let file = cx
                .background_executor()
                .spawn(async move { read_export(&path) })
                .await;
            let _ = cx.update(|window, cx| {
                let note = import_note(file, &store, cx);
                window.push_notification(note, cx);
            });
        })
        .detach();
}

/// Adds what's in `file` if it could be read, and says how it went.
pub fn import_note(
    file: Result<LibraryFile, ImportError>,
    store: &Entity<Store>,
    cx: &mut App,
) -> Notification {
    match file {
        Ok(file) => {
            let imported = store.update(cx, |store, cx| store.import(file, cx));
            let text = summary(&imported);
            if imported.snippets + imported.folders > 0 {
                Notification::success(text)
            } else {
                Notification::info(text)
            }
        }
        Err(e) => {
            log::warn!("couldn't import: {e}");
            Notification::error(e.to_string())
        }
    }
}

/// What was picked in a file dialog; `None` if it was cancelled or didn't open.
pub fn chosen<T, E: std::fmt::Display>(answer: Result<Result<Option<T>>, E>) -> Option<T> {
    match answer {
        Ok(Ok(picked)) => picked,
        Ok(Err(e)) => {
            log::error!("the file dialog failed: {e}");
            None
        }
        Err(e) => {
            log::error!("the file dialog went away: {e}");
            None
        }
    }
}

/// A file name for something called `name`.
fn file_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .take(MAX_NAME_CHARS)
        .collect();
    let name = match name.trim().trim_end_matches(['.', ' ']) {
        "" => "Untitled",
        name => name,
    };
    format!("{name}.{EXTENSION}")
}

/// Adds the extension if it was left out, unless that's another file: the dialog didn't ask
/// about replacing that one.
fn with_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some() {
        return path;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(OsStr::new("."));
    name.push(EXTENSION);
    let full = path.with_file_name(name);
    if full.exists() { path } else { full }
}

fn summary(imported: &Imported) -> String {
    let count = |n: usize, one: &str| match n {
        1 => format!("1 {one}"),
        n => format!("{n} {one}s"),
    };
    match *imported {
        Imported {
            snippets: 0,
            folders: 0,
            skipped,
        } => match skipped {
            0 => "There are no snippets in this file.".to_owned(),
            1 => "You already have this snippet.".to_owned(),
            n => format!("You already have these {n} snippets."),
        },
        Imported {
            snippets: 0,
            folders,
            ..
        } => format!("Added {}.", count(folders, "folder")),
        Imported {
            snippets, skipped, ..
        } => {
            let added = format!("Added {}.", count(snippets, "snippet"));
            match skipped {
                0 => added,
                n => format!("{added} You already had {n} more."),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_valid() {
        assert_eq!(file_name("Signature"), "Signature.yadda");
        assert_eq!(file_name("Re: a/b?"), "Re- a-b-.yadda");
        assert_eq!(file_name("Hi..."), "Hi.yadda");
        assert_eq!(file_name(" \n"), "Untitled.yadda");
        assert_eq!(file_name(&"å".repeat(300)).chars().count(), 86);
    }

    #[test]
    fn the_extension_is_added_when_left_out() {
        let dir = std::env::temp_dir().join(format!("yadda-share-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(with_extension(dir.join("a")), dir.join("a.yadda"));
        assert_eq!(with_extension(dir.join("a.txt")), dir.join("a.txt"));
        // Never over a file the dialog didn't ask about.
        fs::write(dir.join("a.yadda"), "").unwrap();
        assert_eq!(with_extension(dir.join("a")), dir.join("a"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn summaries() {
        let text = |snippets, folders, skipped| {
            summary(&Imported {
                snippets,
                folders,
                skipped,
            })
        };
        assert_eq!(text(1, 1, 0), "Added 1 snippet.");
        assert_eq!(text(4, 0, 1), "Added 4 snippets. You already had 1 more.");
        assert_eq!(text(0, 2, 3), "Added 2 folders.");
        assert_eq!(text(0, 0, 1), "You already have this snippet.");
        assert_eq!(text(0, 0, 0), "There are no snippets in this file.");
    }
}
