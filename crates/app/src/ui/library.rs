//! The library: the snippet tree in a sidebar, and the editor or settings in a card.

use gpui::{
    AnyElement, App, Context, ElementId, Entity, FontWeight, HighlightStyle, KeyBinding,
    ScrollHandle, SharedString, Subscription, Window, actions, div, prelude::*, px, rems,
};
use gpui_component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_component::input::{
    InlineToken, Input, InputContent, InputEvent, InputState, TextDecoration, Textarea,
    TextareaState,
};
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenuItem};
use gpui_component::{
    ActiveTheme, Disableable, Icon, IconName, Sizable, Theme, WindowExt, h_flex, v_flex,
};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use snippets_core::{
    Context as RenderContext, Field, FieldKind, Tag, TagKind, Texts, Values, blocks, parse_with,
    placed, reads, settle, tags_with, uses_option,
};

use super::body_edit;
use super::chips::{self, ChipKind};
use super::icons::AppIcon;
use super::settings_view::SettingsView;
use super::tag_editor::{self, Built, TagEditor};
use crate::state::AppState;
use crate::store::{FolderRecord, SnippetRecord, Store, Version, same_language};

actions!(library, [CloseSnippet, SaveSnippet]);

const CONTEXT: &str = "Library";
/// Width of the editor's side panel.
const PANEL_W: f32 = 320.;
/// How many languages the translation dialog suggests.
const MAX_SUGGESTIONS: usize = 8;
/// Suggested when adding a translation, after the languages already used in the library.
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
    // Esc that an input doesn't use (or with nothing focused) closes the open snippet.
    cx.bind_keys([
        KeyBinding::new("escape", CloseSnippet, Some(CONTEXT)),
        KeyBinding::new("ctrl-s", SaveSnippet, Some(CONTEXT)),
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
    tree_scroll: ScrollHandle,
    selected: Option<u64>,
    /// The open snippet's folder as edited; saved with the name and body.
    draft_folder: Option<u64>,
    filter: Entity<InputState>,
    name: Entity<InputState>,
    body: Entity<TextareaState>,
    /// The open snippet's options, as edited. Its languages share them.
    options: Vec<Field>,
    /// What's open in the side panel, instead of the overview. Each after the first edits
    /// something in a text of the one before it.
    panels: Vec<PanelEdit>,
    /// Whether every condition had its start and end after the last change, and how many
    /// such tags there were: tells a deleted half from one still being typed.
    whole_blocks: Option<usize>,
    /// The open snippet's text in each language, as edited; the one at `active` is in `body`.
    versions: Vec<Version>,
    active: usize,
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
    /// A new checkbox around this text: its range and source when the panel opened.
    Wrap(Range<usize>, String),
    /// A tag in the text, or a field with its texts: its range and source when the panel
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
    /// Something new. A condition can start with a field.
    New(ChipKind, Option<String>),
    Tag(TagKind),
    /// A field, and its texts if it inserts those.
    Field(Field, Option<Texts>),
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

fn unpacked(texts: Texts) -> Texts {
    match texts {
        Texts::Checkbox { on, off } => Texts::Checkbox {
            on: body_edit::unpack(&on),
            off: body_edit::unpack(&off),
        },
        Texts::Dropdown { choices, other } => Texts::Dropdown {
            choices: choices
                .into_iter()
                .map(|(name, text)| (name, body_edit::unpack(&text)))
                .collect(),
            other: body_edit::unpack(&other),
        },
    }
}

impl Library {
    pub fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = cx.global::<AppState>().store.clone();
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Search snippets"));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Untitled"));
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Write your snippet. Add fields from the panel, or highlight text to make it optional.")
        });
        let subscriptions = vec![
            cx.observe(&store, |this, _, cx| {
                // The tints follow the theme.
                this.refresh_chips(cx);
                cx.notify();
            }),
            cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            // "Make optional" depends on what's highlighted.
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
            tree_scroll: ScrollHandle::new(),
            selected: None,
            draft_folder: None,
            filter,
            name,
            body,
            options: Vec::new(),
            panels: Vec::new(),
            whole_blocks: Some(0),
            versions: Vec::new(),
            active: 0,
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
        // Opens on the empty state; nothing is being edited until the user picks a snippet.
        library.select(None, window, cx);
        library
    }

    pub fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.open_page(page, cx);
    }

    fn select(&mut self, id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = id;
        let record = id.and_then(|id| self.store.read(cx).get(id).cloned());
        self.versions = record.as_ref().map_or_else(
            || {
                vec![Version {
                    language: None,
                    body: String::new(),
                }]
            },
            SnippetRecord::versions,
        );
        self.active = 0;
        self.options = record
            .as_ref()
            .map(SnippetRecord::option_fields)
            .unwrap_or_default();
        let (name, body, folder) =
            record.map_or_else(Default::default, |r| (r.name, r.body, r.folder));
        self.draft_folder = folder;
        self.panels.clear();
        self.name.update(cx, |s, cx| s.set_value(name, window, cx));
        self.show_body(&body, window, cx);
        cx.notify();
    }

    /// Puts `body` (the snippet's own text) in the editor.
    fn show_body(&mut self, body: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (text, _) = body_edit::pack(&self.options, body, 0);
        self.body.update(cx, |s, cx| s.set_value(text, window, cx));
        self.refresh_chips(cx);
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
            // A field with its texts is one chip; what's inside isn't shown here.
            let mut chips_at: Vec<Range<usize>> = Vec::new();
            let outer = body_edit::outermost(&options, &text);
            for (i, p) in placed(&options, &text).into_iter().enumerate() {
                if !outer.contains(&p.range) {
                    continue;
                }
                let kind = match p.texts {
                    Texts::Checkbox { .. } => ChipKind::Toggle,
                    Texts::Dropdown { .. } => ChipKind::Select,
                };
                let token = InlineToken::new(chips::kind_id(kind, i), &text[p.range.clone()])
                    .with_label(chips::texts_label(&p.field, &unpacked(p.texts), &fields));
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
                    .with_label(chips::label(&tag.kind, &fields));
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

    /// Applies `edit` to every text of the snippet, in every language.
    fn edit_everywhere(
        &mut self,
        edit: impl Fn(&str) -> String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (i, version) in self.versions.iter_mut().enumerate() {
            if i != self.active {
                version.body = edit(&version.body);
            }
        }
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
        let target = Target::Tag(range.clone(), source);
        // Its texts are read from the snippet's own text.
        let start = body_edit::unpack(&text[..range.start]).len();
        let found = placed(&options, &text)
            .iter()
            .any(|p| p.range == range)
            .then(|| placed(&options, &body_edit::unpack(&text)))
            .and_then(|all| all.into_iter().find(|p| p.range.start == start));
        if let Some(found) = found {
            let Some(field) = self
                .snippet_fields(cx)
                .into_iter()
                .find(|f| f.name == found.field)
            else {
                return;
            };
            self.open_panel(
                surface,
                Open::Field(field, Some(found.texts)),
                target,
                window,
                cx,
            );
            return;
        }
        let all = tags_with(&options, &text);
        let Some(clicked) = all.iter().position(|t| t.range == range) else {
            return;
        };
        match &all[clicked].kind {
            TagKind::Field { field, .. } => {
                let field = field.clone();
                self.open_panel(surface, Open::Field(field, None), target, window, cx);
            }
            // The parts of a condition are edited at its start, except an "otherwise if",
            // which has its own rules.
            TagKind::Else | TagKind::EndIf => {
                if let Some(open) = body_edit::block_of(&all, clicked).and_then(|b| all.get(b.open))
                {
                    let target =
                        Target::Tag(open.range.clone(), text[open.range.clone()].to_owned());
                    self.open_panel(surface, Open::Tag(open.kind.clone()), target, window, cx);
                }
            }
            kind => self.open_panel(surface, Open::Tag(kind.clone()), target, window, cx),
        }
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
            self.open_panel(&body, Open::Field(field, None), target, window, cx);
        }
    }

    /// Adds something to `surface` at its caret. What has settings opens in the side panel. A
    /// new checkbox takes the highlighted text as what it inserts.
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
            ChipKind::Toggle => {
                let range = self.highlighted(surface, cx);
                let text = surface.read(cx).value();
                let all = tags_with(&self.fields_outside(surface, cx), &text);
                let source = text[range.clone()].to_owned();
                let target = if !source.is_empty() && body_edit::is_balanced(&all, &range) {
                    Target::Wrap(range, source)
                } else {
                    Target::New
                };
                self.open_panel(surface, Open::New(kind, None), target, window, cx);
                return;
            }
            _ => {
                self.open_panel(surface, Open::New(kind, None), Target::New, window, cx);
                return;
            }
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
            Open::Field(field, _) => Some(field.name.clone()),
            _ => None,
        };
        let others = |names: Vec<String>| -> Vec<String> {
            names
                .into_iter()
                .filter(|n| Some(n) != own.as_ref())
                .collect()
        };
        let names = |fields: &[Field]| fields.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        let mut everywhere = self.names_everywhere(cx);
        everywhere.extend(names(&fields));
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
        let start = match &open {
            Open::New(_, start) => start.clone(),
            _ => None,
        };
        let (kind, existing, mut texts) = match open {
            Open::New(kind, _) => (kind, None, None),
            Open::Tag(tag) => (ChipKind::of(&tag), Some(tag), None),
            Open::Field(field, texts) => (
                ChipKind::of_field(&field.kind),
                Some(TagKind::Field {
                    field,
                    first_use: true,
                    format: None,
                }),
                texts,
            ),
        };
        if let Target::Wrap(_, source) = &target {
            texts = Some(Texts::Checkbox {
                on: body_edit::unpack(source),
                off: String::new(),
            });
        }
        let snippet = tag_editor::Snippet {
            placed: !matches!(target, Target::Option(_)),
            can_only_ask: !is_option && (own.is_none() || defined_here),
            fixed_kind: own
                .as_ref()
                .is_some_and(|n| texts.is_some() || self.has_condition_on(n, cx)),
            texts,
            taken: others(names(&fields)),
            taken_anywhere: others(everywhere),
            start,
            fields,
        };
        let editor = cx.new(|cx| TagEditor::new(kind, existing.as_ref(), snippet, window, cx));
        let events = cx.subscribe_in(
            &editor,
            window,
            |this, _, event: &tag_editor::Event, window, cx| match event {
                tag_editor::Event::Submit => this.apply_panel(window, cx),
                tag_editor::Event::TextChanged(text) => this.refresh_text(text, cx),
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

    /// Whether a condition, or a field's texts, depend on the field `name` in any language.
    fn has_condition_on(&self, name: &str, cx: &App) -> bool {
        self.every_text(cx).iter().any(|text| {
            tags_with(&[], text)
                .iter()
                .any(|t| matches!(&t.kind, TagKind::If(s) | TagKind::ElseIf(s) if reads(s, name)))
        })
    }

    /// The snippet's text in every language, and the fields' texts being edited.
    fn every_text(&self, cx: &App) -> Vec<String> {
        let mut texts: Vec<String> = self
            .draft_versions(cx)
            .into_iter()
            .map(|v| v.body)
            .collect();
        for panel in &self.panels {
            for text in panel.editor.read(cx).texts_inputs() {
                texts.push(body_edit::unpack(&text.read(cx).value()));
            }
        }
        texts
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

    /// The options' names, and those of the fields in the text of every language.
    fn names_everywhere(&self, cx: &App) -> Vec<String> {
        let mut names: Vec<String> = self.options.iter().map(|o| o.name.clone()).collect();
        for version in self.draft_versions(cx) {
            let all = tags_with(&[], &version.body);
            names.extend(chips::fields(&[], &all).into_iter().map(|f| f.name));
        }
        names
    }

    /// Whether another language's text defines the field `name` itself, other than as `field`,
    /// so it can't become an option they share.
    fn defined_differently(&self, name: &str, field: Option<&Field>) -> bool {
        self.versions
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != self.active)
            .flat_map(|(_, v)| body_edit::definitions(&v.body))
            .any(|(f, _)| f.name == name && field.is_none_or(|field| f.kind != field.kind))
    }

    fn move_option(&mut self, index: usize, up: bool, cx: &mut Context<Self>) {
        let other = if up {
            index.checked_sub(1)
        } else {
            Some(index + 1)
        };
        if let Some(other) = other
            && index.max(other) < self.options.len()
        {
            self.options.swap(index, other);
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
        let mut versions = self.draft_versions(cx);
        for version in &mut versions {
            version.body = body_edit::without_option(&self.options, &version.body, name);
        }
        self.options.retain(|o| o.name != name);
        let body = versions
            .get(self.active)
            .map(|v| v.body.clone())
            .unwrap_or_default();
        self.versions = versions;
        self.panels.clear();
        self.show_body(&body, window, cx);
        cx.notify();
    }

    /// Whether the text uses the option `name`, in any language.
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

    /// Puts a condition around the highlighted text of `surface`. Returns what's wrong, if
    /// anything.
    fn wrap_highlighted(
        &mut self,
        surface: &Entity<TextareaState>,
        source: String,
        with_else: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        if *surface == self.body {
            self.remove_orphans(window, cx);
        }
        let text = surface.read(cx).value().to_string();
        let range = self.highlighted(surface, cx);
        let all = tags_with(&self.fields_outside(surface, cx), &text);
        if !body_edit::is_balanced(&all, &range) {
            return Err(
                "This cuts another condition in half. Highlight all of it, or text inside it.",
            );
        }
        let open = TagKind::If(source).to_tag();
        let inner = body_edit::unpack(&text[range.clone()]);
        let otherwise = if with_else {
            TagKind::Else.to_tag()
        } else {
            String::new()
        };
        let end = TagKind::EndIf.to_tag();
        // The caret goes where there's text to type: inside, if nothing was highlighted, or
        // in the "otherwise" part.
        let after = if inner.is_empty() {
            otherwise.len() + end.len()
        } else if with_else {
            end.len()
        } else {
            0
        };
        let (before, rest) = (
            body_edit::unpack(&text[..range.start]),
            body_edit::unpack(&text[range.end..]),
        );
        let new = format!("{before}{open}{inner}{otherwise}{end}{rest}");
        self.commit(surface, &new, Some(rest.len() + after), window, cx);
        Ok(())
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
            return (text.get(range.clone()) == Some(source.as_str())).then(|| range.clone());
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
        let is_tag = matches!(panel.target, Target::Tag(..));
        let Some(built) = editor.update(cx, |e, cx| e.build(cx)) else {
            return;
        };
        if is_tag && self.locate(cx).is_none() {
            log::warn!("edited tag is gone from the text");
            self.close_panel(cx);
            return;
        }
        let result = match built {
            Built::Tag(tag) => {
                let range = self
                    .locate(cx)
                    .unwrap_or_else(|| surface.read(cx).selected_range());
                let fields = self.snippet_fields(cx);
                self.splice(&surface, range, &tag, &fields, window, cx);
                Ok(())
            }
            Built::Condition { source, with_else } => match self.locate(cx) {
                Some(range) => {
                    let tag = if editor.read(cx).kind() == ChipKind::ElseIf {
                        TagKind::ElseIf(source)
                    } else {
                        TagKind::If(source)
                    };
                    let fields = self.snippet_fields(cx);
                    self.splice(&surface, range, &tag.to_tag(), &fields, window, cx);
                    Ok(())
                }
                None => self.wrap_highlighted(&surface, source, with_else, window, cx),
            },
            Built::Field {
                field,
                texts,
                changes,
            } => self.apply_field(&surface, field, texts, &changes, window, cx),
        };
        match result {
            Ok(()) => self.finish_panel(cx),
            Err(e) => editor.update(cx, |editor, cx| editor.show_error(e, cx)),
        }
    }

    /// Applies the side panel's field: what it asks, everywhere it's used, and what it
    /// inserts where the panel's tag stands. Returns what's wrong, if anything.
    fn apply_field(
        &mut self,
        surface: &Entity<TextareaState>,
        field: Field,
        texts: Option<Texts>,
        changes: &[(String, Option<String>)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        let Some(target) = self.panels.last().map(|p| p.target.clone()) else {
            return Ok(());
        };
        let name = field.name.clone();
        let toggle = matches!(field.kind, FieldKind::Toggle { .. });
        let mut fields = self.snippet_fields(cx);
        let was = fields.iter().find(|f| f.name == name).cloned();
        let is_option = self.options.iter().any(|o| o.name == name);
        // A checkbox tag that's inside a condition's text, still without texts of its own.
        let texts = texts.filter(|t| {
            is_option || !matches!(target, Target::Tag(..)) || !toggle || !t.is_empty()
        });
        let only_asked = !toggle && !field.insert;
        let becomes_option = !is_option
            && (texts.is_some() || (only_asked && !self.defined_differently(&name, None)));
        if becomes_option && self.defined_differently(&name, was.as_ref()) {
            return Err(
                "Another language has its own version of this field, so its texts can't be set.",
            );
        }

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
            self.edit_everywhere(
                |text| body_edit::rename_choices(text, &name, changes),
                window,
                cx,
            );
        }
        match fields.iter_mut().find(|f| f.name == name) {
            Some(existing) => *existing = field.clone(),
            None => fields.push(field.clone()),
        }

        let range = self.locate(cx).unwrap_or_else(|| {
            let selection = surface.read(cx).selected_range();
            // Text that's highlighted but isn't part of the edit stays.
            if toggle {
                selection.end..selection.end
            } else {
                selection
            }
        });
        let text = surface.read(cx).value().to_string();
        // Whether the panel's tag is the field's answer already, and defines the field.
        let answer_here = tags_with(&self.fields_outside(surface, cx), &text)
            .into_iter()
            .find_map(|t| match t.kind {
                TagKind::Field { first_use, .. } if t.range == range => Some(first_use),
                _ => None,
            });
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
            answer_here.is_none().then(|| format!("{{{{{name}}}}}"))
        } else if was.is_none() || answer_here == Some(true) {
            Some(field.to_tag())
        } else {
            self.redefine(&field, window, cx);
            None
        };
        if let Some(tag) = tag {
            self.splice(surface, range, &tag, &fields, window, cx);
        }
        // What's left of its definition in the texts, now that it's an option; and the texts
        // of removed choices.
        if becomes_option || !changes.is_empty() {
            let options = self.options.clone();
            self.edit_everywhere(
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
        Ok(())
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

    /// Removes the panel's tag. A condition goes with its other parts, keeping the text shown
    /// when it holds; a field goes with its texts, or `keep_text` leaves what a ticked
    /// checkbox inserts. An option that nothing uses then goes too.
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
        let text = surface.read(cx).value().to_string();
        let all = tags_with(&self.fields_outside(&surface, cx), &text);
        let block = all
            .iter()
            .position(|t| t.range == range && matches!(t.kind, TagKind::If(_)))
            .and_then(|i| body_edit::block_of(&all, i))
            .and_then(|block| body_edit::remove_block(&text, &all, &block));
        let (range, kept) = match block {
            Some((range, kept)) => (range, body_edit::unpack(&kept)),
            None if keep_text => (range, editor.read(cx).ticked_text(cx)),
            None => (range, String::new()),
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

    /// Adds an "otherwise if" or "otherwise" to the condition in the panel. An "otherwise
    /// if" opens next, to set its condition.
    fn add_branch(&mut self, otherwise: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(range), Some(panel)) = (self.locate(cx), self.panels.last()) else {
            return;
        };
        let surface = panel.surface.clone();
        let text = surface.read(cx).value().to_string();
        let all = tags_with(&self.fields_outside(&surface, cx), &text);
        let Some(block) = all
            .iter()
            .position(|t| t.range == range)
            .and_then(|i| body_edit::block_of(&all, i))
        else {
            return;
        };
        let Some((at, tag)) = body_edit::add_branch(&all, &block, otherwise) else {
            return;
        };
        let fields = self.snippet_fields(cx);
        self.splice(&surface, at..at, &tag, &fields, window, cx);
        self.finish_panel(cx);
        if !otherwise {
            self.edit_tag(&surface, at..at + tag.len(), window, cx);
        }
    }

    /// The side panel: what can be added, and what the snippet has; or the tag being edited.
    fn panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let shell = v_flex()
            .w(px(PANEL_W))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(theme.border.opacity(0.5));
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
        let title = if is_new {
            format!("New {}", kind.name().to_lowercase())
        } else {
            kind.name().to_owned()
        };
        let apply_label = match kind {
            _ if !is_new => "Apply",
            ChipKind::If => "Add",
            _ => "Insert",
        };
        // Checkboxes and dropdowns have their own texts instead.
        let condition_on = editor
            .field()
            .filter(|_| !matches!(kind, ChipKind::Toggle | ChipKind::Select))
            .filter(|_| self.panels.len() == 1)
            .map(str::to_owned);
        // A checkbox or dropdown can stand in several places, with other texts in each.
        let again = editor
            .field()
            .filter(|n| self.panels.len() == 1 && self.options.iter().any(|o| o.name == *n))
            .filter(|_| matches!(kind, ChipKind::Toggle | ChipKind::Select))
            .map(str::to_owned);
        let keep_text = kind == ChipKind::Toggle && is_tag(&panel.target) && !is_new;
        let new_condition = is_new && kind == ChipKind::If;
        let is_if = kind == ChipKind::If && !is_new;
        let is_removable = is_tag(&panel.target) || option.is_some();
        let remove_label = if is_if { "Remove condition" } else { "Remove" };
        shell
            .child(panel_header(kind.icon(), title, cx))
            .child(
                div()
                    .id("panel-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4()
                    .when(new_condition, |d| d.child(self.highlight_box(&panel.surface, cx)))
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
                    .when_some(option.filter(|_| condition_on.is_some()), |d, name| {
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
                    })
                    .when_some(condition_on, |d, name| {
                        d.child(
                            div().mt_4().child(
                                Button::new("condition-on")
                                    .small()
                                    .outline()
                                    .icon(AppIcon::GitBranch)
                                    .label("Use in a condition")
                                    .tooltip("Insert the highlighted text depending on this")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let body = this.body.clone();
                                        let open = Open::New(ChipKind::If, Some(name.clone()));
                                        this.open_panel(&body, open, Target::New, window, cx)
                                    })),
                            ),
                        )
                    })
                    .when(is_if, |d| {
                        d.child(
                            h_flex()
                                .mt_4()
                                .flex_wrap()
                                .gap_1()
                                .child(
                                    Button::new("add-elif")
                                        .small()
                                        .outline()
                                        .icon(AppIcon::Plus)
                                        .label("Otherwise if")
                                        .tooltip("Add another condition, tried when this one doesn't hold")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.add_branch(false, window, cx)
                                        })),
                                )
                                .child(
                                    Button::new("add-else")
                                        .small()
                                        .outline()
                                        .icon(AppIcon::Plus)
                                        .label("Otherwise")
                                        .tooltip("Add text for when no condition holds")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.add_branch(true, window, cx)
                                        })),
                                ),
                        )
                    }),
            )
            .child(panel_footer(
                is_removable.then_some(remove_label),
                keep_text,
                apply_label,
                cx,
            ))
            .into_any_element()
    }

    /// The text a new condition goes around.
    fn highlight_box(&self, surface: &Entity<TextareaState>, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let body = surface.read(cx).value();
        let all = tags_with(&self.fields_outside(surface, cx), &body);
        let range = self.highlighted(surface, cx);
        let text = body_edit::unpack(&body_edit::excerpt(
            &body,
            &all,
            &self.snippet_fields(cx),
            range,
        ));
        let boxed = div()
            .mb_5()
            .px_2p5()
            .py_2()
            .rounded_md()
            .text_sm()
            .line_clamp(4);
        if text.is_empty() {
            boxed
                .border_1()
                .border_dashed()
                .border_color(theme.border)
                .text_color(theme.muted_foreground)
                .child("Highlight the text it's about, or type it afterwards.")
        } else {
            boxed.bg(theme.magenta.opacity(0.07)).child(text)
        }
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
        let highlighted = !self.highlighted(&self.body, cx).is_empty();
        v_flex()
            .id("overview")
            .size_full()
            .overflow_y_scroll()
            .px_3()
            .py_4()
            .gap_4()
            .child(group(
                "Fields",
                "What you fill in when inserting, text that's optional, and what's filled in \
                 for you, like today's date.",
                add,
                self.rows_of(&body, &all, cx),
                cx,
            ))
            .child(
                div().px_2().child(
                    Button::new("make-optional")
                        .small()
                        .outline()
                        .icon(AppIcon::SquareCheck)
                        .label("Make optional")
                        .tooltip("Highlight text first. A checkbox then decides if it's inserted")
                        .disabled(!highlighted)
                        .on_click(cx.listener(|this, _, window, cx| {
                            let body = this.body.clone();
                            this.add_tag(&body, ChipKind::Toggle, window, cx)
                        })),
                ),
            )
            .into_any_element()
    }

    /// The options in the form's order, then everything else in the order of the text.
    fn rows_of(&self, body: &str, all: &[Tag], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let count = self.options.len();
        let fields = chips::fields(&self.options, all);
        let with_texts = placed(&self.options, body);
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, option) in self.options.iter().enumerate() {
            let kind = ChipKind::of_field(&option.kind);
            let name = option.name.clone();
            let places: Vec<(Range<usize>, String)> = with_texts
                .iter()
                .filter(|p| p.field == option.name)
                .map(|p| {
                    let texts = unpacked(p.texts.clone());
                    (p.range.clone(), chips::describe_texts(&texts, &fields))
                })
                .collect();
            let used = self.option_used(&option.name, cx);
            let hover = SharedString::from(format!("option-{i}"));
            let arrow = |id: &'static str, icon: IconName, up: bool, enabled: bool| {
                Button::new((id, i))
                    .ghost()
                    .xsmall()
                    .icon(icon)
                    .disabled(!enabled)
                    .tooltip(if up { "Ask earlier" } else { "Ask later" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.move_option(i, up, cx)
                    }))
            };
            // With one place, the row is that place.
            let single = match places.as_slice() {
                [place] => Some(place.clone()),
                _ => None,
            };
            rows.push(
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
                .when(count > 1, |d| {
                    d.child(
                        h_flex()
                            .flex_none()
                            .invisible()
                            .group_hover(hover, |s| s.visible())
                            .child(arrow("option-up", IconName::ChevronUp, true, i > 0))
                            .child(arrow(
                                "option-down",
                                IconName::ChevronDown,
                                false,
                                i + 1 < count,
                            )),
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
                    rows.push(
                        h_flex()
                            .id(("place", range.start))
                            .min_h(px(26.))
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
        for (i, tag) in all.iter().enumerate() {
            let shown = match &tag.kind {
                TagKind::Field { first_use, .. } => *first_use,
                TagKind::If(_) => {
                    // A field with its texts, whose field isn't an option.
                    match with_texts.iter().find(|p| p.range.start == tag.range.start) {
                        Some(p) if self.options.iter().any(|o| o.name == p.field) => false,
                        Some(p) => {
                            let kind = match p.texts {
                                Texts::Checkbox { .. } => ChipKind::Toggle,
                                Texts::Dropdown { .. } => ChipKind::Select,
                            };
                            let texts = unpacked(p.texts.clone());
                            let label = chips::texts_label(&p.field, &texts, &fields);
                            rows.push(self.tag_row(i, kind.icon(), label, p.range.clone(), cx));
                            false
                        }
                        None => true,
                    }
                }
                TagKind::ElseIf(_) | TagKind::Else | TagKind::EndIf => false,
                _ => true,
            };
            if shown {
                let icon = ChipKind::of(&tag.kind).icon();
                let label = chips::label(&tag.kind, &fields);
                rows.push(self.tag_row(i, icon, label, tag.range.clone(), cx));
            }
        }
        rows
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
        list_row(("tag", index), icon, label, cx.theme())
            .on_click(cx.listener(move |this, _, window, cx| {
                let body = this.body.clone();
                this.edit_tag(&body, range.clone(), window, cx)
            }))
            .into_any_element()
    }

    /// The text in each language as edited: the open one's body comes from the editor.
    fn draft_versions(&self, cx: &App) -> Vec<Version> {
        let mut versions = self.versions.clone();
        if let Some(v) = versions.get_mut(self.active) {
            v.body = body_edit::unpack(&self.body.read(cx).value());
        }
        versions
    }

    /// Shows the text in language `index` in the editor.
    fn switch_version(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.versions.len() || index == self.active {
            return;
        }
        self.versions = self.draft_versions(cx);
        self.active = index;
        let body = self.versions[index].body.clone();
        self.panels.clear();
        self.show_body(&body, window, cx);
        cx.notify();
    }

    /// Whether the dialog has to ask which language the text so far is in: it only matters
    /// once there's a second one.
    fn asks_source(&self) -> bool {
        self.versions.len() < 2 || self.versions.iter().any(|v| v.language.is_none())
    }

    /// Adds a translation and opens it. It starts as a copy of the text shown now, so the
    /// fields are there already. `source` is the language of the text so far, if asked.
    /// Returns what's wrong with the names, if anything.
    fn add_translation(
        &mut self,
        source: Option<String>,
        language: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if source.as_ref().is_some_and(String::is_empty) {
            return Err("Fill in the language this text is in.".into());
        }
        if language.is_empty() {
            return Err("Fill in the language to translate to.".into());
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
        let body = body_edit::unpack(&self.body.read(cx).value());
        versions.push(Version {
            language: Some(language),
            body,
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

    fn translation_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        let library = cx.entity().downgrade();
        let submit = {
            let (source, language, problem) = (source.clone(), language.clone(), problem.clone());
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
                let added = library.update(cx, |lib, cx| lib.add_translation(from, to, window, cx));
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
                        ("translate-to", i),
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
                        .child(label("Translate it to"))
                        .child(Input::new(&language))
                        .child(h_flex().pt_1().gap_1p5().flex_wrap().children(pills)),
                )
                .child(match problem.borrow().clone() {
                    Some(problem) => div().text_xs().text_color(theme.danger).child(problem),
                    None => div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("You start with a copy of the text to write over."),
                });
            let on_ok = submit.clone();
            let on_click = submit.clone();
            dialog
                .title("Add translation")
                .w(px(420.))
                .child(content)
                .on_ok(move |_, window, cx| on_ok(window, cx))
                .footer(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .justify_end()
                        .child(
                            Button::new("cancel-translation")
                                .ghost()
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("add-translation-ok")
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

    fn translation_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("add-translation")
            .ghost()
            .xsmall()
            .icon(AppIcon::Globe)
            .label("Add translation")
            .on_click(cx.listener(|this, _, window, cx| this.translation_dialog(window, cx)))
    }

    /// One tab per language, then "Add translation". Nothing for a snippet in one language.
    fn language_tabs(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.versions.len() < 2 {
            return None;
        }
        let theme = cx.theme().clone();
        let tabs = self.versions.iter().enumerate().map(|(i, version)| {
            let active = i == self.active;
            h_flex()
                .id(("language", i))
                .h(px(28.))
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
                .px_6()
                .pt_3()
                .gap_1()
                .flex_wrap()
                .children(tabs)
                .child(self.translation_button(cx))
                .into_any_element(),
        )
    }

    /// A new snippet goes at the top level; the user picks a folder for it explicitly.
    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_in(None, window, cx);
    }

    /// Back to the empty state: no snippet open.
    fn close_snippet(&mut self, _: &CloseSnippet, window: &mut Window, cx: &mut Context<Self>) {
        if !self.panels.is_empty() {
            self.close_panel(cx);
            return;
        }
        self.request_select(None, window, cx);
    }

    /// A new snippet in `folder`, once the open one's edits are saved or discarded.
    fn add_in(&mut self, folder: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_leave(
            move |lib, window, cx| lib.create_in(folder, window, cx),
            window,
            cx,
        );
    }

    fn create_in(&mut self, folder: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.store.update(cx, |s, cx| {
            s.add("New snippet".into(), String::new(), folder, cx)
        });
        self.page = Page::Snippets;
        self.filter.update(cx, |s, cx| s.set_value("", window, cx));
        self.select(Some(id), window, cx);
        self.scroll_to(id, cx);
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    fn selected_record(&self, cx: &App) -> Option<SnippetRecord> {
        self.selected
            .and_then(|id| self.store.read(cx).get(id).cloned())
    }

    fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_leave(
            |lib, window, cx| lib.duplicate_saved(window, cx),
            window,
            cx,
        );
    }

    /// Copies the open snippet as saved.
    fn duplicate_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(record) = self.selected_record(cx) else {
            return;
        };
        let id = self.store.update(cx, |s, cx| {
            let id = s.add(
                format!("{} (copy)", record.name),
                record.body.clone(),
                record.folder,
                cx,
            );
            s.set_content(id, record.options.clone(), record.versions(), cx);
            id
        });
        self.select(Some(id), window, cx);
        self.scroll_to(id, cx);
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected else {
            return;
        };
        // Select the neighbour that takes its place in the sidebar.
        let order: Vec<u64> = self
            .rows(cx)
            .into_iter()
            .filter_map(|r| match r {
                Row::Snippet { record, .. } => Some(record.id),
                Row::Folder { .. } => None,
            })
            .collect();
        let pos = order.iter().position(|&s| s == id);
        let next = pos.and_then(|p| {
            order
                .get(p + 1)
                .or_else(|| p.checked_sub(1).and_then(|p| order.get(p)))
                .copied()
        });
        self.store.update(cx, |s, cx| s.remove(id, cx));
        self.select(next, window, cx);
    }

    /// Puts the open snippet in `folder` (`None`: the top level) once saved.
    fn move_selected(&mut self, folder: Option<u64>, cx: &mut Context<Self>) {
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
                .map(|v| (v.language, v.body.replace('\r', "")))
                .collect::<Vec<_>>()
        };
        *self.name.read(cx).value() != *record.name
            || normalised(self.draft_versions(cx)) != normalised(record.versions())
            || self.options != record.option_fields()
            || folder != record.folder
    }

    /// Saves the open snippet's name, body and folder.
    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected else {
            return;
        };
        let name = self.name.read(cx).value().to_string();
        let versions = self.draft_versions(cx);
        let options = self.options.iter().map(Field::to_tag).collect();
        let folder = self.draft_folder;
        let moved = self.selected_record(cx).is_some_and(|r| r.folder != folder);
        self.store.update(cx, |s, cx| {
            s.set_name(id, name, cx);
            s.set_content(id, options, versions, cx);
            s.set_folder(id, folder, cx);
        });
        if moved {
            self.scroll_to(id, cx);
        }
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
            .all(|v| parse_with(&self.options, &v.body).is_ok())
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

    /// Opens another snippet (or none), asking about unsaved edits first.
    fn request_select(&mut self, id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        if id == self.selected {
            return;
        }
        self.confirm_leave(
            move |lib, window, cx| lib.select(id, window, cx),
            window,
            cx,
        );
    }

    /// Asks for a folder name: to rename `existing`, or to create a folder (and move the
    /// selected snippet into it, if `move_selected`).
    fn folder_dialog(
        &mut self,
        existing: Option<u64>,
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
        id: u64,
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
        let library = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let (store, library) = (store.clone(), library.clone());
            alert
                .title(format!("Delete \u{201c}{}\u{201d}?", folder.name))
                .description(match count {
                    1 => "Its snippet is deleted too.".to_owned(),
                    n => format!("Its {n} snippets are deleted too."),
                })
                .ok_text("Delete")
                .ok_variant(ButtonVariant::Danger)
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    store.update(cx, |s, cx| s.remove_folder(id, true, cx));
                    let _ = library.update(cx, |lib, cx| {
                        if lib.selected_record(cx).is_none() {
                            lib.select(None, window, cx);
                        }
                    });
                    true
                })
        });
    }

    /// Scrolls the tree so the snippet is visible, opening its folder if it's collapsed.
    /// Child 0 is the section header.
    fn scroll_to(&self, id: u64, cx: &mut Context<Self>) {
        let folder = self.store.read(cx).get(id).and_then(|s| s.folder);
        if let Some(folder) = folder {
            self.store
                .update(cx, |s, cx| s.set_collapsed(folder, false, cx));
        }
        let ix = self
            .rows(cx)
            .iter()
            .position(|r| matches!(r, Row::Snippet { record, .. } if record.id == id));
        if let Some(ix) = ix {
            self.tree_scroll.scroll_to_item(ix + 1);
        }
    }

    /// The sidebar's rows: folders (each followed by its snippets when open), then the
    /// snippets outside any folder. While searching, only matches show, folders opened.
    fn rows(&self, cx: &App) -> Vec<Row> {
        let filter = self.filter.read(cx).value().to_lowercase();
        let store = self.store.read(cx);
        let matches = |s: &&SnippetRecord| {
            filter.is_empty()
                || s.name.to_lowercase().contains(&filter)
                || s.body.to_lowercase().contains(&filter)
        };
        let in_folder = |folder: Option<u64>| {
            store
                .snippets()
                .iter()
                .filter(move |s| s.folder == folder)
                .filter(matches)
        };
        let mut rows = Vec::new();
        for folder in store.folders() {
            let children: Vec<&SnippetRecord> = in_folder(Some(folder.id)).collect();
            if !filter.is_empty() && children.is_empty() {
                continue;
            }
            let open = !filter.is_empty() || !folder.collapsed;
            rows.push(Row::Folder {
                folder: folder.clone(),
                count: children.len(),
                open,
            });
            if open {
                rows.extend(children.into_iter().map(|s| Row::Snippet {
                    record: s.clone(),
                    nested: true,
                }));
            }
        }
        rows.extend(in_folder(None).map(|s| Row::Snippet {
            record: s.clone(),
            nested: false,
        }));
        rows
    }

    fn open_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            cx.notify();
        }
    }

    /// Shows the selected snippet's folder; its menu moves the snippet.
    fn folder_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = self.store.read(cx);
        let current = self.draft_folder.filter(|f| store.folder(*f).is_some());
        let label = current
            .and_then(|id| store.folder(id))
            .map_or_else(|| "No folder".to_owned(), |f| f.name.clone());
        let folders: Vec<(u64, String)> = store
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
                let move_to = |folder: Option<u64>| {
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

    /// The snippet tree: collapsible folders, then snippets outside any folder.
    fn tree(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows = self.rows(cx);
        let total = self.store.read(cx).snippets().len();
        let shown = rows
            .iter()
            .filter(|r| matches!(r, Row::Snippet { .. }))
            .count();
        let theme = cx.theme().clone();
        let filtering = !self.filter.read(cx).value().is_empty();
        let dirty = if self.is_dirty(cx) {
            self.selected
        } else {
            None
        };
        let on_editor = self.page == Page::Snippets;

        let header = h_flex()
            .px_2()
            .pt_1()
            .pb_1p5()
            .flex_none()
            .justify_between()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(if filtering { "Results" } else { "All snippets" })
            .child(if filtering {
                format!("{shown} of {total}")
            } else {
                total.to_string()
            });

        let empty = rows.is_empty().then(|| {
            div()
                .px_2()
                .py_4()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(if filtering {
                    "Nothing matches your search"
                } else {
                    "No snippets yet"
                })
        });

        let rows: Vec<AnyElement> = rows
            .into_iter()
            .map(|row| match row {
                Row::Folder {
                    folder,
                    count,
                    open,
                } => self.folder_row(folder, count, open, filtering, &theme, cx),
                Row::Snippet { record, nested } => {
                    let selected = on_editor && self.selected == Some(record.id);
                    let unsaved = dirty == Some(record.id);
                    snippet_row(record, nested, selected, unsaved, &theme, cx)
                }
            })
            .collect();

        div()
            .id("snippet-tree")
            .track_scroll(&self.tree_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_3()
            .flex()
            .flex_col()
            .child(header)
            .children(empty)
            .children(rows)
    }

    fn folder_row(
        &self,
        folder: FolderRecord,
        count: usize,
        open: bool,
        filtering: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = folder.id;
        let library = cx.entity().downgrade();
        h_flex()
            .id(ElementId::NamedInteger("folder".into(), id))
            // Rows keep their height; the tree scrolls instead of squeezing them.
            .flex_none()
            .h(px(ROW_INNER_H))
            .my(px((ROW_H - ROW_INNER_H) / 2.))
            .px_2()
            .gap_2()
            .rounded_md()
            .cursor_pointer()
            .text_sm()
            .text_color(theme.sidebar_foreground)
            .hover(|st| st.bg(theme.sidebar_accent.opacity(0.5)))
            .child(
                Icon::new(if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .xsmall()
                .text_color(theme.muted_foreground),
            )
            .child(
                Icon::new(if open {
                    AppIcon::FolderOpen
                } else {
                    AppIcon::Folder
                })
                .small()
                .text_color(theme.muted_foreground),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(SharedString::from(folder.name)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(count.to_string()),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                // While searching, every folder with results is shown open.
                if !filtering {
                    this.store.update(cx, |s, cx| s.set_collapsed(id, open, cx));
                }
            }))
            .context_menu(move |menu, _, _| {
                let action = |f: fn(&mut Library, u64, &mut Window, &mut Context<Library>)| {
                    let library = library.clone();
                    move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                        let _ = library.update(cx, |lib, cx| f(lib, id, window, cx));
                    }
                };
                menu.item(
                    PopupMenuItem::new("New snippet here")
                        .icon(AppIcon::Plus)
                        .on_click(action(|lib, id, window, cx| {
                            lib.add_in(Some(id), window, cx)
                        })),
                )
                .item(
                    PopupMenuItem::new("Rename…").on_click(action(|lib, id, window, cx| {
                        lib.folder_dialog(Some(id), false, window, cx)
                    })),
                )
                .separator()
                .item(
                    PopupMenuItem::new("Delete folder, keep its snippets").on_click(action(
                        |lib, id, window, cx| lib.delete_folder(id, false, window, cx),
                    )),
                )
                .item(
                    PopupMenuItem::new("Delete folder and its snippets…")
                        .danger()
                        .on_click(action(|lib, id, window, cx| {
                            lib.delete_folder(id, true, window, cx)
                        })),
                )
            })
            .into_any_element()
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tree = self.tree(cx);
        let theme = cx.theme();
        let on_settings = self.page == Page::Settings;
        let settings_fg = if on_settings {
            theme.sidebar_accent_foreground
        } else {
            theme.sidebar_foreground
        };
        v_flex()
            .w(px(264.))
            .h_full()
            .flex_none()
            .child(
                h_flex()
                    .px_3()
                    .pt_1()
                    .pb_3()
                    .gap_1p5()
                    .child(
                        div().flex_1().child(
                            Input::new(&self.filter).cleanable(true).prefix(
                                Icon::new(AppIcon::Search)
                                    .small()
                                    .text_color(theme.muted_foreground),
                            ),
                        ),
                    )
                    .child(
                        Button::new("new-folder")
                            .icon(AppIcon::FolderPlus)
                            .ghost()
                            .tooltip("New folder")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.folder_dialog(None, false, window, cx)
                            })),
                    )
                    .child(
                        Button::new("new")
                            .icon(AppIcon::Plus)
                            .ghost()
                            .tooltip("New snippet")
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    ),
            )
            .child(tree)
            .child(
                div().p_3().child(
                    h_flex()
                        .id("nav-settings")
                        .h(px(34.))
                        .px_2()
                        .gap_2p5()
                        .rounded_md()
                        .cursor_pointer()
                        .text_sm()
                        .text_color(settings_fg)
                        .when(on_settings, |d| d.bg(theme.sidebar_accent))
                        .when(!on_settings, |d| {
                            d.hover(|st| st.bg(theme.sidebar_accent.opacity(0.5)))
                        })
                        .child(Icon::new(AppIcon::Settings).small().text_color(settings_fg))
                        .child("Settings")
                        .on_click(cx.listener(|this, _, _, cx| this.open_page(Page::Settings, cx))),
                ),
            )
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
                let preview = snippets_win::local_now().map(|now| {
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

    fn editor(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.selected.is_none() {
            let theme = cx.theme();
            let hotkey = self.store.read(cx).settings().hotkey().to_string();
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_4()
                .child(
                    Icon::new(AppIcon::TextCursorInput)
                        .large()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    v_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .child("No snippet selected"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(format!("Press {hotkey} anywhere to search and insert.")),
                        ),
                )
                .child(
                    Button::new("new-empty")
                        .icon(AppIcon::Plus)
                        .label("New snippet")
                        .outline()
                        .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                )
                .into_any_element();
        }

        let library = cx.entity().downgrade();
        let (summary, error, preview) = self.preview(cx);
        let folder_button = self.folder_button(cx);
        let language_tabs = self.language_tabs(cx);
        // Next to the folder until there are tabs, which have their own.
        let translation_button = language_tabs.is_none().then(|| self.translation_button(cx));
        let dirty = self.is_dirty(cx);
        let theme = cx.theme();
        let status_color = if error {
            theme.danger
        } else {
            theme.muted_foreground
        };
        let column = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                h_flex()
                    .px_6()
                    .pt_6()
                    .gap_2()
                    .items_start()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(Input::new(&self.name).appearance(false).large()),
                            )
                            .child(
                                h_flex()
                                    .pl_1()
                                    .gap_2()
                                    .child(folder_button)
                                    .children(translation_button)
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
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .when(dirty, |d| {
                                d.child(
                                    Button::new("discard")
                                        .ghost()
                                        .label("Discard")
                                        .tooltip("Undo all changes since the last save")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.discard(window, cx)
                                        })),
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
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.duplicate(window, cx)
                                    })),
                            )
                            .child(
                                Button::new("delete")
                                    .icon(AppIcon::Trash)
                                    .ghost()
                                    .tooltip("Delete")
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.delete(window, cx)),
                                    ),
                            )
                            .child(
                                Button::new("close-snippet")
                                    .icon(IconName::Close)
                                    .ghost()
                                    .tooltip("Close (Esc)")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_snippet(&CloseSnippet, window, cx)
                                    })),
                            ),
                    ),
            )
            .children(language_tabs)
            .child(
                div().flex_1().min_h_0().px_6().pt_4().pb_4().child(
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
                        .border_color(theme.border.opacity(0.5))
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
                                .max_h(px(132.))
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
        h_flex()
            .size_full()
            .child(column)
            .child(self.panel(cx))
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
        .min_h(px(30.))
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
        .h(px(48.))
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

/// The side panel's buttons: Remove (if there's something to remove), Cancel and `apply`.
fn panel_footer(
    remove: Option<&'static str>,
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
        .when_some(remove, |d, label| {
            d.child(
                Button::new("panel-remove")
                    .ghost()
                    .small()
                    .icon(AppIcon::Trash)
                    .label(label)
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
                    .tooltip("Remove the checkbox, but keep its text in the snippet")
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar = self.sidebar(cx);
        let content = match self.page {
            Page::Snippets => self.editor(cx),
            Page::Settings => self.settings.clone().into_any_element(),
        };
        let theme = cx.theme();
        h_flex()
            .key_context(CONTEXT)
            .on_action(cx.listener(Self::close_snippet))
            .on_action(cx.listener(Self::save_action))
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.foreground)
            .child(sidebar)
            .child(
                div().flex_1().h_full().min_w_0().pr_3().pb_3().child(
                    div()
                        .size_full()
                        .rounded_xl()
                        .bg(theme.background)
                        .border_1()
                        .border_color(theme.border.opacity(0.5))
                        .shadow_xs()
                        .overflow_hidden()
                        .child(content),
                ),
            )
    }
}

/// Height of a sidebar row, and of its highlight inside it.
const ROW_H: f32 = 36.;
const ROW_INNER_H: f32 = 32.;
/// Where a folder's tree line runs: under the middle of its chevron (row padding 8 +
/// half the 12px icon).
const TREE_LINE_X: f32 = 14.;

/// A row of the sidebar tree.
enum Row {
    Folder {
        folder: FolderRecord,
        /// Snippets shown in it (all of them, or the matches while searching).
        count: usize,
        open: bool,
    },
    Snippet {
        record: SnippetRecord,
        /// Inside a folder: indented.
        nested: bool,
    },
}

fn snippet_row(
    record: SnippetRecord,
    nested: bool,
    selected: bool,
    unsaved: bool,
    theme: &Theme,
    cx: &mut Context<Library>,
) -> AnyElement {
    let id = record.id;
    let name = if record.name.trim().is_empty() {
        SharedString::from("Untitled")
    } else {
        SharedString::from(record.name)
    };
    // Snippets with fields get a different icon, so they're easy to spot.
    let icon = if record.body.contains("{{") {
        AppIcon::Braces
    } else {
        AppIcon::FileText
    };
    let (fg, icon_fg) = if selected {
        (
            theme.sidebar_accent_foreground,
            theme.sidebar_accent_foreground,
        )
    } else {
        (theme.sidebar_foreground, theme.muted_foreground)
    };
    let row = h_flex()
        .id(ElementId::Integer(id))
        .flex_1()
        .min_w_0()
        .h(px(ROW_INNER_H))
        .px_2()
        .gap_2p5()
        .rounded_md()
        .cursor_pointer()
        .text_sm()
        .text_color(fg)
        .when(selected, |d| {
            d.bg(theme.sidebar_accent).font_weight(FontWeight::MEDIUM)
        })
        .when(!selected, |d| {
            d.hover(|st| st.bg(theme.sidebar_accent.opacity(0.45)))
        })
        .child(Icon::new(icon).small().text_color(icon_fg))
        .child(div().flex_1().min_w_0().truncate().child(name))
        // Unsaved changes.
        .when(unsaved, |d| {
            d.child(div().size(px(7.)).flex_none().rounded_full().bg(theme.blue))
        })
        .on_click(cx.listener(move |this, _, window, cx| {
            this.open_page(Page::Snippets, cx);
            this.request_select(Some(id), window, cx);
        }));
    // Inside a folder: a tree line under the folder's chevron, then the row, so the
    // highlight starts at the indent rather than at the sidebar's edge.
    h_flex()
        .h(px(ROW_H))
        .flex_none()
        .when(nested, |d| {
            d.child(
                div()
                    .w(px(TREE_LINE_X))
                    .h_full()
                    .flex_none()
                    .border_r_1()
                    .border_color(theme.border),
            )
            .child(div().w(px(6.)).flex_none())
        })
        .child(row)
        .into_any_element()
}
