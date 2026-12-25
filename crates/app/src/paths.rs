use std::path::{Path, PathBuf};
use std::{env, fs};

/// Beside the exe if a file named `portable` is there, else `%APPDATA%\Yadda`.
/// Falls back to the current directory if neither can be determined.
pub fn data_dir() -> PathBuf {
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from));
    if let Some(dir) = &exe_dir
        && dir.join("portable").is_file()
    {
        return dir.clone();
    }
    env::var_os("APPDATA")
        .map(|appdata| in_appdata(Path::new(&appdata)))
        .or(exe_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Moves the data over from before the app was called Yadda. If that fails, e.g. because the
/// old version is still running, the old folder stays in use until it works.
fn in_appdata(appdata: &Path) -> PathBuf {
    let dir = appdata.join("Yadda");
    let old = appdata.join("snippets-rust");
    if dir.exists() || !old.is_dir() {
        return dir;
    }
    if fs::rename(&old, &dir).is_err() {
        return old;
    }
    let _ = fs::rename(dir.join("snippets.log"), dir.join("yadda.log"));
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_data_moves_over_once() {
        let appdata = env::temp_dir().join(format!("yadda-paths-test-{}", std::process::id()));
        let (old, new) = (appdata.join("snippets-rust"), appdata.join("Yadda"));
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("snippets.json"), "mine").unwrap();
        assert_eq!(in_appdata(&appdata), new);
        assert!(!old.exists());
        // Never over data that's already there.
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("snippets.json"), "older").unwrap();
        assert_eq!(in_appdata(&appdata), new);
        let kept = fs::read_to_string(new.join("snippets.json")).unwrap();
        fs::remove_dir_all(&appdata).unwrap();
        assert_eq!(kept, "mine");
    }
}
