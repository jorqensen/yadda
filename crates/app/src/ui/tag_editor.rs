//! The editor panel's settings for one tag: a field, an automatic value or optional text. It
//! shows only what that kind needs and builds the `{{…}}` source, so nobody has to know the
//! syntax. Formulas and other conditions are edited as that source.

use std::ops::Range;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, EventEmitter, FontWeight, Hsla, SharedString,
    Subscription, Window, div, prelude::*,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Disableable, Icon, IconName, Sizable, h_flex, v_flex};
use snippets_core::expr::{Condition, Rule, RuleOp};
use snippets_core::{
    Date, DateFormat, DateTime, Field, FieldKind, Optional, Shift, ShiftUnit, Style, TagKind,
    TextCase, Texts, field_name, parse, tags_with,
};

use super::body_edit;
use super::chips::{self, ChipKind};
use super::em;
use super::icons::AppIcon;

const DATE_FORMATS: &[&str] = &[
    "%Y-%m-%d",
    "%d/%m/%Y",
    "%m/%d/%Y",
    "%d.%m.%Y",
    "%e %B %Y",
    "%B %e, %Y",
    "%A %e %B",
    "%A %d/%m/%Y",
];
const TIME_FORMATS: &[&str] = &["%H:%M", "%I:%M %p", "%H:%M:%S"];
/// Separators between multiple choices, with how they're shown.
const SEPARATORS: &[(&str, &str)] = &[
    (", ", "A, B"),
    (" / ", "A / B"),
    ("; ", "A; B"),
    ("\n", "One per line"),
];
/// Shows what each case does to a text; it comes out different in all of them.
const CASE_EXAMPLE: &str = "order for Anna";
const DEFAULT_SEPARATOR: &str = ", ";

/// What the editor produced.
pub enum Built {
    /// A tag that replaces the one edited, or goes in at the caret.
    Tag(String),
    /// A field, with its texts if it inserts those instead of the answer.
    Field {
        field: Field,
        /// How it's written there. A date's format is in the field.
        style: Style,
        texts: Option<Texts>,
        /// Choices that were renamed (`Some`) or removed (`None`), by their old name.
        changes: Vec<(String, Option<String>)>,
    },
    /// Optional text, and the checkbox that decides about it if there is one: new or changed.
    Optional {
        optional: Optional,
        checkbox: Option<Field>,
    },
}

/// What happens in the editor that the snippet's editor has to act on.
pub enum Event {
    /// Enter was pressed in one of the inputs: apply the edit.
    Submit,
    /// A field's text changed: its chips need updating.
    TextChanged(Entity<TextareaState>),
    /// A chip in a field's text was clicked.
    EditIn(Entity<TextareaState>, Range<usize>),
    /// Something is to be added to a field's text, at its caret.
    AddTo(Entity<TextareaState>, ChipKind),
}

impl EventEmitter<Event> for TagEditor {}

/// What the editor needs to know about the snippet.
pub struct Snippet {
    /// The field stands in the text, so it's edited with what it inserts there. Otherwise
    /// it's an option that's edited by itself.
    pub placed: bool,
    /// The field is defined by this tag and inserts nothing there.
    pub only_asked: bool,
    /// A dropdown can insert a text per choice: this isn't inside another such text.
    pub can_have_texts: bool,
    /// Something depends on the field's type, so it stays.
    pub fixed_kind: bool,
    /// The texts the field inserts there, instead of its answer.
    pub texts: Option<Texts>,
    /// Optional text being edited or made: the text, and what's inserted otherwise.
    pub optional: Option<(String, String)>,
    /// The checkbox that decides about it.
    pub checkbox: Option<Field>,
    /// The field's answer that decides about it, instead of a checkbox of its own.
    pub rule: Option<Rule>,
    /// The source of a formula or condition that's edited as such.
    pub source: Option<String>,
    /// Field names already used, other than the edited field.
    pub taken: Vec<String>,
    /// Every field of the snippet.
    pub fields: Vec<Field>,
}

struct Choice {
    input: Entity<InputState>,
    default: bool,
    /// Its name when the editor opened.
    original: Option<String>,
    /// What it inserts, if the dropdown has its own texts.
    text: Entity<TextareaState>,
}

/// What a field inserts where it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Inserts {
    Answer,
    /// A text for each answer.
    Texts,
    /// It's only asked, for a formula or condition.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Before,
    After,
}

