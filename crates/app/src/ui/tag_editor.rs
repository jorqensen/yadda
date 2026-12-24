//! The editor panel's settings for one tag: a field, an automatic value, a formula or a
//! condition. It shows only what that kind needs and builds the `{{…}}` source, so nobody
//! has to know the syntax.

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
use snippets_core::expr::{Category, Condition, Expr, FUNCTIONS, Rule, RuleOp};
use snippets_core::{
    Context as RenderContext, DateFormat, DateTime, Field, FieldKind, Optional, TagKind, Template,
    Texts, Values, field_name, parse, tags_with,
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
    /// "Only ask" is possible: this isn't just another use of the field.
    pub can_only_ask: bool,
    /// Something depends on the field's type, so it stays.
    pub fixed_kind: bool,
    /// The texts the field inserts there, instead of its answer.
    pub texts: Option<Texts>,
    /// Optional text being edited or made: the text, and what's inserted otherwise.
    pub optional: Option<(String, String)>,
    /// The checkbox that alone decides about it.
    pub checkbox: Option<Field>,
    /// Field names already used, other than the edited field.
    pub taken: Vec<String>,
    /// Every field, for conditions and formulas.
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
    /// It's only asked, for conditions and formulas.
    Nothing,
}

/// One row of the condition builder.
struct RuleUi {
    field: String,
    op: RuleOp,
    value: Entity<InputState>,
}

impl RuleUi {
    fn rule(&self, cx: &App) -> Rule {
        Rule {
            field: self.field.clone(),
            op: self.op,
            value: self.value.read(cx).value().to_string(),
        }
    }
}

pub struct TagEditor {
    kind: ChipKind,
    is_new: bool,
    placed: bool,
    can_only_ask: bool,
    fixed_kind: bool,
    /// The field's name when editing one: kept, so other uses of it still match.
    original_name: Option<String>,
    taken: Vec<String>,
    fields: Vec<Field>,
    /// The snippet's fields alone, for evaluating formulas.
    fields_template: Option<Template>,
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
    formula: Entity<InputState>,
    category: Category,
    /// Optional text: what's inserted when the condition holds, and when it doesn't.
    text: Entity<TextareaState>,
    otherwise: Entity<TextareaState>,
    /// A checkbox of its own decides about it, instead of what the snippet asks already.
    by_checkbox: bool,
    rules: Vec<RuleUi>,
    any: bool,
    /// The condition is edited as a formula.
    raw: bool,
    condition: Entity<InputState>,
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
        let definitions: String = snippet.fields.iter().map(Field::to_tag).collect();
        let formula = cx.new(|cx| InputState::new(window, cx).placeholder("e.g. upper(name)"));
        let condition =
            cx.new(|cx| InputState::new(window, cx).placeholder("e.g. tone = \"Formal\""));
        let example = if kind == ChipKind::If || kind == ChipKind::Toggle {
            "e.g. Ask for payment"
        } else {
            "e.g. Customer name"
        };
        let label = cx.new(|cx| InputState::new(window, cx).placeholder(example));
        let default = cx.new(|cx| InputState::new(window, cx).placeholder("Optional"));
        let subscriptions = [&formula, &condition, &label, &default]
            .map(|input| Self::watch(input, cx))
            .into();
        let mut this = Self {
            kind,
            is_new: existing.is_none(),
            placed: snippet.placed,
            can_only_ask: snippet.can_only_ask,
            fixed_kind: snippet.fixed_kind,
            original_name: None,
            taken: snippet.taken,
            fields: snippet.fields,
            fields_template: parse(&definitions).ok(),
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
            formula,
            category: Category::Text,
            text: Self::text_input("Text to include", window, cx),
            otherwise: Self::text_input("Nothing", window, cx),
            by_checkbox: false,
            rules: Vec::new(),
            any: false,
            raw: false,
            condition,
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
            this.text.update(cx, |s, cx| s.set_value(text, window, cx));
            this.otherwise
                .update(cx, |s, cx| s.set_value(otherwise, window, cx));
        }
        if let Some(checkbox) = snippet.checkbox {
            this.by_checkbox = true;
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

    /// The name of the field being edited, as conditions know it.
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
        if self.can_only_ask && !field.insert && !matches!(field.kind, FieldKind::Toggle { .. }) {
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
            TagKind::Date(format) => self.date_format = format.to_source(),
            TagKind::Time(format) => self.time_format = format.to_source(),
            TagKind::Clipboard | TagKind::Cursor => {}
            TagKind::Formula(source) => {
                let source = source.clone();
                self.formula
                    .update(cx, |s, cx| s.set_value(source, window, cx));
            }
            TagKind::If(source) => self.load_condition(source, window, cx),
            // Edited with their `{{#if}}`.
            TagKind::ElseIf(_) | TagKind::Else | TagKind::EndIf => {}
        }
    }

