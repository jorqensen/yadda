//! The settings for one tag: something the form asks for, a value that's filled in, or when a
//! text is inserted. What's asked in the form and how the answer is
//! changed on the way in are separate sections. It builds the `{{…}}` source, so nobody has
//! to know the syntax. Formulas and combined conditions are edited as that source.
//!
//! There's nothing to confirm: the library takes every valid change over into the snippet.

use gpui::{
    AnyElement, App, Context, ElementId, Entity, EventEmitter, FontWeight, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Disableable, Icon, IconName, Sizable, h_flex, v_flex};
use yadda_core::expr::{Rule, RuleOp};
use yadda_core::{
    Date, DateFormat, DateTime, Field, FieldKind, Shift, ShiftUnit, Style, TagKind, TextCase,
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
const BAD_FORMAT: &str = "That format isn't valid.";

/// What the editor makes.
pub enum Built {
    /// The tag's source.
    Tag(String),
    /// A field, wherever it's defined.
    Field {
        // Much larger than the other kind.
        field: Box<Field>,
        /// How it's written at the tag being edited. A date's format is in the field.
        style: Style,
        /// Choices that got another name: the old and the new.
        renames: Vec<(String, String)>,
    },
}

/// What happens in the editor that the snippet's editor has to act on.
pub enum Event {
    /// Enter was pressed in one of the inputs: done with it.
    Submit,
    /// The text is to depend on a new field of this kind.
    DependOnNew(ChipKind),
}

impl EventEmitter<Event> for TagEditor {}

/// What to edit.
pub enum Edit {
    /// A field; with how it's written there if it stands in the text, instead of being edited
    /// by itself.
    Field(Field, Option<Style>),
    Tag(TagKind),
    /// When a text is inserted: an `{{#if}}` or `{{#elif}}`.
    Rule(Rule, ChipKind),
}

/// What the editor needs to know about the snippet. It changes along with it.
#[derive(Default, PartialEq)]
pub struct Snippet {
    /// Every field of the snippet.
    pub fields: Vec<Field>,
    /// Something depends on the field's type, so it stays.
    pub fixed_kind: bool,
    /// The field's choices that a text depends on, which can't be removed.
    pub used_choices: Vec<String>,
}

struct Choice {
    input: Entity<InputState>,
    default: bool,
    /// Its name in the snippet, which it keeps while the input is empty.
    name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Before,
    After,
}

/// A change to the answer or value on the way in, that's only shown once it's added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transform {
    Case,
    Trim,
    OneLine,
    Max,
    Bullets,
    Move,
}

impl Transform {
    /// Those that make sense for `kind`.
    fn of(kind: ChipKind) -> &'static [Self] {
        match kind {
            ChipKind::Text => &[Self::Case, Self::Trim, Self::Max],
            ChipKind::Multiline | ChipKind::Clipboard => &[
                Self::Case,
                Self::Trim,
                Self::OneLine,
                Self::Max,
                Self::Bullets,
            ],
            ChipKind::Select | ChipKind::Multi => &[Self::Case],
            ChipKind::Date | ChipKind::Today => &[Self::Move],
            _ => &[],
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Case => "Capitalization",
            Self::Trim => "Trim spaces",
            Self::OneLine => "Single line",
            Self::Max => "Shorten to",
            Self::Bullets => "Bullet list",
            Self::Move => "Move by",
        }
    }
}

