//! The library: an overview of the snippets, and the builder that one opens in.

mod nav;
mod overview;
mod paper;

use gpui::{
    Anchor, AnyElement, App, Context, ElementId, Entity, FocusHandle, FontWeight, HighlightStyle,
    KeyBinding, MouseButton, MouseDownEvent, MouseUpEvent, ScrollHandle, SharedString,
    Subscription, Window, actions, anchored, deferred, div, point, prelude::*, px, rems,
};
use gpui_component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_component::input::{
    InlineToken, Input, InputContent, InputEvent, InputState, TextDecoration, Textarea,
    TextareaState,
};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::{
    ActiveTheme, Disableable, Icon, IconName, Sizable, Theme, WindowExt, h_flex, v_flex,
};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use yadda_core::{
    Context as RenderContext, Field, FieldKind, Inserts, Optional, Placed, Style, Tag, TagKind,
    Texts, Values, blocks, parse_with, placed, reads, settle, tags_with, uses_option,
};

use super::body_edit;
use super::chips::{self, ChipKind};
use super::em;
use super::icons::AppIcon;
use super::settings_view::SettingsView;
use super::tag_editor::{self, Built, TagEditor};
use crate::id::Id;
use crate::state::AppState;
use crate::store::{SnippetRecord, Store, Version, same_language};

actions!(library, [CloseSnippet, SaveSnippet, Search]);

const CONTEXT: &str = "Library";
/// Width of the editor's side panel.
const PANEL_W: f32 = 320.;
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
    /// Fields the texts used after the last change without them being defined anywhere.
    undefined: Vec<String>,
    /// What's open in the side panel, instead of the overview. Each after the first edits
    /// something in a text of the one before it.
    panels: Vec<PanelEdit>,
    /// Whether every condition had its start and end after the last change, and how many
    /// such tags there were: tells a deleted half from one still being typed.
    whole_blocks: Option<usize>,
    /// The open snippet in each language, as edited; the one at `active` is in `body` and
    /// `options`.
    versions: Vec<Version>,
    active: usize,
    /// The mouse is held down in the text, so what's highlighted may still change.
    selecting: bool,
    _subscriptions: Vec<Subscription>,
}

/// What's open in the side panel.
struct PanelEdit {
    editor: Entity<TagEditor>,
    /// The text its tag is in: the snippet's, or one a field inserts.
    surface: Entity<TextareaState>,
    target: Target,
    /// The options there were when it opened.
    options: Vec<String>,
    _events: Subscription,
}

/// What the side panel edits.
#[derive(Clone, PartialEq, Eq)]
enum Target {
    /// Something new, for the caret's place. Also another place for an existing option.
    New,
    /// This text, to make optional: its range and source when the panel opened.
    Wrap(Range<usize>, String),
    /// A tag in the text, or an if-block: its range and source when the panel
    /// opened. The text can change meanwhile, so it's found again by its source when applied.
    Tag(Range<usize>, String),
    /// The option of this name.
    Option(String),
}

fn is_tag(target: &Target) -> bool {
    matches!(target, Target::Tag(..))
}

/// What the side panel opens with.
enum Open {
    /// Something new.
    New(ChipKind),
    Tag(TagKind),
    /// A field, how it's written there, and its texts if it inserts those.
    Field(Field, Style, Option<Texts>),
    /// Optional text that a checkbox or another field decides about.
    Optional(Optional),
    /// The source of a formula, or of a condition there are no settings for.
    Source(String),
}

/// The one of `items` that reads `source`, nearest to `range`.
fn nearest(
    items: &[Range<usize>],
    text: &str,
    range: &Range<usize>,
    source: &str,
) -> Option<usize> {
    (0..items.len())
        .filter(|&i| text.get(items[i].clone()) == Some(source))
        .min_by_key(|&i| items[i].start.abs_diff(range.start))
}

