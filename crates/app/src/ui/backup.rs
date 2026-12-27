//! Adding places to back up to, and restoring a backup from one.

use gpui::{App, Context, Entity, PathPromptOptions, SharedString, Window, div, prelude::*, px};
use gpui_component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_component::notification::Notification;
use gpui_component::{ActiveTheme, WindowExt, h_flex, v_flex};
use yadda_core::{DateFormat, DateTime};

use super::share::{chosen, import_note};
use crate::backup::{Backup, Backups, Done, Place};
use crate::state::AppState;

/// Asks for a folder, and starts backing up to it.
pub fn add_folder(backups: &Entity<Backups>, window: &mut Window, cx: &mut App) {
    let backups = backups.clone();
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Choose".into()),
    });
    window
        .spawn(cx, async move |cx| {
            let Some(path) = chosen(picked.await).and_then(|paths| paths.into_iter().next()) else {
                return;
            };
            let place = Place::in_folder(&path);
            let _ = cx.update(|window, cx| {
                if backups.update(cx, |b, cx| b.add(place.clone(), cx)) {
                    back_up(&backups, place, true, window, cx);
                } else {
                    let note = Notification::info("You already back up to this folder.");
                    window.push_notification(note, cx);
                }
            });
        })
        .detach();
}

/// Backs up to `place`, and says how it went.
pub fn back_up(
    backups: &Entity<Backups>,
    place: Place,
    is_new: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let backing_up = backups.update(cx, |b, cx| b.back_up(place, cx));
    window
        .spawn(cx, async move |cx| {
            let note = match backing_up.await {
                Ok(Done::Saved { had_backups: true }) if is_new => Notification::success(
                    "Backed up. This folder also has older backups, which you can restore.",
                ),
                Ok(Done::Saved { .. }) => Notification::success("Your snippets are backed up."),
                Ok(Done::Unchanged) => {
                    Notification::info("Nothing has changed since the last backup.")
                }
                Ok(Done::Empty) => Notification::info("There are no snippets to back up yet."),
                Ok(Done::Busy) => return,
                Err(e) => Notification::error(format!("The backup failed. {e}")),
            };
            let _ = cx.update(|window, cx| window.push_notification(note, cx));
        })
        .detach();
}

/// Lets the user pick one of the backups in `place` to restore.
pub fn restore(backups: &Entity<Backups>, place: Place, window: &mut Window, cx: &mut App) {
    let backups = backups.clone();
    let listing = backups.update(cx, |b, cx| b.list(&place, cx));
    window
        .spawn(cx, async move |cx| {
            let found = listing.await;
            let _ = cx.update(|window, cx| {
                let note = match found {
                    Ok(found) if !found.is_empty() => {
                        restore_dialog(backups, place, found, window, cx);
                        return;
                    }
                    Ok(_) => Notification::info("There are no backups in this folder yet."),
                    Err(e) => Notification::error(e),
                };
                window.push_notification(note, cx);
            });
        })
        .detach();
}

/// The backups to choose from, the newest first.
struct Choices {
    backups: Vec<Backup>,
    labels: Vec<SharedString>,
    selected: usize,
}

impl Render for Choices {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        v_flex()
            .id("backups")
            .max_h(px(280.))
            .overflow_y_scroll()
            .gap_0p5()
            .children(self.labels.iter().enumerate().map(|(i, label)| {
                let selected = i == self.selected;
                h_flex()
                    .id(("backup", i))
                    .flex_none()
                    .px_3()
                    .py_2()
                    .gap_4()
                    .rounded(theme.radius)
                    .text_sm()
                    .cursor_pointer()
                    .when(selected, |d| d.bg(theme.accent))
                    .when(!selected, |d| d.hover(|d| d.bg(theme.accent.opacity(0.5))))
                    .child(div().flex_1().child(label.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(SharedString::from(self.backups[i].pc.clone())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = i;
                        cx.notify();
                    }))
            }))
    }
}