pub struct TagEditor {
    kind: ChipKind,
    placed: bool,
    snippet: Snippet,
    /// The field as it is in the snippet. Its name never changes here, so other uses of it
    /// still match.
    field: Option<Field>,
    rule: Option<Rule>,
    label: Entity<InputState>,
    default: Entity<InputState>,
    long_default: Entity<TextareaState>,
    choices: Vec<Choice>,
    date_format: String,
    time_format: String,
    separator: String,
    trim: bool,
    one_line: bool,
    /// The answer is shortened, to `max` characters.
    shorten: bool,
    max: Entity<InputState>,
    case: Option<TextCase>,
    bullets: bool,
    /// Which way a date is moved, if it is.
    moved: Option<Direction>,
    amount: Entity<InputState>,
    unit: ShiftUnit,
    /// A checkbox's starting state.
    checked: bool,
    /// A formula, or a condition there are no settings for.
    source: Entity<TextareaState>,
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

/// What a new choice is called until it gets a name.
pub fn choice_name(index: usize) -> String {
    format!("Choice {}", index + 1)
}

impl TagEditor {
    /// `is_new` shows the names a new field was given as hints instead of text.
    pub fn new(
        edit: Edit,
        is_new: bool,
        snippet: Snippet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let label = cx.new(|cx| InputState::new(window, cx));
        let default = cx.new(|cx| InputState::new(window, cx).placeholder("Optional"));
        let amount = cx.new(|cx| InputState::new(window, cx).default_value("7"));
        let max = cx.new(|cx| InputState::new(window, cx).default_value("20"));
        let long_default = cx.new(|cx| TextareaState::new(window, cx).placeholder("Optional"));
        let source = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 20));
        let mut subscriptions: Vec<Subscription> = [&default, &amount, &max]
            .map(|input| Self::watch(input, cx))
            .into();
        subscriptions.push(cx.subscribe_in(
            &label,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                // On to the choices, if it has those.
                InputEvent::PressEnter { .. } => match this.choices.first() {
                    Some(c) if matches!(this.kind, ChipKind::Select | ChipKind::Multi) => {
                        c.input.update(cx, |s, cx| s.focus(window, cx))
                    }
                    _ => cx.emit(Event::Submit),
                },
                _ => {}
            },
        ));
        subscriptions.extend([&long_default, &source].map(|input| {
            cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
        }));
        let mut this = Self {
            kind: ChipKind::Cursor,
            placed: true,
            snippet,
            field: None,
            rule: None,
            label,
            default,
            long_default,
            choices: Vec::new(),
            date_format: DATE_FORMATS[0].to_owned(),
            time_format: TIME_FORMATS[0].to_owned(),
            separator: DEFAULT_SEPARATOR.to_owned(),
            trim: false,
            one_line: false,
            shorten: false,
            max,
            case: None,
            bullets: false,
            moved: None,
            amount,
            unit: ShiftUnit::Days,
            checked: false,
            source,
            error: None,
            _subscriptions: subscriptions,
        };
        match edit {
            Edit::Rule(rule, kind) => {
                this.kind = kind;
                this.rule = Some(rule);
            }
            Edit::Field(field, style) => {
                this.kind = ChipKind::of_field(&field.kind);
                this.placed = style.is_some();
                this.load_field(field, is_new, window, cx);
                if let Some(style) = style {
                    if let Some(format) = &style.format {
                        this.date_format = format.to_source();
                    }
                    this.load_style(&style, window, cx);
                }
            }
            Edit::Tag(tag) => this.load(&tag, window, cx),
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

    pub fn kind(&self) -> ChipKind {
        self.kind
    }

    /// The field being edited, as it is in the snippet.
    pub fn field(&self) -> Option<&Field> {
        self.field.as_ref()
    }

    pub fn rule(&self) -> Option<&Rule> {
        self.rule.as_ref()
    }

    /// The condition changed otherwise.
    pub fn set_rule(&mut self, rule: Option<Rule>, cx: &mut Context<Self>) {
        if rule.is_some() && self.rule.is_some() && self.rule != rule {
            self.rule = rule;
            cx.notify();
        }
    }

    /// The snippet changed, by this editor or otherwise.
    pub fn set_snippet(&mut self, snippet: Snippet, cx: &mut Context<Self>) {
        if self.snippet == snippet {
            return;
        }
        if let Some(field) = &mut self.field
            && let Some(now) = snippet.fields.iter().find(|f| f.name == field.name)
        {
            *field = now.clone();
        }
        self.snippet = snippet;
        cx.notify();
    }

    /// What [`Self::build`] gave is in the snippet now.
    pub fn applied(&mut self, cx: &App) {
        for choice in &mut self.choices {
            choice.name = non_empty(choice.input.read(cx).value().trim().to_owned())
                .or_else(|| choice.name.take());
        }
    }

    pub fn set_error(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        let error = error.map(SharedString::from);
        if self.error != error {
            self.error = error;
            cx.notify();
        }
    }

    fn load_field(
        &mut self,
        field: Field,
        is_new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = field.label().to_owned();
        // Its kind and maybe a number, unless the user named it since.
        let given = label.strip_prefix(ChipKind::of_field(&field.kind).name());
        let is_given =
            given.is_some_and(|rest| rest.chars().all(|c| c == ' ' || c.is_ascii_digit()));
        self.label.update(cx, |s, cx| {
            if is_new && is_given {
                let example = if matches!(field.kind, FieldKind::Toggle { .. }) {
                    "e.g. Paid"
                } else {
                    "e.g. Customer name"
                };
                s.set_placeholder(example, window, cx);
            } else {
                s.set_value(label, window, cx);
            }
        });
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
                    let unnamed = is_new && *option == choice_name(i);
                    self.add_choice(Some(option), unnamed, *default == Some(i), window, cx);
                }
            }
            FieldKind::Multi {
                options,
                default,
                separator,
            } => {
                for (i, option) in options.iter().enumerate() {
                    let unnamed = is_new && *option == choice_name(i);
                    self.add_choice(Some(option), unnamed, default.contains(&i), window, cx);
                }
                self.separator = separator.clone();
            }
            FieldKind::Toggle { default } => self.checked = *default,
        }
        self.field = Some(field);
    }

    fn load(&mut self, tag: &TagKind, window: &mut Window, cx: &mut Context<Self>) {
        self.kind = ChipKind::of(tag);
        match tag {
            TagKind::Date { format, add } => {
                self.date_format = format.to_source();
                self.load_shift(*add, window, cx);
            }
            TagKind::Time(format) => self.time_format = format.to_source(),
            TagKind::Clipboard(style) => self.load_style(style, window, cx),
            TagKind::Formula(source) | TagKind::If(source) | TagKind::ElseIf(source) => {
                let source = source.trim().to_owned();
                self.source
                    .update(cx, |s, cx| s.set_value(source, window, cx));
            }
            TagKind::Field { .. } | TagKind::Cursor | TagKind::Else | TagKind::EndIf => {}
        }
    }

    fn load_style(&mut self, style: &Style, window: &mut Window, cx: &mut Context<Self>) {
        self.trim = style.trim;
        self.one_line = style.one_line;
        self.case = style.case;
        self.bullets = style.bullets;
        if let Some(max) = style.max {
            self.shorten = true;
            self.max
                .update(cx, |s, cx| s.set_value(max.to_string(), window, cx));
        }
        self.load_shift(style.add, window, cx);
    }

    /// How the answer or value is written, as edited: what suits the kind. The format isn't
    /// in it.
    fn style(&self, cx: &App) -> Result<Style, String> {
        let mut style = Style::default();
        for transform in Transform::of(self.kind) {
            match transform {
                Transform::Case => style.case = self.case,
                Transform::Trim => style.trim = self.trim,
                Transform::OneLine => style.one_line = self.one_line,
                Transform::Bullets => style.bullets = self.bullets,
                Transform::Move => style.add = self.shift(cx)?,
                Transform::Max if self.shorten => {
                    let max = self.max.read(cx).value().trim().parse().ok();
                    let max = max.filter(|n| (1..=Style::MAX_LENGTH).contains(n));
                    let wrong = "Write how many characters to keep, from 1 to 9999.";
                    style.max = Some(max.ok_or(wrong)?);
                }
                Transform::Max => {}
            }
        }
        Ok(style)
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
        if this.is_source() {
            let input = this.source.clone();
            input.update(cx, |s, cx| s.focus(window, cx));
        } else if this.field.is_some() {
            let input = this.label.clone();
            input.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    /// Edited as a formula.
    fn is_source(&self) -> bool {
        match self.kind {
            ChipKind::Formula => true,
            ChipKind::If | ChipKind::ElseIf => self.rule.is_none(),
            _ => false,
        }
    }

    /// Adds a choice called `name` in the snippet, which its input doesn't show if it's `unnamed`.
    fn add_choice(
        &mut self,
        name: Option<&str>,
        unnamed: bool,
        default: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = name.filter(|_| !unnamed).unwrap_or_default().to_owned();
        let hint = choice_name(self.choices.len());
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(hint)
                .default_value(text)
        });
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.next_choice(input, window, cx),
                _ => {}
            },
        );
        self._subscriptions.push(subscription);
        self.choices.push(Choice {
            input,
            default,
            name: name.map(str::to_owned),
        });
    }

    /// Enter in a choice: on to the next, or a new one after the last.
    fn next_choice(
        &mut self,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.choices.iter().position(|c| c.input == *input) else {
            return;
        };
        if index + 1 == self.choices.len() {
            if input.read(cx).value().trim().is_empty() {
                return cx.emit(Event::Submit);
            }
            self.add_choice(None, false, false, window, cx);
        }
        let next = self.choices[index + 1].input.clone();
        next.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn set_kind(&mut self, kind: ChipKind, window: &mut Window, cx: &mut Context<Self>) {
        // What it started with suits the new kind too, as far as that can hold it.
        let default = match self.kind {
            ChipKind::Text => self.default.read(cx).value().to_string(),
            ChipKind::Multiline => self.long_default.read(cx).value().to_string(),
            _ => String::new(),
        };
        let line = default.split_whitespace().collect::<Vec<_>>().join(" ");
        self.kind = kind;
        match kind {
            ChipKind::Text if !line.is_empty() => {
                self.default
                    .update(cx, |s, cx| s.set_value(line, window, cx));
            }
            ChipKind::Multiline if !default.is_empty() => {
                self.long_default
                    .update(cx, |s, cx| s.set_value(default, window, cx));
            }
            ChipKind::Select | ChipKind::Multi => {
                if self.choices.is_empty() && !line.is_empty() {
                    self.add_choice(Some(&line), false, true, window, cx);
                }
                while self.choices.len() < 2 {
                    let name = choice_name(self.choices.len());
                    self.add_choice(Some(&name), true, false, window, cx);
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
            _ => {}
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

    /// What to put in the snippet, or `None` (and an error shown) if something is missing.
    pub fn build(&mut self, cx: &mut Context<Self>) -> Option<Built> {
        let result = self.try_build(cx);
        self.set_error(result.as_ref().err().cloned(), cx);
        result.ok()
    }

    fn try_build(&self, cx: &App) -> Result<Built, String> {
        let format = |src: &str| DateFormat::parse(src).map_err(|_| BAD_FORMAT);
        // A tag is on one line.
        let source = self.source.read(cx).value().replace(['\r', '\n'], " ");
        if self.is_source() && source.trim().is_empty() {
            return Err("Use Remove to delete it.".to_owned());
        }
        let condition = match &self.rule {
            Some(rule) => body_edit::condition(rule.clone()),
            None => source.trim().to_owned(),
        };
        let tag = match self.kind {
            ChipKind::Today => TagKind::Date {
                format: format(&self.date_format)?,
                add: self.shift(cx)?,
            },
            ChipKind::Time => TagKind::Time(format(&self.time_format)?),
            ChipKind::Clipboard => TagKind::Clipboard(self.style(cx)?),
            ChipKind::Cursor => TagKind::Cursor,
            ChipKind::Formula => TagKind::Formula(condition),
            ChipKind::If => TagKind::If(condition),
            ChipKind::ElseIf => TagKind::ElseIf(condition),
            ChipKind::Else => TagKind::Else,
            ChipKind::EndIf => TagKind::EndIf,
            _ => return self.build_field(cx),
        };
        Ok(Built::Tag(tag.to_tag()))
    }

    /// The choices by name: in the snippet, and as edited.
    fn choice_names(&self, cx: &App) -> Vec<(Option<String>, String, bool)> {
        self.choices
            .iter()
            .filter_map(|c| {
                let text = c.input.read(cx).value().trim().to_owned();
                let name = non_empty(text).or_else(|| c.name.clone())?;
                Some((c.name.clone(), name, c.default))
            })
            .collect()
    }

    /// What the field asks for.
    fn field_kind(&self, cx: &App) -> Result<FieldKind, String> {
        Ok(match self.kind {
            ChipKind::Multiline => FieldKind::Multiline {
                default: non_empty(self.long_default.read(cx).value().to_string()),
            },
            ChipKind::Date => FieldKind::Date {
                format: DateFormat::parse(&self.date_format).map_err(|_| BAD_FORMAT)?,
            },
            ChipKind::Toggle => FieldKind::Toggle {
                default: self.checked,
            },
            ChipKind::Select | ChipKind::Multi => {
                let mut options = Vec::new();
                let mut defaults = Vec::new();
                for (_, name, default) in self.choice_names(cx) {
                    if options.contains(&name) {
                        return Err("Each choice must be different.".to_owned());
                    }
                    if default {
                        defaults.push(options.len());
                    }
                    options.push(name);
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
            _ => FieldKind::Text {
                default: non_empty(self.default.read(cx).value().to_string()),
            },
        })
    }

    fn build_field(&self, cx: &App) -> Result<Built, String> {
        let was = self.field.as_ref().ok_or("There's no field to edit.")?;
        let label = self.label.read(cx).value().trim().to_owned();
        let label = non_empty(label).unwrap_or_else(|| was.label().to_owned());
        let renames = self.choice_names(cx).into_iter();
        let field = Field {
            name: was.name.clone(),
            label: (label != was.name).then_some(label),
            insert: was.insert,
            kind: self.field_kind(cx)?,
        };
        Ok(Built::Field {
            field: Box::new(field),
            style: if self.placed {
                self.style(cx)?
            } else {
                Style::default()
            },
            renames: renames
                .filter_map(|(old, new, _)| Some((old.filter(|old| *old != new)?, new)))
                .collect(),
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

    /// The formats as examples, of the day that would be inserted now.
    fn format_picker(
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
        let now = yadda_win::local_now().map(|now| moved_by(now, add));
        let mut sources: Vec<String> = presets.iter().map(|s| (*s).to_owned()).collect();
        if !sources.iter().any(|s| s == current) {
            sources.push(current.to_owned());
        }
        let index = sources.iter().position(|s| s == current);
        let items = sources
            .into_iter()
            .map(|source| (example(&source, now), source))
            .collect();
        self.picker("format", items, index, set, cx)
    }

    /// How far a date is moved, e.g. "7" "days" "later".
    fn move_line(&self, cx: &mut Context<Self>) -> AnyElement {
        let ways: Vec<(String, Option<Direction>)> = vec![
            ("later".to_owned(), Some(Direction::After)),
            ("earlier".to_owned(), Some(Direction::Before)),
        ];
        let way = ways.iter().position(|(_, d)| *d == self.moved);
        let units: Vec<(String, ShiftUnit)> = ShiftUnit::ALL
            .into_iter()
            .map(|u| (chips::unit_name(u).to_owned(), u))
            .collect();
        let unit = units.iter().position(|(_, u)| *u == self.unit);
        h_flex()
            .flex_wrap()
            .gap_1p5()
            .child(div().w(em(48.)).child(Input::new(&self.amount).small()))
            .child(self.picker("unit", units, unit, |e, u| e.unit = u, cx))
            .child(self.picker("way", ways, way, |e, d| e.moved = d, cx))
            .into_any_element()
    }

    /// The choices of a dropdown or multiple choice, by name.
    fn choices(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_last = self.choices.len() < 2;
        v_flex()
            .gap_1p5()
            .children(self.choices.iter().enumerate().map(|(i, c)| {
                let used = c.name.as_ref();
                let used = used.is_some_and(|name| self.snippet.used_choices.contains(name));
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
                            .tooltip(if used {
                                "Text in the snippet depends on this choice"
                            } else {
                                "Remove choice"
                            })
                            .disabled(is_last || used)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.choices.len() > 1 && i < this.choices.len() {
                                    this.choices.remove(i);
                                    cx.notify();
                                }
                            })),
                    )
            }))
            .child(
                h_flex().child(
                    Button::new("add-choice")
                        .small()
                        .ghost()
                        .icon(AppIcon::Plus)
                        .label("Add choice")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add_choice(None, false, false, window, cx);
                            if let Some(c) = this.choices.last() {
                                c.input.update(cx, |s, cx| s.focus(window, cx));
                            }
                            cx.notify();
                        })),
                ),
            )
    }

    /// How several choices are joined.
    fn separator_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut options: Vec<(String, String)> = SEPARATORS
            .iter()
            .map(|(s, label)| ((*label).to_owned(), (*s).to_owned()))
            .collect();
        if !options.iter().any(|(_, s)| *s == self.separator) {
            options.push((format!("A{}B", self.separator), self.separator.clone()));
        }
        let index = options.iter().position(|(_, s)| *s == self.separator);
        self.picker("separator", options, index, |e, s| e.separator = s, cx)
    }

    /// What the form asks.
    fn form_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut rows = Vec::new();
        let name = Input::new(&self.label).small().into_any_element();
        rows.push(setting("Name", name, cx));
        if !self.snippet.fixed_kind && self.kind != ChipKind::Toggle {
            let kind = self.kind_menu(cx).into_any_element();
            rows.push(setting("Type", kind, cx));
        }
        match self.kind {
            ChipKind::Text => {
                let default = Input::new(&self.default).small().into_any_element();
                rows.push(setting("Default value", default, cx));
            }
            ChipKind::Multiline => {
                let default = Textarea::new(&self.long_default).h(em(72.));
                rows.push(stacked("Default value", default.into_any_element(), cx));
            }
            ChipKind::Date => rows.push(hint_text("It starts at today.", cx)),
            ChipKind::Toggle => rows.push(
                Checkbox::new("checked")
                    .label("Ticked to begin with")
                    .checked(self.checked)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.checked = *checked;
                        cx.notify();
                    }))
                    .into_any_element(),
            ),
            _ => {
                let choices = self.choices(cx).into_any_element();
                rows.push(stacked("Choices", choices, cx));
            }
        }
        titled("In the form", None)
            .children(rows)
            .into_any_element()
    }

    /// When the text is inserted.
    fn rule_section(&self, rule: &Rule, cx: &mut Context<Self>) -> AnyElement {
        let field = self.snippet.fields.iter().find(|f| f.name == rule.field);
        let this = cx.entity().downgrade();
        let choices: Vec<Field> = self.snippet.fields.clone();
        let current = rule.field.clone();
        let field_picker = Button::new("rule-field")
            .small()
            .outline()
            .max_w_full()
            .label(field.map_or(rule.field.clone(), |f| f.label().to_owned()))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, cx| {
                let this = this.clone();
                depend_menu(menu, &choices, Some(&current), cx, move |pick, _, cx| {
                    let _ = this.update(cx, |e, cx| match pick {
                        Depend::On(rule) => {
                            e.rule = Some(rule);
                            cx.notify();
                        }
                        Depend::OnNew(kind) => cx.emit(Event::DependOnNew(kind)),
                    });
                })
            })
            .into_any_element();
        let word = if self.kind == ChipKind::If {
            "If"
        } else {
            "Or if"
        };
        let mut rows = vec![div().text_sm().child(word).into_any_element(), field_picker];
        if let Some(field) = field {
            let ops = RuleOp::for_field(&field.kind);
            let items = ops.iter().map(|op| (op.label().to_owned(), *op)).collect();
            let index = ops.iter().position(|op| *op == rule.op);
            let options = match &field.kind {
                FieldKind::Select { options, .. } | FieldKind::Multi { options, .. } => {
                    options.clone()
                }
                _ => Vec::new(),
            };
            let first = options.first().cloned().unwrap_or_default();
            rows.push(self.picker(
                "rule-op",
                items,
                index,
                move |e, op| {
                    if let Some(rule) = &mut e.rule {
                        rule.op = op;
                        if !op.takes_value() {
                            rule.value.clear();
                        } else if rule.value.is_empty() {
                            rule.value = first.clone();
                        }
                    }
                },
                cx,
            ));
            if rule.op.takes_value() {
                let index = options.iter().position(|o| *o == rule.value);
                let items = options.into_iter().map(|o| (o.clone(), o)).collect();
                let set = |e: &mut Self, value| {
                    if let Some(rule) = &mut e.rule {
                        rule.value = value;
                    }
                };
                rows.push(self.picker("rule-value", items, index, set, cx));
            }
        }
        h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(rows)
            .into_any_element()
    }

    fn has(&self, transform: Transform) -> bool {
        match transform {
            Transform::Case => self.case.is_some(),
            Transform::Trim => self.trim,
            Transform::OneLine => self.one_line,
            Transform::Max => self.shorten,
            Transform::Bullets => self.bullets,
            Transform::Move => self.moved.is_some(),
        }
    }

    fn set(&mut self, transform: Transform, on: bool) {
        match transform {
            Transform::Case => self.case = on.then_some(TextCase::Upper),
            Transform::Trim => self.trim = on,
            Transform::OneLine => self.one_line = on,
            Transform::Max => self.shorten = on,
            Transform::Bullets => self.bullets = on,
            Transform::Move => self.moved = on.then_some(Direction::After),
        }
        self.error = None;
    }

    /// The settings of a transform that was added.
    fn transform_control(&self, transform: Transform, cx: &mut Context<Self>) -> AnyElement {
        match transform {
            Transform::Case => {
                let cases: Vec<(String, Option<TextCase>)> = TextCase::ALL
                    .into_iter()
                    .map(|c| (chips::case_name(c).to_owned(), Some(c)))
                    .collect();
                let index = cases.iter().position(|(_, c)| *c == self.case);
                self.picker_with_examples(
                    "case",
                    cases,
                    index,
                    |case| case.map(|c| c.apply(CASE_EXAMPLE)),
                    |e, c| e.case = c,
                    cx,
                )
            }
            Transform::Trim => hint_text("At the start and end", cx),
            Transform::OneLine => hint_text("Line breaks become spaces", cx),
            Transform::Bullets => hint_text("Each line starts with a dash", cx),
            Transform::Max => h_flex()
                .gap_1p5()
                .child(div().w(em(56.)).child(Input::new(&self.max).small()))
                .child(hint_text("characters", cx))
                .into_any_element(),
            Transform::Move => self.move_line(cx),
        }
    }

    /// How the answer or value is changed on the way in.
    fn transform_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let all = Transform::of(self.kind);
        let mut rows = Vec::new();
        match self.kind {
            ChipKind::Date | ChipKind::Today => {
                let set = |this: &mut Self, f| this.date_format = f;
                let format = self.format_picker(DATE_FORMATS, &self.date_format, set, cx);
                rows.push(setting("Format", format, cx));
            }
            ChipKind::Time => {
                let set = |this: &mut Self, f| this.time_format = f;
                let format = self.format_picker(TIME_FORMATS, &self.time_format, set, cx);
                rows.push(setting("Format", format, cx));
            }
            ChipKind::Multi => {
                let separator = self.separator_picker(cx);
                rows.push(setting("Joined with", separator, cx));
            }
            _ if all.is_empty() => return None,
            _ => {}
        }
        for (i, &transform) in all.iter().enumerate().filter(|(_, t)| self.has(**t)) {
            let control = self.transform_control(transform, cx);
            rows.push(
                h_flex()
                    .gap_1()
                    .items_start()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(setting(transform.name(), control, cx)),
                    )
                    .child(
                        Button::new(("remove-transform", i))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Remove")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set(transform, false);
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );
        }
        if rows.is_empty() {
            rows.push(hint_text("Inserted as it is.", cx));
        }
        let left: Vec<Transform> = all.iter().copied().filter(|t| !self.has(*t)).collect();
        let this = cx.entity().downgrade();
        let add = (!left.is_empty()).then(|| {
            Button::new("add-transform")
                .ghost()
                .xsmall()
                .icon(AppIcon::Plus)
                .label("Add")
                .dropdown_menu(move |mut menu, _, _| {
                    for &transform in &left {
                        let this = this.clone();
                        let item = PopupMenuItem::new(transform.name());
                        menu = menu.item(item.on_click(move |_, _, cx| {
                            let _ = this.update(cx, |e, cx| {
                                e.set(transform, true);
                                cx.notify();
                            });
                        }));
                    }
                    menu
                })
                .into_any_element()
        });
        Some(titled("Transform", add).children(rows).into_any_element())
    }

    /// The sections, with a line between them.
    fn settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut sections = Vec::new();
        match (self.kind, &self.rule) {
            (_, Some(rule)) => sections.push(self.rule_section(rule, cx)),
            _ if self.is_source() => sections.push(
                titled("Formula", None)
                    .child(hint_text(
                        "It can only be changed as text, and new ones can't be added.",
                        cx,
                    ))
                    .child(
                        div()
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(Textarea::new(&self.source)),
                    )
                    .into_any_element(),
            ),
            (ChipKind::Cursor, _) => sections.push(hint_text(
                "Where the cursor ends up after inserting. A snippet can have one.",
                cx,
            )),
            (kind, _) => {
                if kind.is_field() {
                    sections.push(self.form_section(cx));
                }
                if self.placed {
                    sections.extend(self.transform_section(cx));
                }
            }
        }
        let border = cx.theme().border;
        let count = sections.len();
        v_flex()
            .gap_4()
            .children(sections.into_iter().enumerate().map(|(i, section)| {
                div()
                    .when(i + 1 < count, |d| {
                        d.pb_4().border_b_1().border_color(border.opacity(0.6))
                    })
                    .child(section)
            }))
            .into_any_element()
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