impl Library {
    pub fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = cx.global::<AppState>().store.clone();
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Search all snippets"));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Untitled"));
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Write your snippet. Add fields from the panel, or highlight text to include it only sometimes.")
        });
        let subscriptions = vec![
            cx.observe_in(&store, window, |this, _, window, cx| {
                // The open snippet was deleted, e.g. with its folder.
                if this.selected.is_some() && this.selected_record(cx).is_none() {
                    this.select(None, window, cx);
                }
                // The tints follow the theme.
                this.refresh_chips(cx);
                cx.notify();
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
            // The button at the highlighted text depends on what's highlighted.
            cx.observe(&body, |_, _, cx| cx.notify()),
            // Edits stay in the editor (a draft) until saved; the spotlight keeps using the
            // saved snippet meanwhile.
            cx.subscribe(&name, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&body, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.adopt_options(cx);
                    this.drop_lost_halves(window, cx);
                    this.refresh_chips(cx);
                    cx.notify();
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
            undefined: Vec::new(),
            panels: Vec::new(),
            whole_blocks: Some(0),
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
        self.panels.clear();
        self.name.update(cx, |s, cx| s.set_value(name, window, cx));
        self.show_body(&body, window, cx);
        self.focus_page(window, cx);
        cx.notify();
    }

    /// Puts `body` (the snippet's own text) in the editor.
    fn show_body(&mut self, body: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (text, _) = body_edit::pack(&self.options, body, 0);
        self.body.update(cx, |s, cx| s.set_value(text, window, cx));
        self.undefined = body_edit::undefined(&self.options, &self.every_text(cx));
        self.refresh_chips(cx);
    }

    /// Text pasted from another language may use its options: brings copies of those along.
    /// Only for what the last change added, so an option that was removed stays gone.
    fn adopt_options(&mut self, cx: &App) {
        let mut undefined = body_edit::undefined(&self.options, &self.every_text(cx));
        undefined.retain(|name| {
            let option = self
                .versions
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != self.active && !self.undefined.contains(name))
                .flat_map(|(_, v)| &v.options)
                .find(|o| o.name == *name);
            self.options.extend(option.cloned());
            option.is_none()
        });
        self.undefined = undefined;
    }

    fn refresh_chips(&self, cx: &mut Context<Self>) {
        for text in self.texts(cx) {
            self.refresh_text(&text, cx);
        }
    }

    /// Every text being edited: the fields' texts open in the side panel, innermost first,
    /// then the snippet's.
    fn texts(&self, cx: &App) -> Vec<Entity<TextareaState>> {
        let mut out: Vec<_> = self
            .panels
            .iter()
            .rev()
            .flat_map(|p| p.editor.read(cx).texts_inputs())
            .collect();
        out.push(self.body.clone());
        out
    }

    /// Every field of the snippet, as edited: the options, then those the texts define.
    fn snippet_fields(&self, cx: &App) -> Vec<Field> {
        let mut out = self.options.clone();
        let mut bare = Vec::new();
        for text in self.texts(cx) {
            for (field, defined) in body_edit::definitions(&text.read(cx).value()) {
                if !defined {
                    bare.push(field);
                } else if !out.iter().any(|f| f.name == field.name) {
                    out.push(field);
                }
            }
        }
        for field in bare {
            if !out.iter().any(|f| f.name == field.name) {
                out.push(field);
            }
        }
        out
    }

    /// The fields defined outside `text`.
    fn fields_outside(&self, text: &Entity<TextareaState>, cx: &App) -> Vec<Field> {
        if *text == self.body {
            return self.options.clone();
        }
        let own = body_edit::definitions(&text.read(cx).value());
        let mut fields = self.snippet_fields(cx);
        fields.retain(|f| !own.iter().any(|(o, defined)| *defined && o.name == f.name));
        fields
    }

    /// Shows every valid tag in `surface` as a chip, and tints what's inside a condition. The
    /// text itself keeps the `{{…}}` source.
    fn refresh_text(&self, surface: &Entity<TextareaState>, cx: &mut Context<Self>) {
        let tint = HighlightStyle {
            background_color: Some(cx.theme().magenta.opacity(0.07)),
            ..Default::default()
        };
        let options = self.fields_outside(surface, cx);
        let fields = self.snippet_fields(cx);
        surface.update(cx, |state, cx| {
            let text = state.value();
            let mut content = InputContent::new(text.clone());
            // An if-block is one chip; what's inside isn't shown here.
            let mut chips_at: Vec<Range<usize>> = Vec::new();
            let outer = body_edit::outermost(&options, &text);
            for (i, p) in placed(&options, &text).into_iter().enumerate() {
                if !outer.contains(&p.range) {
                    continue;
                }
                let (kind, label) = chips::block_label(&p.inserts, &self.options, &fields);
                let token = InlineToken::new(chips::kind_id(kind, i), &text[p.range.clone()])
                    .with_label(label);
                // One typed by hand over several lines can't be a chip until it's reopened.
                if let Ok(with) = content.clone().with_token(p.range.clone(), token) {
                    content = with;
                    chips_at.push(p.range);
                }
            }
            let hidden = |range: &Range<usize>| {
                chips_at
                    .iter()
                    .any(|c| c.start <= range.start && range.end <= c.end)
            };
            let all = tags_with(&options, &text);
            for (i, tag) in all.iter().enumerate().filter(|(_, t)| !hidden(&t.range)) {
                let source = &text[tag.range.clone()];
                let token = InlineToken::new(chips::token_id(&tag.kind, i), source)
                    .with_label(chips::chip_label(&tag.kind));
                // A tag holding a tab can't be a token; it stays text.
                if let Ok(with) = content.clone().with_token(tag.range.clone(), token) {
                    content = with;
                }
            }
            if let Err(e) = state.set_tokens(content, cx) {
                // E.g. the caret is inside a tag being typed; the next change retries.
                log::debug!("chips not updated: {e}");
            }
            let depths = body_edit::depths(&all);
            let tints = blocks(&all)
                .iter()
                // Conditions inside another are tinted with it.
                .filter(|b| depths.get(b.open) == Some(&0))
                .filter_map(|b| {
                    let range = all.get(b.open)?.range.end..all.get(b.end?)?.range.start;
                    (!range.is_empty() && !hidden(&range)).then(|| TextDecoration::new(range, tint))
                })
                .collect();
            state.set_decorations(tints, cx);
        });
    }

    /// Makes `new` (the snippet's own text) the text of `surface`, as one undoable edit. The
    /// caret goes `tail` bytes before the end, or stays where it is. Panels open for tags in it follow them, which
    /// needs `new` to have the same tags, or the panel to close.
    fn commit(
        &mut self,
        surface: &Entity<TextareaState>,
        new: &str,
        tail: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = surface.read(cx).value().to_string();
        let options = self.fields_outside(surface, cx);
        let before = body_edit::items(&old);
        let (packed, caret) =
            body_edit::pack(&options, new, new.len() - tail.unwrap_or(0).min(new.len()));
        surface.update(cx, |s, cx| {
            let chips: Vec<Range<usize>> = s.tokens().iter().map(|t| t.range().clone()).collect();
            if let Some((range, text)) = body_edit::difference(&old, &packed, chips.into_iter()) {
                let text = text.to_owned();
                let moved = |at: usize| {
                    if at <= range.start {
                        at
                    } else {
                        at.max(range.end) - range.end + range.start + text.len()
                    }
                };
                let selection = s.selected_range();
                let selection = moved(selection.start)..moved(selection.end);
                s.set_selected_range(range, cx);
                s.replace(text, window, cx);
                s.set_selected_range(selection, cx);
            }
            if tail.is_some() {
                s.set_selected_range(caret..caret, cx);
                s.focus(window, cx);
            }
        });
        let after = body_edit::items(&packed);
        if before.len() == after.len() {
            for panel in self.panels.iter_mut().filter(|p| p.surface == *surface) {
                if let Target::Tag(range, source) = &mut panel.target
                    && let Some(i) = nearest(&before, &old, range, source)
                {
                    *range = after[i].clone();
                    *source = packed[after[i].clone()].to_owned();
                }
            }
        }
        self.refresh_chips(cx);
        cx.notify();
    }

    /// Applies `edit` to every text of the language shown.
    fn edit_texts(
        &mut self,
        edit: impl Fn(&str) -> String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for surface in self.texts(cx) {
            let old = body_edit::unpack(&surface.read(cx).value());
            let new = edit(&old);
            if new != old {
                self.commit(&surface, &new, None, window, cx);
            }
        }
    }

    /// Replaces `range` of `surface` with `text`; the caret goes after it. `fields` are the
    /// snippet's: one whose definition is replaced is defined at its next use.
    fn splice(
        &mut self,
        surface: &Entity<TextareaState>,
        range: Range<usize>,
        text: &str,
        fields: &[Field],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let old = surface.read(cx).value();
        let (before, after) = (
            body_edit::unpack(&old[..range.start]),
            body_edit::unpack(&old[range.end..]),
        );
        let new = settle(
            &body_edit::drop_removed(&format!("{before}{text}{after}")),
            &self.options,
            // Whether a field is defined before its use in a field's text isn't known until
            // that text is put in the snippet.
            if *surface == self.body { fields } else { &[] },
        );
        self.commit(surface, &new, Some(after.len()), window, cx);
    }

    /// Opens the side panel for the tag, or field with its texts, at `range` of `surface`.
    fn edit_tag(
        &mut self,
        surface: &Entity<TextareaState>,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = surface.read(cx).value().to_string();
        let Some(source) = text.get(range.clone()).map(str::to_owned) else {
            return;
        };
        let options = self.fields_outside(surface, cx);
        let all = tags_with(&options, &text);
        let clicked = all.iter().position(|t| t.range == range);
        // The parts of a block typed by hand are chips of their own, but edited together.
        let block = clicked
            .filter(|&i| body_edit::is_block_tag(&all[i]))
            .and_then(|i| body_edit::block_of(&all, i))
            .and_then(|b| Some(all.get(b.open)?.range.start..all.get(b.end?)?.range.end))
            .unwrap_or(range.clone());
        if let Some(index) = placed(&options, &text)
            .iter()
            .position(|p| p.range == block)
        {
            let target = Target::Tag(block.clone(), text[block.clone()].to_owned());
            // Its texts are read from the snippet's own text, which has the same blocks.
            let found = placed(&options, &body_edit::unpack(&text))
                .into_iter()
                .nth(index);
            let fields = self.snippet_fields(cx);
            let open = match found.map(|p| p.inserts) {
                Some(inserts) if !body_edit::is_simple(&inserts, &fields) => {
                    Open::Source(body_edit::unpack(&text[block]))
                }
                Some(Inserts::Optional(optional)) => Open::Optional(optional),
                Some(Inserts::Texts(name, texts)) => {
                    match fields.into_iter().find(|f| f.name == name) {
                        Some(field) => Open::Field(field, Style::default(), Some(texts)),
                        None => return,
                    }
                }
                None => return,
            };
            self.open_panel(surface, open, target, window, cx);
            return;
        }
        let Some(clicked) = clicked else {
            return;
        };
        let target = Target::Tag(range, source.clone());
        let open = match all[clicked].kind.clone() {
            TagKind::Field { field, style, .. } => Open::Field(field, style, None),
            // Half a block: there's nothing to edit until it's whole.
            kind if ChipKind::of(&kind).is_block() => return,
            TagKind::Formula(_) => Open::Source(source),
            kind => Open::Tag(kind),
        };
        self.open_panel(surface, open, target, window, cx);
    }

    /// Opens the side panel for the option `name` by itself, or to insert it at the cursor.
    fn edit_option(
        &mut self,
        name: String,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(field) = self.options.iter().find(|o| o.name == name).cloned() {
            let body = self.body.clone();
            let open = match field.kind {
                // It can decide about another text.
                FieldKind::Toggle { .. } if target == Target::New => Open::Optional(Optional {
                    condition: name,
                    text: String::new(),
                    otherwise: String::new(),
                }),
                _ => Open::Field(field, Style::default(), None),
            };
            self.open_panel(&body, open, target, window, cx);
        }
    }

    /// Adds something to `surface` at its caret. What has settings opens in the side panel.
    fn add_tag(
        &mut self,
        surface: &Entity<TextareaState>,
        kind: ChipKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tag = match kind {
            ChipKind::Clipboard => TagKind::Clipboard,
            ChipKind::Cursor => TagKind::Cursor,
            _ => return self.open_panel(surface, Open::New(kind), Target::New, window, cx),
        };
        let selection = surface.read(cx).selected_range();
        let fields = self.snippet_fields(cx);
        self.splice(surface, selection, &tag.to_tag(), &fields, window, cx);
    }

    fn open_panel(
        &mut self,
        surface: &Entity<TextareaState>,
        open: Open,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // It goes on top of the panel its text is in.
        let depth = self
            .panels
            .iter()
            .position(|p| p.editor.read(cx).texts_inputs().contains(surface))
            .map_or(0, |i| i + 1);
        while self.panels.len() > depth {
            self.close_panel(cx);
        }

        let fields = self.snippet_fields(cx);
        let own = match &open {
            Open::Field(field, ..) => Some(field.name.clone()),
            _ => None,
        };
        let taken = fields
            .iter()
            .map(|f| f.name.clone())
            .filter(|n| Some(n) != own.as_ref())
            .collect();
        let is_option = own
            .as_ref()
            .is_some_and(|n| self.options.iter().any(|o| o.name == *n));
        let defined_here = own.as_ref().is_some_and(|n| {
            let text = surface.read(cx).value();
            matches!(&target, Target::Tag(range, _)
                if tags_with(&self.fields_outside(surface, cx), &text).iter().any(|t| {
                    t.range == *range
                        && matches!(&t.kind, TagKind::Field { field, first_use: true, .. } if field.name == *n)
                }))
        });
        let is_silent = matches!(&open, Open::Field(f, ..)
            if !f.insert && !matches!(f.kind, FieldKind::Toggle { .. }));
        // A tag inside optional text or a dropdown's.
        let inside_text = matches!(&target, Target::Tag(range, _)
            if body_edit::outermost(&self.options, &surface.read(cx).value())
                .iter()
                .any(|o| o != range && o.start <= range.start && range.end <= o.end));
        let mut optional = None;
        let mut checkbox = None;
        let mut rule = None;
        let mut source = None;
        if let Target::Wrap(_, text) = &target {
            optional = Some((body_edit::unpack(text), String::new()));
        }
        let (kind, existing, texts) = match open {
            Open::New(kind) => (kind, None, None),
            Open::Optional(o) => {
                checkbox = body_edit::checkbox_of(&o, &self.options).cloned();
                if checkbox.is_none() {
                    rule = body_edit::rule_of(&o, &fields);
                }
                optional = Some((o.text, o.otherwise));
                (ChipKind::If, None, None)
            }
            Open::Source(text) => {
                source = Some(text);
                (ChipKind::Advanced, None, None)
            }
            Open::Tag(tag) => (ChipKind::of(&tag), Some(tag), None),
            Open::Field(field, style, texts) => (
                ChipKind::of_field(&field.kind),
                Some(TagKind::Field {
                    field,
                    first_use: true,
                    style,
                }),
                texts,
            ),
        };
        let snippet = tag_editor::Snippet {
            placed: !matches!(target, Target::Option(_)),
            only_asked: !is_option && defined_here && is_silent,
            can_have_texts: *surface == self.body && !inside_text,
            fixed_kind: own
                .as_ref()
                .is_some_and(|n| texts.is_some() || self.has_condition_on(n, cx)),
            texts,
            optional,
            checkbox,
            rule,
            source,
            taken,
            fields,
        };
        let editor = cx.new(|cx| TagEditor::new(kind, existing.as_ref(), snippet, window, cx));
        let events = cx.subscribe_in(
            &editor,
            window,
            |this, _, event: &tag_editor::Event, window, cx| match event {
                tag_editor::Event::Submit => this.apply_panel(window, cx),
                tag_editor::Event::TextChanged(text) => {
                    this.adopt_options(cx);
                    this.refresh_text(text, cx)
                }
                tag_editor::Event::EditIn(text, range) => {
                    this.edit_tag(text, range.clone(), window, cx)
                }
                tag_editor::Event::AddTo(text, kind) => this.add_tag(text, *kind, window, cx),
            },
        );
        self.panels.push(PanelEdit {
            editor: editor.clone(),
            surface: surface.clone(),
            target,
            options: self.options.iter().map(|o| o.name.clone()).collect(),
            _events: events,
        });
        for text in editor.read(cx).texts_inputs() {
            let value = text.read(cx).value().to_string();
            let (packed, _) = body_edit::pack(&self.fields_outside(&text, cx), &value, 0);
            if packed != value {
                text.update(cx, |s, cx| s.set_value(packed, window, cx));
            }
            self.refresh_text(&text, cx);
        }
        TagEditor::focus(&editor, window, cx);
        cx.notify();
    }

    /// Whether a condition, or a field's texts, depend on the field `name`.
    fn has_condition_on(&self, name: &str, cx: &App) -> bool {
        self.every_text(cx).iter().any(|text| {
            tags_with(&[], text)
                .iter()
                .any(|t| matches!(&t.kind, TagKind::If(s) | TagKind::ElseIf(s) if reads(s, name)))
        })
    }

    /// The snippet's text in the language shown, and the fields' texts being edited.
    fn every_text(&self, cx: &App) -> Vec<String> {
        self.texts(cx)
            .iter()
            .map(|text| body_edit::unpack(&text.read(cx).value()))
            .collect()
    }

    /// Deleting the chip at one end of a condition takes the rest of its chips too; the text
    /// stays. Without this, the other end would be left behind and break the snippet.
    fn drop_lost_halves(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all = tags_with(&self.options, &self.body.read(cx).value());
        let count = all.iter().filter(|t| body_edit::is_block_tag(t)).count();
        let lost = !body_edit::orphans(&all).is_empty();
        if lost && self.whole_blocks.is_some_and(|before| count < before) {
            self.remove_orphans(window, cx);
            return;
        }
        self.whole_blocks = (!lost).then_some(count);
    }

    /// Removes condition tags without their counterpart, keeping the selection in place.
    fn remove_orphans(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all = tags_with(&self.options, &self.body.read(cx).value());
        let orphans = body_edit::orphans(&all);
        if !orphans.is_empty() {
            self.body.update(cx, |s, cx| {
                let mut selection = s.selected_range();
                // From the end, so the ranges before stay right.
                for range in orphans.into_iter().rev() {
                    let shift = |at: usize| {
                        if at >= range.end {
                            at - range.len()
                        } else {
                            at.min(range.start)
                        }
                    };
                    selection = shift(selection.start)..shift(selection.end);
                    s.set_selected_range(range, cx);
                    s.replace("", window, cx);
                }
                s.set_selected_range(selection, cx);
            });
        }
        let all = tags_with(&self.options, &self.body.read(cx).value());
        self.whole_blocks = Some(all.iter().filter(|t| body_edit::is_block_tag(t)).count());
        self.refresh_chips(cx);
    }

    /// Swaps two options in the order the form asks them.
    fn swap_options(&mut self, a: usize, b: usize, cx: &mut Context<Self>) {
        if a.max(b) < self.options.len() {
            self.options.swap(a, b);
            cx.notify();
        }
    }

    /// Removes the option `name`, after asking if something uses it.
    fn remove_option(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.option_used(&name, cx) {
            self.drop_option(&name, window, cx);
            return;
        }
        let label = self
            .options
            .iter()
            .find(|o| o.name == name)
            .map_or(name.clone(), |o| o.label().to_owned());
        let library = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (library, name) = (library.clone(), name.clone());
            alert
                .title(format!("Remove \"{label}\"?"))
                .description("Text that depends on it stays, and is then always inserted.")
                .ok_text("Remove")
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let _ = library.update(cx, |lib, cx| lib.drop_option(&name, window, cx));
                    true
                })
        });
    }

    fn drop_option(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let body = body_edit::unpack(&self.body.read(cx).value());
        let body = body_edit::without_option(&self.options, &body, name);
        self.options.retain(|o| o.name != name);
        self.panels.clear();
        self.show_body(&body, window, cx);
        cx.notify();
    }

    /// Whether the text uses the option `name`.
    fn option_used(&self, name: &str, cx: &App) -> bool {
        self.every_text(cx)
            .iter()
            .any(|text| uses_option(&self.options, text, name))
    }

    /// The highlighted text of `surface`, without line breaks at its ends.
    fn highlighted(&self, surface: &Entity<TextareaState>, cx: &App) -> Range<usize> {
        let text = surface.read(cx);
        body_edit::trim_selection(&text.value(), text.selected_range())
    }

    /// Inserts an option's answer into the text at the caret.
    fn insert_answer(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.body.clone();
        let selection = body.read(cx).selected_range();
        let fields = self.snippet_fields(cx);
        self.splice(
            &body,
            selection,
            &format!("{{{{{name}}}}}"),
            &fields,
            window,
            cx,
        );
        self.close_panel(cx);
    }

    /// Where the open panel's tag is now: the one with its source nearest to where it was.
    fn locate(&self, cx: &App) -> Option<Range<usize>> {
        let panel = self.panels.last()?;
        let (Target::Tag(range, source) | Target::Wrap(range, source)) = &panel.target else {
            return None;
        };
        let text = panel.surface.read(cx).value();
        if matches!(panel.target, Target::Wrap(..)) {
            return text
                .match_indices(source.as_str())
                .map(|(at, _)| at..at + source.len())
                .min_by_key(|r| r.start.abs_diff(range.start));
        }
        let items = body_edit::items(&text);
        nearest(&items, &text, range, source).map(|i| items[i].clone())
    }

    /// Closes the side panel's top editor. Options made for its texts go if they're unused.
    fn close_panel(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.panels.pop() {
            let used: Vec<bool> = self
                .options
                .iter()
                .map(|o| panel.options.contains(&o.name) || self.option_used(&o.name, cx))
                .collect();
            let mut used = used.into_iter();
            self.options.retain(|_| used.next().unwrap_or(true));
        }
        cx.notify();
    }

    /// The panel's edit is in the text: closes it, keeping the options it made.
    fn finish_panel(&mut self, cx: &mut Context<Self>) {
        self.panels.pop();
        self.refresh_chips(cx);
        cx.notify();
    }

    /// Puts the panel's tag into its text and closes the panel. Stays open if something is
    /// missing.
    fn apply_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.panels.last() else {
            return;
        };
        let (editor, surface) = (panel.editor.clone(), panel.surface.clone());
        let is_placed = matches!(panel.target, Target::Tag(..) | Target::Wrap(..));
        let Some(built) = editor.update(cx, |e, cx| e.build(cx)) else {
            return;
        };
        if is_placed && self.locate(cx).is_none() {
            log::warn!("edited tag is gone from the text");
            self.close_panel(cx);
            return;
        }
        match built {
            Built::Tag(tag) => {
                let range = self
                    .locate(cx)
                    .unwrap_or_else(|| surface.read(cx).selected_range());
                let fields = self.snippet_fields(cx);
                self.splice(&surface, range, &tag, &fields, window, cx);
            }
            Built::Optional { optional, checkbox } => {
                self.apply_optional(&surface, &optional, checkbox, window, cx)
            }
            Built::Field {
                field,
                style,
                texts,
                changes,
            } => self.apply_field(&surface, field, style, texts, &changes, window, cx),
        }
        self.finish_panel(cx);
        self.drop_unused(&editor, cx);
    }

    /// Puts optional text where the panel's tag stands, or around the highlighted text. The
    /// checkbox that decides about it becomes an option, or changes everywhere it's used.
    fn apply_optional(
        &mut self,
        surface: &Entity<TextareaState>,
        optional: &Optional,
        checkbox: Option<Field>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(checkbox) = checkbox {
            match self.options.iter_mut().find(|o| o.name == checkbox.name) {
                Some(option) => *option = checkbox,
                None => self.options.push(checkbox),
            }
        }
        let fields = self.snippet_fields(cx);
        let range = self.locate(cx).unwrap_or_else(|| {
            // Text that's highlighted but isn't part of the edit stays.
            let end = surface.read(cx).selected_range().end;
            end..end
        });
        let text = surface.read(cx).value().to_string();
        let block = optional.to_block(
            &body_edit::unpack(&text[..range.start]),
            &body_edit::unpack(&text[range.end..]),
        );
        self.splice(surface, range, &block, &fields, window, cx);
    }

    /// Removes the checkbox that decided about the optional text in `editor`, a closed panel's,
    /// if nothing uses it anymore.
    fn drop_unused(&mut self, editor: &Entity<TagEditor>, cx: &App) {
        let editor = editor.read(cx);
        if editor.kind() == ChipKind::If
            && let Some(name) = editor.field()
            && !self.option_used(name, cx)
        {
            self.options.retain(|o| o.name != name);
        }
    }

    /// Applies the side panel's field: what it asks, everywhere it's used, and what it
    /// inserts where the panel's tag stands.
    #[allow(clippy::too_many_arguments)]
    fn apply_field(
        &mut self,
        surface: &Entity<TextareaState>,
        mut field: Field,
        mut style: Style,
        texts: Option<Texts>,
        changes: &[(String, Option<String>)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.panels.last().map(|p| p.target.clone()) else {
            return;
        };
        let name = field.name.clone();
        let toggle = matches!(field.kind, FieldKind::Toggle { .. });
        let mut fields = self.snippet_fields(cx);
        let was = fields.iter().find(|f| f.name == name).cloned();
        let is_option = self.options.iter().any(|o| o.name == name);
        // The format at the definition is the field's; at another spot it's that spot's.
        if (is_option || self.answer_at_panel(surface, cx) == Some(false))
            && !matches!(target, Target::Option(_))
            && let FieldKind::Date { format } = &mut field.kind
            && let Some(FieldKind::Date { format: own }) = was.as_ref().map(|f| &f.kind)
            && format != own
        {
            style.format = Some(std::mem::replace(format, own.clone()));
        }
        let new_kind = was
            .as_ref()
            .is_some_and(|w| ChipKind::of_field(&w.kind) != ChipKind::of_field(&field.kind));
        let only_asked = !toggle && !field.insert;
        let becomes_option = !is_option && (texts.is_some() || only_asked);

        // An option isn't inserted where it's defined, as that's not in the text.
        let option = Field {
            insert: toggle,
            ..field.clone()
        };
        if let Some(existing) = self.options.iter_mut().find(|o| o.name == name) {
            *existing = option;
        } else if becomes_option {
            self.options.push(option);
        }
        if !changes.is_empty() {
            self.edit_texts(
                |text| body_edit::rename_choices(text, &name, changes),
                window,
                cx,
            );
        }
        match fields.iter_mut().find(|f| f.name == name) {
            Some(existing) => *existing = field.clone(),
            None => fields.push(field.clone()),
        }

        let range = self
            .locate(cx)
            .unwrap_or_else(|| surface.read(cx).selected_range());
        let text = surface.read(cx).value().to_string();
        let answer_here = self.answer_at_panel(surface, cx);
        let use_here = TagKind::Field {
            field: field.clone(),
            first_use: false,
            style: style.clone(),
        };
        let tag = if let Target::Option(_) = target {
            None
        } else if let Some(texts) = texts {
            let (before, after) = (
                body_edit::unpack(&text[..range.start]),
                body_edit::unpack(&text[range.end..]),
            );
            Some(texts.to_block(&name, &before, &after))
        } else if only_asked && (is_option || becomes_option) {
            (is_tag(&target)).then(String::new)
        } else if is_option {
            Some(use_here.to_tag())
        } else if was.is_none() || answer_here == Some(true) {
            Some(field.to_tag_with(&style))
        } else {
            self.redefine(&field, window, cx);
            Some(use_here.to_tag())
        };
        if let Some(tag) = tag {
            // Redefining it may have moved the tag.
            let range = self.locate(cx).unwrap_or(range);
            self.splice(surface, range, &tag, &fields, window, cx);
        }
        // What's left of its definition in the texts, now that it's an option; the texts of
        // removed choices; and styles that don't suit another type.
        if becomes_option || new_kind || !changes.is_empty() {
            let options = self.options.clone();
            self.edit_texts(
                |text| {
                    let text = if becomes_option {
                        body_edit::without_silent_definition(text, &name)
                    } else {
                        text.to_owned()
                    };
                    settle(&body_edit::drop_removed(&text), &options, &[])
                },
                window,
                cx,
            );
            // A removed text may have defined a field that's used later.
            let body = self.body.clone();
            let text = body_edit::unpack(&body.read(cx).value());
            let settled = settle(&text, &options, &fields);
            if settled != text {
                self.commit(&body, &settled, None, window, cx);
            }
        }
    }

    /// Whether the panel's tag is a field's answer (and not its texts), and defines the field.
    fn answer_at_panel(&self, surface: &Entity<TextareaState>, cx: &App) -> Option<bool> {
        let range = self.locate(cx)?;
        let text = surface.read(cx).value();
        tags_with(&self.fields_outside(surface, cx), &text)
            .into_iter()
            .find_map(|t| match t.kind {
                TagKind::Field { first_use, .. } if t.range == range => Some(first_use),
                _ => None,
            })
    }

    /// Changes the definition of a field that's in another place than the panel's tag.
    fn redefine(&mut self, field: &Field, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let find = |only_defined: bool, texts: &[Entity<TextareaState>], cx: &App| {
            texts
                .iter()
                .find(|t| {
                    body_edit::definitions(&t.read(cx).value())
                        .iter()
                        .any(|(f, defined)| f.name == field.name && (*defined || !only_defined))
                })
                .cloned()
        };
        let place = find(true, &texts, cx)
            .or_else(|| find(false, std::slice::from_ref(&self.body), cx))
            .or_else(|| find(false, &texts, cx));
        if let Some(surface) = place {
            let text = body_edit::unpack(&surface.read(cx).value());
            let new = settle(&text, &self.options, std::slice::from_ref(field));
            self.commit(&surface, &new, None, window, cx);
        }
    }

    /// Removes the panel's tag, with its texts; `keep_text` leaves optional text in the
    /// snippet. An option that nothing uses then goes too.
    fn remove_panel_tag(&mut self, keep_text: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.panels.last() else {
            return;
        };
        if let Target::Option(name) = &panel.target {
            let name = name.clone();
            self.remove_option(name, window, cx);
            return;
        }
        let (surface, editor) = (panel.surface.clone(), panel.editor.clone());
        let Some(range) = self.locate(cx) else {
            self.close_panel(cx);
            return;
        };
        let kept = if keep_text {
            editor.read(cx).optional_text(cx)
        } else {
            String::new()
        };
        let fields = self.snippet_fields(cx);
        self.splice(&surface, range, &kept, &fields, window, cx);
        self.finish_panel(cx);
        if let Some(name) = editor.read(cx).field().map(str::to_owned)
            && !self.option_used(&name, cx)
        {
            self.options.retain(|o| o.name != name);
        }
    }

    /// The side panel: what can be added, and what the snippet has; or the tag being edited.
    fn panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let shell = v_flex()
            .w(em(PANEL_W))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme.border);
        let Some(panel) = self.panels.last() else {
            return shell.child(self.overview(cx)).into_any_element();
        };
        let editor = panel.editor.read(cx);
        let kind = editor.kind();
        let is_new = editor.is_new();
        let option = match &panel.target {
            Target::Option(name) => Some(name.clone()),
            _ => None,
        };
        let title = if is_new && kind != ChipKind::If {
            format!("New {}", kind.name().to_lowercase())
        } else {
            kind.name().to_owned()
        };
        let apply_label = match kind {
            _ if matches!(panel.target, Target::Tag(..) | Target::Option(_)) => "Apply",
            ChipKind::If => "Make optional",
            _ => "Insert",
        };
        // A dropdown or checkbox can stand in several places, with other texts in each.
        let again = editor
            .field()
            .filter(|n| self.panels.len() == 1 && self.options.iter().any(|o| o.name == *n))
            .filter(|_| matches!(kind, ChipKind::Select | ChipKind::Toggle | ChipKind::If))
            .map(str::to_owned);
        // The answer of something that's only asked.
        let answer = option
            .clone()
            .filter(|_| !matches!(kind, ChipKind::Toggle | ChipKind::Select));
        let is_removable = is_tag(&panel.target) || option.is_some();
        let keep_text = kind == ChipKind::If && is_tag(&panel.target);
        shell
            .child(panel_header(kind.icon(), title, cx))
            .child(
                div()
                    .id("panel-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4()
                    .child(panel.editor.clone())
                    .when_some(again, |d, name| {
                        d.child(
                            div().mt_4().child(
                                Button::new("insert-again")
                                    .small()
                                    .outline()
                                    .icon(AppIcon::TextCursorInput)
                                    .label("Use at the cursor too")
                                    .tooltip("Same question, with its own text there")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.edit_option(name.clone(), Target::New, window, cx)
                                    })),
                            ),
                        )
                    })
                    .when_some(answer, |d, name| {
                        d.child(
                            div().mt_4().child(
                                Button::new("insert-answer")
                                    .small()
                                    .outline()
                                    .icon(AppIcon::TextCursorInput)
                                    .label("Insert the answer at the cursor")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.insert_answer(&name, window, cx)
                                    })),
                            ),
                        )
                    }),
            )
            .child(panel_footer(is_removable, keep_text, apply_label, cx))
            .into_any_element()
    }

    /// The panel with nothing open: everything the snippet has, in one list. A click on a row
    /// edits it.
    fn overview(&self, cx: &mut Context<Self>) -> AnyElement {
        let body = self.body.read(cx).value().to_string();
        let all = tags_with(&self.options, &body);
        let has_cursor = all.iter().any(|t| t.kind == TagKind::Cursor);
        let library = cx.entity().downgrade();
        let add = Button::new("add-field")
            .ghost()
            .xsmall()
            .icon(AppIcon::Plus)
            .label("Add")
            .dropdown_menu(move |menu, _, _| {
                let library = library.clone();
                let taken = has_cursor.then_some(ChipKind::Cursor);
                tag_editor::kinds_menu(menu, taken, move |kind, window, cx| {
                    let _ = library.update(cx, |lib, cx| {
                        let body = lib.body.clone();
                        lib.add_tag(&body, kind, window, cx)
                    });
                })
            });
        let add_optional = Button::new("add-optional")
            .ghost()
            .xsmall()
            .icon(AppIcon::Plus)
            .label("Add")
            .on_click(cx.listener(|this, _, window, cx| this.make_optional(window, cx)));
        let (fields, optional, advanced) = self.rows_of(&body, &all, cx);
        v_flex()
            .id("overview")
            .size_full()
            .overflow_y_scroll()
            .px_3()
            .py_4()
            .gap_6()
            .child(group(
                "Fields",
                "What you fill in when inserting, and what's filled in for you, like today's \
                 date.",
                add,
                fields,
                cx,
            ))
            .child(group(
                "Optional text",
                "Highlight text to include it only when you tick a checkbox, or when a field \
                 has a certain answer.",
                add_optional,
                optional,
                cx,
            ))
            .when(!advanced.is_empty(), |d| {
                d.child(group(
                    "Advanced",
                    "Older formulas and combined conditions. They still work, but new ones can't be \
                     added here.",
                    div(),
                    advanced,
                    cx,
                ))
            })
            .into_any_element()
    }

    /// Opens the side panel to make the highlighted text optional, or to write some at the
    /// caret.
    fn make_optional(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.body.clone();
        let range = self.highlighted(&body, cx);
        let text = body.read(cx).value();
        let target = if !range.is_empty() && body_edit::is_plain(&text[range.clone()]) {
            let source = text[range.clone()].to_owned();
            Target::Wrap(range, source)
        } else {
            Target::New
        };
        self.open_panel(&body, Open::New(ChipKind::If), target, window, cx);
    }

    /// The button that floats at the highlighted text.
    fn highlight_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.selecting || !self.panels.is_empty() {
            return None;
        }
        let range = self.highlighted(&self.body, cx);
        let body = self.body.read(cx);
        // Text that depends on something can't hold more of it.
        if range.is_empty() || !body_edit::is_plain(&body.value()[range.clone()]) {
            return None;
        }
        let visible = body.input_bounds();
        let start = body.range_to_bounds(&(range.start..range.start))?;
        if start.top() < visible.top() || start.bottom() > visible.bottom() {
            return None;
        }
        // Above the text, or below it if there's no room.
        let (anchor, y) = if start.top() - visible.top() > px(28.) {
            (Anchor::BottomLeft, start.top() - px(4.))
        } else {
            let end = body.range_to_bounds(&(range.end..range.end))?;
            (Anchor::TopLeft, end.bottom() + px(4.))
        };
        let theme = cx.theme();
        Some(
            deferred(
                anchored()
                    .position(point(start.left(), y))
                    .anchor(anchor)
                    .snap_to_window_with_margin(px(8.))
                    .child(
                        div()
                            .occlude()
                            .p_0p5()
                            .rounded_md()
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.popover)
                            .shadow_md()
                            .child(
                                Button::new("make-optional")
                                    .ghost()
                                    .small()
                                    .icon(AppIcon::GitBranch)
                                    .label("Make optional")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.make_optional(window, cx)
                                    })),
                            ),
                    ),
            )
            .into_any_element(),
        )
    }

    /// The rows for the fields: the options in the form's order, then everything else in the
    /// order of the text. Then those for the optional text, and for formulas and conditions
    /// that are edited as source. Everything is listed once.
    fn rows_of(
        &self,
        body: &str,
        all: &[Tag],
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, Vec<AnyElement>, Vec<AnyElement>) {
        let theme = cx.theme().clone();
        let is_toggle = |f: &Field| matches!(f.kind, FieldKind::Toggle { .. });
        let fields = chips::fields(&self.options, all);
        let outermost = body_edit::outermost(&self.options, body);
        let (with_texts, complex): (Vec<_>, Vec<_>) = placed(&self.options, body)
            .into_iter()
            .filter(|p| outermost.contains(&p.range))
            .partition(|p| body_edit::is_simple(&p.inserts, &fields));
        let mut advanced: Vec<AnyElement> = Vec::new();
        let mut rows: Vec<AnyElement> = Vec::new();
        let mut optional: Vec<AnyElement> = Vec::new();
        for (i, option) in self.options.iter().enumerate() {
            let kind = ChipKind::of_field(&option.kind);
            let name = option.name.clone();
            // The ones before and after it in the same list.
            let same_list = |j: &usize| is_toggle(&self.options[*j]) == is_toggle(option);
            let before = (0..i).rev().find(same_list);
            let after = (i + 1..self.options.len()).find(same_list);
            let list = if is_toggle(option) {
                &mut optional
            } else {
                &mut rows
            };
            let places: Vec<(Range<usize>, String)> = with_texts
                .iter()
                .filter_map(|p| match &p.inserts {
                    Inserts::Texts(field, texts) if *field == name => {
                        Some((p.range.clone(), chips::describe_texts(texts)))
                    }
                    Inserts::Optional(o)
                        if body_edit::checkbox_of(o, &self.options)
                            .is_some_and(|c| c.name == name) =>
                    {
                        Some((p.range.clone(), chips::optional_excerpt(o, &fields)))
                    }
                    _ => None,
                })
                .collect();
            let used = self.option_used(&option.name, cx);
            let hover = SharedString::from(format!("option-{i}"));
            let arrow = |id: &'static str, icon: IconName, up: bool, other: Option<usize>| {
                Button::new((id, i))
                    .ghost()
                    .xsmall()
                    .icon(icon)
                    .disabled(other.is_none())
                    .tooltip(if up { "Ask earlier" } else { "Ask later" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(other) = other {
                            this.swap_options(i, other, cx)
                        }
                    }))
            };
            // With one place, the row is that place.
            let single = match places.as_slice() {
                [place] => Some(place.clone()),
                _ => None,
            };
            list.push(
                list_row(
                    ("option", i),
                    kind.icon(),
                    option.label().to_owned(),
                    &theme,
                )
                .group(hover.clone())
                .when_some(single.clone(), |d, (_, about)| {
                    d.child(row_detail(about, theme.muted_foreground))
                })
                // It isn't asked until something depends on it.
                .when(!used, |d| {
                    d.child(row_detail("Not used".to_owned(), theme.warning))
                })
                .when(before.or(after).is_some(), |d| {
                    d.child(
                        h_flex()
                            .flex_none()
                            .invisible()
                            .group_hover(hover, |s| s.visible())
                            .child(arrow("option-up", IconName::ChevronUp, true, before))
                            .child(arrow("option-down", IconName::ChevronDown, false, after)),
                    )
                })
                .on_click(cx.listener(move |this, _, window, cx| match &single {
                    Some((range, _)) => {
                        let body = this.body.clone();
                        this.edit_tag(&body, range.clone(), window, cx)
                    }
                    None => {
                        let target = Target::Option(name.clone());
                        this.edit_option(name.clone(), target, window, cx)
                    }
                }))
                .into_any_element(),
            );
            if places.len() > 1 {
                for (range, about) in places {
                    list.push(
                        h_flex()
                            .id(("place", range.start))
                            .min_h(em(26.))
                            .ml(px(24.))
                            .px_2()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|d| d.bg(theme.accent))
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(div().flex_1().min_w_0().truncate().child(about))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let body = this.body.clone();
                                this.edit_tag(&body, range.clone(), window, cx)
                            }))
                            .into_any_element(),
                    );
                }
            }
        }
        let is_option = |name: &str| self.options.iter().any(|o| o.name == name);
        for (i, tag) in all.iter().enumerate() {
            let shown = match &tag.kind {
                TagKind::Field { first_use, .. } => *first_use,
                TagKind::If(_) => {
                    let starts_here = |p: &&Placed| p.range.start == tag.range.start;
                    if let Some(block) = complex.iter().find(starts_here) {
                        advanced.push(self.source_row(i, body, block.range.clone(), cx));
                    } else if let Some(block) = with_texts.iter().find(starts_here) {
                        let listed = match &block.inserts {
                            Inserts::Texts(name, _) => is_option(name),
                            Inserts::Optional(o) => {
                                body_edit::checkbox_of(o, &self.options).is_some()
                            }
                        };
                        // The others are listed with their option.
                        if !listed {
                            let (kind, label) =
                                chips::block_label(&block.inserts, &self.options, &fields);
                            let list = match kind {
                                ChipKind::If => &mut optional,
                                _ => &mut rows,
                            };
                            list.push(self.tag_row(i, kind.icon(), label, block.range.clone(), cx));
                        }
                    }
                    false
                }
                TagKind::Formula(_) => {
                    // One inside a condition is edited with it.
                    let inside =
                        |o: &Range<usize>| o.start <= tag.range.start && tag.range.end <= o.end;
                    if !outermost.iter().any(inside) {
                        advanced.push(self.source_row(i, body, tag.range.clone(), cx));
                    }
                    false
                }
                TagKind::ElseIf(_) | TagKind::Else | TagKind::EndIf => false,
                _ => true,
            };
            if shown {
                let icon = ChipKind::of(&tag.kind).icon();
                let label = chips::chip_label(&tag.kind);
                rows.push(self.tag_row(i, icon, label, tag.range.clone(), cx));
            }
        }
        (rows, optional, advanced)
    }

    /// A row for a formula or condition that's edited as source.
    fn source_row(
        &self,
        index: usize,
        body: &str,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = chips::describe_source(&body[range.clone()]);
        self.tag_row(index, ChipKind::Advanced.icon(), label, range, cx)
    }

    /// A row for a tag in the text.
    fn tag_row(
        &self,
        index: usize,
        icon: AppIcon,
        label: String,
        range: Range<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        list_row(("tag", index), icon, label, theme)
            .on_click(cx.listener(move |this, _, window, cx| {
                let body = this.body.clone();
                this.edit_tag(&body, range.clone(), window, cx)
            }))
            .into_any_element()
    }

    /// The snippet in each language as edited: the one shown comes from the editor.
    fn draft_versions(&self, cx: &App) -> Vec<Version> {
        let mut versions = self.versions.clone();
        if let Some(v) = versions.get_mut(self.active) {
            v.body = body_edit::unpack(&self.body.read(cx).value());
            v.options = self.options.clone();
        }
        versions
    }

    /// Shows the snippet in language `index` in the editor.
    fn switch_version(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.versions.len() || index == self.active {
            return;
        }
        while !self.panels.is_empty() {
            self.close_panel(cx);
        }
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
        // Without the options of a panel that's still open.
        while !self.panels.is_empty() {
            self.close_panel(cx);
        }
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

    /// Back a step: out of the side panel, the settings, the snippet, the search, the folder.
    fn close_snippet(&mut self, _: &CloseSnippet, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Settings {
            self.open_page(Page::Snippets, window, cx);
        } else if !self.panels.is_empty() {
            self.close_panel(cx);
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

    /// Whether the snippet `id` is open with changes that aren't saved, or a field open in the
    /// side panel.
    pub fn is_editing(&self, id: Id, cx: &App) -> bool {
        self.selected == Some(id) && (!self.panels.is_empty() || self.is_dirty(cx))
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

    /// Parse status, a preview with default values (no form yet, no clipboard), and the
    /// first formula problem in it.
    fn preview(&self, cx: &mut Context<Self>) -> (String, bool, Option<(String, Option<String>)>) {
        let body = body_edit::unpack(&self.body.read(cx).value());
        match parse_with(&self.options, &body) {
            Ok(template) => {
                let summary = match template.fields().len() {
                    0 => "Plain text".to_owned(),
                    1 => "1 field".to_owned(),
                    n => format!("{n} fields"),
                };
                let preview = yadda_win::local_now().map(|now| {
                    let ctx = RenderContext {
                        now,
                        clipboard: Some("‹clipboard›".into()),
                    };
                    let rendered = template.render(&Values::new(), &ctx);
                    (rendered.text, rendered.errors.into_iter().next())
                });
                (
                    summary,
                    false,
                    preview.filter(|(p, e)| !p.is_empty() || e.is_some()),
                )
            }
            Err(e) => {
                let (line, col) = e.line_col(&body);
                (format!("Line {line}, column {col}: {}", e.kind), true, None)
            }
        }
    }

    fn settings_page(&self) -> AnyElement {
        div()
            .track_focus(&self.settings_focus)
            .size_full()
            .child(self.settings.clone())
            .into_any_element()
    }

    /// The builder: the open snippet's title, toolbar, text and side panel.
    fn editor(&self, cx: &mut Context<Self>) -> AnyElement {
        let library = cx.entity().downgrade();
        let (summary, error, preview) = self.preview(cx);
        let folder_button = self.folder_button(cx);
        let language_tabs = self.language_tabs(cx);
        // The tabs have their own.
        let language_button = language_tabs.is_none().then(|| self.language_button(cx));
        let dirty = self.is_dirty(cx);
        let highlight_button = self.highlight_button(cx);
        let released = cx.listener(|this, _: &MouseUpEvent, _, cx| {
            this.selecting = false;
            cx.notify();
        });
        let released_outside = cx.listener(|this, _: &MouseUpEvent, _, cx| {
            this.selecting = false;
            cx.notify();
        });
        let pressed = cx.listener(|this, _: &MouseDownEvent, _, cx| {
            this.selecting = true;
            cx.notify();
        });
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
                    .child(summary),
            );
        let column = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px_6()
                    .pt_4()
                    .pb_4()
                    .capture_any_mouse_down(pressed)
                    .capture_any_mouse_up(released)
                    .on_mouse_up_out(MouseButton::Left, released_outside)
                    .children(highlight_button)
                    .child(
                        Textarea::new(&self.body)
                            .appearance(false)
                            .h_full()
                            .token(chips::render_token)
                            .on_token_click(move |event, window, cx| {
                                let range = event.range();
                                let _ = library.update(cx, |lib, cx| {
                                    let body = lib.body.clone();
                                    lib.edit_tag(&body, range, window, cx)
                                });
                            }),
                    ),
            )
            .when_some(preview, |d, (text, problem)| {
                d.child(
                    v_flex()
                        .px_9()
                        .pt_5()
                        .pb_7()
                        .gap_2p5()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.muted_foreground)
                                .child("Preview"),
                        )
                        .child(
                            div()
                                .id("preview")
                                .max_h(em(132.))
                                .overflow_y_scroll()
                                .text_sm()
                                .line_height(rems(1.5))
                                .text_color(theme.foreground.opacity(0.8))
                                .child(text),
                        )
                        .when_some(problem, |d, problem| {
                            d.child(
                                h_flex()
                                    .gap_1p5()
                                    .text_xs()
                                    .text_color(theme.danger)
                                    .child(Icon::new(IconName::TriangleAlert).xsmall())
                                    .child(problem),
                            )
                        }),
                )
            });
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
                    .child(self.panel(cx)),
            )
            .into_any_element()
    }
}

