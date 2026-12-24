//! The editor panel's settings for one tag: a field, an automatic value or optional text. It
//! shows only what that kind needs and builds the `{{…}}` source, so nobody has to know the
//! syntax. Formulas and other conditions are edited as that source.

use std::ops::Range;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, EventEmitter, FontWeight, SharedString,
    Subscription, Window, div, prelude::*,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Disableable, Icon, IconName, Sizable, h_flex, v_flex};
use snippets_core::expr::{Condition, Rule, RuleOp};
use snippets_core::{
    DateFormat, DateTime, Field, FieldKind, Optional, TagKind, Texts, field_name, parse, tags_with,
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
const DEFAULT_SEPARATOR: &str = ", ";

/// What the editor produced.
pub enum Built {
    /// A tag that replaces the one edited, or goes in at the caret.
    Tag(String),
    /// A field, with its texts if it inserts those instead of the answer.
    Field {
        field: Field,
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
        let subscriptions = [&label, &default]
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
            TagKind::Field { field, .. } => self.load_field(field, window, cx),
            TagKind::Date { format, .. } => self.date_format = format.to_source(),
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
                        add: None,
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
            texts,
        })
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

    /// Format choices shown as examples of today's date or time.
    fn formats(
        &self,
        id: &'static str,
        presets: &[&'static str],
        current: &str,
        set: fn(&mut Self, String),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let now = snippets_win::local_now();
        let mut sources: Vec<String> = presets.iter().map(|s| (*s).to_owned()).collect();
        if !sources.iter().any(|s| s == current) {
            sources.push(current.to_owned());
        }
        h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(sources.into_iter().enumerate().map(|(i, source)| {
                let example = example(&source, now);
                let selected = source == current;
                pill((id, i), example, None, selected, true, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        set(this, source.clone());
                        cx.notify();
                    },
                ))
            }))
    }

    fn separators(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut options: Vec<(String, String)> = SEPARATORS
            .iter()
            .map(|(s, label)| ((*s).to_owned(), (*label).to_owned()))
            .collect();
        if !options.iter().any(|(s, _)| *s == self.separator) {
            options.push((self.separator.clone(), format!("A{}B", self.separator)));
        }
        h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(options.into_iter().enumerate().map(|(i, (sep, label))| {
                let selected = sep == self.separator;
                pill(("sep", i), label, None, selected, true, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.separator = sep.clone();
                        cx.notify();
                    },
                ))
            }))
    }

    fn choices(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let removable = self.choices.len() > 1;
        let has_texts = self.placed && self.has_texts();
        v_flex()
            .gap_1p5()
            .children(self.choices.iter().enumerate().map(|(i, c)| {
                let row = h_flex()
                    .gap_1()
                    .child(div().flex_1().min_w_0().child(Input::new(&c.input).small()))
                    .child(
                        Button::new(("default", i))
                            .small()
                            .label("Default")
                            .tooltip("Chosen until you pick something else")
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
                    );
                v_flex().gap_1().child(row).when(has_texts, |d| {
                    d.child(div().mb_2().child(self.text_box(
                        ("choice-text", i),
                        "Inserts",
                        &c.text,
                        cx,
                    )))
                })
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
            .when_some(self.other.as_ref().filter(|_| has_texts), |d, other| {
                d.child(self.text_box(
                    ("choice-text", usize::MAX),
                    "Any other choice inserts",
                    other,
                    cx,
                ))
            })
    }

    fn has_texts(&self) -> bool {
        self.kind == ChipKind::Select && self.inserts == Inserts::Texts
    }

    /// One of the texts a dropdown inserts, with its title.
    fn text_box(
        &self,
        id: impl Into<ElementId>,
        title: &'static str,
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
                            .child(title),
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

    /// What the field inserts where it stands.
    fn inserts_choice(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.placed {
            return hint_text("Not in the text: only asked.", cx);
        }
        let mut options = vec![(Inserts::Answer, "The answer")];
        if self.kind == ChipKind::Select && (self.can_have_texts || self.inserts == Inserts::Texts)
        {
            options.push((Inserts::Texts, "A text per choice"));
        }
        if self.only_asked {
            options.push((Inserts::Nothing, "Nothing"));
        }
        if options.len() == 1 {
            return div().into_any_element();
        }
        section("Inserts", "", cx)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1p5()
                    .children(
                        options
                            .into_iter()
                            .enumerate()
                            .map(|(i, (inserts, label))| {
                                pill(
                                    ("inserts", i),
                                    label,
                                    None,
                                    self.inserts == inserts,
                                    true,
                                    cx,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.inserts = inserts;
                                        cx.notify();
                                    },
                                ))
                            }),
                    ),
            )
            .into_any_element()
    }

    /// Optional text as a path, read from the top: when, what's inserted, and otherwise.
    fn optional_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let insert_hint = if self.from_highlight {
            "the text you highlighted"
        } else {
            ""
        };
        let otherwise = if self.has_otherwise {
            step(Dot::Hollow, "Otherwise", "", true, cx)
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
            step(Dot::Dashed, "Otherwise", "insert nothing", true, cx).child(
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
                step(Dot::Filled, "When", "", false, cx)
                    .child(self.when_line(cx))
                    .when(self.rule.is_none(), |d| d.child(self.question_box(cx))),
            )
            .child(
                step(Dot::Hollow, "Insert", insert_hint, false, cx)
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
        let line = h_flex().flex_wrap().gap_1p5();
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
                let this = this.clone();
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
                .child(div().text_sm().child(RuleOp::IsOn.label()))
                .into_any_element();
        };
        let kind = field.map(|f| f.kind);
        let ops = kind.as_ref().map_or(&[][..], RuleOp::for_field);
        let current = rule.op;
        let op_menu = {
            let this = this.clone();
            Button::new("when-op")
                .small()
                .outline()
                .label(current.label())
                .dropdown_caret(true)
                .dropdown_menu(move |mut menu, _, _| {
                    for &op in ops {
                        let this = this.clone();
                        menu = menu.item(
                            PopupMenuItem::new(op.label())
                                .checked(op == current)
                                .on_click(move |_, _, cx| {
                                    let _ = this.update(cx, |e, cx| {
                                        if let Some(rule) = &mut e.rule {
                                            rule.op = op;
                                        }
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    menu
                })
        };
        let choices = match kind {
            Some(FieldKind::Select { options, .. } | FieldKind::Multi { options, .. })
                if current.takes_value() =>
            {
                Some(options)
            }
            _ => None,
        };
        let value = rule.value.clone();
        line.child(op_menu)
            .children(choices.map(|choices| {
                Button::new("when-value")
                    .small()
                    .outline()
                    .max_w_full()
                    .label(value.clone())
                    .dropdown_caret(true)
                    .dropdown_menu(move |mut menu, _, _| {
                        for choice in &choices {
                            let (this, picked) = (this.clone(), choice.clone());
                            menu = menu.item(
                                PopupMenuItem::new(choice.clone())
                                    .checked(*choice == value)
                                    .on_click(move |_, _, cx| {
                                        let _ = this.update(cx, |e, cx| {
                                            if let Some(rule) = &mut e.rule {
                                                rule.value = picked.clone();
                                            }
                                            cx.notify();
                                        });
                                    }),
                            );
                        }
                        menu
                    })
            }))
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
        v_flex()
            .gap_2()
            .p_2p5()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.muted.opacity(0.4))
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
        let label = || section("Name", "Shown in the form.", cx);
        let name_input = div().child(Input::new(&self.label).small());
        match self.kind {
            ChipKind::Text => v_flex()
                .gap_4()
                .child(label().child(name_input))
                .child(
                    section("Pre-filled text", "Already typed in, ready to change.", cx)
                        .child(Input::new(&self.default).small()),
                )
                .child(self.inserts_choice(cx))
                .into_any_element(),
            ChipKind::Multiline => v_flex()
                .gap_4()
                .child(label().child(name_input))
                .child(
                    section("Pre-filled text", "Already typed in, ready to change.", cx)
                        .child(Textarea::new(&self.long_default).h(em(72.))),
                )
                .child(self.inserts_choice(cx))
                .into_any_element(),
            ChipKind::Date => v_flex()
                .gap_4()
                .child(label().child(name_input))
                .child(
                    section("Looks like", "The form starts at today.", cx).child(self.formats(
                        "date-format",
                        DATE_FORMATS,
                        &self.date_format,
                        |this, f| this.date_format = f,
                        cx,
                    )),
                )
                .child(self.inserts_choice(cx))
                .into_any_element(),
            ChipKind::Toggle => self.question_box(cx),
            ChipKind::Select | ChipKind::Multi => {
                let hint = if self.kind == ChipKind::Select {
                    "Pick one when inserting."
                } else {
                    "Pick any number when inserting."
                };
                v_flex()
                    .gap_4()
                    .child(label().child(name_input))
                    .when(self.kind == ChipKind::Select, |d| {
                        d.child(self.inserts_choice(cx))
                    })
                    .child(section("Choices", hint, cx).child(self.choices(cx)))
                    .when(self.kind == ChipKind::Multi, |d| {
                        d.child(
                            section("Written as", "How several choices are joined.", cx)
                                .child(self.separators(cx)),
                        )
                    })
                    .when(self.kind == ChipKind::Multi, |d| {
                        d.child(self.inserts_choice(cx))
                    })
                    .into_any_element()
            }
            ChipKind::Today => section("Looks like", "Filled in with the date you insert on.", cx)
                .child(self.formats(
                    "today-format",
                    DATE_FORMATS,
                    &self.date_format,
                    |this, f| this.date_format = f,
                    cx,
                ))
                .into_any_element(),
            ChipKind::Time => section("Looks like", "Filled in with the time you insert at.", cx)
                .child(self.formats(
                    "time-format",
                    TIME_FORMATS,
                    &self.time_format,
                    |this, f| this.time_format = f,
                    cx,
                ))
                .into_any_element(),
            ChipKind::Clipboard => hint_text("Filled in with whatever text you last copied.", cx),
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
            .when(
                self.kind.is_field() && self.kind != ChipKind::Toggle && !self.fixed_kind,
                |d| d.child(section("Type", "", cx).child(div().child(self.kind_menu(cx)))),
            )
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
fn step(dot: Dot, title: &'static str, hint: &'static str, last: bool, cx: &App) -> gpui::Div {
    let theme = cx.theme();
    let color = theme.magenta;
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