pub struct TagEditor {
    kind: ChipKind,
    is_new: bool,
    placed: bool,
    only_asked: bool,
    can_have_texts: bool,
    fixed_kind: bool,
    /// The field's name when editing one: kept, so other uses of it still match.
    original_name: Option<String>,
    taken: Vec<String>,
    fields: Vec<Field>,
    label: Entity<InputState>,
    default: Entity<InputState>,
    long_default: Entity<TextareaState>,
    choices: Vec<Choice>,
    date_format: String,
    time_format: String,
    separator: String,
    case: Option<TextCase>,
    /// Which way a date is moved, if it is: before it, or after it.
    moved: Option<Direction>,
    amount: Entity<InputState>,
    unit: ShiftUnit,
    inserts: Inserts,
    /// What a dropdown inserts for choices without a text, if it has that.
    other: Option<Entity<TextareaState>>,
    /// Choices the field had that were removed.
    removed: Vec<String>,
    /// A checkbox's starting state.
    checked: bool,
    /// The source of a formula or condition.
    source: Entity<TextareaState>,
    /// The answer that decides about optional text; without one it's a checkbox of its own.
    rule: Option<Rule>,
    /// Optional text, and what's inserted otherwise.
    text: Entity<TextareaState>,
    otherwise: Entity<TextareaState>,
    /// The text for "otherwise" is shown, though it may still be empty.
    has_otherwise: bool,
    /// The text was highlighted in the snippet.
    from_highlight: bool,
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl TagEditor {
    /// `existing` is the tag being edited; `None` makes a new one of `kind`.
    pub fn new(
        kind: ChipKind,
        existing: Option<&TagKind>,
        snippet: Snippet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let example = if kind == ChipKind::If || kind == ChipKind::Toggle {
            "e.g. Ask for payment"
        } else {
            "e.g. Customer name"
        };
        let label = cx.new(|cx| InputState::new(window, cx).placeholder(example));
        let default = cx.new(|cx| InputState::new(window, cx).placeholder("Optional"));
        let amount = cx.new(|cx| InputState::new(window, cx).default_value("7"));
        let subscriptions = [&label, &default, &amount]
            .map(|input| Self::watch(input, cx))
            .into();
        let mut this = Self {
            kind,
            is_new: existing.is_none() && snippet.checkbox.is_none() && snippet.source.is_none(),
            placed: snippet.placed,
            only_asked: snippet.only_asked,
            can_have_texts: snippet.can_have_texts,
            fixed_kind: snippet.fixed_kind,
            original_name: None,
            taken: snippet.taken,
            fields: snippet.fields,
            label,
            default,
            long_default: cx.new(|cx| TextareaState::new(window, cx).placeholder("Optional")),
            choices: Vec::new(),
            date_format: DATE_FORMATS[0].to_owned(),
            time_format: TIME_FORMATS[0].to_owned(),
            separator: DEFAULT_SEPARATOR.to_owned(),
            case: None,
            moved: None,
            amount,
            unit: ShiftUnit::Days,
            inserts: Inserts::Answer,
            other: None,
            removed: Vec::new(),
            checked: false,
            rule: snippet.rule,
            has_otherwise: false,
            from_highlight: false,
            source: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(4, 20)
                    .default_value(snippet.source.unwrap_or_default())
            }),
            text: Self::text_input("Text to include", window, cx),
            otherwise: Self::text_input("Nothing", window, cx),
            error: None,
            _subscriptions: subscriptions,
        };
        match existing {
            Some(tag) => this.load(tag, window, cx),
            None => this.set_kind(kind, window, cx),
        }
        if let Some(texts) = snippet.texts {
            this.load_texts(texts, window, cx);
        }
        if let Some((text, otherwise)) = snippet.optional {
            this.from_highlight = this.is_new;
            this.has_otherwise = !otherwise.is_empty();
            this.text.update(cx, |s, cx| s.set_value(text, window, cx));
            this.otherwise
                .update(cx, |s, cx| s.set_value(otherwise, window, cx));
        }
        if let Some(checkbox) = snippet.checkbox {
            this.load_field(&checkbox, window, cx);
        }
        for text in this.texts_inputs() {
            this.watch_text(&text, cx);
        }
        this
    }

    fn watch(input: &Entity<InputState>, cx: &mut Context<Self>) -> Subscription {
        cx.subscribe(input, |_, _, event: &InputEvent, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => cx.emit(Event::Submit),
            _ => {}
        })
    }

    fn text_input(
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 8)
                .placeholder(placeholder)
        })
    }

    fn watch_text(&mut self, text: &Entity<TextareaState>, cx: &mut Context<Self>) {
        let subscription = cx.subscribe(text, |_, text, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.emit(Event::TextChanged(text));
                cx.notify();
            }
        });
        self._subscriptions.push(subscription);
    }

    /// Every text the field can insert, whether it's shown now or not.
    pub fn texts_inputs(&self) -> Vec<Entity<TextareaState>> {
        self.choices
            .iter()
            .map(|c| &c.text)
            .chain(&self.other)
            .chain([&self.text, &self.otherwise])
            .cloned()
            .collect()
    }

    /// Fills in the texts the field inserts.
    fn load_texts(&mut self, texts: Texts, window: &mut Window, cx: &mut Context<Self>) {
        let mut set = |input: &Entity<TextareaState>, text: String| {
            input.update(cx, |s, cx| s.set_value(text, window, cx));
        };
        self.inserts = Inserts::Texts;
        for (value, text) in texts.choices {
            let choice = self
                .choices
                .iter()
                .find(|c| c.original.as_ref() == Some(&value));
            if let Some(choice) = choice {
                set(&choice.text, text);
            }
        }
        if !texts.other.is_empty() {
            let input = Self::text_input("Nothing", window, cx);
            input.update(cx, |s, cx| s.set_value(texts.other, window, cx));
            self.other = Some(input);
            for choice in &self.choices {
                choice.text.update(cx, |s, cx| {
                    s.set_placeholder("Same as any other choice", window, cx)
                });
            }
        }
    }

    /// One of the texts as edited.
    fn read_text(&self, input: &Entity<TextareaState>, cx: &App) -> Result<String, String> {
        let text = body_edit::unpack(&input.read(cx).value());
        if !body_edit::orphans(&tags_with(&self.fields, &text)).is_empty() {
            return Err("Optional text in here is missing its start or end.".to_owned());
        }
        if !body_edit::is_plain(&text) {
            return Err("This text can have fields, but no conditions or formulas.".to_owned());
        }
        Ok(text)
    }

    /// The texts as edited, if the field inserts those.
    fn texts(&self, cx: &App) -> Result<Option<Texts>, String> {
        if !self.placed || !self.has_texts() {
            return Ok(None);
        }
        let mut choices = Vec::new();
        for choice in &self.choices {
            let name = choice.input.read(cx).value().trim().to_owned();
            if !name.is_empty() {
                choices.push((name, self.read_text(&choice.text, cx)?));
            }
        }
        if choices.iter().all(|(_, text)| text.is_empty()) {
            return Err("Write a text for at least one choice.".to_owned());
        }
        let other = self.other.as_ref();
        let other = other.map(|o| self.read_text(o, cx)).transpose()?;
        Ok(Some(Texts {
            choices,
            other: other.unwrap_or_default(),
        }))
    }

    /// The name of the field being edited, or of the checkbox that decides.
    pub fn field(&self) -> Option<&str> {
        self.original_name.as_deref()
    }

    /// The optional text, as edited.
    pub fn optional_text(&self, cx: &App) -> String {
        body_edit::unpack(&self.text.read(cx).value())
    }

    pub fn kind(&self) -> ChipKind {
        self.kind
    }

    pub fn is_new(&self) -> bool {
        self.is_new
    }

    fn load_field(&mut self, field: &Field, window: &mut Window, cx: &mut Context<Self>) {
        self.original_name = Some(field.name.clone());
        if self.only_asked {
            self.inserts = Inserts::Nothing;
        }
        let label = field.label().to_owned();
        self.label
            .update(cx, |s, cx| s.set_value(label, window, cx));
        match &field.kind {
            FieldKind::Text { default } => {
                let value = default.clone().unwrap_or_default();
                self.default
                    .update(cx, |s, cx| s.set_value(value, window, cx));
            }
            FieldKind::Multiline { default } => {
                let value = default.clone().unwrap_or_default();
                self.long_default
                    .update(cx, |s, cx| s.set_value(value, window, cx));
            }
            FieldKind::Date { format } => self.date_format = format.to_source(),
            FieldKind::Select { options, default } => {
                for (i, option) in options.iter().enumerate() {
                    self.add_choice(option, *default == Some(i), window, cx);
                }
            }
            FieldKind::Multi {
                options,
                default,
                separator,
            } => {
                for (i, option) in options.iter().enumerate() {
                    self.add_choice(option, default.contains(&i), window, cx);
                }
                self.separator = separator.clone();
            }
            FieldKind::Toggle { default } => self.checked = *default,
        }
    }

    fn load(&mut self, tag: &TagKind, window: &mut Window, cx: &mut Context<Self>) {
        self.kind = ChipKind::of(tag);
        match tag {
            TagKind::Field { field, style, .. } => {
                self.load_field(field, window, cx);
                if let Some(format) = &style.format {
                    self.date_format = format.to_source();
                }
                self.case = style.case;
                self.load_shift(style.add, window, cx);
            }
            TagKind::Date { format, add } => {
                self.date_format = format.to_source();
                self.load_shift(*add, window, cx);
            }
            TagKind::Time(format) => self.time_format = format.to_source(),
            TagKind::Clipboard | TagKind::Cursor => {}
            // Edited as optional text or as source.
            TagKind::Formula(_)
            | TagKind::If(_)
            | TagKind::ElseIf(_)
            | TagKind::Else
            | TagKind::EndIf => {}
        }
    }

    fn load_shift(&mut self, add: Option<Shift>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(add) = add {
            self.moved = Some(if add.before {
                Direction::Before
            } else {
                Direction::After
            });
            self.unit = add.unit;
            let amount = add.amount().to_string();
            self.amount
                .update(cx, |s, cx| s.set_value(amount, window, cx));
        }
    }

    /// How far the date is moved, as edited.
    fn shift(&self, cx: &App) -> Result<Option<Shift>, String> {
        let Some(direction) = self.moved else {
            return Ok(None);
        };
        let amount = self.amount.read(cx).value().trim().parse().ok();
        amount
            .and_then(|n| Shift::new(n, self.unit, direction == Direction::Before))
            .map(Some)
            .ok_or_else(|| {
                format!(
                    "Write how many {}, from 1 to 9999.",
                    chips::unit_name(self.unit)
                )
            })
    }

    /// Focuses the first input of the current kind.
    pub fn focus(editor: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let this = editor.read(cx);
        if this.kind == ChipKind::Advanced {
            let input = this.source.clone();
            input.update(cx, |s, cx| s.focus(window, cx));
        } else if this.kind.is_field() || (this.kind == ChipKind::If && this.rule.is_none()) {
            let input = this.label.clone();
            input.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    fn add_choice(
        &mut self,
        name: &str,
        default: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let original = !name.is_empty();
        let name = name.to_owned();
        let text = name.clone();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(format!("Choice {}", self.choices.len() + 1))
                .default_value(text)
        });
        let label = if self.other.is_some() {
            "Same as any other choice"
        } else {
            "Nothing"
        };
        self.choices.push(Choice {
            input,
            default,
            original: original.then_some(name),
            text: Self::text_input(label, window, cx),
        });
    }

    /// The fields whose answer can decide about optional text.
    fn askable(&self) -> impl Iterator<Item = &Field> {
        self.fields
            .iter()
            // A condition can't read a name with a dash.
            .filter(|f| !RuleOp::for_field(&f.kind).is_empty() && !f.name.contains('-'))
    }

    /// The first thing that can be asked about `field`: a dropdown is its first choice, a
    /// text is filled in.
    fn rule_on(field: &Field) -> Option<Rule> {
        let value = match &field.kind {
            FieldKind::Select { options, .. } | FieldKind::Multi { options, .. } => {
                options.first().cloned().unwrap_or_default()
            }
            _ => String::new(),
        };
        Some(Rule {
            field: field.name.clone(),
            op: *RuleOp::for_field(&field.kind).first()?,
            value,
        })
    }

    fn set_kind(&mut self, kind: ChipKind, window: &mut Window, cx: &mut Context<Self>) {
        self.kind = kind;
        self.error = None;
        if kind != ChipKind::Select && self.inserts == Inserts::Texts {
            self.inserts = Inserts::Answer;
        }
        if matches!(kind, ChipKind::Select | ChipKind::Multi) {
            while self.choices.len() < 2 {
                self.add_choice("", false, window, cx);
            }
            if kind == ChipKind::Select {
                // A dropdown has at most one default.
                let mut seen = false;
                for c in &mut self.choices {
                    c.default &= !seen;
                    seen |= c.default;
                }
            }
        }
        if kind.is_field() {
            self.label.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    fn toggle_default(&mut self, index: usize, cx: &mut Context<Self>) {
        let single = self.kind == ChipKind::Select;
        for (i, c) in self.choices.iter_mut().enumerate() {
            if i == index {
                c.default = !c.default;
            } else if single {
                c.default = false;
            }
        }
        cx.notify();
    }

    /// The tag's source, or `None` (and an error shown) if something is missing.
    pub fn build(&mut self, cx: &mut Context<Self>) -> Option<Built> {
        let result = self.try_build(cx);
        self.error = result.as_ref().err().map(|e| SharedString::from(e.clone()));
        cx.notify();
        result.ok()
    }

    /// The source as edited, if it's valid in the snippet.
    fn checked_source(&self, cx: &App) -> Result<String, String> {
        let source = self.source.read(cx).value().to_string();
        if source.trim().is_empty() {
            return Err("Use Remove to delete it.".to_owned());
        }
        let own = body_edit::definitions(&source);
        let outside: String = self
            .fields
            .iter()
            .filter(|f| !own.iter().any(|(o, defined)| *defined && o.name == f.name))
            .map(Field::to_tag)
            .collect();
        parse(&(outside + &source)).map_err(|e| e.kind.to_string())?;
        Ok(source)
    }

    /// The field's name in the source, and its label if that differs. `None` without a label.
    fn name_and_label(&self, cx: &App) -> Option<(String, Option<String>)> {
        let label = self.label.read(cx).value().trim().to_owned();
        if label.is_empty() {
            return None;
        }
        let name = self
            .original_name
            .clone()
            .unwrap_or_else(|| field_name(&label, |n| self.taken.iter().any(|t| t == n)));
        Some((name.clone(), (label != name).then_some(label)))
    }

    fn try_build(&self, cx: &App) -> Result<Built, String> {
        let format = |src: &str| DateFormat::parse(src).map_err(|_| "That format isn't valid.");
        let field_kind = match self.kind {
            ChipKind::Today => {
                return Ok(Built::Tag(
                    TagKind::Date {
                        format: format(&self.date_format)?,
                        add: self.shift(cx)?,
                    }
                    .to_tag(),
                ));
            }
            ChipKind::Time => {
                return Ok(Built::Tag(
                    TagKind::Time(format(&self.time_format)?).to_tag(),
                ));
            }
            ChipKind::Clipboard => return Ok(Built::Tag(TagKind::Clipboard.to_tag())),
            ChipKind::Cursor => return Ok(Built::Tag(TagKind::Cursor.to_tag())),
            ChipKind::Advanced => return Ok(Built::Tag(self.checked_source(cx)?)),
            ChipKind::If => {
                let checkbox = if self.rule.is_none() {
                    let (name, label) = self.name_and_label(cx).ok_or("Write a question.")?;
                    Some(Field {
                        name,
                        label,
                        insert: true,
                        kind: FieldKind::Toggle {
                            default: self.checked,
                        },
                    })
                } else {
                    None
                };
                let condition = match (&self.rule, &checkbox) {
                    (Some(rule), _) => Condition {
                        any: false,
                        rules: vec![rule.clone()],
                    }
                    .to_source(),
                    (None, Some(field)) => field.name.clone(),
                    (None, None) => return Err("Choose what it depends on.".to_owned()),
                };
                let text = self.read_text(&self.text, cx)?;
                let otherwise = self.read_text(&self.otherwise, cx)?;
                if text.is_empty() && otherwise.is_empty() {
                    return Err("Write the text to include.".to_owned());
                }
                return Ok(Built::Optional {
                    optional: Optional {
                        condition,
                        text,
                        otherwise,
                    },
                    checkbox,
                });
            }
            ChipKind::ElseIf => return Err("This is part of other optional text.".to_owned()),
            ChipKind::Else => return Ok(Built::Tag(TagKind::Else.to_tag())),
            ChipKind::EndIf => return Ok(Built::Tag(TagKind::EndIf.to_tag())),
            ChipKind::Text => FieldKind::Text {
                default: non_empty(self.default.read(cx).value().to_string()),
            },
            ChipKind::Multiline => FieldKind::Multiline {
                default: non_empty(self.long_default.read(cx).value().to_string()),
            },
            ChipKind::Date => FieldKind::Date {
                format: format(&self.date_format)?,
            },
            ChipKind::Toggle => FieldKind::Toggle {
                default: self.checked,
            },
            ChipKind::Select | ChipKind::Multi => {
                let mut options = Vec::new();
                let mut defaults = Vec::new();
                for c in &self.choices {
                    let text = c.input.read(cx).value().trim().to_owned();
                    if text.is_empty() {
                        continue;
                    }
                    if options.contains(&text) {
                        return Err("Each choice must be different.".to_owned());
                    }
                    if c.default {
                        defaults.push(options.len());
                    }
                    options.push(text);
                }
                if options.is_empty() {
                    return Err("Add at least one choice.".to_owned());
                }
                if self.kind == ChipKind::Select {
                    FieldKind::Select {
                        options,
                        default: defaults.first().copied(),
                    }
                } else {
                    FieldKind::Multi {
                        options,
                        default: defaults,
                        separator: self.separator.clone(),
                    }
                }
            }
        };
        let (name, label) = self.name_and_label(cx).ok_or("Give the field a name.")?;
        let toggle = matches!(field_kind, FieldKind::Toggle { .. });
        let texts = self.texts(cx)?;
        let insert = self.inserts != Inserts::Nothing;
        let mut style = Style::default();
        if self.placed && self.inserts == Inserts::Answer {
            match self.kind {
                ChipKind::Date => style.add = self.shift(cx)?,
                ChipKind::Toggle => {}
                _ => style.case = self.case,
            }
        }
        let field = Field {
            label,
            name,
            insert: insert || toggle,
            kind: field_kind,
        };
        let removed = self.removed.iter().map(|old| (old.clone(), None));
        let renamed = self.choices.iter().filter_map(|c| {
            let name = c.input.read(cx).value().trim().to_owned();
            let old = c.original.clone().filter(|old| *old != name)?;
            Some((old, (!name.is_empty()).then_some(name)))
        });
        Ok(Built::Field {
            changes: removed.chain(renamed).collect(),
            field,
            style,
            texts,
        })
    }

    /// A button with a menu to pick one of `items` from, the one at `current` shown on it.
    fn picker<T: Clone + 'static>(
        &self,
        id: &'static str,
        items: Vec<(String, T)>,
        current: Option<usize>,
        set: impl Fn(&mut Self, T) + Clone + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.picker_with_examples(id, items, current, |_| None, set, cx)
    }

    /// A [`Self::picker`] with an example next to each item in the menu.
    fn picker_with_examples<T: Clone + 'static>(
        &self,
        id: &'static str,
        items: Vec<(String, T)>,
        current: Option<usize>,
        example: fn(&T) -> Option<String>,
        set: impl Fn(&mut Self, T) + Clone + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        let label = current.and_then(|i| items.get(i)).map(|(l, _)| l.clone());
        Button::new(id)
            .small()
            .outline()
            .max_w_full()
            .label(label.unwrap_or_default())
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for (i, (label, value)) in items.iter().enumerate() {
                    let (this, value, set) = (this.clone(), value.clone(), set.clone());
                    let item = match example(&value) {
                        Some(example) => {
                            let name = label.clone();
                            PopupMenuItem::element(move |_, _| {
                                h_flex()
                                    .child(div().w(em(150.)).child(name.clone()))
                                    .child(div().opacity(0.6).child(example.clone()))
                            })
                            .accessibility_label(label.clone())
                        }
                        None => PopupMenuItem::new(label.clone()),
                    };
                    menu = menu.item(item.checked(Some(i) == current).on_click(move |_, _, cx| {
                        let _ = this.update(cx, |e, cx| {
                            set(e, value.clone());
                            e.error = None;
                            cx.notify();
                        });
                    }));
                }
                menu
            })
            .into_any_element()
    }

    /// What kind of form element it is; it can be changed.
    fn kind_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let current = self.kind;
        Button::new("kind")
            .small()
            .outline()
            .icon(current.icon())
            .label(current.name())
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for kind in ChipKind::FIELDS {
                    let this = this.clone();
                    menu = menu.item(
                        PopupMenuItem::new(kind.name())
                            .icon(kind.icon())
                            .checked(kind == current)
                            .on_click(move |_, window, cx| {
                                let _ = this.update(cx, |e, cx| e.set_kind(kind, window, cx));
                            }),
                    );
                }
                menu
            })
    }

    /// "written as": the formats as examples, of the day that would be inserted now.
    fn format_line(
        &self,
        presets: &[&'static str],
        current: &str,
        set: fn(&mut Self, String),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let add = match self.kind {
            ChipKind::Time => None,
            _ => self.shift(cx).ok().flatten(),
        };
        let now = snippets_win::local_now().map(|now| moved_by(now, add));
        let mut sources: Vec<String> = presets.iter().map(|s| (*s).to_owned()).collect();
        if !sources.iter().any(|s| s == current) {
            sources.push(current.to_owned());
        }
        let index = sources.iter().position(|s| s == current);
        let items = sources
            .into_iter()
            .map(|source| (example(&source, now), source))
            .collect();
        sentence()
            .child(words("written as", cx))
            .child(self.picker("format", items, index, set, cx))
            .into_any_element()
    }

    /// Which day is inserted: `itself`, or some time before or after it.
    fn day_line(&self, itself: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let days: Vec<(String, Option<Direction>)> = vec![
            (itself.to_owned(), None),
            (format!("after {itself}"), Some(Direction::After)),
            (format!("before {itself}"), Some(Direction::Before)),
        ];
        let index = days.iter().position(|(_, d)| *d == self.moved);
        let units: Vec<(String, ShiftUnit)> = ShiftUnit::ALL
            .into_iter()
            .map(|u| (chips::unit_name(u).to_owned(), u))
            .collect();
        let unit = units.iter().position(|(_, u)| *u == self.unit);
        sentence()
            .when(self.moved.is_some(), |d| {
                d.child(div().w(em(48.)).child(Input::new(&self.amount).small()))
                    .child(self.picker("unit", units, unit, |e, u| e.unit = u, cx))
            })
            .child(self.picker("day", days, index, |e, d| e.moved = d, cx))
            .into_any_element()
    }

    /// The choices of a dropdown or multiple choice, by name.
    fn choices(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let removable = self.choices.len() > 1;
        v_flex()
            .gap_1p5()
            .children(self.choices.iter().enumerate().map(|(i, c)| {
                h_flex()
                    .gap_1()
                    .child(div().flex_1().min_w_0().child(Input::new(&c.input).small()))
                    .child(
                        Button::new(("default", i))
                            .small()
                            .icon(IconName::Check)
                            .tooltip("Chosen to begin with")
                            .map(|b| if c.default { b.primary() } else { b.ghost() })
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.toggle_default(i, cx)),
                            ),
                    )
                    .child(
                        Button::new(("remove", i))
                            .small()
                            .ghost()
                            .icon(IconName::Close)
                            .tooltip("Remove choice")
                            .disabled(!removable)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.choices.len() > 1 {
                                    let choice = this.choices.remove(i);
                                    this.removed.extend(choice.original);
                                    cx.notify();
                                }
                            })),
                    )
            }))
            .child(
                div().child(
                    Button::new("add-choice")
                        .small()
                        .ghost()
                        .icon(AppIcon::Plus)
                        .label("Add choice")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add_choice("", false, window, cx);
                            if let Some(c) = this.choices.last() {
                                c.input.update(cx, |s, cx| s.focus(window, cx));
                                let text = c.text.clone();
                                this.watch_text(&text, cx);
                            }
                            cx.notify();
                        })),
                ),
            )
    }

    /// What each choice of a dropdown inserts.
    fn choice_texts(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut boxes = Vec::new();
        for (i, choice) in self.choices.iter().enumerate() {
            let name = choice.input.read(cx).value().trim().to_owned();
            let title = if name.is_empty() {
                format!("Choice {}", i + 1)
            } else {
                name
            };
            boxes.push(self.text_box(("choice-text", i), title, &choice.text, cx));
        }
        if let Some(other) = &self.other {
            let id = ("choice-text", usize::MAX);
            boxes.push(self.text_box(id, "Any other choice", other, cx));
        }
        v_flex().gap_3().children(boxes).into_any_element()
    }

    fn has_texts(&self) -> bool {
        self.kind == ChipKind::Select && self.inserts == Inserts::Texts
    }

    /// One of the texts a dropdown inserts, with its title.
    fn text_box(
        &self,
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        text: &Entity<TextareaState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .child(title.into()),
                    )
                    .child(self.add_to_text(id, text, cx)),
            )
            .child(self.text_area(text, cx))
            .into_any_element()
    }

    /// The button that adds a field to `text`.
    fn add_to_text(
        &self,
        id: impl Into<ElementId>,
        text: &Entity<TextareaState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (this, text) = (cx.entity().downgrade(), text.clone());
        Button::new(id)
            .ghost()
            .xsmall()
            .icon(AppIcon::Plus)
            .tooltip("Add a field to this text")
            .dropdown_menu(move |menu, _, _| {
                let (this, text) = (this.clone(), text.clone());
                kinds_menu(menu, None, move |kind, _, cx| {
                    let _ = this.update(cx, |_, cx| cx.emit(Event::AddTo(text.clone(), kind)));
                })
            })
            .into_any_element()
    }

    /// A text that's inserted. It's written like the snippet itself: with chips.
    fn text_area(
        &self,
        text: &Entity<TextareaState>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (this, clicked) = (cx.entity().downgrade(), text.clone());
        Textarea::new(text)
            .token(chips::render_token)
            .on_token_click(move |event, _, cx| {
                let range = event.range();
                let _ = this.update(cx, |_, cx| cx.emit(Event::EditIn(clicked.clone(), range)));
            })
    }

    /// What's inserted of a field's answer, as a sentence: "the answer" "written" "Uppercase".
    fn answer_lines(&self, cx: &mut Context<Self>) -> AnyElement {
        let answer = match self.kind {
            ChipKind::Multi => "the answers",
            _ => "the answer",
        };
        let mut options = vec![(answer.to_owned(), Inserts::Answer)];
        if self.kind == ChipKind::Select && (self.can_have_texts || self.inserts == Inserts::Texts)
        {
            options.push(("a text per choice".to_owned(), Inserts::Texts));
        }
        if self.only_asked {
            options.push(("nothing".to_owned(), Inserts::Nothing));
        }
        let index = options.iter().position(|(_, i)| *i == self.inserts);
        let is_answer = self.inserts == Inserts::Answer;
        let what = if options.len() > 1 {
            Some(self.picker("inserts", options, index, |e, i| e.inserts = i, cx))
        } else if self.kind == ChipKind::Date {
            None
        } else {
            Some(words(answer, cx))
        };
        let lines = v_flex().gap_2();
        if self.kind == ChipKind::Date {
            return lines
                .children(what)
                .when(is_answer, |d| {
                    d.child(self.day_line("the date", cx))
                        .child(self.date_format_line(cx))
                })
                .into_any_element();
        }
        let cases: Vec<(String, Option<TextCase>)> = std::iter::once(None)
            .chain(TextCase::ALL.map(Some))
            .map(|c| (chips::case_name(c).to_owned(), c))
            .collect();
        let case = cases.iter().position(|(_, c)| *c == self.case);
        lines
            .child(sentence().children(what).when(is_answer, |d| {
                d.child(words("written", cx))
                    .child(self.picker_with_examples(
                        "case",
                        cases,
                        case,
                        |case| {
                            Some(case.map_or(CASE_EXAMPLE.to_owned(), |c| c.apply(CASE_EXAMPLE)))
                        },
                        |e, c| e.case = c,
                        cx,
                    ))
            }))
            .when(self.kind == ChipKind::Multi && is_answer, |d| {
                d.child(self.separator_line(cx))
            })
            .when(self.has_texts(), |d| d.child(self.choice_texts(cx)))
            .into_any_element()
    }

    fn date_format_line(&self, cx: &mut Context<Self>) -> AnyElement {
        self.format_line(
            DATE_FORMATS,
            &self.date_format,
            |this, f| this.date_format = f,
            cx,
        )
    }

    /// How several choices are joined.
    fn separator_line(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut options: Vec<(String, String)> = SEPARATORS
            .iter()
            .map(|(s, label)| ((*label).to_owned(), (*s).to_owned()))
            .collect();
        if !options.iter().any(|(_, s)| *s == self.separator) {
            options.push((format!("A{}B", self.separator), self.separator.clone()));
        }
        let index = options.iter().position(|(_, s)| *s == self.separator);
        sentence()
            .child(words("joined like", cx))
            .child(self.picker("separator", options, index, |e, s| e.separator = s, cx))
            .into_any_element()
    }

    /// A field as a path: what the form asks, then what's inserted.
    fn field_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let color = theme.blue;
        let name = Input::new(&self.label).small();
        let choices = matches!(self.kind, ChipKind::Select | ChipKind::Multi)
            .then(|| self.choices(cx).into_any_element());
        let labelled = |title: &'static str, content: AnyElement| {
            v_flex().gap_1().child(hint_text(title, cx)).child(content)
        };
        let form = question_frame(cx).gap_3().child(labelled(
            "In the form, it asks for",
            name.into_any_element(),
        ));
        let filled = "Already filled in with";
        let form = match self.kind {
            ChipKind::Text => form.child(labelled(
                filled,
                Input::new(&self.default).small().into_any_element(),
            )),
            ChipKind::Multiline => form.child(labelled(
                filled,
                Textarea::new(&self.long_default)
                    .h(em(72.))
                    .into_any_element(),
            )),
            ChipKind::Date => form.child(hint_text("It starts at today.", cx)),
            ChipKind::Select => form.children(choices.map(|c| labelled("Pick one of", c))),
            _ => form.children(choices.map(|c| labelled("Pick any of", c))),
        };
        v_flex()
            .child(
                step(Dot::Filled, "Ask", "", !self.placed, color, cx)
                    .when(!self.fixed_kind, |d| {
                        d.child(div().child(self.kind_menu(cx)))
                    })
                    .child(form)
                    .when(!self.placed, |d| {
                        d.child(hint_text(
                            "What it inserts is set where it stands in the text.",
                            cx,
                        ))
                    }),
            )
            .when(self.placed, |d| {
                d.child(
                    step(Dot::Hollow, "Insert", "", true, color, cx).child(self.answer_lines(cx)),
                )
            })
            .into_any_element()
    }

    /// Optional text as a path, read from the top: when, what's inserted, and otherwise.
    fn optional_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let (muted, color) = (cx.theme().muted_foreground, cx.theme().magenta);
        let insert_hint = if self.from_highlight {
            "the text you highlighted"
        } else {
            ""
        };
        let otherwise = if self.has_otherwise {
            step(Dot::Hollow, "Otherwise", "", true, color, cx)
                .child(
                    // On the title's line.
                    h_flex()
                        .absolute()
                        .top_0()
                        .right_0()
                        .child(self.add_to_text("otherwise-add", &self.otherwise, cx))
                        .child(
                            Button::new("otherwise-remove")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .tooltip("Insert nothing")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.has_otherwise = false;
                                    this.otherwise
                                        .update(cx, |s, cx| s.set_value("", window, cx));
                                    cx.notify();
                                })),
                        ),
                )
                .child(self.text_area(&self.otherwise, cx))
        } else {
            step(Dot::Dashed, "Otherwise", "insert nothing", true, color, cx).child(
                div().child(
                    Button::new("otherwise-show")
                        .ghost()
                        .small()
                        .icon(AppIcon::Plus)
                        .label("Insert something else")
                        .text_color(muted)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.has_otherwise = true;
                            this.otherwise.update(cx, |s, cx| s.focus(window, cx));
                            cx.notify();
                        })),
                ),
            )
        };
        v_flex()
            .child(
                step(Dot::Filled, "When", "", false, color, cx)
                    .child(self.when_line(cx))
                    .when(self.rule.is_none(), |d| d.child(self.question_box(cx))),
            )
            .child(
                step(Dot::Hollow, "Insert", insert_hint, false, color, cx)
                    .child(div().absolute().top_0().right_0().child(self.add_to_text(
                        "optional-add",
                        &self.text,
                        cx,
                    )))
                    .child(self.text_area(&self.text, cx)),
            )
            .child(otherwise)
            .into_any_element()
    }

    /// What decides about optional text, as a sentence to pick from: "Status" "is" "Overdue".
    fn when_line(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let line = sentence();
        let checkbox = if self.original_name.is_some() {
            "Checkbox"
        } else {
            "New checkbox"
        };
        let name = self.rule.as_ref().map(|r| r.field.clone());
        let field = self
            .fields
            .iter()
            .find(|f| Some(&f.name) == name.as_ref())
            .cloned();
        // The checkbox being edited is the first item already.
        let fields: Vec<Field> = self
            .askable()
            .filter(|f| Some(&f.name) != self.original_name.as_ref())
            .cloned()
            .collect();
        let (icon, label) = match (&field, &name) {
            (Some(f), _) => (ChipKind::of_field(&f.kind).icon(), f.label().to_owned()),
            (None, Some(name)) => (ChipKind::If.icon(), name.clone()),
            (None, None) => (ChipKind::Toggle.icon(), checkbox.to_owned()),
        };
        let subject = Button::new("when-field")
            .small()
            .outline()
            .max_w_full()
            .icon(icon)
            .label(label)
            .dropdown_caret(true)
            .dropdown_menu({
                move |menu, _, _| {
                    let own = this.clone();
                    let mut menu = menu.item(
                        PopupMenuItem::new(checkbox)
                            .icon(ChipKind::Toggle.icon())
                            .checked(name.is_none())
                            .on_click(move |_, window, cx| {
                                let _ = own.update(cx, |e, cx| {
                                    e.rule = None;
                                    e.error = None;
                                    e.label.update(cx, |s, cx| s.focus(window, cx));
                                    cx.notify();
                                });
                            }),
                    );
                    if !fields.is_empty() {
                        menu = menu.separator();
                    }
                    for field in &fields {
                        let (this, rule) = (this.clone(), Self::rule_on(field));
                        menu = menu.item(
                            PopupMenuItem::new(field.label().to_owned())
                                .icon(ChipKind::of_field(&field.kind).icon())
                                .checked(Some(&field.name) == name.as_ref())
                                .on_click(move |_, _, cx| {
                                    let _ = this.update(cx, |e, cx| {
                                        e.rule = rule.clone();
                                        e.error = None;
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    menu
                }
            });
        let line = line.child(subject);
        let Some(rule) = &self.rule else {
            return line
                .child(words(RuleOp::IsOn.label(), cx))
                .into_any_element();
        };
        let kind = field.map(|f| f.kind);
        let ops = kind.as_ref().map_or(&[][..], RuleOp::for_field);
        let ops: Vec<(String, RuleOp)> =
            ops.iter().map(|op| (op.label().to_owned(), *op)).collect();
        let op = ops.iter().position(|(_, op)| *op == rule.op);
        let set_op = |e: &mut Self, op| {
            if let Some(rule) = &mut e.rule {
                rule.op = op;
            }
        };
        let choices = match kind {
            Some(FieldKind::Select { options, .. } | FieldKind::Multi { options, .. })
                if rule.op.takes_value() =>
            {
                Some(options)
            }
            _ => None,
        };
        let line = line.child(self.picker("when-op", ops, op, set_op, cx));
        let Some(choices) = choices else {
            return line.into_any_element();
        };
        let choice = choices.iter().position(|c| *c == rule.value);
        let choices = choices.into_iter().map(|c| (c.clone(), c)).collect();
        let set_value = |e: &mut Self, value| {
            if let Some(rule) = &mut e.rule {
                rule.value = value;
            }
        };
        line.child(self.picker("when-value", choices, choice, set_value, cx))
            .into_any_element()
    }

    /// A checkbox's question, written where it stands in the form.
    fn question_box(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let mark = Checkbox::new("question-mark")
            .checked(self.checked)
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.checked = *checked;
                cx.notify();
            }));
        question_frame(cx)
            .gap_2()
            .child(hint_text("In the form, it asks", cx))
            .child(
                h_flex().gap_2().child(mark).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .border_b_1()
                        .border_color(theme.primary)
                        .child(Input::new(&self.label).small().appearance(false)),
                ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(self.checked_box(cx).xsmall()),
            )
            .into_any_element()
    }

    /// Whether the form's checkbox starts ticked.
    fn checked_box(&self, cx: &mut Context<Self>) -> Checkbox {
        Checkbox::new("checked")
            .label("Ticked to begin with")
            .checked(self.checked)
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.checked = *checked;
                cx.notify();
            }))
    }

    fn settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (blue, muted) = (theme.blue, theme.muted_foreground);
        match self.kind {
            ChipKind::Text
            | ChipKind::Multiline
            | ChipKind::Date
            | ChipKind::Select
            | ChipKind::Multi => self.field_settings(cx),
            ChipKind::Toggle => step(Dot::Filled, "Ask", "", true, blue, cx)
                .child(self.question_box(cx))
                .into_any_element(),
            ChipKind::Today => step(Dot::Hollow, "Insert", "", true, muted, cx)
                .child(self.day_line("today", cx))
                .child(self.date_format_line(cx))
                .into_any_element(),
            ChipKind::Time => step(Dot::Hollow, "Insert", "the time now", true, muted, cx)
                .child(self.format_line(
                    TIME_FORMATS,
                    &self.time_format,
                    |this, f| this.time_format = f,
                    cx,
                ))
                .into_any_element(),
            ChipKind::Clipboard => step(
                Dot::Hollow,
                "Insert",
                "the text you last copied",
                true,
                muted,
                cx,
            )
            .into_any_element(),
            ChipKind::Cursor => hint_text(
                "Where the cursor ends up after inserting. A snippet can have one.",
                cx,
            ),
            ChipKind::Advanced => section(
                "Source",
                "A formula or condition, which can only be changed as text.",
                cx,
            )
            .child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(Textarea::new(&self.source)),
            )
            .into_any_element(),
            ChipKind::If => self.optional_settings(cx),
            ChipKind::ElseIf | ChipKind::Else | ChipKind::EndIf => {
                hint_text("Part of optional text.", cx)
            }
        }
    }
}