/// The side panel's list: a title with its Add button, then the rows or, without
/// any, a line on what belongs there.
fn group(
    title: &'static str,
    hint: &'static str,
    add: impl IntoElement,
    rows: Vec<AnyElement>,
    cx: &App,
) -> AnyElement {
    v_flex()
        .gap_1()
        .child(
            h_flex()
                .pl_2()
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(add.into_any_element()),
        )
        .map(|d| {
            if rows.is_empty() {
                d.child(div().px_2().child(tag_editor::hint_text(hint, cx)))
            } else {
                d.children(rows)
            }
        })
        .into_any_element()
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
    icon: AppIcon,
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
        .child(Icon::new(icon).small().text_color(theme.muted_foreground))
        .child(div().flex_1().min_w_0().truncate().text_sm().child(label))
}

/// The side panel's title, with a way back to the overview.
fn panel_header(
    icon: AppIcon,
    title: String,
    cx: &mut Context<Library>,
) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    h_flex()
        .h(em(48.))
        .flex_none()
        .px_3()
        .gap_2()
        .border_b_1()
        .border_color(theme.border.opacity(0.5))
        .child(
            Button::new("panel-back")
                .ghost()
                .small()
                .icon(IconName::ArrowLeft)
                .tooltip("Back")
                .on_click(cx.listener(|this, _, _, cx| this.close_panel(cx))),
        )
        .child(Icon::new(icon).small().text_color(theme.muted_foreground))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(title),
        )
}

