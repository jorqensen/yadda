//! Backups of the library, in the places the user has added.
//!
//! A backup is a file like an exported library, named after the PC and the time. PCs share a
//! place without touching each other's files. Backing up is one way: nothing is read back
//! until the user restores a backup.
//!
//! A place is backed up shortly after a change, and shortly after the start for what was
//! missed. All of this is shared; a place only needs a [`Driver`].

mod folder;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{env, io};

use gpui::{AppContext, Context, Entity, Subscription, Task};
use serde::{Deserialize, Serialize};
use yadda_core::{Date, DateTime};

use crate::store::share::{self, ImportError};
use crate::store::{LibraryFile, Store};
use folder::Folder;

/// From the first change after a backup to the next one, which has those in between too.
const CHANGE_DELAY: Duration = Duration::from_secs(60);
/// Starting with Windows is busy enough.
const START_DELAY: Duration = Duration::from_secs(30);
const RETRY_DELAY: Duration = Duration::from_secs(15 * 60);
/// How many days with backups are kept, for each PC.
pub const DAYS_KEPT: usize = 14;

/// What a kind of place has to be able to do. Called off the UI thread, and may be slow.
/// Errors are shown to the user.
trait Driver: Send {
    /// The names of the files there. Others than ours are fine.
    fn list(&self) -> io::Result<Vec<String>>;
    fn read(&self, name: &str) -> io::Result<Vec<u8>>;
    /// Writes a new file, or nothing at all if it fails.
    fn write(&self, name: &str, contents: &[u8]) -> io::Result<()>;
    fn delete(&self, name: &str) -> io::Result<()>;
}

/// Where to back up to, as saved in the settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Place {
    /// `path` is where the files are.
    Folder { path: PathBuf },
}

impl Place {
    /// A place in the folder the user picked.
    pub fn in_folder(picked: &Path) -> Self {
        Self::Folder {
            path: folder::inside(picked),
        }
    }

    fn driver(&self) -> Box<dyn Driver> {
        match self {
            Self::Folder { path } => Box::new(Folder(path.clone())),
        }
    }
}

/// One backup in a place. Ordered by time.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Backup {
    pub at: DateTime,
    pub pc: String,
}

impl Backup {
    fn file_name(&self) -> String {
        format!("yadda-{}-{}.yadda", self.pc, stamp(self.at))
    }

    /// `None` if it's not the name of a backup.
    pub fn parse(file_name: &str) -> Option<Self> {
        let name = file_name.strip_prefix("yadda-")?.strip_suffix(".yadda")?;
        // The time has a fixed length, and the PC's name may have dashes.
        let split = name.len().checked_sub("2026-12-31_23-59-59".len())?;
        let (pc, at) = (name.get(..split)?, name.get(split..)?);
        let (date, time) = at.split_once('_')?;
        let mut parts = time.split('-').map(str::parse::<u8>);
        let mut part = || parts.next()?.ok();
        let at = DateTime::new(Date::parse_iso(date)?, part()?, part()?, part()?)?;
        let backup = Self {
            at,
            pc: pc.strip_suffix('-')?.to_owned(),
        };
        // Only exactly what we'd write, as old ones are deleted.
        (backup.file_name() == file_name).then_some(backup)
    }
}

