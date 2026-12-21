use std::env;
use std::path::PathBuf;

/// Beside the exe if a file named `portable` is there, else `%APPDATA%\snippets-rust`.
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
        .map(|appdata| PathBuf::from(appdata).join("snippets-rust"))
        .or(exe_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}