/// Something picked from an [`add_menu`] or the menu at a typed `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    New(ChipKind),
    /// The field of this name, once more.
    Again(String),
}

/// What can be added.
#[derive(Default)]
pub struct Offer {
    /// Fields to use again.
    pub again: Vec<Field>,
    /// It's for highlighted text, so without what doesn't replace that.
    pub replaces: bool,
    /// What's shown but can't be picked.
    pub disabled: Vec<ChipKind>,
}

/// One thing that can be added.
#[derive(Clone)]
pub struct Entry {
    pub label: String,
    pub kind: ChipKind,
    pub disabled: bool,
    pub pick: Pick,
}

impl Offer {
    /// Everything that isn't plain text, in groups with a title.
    pub fn groups(&self) -> Vec<(&'static str, Vec<Entry>)> {
        let new = |kind: &ChipKind| Entry {
            label: kind.name().to_owned(),
            kind: *kind,
            disabled: self.disabled.contains(kind),
            pick: Pick::New(*kind),
        };
        let form: &[ChipKind] = if self.replaces {
            &ChipKind::FIELDS
        } else {
            &ChipKind::FORM
        };
        let mut groups = vec![
            ("Form & input", form.iter().map(new).collect()),
            (
                "Calculated values",
                ChipKind::VALUES.iter().map(new).collect(),
            ),
        ];
        if !self.replaces {
            let rest = [ChipKind::If, ChipKind::Cursor];
            groups.push(("Text", rest.iter().map(new).collect()));
        }
        // A checkbox has no answer to insert.
        let has_answer = |f: &&Field| !matches!(f.kind, FieldKind::Toggle { .. });
        let again: Vec<Entry> = self
            .again
            .iter()
            .filter(has_answer)
            .map(|field| Entry {
                label: field.label().to_owned(),
                kind: ChipKind::of_field(&field.kind),
                disabled: false,
                pick: Pick::Again(field.name.clone()),
            })
            .collect();
        if !again.is_empty() {
            groups.push(("Use again", again));
        }
        groups
    }