fn restore_dialog(
    backups: Entity<Backups>,
    place: Place,
    mut found: Vec<Backup>,
    window: &mut Window,
    cx: &mut App,
) {
    found.reverse();
    let now = yadda_win::local_now();
    let choices = cx.new(|_| Choices {
        labels: found.iter().map(|b| when(b.at, now).into()).collect(),
        backups: found,
        selected: 0,
    });
    window.open_dialog(cx, move |dialog, _, _| {
        let pick = |replace: bool| {
            let (backups, place, choices) = (backups.clone(), place.clone(), choices.clone());
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                let choices = choices.read(cx);
                let (backup, label) = (
                    choices.backups[choices.selected].clone(),
                    choices.labels[choices.selected].clone(),
                );
                window.close_dialog(cx);
                if replace {
                    confirm_replace(&backups, &place, backup, label, window, cx);
                } else {
                    load(&backups, &place, &backup, false, window, cx);
                }
            }
        };
        dialog
            .title("Restore a backup")
            .w(px(460.))
            .child(
                v_flex()
                    .gap_3()
                    .child(div().text_sm().child(
                        "Add the snippets as copies beside yours, or replace all of yours with them.",
                    ))
                    .child(choices.clone()),
            )
            .footer(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        Button::new("restore-cancel")
                            .ghost()
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("restore-replace")
                            .outline()
                            .label("Replace all…")
                            .on_click(pick(true)),
                    )
                    .child(
                        Button::new("restore-add")
                            .primary()
                            .label("Add as copies")
                            .on_click(pick(false)),
                    ),
            )
    });
}

fn confirm_replace(
    backups: &Entity<Backups>,
    place: &Place,
    backup: Backup,
    label: SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    let (backups, place) = (backups.clone(), place.clone());
    window.open_alert_dialog(cx, move |alert, _, _| {
        let (backups, place, backup) = (backups.clone(), place.clone(), backup.clone());
        alert
            .title("Replace all your snippets?")
            .description(format!(
                "Your snippets and folders become those in the backup from {label}. The ones you have now are saved first, in the backups folder where Yadda keeps your snippets."
            ))
            .ok_text("Replace all")
            .ok_variant(ButtonVariant::Danger)
            .show_cancel(true)
            .on_ok(move |_, window, cx| {
                load(&backups, &place, &backup, true, window, cx);
                true
            })
    });
}

/// Reads a backup, and adds what's in it or replaces the library with it.
fn load(
    backups: &Entity<Backups>,
    place: &Place,
    backup: &Backup,
    replace: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let store = cx.global::<AppState>().store.clone();
    let reading = backups.update(cx, |b, cx| b.read(place, backup, cx));
    window
        .spawn(cx, async move |cx| {
            let file = reading.await;
            let _ = cx.update(|window, cx| {
                let note = match file {
                    Ok(file) if replace => {
                        match store.update(cx, |store, cx| store.replace(file, cx)) {
                            Ok(()) => Notification::success("The backup is restored."),
                            Err(e) => {
                                log::error!("couldn't restore: {e}");
                                Notification::error(format!(
                                    "Nothing was replaced, as your snippets couldn't be saved first: {e}"
                                ))
                            }
                        }
                    }
                    file => import_note(file, &store, cx),
                };
                window.push_notification(note, cx);
            });
        })
        .detach();
}

/// A time as people say it, e.g. `Today 14:32`.
pub fn when(at: DateTime, now: Option<DateTime>) -> String {
    let format = |source: &str| {
        DateFormat::parse(source).map_or_else(|_| String::new(), |format| format.format(at))
    };
    let today = now.map(DateTime::date);
    if Some(at.date()) == today {
        format("Today %H:%M")
    } else if at.date().add_days(1) == today && today.is_some() {
        format("Yesterday %H:%M")
    } else {
        // `%e` pads the day with a space.
        format("%e %B %Y %H:%M").trim_start().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use yadda_core::Date;

    use super::*;

    #[test]
    fn times_are_readable() {
        let at = |month, day| DateTime::new(Date::new(2026, month, day).unwrap(), 9, 5, 0).unwrap();
        let now = Some(at(3, 1));
        assert_eq!(when(at(3, 1), now), "Today 09:05");
        assert_eq!(when(at(2, 28), now), "Yesterday 09:05");
        assert_eq!(when(at(2, 7), now), "7 February 2026 09:05");
        assert_eq!(when(at(3, 1), None), "1 March 2026 09:05");
    }
}