/// A time as text that's allowed in file names and sorts by time.
pub fn stamp(at: DateTime) -> String {
    let date = at.date();
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        date.year(),
        date.month(),
        date.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

/// The library, ready to be written.
struct Snapshot {
    contents: String,
    snippets: usize,
}

/// The last backup written since the start.
#[derive(Debug, Clone, PartialEq)]
struct Written {
    backup: Backup,
    snippets: usize,
}

#[derive(Debug, PartialEq)]
struct Outcome {
    /// The backup with what's in the library now.
    last: Backup,
    /// `None` if that was already there.
    written: Option<Written>,
    /// Whether there were any backups before, from any PC.
    had_backups: bool,
}

/// The backups in a place, the oldest first.
fn list(driver: &dyn Driver) -> io::Result<Vec<Backup>> {
    let mut backups: Vec<Backup> = driver
        .list()?
        .iter()
        .filter_map(|name| Backup::parse(name))
        .collect();
    backups.sort();
    Ok(backups)
}

fn back_up(
    driver: &dyn Driver,
    pc: &str,
    now: DateTime,
    snapshot: &Snapshot,
    previous: Option<&Written>,
) -> io::Result<Outcome> {
    let all = list(driver)?;
    let had_backups = !all.is_empty();
    let mut ours: Vec<Backup> = all.into_iter().filter(|b| b.pc == pc).collect();
    if let Some(latest) = ours.last()
        && driver
            .read(&latest.file_name())
            .is_ok_and(|contents| contents == snapshot.contents.as_bytes())
    {
        return Ok(Outcome {
            last: latest.clone(),
            written: None,
            had_backups,
        });
    }

    let backup = Backup {
        at: now,
        pc: pc.to_owned(),
    };
    driver.write(&backup.file_name(), snapshot.contents.as_bytes())?;
    let mut old = Vec::new();
    // One a day is enough, but only of those written since the start: after reinstalling
    // Windows, the one from this morning is the one to restore. And not if snippets were
    // deleted since, which may be a mistake.
    if let Some(previous) = previous
        && previous.backup.at.date() == now.date()
        && previous.backup.at != now
        && previous.snippets <= snapshot.snippets
    {
        ours.retain(|b| *b != previous.backup);
        old.push(previous.backup.clone());
    }
    ours.push(backup.clone());
    old.extend(expired(&ours));
    for backup in old {
        if let Err(e) = driver.delete(&backup.file_name()) {
            log::warn!("couldn't delete an old backup: {e}");
        }
    }
    Ok(Outcome {
        last: backup.clone(),
        written: Some(Written {
            backup,
            snippets: snapshot.snippets,
        }),
        had_backups,
    })
}

/// Those not from the last [`DAYS_KEPT`] days that have any.
fn expired(backups: &[Backup]) -> Vec<Backup> {
    let mut days: Vec<Date> = backups.iter().map(|b| b.at.date()).collect();
    days.sort();
    days.dedup();
    let Some(first_kept) = days.iter().rev().nth(DAYS_KEPT - 1) else {
        return Vec::new();
    };
    let old = backups.iter().filter(|b| b.at.date() < *first_kept);
    old.cloned().collect()
}

/// How backing up to a place is going.
#[derive(Debug, Clone, Default)]
pub struct Status {
    /// This PC's last backup there.
    pub last: Option<Backup>,
    /// Why the last try failed.
    pub error: Option<String>,
    pub busy: bool,
    written: Option<Written>,
}

/// What backing up did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Done {
    Saved {
        /// Whether the place had backups before.
        had_backups: bool,
    },
    /// The last backup there is the same.
    Unchanged,
    /// There are no snippets. An empty library is never backed up: it's either new, or
    /// everything was deleted.
    Empty,
    /// It's already being done.
    Busy,
}

/// Keeps the places in the settings backed up. Lives on the UI thread.
pub struct Backups {
    store: Entity<Store>,
    pc: String,
    statuses: Vec<(Place, Status)>,
    /// The library's revision when it was last looked at.
    revision: u64,
    /// The next automatic backup.
    next: Option<(Instant, Task<()>)>,
    _store_changes: Subscription,
}

