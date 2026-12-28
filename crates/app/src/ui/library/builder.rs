//! The builder's text: writing it, adding to it, and the panes the side panel shows for what
//! isn't plain text.
//!
//! The whole snippet is in the body's input, in its `{{…}}` form, where every condition is
//! packed into one pill. The pane of a condition has an input for each of its texts.
//! Those are views: every edit in one goes into the snippet right away, and the views follow
//! the snippet. So all edits go through [`Library::commit`], with ranges in the unpacked text.

mod view;

use gpui::{App, Context, Entity, Focusable, ScrollHandle, Subscription, Window, prelude::*};
use gpui_component::WindowExt;
use gpui_component::input::{InlineToken, InputContent, InputEvent, TextareaState};
use std::ops::Range;

use yadda_core::expr::Rule;
use yadda_core::{
    DateFormat, Field, FieldKind, Style, Tag, TagKind, field_name, parse_with, reads, settle,
    tags_with, uses_option,
};

use super::Library;
use crate::ui::body_edit::{self, Parts};
use crate::ui::chips::{self, ChipKind};
use crate::ui::tag_editor::{self, Built, Depend, Edit, Offer, Pick, TagEditor};

/// How many texts to keep the options of, for undo.
const MAX_HISTORY: usize = 200;

/// An input with a part of the snippet's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Body,
    /// A text of the condition that the pane of this number is for.
    Text(usize, usize),
}

/// What a pane in the side panel is for.
pub(super) enum Pane {
    Settings(Settings),
    Condition {
        /// Which `{{#if}}` of the snippet it is.
        index: usize,
        texts: Vec<TextView>,
        /// The settings of the field it depends on.
        asked: Option<Settings>,
    },
}

/// The settings of a field, a value or a condition.
pub(super) struct Settings {
    editor: Entity<TagEditor>,
    target: Target,
    /// A field that was just added, so it's still to be named.
    is_new: bool,
    _subscriptions: [Subscription; 2],
}

/// What settings are for. Tags are counted instead of kept by range, because the text changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// The tag of this number, not counting those of conditions.
    Tag(usize),
    /// The tag of this number in the condition of this number.
    Rule(usize, usize),
    /// The option of this name.
    Option(String),
}

/// One of a condition's texts.
pub(super) struct TextView {
    state: Entity<TextareaState>,
    /// What the input held after the last change, to tell the user's edits from ours.
    known: String,
    /// When it's inserted; `None` for the "otherwise".
    rule: Option<Settings>,
    _subscriptions: [Subscription; 2],
}

/// The menu at a typed `/`.
pub(super) struct Slash {
    /// Where the `/` is in the input.
    start: usize,
    picked: usize,
    /// Keeps the picked entry in view.
    scroll: ScrollHandle,
}

impl Library {
    /// Puts `body` (the snippet's own text) in the editor.
    pub(super) fn show_body(&mut self, body: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.panes.clear();
        self.end_undo_group(cx);
        self.slash = None;
        self.hovered = None;
        self.writing = Part::Body;
        let all = tags_with(&self.options, body);
        let (packed, _) = body_edit::pack(body, &all, 0..body.len());
        self.known.clone_from(&packed);
        self.body
            .update(cx, |s, cx| s.set_value(packed, window, cx));
        // As the input normalised it.
        self.known = self.body.read(cx).value().to_string();
        let text = self.text(cx);
        self.undefined = body_edit::undefined(&self.options, &text);
        self.history.clear();
        self.remember(&text);
        self.refresh(window, cx);
    }

    /// Notes which options go with `text`, as the latest.
    fn remember(&mut self, text: &str) {
        self.history.retain(|(t, _)| t != text);
        if self.history.len() >= MAX_HISTORY {
            self.history.remove(0);
        }
        self.history.push((text.to_owned(), self.options.clone()));
    }

    /// The snippet's text in the language shown, as edited.
    pub(super) fn text(&self, cx: &App) -> String {
        body_edit::unpack(&self.body.read(cx).value())
    }

    /// Every tag in the text.
    fn tags(&self, cx: &App) -> Vec<Tag> {
        tags_with(&self.options, &self.text(cx))
    }

    /// Every field of the snippet, as edited: the options, then those the text defines.
    fn snippet_fields(&self, cx: &App) -> Vec<Field> {
        chips::fields(&self.options, &self.tags(cx))
    }

    // ---- Edits ----