    /// Shows a condition in the builder if it can, otherwise as a formula.
    fn load_condition(&mut self, source: &str, window: &mut Window, cx: &mut Context<Self>) {
        let known = |c: &Condition| {
            c.rules
                .iter()
                .all(|r| self.fields.iter().any(|f| f.name == r.field))
        };
        match Condition::from_source(source).filter(known) {
            Some(condition) => {
                self.raw = false;
                self.any = condition.any;
                self.rules.clear();
                for rule in condition.rules {
                    self.add_rule(rule, window, cx);
                }
            }
            None => {
                self.raw = true;
                let source = source.to_owned();
                self.condition
                    .update(cx, |s, cx| s.set_value(source, window, cx));
            }
        }
    }

    /// Focuses the first input of the current kind.
    pub fn focus(editor: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let this = editor.read(cx);
        let input = if this.kind.is_field() || this.by_checkbox {
            Some(this.label.clone())
        } else if this.kind == ChipKind::Formula {
            Some(this.formula.clone())
        } else if this.raw {
            Some(this.condition.clone())
        } else {
            None
        };
        if let Some(input) = input {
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

    fn add_rule(&mut self, rule: Rule, window: &mut Window, cx: &mut Context<Self>) {
        let ui = self.rule_ui(rule, window, cx);
        self.rules.push(ui);
    }

    fn rule_ui(&mut self, rule: Rule, window: &mut Window, cx: &mut Context<Self>) -> RuleUi {
        let value = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Value")
                .default_value(rule.value)
        });
        self._subscriptions.push(Self::watch(&value, cx));
        RuleUi {
            field: rule.field,
            op: rule.op,
            value,
        }
    }

    /// A rule about the field `name`, with the operator that suits it.
    fn rule_on(&self, name: String) -> Rule {
        let mut rule = Rule {
            field: name,
            op: RuleOp::IsFilled,
            value: String::new(),
        };
        self.fit_rule(&mut rule);
        rule
    }

    /// Makes a rule fit its field: "is ticked" for a checkbox, "is" a choice for a dropdown.
    fn fit_rule(&self, rule: &mut Rule) {
        let Some(field) = self.fields.iter().find(|f| f.name == rule.field) else {
            return;
        };
        if let Some(op) = RuleOp::for_field(&field.kind).first() {
            rule.op = *op;
        }
        if let FieldKind::Select { options, .. } | FieldKind::Multi { options, .. } = &field.kind
            && let Some(first) = options.first()
        {
            rule.value = first.clone();
        }
    }

    /// The fields a condition can be about.
    fn askable(&self) -> impl Iterator<Item = &Field> {
        self.fields
            .iter()
            .filter(|f| !RuleOp::for_field(&f.kind).is_empty())
    }