/// The side panel's buttons: Remove and Keep text (if there's something to remove), Cancel
/// and `apply`.
fn panel_footer(
    remove: bool,
    keep_text: bool,
    apply: &'static str,
    cx: &mut Context<Library>,
) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    h_flex()
        .flex_none()
        .px_3()
        .py_2p5()
        .gap_1()
        .border_t_1()
        .border_color(theme.border.opacity(0.5))
        .when(remove, |d| {
            d.child(
                Button::new("panel-remove")
                    .ghost()
                    .small()
                    .icon(AppIcon::Trash)
                    .label("Remove")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.remove_panel_tag(false, window, cx)),
                    ),
            )
        })
        .when(keep_text, |d| {
            d.child(
                Button::new("panel-keep")
                    .ghost()
                    .small()
                    .label("Keep text")
                    .tooltip("Always include the text")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.remove_panel_tag(true, window, cx)),
                    ),
            )
        })
        .child(div().flex_1())
        .child(
            Button::new("panel-cancel")
                .ghost()
                .small()
                .label("Cancel")
                .on_click(cx.listener(|this, _, _, cx| this.close_panel(cx))),
        )
        .child(
            Button::new("panel-apply")
                .primary()
                .small()
                .label(apply)
                .on_click(cx.listener(|this, _, window, cx| this.apply_panel(window, cx))),
        )
}

impl Render for Library {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.page {
            Page::Snippets if self.selected.is_some() => self.editor(cx),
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
