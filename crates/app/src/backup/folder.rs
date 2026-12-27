//! Backups in a folder: on this PC, another drive, the network, or one that a cloud app
//! uploads.

use std::path::{Path, PathBuf};
use std::{fs, io};

use super::Driver;

const NAME: &str = "yadda-backups";

/// Where the backups go when the user picks `picked`: in a folder of their own inside it, or
/// in `picked` if it's that folder, e.g. to restore on another PC.
pub fn inside(picked: &Path) -> PathBuf {
    match picked.file_name() {
        Some(name) if name.eq_ignore_ascii_case(NAME) => picked.to_owned(),
        _ => picked.join(NAME),
    }
}

/// The folder with the backups. Created if only it is missing.
pub struct Folder(pub PathBuf);

impl Folder {
    /// Whether the folder exists. An error if what it's in doesn't either, which is never
    /// created: the drive may just not be connected.
    fn exists(&self) -> io::Result<bool> {
        if self.0.is_dir() {
            return Ok(true);
        }
        if self.0.parent().is_some_and(Path::is_dir) {
            return Ok(false);
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "The folder can't be found. If it's on another drive, connect that.",
        ))
    }
}

impl Driver for Folder {
    fn list(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        if !self.exists()? {
            return Ok(names);
        }
        for entry in fs::read_dir(&self.0)? {
            // Names that aren't valid text aren't ours.
            names.extend(entry?.file_name().into_string());
        }
        Ok(names)
    }

    fn read(&self, name: &str) -> io::Result<Vec<u8>> {
        fs::read(self.0.join(name))
    }

    fn write(&self, name: &str, contents: &[u8]) -> io::Result<()> {
        if !self.exists()? {
            fs::create_dir(&self.0)?;
        }
        let tmp = self.0.join(format!("{name}.tmp"));
        let written = fs::write(&tmp, contents).and_then(|()| fs::rename(&tmp, self.0.join(name)));
        if written.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        written
    }

    fn delete(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.0.join(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_files() {
        let dir = std::env::temp_dir().join(format!("yadda-folder-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let folder = Folder(inside(&dir));
        assert!(folder.list().unwrap().is_empty());
        assert!(!folder.0.exists());
        folder.write("a.yadda", b"1").unwrap();
        assert_eq!(folder.list().unwrap(), ["a.yadda"]);
        assert_eq!(folder.read("a.yadda").unwrap(), b"1");
        folder.delete("a.yadda").unwrap();
        assert!(folder.list().unwrap().is_empty());

        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);

        // What it's in isn't created again when that's gone.
        fs::remove_dir_all(&dir).unwrap();
        assert!(folder.list().is_err() && folder.write("a.yadda", b"1").is_err());
        assert!(!dir.exists());
    }

    #[test]
    fn backups_get_their_own_folder_once() {
        let own = Path::new("D:/Docs/yadda-backups");
        assert_eq!(inside(Path::new("D:/Docs")), own);
        assert_eq!(inside(own), own);
        assert_eq!(inside(Path::new("E:/")), Path::new("E:/yadda-backups"));
    }
}
