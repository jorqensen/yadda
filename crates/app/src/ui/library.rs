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
    Context as RenderContext, Field, FieldKind, Tag, TagKind, Values, parse_with, tags_with,
    uses_option,
};

use super::body_edit::{self, removal};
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
    /// What's open in the side panel, instead of the overview.
    panel: Option<PanelEdit>,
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
    target: Target,
    /// Enter in one of its inputs applies.
    _submit: Subscription,
}

/// What the side panel edits.
#[derive(Clone, PartialEq, Eq)]
enum Target {
    /// A new tag, for the caret's place.
    New,
    /// A tag in the text: its range and source when the panel opened. The text can change
    /// meanwhile, so it's found again by its source when applied.
    Tag(Range<usize>, String),
    /// The option of this name.
    Option(String),
}

impl Library {
    pub fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = cx.global::<AppState>().store.clone();
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Search snippets"));
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Untitled"));
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Write your snippet. Add form elements and conditions from the panel.")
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
            panel: None,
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
        self.panel = None;
        self.name.update(cx, |s, cx| s.set_value(name, window, cx));
        self.body.update(cx, |s, cx| s.set_value(body, window, cx));
        self.refresh_chips(cx);
        cx.notify();
    }

    /// Shows every valid tag in the body as a chip, and tints what's inside a condition. The
    /// text itself keeps the `{{…}}` source.
    fn refresh_chips(&self, cx: &mut Context<Self>) {
        let tint = HighlightStyle {
            background_color: Some(cx.theme().magenta.opacity(0.07)),
            ..Default::default()
        };
        self.body.update(cx, |state, cx| {
            let text = state.value();
            let mut content = InputContent::new(text.clone());
            let all = tags_with(&self.options, &text);
            let fields = chips::fields(&self.options, &all);
            for (i, tag) in all.iter().enumerate() {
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
            let tints = body_edit::blocks(&all)
                .iter()
                // Conditions inside another are tinted with it.
                .filter(|b| depths.get(b.open) == Some(&0))
                .filter_map(|b| {
                    let range = all.get(b.open)?.range.end..all.get(b.end?)?.range.start;
                    (!range.is_empty()).then(|| TextDecoration::new(range, tint))
                })
                .collect();
            state.set_decorations(tints, cx);
        });
    }

    /// Replaces `range` of the body with `text` (undoable), and saves.
    fn replace_body(
        &mut self,
        range: Range<usize>,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.body.update(cx, |s, cx| {
            s.set_selected_range(range, cx);
            s.replace(text, window, cx);
            s.focus(window, cx);
        });
        self.refresh_chips(cx);
        cx.notify();
    }

    /// Opens the side panel for the tag at `range`.
    fn edit_tag(&mut self, range: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.body.read(cx).value().to_string();
        let all = tags_with(&self.options, &body);
        let Some(clicked) = all.iter().position(|t| t.range == range) else {
            return;
        };
        let tag = match &all[clicked].kind {
            TagKind::Field { field, .. } if self.options.iter().any(|o| o.name == field.name) => {
                // An option's answer in the text: the option itself.
                let name = field.name.clone();
                self.edit_option(name, window, cx);
                return;
            }
            // A reused field is edited where it's defined: its first use.
            TagKind::Field {
                field,
                first_use: false,
                ..
            } => all.iter().find(|t| {
                matches!(&t.kind, TagKind::Field { field: f, first_use: true, .. } if f.name == field.name)
            }),
            // The parts of a condition are edited at its start, except an "otherwise if",
            // which has its own rules.
            TagKind::Else | TagKind::EndIf => {
                body_edit::block_of(&all, clicked).and_then(|b| all.get(b.open))
            }
            _ => all.get(clicked),
        };
        if let Some(tag) = tag {
            let source = body[tag.range.clone()].to_owned();
            let target = Target::Tag(tag.range.clone(), source);
            self.open_panel(
                ChipKind::of(&tag.kind),
                Some(&tag.kind),
                target,
                None,
                window,
                cx,
            );
        }
    }

    /// Opens the side panel for the option `name`.
    fn edit_option(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.options.iter().find(|o| o.name == name).cloned() else {
            return;
        };
        let kind = ChipKind::of_field(&field.kind);
        let existing = TagKind::Field {
            field,
            first_use: true,
            format: None,
        };
        self.open_panel(
            kind,
            Some(&existing),
            Target::Option(name),
            None,
            window,
            cx,
        );
    }

    /// Adds a form element or automatic value. What has settings opens in the side panel.
    fn add_tag(&mut self, kind: ChipKind, window: &mut Window, cx: &mut Context<Self>) {
        let tag = match kind {
            ChipKind::Clipboard => TagKind::Clipboard,
            ChipKind::Cursor => TagKind::Cursor,
            _ => return self.open_panel(kind, None, Target::New, None, window, cx),
        };
        let selection = self.body.read(cx).selected_range();
        self.replace_body(selection, tag.to_tag(), window, cx);
    }

    /// Opens a new condition for the highlighted text, about the form element `field`.
    /// Without one it's about a checkbox nothing uses yet, or else a new checkbox.
    fn add_condition(
        &mut self,
        field: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start = field.or_else(|| {
            self.options
                .iter()
                .filter(|o| matches!(o.kind, FieldKind::Toggle { .. }))
                .find(|o| !self.option_used(&o.name, cx))
                .map(|o| o.name.clone())
        });
        self.open_panel(ChipKind::If, None, Target::New, start, window, cx);
    }

    fn open_panel(
        &mut self,
        kind: ChipKind,
        existing: Option<&TagKind>,
        target: Target,
        start: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let body = self.body.read(cx).value().to_string();
        let fields = chips::fields(&self.options, &tags_with(&self.options, &body));
        let own = match existing {
            Some(TagKind::Field { field, .. }) => Some(field.name.clone()),
            _ => None,
        };
        let others = |names: Vec<String>| -> Vec<String> {
            names
                .into_iter()
                .filter(|n| Some(n) != own.as_ref())
                .collect()
        };
        let snippet = tag_editor::Snippet {
            option: matches!(target, Target::Option(_)),
            taken: others(fields.iter().map(|f| f.name.clone()).collect()),
            taken_anywhere: others(self.names_everywhere(cx)),
            start,
            fields,
        };
        let editor = cx.new(|cx| TagEditor::new(kind, existing, snippet, window, cx));
        TagEditor::focus(&editor, window, cx);
        let submit = cx.subscribe_in(
            &editor,
            window,
            |this, _, _: &tag_editor::Submit, window, cx| this.apply_panel(window, cx),
        );
        self.panel = Some(PanelEdit {
            editor,
            target,
            _submit: submit,
        });
        cx.notify();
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

    /// Whether another language's text defines a field `name` itself, so it can't become an
    /// option they share.
    fn defined_elsewhere(&self, name: &str) -> bool {
        self.versions
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != self.active)
            .any(|(_, v)| {
                let all = tags_with(&self.options, &v.body);
                chips::fields(&[], &all).iter().any(|f| f.name == name)
            })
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
        if *self.body.read(cx).value() != *body {
            self.body.update(cx, |s, cx| s.set_value(body, window, cx));
        }
        self.refresh_chips(cx);
        self.close_panel(cx);
    }

    /// Whether the text uses the option `name`, in any language.
    fn option_used(&self, name: &str, cx: &App) -> bool {
        self.draft_versions(cx)
            .iter()
            .any(|v| uses_option(&self.options, &v.body, name))
    }

    /// The highlighted text, without line breaks at its ends.
    fn highlighted(&self, cx: &App) -> Range<usize> {
        let body = self.body.read(cx);
        body_edit::trim_selection(&body.value(), body.selected_range())
    }

    /// Puts a condition around the highlighted text. Returns what's wrong, if anything.
    fn wrap_highlighted(
        &mut self,
        source: String,
        with_else: bool,
        create: Vec<Field>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        self.remove_orphans(window, cx);
        let body = self.body.read(cx).value().to_string();
        let range = self.highlighted(cx);
        if !body_edit::is_balanced(&tags_with(&self.options, &body), &range) {
            return Err(
                "This cuts another condition in half. Highlight all of it, or text inside it.",
            );
        }
        self.options.extend(create);
        let open = TagKind::If(source).to_tag();
        let inner = body.get(range.clone()).unwrap_or("");
        let otherwise = if with_else {
            TagKind::Else.to_tag()
        } else {
            String::new()
        };
        let text = format!("{open}{inner}{otherwise}{}", TagKind::EndIf.to_tag());
        // The caret goes where there's text to type: inside, if nothing was highlighted, or
        // in the "otherwise" part.
        let caret = range.start
            + if inner.is_empty() {
                open.len()
            } else if with_else {
                open.len() + inner.len() + otherwise.len()
            } else {
                text.len()
            };
        self.replace_body(range, text, window, cx);
        self.body
            .update(cx, |s, cx| s.set_selected_range(caret..caret, cx));
        Ok(())
    }

    /// Inserts an option's answer into the text at the caret.
    fn insert_answer(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let selection = self.body.read(cx).selected_range();
        self.replace_body(selection, format!("{{{{{name}}}}}"), window, cx);
        self.close_panel(cx);
    }

    /// Where the panel's tag is now: the tag with its source nearest to where it was.
    fn locate(&self, cx: &App) -> Option<(Range<usize>, Vec<Tag>, String)> {
        let Target::Tag(range, source) = &self.panel.as_ref()?.target else {
            return None;
        };
        let body = self.body.read(cx).value().to_string();
        let all = tags_with(&self.options, &body);
        let found = all
            .iter()
            .filter(|t| body.get(t.range.clone()) == Some(source.as_str()))
            .min_by_key(|t| t.range.start.abs_diff(range.start))?
            .range
            .clone();
        Some((found, all, body))
    }

    fn close_panel(&mut self, cx: &mut Context<Self>) {
        self.panel = None;
        cx.notify();
    }

    /// Puts the panel's tag into the body and closes the panel. Stays open if something is
    /// missing or the tag can no longer be found.
    fn apply_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &self.panel else {
            return;
        };
        let (editor, target) = (panel.editor.clone(), panel.target.clone());
        let Some(built) = editor.update(cx, |e, cx| e.build(cx)) else {
            return;
        };
        // Where the edited tag is now.
        let place = if matches!(target, Target::Tag(..)) {
            match self.locate(cx) {
                Some((range, _, _)) => Some(range),
                None => {
                    log::warn!("edited tag is gone from the body");
                    self.close_panel(cx);
                    return;
                }
            }
        } else {
            None
        };
        let selection = self.body.read(cx).selected_range();
        match built {
            Built::Tag(tag) => {
                self.replace_body(place.unwrap_or(selection), tag, window, cx);
            }
            Built::Field(field) => match target {
                Target::Option(name) => {
                    if let Some(option) = self.options.iter_mut().find(|o| o.name == name) {
                        *option = field;
                    }
                    self.refresh_chips(cx);
                }
                // Only asked: it has no place in the text, so it becomes an option.
                Target::New | Target::Tag(..)
                    if (!field.insert || matches!(field.kind, FieldKind::Toggle { .. }))
                        && !self.defined_elsewhere(&field.name) =>
                {
                    self.options.push(field);
                    if let Some(place) = place {
                        self.replace_body(place, String::new(), window, cx);
                    }
                }
                Target::New | Target::Tag(..) => {
                    self.replace_body(place.unwrap_or(selection), field.to_tag(), window, cx);
                }
            },
            Built::Condition {
                source,
                with_else,
                create,
            } => match place {
                Some(place) => {
                    let tag = if editor.read(cx).kind() == ChipKind::ElseIf {
                        TagKind::ElseIf(source)
                    } else {
                        TagKind::If(source)
                    };
                    self.options.extend(create);
                    self.replace_body(place, tag.to_tag(), window, cx);
                }
                None => {
                    if let Err(e) = self.wrap_highlighted(source, with_else, create, window, cx) {
                        editor.update(cx, |editor, cx| editor.show_error(e, cx));
                        return;
                    }
                }
            },
        }
        self.close_panel(cx);
    }

    /// Removes the panel's tag. A condition goes with its other parts, keeping the text shown
    /// when it holds.
    fn remove_panel_tag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(PanelEdit {
            target: Target::Option(name),
            ..
        }) = &self.panel
        {
            let name = name.clone();
            self.remove_option(name, window, cx);
            return;
        }
        let Some((range, all, body)) = self.locate(cx) else {
            self.close_panel(cx);
            return;
        };
        let index = all.iter().position(|t| t.range == range);
        let edit = match index.and_then(|i| all.get(i).map(|t| (i, &t.kind))) {
            Some((i, TagKind::If(_))) => body_edit::block_of(&all, i)
                .and_then(|block| body_edit::remove_block(&body, &all, &block)),
            _ => removal(&body, &all, &range),
        };
        if let Some((range, text)) = edit {
            self.replace_body(range, text, window, cx);
        }
        self.close_panel(cx);
    }

    /// Adds an "otherwise if" or "otherwise" to the condition in the panel. An "otherwise
    /// if" opens next, to set its condition.
    fn add_branch(&mut self, otherwise: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((range, all, _)) = self.locate(cx) else {
            return;
        };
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
        let len = tag.len();
        self.replace_body(at..at, tag, window, cx);
        if otherwise {
            self.close_panel(cx);
        } else {
            self.edit_tag(at..at + len, window, cx);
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
        let Some(panel) = &self.panel else {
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
            ChipKind::If | ChipKind::Toggle => "Add",
            _ => "Insert",
        };
        // A form element can start a condition on it.
        let field = editor.field().map(str::to_owned);
        let new_condition = is_new && kind == ChipKind::If;
        let is_if = kind == ChipKind::If && !is_new;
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
                    .when(new_condition, |d| d.child(self.highlight_box(cx)))
                    .child(panel.editor.clone())
                    // A checkbox has no answer to insert.
                    .when_some(option.filter(|_| kind != ChipKind::Toggle), |d, name| {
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
                    .when_some(field, |d, name| {
                        d.child(
                            div().mt_4().child(
                                Button::new("condition-on")
                                    .small()
                                    .outline()
                                    .icon(AppIcon::GitBranch)
                                    .label("Use in a condition")
                                    .tooltip("Insert the highlighted text depending on this")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.add_condition(Some(name.clone()), window, cx)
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
                (!is_new).then_some(remove_label),
                apply_label,
                cx,
            ))
            .into_any_element()
    }

    /// The text a new condition goes around.
    fn highlight_box(&self, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let body = self.body.read(cx).value();
        let all = tags_with(&self.options, &body);
        let fields = chips::fields(&self.options, &all);
        let text = body_edit::excerpt(&body, &all, &fields, self.highlighted(cx));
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

    /// The panel with nothing open: what the snippet is made of, in three lists that work
    /// the same way. Each has its Add button; a click on a row edits it.
    fn overview(&self, cx: &mut Context<Self>) -> AnyElement {
        let body = self.body.read(cx).value().to_string();
        let all = tags_with(&self.options, &body);
        let has_cursor = all.iter().any(|t| t.kind == TagKind::Cursor);
        let conditions_add = add_button("add-condition")
            .tooltip("Highlight the text it's about first")
            .on_click(cx.listener(|this, _, window, cx| this.add_condition(None, window, cx)));
        v_flex()
            .id("overview")
            .size_full()
            .overflow_y_scroll()
            .px_3()
            .py_4()
            .gap_6()
            .child(group(
                "Form elements",
                "What you fill in when inserting, like a name or a checkbox.",
                add_menu("add-element", &ChipKind::FORM, None, cx),
                self.form_rows(&all, cx),
                cx,
            ))
            .child(group(
                "Conditions",
                "Highlight text and add a condition to only insert it sometimes.",
                conditions_add,
                self.condition_rows(&body, &all, cx),
                cx,
            ))
            .child(group(
                "Automatic values",
                "Filled in for you, like today's date or a calculation.",
                add_menu(
                    "add-value",
                    &ChipKind::VALUES,
                    has_cursor.then_some(ChipKind::Cursor),
                    cx,
                ),
                self.value_rows(&all, cx),
                cx,
            ))
            .into_any_element()
    }

    /// Every form element, in the form's order: those that are only asked come first.
    fn form_rows(&self, all: &[Tag], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let count = self.options.len();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, option) in self.options.iter().enumerate() {
            let kind = ChipKind::of_field(&option.kind);
            let name = option.name.clone();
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
            rows.push(
                list_row(
                    ("option", i),
                    kind.icon(),
                    option.label().to_owned(),
                    &theme,
                )
                .group(hover.clone())
                // It isn't asked until something depends on it.
                .when(!used, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.warning)
                            .child("Not used yet"),
                    )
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
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.edit_option(name.clone(), window, cx)
                }))
                .into_any_element(),
            );
        }
        for (i, tag) in all.iter().enumerate() {
            if let TagKind::Field {
                field,
                first_use: true,
                ..
            } = &tag.kind
            {
                let icon = ChipKind::of_field(&field.kind).icon();
                rows.push(self.tag_row(i, icon, field.label().to_owned(), tag, cx));
            }
        }
        rows
    }

    /// Every condition, with the text it's about. One inside another is indented.
    fn condition_rows(&self, body: &str, all: &[Tag], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let fields = chips::fields(&self.options, all);
        let depths = body_edit::depths(all);
        body_edit::blocks(all)
            .into_iter()
            .filter_map(|block| {
                let tag = all.get(block.open)?;
                let end = block
                    .branches
                    .first()
                    .copied()
                    .or(block.end)
                    .and_then(|i| all.get(i))
                    .map_or(tag.range.end, |t| t.range.start);
                let text = body_edit::excerpt(body, all, &fields, tag.range.end..end);
                let depth = depths.get(block.open).copied().unwrap_or(0);
                let range = tag.range.clone();
                Some(
                    v_flex()
                        .id(("condition", block.open))
                        .ml(px(14. * depth as f32))
                        .px_2()
                        .py_1p5()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|d| d.bg(theme.accent))
                        .child(
                            div()
                                .truncate()
                                .text_sm()
                                .child(chips::label(&tag.kind, &fields)),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(if text.is_empty() {
                                    "No text yet".to_owned()
                                } else {
                                    text
                                }),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.edit_tag(range.clone(), window, cx)
                        }))
                        .into_any_element(),
                )
            })
            .collect()
    }

    fn value_rows(&self, all: &[Tag], cx: &mut Context<Self>) -> Vec<AnyElement> {
        all.iter()
            .enumerate()
            .filter(|(_, t)| ChipKind::VALUES.contains(&ChipKind::of(&t.kind)))
            .map(|(i, tag)| {
                let icon = ChipKind::of(&tag.kind).icon();
                self.tag_row(i, icon, chips::label(&tag.kind, &[]), tag, cx)
            })
            .collect()
    }

    /// A row for a tag in the text.
    fn tag_row(
        &self,
        index: usize,
        icon: AppIcon,
        label: String,
        tag: &Tag,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let range = tag.range.clone();
        list_row(("tag", index), icon, label, cx.theme())
            .on_click(
                cx.listener(move |this, _, window, cx| this.edit_tag(range.clone(), window, cx)),
            )
            .into_any_element()
    }

    /// The text in each language as edited: the open one's body comes from the editor.
    fn draft_versions(&self, cx: &App) -> Vec<Version> {
        let mut versions = self.versions.clone();
        if let Some(v) = versions.get_mut(self.active) {
            v.body = self.body.read(cx).value().to_string();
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
        self.body.update(cx, |s, cx| s.set_value(body, window, cx));
        self.panel = None;
        self.refresh_chips(cx);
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
        let body = self.body.read(cx).value().to_string();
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
        if self.panel.is_some() {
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
        let body = self.body.read(cx).value().to_string();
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
                        .token(|token, _, cx| {
                            let (kind, hidden) = chips::kind_of_token(token.token().id())
                                .unwrap_or((ChipKind::Text, false));
                            chips::chip(
                                kind,
                                token.token().label().clone(),
                                token.is_selected(),
                                hidden,
                                token.line_height(),
                                cx,
                            )
                        })
                        .on_token_click(move |event, window, cx| {
                            let range = event.range();
                            let _ = library.update(cx, |lib, cx| lib.edit_tag(range, window, cx));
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

/// One of the side panel's lists: a title with its Add button, then the rows or, without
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

fn add_button(id: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .icon(AppIcon::Plus)
        .label("Add")
}

/// An Add button with a menu of `kinds`. `taken` is one the snippet can't have again.
fn add_menu(
    id: &'static str,
    kinds: &'static [ChipKind],
    taken: Option<ChipKind>,
    cx: &mut Context<Library>,
) -> impl IntoElement + use<> {
    let library = cx.entity().downgrade();
    add_button(id).dropdown_menu(move |mut menu, _, _| {
        for &kind in kinds {
            let library = library.clone();
            menu = menu.item(
                PopupMenuItem::new(kind.name())
                    .icon(kind.icon())
                    .disabled(taken == Some(kind))
                    .on_click(move |_, window, cx| {
                        let _ = library.update(cx, |lib, cx| lib.add_tag(kind, window, cx));
                    }),
            );
        }
        menu
    })
}

/// A row in one of the side panel's lists.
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
                    .on_click(cx.listener(|this, _, window, cx| this.remove_panel_tag(window, cx))),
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
