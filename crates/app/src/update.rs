//! Updates: finding a newer version, and installing it when the user says so.
//!
//! Each release has a `latest.json` with its version and its installer's address and hash, signed
//! with a key that only we have (see `installer/manifest.ps1`). Checking only downloads that file:
//! nothing is sent. The installer is only run if it matches, after Yadda has quit, and starts Yadda
//! again. A portable Yadda, or one that's run from elsewhere, opens the download page instead.
//!
//! **Older versions keep reading `latest.json`**, so its address and format can't change.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;
use std::{env, fs, io};

use gpui::{AppContext, Context, Entity, Task};
use serde::Deserialize;
use yadda_core::DateTime;
use yadda_win::ShellEvent;

use crate::state::{self, AppState};
use crate::store::Store;

const MANIFEST_URL: &str =
    "https://github.com/jorqensen/yadda/releases/latest/download/latest.json";
const DOWNLOAD_PAGE: &str = "https://yadda.jorqensen.cloud/download";
/// X and Y in hex. Empty until there's a key: nothing is accepted then.
const PUBLIC_KEY: &str = include_str!("../../../installer/update-key.pub");

/// Starting with Windows is busy enough.
const START_DELAY: Duration = Duration::from_secs(60);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const MAX_MANIFEST_SIZE: usize = 64 * 1024;
const MAX_INSTALLER_SIZE: usize = 256 * 1024 * 1024;

/// The installer to run once Yadda has quit.
static INSTALLER: OnceLock<PathBuf> = OnceLock::new();

/// `latest.json`.
#[derive(Deserialize)]
struct Manifest {
    /// A [`Release`] as text: exactly what was signed.
    release: String,
    signature: String,
}

/// A released version.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Release {
    pub version: String,
    /// The installer's address.
    url: String,
    sha256: String,
}

fn from_hex<const N: usize>(hex: &str) -> Option<[u8; N]> {
    let hex = hex.trim().as_bytes();
    if hex.len() != N * 2 {
        return None;
    }
    let mut bytes = [0; N];
    for (byte, digits) in bytes.iter_mut().zip(hex.chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()?;
    }
    Some(bytes)
}

/// Reads `latest.json` if it's signed with our key.
fn parse(manifest: &[u8], key: &str) -> io::Result<Release> {
    let manifest: Manifest = serde_json::from_slice(manifest)?;
    let key = from_hex(key).ok_or_else(|| io::Error::other("there's no key for updates"))?;
    let signature =
        from_hex(&manifest.signature).ok_or_else(|| io::Error::other("the signature isn't one"))?;
    yadda_win::verify(&key, manifest.release.as_bytes(), &signature)
        .map_err(|e| io::Error::other(format!("the signature is wrong: {e}")))?;
    Ok(serde_json::from_str(&manifest.release)?)
}

/// A version's numbers, which compare in order.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|n| n.parse().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

fn is_newer(version: &str, than: &str) -> bool {
    numbers(version).is_some_and(|v| numbers(than).is_some_and(|than| v > than))
}

/// Downloads the installer into `dir`, if it's the one that was signed.
fn fetch(release: &Release, dir: &Path) -> io::Result<PathBuf> {
    let installer = yadda_win::download(&release.url, MAX_INSTALLER_SIZE)?;
    if from_hex(&release.sha256) != Some(yadda_win::sha256(&installer)?) {
        return Err(io::Error::other("the installer isn't the one we released"));
    }
    fs::create_dir_all(dir)?;
    let path = dir.join("yadda-setup.exe");
    fs::write(&path, installer)?;
    Ok(path)
}

fn download_dir() -> PathBuf {
    env::temp_dir().join("yadda-update")
}

/// Whether we're the Yadda that the installer replaces. The folder is from `installer/yadda.iss`.
fn is_installed() -> bool {
    let exe = env::current_exe().ok();
    let (Some(dir), Some(local)) = (
        exe.as_deref().and_then(Path::parent),
        env::var_os("LOCALAPPDATA"),
    ) else {
        return false;
    };
    dir.as_os_str()
        .eq_ignore_ascii_case(Path::new(&local).join(r"Programs\Yadda"))
}

/// Runs `installer` when Yadda has quit.
pub fn install_on_exit(installer: PathBuf) {
    let _ = INSTALLER.set(installer);
}