    /// Points rule `index` at the field `name`.
    fn set_rule_field(
        &mut self,
        index: usize,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rule = self.rule_on(name);
        let ui = self.rule_ui(rule, window, cx);
        if let Some(slot) = self.rules.get_mut(index) {
            *slot = ui;
        }
        self.error = None;
        cx.notify();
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
        self.by_checkbox = kind == ChipKind::If;
        if kind.is_field() {
            self.label.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    /// Starts the builder with a rule about the first field that's meant to be chosen from, or
    /// else any. A snippet without fields can only have a formula.
    fn add_first_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_text =
            |f: &Field| matches!(f.kind, FieldKind::Text { .. } | FieldKind::Multiline { .. });
        let name = self
            .askable()
            .find(|f| !is_text(f))
            .or_else(|| self.askable().next())
            .map(|f| f.name.clone());
        match name {
            Some(name) => {
                let rule = self.rule_on(name);
                self.add_rule(rule, window, cx);
            }
            None => self.raw = true,
        }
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

    /// Switches the condition between the builder and a formula.
    fn set_raw(&mut self, raw: bool, window: &mut Window, cx: &mut Context<Self>) {
        if raw {
            let source = self.condition_source(cx);
            self.condition
                .update(cx, |s, cx| s.set_value(source, window, cx));
            self.raw = true;
            self.error = None;
        } else {
            let source = self.condition.read(cx).value().to_string();
            let known = |c: &Condition| {
                c.rules
                    .iter()
                    .all(|r| self.fields.iter().any(|f| f.name == r.field))
            };
            if source.trim().is_empty()
                || Condition::from_source(&source).is_some_and(|c| known(&c))
            {
                self.rules.clear();
                self.raw = false;
                self.error = None;
                if source.trim().is_empty() {
                    self.add_first_rule(window, cx);
                } else {
                    self.load_condition(&source, window, cx);
                }
            } else {
                self.error = Some("This formula is too complex for the rule builder.".into());
            }
        }
        cx.notify();
    }

    /// Inserts `text` into the formula (or condition formula) at its caret.
    fn insert_into_formula(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = if self.kind == ChipKind::Formula {
            self.formula.clone()
        } else {
            self.condition.clone()
        };
        input.update(cx, |s, cx| {
            s.insert(text, window, cx);
            s.focus(window, cx);
        });
    }

    fn condition_source(&self, cx: &App) -> String {
        if self.raw {
            return self.condition.read(cx).value().trim().to_owned();
        }
        Condition {
            any: self.any,
            rules: self.rules.iter().map(|r| r.rule(cx)).collect(),
        }
        .to_source()
    }

    /// The tag's source, or `None` (and an error shown) if something is missing.
    pub fn build(&mut self, cx: &mut Context<Self>) -> Option<Built> {
        let result = self.try_build(cx);
        self.error = result.as_ref().err().map(|e| SharedString::from(e.clone()));
        cx.notify();
        result.ok()
    }

    /// Checks a formula: it parses, and reads only fields the snippet has.
    fn check_formula(&self, source: &str) -> Result<(), String> {
        if source.trim().is_empty() {
            return Err("Write a formula.".to_owned());
        }
        let expr = Expr::parse(source).map_err(|e| format!("Formula: {}", e.message))?;
        for (name, _) in expr.variables() {
            if !self.fields.iter().any(|f| f.name == name) {
                return Err(format!("There's no field called '{name}'."));
            }
        }
        Ok(())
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
                    TagKind::Date(format(&self.date_format)?).to_tag(),
                ));
            }
            ChipKind::Time => {
                return Ok(Built::Tag(
                    TagKind::Time(format(&self.time_format)?).to_tag(),
                ));
            }
            ChipKind::Clipboard => return Ok(Built::Tag(TagKind::Clipboard.to_tag())),
            ChipKind::Cursor => return Ok(Built::Tag(TagKind::Cursor.to_tag())),
            ChipKind::Formula => {
                let source = self.formula.read(cx).value().trim().to_owned();
                self.check_formula(&source)?;
                return Ok(Built::Tag(TagKind::Formula(source).to_tag()));
            }
            ChipKind::If => {
                let checkbox = if self.by_checkbox {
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
                let condition = match &checkbox {
                    Some(field) => field.name.clone(),
                    None => self.condition_source(cx),
                };
                if checkbox.is_none() {
                    self.check_formula(&condition)?;
                }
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

    /// A formula's value with every field at its default, for a live result.
    fn result(&self, source: &str) -> Option<Result<String, String>> {
        if source.trim().is_empty() {
            return None;
        }
        let template = self.fields_template.as_ref()?;
        let now = snippets_win::local_now()?;
        let ctx = RenderContext {
            now,
            clipboard: None,
        };
        Some(template.evaluate(source, &Values::new(), &ctx))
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

    /// One of the texts a field inserts. It's written like the snippet itself: with chips.
    fn text_box(
        &self,
        id: impl Into<ElementId>,
        title: &'static str,
        text: &Entity<TextareaState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let this = cx.entity().downgrade();
        let (added, clicked) = ((this.clone(), text.clone()), (this, text.clone()));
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
                    .child(
                        Button::new(id)
                            .ghost()
                            .xsmall()
                            .icon(AppIcon::Plus)
                            .tooltip("Add a field to this text")
                            .dropdown_menu(move |menu, _, _| {
                                let (this, text) = added.clone();
                                kinds_menu(menu, None, true, move |kind, _, cx| {
                                    let _ = this.update(cx, |_, cx| {
                                        cx.emit(Event::AddTo(text.clone(), kind))
                                    });
                                })
                            }),
                    ),
            )
            .child(
                Textarea::new(text)
                    .token(chips::render_token)
                    .on_token_click(move |event, _, cx| {
                        let (this, text) = &clicked;
                        let range = event.range();
                        let _ =
                            this.update(cx, |_, cx| cx.emit(Event::EditIn(text.clone(), range)));
                    }),
            )
            .into_any_element()
    }

    /// What the field inserts where it stands.
    fn inserts_choice(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.placed {
            return hint_text(
                "Not in the text: only asked, for optional text and formulas.",
                cx,
            );
        }
        let mut options = vec![(Inserts::Answer, "The answer")];
        if self.kind == ChipKind::Select {
            options.push((Inserts::Texts, "A text per choice"));
        }
        if self.can_only_ask {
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
            .when(self.inserts == Inserts::Nothing, |d| {
                d.child(hint_text("Only asked, for optional text and formulas.", cx))
            })
            .into_any_element()
    }

    /// A live result line under a formula.
    fn result_line(&self, source: &str, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (text, color) = match self.result(source) {
            None => return div().into_any_element(),
            Some(Ok(value)) if value.is_empty() => {
                ("Result now: (empty)".to_owned(), theme.muted_foreground)
            }
            Some(Ok(value)) => (format!("Result now: {value}"), theme.muted_foreground),
            Some(Err(e)) => (e, theme.danger),
        };
        div()
            .text_xs()
            .text_color(color)
            .line_clamp(3)
            .child(text)
            .into_any_element()
    }

    /// Field names as pills, inserted into the formula on click.
    fn field_pills(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.fields.is_empty() {
            return hint_text("This snippet has no fields yet.", cx);
        }
        h_flex()
            .flex_wrap()
            .gap_1()
            .children(self.fields.iter().enumerate().map(|(i, f)| {
                let name = f.name.clone();
                small_pill(("field", i), f.name.clone(), cx).on_click(cx.listener(
                    move |this, _, window, cx| this.insert_into_formula(name.clone(), window, cx),
                ))
            }))
            .into_any_element()
    }

    /// The function reference: a category, then its functions; a click inserts one.
    fn functions(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        v_flex()
            .gap_2()
            .child(h_flex().flex_wrap().gap_1().children(
                Category::ALL.into_iter().enumerate().map(|(i, c)| {
                    pill(("cat", i), c.label(), None, self.category == c, true, cx)
                        .h(em(24.))
                        .px_2()
                        .text_xs()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.category = c;
                            cx.notify();
                        }))
                }),
            ))
            .child(
                v_flex().children(
                    FUNCTIONS
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.category == self.category)
                        .map(|(i, f)| {
                            let call = format!("{}(", f.name);
                            v_flex()
                                .id(("fn", i))
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .cursor_pointer()
                                .hover(|d| d.bg(theme.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(f.signature),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(f.summary),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.insert_into_formula(call.clone(), window, cx)
                                }))
                        }),
                ),
            )
            .into_any_element()
    }

    /// The condition builder: one row per rule.
    fn rules(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let this = cx.entity().downgrade();
        let removable = self.rules.len() > 1;
        let rows = self.rules.iter().enumerate().map(|(i, rule)| {
            let field = self.fields.iter().find(|f| f.name == rule.field);
            let field_label = field.map_or(rule.field.clone(), |f| f.label().to_owned());
            let mut ops = field.map_or(Vec::new(), |f| RuleOp::for_field(&f.kind).to_vec());
            // Written as a formula, or by an older version.
            if !ops.contains(&rule.op) {
                ops.push(rule.op);
            }
            let names: Vec<(String, String, AppIcon)> = self
                .askable()
                .map(|f| {
                    let icon = ChipKind::of_field(&f.kind).icon();
                    (f.name.clone(), f.label().to_owned(), icon)
                })
                .collect();
            let field_menu = {
                let this = this.clone();
                let current = rule.field.clone();
                Button::new(("rule-field", i))
                    .small()
                    .outline()
                    .label(field_label)
                    .dropdown_caret(true)
                    .dropdown_menu(move |mut menu, _, _| {
                        for (name, label, icon) in &names {
                            let (this, name) = (this.clone(), name.clone());
                            menu = menu.item(
                                PopupMenuItem::new(label.clone())
                                    .icon(*icon)
                                    .checked(*name == current)
                                    .on_click(move |_, window, cx| {
                                        let _ = this.update(cx, |e, cx| {
                                            e.set_rule_field(i, name.clone(), window, cx)
                                        });
                                    }),
                            );
                        }
                        menu
                    })
            };
            let op_menu = {
                let this = this.clone();
                let current = rule.op;
                Button::new(("rule-op", i))
                    .small()
                    .ghost()
                    .label(rule.op.label())
                    .dropdown_caret(true)
                    .dropdown_menu(move |mut menu, _, _| {
                        for op in &ops {
                            let (this, op) = (this.clone(), *op);
                            menu = menu.item(
                                PopupMenuItem::new(op.label())
                                    .checked(op == current)
                                    .on_click(move |_, _, cx| {
                                        let _ = this.update(cx, |e, cx| {
                                            if let Some(r) = e.rules.get_mut(i) {
                                                r.op = op;
                                            }
                                            cx.notify();
                                        });
                                    }),
                            );
                        }
                        menu
                    })
            };
            let options = match field.map(|f| &f.kind) {
                Some(FieldKind::Select { options, .. } | FieldKind::Multi { options, .. }) => {
                    Some(options.clone())
                }
                _ => None,
            };
            let value = rule.op.takes_value().then(|| match options {
                Some(options) => {
                    let current = rule.value.read(cx).value().to_string();
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .children(options.into_iter().enumerate().map(|(j, option)| {
                            let selected = option == current;
                            let input = rule.value.clone();
                            pill(
                                ("rule-value", i * 1000 + j),
                                option.clone(),
                                None,
                                selected,
                                true,
                                cx,
                            )
                            .h(em(24.))
                            .px_2()
                            .text_xs()
                            .on_click(move |_, window, cx| {
                                let option = option.clone();
                                input.update(cx, |s, cx| s.set_value(option, window, cx));
                            })
                        }))
                        .into_any_element()
                }
                None => Input::new(&rule.value).small().into_any_element(),
            });
            v_flex()
                .gap_1p5()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .gap_1()
                        .child(div().flex_1().min_w_0().child(field_menu))
                        .child(op_menu)
                        .child(
                            Button::new(("rule-remove", i))
                                .small()
                                .ghost()
                                .icon(IconName::Close)
                                .tooltip("Remove")
                                .disabled(!removable)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if this.rules.len() > 1 {
                                        this.rules.remove(i);
                                        cx.notify();
                                    }
                                })),
                        ),
                )
                .children(value)
        });
        v_flex()
            .gap_2()
            .when(self.rules.len() > 1, |d| {
                d.child(
                    h_flex()
                        .gap_1()
                        .child(
                            pill("all", "All of these", None, !self.any, true, cx)
                                .h(em(24.))
                                .px_2()
                                .text_xs()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.any = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill("any", "Any of these", None, self.any, true, cx)
                                .h(em(24.))
                                .px_2()
                                .text_xs()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.any = true;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .children(rows)
            .child(
                div().child(
                    Button::new("add-rule")
                        .small()
                        .ghost()
                        .icon(AppIcon::Plus)
                        .label("Add another")
                        .on_click(cx.listener(|this, _, window, cx| {
                            let next = this
                                .askable()
                                .find(|f| !this.rules.iter().any(|r| r.field == f.name))
                                .or_else(|| this.askable().next())
                                .map(|f| f.name.clone());
                            if let Some(name) = next {
                                let rule = this.rule_on(name);
                                this.add_rule(rule, window, cx);
                            }
                            cx.notify();
                        })),
                ),
            )
            .into_any_element()
    }

    /// Whether a checkbox of its own decides, or something that's asked already.
    fn decides_choice(&self, cx: &mut Context<Self>) -> AnyElement {
        let can_answer = self.askable().next().is_some();
        let options = [
            ("I tick a checkbox", true, true),
            ("Depends on a field", false, can_answer),
        ];
        h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(options.map(|(label, checkbox, enabled)| {
                pill(
                    ("decides", usize::from(checkbox)),
                    label,
                    None,
                    self.by_checkbox == checkbox,
                    enabled,
                    cx,
                )
                .when(enabled, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        this.by_checkbox = checkbox;
                        this.error = None;
                        if !checkbox && this.rules.is_empty() && !this.raw {
                            this.add_first_rule(window, cx);
                        }
                        cx.notify();
                    }))
                })
            }))
            .into_any_element()
    }

    fn condition_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let when = section("Include it when", "", cx).child(self.decides_choice(cx));
        let texts = v_flex()
            .gap_4()
            .child(self.text_box("optional-text", "Text", &self.text, cx))
            .child(self.text_box("otherwise-text", "Otherwise", &self.otherwise, cx));
        if self.by_checkbox {
            return v_flex()
                .gap_4()
                .child(when)
                .child(
                    section("Question", "Shown next to the checkbox in the form.", cx)
                        .child(div().child(Input::new(&self.label).small()))
                        .child(self.checked_box(cx)),
                )
                .child(texts)
                .into_any_element();
        }
        let source = self.condition_source(cx);
        let builder = if self.raw {
            v_flex()
                .gap_1p5()
                .child(Input::new(&self.condition).small())
                .child(self.result_line(&source, cx))
                .child(
                    section("Fields", "Click to add to the formula.", cx)
                        .child(self.field_pills(cx)),
                )
                .child(section("Functions", "", cx).child(self.functions(cx)))
                .into_any_element()
        } else {
            self.rules(cx)
        };
        let switch_label = if self.raw {
            "Pick from the fields"
        } else {
            "Write as a formula"
        };
        v_flex()
            .gap_4()
            .child(
                when.child(builder).child(
                    div().child(
                        Button::new("raw")
                            .xsmall()
                            .ghost()
                            .label(switch_label)
                            .text_color(theme.muted_foreground)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let raw = !this.raw;
                                this.set_raw(raw, window, cx)
                            })),
                    ),
                ),
            )
            .child(texts)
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
            ChipKind::Toggle => v_flex()
                .gap_4()
                .child(
                    section("Question", "Shown next to the checkbox.", cx)
                        .child(div().child(Input::new(&self.label).small())),
                )
                .child(self.checked_box(cx))
                .into_any_element(),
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
            ChipKind::Formula => {
                let source = self.formula.read(cx).value().to_string();
                v_flex()
                    .gap_4()
                    .child(
                        section("Formula", "Calculated when you insert.", cx)
                            .child(Input::new(&self.formula).small())
                            .child(self.result_line(&source, cx)),
                    )
                    .child(
                        section("Fields", "Click to add to the formula.", cx)
                            .child(self.field_pills(cx)),
                    )
                    .child(section("Functions", "", cx).child(self.functions(cx)))
                    .into_any_element()
            }
            ChipKind::If => self.condition_settings(cx),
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

/// Adds what a text can have to `menu`, in groups. `taken` is one it can't have again, and
/// `optional` offers optional text too.
pub fn kinds_menu(
    mut menu: PopupMenu,
    taken: Option<ChipKind>,
    optional: bool,
    pick: impl Fn(ChipKind, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let mut groups: Vec<&[ChipKind]> = vec![&ChipKind::FIELDS, &ChipKind::VALUES];
    if optional {
        groups.push(&[ChipKind::If]);
    }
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

/// A small monospace pill, e.g. a field name to insert into a formula.
fn small_pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .h(em(22.))
        .px_1p5()
        .rounded_sm()
        .bg(theme.muted)
        .text_xs()
        .font_family(theme.mono_font_family.clone())
        .cursor_pointer()
        .hover(|d| d.bg(theme.accent))
        .child(label.into())
}
