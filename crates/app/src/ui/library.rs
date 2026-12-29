//! The library: an overview of the snippets, and the builder that one opens in.

mod builder;
mod nav;
mod overview;
mod paper;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FocusHandle, FontWeight, KeyBinding, ScrollHandle,
    Subscription, Window, actions, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState, TextareaState};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Icon, IconName, Sizable, Theme, WindowExt, h_flex, v_flex};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use yadda_core::{Field, Template, parse_with};

use super::em;
use super::icons::AppIcon;
use super::settings_view::SettingsView;
use super::tag_editor;
use crate::id::Id;
use crate::state::AppState;
use crate::store::{SnippetRecord, Store, Version, same_language};
use builder::{Pane, Part, Slash};

actions!(library, [CloseSnippet, SaveSnippet, Search]);

const CONTEXT: &str = "Library";
/// Width of the editor's side panel.
const PANEL_W: f32 = 360.;
/// How many languages the "Add language" dialog suggests.
const MAX_SUGGESTIONS: usize = 8;
/// Suggested when adding a language, after the languages already used in the library.
/// Any other can be typed.
const COMMON_LANGUAGES: &[&str] = &[
    "English",
    "Dansk",
    "Deutsch",
    "Svenska",
    "Norsk",
    "Suomi",
    "Nederlands",
    "Français",
    "Español",
    "Italiano",
    "Português",
    "Polski",
];