/// The last thing Yadda does, once another can start: the installer waits for nothing.
pub fn run_installer() {
    let Some(installer) = INSTALLER.get() else {
        return;
    };
    log::info!("installing an update");
    let started = Command::new(installer)
        .args(["/SILENT", "/NORESTART", "/UPDATE"])
        .spawn();
    if let Err(e) = started {
        log::error!("couldn't start the installer: {e}");
        if let Err(e) = env::current_exe().and_then(|exe| Command::new(exe).spawn()) {
            log::error!("couldn't start Yadda again: {e}");
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    Checking,
    Downloading,
}

/// Checks for updates. Lives on the UI thread.
pub struct Updates {
    store: Entity<Store>,
    /// A version newer than this one.
    available: Option<Release>,
    busy: Option<Busy>,
    /// When a check last succeeded, since the start.
    checked: Option<DateTime>,
    /// Why the last try failed, for the user.
    error: Option<&'static str>,
    installed: bool,
    _timer: Task<()>,
}

impl Updates {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(START_DELAY).await;
            // Left from the last update.
            cx.background_spawn(async { fs::remove_dir_all(download_dir()) })
                .await
                .ok();
            loop {
                let checking = this.update(cx, |this, cx| {
                    if this.store.read(cx).settings().check_for_updates {
                        this.check(cx);
                    }
                });
                if checking.is_err() {
                    return;
                }
                cx.background_executor().timer(CHECK_EVERY).await;
            }
        });
        Self {
            store,
            available: None,
            busy: None,
            checked: None,
            error: None,
            installed: is_installed(),
            _timer: timer,
        }
    }

    pub fn available(&self) -> Option<&Release> {
        self.available.as_ref()
    }

    pub fn busy(&self) -> Option<Busy> {
        self.busy
    }

    pub fn checked(&self) -> Option<DateTime> {
        self.checked
    }

    pub fn error(&self) -> Option<&'static str> {
        self.error
    }

    /// Whether we can install updates ourselves.
    pub fn is_installed(&self) -> bool {
        self.installed
    }

    /// Looks for a newer version.
    pub fn check(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(Busy::Checking);
        self.error = None;
        cx.notify();
        let work = cx.background_spawn(async {
            let manifest = yadda_win::download(MANIFEST_URL, MAX_MANIFEST_SIZE)?;
            parse(&manifest, PUBLIC_KEY)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(release) => {
                        this.checked = yadda_win::local_now();
                        let is_newer = is_newer(&release.version, env!("CARGO_PKG_VERSION"));
                        this.set_available(is_newer.then_some(release), cx);
                    }
                    Err(e) => {
                        log::warn!("couldn't check for updates: {e}");
                        this.error = Some("Couldn't check for updates. Try again later.");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Offers `release` in the tray, with a notification the first time.
    fn set_available(&mut self, release: Option<Release>, cx: &mut Context<Self>) {
        let version = release.as_ref().map(|r| r.version.clone());
        self.available = release;
        let shell = cx.global::<AppState>().shell.clone();
        shell.set_update(version.as_deref());
        let Some(version) = version else {
            return;
        };
        let notified = &self.store.read(cx).settings().notified_update;
        if notified.as_ref() != Some(&version) {
            shell.notify(
                "Update available",
                &format!("Yadda {version} is ready to install."),
                ShellEvent::Update,
            );
            self.store.update(cx, |store, cx| {
                store.update_settings(|s| s.notified_update = Some(version), cx)
            });
        }
    }

    /// Downloads the available version, quits and installs it. Opens the download page if we
    /// aren't installed.
    pub fn install(&mut self, cx: &mut Context<Self>) {
        let Some(release) = self.available.clone() else {
            return;
        };
        if !self.installed {
            cx.open_url(DOWNLOAD_PAGE);
            return;
        }
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(Busy::Downloading);
        self.error = None;
        cx.notify();
        let work = cx.background_spawn(async move { fetch(&release, &download_dir()) });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let installer = this.update(cx, |this, cx| {
                this.busy = None;
                cx.notify();
                result
                    .inspect_err(|e| {
                        log::error!("couldn't download the update: {e}");
                        this.error = Some("Couldn't download the update. Try again later.");
                    })
                    .ok()
            });
            if let Ok(Some(installer)) = installer {
                cx.update(|cx| state::quit(Some(installer), cx));
            }
        })
        .detach();
    }

    /// The snippets couldn't be copied, so the update wasn't installed.
    pub fn copy_failed(&mut self, cx: &mut Context<Self>) {
        self.error = Some("Couldn't back up your snippets, so the update wasn't installed.");
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    /// Made by `installer/manifest.ps1` with a key that was thrown away.
    const MANIFEST: &str = include_str!("../fixtures/update/latest.json");
    const KEY: &str = include_str!("../fixtures/update/key.pub");
    const SETUP: &[u8] = include_bytes!("../fixtures/update/setup.txt");

    #[test]
    fn reads_what_is_signed() {
        let release = parse(MANIFEST.as_bytes(), KEY).unwrap();
        assert_eq!(release.version, "0.2.0");
        assert_eq!(release.url, "https://example.com/Yadda-Setup.exe");
        assert_eq!(
            from_hex(&release.sha256),
            Some(yadda_win::sha256(SETUP).unwrap())
        );
    }

    #[test]
    fn refuses_what_is_not_signed() {
        let changed = MANIFEST.replace("0.2.0", "0.3.0");
        assert_ne!(changed, MANIFEST);
        assert!(parse(changed.as_bytes(), KEY).is_err());
        // Another key, or none yet.
        let other = KEY.replacen(|c| c != '0', "0", 1);
        assert!(parse(MANIFEST.as_bytes(), &other).is_err());
        assert!(parse(MANIFEST.as_bytes(), "").is_err());
        assert!(parse(b"<html>", KEY).is_err());
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.10.0", "0.9.1"));
        assert!(is_newer("1.0.0", "0.9.1"));
        assert!(!is_newer("0.9.1", "0.9.1"));
        assert!(!is_newer("0.9.0", "0.9.1"));
        assert!(!is_newer("1.0", "0.9.1"));
        assert!(!is_newer("1.0.0-beta", "0.9.1"));
        assert!(numbers(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn only_takes_the_signed_installer() {
        let dir = env::temp_dir().join(format!("yadda-update-test-{}", std::process::id()));
        let release = |setup: &'static [u8]| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/setup", listener.local_addr().unwrap());
            thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0; 4096]).unwrap();
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    setup.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(setup).unwrap();
            });
            Release {
                url,
                ..parse(MANIFEST.as_bytes(), KEY).unwrap()
            }
        };
        assert!(fetch(&release(b"something else"), &dir).is_err());
        assert!(!dir.exists());
        let path = fetch(&release(SETUP), &dir).unwrap();
        assert_eq!(fs::read(path).unwrap(), SETUP);
        fs::remove_dir_all(dir).unwrap();
    }
}