    /// What can be picked that `query` is about, from what was typed after a `/`.
    pub fn matching(&self, query: &str) -> Vec<(&'static str, Vec<Entry>)> {
        let query = query.to_lowercase();
        let mut groups = self.groups();
        for (_, entries) in &mut groups {
            entries.retain(|entry| {
                let words = match entry.pick {
                    Pick::New(kind) => other_words(kind),
                    Pick::Again(_) => "",
                };
                let label = entry.label.to_lowercase();
                !entry.disabled
                    && (label.starts_with(&query)
                        || label
                            .split_whitespace()
                            .chain(words.split_whitespace())
                            .any(|word| word.starts_with(&query)))
            });
        }
        groups.retain(|(_, entries)| !entries.is_empty());
        groups
    }
}

/// What else people may call it.
fn other_words(kind: ChipKind) -> &'static str {
    match kind {
        ChipKind::Text => "field input name",
        ChipKind::Multiline => "field input multiline paragraph",
        ChipKind::Date => "day calendar",
        ChipKind::Select => "select choice list options",
        ChipKind::Multi => "select list options several",
        ChipKind::Toggle => "tick toggle yes optional",
        ChipKind::Today => "now day",
        ChipKind::Time => "now clock",
        ChipKind::Clipboard => "paste copied",
        ChipKind::If => "if only optional when depends",
        ChipKind::Cursor => "caret",
        _ => "",
    }
}

