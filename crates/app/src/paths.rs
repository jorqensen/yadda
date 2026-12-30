use std::env;
use std::path::{Path, PathBuf};

use yadda_win::NAMES;

/// The `data` folder beside the exe if `portable.txt` is there, else `%APPDATA%\Yadda`, or
/// `Yadda-Dev` in a development build.
/// Falls back to the current directory if neither can be determined.
pub fn data_dir() -> PathBuf {
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from));
    if let Some(dir) = exe_dir.as_deref().and_then(portable) {
        return dir;
    }
    env::var_os("APPDATA")
        .map(|appdata| Path::new(&appdata).join(NAMES.app))
        .or(exe_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn portable(exe_dir: &Path) -> Option<PathBuf> {
    exe_dir
        .join("portable.txt")
        .is_file()
        .then(|| exe_dir.join("data"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn portable_data_has_its_own_folder() {
        let exe_dir = env::temp_dir().join(format!("yadda-portable-test-{}", std::process::id()));
        fs::create_dir_all(&exe_dir).unwrap();
        assert_eq!(portable(&exe_dir), None);
        fs::write(exe_dir.join("portable.txt"), "").unwrap();
        assert_eq!(portable(&exe_dir), Some(exe_dir.join("data")));
        fs::remove_dir_all(&exe_dir).unwrap();
    }
}