pub fn bind_keys(cx: &mut App) {
    // Esc that an input doesn't use goes back a step.
    cx.bind_keys([
        KeyBinding::new("escape", CloseSnippet, Some(CONTEXT)),
        KeyBinding::new("ctrl-s", SaveSnippet, Some(CONTEXT)),
        KeyBinding::new("ctrl-f", Search, Some(CONTEXT)),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Snippets,
    Settings,
}

pub struct Library {
    store: Entity<Store>,
    page: Page,
    settings: Entity<SettingsView>,
    /// Holds the focus on the settings page, so its keys work.
    settings_focus: FocusHandle,
    /// The folder browsed in the overview.
    folder: Option<Id>,
    /// Kept while a snippet is open, to come back to the same place.
    list_scroll: ScrollHandle,
    /// The open snippet; `None` shows the overview.
    selected: Option<Id>,
    /// The open snippet's folder as edited; saved with the name and body.
    draft_folder: Option<Id>,
    filter: Entity<InputState>,
    name: Entity<InputState>,
    body: Entity<TextareaState>,
    /// The options of the language shown, as edited.
    options: Vec<Field>,
    /// The texts there were since the snippet was opened, each with its options, the latest
    /// last: undoing an edit of the text brings back what goes with it.
    history: Vec<(String, Vec<Field>)>,
    /// Fields the text used after the last change without them being defined anywhere.
    undefined: Vec<String>,
    /// What the body's input held after the last change, to tell the user's edits from ours.
    known: String,
    /// What the side panel shows instead of its list, each on top of the one before.
    panes: Vec<Pane>,
    /// The body is grouping its edits for undo.
    is_grouping: bool,
    /// Where the user is writing.
    writing: Part,
    slash: Option<Slash>,
    /// The pill the mouse is on.
    hovered: Option<(Part, usize)>,
    /// The open snippet in each language, as edited; the one at `active` is in `body` and
    /// `options`.
    versions: Vec<Version>,
    active: usize,
    /// The mouse is held down in the text, so what's highlighted may still change.
    selecting: bool,
    _subscriptions: Vec<Subscription>,
}

impl Library {
    pub fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = cx.global::<AppState>().store.clone();
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Search all snippets"));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Untitled"));
        let body = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder(
                "Write your snippet. Type / to add a field, a date or conditional text.",
            )
        });
        let subscriptions = vec![
            cx.observe_in(&store, window, |this, _, window, cx| {
                // The open snippet was deleted, e.g. with its folder.
                if this.selected.is_some() && this.selected_record(cx).is_none() {
                    this.select(None, window, cx);
                }
                // The tints follow the theme.
                this.refresh(window, cx);
            }),
            cx.subscribe_in(
                &filter,
                window,
                |this, filter, event: &InputEvent, window, cx| {
                    match event {
                        InputEvent::Change => cx.notify(),
                        // Enter opens the first match.
                        InputEvent::PressEnter { .. } if !filter.read(cx).value().is_empty() => {
                            if let Some(first) = this.listed(cx).first() {
                                this.select(Some(first.id), window, cx);
                            }
                        }
                        _ => {}
                    }
                },
            ),
            // What floats at the text depends on what's highlighted.
            cx.observe(&body, |this, _, cx| this.input_moved(cx)),
            // Edits stay in the editor (a draft) until saved; the spotlight keeps using the
            // saved snippet meanwhile.
            cx.subscribe(&name, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&body, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.body_changed(window, cx);
                }
            }),
        ];
        let settings = cx.new(|cx| SettingsView::new(window, cx));
        let mut library = Self {
            store,
            page,
            settings,
            settings_focus: cx.focus_handle(),
            folder: None,
            list_scroll: ScrollHandle::new(),
            selected: None,
            draft_folder: None,
            filter,
            name,
            body,
            options: Vec::new(),
            history: Vec::new(),
            undefined: Vec::new(),
            known: String::new(),
            panes: Vec::new(),
            is_grouping: false,
            writing: Part::Body,
            slash: None,
            hovered: None,
            versions: Vec::new(),
            active: 0,
            selecting: false,
            _subscriptions: subscriptions,
        };
        // Closing the window with unsaved edits asks first.
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let Some(this) = this.upgrade() else {
                return true;
            };
            if !this.read(cx).is_dirty(cx) {
                return true;
            }
            this.update(cx, |lib, cx| {
                lib.confirm_leave(|_, window, _| window.remove_window(), window, cx)
            });
            false
        });
        // Opens on the overview; nothing is being edited until the user picks a snippet.
        library.select(None, window, cx);
        library
    }

    pub fn open_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    /// Shows the page of the settings with the updates. The settings have to be open.
    pub fn open_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings
            .update(cx, |settings, cx| settings.open_about(window, cx));
    }

    /// Focuses the page's main input, so typing and the shortcuts work right away.
    fn focus_page(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            Page::Settings => window.focus(&self.settings_focus, cx),
            Page::Snippets if self.selected.is_some() => {
                self.body.update(cx, |s, cx| s.focus(window, cx))
            }
            Page::Snippets => self.filter.update(cx, |s, cx| s.focus(window, cx)),
        }
    }

    fn select(&mut self, id: Option<Id>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = id;
        let record = id.and_then(|id| self.store.read(cx).get(id).cloned());
        self.versions = record.as_ref().map_or_else(
            || {
                vec![Version {
                    language: None,
                    body: String::new(),
                    options: Vec::new(),
                }]
            },
            SnippetRecord::versions,
        );
        self.active = 0;
        self.options = self.versions[0].options.clone();
        let (name, body, folder) =
            record.map_or_else(Default::default, |r| (r.name, r.body, r.folder));
        self.draft_folder = folder;
        self.name.update(cx, |s, cx| s.set_value(name, window, cx));
        self.show_body(&body, window, cx);
        self.focus_page(window, cx);
        cx.notify();
    }

    /// The snippet in each language as edited: the one shown comes from the editor.
    fn draft_versions(&self, cx: &App) -> Vec<Version> {
        let mut versions = self.versions.clone();
        if let Some(v) = versions.get_mut(self.active) {
            v.body = self.text(cx);
            v.options = self.options.clone();
        }
        versions
    }

    /// Shows the snippet in language `index` in the editor.
    fn switch_version(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.versions.len() || index == self.active {
            return;
        }
        self.close_panes(0, window, cx);
        self.versions = self.draft_versions(cx);
        self.active = index;
        let body = self.versions[index].body.clone();
        self.options = self.versions[index].options.clone();
        self.show_body(&body, window, cx);
        cx.notify();
    }

    /// Whether the dialog has to ask which language the text so far is in: it only matters
    /// once there's a second one.
    fn asks_source(&self) -> bool {
        self.versions.len() < 2 || self.versions.iter().any(|v| v.language.is_none())
    }

    /// Adds a language and opens it. It starts empty, or as a copy of the one shown now with
    /// its fields; either way it's independent from then on. `source` is the language of the
    /// text so far, if asked. Returns what's wrong with the names, if anything.
    fn add_language(
        &mut self,
        source: Option<String>,
        language: String,
        copy: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if source.as_ref().is_some_and(String::is_empty) {
            return Err("Fill in the language this text is in.".into());
        }
        if language.is_empty() {
            return Err("Fill in the language to add.".into());
        }
        self.close_panes(0, window, cx);
        let mut versions = self.draft_versions(cx);
        if let Some(source) = source {
            // Only the first can be without a language.
            if versions.iter().skip(1).any(|v| v.is_in(&source)) {
                return Err(format!("There's already a {source} text."));
            }
            if let Some(first) = versions.first_mut() {
                first.language = Some(source);
            }
        }
        if versions.iter().any(|v| v.is_in(&language)) {
            return Err(format!("There's already a {language} text."));
        }
        let (body, options) = if copy {
            let shown = &versions[self.active];
            (shown.body.clone(), shown.options.clone())
        } else {
            Default::default()
        };
        versions.push(Version {
            language: Some(language),
            body,
            options,
        });
        let last = versions.len() - 1;
        self.versions = versions;
        self.switch_version(last, window, cx);
        self.body.update(cx, |s, cx| s.focus(window, cx));
        Ok(())
    }

    /// Asks before removing the text in language `index`.
    fn confirm_remove_version(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(language) = self.versions.get(index).map(|v| v.label().to_owned()) else {
            return;
        };
        let library = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let library = library.clone();
            alert
                .title(format!("Remove the {language} text?"))
                .description("The other languages stay as they are.")
                .ok_text("Remove")
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let _ = library.update(cx, |lib, cx| lib.remove_version(index, window, cx));
                    true
                })
        });
    }

    /// Removes the text in language `index`; the last one can't be removed.
    fn remove_version(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.versions.len() < 2 || index >= self.versions.len() {
            return;
        }
        if self.active == index {
            self.switch_version(if index == 0 { 1 } else { index - 1 }, window, cx);
        }
        self.versions.remove(index);
        if self.active > index {
            self.active -= 1;
        }
        cx.notify();
    }

    fn language_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let used = self.store.read(cx).languages();
        let mut suggestions = used.clone();
        for language in COMMON_LANGUAGES {
            if !suggestions.iter().any(|s| same_language(s, language)) {
                suggestions.push((*language).to_owned());
            }
        }
        let source = self.asks_source().then(|| {
            // Usually every snippet is written in the same language first.
            let current = self
                .versions
                .first()
                .and_then(|v| v.language.clone())
                .or_else(|| used.first().cloned())
                .unwrap_or_default();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("e.g. English")
                    .default_value(current)
            })
        });
        let language =
            cx.new(|cx| InputState::new(window, cx).placeholder("Pick one below, or type it"));
        // Languages it already has aren't suggested again.
        let taken: Vec<String> = self
            .versions
            .iter()
            .filter_map(|v| v.language.clone())
            .collect();
        let problem = Rc::new(RefCell::new(None::<String>));
        // Whether it starts as a copy.
        let copy = Rc::new(Cell::new(true));
        let library = cx.entity().downgrade();
        let submit = {
            let (source, language, problem) = (source.clone(), language.clone(), problem.clone());
            let copy = copy.clone();
            let suggestions = suggestions.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| -> bool {
                // `dansk` becomes `Dansk`, as it's written elsewhere.
                let name = |input: &Entity<InputState>, cx: &App| {
                    let typed = input.read(cx).value().trim().to_owned();
                    suggestions
                        .iter()
                        .find(|s| same_language(s, &typed))
                        .cloned()
                        .unwrap_or(typed)
                };
                let from = source.as_ref().map(|s| name(s, cx));
                let to = name(&language, cx);
                let added = library.update(cx, |lib, cx| {
                    lib.add_language(from, to, copy.get(), window, cx)
                });
                match added {
                    Ok(Err(e)) => {
                        *problem.borrow_mut() = Some(e);
                        window.refresh();
                        false
                    }
                    _ => true,
                }
            })
        };
        let first_build = std::cell::Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if first_build.replace(false) {
                // Start at the first question without an answer.
                let first = source
                    .as_ref()
                    .filter(|s| s.read(cx).value().is_empty())
                    .unwrap_or(&language);
                first.update(cx, |s, cx| s.focus(window, cx));
            }
            let theme = cx.theme().clone();
            let label =
                |text: &'static str| div().text_sm().font_weight(FontWeight::MEDIUM).child(text);
            let from = source
                .as_ref()
                .map(|s| s.read(cx).value().to_string())
                .unwrap_or_default();
            let to = language.read(cx).value().to_string();
            let pills = suggestions
                .iter()
                .filter(|s| !same_language(s, &from) && !taken.iter().any(|t| same_language(t, s)))
                .take(MAX_SUGGESTIONS)
                .enumerate()
                .map(|(i, s)| {
                    let (language, text) = (language.clone(), s.clone());
                    tag_editor::pill(
                        ("add-language", i),
                        s.clone(),
                        None,
                        same_language(s, &to),
                        true,
                        cx,
                    )
                    .on_click(move |_, window, cx| {
                        language.update(cx, |s, cx| s.set_value(text.clone(), window, cx));
                        window.refresh();
                    })
                });
            let starts = [("A copy of this text", true), ("Empty", false)].map(|(text, copies)| {
                let chosen = copy.clone();
                tag_editor::pill(
                    ("language-start", usize::from(copies)),
                    text,
                    None,
                    copy.get() == copies,
                    true,
                    cx,
                )
                .on_click(move |_, window, _| {
                    chosen.set(copies);
                    window.refresh();
                })
            });
            let content = v_flex()
                .gap_4()
                .when_some(source.as_ref(), |d, source| {
                    d.child(
                        v_flex()
                            .gap_1p5()
                            .child(label("This text is in"))
                            .child(Input::new(source)),
                    )
                })
                .child(
                    v_flex()
                        .gap_1p5()
                        .child(label("Language to add"))
                        .child(Input::new(&language))
                        .child(h_flex().pt_1().gap_1p5().flex_wrap().children(pills)),
                )
                .child(
                    v_flex()
                        .gap_1p5()
                        .child(label("Start with"))
                        .child(h_flex().gap_1p5().children(starts)),
                )
                .child(match problem.borrow().clone() {
                    Some(problem) => div().text_xs().text_color(theme.danger).child(problem),
                    None => div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("Each language has its own text, fields and conditions."),
                });
            let on_ok = submit.clone();
            let on_click = submit.clone();
            dialog
                .title("Add language")
                .w(px(420.))
                .child(content)
                .on_ok(move |_, window, cx| on_ok(window, cx))
                .footer(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .justify_end()
                        .child(
                            Button::new("cancel-language")
                                .ghost()
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("add-language-ok")
                                .primary()
                                .label("Add")
                                .on_click(move |_, window, cx| {
                                    if on_click(window, cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
        });
    }

    fn language_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("add-language")
            .ghost()
            .xsmall()
            .icon(AppIcon::Globe)
            .label("Add language")
            .on_click(cx.listener(|this, _, window, cx| this.language_dialog(window, cx)))
    }

    /// One tab per language, then "Add language". Nothing for a snippet in one language.
    fn language_tabs(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.versions.len() < 2 {
            return None;
        }
        let theme = cx.theme().clone();
        let tabs = self.versions.iter().enumerate().map(|(i, version)| {
            let active = i == self.active;
            h_flex()
                .id(("language", i))
                .h(em(28.))
                .pl_2p5()
                .pr(px(if active { 4. } else { 10. }))
                .gap_1()
                .rounded_md()
                .text_sm()
                .cursor_pointer()
                .map(|d| {
                    if active {
                        d.bg(theme.secondary).font_weight(FontWeight::MEDIUM)
                    } else {
                        d.text_color(theme.muted_foreground)
                            .hover(|d| d.bg(theme.secondary.opacity(0.6)))
                    }
                })
                .child(version.label().to_owned())
                .when(active, |d| {
                    d.child(
                        Button::new(("remove-language", i))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Remove this language")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.confirm_remove_version(i, window, cx)
                            })),
                    )
                })
                .on_click(
                    cx.listener(move |this, _, window, cx| this.switch_version(i, window, cx)),
                )
        });
        Some(
            h_flex()
                .min_w_0()
                .gap_1()
                .flex_wrap()
                .children(tabs)
                .child(self.language_button(cx))
                .into_any_element(),
        )
    }

    /// A new snippet goes in the folder being browsed.
    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.browsed_folder(cx).map(|f| f.id);
        self.create_in(folder, window, cx);
    }

    /// Back a step: out of a pane, the settings, the snippet, the search, the folder.
    fn close_snippet(&mut self, _: &CloseSnippet, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Settings {
            self.open_page(Page::Snippets, window, cx);
        } else if !self.panes.is_empty() {
            self.finish_pane(window, cx);
        } else if self.selected.is_some() {
            self.confirm_leave(|lib, window, cx| lib.select(None, window, cx), window, cx);
        } else if !self.filter.read(cx).value().is_empty() {
            self.filter.update(cx, |s, cx| s.set_value("", window, cx));
        } else {
            self.browse(None, cx);
        }
    }

    /// Ctrl+F: to the overview's search, from anywhere.
    fn search(&mut self, _: &Search, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_leave(
            |lib, window, cx| {
                lib.page = Page::Snippets;
                lib.select(None, window, cx);
                lib.filter.update(cx, |s, cx| s.select_all(window, cx));
            },
            window,
            cx,
        );
    }

    /// Leaves the open snippet or the settings for `folder` (`None`: the top level).
    fn leave_to(&mut self, folder: Option<Id>, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_leave(
            move |lib, window, cx| {
                lib.page = Page::Snippets;
                lib.filter.update(cx, |s, cx| s.set_value("", window, cx));
                lib.browse(folder, cx);
                lib.select(None, window, cx);
            },
            window,
            cx,
        );
    }

    /// Opens a new snippet in `folder`. Closing it shows that folder.
    fn create_in(&mut self, folder: Option<Id>, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.store.update(cx, |s, cx| {
            s.add("New snippet".into(), String::new(), folder, cx)
        });
        self.filter.update(cx, |s, cx| s.set_value("", window, cx));
        self.browse(folder, cx);
        self.select(Some(id), window, cx);
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    fn selected_record(&self, cx: &App) -> Option<SnippetRecord> {
        self.selected
            .and_then(|id| self.store.read(cx).get(id).cloned())
    }

    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_leave(
            |lib, window, cx| {
                if let Some(copy) = lib.selected.and_then(|id| lib.copy_snippet(id, cx)) {
                    lib.select(Some(copy), window, cx);
                }
            },
            window,
            cx,
        );
    }

    /// Copies snippet `id` as saved. Returns the copy's id.
    fn copy_snippet(&self, id: Id, cx: &mut Context<Self>) -> Option<Id> {
        let record = self.store.read(cx).get(id).cloned()?;
        Some(self.store.update(cx, |s, cx| {
            let id = s.add(
                format!("{} (copy)", record.name),
                record.body.clone(),
                record.folder,
                cx,
            );
            s.set_content(id, record.versions(), cx);
            id
        }))
    }

    /// Deletes snippet `id` from the overview, after asking.
    fn confirm_delete(&self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let Some(record) = store.read(cx).get(id) else {
            return;
        };
        let name = match record.name.trim() {
            "" => "Untitled".to_owned(),
            name => name.to_owned(),
        };
        window.open_alert_dialog(cx, move |alert, _, _| {
            let store = store.clone();
            alert
                .title(format!("Delete \u{201c}{name}\u{201d}?"))
                .description("This can't be undone.")
                .ok_text("Delete")
                .ok_variant(ButtonVariant::Danger)
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    store.update(cx, |s, cx| s.remove(id, cx));
                    true
                })
        });
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected else {
            return;
        };
        self.store.update(cx, |s, cx| s.remove(id, cx));
        self.select(None, window, cx);
    }

    /// Puts the open snippet in `folder` (`None`: the top level) once saved.
    fn move_selected(&mut self, folder: Option<Id>, cx: &mut Context<Self>) {
        if self.selected.is_some() {
            self.draft_folder = folder;
            cx.notify();
        }
    }

    /// Whether the open snippet has edits that aren't saved.
    pub fn is_dirty(&self, cx: &App) -> bool {
        let Some(record) = self.selected_record(cx) else {
            return false;
        };
        let folder = self
            .draft_folder
            .filter(|f| self.store.read(cx).folder(*f).is_some());
        // Line endings may be normalised by the editor; they don't count as an edit.
        let normalised = |versions: Vec<Version>| {
            versions
                .into_iter()
                .map(|v| (v.language, v.body.replace('\r', ""), v.options))
                .collect::<Vec<_>>()
        };
        *self.name.read(cx).value() != *record.name
            || normalised(self.draft_versions(cx)) != normalised(record.versions())
            || folder != record.folder
    }

    /// Whether the snippet `id` is open with changes that aren't saved, or a box open
    /// in it.
    pub fn is_editing(&self, id: Id, cx: &App) -> bool {
        self.selected == Some(id) && (!self.panes.is_empty() || self.is_dirty(cx))
    }

    /// Shows the snippet `id` as it's saved now, if it's open.
    pub fn reload(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected == Some(id) {
            self.select(self.selected, window, cx);
        }
    }

    /// Saves the open snippet's name, body and folder.
    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected else {
            return;
        };
        let name = self.name.read(cx).value().to_string();
        let versions = self.draft_versions(cx);
        let folder = self.draft_folder;
        self.store.update(cx, |s, cx| {
            s.set_name(id, name, cx);
            s.set_content(id, versions, cx);
            s.set_folder(id, folder, cx);
        });
        cx.notify();
    }

    /// Save (Ctrl+S). A snippet with a broken field is saved only after a warning.
    fn save_action(&mut self, _: &SaveSnippet, window: &mut Window, cx: &mut Context<Self>) {
        // A new field gets its name.
        if self.is_naming() {
            self.close_panes(0, window, cx);
            self.focus_page(window, cx);
        }
        if !self.is_dirty(cx) {
            return;
        }
        if self
            .draft_versions(cx)
            .iter()
            .all(|v| parse_with(&v.options, &v.body).is_ok())
        {
            self.save(cx);
            return;
        }
        let library = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let library = library.clone();
            alert
                .title("Save with a broken field?")
                .description(
                    "Part of this snippet isn't a valid field, so it will be inserted as plain text.",
                )
                .ok_text("Save anyway")
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    let _ = library.update(cx, |lib, cx| lib.save(cx));
                    true
                })
        });
    }

    /// Throws away unsaved edits: back to the saved snippet.
    fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.select(self.selected, window, cx);
    }

    /// Runs `then` once the open snippet's unsaved edits are saved or discarded. Asks
    /// first if there are any; Cancel leaves everything as it is.
    pub fn confirm_leave(
        &mut self,
        then: impl FnOnce(&mut Library, &mut Window, &mut Context<Library>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_dirty(cx) {
            then(self, window, cx);
            return;
        }
        type Then = Box<dyn FnOnce(&mut Library, &mut Window, &mut Context<Library>)>;
        let then: Rc<RefCell<Option<Then>>> = Rc::new(RefCell::new(Some(Box::new(then))));
        let library = cx.entity().downgrade();
        let name = self.name.read(cx).value().trim().to_owned();
        let name = if name.is_empty() {
            "Untitled".to_owned()
        } else {
            name
        };
        window.open_dialog(cx, move |dialog, _, _| {
            let finish = |save: bool| {
                let (library, then) = (library.clone(), then.clone());
                move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    window.close_dialog(cx);
                    let Some(then) = then.borrow_mut().take() else {
                        return;
                    };
                    let _ = library.update(cx, |lib, cx| {
                        if save {
                            lib.save(cx);
                        }
                        then(lib, window, cx);
                    });
                }
            };
            dialog
                .title("Unsaved changes")
                .w(px(420.))
                .child(format!(
                    "\u{201c}{name}\u{201d} has changes that aren't saved yet."
                ))
                .footer(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            Button::new("leave-discard")
                                .ghost()
                                .label("Discard")
                                .on_click(finish(false)),
                        )
                        .child(div().flex_1())
                        .child(
                            Button::new("leave-cancel")
                                .ghost()
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("leave-save")
                                .primary()
                                .label("Save")
                                .on_click(finish(true)),
                        ),
                )
        });
    }

    /// Asks for a folder name: to rename `existing`, or to create a folder (and move the
    /// selected snippet into it, if `move_selected`).
    fn folder_dialog(
        &mut self,
        existing: Option<Id>,
        move_selected: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = existing
            .and_then(|id| self.store.read(cx).folder(id))
            .map(|f| f.name.clone())
            .unwrap_or_default();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Folder name")
                .default_value(current)
        });
        let library = cx.entity().downgrade();
        let first_build = std::cell::Cell::new(true);
        let submit = {
            let (input, library) = (input.clone(), library.clone());
            move |cx: &mut App| -> bool {
                let name = input.read(cx).value().trim().to_owned();
                if name.is_empty() {
                    return false;
                }
                let _ = library.update(cx, |lib, cx| {
                    let store = lib.store.clone();
                    match existing {
                        Some(id) => store.update(cx, |s, cx| s.rename_folder(id, name, cx)),
                        None => {
                            let id = store.update(cx, |s, cx| s.add_folder(name, cx));
                            if move_selected {
                                lib.move_selected(Some(id), cx);
                            }
                        }
                    }
                });
                true
            }
        };
        let submit = std::rc::Rc::new(submit);
        window.open_dialog(cx, move |dialog, window, cx| {
            if first_build.replace(false) {
                input.update(cx, |s, cx| {
                    s.focus(window, cx);
                    s.select_all(window, cx);
                });
            }
            let on_ok = submit.clone();
            let on_click = submit.clone();
            dialog
                .title(if existing.is_some() {
                    "Rename folder"
                } else {
                    "New folder"
                })
                .w(px(380.))
                .child(Input::new(&input))
                // Enter confirms.
                .on_ok(move |_, _, cx| on_ok(cx))
                .footer(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .justify_end()
                        .child(
                            Button::new("cancel-folder")
                                .ghost()
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("save-folder")
                                .primary()
                                .label(if existing.is_some() {
                                    "Rename"
                                } else {
                                    "Create"
                                })
                                .on_click(move |_, window, cx| {
                                    if on_click(cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
        });
    }

    /// Deletes a folder. Deleting its snippets too asks first.
    fn delete_folder(
        &mut self,
        id: Id,
        with_snippets: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let store = self.store.clone();
        if !with_snippets {
            store.update(cx, |s, cx| s.remove_folder(id, false, cx));
            return;
        }
        let Some(folder) = store.read(cx).folder(id).cloned() else {
            return;
        };
        let count = store
            .read(cx)
            .snippets()
            .iter()
            .filter(|s| s.folder == Some(id))
            .count();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let store = store.clone();
            alert
                .title(format!("Delete \u{201c}{}\u{201d}?", folder.name))
                .description(match count {
                    1 => "Its snippet is deleted too.".to_owned(),
                    n => format!("Its {n} snippets are deleted too."),
                })
                .ok_text("Delete")
                .ok_variant(ButtonVariant::Danger)
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    store.update(cx, |s, cx| s.remove_folder(id, true, cx));
                    true
                })
        });
    }

    /// Shows the selected snippet's folder; its menu moves the snippet.
    fn folder_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = self.store.read(cx);
        let current = self.draft_folder.filter(|f| store.folder(*f).is_some());
        let label = current
            .and_then(|id| store.folder(id))
            .map_or_else(|| "No folder".to_owned(), |f| f.name.clone());
        let folders: Vec<(Id, String)> = store
            .folders()
            .iter()
            .map(|f| (f.id, f.name.clone()))
            .collect();
        let library = cx.entity().downgrade();
        Button::new("folder")
            .ghost()
            .xsmall()
            .icon(AppIcon::Folder)
            .label(label)
            .dropdown_caret(true)
            .tooltip("Move to folder")
            .dropdown_menu(move |menu, _, _| {
                let move_to = |folder: Option<Id>| {
                    let library = library.clone();
                    move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                        let _ = library.update(cx, |lib, cx| lib.move_selected(folder, cx));
                    }
                };
                let mut menu = menu.item(
                    PopupMenuItem::new("No folder")
                        .checked(current.is_none())
                        .on_click(move_to(None)),
                );
                for (id, name) in &folders {
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(current == Some(*id))
                            .on_click(move_to(Some(*id))),
                    );
                }
                let library = library.clone();
                menu.separator().item(
                    PopupMenuItem::new("New folder…")
                        .icon(AppIcon::FolderPlus)
                        .on_click(move |_, window, cx| {
                            let _ = library
                                .update(cx, |lib, cx| lib.folder_dialog(None, true, window, cx));
                        }),
                )
            })
            .into_any_element()
    }

    /// Parse status in words, and the snippet if it's valid.
    fn parsed(&self, cx: &App) -> Result<Template, String> {
        let body = self.text(cx);
        parse_with(&self.options, &body).map_err(|e| e.kind.to_string())
    }

    fn settings_page(&self) -> AnyElement {
        div()
            .track_focus(&self.settings_focus)
            .size_full()
            .child(self.settings.clone())
            .into_any_element()
    }

    /// The builder: the open snippet's title, toolbar, text and side panel.
    fn editor(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (summary, error) = match self.parsed(cx) {
            Ok(template) => {
                let summary = match template.fields().len() {
                    0 => "Nothing to fill in".to_owned(),
                    1 => "1 field".to_owned(),
                    n => format!("{n} fields"),
                };
                (summary, false)
            }
            Err(problem) => (problem, true),
        };
        let folder_button = self.folder_button(cx);
        let language_tabs = self.language_tabs(cx);
        // The tabs have their own.
        let language_button = language_tabs.is_none().then(|| self.language_button(cx));
        let dirty = self.is_dirty(cx);
        let body = self.text_input(Part::Body, window, cx);
        let add_button = self.add_button(cx);
        let theme = cx.theme();
        let status_color = if error {
            theme.danger
        } else {
            theme.muted_foreground
        };
        let title_bar = h_flex()
            .flex_none()
            .pl_6()
            .pr_6()
            .py_3()
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Input::new(&self.name).appearance(false).large()),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .when(dirty, |d| {
                        d.child(
                            Button::new("discard")
                                .ghost()
                                .label("Discard")
                                .tooltip("Undo all changes since the last save")
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.discard(window, cx)),
                                ),
                        )
                        .child(
                            Button::new("save")
                                .primary()
                                .label("Save")
                                .tooltip("Save (Ctrl+S)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.save_action(&SaveSnippet, window, cx)
                                })),
                        )
                        .child(div().w(px(8.)))
                    })
                    .child(
                        Button::new("duplicate")
                            .icon(AppIcon::Copy)
                            .ghost()
                            .tooltip("Duplicate")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.duplicate(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("delete")
                            .icon(AppIcon::Trash)
                            .ghost()
                            .tooltip("Delete")
                            .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
                    ),
            );
        let toolbar = h_flex()
            .flex_none()
            .px_7()
            .py_2()
            .gap_x_4()
            .gap_y_1()
            .flex_wrap()
            .justify_between()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .min_w_0()
                    .gap_2()
                    .child(folder_button)
                    .child(div().w(px(1.)).h(em(16.)).flex_none().bg(theme.border))
                    .children(language_tabs)
                    .children(language_button),
            )
            .child(
                h_flex()
                    .gap_1p5()
                    .text_xs()
                    .text_color(status_color)
                    .when(error, |d| {
                        d.child(
                            Icon::new(IconName::CircleAlert)
                                .xsmall()
                                .text_color(status_color),
                        )
                    })
                    .child(summary)
                    .child(div().w(px(4.)))
                    .child(add_button),
            );
        let column = v_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(div().flex_1().min_h_0().px_6().pt_4().pb_4().child(body));
        v_flex()
            .size_full()
            .child(title_bar)
            .child(toolbar)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(column)
                    .child(self.panel(window, cx)),
            )
            .into_any_element()
    }
}