impl Backups {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let changes = cx.observe(&store, |this, store, cx| {
            let revision = store.read(cx).revision();
            if revision != this.revision {
                this.revision = revision;
                this.schedule(CHANGE_DELAY, cx);
            }
        });
        let mut this = Self {
            pc: pc_name(),
            statuses: Vec::new(),
            revision: store.read(cx).revision(),
            next: None,
            store,
            _store_changes: changes,
        };
        this.schedule(START_DELAY, cx);
        this
    }

    pub fn places(&self, cx: &Context<impl Sized>) -> Vec<Place> {
        self.store.read(cx).settings().backup_places.clone()
    }

    pub fn status(&self, place: &Place) -> Status {
        let status = self.statuses.iter().find(|(p, _)| p == place);
        status.map(|(_, s)| s.clone()).unwrap_or_default()
    }

    fn status_mut(&mut self, place: &Place) -> &mut Status {
        let i = match self.statuses.iter().position(|(p, _)| p == place) {
            Some(i) => i,
            None => {
                self.statuses.push((place.clone(), Status::default()));
                self.statuses.len() - 1
            }
        };
        &mut self.statuses[i].1
    }

    /// Adds a place, which isn't backed up yet. Returns whether it's a new one.
    pub fn add(&mut self, place: Place, cx: &mut Context<Self>) -> bool {
        if self.places(cx).contains(&place) {
            return false;
        }
        self.store.update(cx, |store, cx| {
            store.update_settings(|s| s.backup_places.push(place), cx)
        });
        true
    }

    /// Stops backing up to a place. The backups there are kept.
    pub fn remove(&mut self, place: &Place, cx: &mut Context<Self>) {
        self.statuses.retain(|(p, _)| p != place);
        self.store.update(cx, |store, cx| {
            store.update_settings(|s| s.backup_places.retain(|p| p != place), cx)
        });
        cx.notify();
    }

    /// Backs up everywhere after `delay`, unless that already happens sooner.
    fn schedule(&mut self, delay: Duration, cx: &mut Context<Self>) {
        let due = Instant::now() + delay;
        if self.places(cx).is_empty() || self.next.as_ref().is_some_and(|(at, _)| *at <= due) {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                this.next = None;
                for place in this.places(cx) {
                    this.back_up(place, cx).detach();
                }
            });
        });
        self.next = Some((due, task));
    }

    /// Backs up to `place` now. If that fails it's tried again later.
    pub fn back_up(&mut self, place: Place, cx: &mut Context<Self>) -> Task<Result<Done, String>> {
        if self.status(&place).busy {
            self.schedule(CHANGE_DELAY, cx);
            return Task::ready(Ok(Done::Busy));
        }
        let store = self.store.read(cx);
        let snippets = store.snippets().len();
        if snippets == 0 {
            return Task::ready(Ok(Done::Empty));
        }
        let contents = match store.to_json() {
            Ok(contents) => contents,
            Err(e) => return Task::ready(Err(e.to_string())),
        };
        let status = self.status_mut(&place);
        status.busy = true;
        let previous = status.written.clone();
        cx.notify();

        let (driver, pc) = (place.driver(), self.pc.clone());
        let work = cx.background_spawn(async move {
            let now = yadda_win::local_now()
                .ok_or_else(|| io::Error::other("Windows didn't say what time it is."))?;
            let snapshot = Snapshot { contents, snippets };
            back_up(&*driver, &pc, now, &snapshot, previous.as_ref())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let done = match &result {
                Ok(outcome) if outcome.written.is_none() => Ok(Done::Unchanged),
                Ok(outcome) => Ok(Done::Saved {
                    had_backups: outcome.had_backups,
                }),
                Err(e) => {
                    log::warn!("couldn't back up: {e}");
                    Err(e.to_string())
                }
            };
            let _ = this.update(cx, |this, cx| {
                // It may have been removed meanwhile.
                if !this.places(cx).contains(&place) {
                    return;
                }
                let status = this.status_mut(&place);
                status.busy = false;
                match result {
                    Ok(outcome) => {
                        status.error = None;
                        status.last = Some(outcome.last);
                        status.written = outcome.written.or(status.written.take());
                    }
                    Err(e) => {
                        status.error = Some(e.to_string());
                        this.schedule(RETRY_DELAY, cx);
                    }
                }
                cx.notify();
            });
            done
        })
    }

    /// Looks up the last backup in each place, to show it.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        for place in self.places(cx) {
            let backups = self.list(&place, cx);
            cx.spawn(async move |this, cx| {
                let backups = backups.await;
                let _ = this.update(cx, |this, cx| {
                    if !this.places(cx).contains(&place) {
                        return;
                    }
                    let pc = this.pc.clone();
                    let status = this.status_mut(&place);
                    // A backup that's being made says how it went itself.
                    if status.busy {
                        return;
                    }
                    match backups {
                        Ok(backups) => {
                            status.last = backups.into_iter().rev().find(|b| b.pc == pc);
                            // It's back, so there's no need to wait for the next try.
                            if status.error.is_some() {
                                this.back_up(place, cx).detach();
                            }
                        }
                        Err(e) => status.error = Some(e),
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// Every PC's backups in `place`, the oldest first.
    pub fn list(&self, place: &Place, cx: &Context<Self>) -> Task<Result<Vec<Backup>, String>> {
        let driver = place.driver();
        cx.background_spawn(async move { list(&*driver).map_err(|e| e.to_string()) })
    }

    pub fn read(
        &self,
        place: &Place,
        backup: &Backup,
        cx: &Context<Self>,
    ) -> Task<Result<LibraryFile, ImportError>> {
        let (driver, name) = (place.driver(), backup.file_name());
        cx.background_spawn(async move {
            share::parse(&driver.read(&name).map_err(ImportError::Unreadable)?)
        })
    }
}

/// This PC's name, as used in file names.
fn pc_name() -> String {
    let name = env::var("COMPUTERNAME").unwrap_or_default();
    let name: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    if name.is_empty() {
        "PC".to_owned()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use super::*;

    /// A place in memory.
    #[derive(Default)]
    struct Memory(RefCell<BTreeMap<String, Vec<u8>>>);

    impl Driver for Memory {
        fn list(&self) -> io::Result<Vec<String>> {
            Ok(self.0.borrow().keys().cloned().collect())
        }

        fn read(&self, name: &str) -> io::Result<Vec<u8>> {
            let file = self.0.borrow().get(name).cloned();
            file.ok_or_else(|| io::ErrorKind::NotFound.into())
        }

        fn write(&self, name: &str, contents: &[u8]) -> io::Result<()> {
            self.0.borrow_mut().insert(name.into(), contents.into());
            Ok(())
        }

        fn delete(&self, name: &str) -> io::Result<()> {
            self.0.borrow_mut().remove(name);
            Ok(())
        }
    }

    impl Memory {
        fn names(&self) -> Vec<String> {
            self.list().unwrap()
        }

        fn back_up(
            &self,
            now: DateTime,
            contents: &str,
            snippets: usize,
            previous: Option<&Written>,
        ) -> Outcome {
            let snapshot = Snapshot {
                contents: contents.into(),
                snippets,
            };
            super::back_up(self, "ME", now, &snapshot, previous).unwrap()
        }
    }

    fn at(month: u8, day: u8, hour: u8) -> DateTime {
        DateTime::new(Date::new(2026, month, day).unwrap(), hour, 0, 0).unwrap()
    }

    #[test]
    fn file_names_round_trip() {
        let backup = Backup {
            at: at(3, 7, 9),
            pc: "ANNAS-PC-å".into(),
        };
        let name = backup.file_name();
        assert_eq!(name, "yadda-ANNAS-PC-å-2026-03-07_09-00-00.yadda");
        assert_eq!(Backup::parse(&name), Some(backup));
        for other in [
            "",
            "Signature.yadda",
            "yadda-.yadda",
            "yadda-2026-03-07_09-00-00.yadda",
            "yadda-ME-2026-13-07_09-00-00.yadda",
            "yadda-ME-2026-03-07_9-00-000.yadda",
            "yadda-ME-2026-03-07_09-00-00 (1).yadda",
            "yadda-ME-2026-03-07_09-00-00.yadda.tmp",
            "yadda-ååååååååååå.yadda",
        ] {
            assert_eq!(Backup::parse(other), None, "{other}");
        }
    }

    #[test]
    fn only_changes_are_written() {
        let place = Memory::default();
        let first = place.back_up(at(1, 1, 8), "a", 1, None);
        assert!(!first.had_backups && first.written.is_some());
        let again = place.back_up(at(1, 2, 8), "a", 1, None);
        assert_eq!(again.last, first.last);
        assert!(again.had_backups && again.written.is_none());
        assert_eq!(place.names().len(), 1);
    }

    #[test]
    fn one_a_day_unless_snippets_were_deleted() {
        let place = Memory::default();
        let first = place.back_up(at(1, 1, 8), "abc", 3, None);
        let second = place.back_up(at(1, 1, 9), "abcd", 4, first.written.as_ref());
        assert_eq!(place.names(), ["yadda-ME-2026-01-01_09-00-00.yadda"]);
        let third = place.back_up(at(1, 1, 10), "a", 1, second.written.as_ref());
        assert_eq!(place.names().len(), 2);
        // Another day.
        place.back_up(at(1, 2, 8), "ab", 2, third.written.as_ref());
        assert_eq!(place.names().len(), 3);
        // After a restart, nothing from before it is replaced.
        place.back_up(at(1, 2, 9), "abc", 3, None);
        assert_eq!(place.names().len(), 4);
    }

    #[test]
    fn old_days_go_but_only_ours() {
        let place = Memory::default();
        let others = [
            "yadda-OTHER-2020-01-01_08-00-00.yadda",
            "My snippets.yadda",
            "yadda-ME-2020-01-01_08-00-00 - Copy.yadda",
        ];
        for name in others {
            place.write(name, b"x").unwrap();
        }
        for day in 1..=20 {
            place.back_up(at(1, day, 8), &format!("{day}"), 1, None);
            place.back_up(at(1, day, 9), &format!("{day} again"), 1, None);
        }
        let names = place.names();
        assert!(others.iter().all(|o| names.iter().any(|n| n == o)));
        assert_eq!(names.len(), others.len() + 2 * DAYS_KEPT);
        assert!(!names.contains(&"yadda-ME-2026-01-06_09-00-00.yadda".to_owned()));
        assert!(names.contains(&"yadda-ME-2026-01-07_08-00-00.yadda".to_owned()));
    }

    #[test]
    fn places_are_saved_readably() {
        let place = Place::Folder {
            path: "D:/Backups".into(),
        };
        let json = serde_json::to_string(&place).unwrap();
        assert_eq!(json, r#"{"kind":"folder","path":"D:/Backups"}"#);
        assert_eq!(serde_json::from_str::<Place>(&json).unwrap(), place);
    }
}