/// Adds what `offer` has to `menu`.
pub fn add_menu(
    menu: PopupMenu,
    offer: &Offer,
    cx: &App,
    pick: impl Fn(Pick, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let groups = offer.groups();
    let count: usize = groups.iter().map(|(_, entries)| entries.len()).sum();
    let mut menu = menu.min_w(px(200.)).scrollable(count > 16);
    for (i, (title, entries)) in groups.into_iter().enumerate() {
        if i > 0 {
            menu = menu.separator();
        }
        menu = menu.label(title);
        for entry in entries {
            let pick = pick.clone();
            menu = menu.item(
                PopupMenuItem::new(entry.label)
                    .icon(entry.kind.tinted_icon(cx.theme()))
                    .disabled(entry.disabled)
                    .on_click(move |_, window, cx| pick(entry.pick.clone(), window, cx)),
            );
        }
    }
    menu
}

/// What a text is to depend on, from a [`depend_menu`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Depend {
    On(Rule),
    /// On a field that's still to be made.
    OnNew(ChipKind),
}

/// Adds the fields that text can depend on to `menu`, and new ones.
pub fn depend_menu(
    menu: PopupMenu,
    fields: &[Field],
    current: Option<&str>,
    cx: &App,
    pick: impl Fn(Depend, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    // A condition can't read a name with a dash.
    let rules: Vec<(&Field, Rule)> = fields
        .iter()
        .filter(|f| !f.name.contains('-'))
        .filter_map(|f| Some((f, body_edit::first_rule(f)?)))
        .collect();
    let mut menu = menu.min_w(px(200.)).scrollable(rules.len() > 8);
    let entry = |label: String, kind: ChipKind, what: Depend| {
        let pick = pick.clone();
        PopupMenuItem::new(label)
            .icon(kind.tinted_icon(cx.theme()))
            .on_click(move |_, window, cx| pick(what.clone(), window, cx))
    };
    if !rules.is_empty() {
        menu = menu.label("Depends on");
        for (field, rule) in rules {
            let kind = ChipKind::of_field(&field.kind);
            let is_current = current == Some(field.name.as_str());
            let item = entry(field.label().to_owned(), kind, Depend::On(rule));
            menu = menu.item(item.checked(is_current));
        }
        menu = menu.separator();
    }
    menu = menu.label("Ask something new");
    for kind in [ChipKind::Toggle, ChipKind::Select] {
        let what = Depend::OnNew(kind);
        menu = menu.item(entry(kind.name().to_owned(), kind, what));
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

/// A setting on one line: what it is, then its control.
fn setting(title: &'static str, control: AnyElement, cx: &App) -> AnyElement {
    h_flex()
        .min_h(em(24.))
        .gap_2()
        .child(div().w(em(88.)).flex_none().child(hint_text(title, cx)))
        .child(h_flex().flex_1().min_w_0().child(control))
        .into_any_element()
}

/// A setting that needs the whole width, under what it is.
fn stacked(title: &'static str, control: AnyElement, cx: &App) -> AnyElement {
    v_flex()
        .gap_1()
        .child(hint_text(title, cx))
        .child(control)
        .into_any_element()
}

/// A section of the panel: its title, with `action` on the same line, and what's added as
/// children.
pub fn titled(title: &'static str, action: Option<AnyElement>) -> gpui::Div {
    v_flex().gap_2p5().child(
        h_flex()
            .min_h(em(22.))
            .justify_between()
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
            .children(action),
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_to_add() {
        let offer = Offer {
            again: yadda_core::option_fields(&["{{n label=\"Customer name\"}}".to_owned()]),
            disabled: vec![ChipKind::Cursor],
            ..Default::default()
        };
        let found = |query: &str| -> Vec<String> {
            let groups = offer.matching(query).into_iter();
            groups.flat_map(|(_, e)| e).map(|e| e.label).collect()
        };
        assert_eq!(found("Drop"), ["Dropdown"]);
        assert_eq!(found("if"), ["Conditional text"]);
        assert_eq!(found("check"), ["Checkbox"]);
        assert_eq!(found("today"), ["Today's date"]);
        assert_eq!(found("customer"), ["Customer name"]);
        assert!(found("cursor").is_empty() && found("xyz").is_empty());
        assert_eq!(found("").len(), 11);
    }
}