/// A short note at the end of a row.
fn row_detail(text: String, color: gpui::Hsla) -> gpui::Div {
    div()
        .max_w(px(130.))
        .flex_none()
        .truncate()
        .text_xs()
        .text_color(color)
        .child(text)
}

/// A row in the side panel's list.
fn list_row(
    id: impl Into<ElementId>,
    icon: Icon,
    label: String,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let hover = theme.accent;
    h_flex()
        .id(id)
        .min_h(em(30.))
        .px_2()
        .gap_2()
        .rounded_md()
        .cursor_pointer()
        .hover(move |d| d.bg(hover))
        .child(icon.small())
        .child(div().flex_1().min_w_0().truncate().text_sm().child(label))
}

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.page {
            Page::Snippets if self.selected.is_some() => self.editor(window, cx),
            Page::Snippets => self.overview_page(window, cx),
            Page::Settings => self.settings_page(),
        };
        let theme = cx.theme();
        div()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::close_snippet))
            .on_action(cx.listener(Self::save_action))
            .on_action(cx.listener(Self::search))
            .size_full()
            .px_3()
            .pb_3()
            .bg(theme.sidebar)
            .text_color(theme.foreground)
            .child(
                div()
                    .size_full()
                    .rounded_xl()
                    .bg(theme.background)
                    .border_1()
                    .border_color(theme.border.opacity(0.5))
                    .shadow_xs()
                    .overflow_hidden()
                    .child(content),
            )
    }
}