impl Render for TagEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        v_flex()
            .gap_5()
            .child(self.settings(cx))
            .when_some(self.error.clone(), |d, error| {
                d.child(
                    h_flex()
                        .gap_1p5()
                        .items_start()
                        .text_sm()
                        .text_color(theme.danger)
                        .child(Icon::new(IconName::CircleAlert).small().flex_none())
                        .child(error),
                )
            })
    }
}

/// Adds what a text can have to `menu`, in groups. `taken` is one it can't have again.
pub fn kinds_menu(
    mut menu: PopupMenu,
    taken: Option<ChipKind>,
    pick: impl Fn(ChipKind, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let groups: [&[ChipKind]; 2] = [&ChipKind::FIELDS, &ChipKind::VALUES];
    for (i, kinds) in groups.into_iter().enumerate() {
        if i > 0 {
            menu = menu.separator();
        }
        for &kind in kinds {
            let pick = pick.clone();
            menu = menu.item(
                PopupMenuItem::new(kind.name())
                    .icon(kind.icon())
                    .disabled(taken == Some(kind))
                    .on_click(move |_, window, cx| pick(kind, window, cx)),
            );
        }
    }
    menu
}

fn non_empty(s: String) -> Option<String> {
    (!s.trim().is_empty()).then_some(s)
}

/// `source` applied to now, e.g. `21/12/2026`.
fn example(source: &str, now: Option<DateTime>) -> String {
    match (DateFormat::parse(source), now) {
        (Ok(format), Some(now)) => format.format(now).trim().to_owned(),
        _ => source.to_owned(),
    }
}

/// `now`, on the day it's moved to.
fn moved_by(now: DateTime, add: Option<Shift>) -> DateTime {
    let date: Date = add.map_or(now.date(), |add| add.apply(now.date()));
    DateTime::new(date, now.hour(), now.minute(), now.second()).unwrap_or(now)
}

/// A line of a step that reads as a sentence, of words and things to pick.
fn sentence() -> gpui::Div {
    h_flex().flex_wrap().gap_1p5()
}

fn words(text: &'static str, cx: &App) -> AnyElement {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

/// The box around what's seen in the form.
fn question_frame(cx: &App) -> gpui::Div {
    let theme = cx.theme();
    v_flex()
        .p_2p5()
        .rounded_md()
        .border_1()
        .border_color(theme.border)
        .bg(theme.muted.opacity(0.4))
}

/// How a step of a path is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dot {
    /// Something decides here.
    Filled,
    /// Something is inserted here.
    Hollow,
    /// Nothing here yet.
    Dashed,
}

/// One step of a path: a dot on a line that runs on to the next step, unless it's the
/// `last`, with a title and what's added as children. More steps can follow each other, so
/// longer logic never has to nest.
fn step(
    dot: Dot,
    title: &'static str,
    hint: &'static str,
    last: bool,
    color: Hsla,
    cx: &App,
) -> gpui::Div {
    let theme = cx.theme();
    v_flex()
        .relative()
        .pl(em(26.))
        .gap_2()
        .when(!last, |d| {
            d.pb(em(20.)).child(
                div()
                    .absolute()
                    .left(em(6.))
                    .top(em(8.))
                    // Into the next step's dot.
                    .bottom(em(-8.))
                    .w(em(2.))
                    .bg(color.opacity(0.45)),
            )
        })
        .child(
            div()
                .absolute()
                .left(em(1.))
                .top(em(4.))
                .size(em(12.))
                .rounded_full()
                .border_2()
                .border_color(color)
                .bg(match dot {
                    Dot::Filled => color,
                    _ => theme.background,
                })
                .when(dot == Dot::Dashed, |d| {
                    d.border_dashed().border_color(color.opacity(0.7))
                }),
        )
        .child(
            h_flex()
                .min_h(em(20.))
                .gap_2()
                .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
                .when(!hint.is_empty(), |d| d.child(hint_text(hint, cx))),
        )
}

/// A titled group, with an optional one-line explanation under the title.
pub fn section(title: &'static str, hint: &'static str, cx: &App) -> gpui::Div {
    v_flex()
        .gap_1p5()
        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
        .when(!hint.is_empty(), |d| d.child(hint_text(hint, cx)))
}

pub fn hint_text(text: &'static str, cx: &App) -> AnyElement {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

/// A selectable pill: a kind or format choice.
pub fn pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: Option<AppIcon>,
    selected: bool,
    enabled: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .h(em(28.))
        .px_2p5()
        .gap_1p5()
        .rounded_md()
        .border_1()
        .text_sm()
        .map(|d| {
            if selected {
                d.bg(theme.primary)
                    .border_color(theme.primary)
                    .text_color(theme.primary_foreground)
            } else {
                d.bg(theme.background).border_color(theme.input)
            }
        })
        .map(|d| {
            if enabled {
                d.cursor_pointer()
                    .when(!selected, |d| d.hover(|d| d.bg(theme.accent)))
            } else {
                d.opacity(0.45)
            }
        })
        .when_some(icon, |d, icon| d.child(Icon::new(icon).small()))
        .child(label.into())
}