    /// The user changed the body, or undid something in it.
    pub(super) fn body_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.body.read(cx).value();
        if *value == *self.known {
            return;
        }
        let before = std::mem::replace(&mut self.known, value.to_string());
        self.end_undo_group(cx);
        self.writing = Part::Body;
        self.follow_slash(&before, cx);
        let new = body_edit::unpack(&value);
        self.follow_edit(&body_edit::unpack(&before), &new);
        let is_undo = self.history.iter().any(|(t, _)| *t == new);
        self.take_over(new, window, cx);
        if is_undo {
            self.reload_panes(window, cx);
        }
    }

    /// Keeps the open panes at what they're for, after the body was edited from `old` to `new`.
    /// One whose tag is gone is closed.
    fn follow_edit(&mut self, old: &str, new: &str) {
        let (was, is) = (tags_with(&self.options, old), tags_with(&self.options, new));
        let moved = |at: usize| {
            body_edit::moved_tag(old, &was, new, &is, at)
                .filter(|to| is_part(&is[*to]) == is_part(&was[at]))
        };
        let tag = |number: usize| {
            let at = was
                .iter()
                .enumerate()
                .filter(|(_, t)| !is_part(t))
                .nth(number)?
                .0;
            Some(is[..moved(at)?].iter().filter(|t| !is_part(t)).count())
        };
        let condition = |index: usize| {
            let is_if = |t: &Tag| matches!(t.kind, TagKind::If(_));
            let at = was
                .iter()
                .enumerate()
                .filter(|(_, t)| is_if(t))
                .nth(index)?
                .0;
            let to = moved(at)?;
            is_if(&is[to]).then(|| count_ifs(&is[..to]))
        };
        let mut left = 0;
        for pane in &mut self.panes {
            let is_there = match pane {
                Pane::Settings(Settings { target, .. }) => match target {
                    Target::Tag(number) => tag(*number).map(|to| *number = to).is_some(),
                    _ => true,
                },
                Pane::Condition { index, texts, .. } => match condition(*index) {
                    Some(to) => {
                        *index = to;
                        for rule in texts.iter_mut().filter_map(|t| t.rule.as_mut()) {
                            if let Target::Rule(index, _) = &mut rule.target {
                                *index = to;
                            }
                        }
                        true
                    }
                    None => false,
                },
            };
            if !is_there {
                break;
            }
            left += 1;
        }
        self.panes.truncate(left);
    }

    /// Shows what's in the text now in every open pane, after an undo changed more than text.
    fn reload_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for n in 0..self.panes.len() {
            let all = self.tags(cx);
            let place = |is_it: &dyn Fn(&Tag) -> bool, number: usize| {
                let mut found = all.iter().enumerate().filter(|(_, t)| is_it(t));
                found.nth(number).map(|(at, _)| at)
            };
            let pane = match &self.panes[n] {
                Pane::Settings(Settings { target, is_new, .. }) => match target.clone() {
                    Target::Tag(number) => place(&|t| !is_part(t), number)
                        .and_then(|at| self.pane_for(at, *is_new, window, cx)),
                    Target::Option(name) => self
                        .option_settings(&name, *is_new, window, cx)
                        .map(Pane::Settings),
                    Target::Rule(..) => None,
                },
                Pane::Condition { index, asked, .. } => {
                    let asked = asked.as_ref().and_then(|s| match &s.target {
                        Target::Option(name) => Some((name.clone(), s.is_new)),
                        _ => None,
                    });
                    let mut pane = place(&|t| matches!(t.kind, TagKind::If(_)), *index)
                        .and_then(|at| self.pane_for(at, false, window, cx));
                    if let (Some((name, is_new)), Some(Pane::Condition { asked, .. })) =
                        (asked, &mut pane)
                    {
                        *asked = self.option_settings(&name, is_new, window, cx);
                    }
                    pane
                }
            };
            match pane {
                Some(pane) => self.panes[n] = pane,
                None => {
                    self.panes.truncate(n);
                    break;
                }
            }
        }
        self.refresh_pills(cx);
        cx.notify();
    }

    /// The user changed one of the texts of an open condition.
    fn view_changed(
        &mut self,
        state: &Entity<TextareaState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = self.panes.iter_mut().enumerate().find_map(|(n, pane)| {
            let Pane::Condition { index, texts, .. } = pane else {
                return None;
            };
            let i = texts.iter().position(|t| t.state == *state)?;
            Some((n, *index, i, &mut texts[i].known))
        });
        let Some((n, index, i, known)) = found else {
            return;
        };
        let value = state.read(cx).value();
        if *value == **known {
            return;
        }
        let before = std::mem::replace(known, value.to_string());
        self.writing = Part::Text(n, i);
        self.follow_slash(&before, cx);
        let text = self.text(cx);
        let Some(mut parts) = body_edit::parts_of(&text, &self.tags(cx), index) else {
            return;
        };
        if let Some(own) = parts.texts.get_mut(i) {
            *own = body_edit::unpack(&value);
        }
        self.begin_undo_group(cx);
        self.take_over(parts.put_in(&text), window, cx);
    }

    /// Takes over `new`, the text after an edit by the user.
    fn take_over(&mut self, new: String, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.history.last().cloned();
        // The same text as before is an undo: the options that went with it come back.
        let seen = self.history.iter().find(|(t, _)| *t == new);
        let is_new = seen.is_none();
        if let Some((_, options)) = seen {
            self.options.clone_from(options);
        }
        self.adopt_options(&new);
        if !is_new && self.writing == Part::Body {
            // As it was then; an edit here would end the undoing.
            self.remember(&new);
            self.refresh(window, cx);
            return;
        }
        let new = match &before {
            Some((old, _)) if is_new => {
                // Undoing what's changed here in turn has to end up at something known.
                self.remember(&new);
                body_edit::keep_texts(&self.options, old, &new)
            }
            _ => new,
        };
        self.commit(&new, None, window, cx);
        if is_new && let Some((text, options)) = before {
            let fields = chips::fields(&options, &tags_with(&options, &text));
            self.keep_definitions(&fields, window, cx);
        }
    }

    /// Text pasted from another language may use its options: brings copies of those along.
    /// Only for what the last change added, so an option that was removed stays gone.
    fn adopt_options(&mut self, text: &str) {
        let mut undefined = body_edit::undefined(&self.options, text);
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

    /// When the place that defined one of `fields` was deleted, its next use defines it, and
    /// if only conditions are left it becomes an option.
    fn keep_definitions(&mut self, fields: &[Field], window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let options = self.options.clone();
        let mut new = settle(&text, &self.options, fields);
        let left = chips::fields(&self.options, &tags_with(&self.options, &new));
        let depended = fields
            .iter()
            .filter(|f| !left.iter().any(|l| l.name == f.name))
            .filter(|f| uses_option(&self.options, &new, &f.name))
            .map(|f| Field {
                insert: matches!(f.kind, FieldKind::Toggle { .. }),
                ..f.clone()
            });
        let depended: Vec<Field> = depended.collect();
        self.options.extend(depended);
        new = settle(&new, &self.options, &[]);
        if new != text || self.options != options {
            self.commit(&new, None, window, cx);
        }
    }

    /// Makes `new` the text, as one undoable edit. The caret goes to `caret`, in the input that
    /// place is in, or stays where it is.
    fn commit(
        &mut self,
        new: &str,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let all = tags_with(&self.options, new);
        let (packed, _) = body_edit::pack(new, &all, 0..new.len());
        self.known.clone_from(&packed);
        write_to(&self.body, &packed, window, cx);
        self.remember(new);
        self.refresh(window, cx);
        if let Some(caret) = caret {
            self.put_caret(caret, window, cx);
        }
        cx.notify();
    }

    /// Everything shown follows the text: the open panes, and the pills.
    pub(super) fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let all = tags_with(&self.options, &text);
        let mut n = 0;
        while n < self.panes.len() {
            if !self.refresh_pane(n, &text, &all, window, cx) {
                self.panes.truncate(n);
                break;
            }
            n += 1;
        }
        if self.panes.is_empty() {
            self.end_undo_group(cx);
        }
        if let Part::Text(n, i) = self.writing
            && !matches!(
                self.panes.get(n),
                Some(Pane::Condition { texts, .. }) if i < texts.len()
            )
        {
            self.writing = Part::Body;
        }
        self.refresh_pills(cx);
        cx.notify();
    }

    /// Brings the pane number `n` up to date. `false` if what it was open for is gone.
    fn refresh_pane(
        &mut self,
        n: usize,
        text: &str,
        all: &[Tag],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let fields = chips::fields(&self.options, all);
        let index = match &self.panes[n] {
            Pane::Condition { index, .. } => *index,
            Pane::Settings(settings) => {
                let editor = settings.editor.clone();
                let field = editor.read(cx).field().map(|f| f.name.clone());
                let is_there = match &settings.target {
                    Target::Tag(number) => {
                        nth_tag(all, *number).is_some_and(|tag| match (&tag.kind, &field) {
                            (TagKind::Field { field, .. }, Some(name)) => field.name == *name,
                            (kind, _) => ChipKind::of(kind) == editor.read(cx).kind(),
                        })
                    }
                    Target::Option(name) => self.options.iter().any(|o| o.name == *name),
                    Target::Rule(..) => false,
                };
                if is_there {
                    let snippet = self.snippet_for(field.as_deref(), text, all);
                    editor.update(cx, |e, cx| e.set_snippet(snippet, cx));
                }
                return is_there;
            }
        };
        let Some(parts) = body_edit::parts_of(text, all, index) else {
            return false;
        };
        let is_same = matches!(
            &self.panes[n],
            Pane::Condition { texts, .. } if texts.len() == parts.sources.len()
        );
        if !is_same {
            let views = self.text_views(index, &parts, text, all, window, cx);
            if let Pane::Condition { texts, .. } = &mut self.panes[n] {
                *texts = views;
            }
            return true;
        }
        let snippet = |name: Option<&str>| self.snippet_for(name, text, all);
        let mut updates = Vec::new();
        if let Pane::Condition { texts, asked, .. } = &self.panes[n] {
            for (view, source) in texts.iter().zip(&parts.sources) {
                if let Some(settings) = &view.rule {
                    let rule = condition_of(source, &self.options)
                        .and_then(|c| body_edit::simple_rule(&c, &fields));
                    updates.push((settings.editor.clone(), rule, snippet(None)));
                }
            }
            if let Some(Settings { editor, .. }) = asked {
                let name = editor.read(cx).field().map(|f| f.name.clone());
                updates.push((editor.clone(), None, snippet(name.as_deref())));
            }
        }
        for (editor, rule, snippet) in updates {
            editor.update(cx, |e, cx| {
                e.set_rule(rule, cx);
                e.set_snippet(snippet, cx);
            });
        }
        let options = &self.options;
        if let Pane::Condition { texts, asked, .. } = &mut self.panes[n] {
            asked.take_if(|s| {
                !matches!(&s.target, Target::Option(name) if options.iter().any(|o| o.name == *name))
            });
            for (view, spot) in texts.iter_mut().zip(&parts.spots) {
                let (packed, _) = body_edit::pack(text, all, spot.clone());
                if view.known != packed {
                    view.known.clone_from(&packed);
                    write_to(&view.state, &packed, window, cx);
                }
            }
        }
        true
    }

    /// Shows every valid tag as a chip and every condition as a pill.
    fn refresh_pills(&self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let all = tags_with(&self.options, &text);
        let fields = chips::fields(&self.options, &all);
        for part in self.all_parts() {
            let (Some(range), Some(state)) = (self.range_of(part, &text, &all), self.input(part))
            else {
                continue;
            };
            let (packed, pills) = body_edit::pack(&text, &all, range);
            let mut content = InputContent::new(packed.clone());
            for pill in pills {
                let tag = &all[pill.tag];
                let condition = body_edit::block_of(&all, pill.tag)
                    .filter(|b| b.open == pill.tag)
                    .and_then(|b| Parts::of(&text, &all, &b));
                let label = match condition {
                    Some(parts) => chips::condition_label(&text, &all, &fields, &parts),
                    None => chips::label(&tag.kind, &fields),
                };
                let id = chips::token_id(&tag.kind, pill.tag);
                let token = InlineToken::new(id, &packed[pill.range.clone()]).with_label(label);
                // A tag holding a tab can't be a token; it stays text.
                if let Ok(with) = content.clone().with_token(pill.range, token) {
                    content = with;
                }
            }
            state.update(cx, |state, cx| {
                if let Err(e) = state.set_tokens(content, cx) {
                    // E.g. the caret is inside a tag being typed; the next change retries.
                    log::debug!("chips not updated: {e}");
                }
            });
        }
    }

    // ---- The inputs with parts of the text ----

    /// Every input with text, the body first.
    fn all_parts(&self) -> Vec<Part> {
        let mut parts = vec![Part::Body];
        for (n, pane) in self.panes.iter().enumerate() {
            if let Pane::Condition { texts, .. } = pane {
                parts.extend((0..texts.len()).map(|i| Part::Text(n, i)));
            }
        }
        parts
    }

    fn input(&self, part: Part) -> Option<Entity<TextareaState>> {
        match part {
            Part::Body => Some(self.body.clone()),
            Part::Text(n, i) => match self.panes.get(n)? {
                Pane::Condition { texts, .. } => Some(texts.get(i)?.state.clone()),
                Pane::Settings(_) => None,
            },
        }
    }

    /// The range of the text that's in `part`.
    fn range_of(&self, part: Part, text: &str, all: &[Tag]) -> Option<Range<usize>> {
        match part {
            Part::Body => Some(0..text.len()),
            Part::Text(n, i) => match self.panes.get(n)? {
                Pane::Condition { index, .. } => {
                    let parts = body_edit::parts_of(text, all, *index)?;
                    parts.spots.get(i).cloned()
                }
                Pane::Settings(_) => None,
            },
        }
    }

    /// Where `range` of the input of `part` is in the text.
    fn in_text(&self, part: Part, range: Range<usize>, cx: &App) -> Option<Range<usize>> {
        let text = self.text(cx);
        let start = self.range_of(part, &text, &self.tags(cx))?.start;
        let value = self.input(part)?.read(cx).value();
        let at = |at: usize| Some(start + body_edit::unpack(value.get(..at)?).len());
        Some(at(range.start)?..at(range.end)?)
    }

    /// The topmost input that the text at `at` is in, and where in it.
    fn in_input(&self, at: usize, cx: &App) -> Option<(Part, usize)> {
        let text = self.text(cx);
        let all = tags_with(&self.options, &text);
        self.all_parts().into_iter().rev().find_map(|part| {
            let range = self.range_of(part, &text, &all)?;
            if at < range.start || at > range.end {
                return None;
            }
            let start = range.start;
            let (packed, pills) = body_edit::pack(&text, &all, range);
            Some((part, body_edit::packed_at(&packed, &pills, at - start)))
        })
    }

    /// Puts the caret at `at` of the text, in the topmost input that has it.
    fn put_caret(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((part, at)) = self.in_input(at, cx) else {
            return;
        };
        self.writing = part;
        if part == Part::Body {
            self.end_undo_group(cx);
        }
        if let Some(state) = self.input(part) {
            state.update(cx, |s, cx| {
                s.set_selected_range(at..at, cx);
                s.focus(window, cx);
            });
        }
    }

    /// The highlighted text where the user is writing, without line breaks at its ends.
    fn highlighted(&self, cx: &App) -> Range<usize> {
        let selection = self.input(self.writing).and_then(|state| {
            let state = state.read(cx);
            let range = body_edit::trim_selection(&state.value(), state.selected_range());
            self.in_text(self.writing, range, cx)
        });
        selection.unwrap_or(0..0)
    }

    // ---- Adding ----

    /// Replaces `range` with `tag` and keeps every field defined where it's first used. The
    /// caret goes after it. Returns where it ended up.
    fn put(
        &mut self,
        range: Range<usize>,
        tag: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let mut text = self.text(cx);
        let fields = self.snippet_fields(cx);
        let index = tags_with(&self.options, &text[..range.start]).len();
        let old = text.clone();
        text.replace_range(range, tag);
        let text = body_edit::keep_texts(&self.options, &old, &text);
        let new = settle(&text, &self.options, &fields);
        let at = tags_with(&self.options, &new).get(index)?.range.clone();
        self.commit(&new, Some(at.end), window, cx);
        Some(at)
    }

    /// A new field, with a name to begin with. `text` is what it starts with.
    fn new_field(&self, kind: ChipKind, text: Option<&str>, cx: &App) -> Field {
        let fields = self.snippet_fields(cx);
        let is_label = |label: &str| fields.iter().any(|f| f.label() == label);
        let mut label = kind.name().to_owned();
        let mut count = 2;
        while is_label(&label) {
            label = format!("{} {count}", kind.name());
            count += 1;
        }
        let name = field_name(&label, |n| fields.iter().any(|f| f.name == n));
        let line = text.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "));
        let options = || {
            let first = line.clone().unwrap_or_else(|| tag_editor::choice_name(0));
            vec![first, tag_editor::choice_name(1)]
        };
        let kind = match kind {
            ChipKind::Multiline => FieldKind::Multiline {
                default: text.map(str::to_owned),
            },
            ChipKind::Date => FieldKind::Date {
                format: DateFormat::default_date(),
            },
            ChipKind::Select => FieldKind::Select {
                options: options(),
                default: line.is_some().then_some(0),
            },
            ChipKind::Multi => FieldKind::Multi {
                options: options(),
                default: line.is_some().then_some(0).into_iter().collect(),
                separator: ", ".to_owned(),
            },
            ChipKind::Toggle => FieldKind::Toggle { default: false },
            _ => FieldKind::Text { default: line },
        };
        Field {
            label: (label != name).then_some(label),
            name,
            insert: true,
            kind,
        }
    }

    /// Adds what was picked at the caret of `part`.
    fn add_picked(&mut self, part: Part, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        if part == Part::Body {
            self.close_panes(0, window, cx);
        }
        self.writing = part;
        // After what's highlighted, so that stays.
        let end = self.input(part).map(|s| s.read(cx).selected_range().end);
        if let Some(at) = end.and_then(|end| self.in_text(part, end..end, cx)) {
            self.place(pick, at, false, window, cx);
        }
    }

    /// Puts what was picked in the text instead of `range`, and opens its settings. What was
    /// there is what it starts with, if it `turns` that into something.
    fn place(
        &mut self,
        pick: Pick,
        range: Range<usize>,
        turns: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.text(cx)[range.clone()].to_owned();
        let kind = match pick {
            Pick::Again(name) => {
                self.put(range, &format!("{{{{{name}}}}}"), window, cx);
                return;
            }
            Pick::New(kind) => kind,
        };
        if matches!(kind, ChipKind::Toggle | ChipKind::If) {
            let mut new = self.text(cx);
            new.replace_range(range.clone(), "");
            if !range.is_empty() {
                self.commit(&new, None, window, cx);
            }
            // On something of its own; the user can pick another field to depend on.
            let depend = Depend::OnNew(ChipKind::Toggle);
            return self.make_conditional(depend, range.start..range.start, window, cx);
        }
        let tag = match kind {
            ChipKind::Cursor => TagKind::Cursor,
            ChipKind::Today => TagKind::Date {
                format: DateFormat::default_date(),
                add: None,
            },
            ChipKind::Time => TagKind::Time(DateFormat::default_time()),
            // What's copied often has a stray space or line break around it.
            ChipKind::Clipboard => TagKind::Clipboard(Style {
                trim: true,
                ..Style::default()
            }),
            kind => TagKind::Field {
                field: self.new_field(kind, turns.then_some(text.as_str()), cx),
                first_use: true,
                style: Style::default(),
            },
        };
        if let Some(at) = self.put(range, &tag.to_tag(), window, cx)
            && kind != ChipKind::Cursor
        {
            self.open_tag(at.start, true, window, cx);
        }
    }

    /// Makes the text at `range` depend on something, and opens the pane for that.
    fn make_conditional(
        &mut self,
        depend: Depend,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !body_edit::can_depend(&self.tags(cx), &range) {
            return;
        }
        let Some((rule, is_new)) = self.rule_for(depend, cx) else {
            return;
        };
        let name = rule.field.clone();
        let mut text = self.text(cx);
        let before = tags_with(&self.options, &text[..range.start]);
        let index = count_ifs(&before);
        let open = TagKind::If(body_edit::condition(rule)).to_tag();
        text.insert_str(range.end, &TagKind::EndIf.to_tag());
        text.insert_str(range.start, &open);
        let text = self.with_option(&name, text, cx);
        self.commit(&text, None, window, cx);
        let all = self.tags(cx);
        if let Some(parts) = body_edit::parts_of(&text, &all, index) {
            self.open_tag(parts.range.start, false, window, cx);
        }
        if is_new && let Some(n) = self.panes.len().checked_sub(1) {
            self.open_asked(n, &name, window, cx);
        }
    }

    /// The rule for what was picked, and whether that made a new field.
    fn rule_for(&mut self, depend: Depend, cx: &App) -> Option<(Rule, bool)> {
        match depend {
            Depend::On(rule) => Some((rule, false)),
            Depend::OnNew(kind) => {
                let mut field = self.new_field(kind, None, cx);
                field.insert = kind == ChipKind::Toggle;
                let rule = body_edit::first_rule(&field)?;
                self.options.push(field);
                Some((rule, true))
            }
        }
    }

    /// `text` with the field `name` as an option, if it wasn't one: the form then asks it even
    /// when the text it stands in isn't inserted, or is deleted.
    fn with_option(&mut self, name: &str, text: String, cx: &App) -> String {
        if self.options.iter().any(|o| o.name == name) {
            return text;
        }
        let mut fields = self.snippet_fields(cx);
        let Some(at) = fields.iter().position(|f| f.name == name) else {
            return text;
        };
        let mut field = fields.swap_remove(at);
        field.insert = matches!(field.kind, FieldKind::Toggle { .. });
        self.options.push(field);
        let text = body_edit::without_silent_definition(&text, name);
        settle(&text, &self.options, &[])
    }

    /// The condition that `editor` has the rule of is to depend on a new field instead.
    fn depend_on_new(
        &mut self,
        editor: &Entity<TagEditor>,
        kind: ChipKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((n, Target::Rule(index, i))) = self.target_of(editor) else {
            return;
        };
        let text = self.text(cx);
        let Some(mut parts) = body_edit::parts_of(&text, &self.tags(cx), index) else {
            return;
        };
        let Some((rule, _)) = self.rule_for(Depend::OnNew(kind), cx) else {
            return;
        };
        let name = rule.field.clone();
        let source = body_edit::condition(rule);
        if let Some(own) = parts.sources.get_mut(i) {
            *own = branch(i, source).to_tag();
        }
        let new = parts.put_in(&text);
        self.drop_asked(n, &new);
        self.begin_undo_group(cx);
        self.commit(&new, None, window, cx);
        self.open_asked(n, &name, window, cx);
    }

    // ---- The menu at a typed `/` ----

    /// Opens the menu if a `/` was just typed at the start of a word. `before` is what the input
    /// held then.
    fn follow_slash(&mut self, before: &str, cx: &App) {
        let Some(state) = self.input(self.writing) else {
            return;
        };
        let state = state.read(cx);
        let (value, caret) = (state.value(), state.selected_range().end);
        if self.slash.is_none()
            && value.len() == before.len() + 1
            && let Some(start) = caret.checked_sub(1)
            && value.get(start..caret) == Some("/")
            && (value[..start]
                .chars()
                .next_back()
                .is_none_or(char::is_whitespace)
                || state.tokens().iter().any(|t| t.range().end == start))
        {
            self.slash = Some(Slash {
                start,
                picked: 0,
                scroll: ScrollHandle::new(),
            });
        }
    }

    /// What's typed after the `/`, while the caret is there.
    fn slash_query(&self, cx: &App) -> Option<(Range<usize>, String)> {
        let slash = self.slash.as_ref()?;
        let state = self.input(self.writing)?;
        let state = state.read(cx);
        let selection = state.selected_range();
        let value = state.value();
        let query = value
            .get(slash.start..selection.end)?
            .strip_prefix('/')
            .filter(|q| selection.is_empty() && !q.contains(char::is_whitespace))?;
        Some((slash.start..selection.end, query.to_owned()))
    }

    /// The caret moved, or something was typed: the menu goes when that's not after its `/`.
    pub(super) fn input_moved(&mut self, cx: &mut Context<Self>) {
        match self.slash_query(cx) {
            None => self.slash = None,
            Some((_, query)) => {
                let groups = self.offer(self.writing, false, cx).matching(&query);
                let count: usize = groups.iter().map(|(_, e)| e.len()).sum();
                if let Some(slash) = &mut self.slash {
                    slash.picked = slash.picked.min(count.saturating_sub(1));
                }
            }
        }
        cx.notify();
    }

    fn slash_entries(&self, cx: &App) -> Vec<(&'static str, Vec<tag_editor::Entry>)> {
        match self.slash_query(cx) {
            Some((_, query)) => self.offer(self.writing, false, cx).matching(&query),
            None => Vec::new(),
        }
    }

    /// Up or down in the menu. `false` if it isn't open.
    fn move_in_slash(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        let groups: Vec<usize> = self.slash_entries(cx).iter().map(|g| g.1.len()).collect();
        let count: usize = groups.iter().sum();
        let Some(slash) = self.slash.as_mut().filter(|_| count > 0) else {
            return false;
        };
        let step = if down { 1 } else { count - 1 };
        slash.picked = (slash.picked + step) % count;
        // Its row in the menu, where each group has its title first.
        let (mut row, mut left) = (1, slash.picked);
        for len in groups {
            if left < len {
                break;
            }
            left -= len;
            row += len + 1;
        }
        // Going up, the first one of a group brings its title along.
        let is_from_below = !down || slash.picked == 0;
        let title = usize::from(left == 0 && is_from_below);
        slash.scroll.scroll_to_item(row + left - title);
        cx.notify();
        true
    }

    /// Picks the highlighted entry of the menu. `false` if there's none.
    fn pick_in_slash(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let entries = self.slash_entries(cx).into_iter().flat_map(|(_, e)| e);
        let picked = self.slash.as_ref().map_or(0, |s| s.picked);
        let Some(entry) = entries.into_iter().nth(picked) else {
            return false;
        };
        self.use_slash(entry.pick, window, cx);
        true
    }

    /// Puts `pick` where the `/` was typed.
    fn use_slash(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self
            .slash_query(cx)
            .and_then(|(range, _)| self.in_text(self.writing, range, cx));
        self.slash = None;
        if let Some(range) = typed {
            self.place(pick, range, false, window, cx);
        }
        cx.notify();
    }

    /// What can be added in `part`.
    fn offer(&self, part: Part, replaces: bool, cx: &App) -> Offer {
        let all = self.tags(cx);
        let mut disabled = Vec::new();
        if all.iter().any(|t| t.kind == TagKind::Cursor) {
            disabled.push(ChipKind::Cursor);
        }
        // Texts that depend on something don't go inside each other.
        if part != Part::Body {
            disabled.extend([ChipKind::Toggle, ChipKind::If]);
        }
        Offer {
            again: if replaces {
                Vec::new()
            } else {
                chips::fields(&self.options, &all)
            },
            replaces,
            disabled,
        }
    }

    // ---- Panes ----

    /// Opens the pane for the tag that starts at `start`, or for the condition that does.
    fn open_tag(
        &mut self,
        start: usize,
        is_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // It goes on top of the pane it's in.
        let below = match self.in_input(start, cx).map(|(part, _)| part) {
            Some(Part::Text(n, _)) => n + 1,
            _ => 0,
        };
        let is_it = |t: &Tag| t.range.start == start;
        let Some(tag) = self.tags(cx).iter().position(is_it) else {
            return;
        };
        // That may give a new field its name, which moves the tags.
        self.close_panes(below, window, cx);
        if let Some(pane) = self.pane_for(tag, is_new, window, cx) {
            self.push_pane(pane, window, cx);
        }
    }

    /// The pane for the tag number `tag` of the text.
    fn pane_for(
        &self,
        tag: usize,
        is_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Pane> {
        let (text, all) = (self.text(cx), self.tags(cx));
        Some(match &all.get(tag)?.kind {
            TagKind::If(_) => {
                let index = count_ifs(&all[..tag]);
                let parts = body_edit::parts_of(&text, &all, index)?;
                let texts = self.text_views(index, &parts, &text, &all, window, cx);
                Pane::Condition {
                    index,
                    texts,
                    asked: None,
                }
            }
            // Without its condition, so there's nothing to set.
            TagKind::ElseIf(_) | TagKind::Else | TagKind::EndIf => return None,
            kind => {
                let number = all[..tag].iter().filter(|t| !is_part(t)).count();
                let (edit, name) = match kind.clone() {
                    TagKind::Field { field, style, .. } => {
                        let name = field.name.clone();
                        // A later use has the settings of the field, too.
                        (Edit::Field(field, Some(style)), Some(name))
                    }
                    kind => (Edit::Tag(kind), None),
                };
                let snippet = self.snippet_for(name.as_deref(), &text, &all);
                let target = Target::Tag(number);
                Pane::Settings(self.settings(edit, target, is_new, snippet, window, cx))
            }
        })
    }

    /// Opens the pane for the option `name`, on top of what's open.
    fn open_option(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(settings) = self.option_settings(name, false, window, cx) {
            self.push_pane(Pane::Settings(settings), window, cx);
        }
    }

    fn push_pane(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        self.slash = None;
        self.hovered = None;
        self.panes.push(pane);
        let n = self.panes.len() - 1;
        if let Pane::Settings(settings) = &self.panes[n] {
            TagEditor::focus(&settings.editor.clone(), window, cx);
        } else if let Some(state) = self.input(Part::Text(n, 0)) {
            self.writing = Part::Text(n, 0);
            state.update(cx, |s, cx| {
                let end = s.value().len();
                s.set_selected_range(end..end, cx);
                s.focus(window, cx);
            });
        }
        self.refresh_pills(cx);
        cx.notify();
    }

    /// Shows the settings of the new field `name` on the pane of the condition on it.
    fn open_asked(&mut self, n: usize, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_asked(n, window, cx);
        let Some(settings) = self.option_settings(name, true, window, cx) else {
            return;
        };
        let editor = settings.editor.clone();
        if let Some(Pane::Condition { asked, .. }) = self.panes.get_mut(n) {
            *asked = Some(settings);
            TagEditor::focus(&editor, window, cx);
        }
        cx.notify();
    }

    fn close_asked(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Pane::Condition { asked, .. }) = self.panes.get_mut(n)
            && let Some(settings) = asked.take()
        {
            self.name_new(&settings, window, cx);
            cx.notify();
        }
    }

    /// Forgets the field that was just made for the condition on pane `n`, if `new`, the text
    /// to be, depends on another one instead.
    fn drop_asked(&mut self, n: usize, new: &str) {
        let Some(Pane::Condition { asked, .. }) = self.panes.get_mut(n) else {
            return;
        };
        let options = &mut self.options;
        asked.take_if(|settings| match &settings.target {
            Target::Option(name) if settings.is_new && !uses_option(options, new, name) => {
                options.retain(|o| o.name != *name);
                true
            }
            _ => false,
        });
    }

    fn option_settings(
        &self,
        name: &str,
        is_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Settings> {
        let field = self.options.iter().find(|o| o.name == name)?.clone();
        let snippet = self.snippet_for(Some(name), &self.text(cx), &self.tags(cx));
        let target = Target::Option(name.to_owned());
        Some(self.settings(
            Edit::Field(field, None),
            target,
            is_new,
            snippet,
            window,
            cx,
        ))
    }

    fn settings(
        &self,
        edit: Edit,
        target: Target,
        is_new: bool,
        snippet: tag_editor::Snippet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Settings {
        let editor = cx.new(|cx| TagEditor::new(edit, is_new, snippet, window, cx));
        let subscriptions = [
            cx.observe_in(&editor, window, |this, editor, window, cx| {
                this.sync_settings(&editor, window, cx);
            }),
            cx.subscribe_in(
                &editor,
                window,
                |this, editor, event: &tag_editor::Event, window, cx| match event {
                    tag_editor::Event::Submit => this.submit(editor, window, cx),
                    tag_editor::Event::DependOnNew(kind) => {
                        this.depend_on_new(editor, *kind, window, cx)
                    }
                },
            ),
        ];
        Settings {
            editor,
            target,
            is_new,
            _subscriptions: subscriptions,
        }
    }

    /// An input for each text of the condition number `index`.
    fn text_views(
        &self,
        index: usize,
        parts: &Parts,
        text: &str,
        all: &[Tag],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<TextView> {
        let fields = chips::fields(&self.options, all);
        let sources = parts.sources.iter().zip(&parts.spots).enumerate();
        sources
            .map(|(i, (source, spot))| {
                let (packed, _) = body_edit::pack(text, all, spot.clone());
                let hint = if i == 0 {
                    "The text to insert then"
                } else {
                    "The text to insert instead"
                };
                let state = cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .auto_grow(3, 12)
                        .placeholder(hint)
                        .default_value(packed.clone())
                });
                let rule = condition_of(source, &self.options).map(|source| {
                    let edit = match body_edit::simple_rule(&source, &fields) {
                        Some(rule) => Edit::Rule(rule, ChipKind::of(&branch(i, source))),
                        None => Edit::Tag(branch(i, source)),
                    };
                    let snippet = self.snippet_for(None, text, all);
                    let target = Target::Rule(index, i);
                    self.settings(edit, target, false, snippet, window, cx)
                });
                let subscriptions = [
                    cx.observe(&state, |this, _, cx| this.input_moved(cx)),
                    cx.subscribe_in(
                        &state,
                        window,
                        |this, state, event: &InputEvent, window, cx| match event {
                            InputEvent::Change => this.view_changed(state, window, cx),
                            InputEvent::PressEnter {
                                secondary: true, ..
                            } => this.finish_pane(window, cx),
                            _ => {}
                        },
                    ),
                ];
                TextView {
                    state,
                    known: packed,
                    rule,
                    _subscriptions: subscriptions,
                }
            })
            .collect()
    }

    /// What the settings for the field `name` need to know.
    fn snippet_for(&self, name: Option<&str>, text: &str, all: &[Tag]) -> tag_editor::Snippet {
        let depends = |name: &str| {
            all.iter()
                .any(|t| matches!(&t.kind, TagKind::If(s) | TagKind::ElseIf(s) if reads(s, name)))
        };
        tag_editor::Snippet {
            fields: chips::fields(&self.options, all),
            fixed_kind: name.is_some_and(depends),
            used_choices: name
                .map(|name| body_edit::used_choices(text, name))
                .unwrap_or_default(),
        }
    }

    /// Which pane `editor` is in, and what it's for.
    fn target_of(&self, editor: &Entity<TagEditor>) -> Option<(usize, Target)> {
        self.panes.iter().enumerate().find_map(|(n, pane)| {
            let mut all: Vec<&Settings> = match pane {
                Pane::Settings(settings) => vec![settings],
                Pane::Condition { texts, asked, .. } => {
                    let rules = texts.iter().filter_map(|t| t.rule.as_ref());
                    rules.chain(asked).collect()
                }
            };
            all.retain(|s| s.editor == *editor);
            Some((n, all.first()?.target.clone()))
        })
    }

    /// Takes what's set in `editor` over into the snippet, if it's valid.
    fn sync_settings(
        &mut self,
        editor: &Entity<TagEditor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((n, target)) = self.target_of(editor) else {
            return;
        };
        let Some(built) = editor.update(cx, |e, cx| e.build(cx)) else {
            return;
        };
        let (text, options, all) = (self.text(cx), self.options.clone(), self.tags(cx));
        let at = match &target {
            Target::Tag(number) => nth_tag(&all, *number).map(|t| t.range.clone()),
            Target::Rule(index, i) => body_edit::parts_of(&text, &all, *index)
                .and_then(|parts| parts.marks.get(*i).cloned()),
            Target::Option(_) => None,
        };
        let new = match built {
            Built::Tag(tag) => {
                let Some(range) = at.filter(|range| text[range.clone()] != tag) else {
                    return;
                };
                let mut new = text.clone();
                new.replace_range(range, &tag);
                match editor.read(cx).rule().map(|r| r.field.clone()) {
                    Some(name) => self.with_option(&name, new, cx),
                    None => {
                        if let Err(e) = parse_with(&self.options, &new)
                            && parse_with(&self.options, &text).is_ok()
                        {
                            let error = Some(e.kind.to_string());
                            editor.update(cx, |e, cx| e.set_error(error, cx));
                            return;
                        }
                        new
                    }
                }
            }
            Built::Field {
                field,
                style,
                renames,
            } => self.with_field(&text, at, *field, style, &renames),
        };
        if matches!(target, Target::Rule(..)) {
            self.drop_asked(n, &new);
        }
        if new == text && self.options == options {
            return;
        }
        self.begin_undo_group(cx);
        self.commit(&new, None, window, cx);
        editor.update(cx, |e, cx| e.applied(cx));
    }

    /// `text` with `field` changed everywhere, written with `style` at the tag at `at`.
    fn with_field(
        &mut self,
        text: &str,
        at: Option<Range<usize>>,
        mut field: Field,
        mut style: Style,
        renames: &[(String, String)],
    ) -> String {
        let all = tags_with(&self.options, text);
        let index = at.and_then(|at| all.iter().position(|t| t.range == at));
        let option = self.options.iter().position(|o| o.name == field.name);
        let mut new = body_edit::rename_choices(text, &field.name, renames);
        if let Some(index) = index
            && let Some(tag) = tags_with(&self.options, &new).get(index)
            && let TagKind::Field {
                field: was,
                first_use,
                ..
            } = &tag.kind
        {
            let source = if *first_use {
                field.to_tag_with(&style)
            } else {
                // The format where it's defined is the field's; here it's only this place's.
                if let FieldKind::Date { format } = &mut field.kind
                    && let FieldKind::Date { format: own } = &was.kind
                    && format != own
                {
                    style.format = Some(std::mem::replace(format, own.clone()));
                }
                TagKind::Field {
                    field: field.clone(),
                    first_use: false,
                    style,
                }
                .to_tag()
            };
            new.replace_range(tag.range.clone(), &source);
        }
        if let Some(option) = option {
            self.options[option] = Field {
                insert: matches!(field.kind, FieldKind::Toggle { .. }),
                ..field.clone()
            };
        }
        settle(&new, &self.options, std::slice::from_ref(&field))
    }

    /// Names a field that was just added after its label, which is what conditions and AI apps
    /// see.
    fn name_new(&mut self, settings: &Settings, window: &mut Window, cx: &mut Context<Self>) {
        let field = settings.editor.read(cx).field().cloned();
        let Some(field) = field.filter(|_| settings.is_new) else {
            return;
        };
        let taken = self.snippet_fields(cx);
        let name = field_name(field.label(), |n| {
            n != field.name && taken.iter().any(|f| f.name == n)
        });
        if name == field.name {
            return;
        }
        for option in self.options.iter_mut().filter(|o| o.name == field.name) {
            let label = option.label().to_owned();
            option.label = (label != name).then_some(label);
            option.name = name.clone();
        }
        let text = body_edit::rename_field(&self.text(cx), &field.name, &name);
        self.begin_undo_group(cx);
        self.commit(&text, None, window, cx);
    }

    /// Closes the panes from number `from` on.
    pub(super) fn close_panes(&mut self, from: usize, window: &mut Window, cx: &mut Context<Self>) {
        while self.panes.len() > from {
            let n = self.panes.len() - 1;
            self.close_asked(n, window, cx);
            // Naming a field refreshes the panes, which it can close.
            if n >= self.panes.len() {
                continue;
            }
            if let Some(Pane::Settings(settings)) = self.panes.pop() {
                self.name_new(&settings, window, cx);
            }
            self.writing = Part::Body;
            self.slash = None;
            self.hovered = None;
            cx.notify();
        }
        if self.panes.is_empty() {
            self.end_undo_group(cx);
        }
    }

    /// Undo takes back everything done in the side panel at once, up to the next edit in the
    /// body.
    fn begin_undo_group(&mut self, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.is_grouping, true) {
            self.body.update(cx, |s, _| s.begin_undo_group());
        }
    }

    fn end_undo_group(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.is_grouping) {
            self.body.update(cx, |s, _| s.end_undo_group());
        }
    }

    /// Done with the pane shown: back to the one before, or to writing after its pill.
    pub(super) fn finish_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.panes.len().checked_sub(1) else {
            return;
        };
        let key = self.key_of(top);
        self.close_panes(top, window, cx);
        // The caret stays if the user is writing already.
        if self.body.focus_handle(cx).is_focused(window) {
            return;
        }
        let at = key.and_then(|key| self.find(&key, cx)).or_else(|| {
            let below = self.key_of(self.panes.len().checked_sub(1)?)?;
            self.text_of(&below, 0, cx)
        });
        match at {
            Some(range) => self.put_caret(range.end, window, cx),
            None => self.body.update(cx, |s, cx| s.focus(window, cx)),
        }
    }

    /// Enter in one of the settings: done with those, so on to the text that they're for.
    fn submit(&mut self, editor: &Entity<TagEditor>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((n, target)) = self.target_of(editor) else {
            return;
        };
        if let Some(Pane::Condition { .. }) = self.panes.get(n) {
            let text = match target {
                Target::Rule(_, i) => i,
                _ => 0,
            };
            if let Some(range) = self.key_of(n).and_then(|key| self.text_of(&key, text, cx)) {
                self.put_caret(range.end, window, cx);
            }
            return;
        }
        self.finish_pane(window, cx);
    }

    /// What the pane number `n` is for: a tag, or a condition by its first tag.
    fn key_of(&self, n: usize) -> Option<Target> {
        Some(match self.panes.get(n)? {
            Pane::Settings(settings) => settings.target.clone(),
            Pane::Condition { index, .. } => Target::Rule(*index, 0),
        })
    }

    /// Where in the text that is; all of it, for a condition.
    fn find(&self, key: &Target, cx: &App) -> Option<Range<usize>> {
        let (text, all) = (self.text(cx), self.tags(cx));
        match key {
            Target::Tag(number) => Some(nth_tag(&all, *number)?.range.clone()),
            Target::Rule(index, _) => Some(body_edit::parts_of(&text, &all, *index)?.range),
            Target::Option(_) => None,
        }
    }

    /// Where the text number `i` of the condition `key` is.
    fn text_of(&self, key: &Target, i: usize, cx: &App) -> Option<Range<usize>> {
        let Target::Rule(index, _) = key else {
            return None;
        };
        let parts = body_edit::parts_of(&self.text(cx), &self.tags(cx), *index)?;
        parts.spots.get(i).cloned()
    }

    /// Whether something open still has to get its name.
    pub(super) fn is_naming(&self) -> bool {
        self.panes.iter().any(|pane| match pane {
            Pane::Settings(settings) => settings.is_new,
            Pane::Condition { asked, .. } => asked.as_ref().is_some_and(|s| s.is_new),
        })
    }

    // ---- Removing ----

    /// Removes what the topmost pane is open for. Of a condition, the text number `keep` stays.
    fn remove_open(&mut self, keep: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.panes.len().checked_sub(1).and_then(|n| self.key_of(n)) else {
            return;
        };
        if let Target::Option(name) = key {
            self.remove_option(name, window, cx);
            return;
        }
        self.finish_pane(window, cx);
        let (mut text, all) = (self.text(cx), self.tags(cx));
        let Some(range) = self.find(&key, cx) else {
            return;
        };
        let used = self.used_in(&range, &all);
        match key {
            Target::Rule(index, _) => {
                if let Some(parts) = body_edit::parts_of(&text, &all, index) {
                    text = parts.without(&text, keep);
                }
            }
            _ => text.replace_range(range.clone(), ""),
        }
        self.commit_removal(&text, used, window, cx);
        self.put_caret(range.start.min(text.len()), window, cx);
    }

    /// Removes the text number `i` of the topmost pane's condition.
    fn remove_text(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let top = self.panes.len().checked_sub(1);
        let Some(Target::Rule(index, _)) = top.and_then(|n| self.key_of(n)) else {
            return;
        };
        let (text, all) = (self.text(cx), self.tags(cx));
        let Some(mut parts) = body_edit::parts_of(&text, &all, index) else {
            return;
        };
        let used = self.used_in(&parts.range, &all);
        parts.remove(i);
        self.begin_undo_group(cx);
        self.commit_removal(&parts.put_in(&text), used, window, cx);
        if let Some(range) = self.text_of(&Target::Rule(index, 0), 0, cx) {
            self.put_caret(range.end, window, cx);
        }
    }

    /// The names of the options that the tags in `range` use.
    fn used_in(&self, range: &Range<usize>, all: &[Tag]) -> Vec<String> {
        let inside = all
            .iter()
            .filter(|t| range.start <= t.range.start && t.range.end <= range.end);
        let uses = |tag: &Tag, name: &str| match &tag.kind {
            TagKind::If(s) | TagKind::ElseIf(s) => reads(s, name),
            TagKind::Field { field, .. } => field.name == name,
            _ => false,
        };
        let inside: Vec<&Tag> = inside.collect();
        let is_used = |o: &&Field| inside.iter().any(|t| uses(t, &o.name));
        let options = self.options.iter().filter(is_used);
        options.map(|o| o.name.clone()).collect()
    }

    /// Makes `new` the text, after something was removed from it that used the options `used`.
    /// Those that nothing uses anymore go too.
    fn commit_removal(
        &mut self,
        new: &str,
        used: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fields = self.snippet_fields(cx);
        for name in used {
            if !uses_option(&self.options, new, &name) {
                self.options.retain(|o| o.name != name);
            }
        }
        self.commit(new, None, window, cx);
        self.keep_definitions(&fields, window, cx);
    }

    /// Adds `tags`, each an "or if" or "otherwise", to the topmost pane's condition, ready to
    /// write the first one's text.
    fn add_texts(&mut self, tags: &[TagKind], window: &mut Window, cx: &mut Context<Self>) {
        let Some(top) = self.panes.len().checked_sub(1) else {
            return;
        };
        let Some(Target::Rule(index, _)) = self.key_of(top) else {
            return;
        };
        let text = self.text(cx);
        let Some(mut parts) = body_edit::parts_of(&text, &self.tags(cx), index) else {
            return;
        };
        let added: Vec<usize> = tags.iter().map(|tag| parts.add(tag)).collect();
        self.begin_undo_group(cx);
        self.commit(&parts.put_in(&text), None, window, cx);
        let parts = body_edit::parts_of(&self.text(cx), &self.tags(cx), index);
        if let Some(spot) = added
            .first()
            .and_then(|i| parts.as_ref()?.spots.get(*i).cloned())
        {
            self.put_caret(spot.start, window, cx);
        }
    }

    /// Swaps two options in the order the form asks them.
    fn swap_options(&mut self, a: usize, b: usize, cx: &mut Context<Self>) {
        if a.max(b) < self.options.len() {
            self.options.swap(a, b);
            let text = self.text(cx);
            self.remember(&text);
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
        self.close_panes(0, window, cx);
        let text = body_edit::without_option(&self.options, &self.text(cx), name);
        self.options.retain(|o| o.name != name);
        self.commit(&text, None, window, cx);
    }

    /// Whether the text uses the option `name`.
    fn option_used(&self, name: &str, cx: &App) -> bool {
        uses_option(&self.options, &self.text(cx), name)
    }
}

/// Writes `new` in an input as one undoable edit of what's different. The caret stays where it
/// is.
fn write_to(
    state: &Entity<TextareaState>,
    new: &str,
    window: &mut Window,
    cx: &mut Context<Library>,
) {
    state.update(cx, |s, cx| {
        let old = s.value();
        let pills: Vec<Range<usize>> = s.tokens().iter().map(|t| t.range()).collect();
        let Some((range, text)) = body_edit::difference(&old, new, pills.into_iter()) else {
            return;
        };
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
    });
}

/// Whether it's a tag of a condition.
fn is_part(tag: &Tag) -> bool {
    body_edit::is_block_tag(tag)
}

/// The tag of this number, not counting those of conditions.
fn nth_tag(all: &[Tag], number: usize) -> Option<&Tag> {
    all.iter().filter(|t| !is_part(t)).nth(number)
}

fn count_ifs(all: &[Tag]) -> usize {
    let ifs = all.iter().filter(|t| matches!(t.kind, TagKind::If(_)));
    ifs.count()
}

/// The tag number `i` of a condition, which holds for `source`.
fn branch(i: usize, source: String) -> TagKind {
    if i == 0 {
        TagKind::If(source)
    } else {
        TagKind::ElseIf(source)
    }
}

/// What a condition's tag asks; `None` for an `{{#else}}`.
fn condition_of(source: &str, options: &[Field]) -> Option<String> {
    match tags_with(options, source).into_iter().next()?.kind {
        TagKind::If(source) | TagKind::ElseIf(source) => Some(source),
        _ => None,
    }
}
