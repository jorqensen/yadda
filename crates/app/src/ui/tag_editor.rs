//! The editor panel's settings for one tag: a field, an automatic value, a formula or a
//! condition. It shows only what that kind needs and builds the `{{…}}` source, so nobody
//! has to know the syntax.

use gpui::{
    AnyElement, App, Context, ElementId, Entity, EventEmitter, FontWeight, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Disableable, Icon, IconName, Sizable, h_flex, v_flex};
use snippets_core::expr::{Category, Condition, Expr, FUNCTIONS, Rule, RuleOp};
use snippets_core::{
    Context as RenderContext, DateFormat, DateTime, Field, FieldKind, TagKind, Template, Values,
    field_name, parse,
};

use super::chips::ChipKind;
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
    /// A field: a tag in the text, or one of the snippet's options.
    Field(Field),
    /// A condition: its formula, and the checkboxes it needs that don't exist yet. A new one
    /// goes around the highlighted text.
    Condition {
        source: String,
        with_else: bool,
        create: Vec<Field>,
    },
}

/// Enter was pressed in one of the inputs: apply the edit.
pub struct Submit;

impl EventEmitter<Submit> for TagEditor {}

/// What the editor needs to know about the snippet.
pub struct Snippet {
    /// The edited field is (or becomes) an option: asked, but not inserted.
    pub option: bool,
    /// Field names already used in this text, other than the edited field.
    pub taken: Vec<String>,
    /// The same for every language's text: an option is shared by all of them.
    pub taken_anywhere: Vec<String>,
    /// The field a new condition starts with. `None` starts with a new checkbox.
    pub start: Option<String>,
    /// Every field, for conditions and formulas.
    pub fields: Vec<Field>,
}

struct Choice {
    input: Entity<InputState>,
    default: bool,
}

/// One row of the condition builder.
struct RuleUi {
    field: String,
    op: RuleOp,
    /// It's about a checkbox that's made with the condition. `value` is its name.
    new: bool,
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
    option: bool,
    /// The field's name when editing one: kept, so other uses of it still match.
    original_name: Option<String>,
    taken: Vec<String>,
    taken_anywhere: Vec<String>,
    start: Option<String>,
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
    /// "Insert the answer here".
    insert: bool,
    /// A checkbox's starting state.
    checked: bool,
    formula: Entity<InputState>,
    category: Category,
    rules: Vec<RuleUi>,
    any: bool,
    /// The condition is edited as a formula.
    raw: bool,
    condition: Entity<InputState>,
    /// A new condition gets an "otherwise" part.
    with_else: bool,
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
        let label = cx.new(|cx| InputState::new(window, cx).placeholder("e.g. Customer name"));
        let default = cx.new(|cx| InputState::new(window, cx).placeholder("Optional"));
        let subscriptions = [&formula, &condition, &label, &default]
            .map(|input| Self::watch(input, cx))
            .into();
        let mut this = Self {
            kind,
            is_new: existing.is_none(),
            option: snippet.option,
            original_name: None,
            taken: snippet.taken,
            taken_anywhere: snippet.taken_anywhere,
            start: snippet.start,
            fields: snippet.fields,
            fields_template: parse(&definitions).ok(),
            label,
            default,
            long_default: cx.new(|cx| TextareaState::new(window, cx).placeholder("Optional")),
            choices: Vec::new(),
            date_format: DATE_FORMATS[0].to_owned(),
            time_format: TIME_FORMATS[0].to_owned(),
            separator: DEFAULT_SEPARATOR.to_owned(),
            insert: !snippet.option,
            checked: false,
            formula,
            category: Category::Text,
            rules: Vec::new(),
            any: false,
            raw: false,
            condition,
            with_else: false,
            error: None,
            _subscriptions: subscriptions,
        };
        match existing {
            Some(tag) => this.load(tag, window, cx),
            None => this.set_kind(kind, window, cx),
        }
        this
    }

    fn watch(input: &Entity<InputState>, cx: &mut Context<Self>) -> Subscription {
        cx.subscribe(input, |_, _, event: &InputEvent, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => cx.emit(Submit),
            _ => {}
        })
    }

    /// The name of the field being edited, as conditions know it.
    pub fn field(&self) -> Option<&str> {
        self.original_name.as_deref()
    }

    pub fn show_error(&mut self, error: &'static str, cx: &mut Context<Self>) {
        self.error = Some(error.into());
        cx.notify();
    }

    pub fn kind(&self) -> ChipKind {
        self.kind
    }

    pub fn is_new(&self) -> bool {
        self.is_new
    }

    fn load(&mut self, tag: &TagKind, window: &mut Window, cx: &mut Context<Self>) {
        self.kind = ChipKind::of(tag);
        match tag {
            TagKind::Field { field, .. } => {
                self.original_name = Some(field.name.clone());
                self.insert = field.insert;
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
            TagKind::Date(format) => self.date_format = format.to_source(),
            TagKind::Time(format) => self.time_format = format.to_source(),
            TagKind::Clipboard | TagKind::Cursor => {}
            TagKind::Formula(source) => {
                let source = source.clone();
                self.formula
                    .update(cx, |s, cx| s.set_value(source, window, cx));
            }
            TagKind::If(source) | TagKind::ElseIf(source) => {
                self.load_condition(source, window, cx)
            }
            TagKind::Else | TagKind::EndIf => {}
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
                    self.add_rule(Some(rule), window, cx);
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
        let input = if this.kind.is_field() {
            Some(this.label.clone())
        } else if this.kind == ChipKind::Formula {
            Some(this.formula.clone())
        } else if this.raw {
            Some(this.condition.clone())
        } else {
            // The name of a new checkbox.
            this.rules.iter().find(|r| r.new).map(|r| r.value.clone())
        };
        if let Some(input) = input {
            input.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    fn add_choice(
        &mut self,
        text: &str,
        default: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.to_owned();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(format!("Choice {}", self.choices.len() + 1))
                .default_value(text)
        });
        self.choices.push(Choice { input, default });
    }

    /// A builder row: `rule`, or a new checkbox.
    fn add_rule(&mut self, rule: Option<Rule>, window: &mut Window, cx: &mut Context<Self>) {
        let ui = self.rule_ui(rule, window, cx);
        self.rules.push(ui);
    }

    fn rule_ui(
        &mut self,
        rule: Option<Rule>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> RuleUi {
        let new = rule.is_none();
        let rule = rule.unwrap_or(Rule {
            field: String::new(),
            op: RuleOp::IsOn,
            value: String::new(),
        });
        let value = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(if new {
                    "Name it, e.g. Add a P.S."
                } else {
                    "Value"
                })
                .default_value(rule.value)
        });
        self._subscriptions.push(Self::watch(&value, cx));
        RuleUi {
            field: rule.field,
            op: rule.op,
            new,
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

    /// Makes a rule's operator fit its field: on/off for a checkbox, "is" a choice for a
    /// dropdown.
    fn fit_rule(&self, rule: &mut Rule) {
        let Some(field) = self.fields.iter().find(|f| f.name == rule.field) else {
            return;
        };
        let toggle = matches!(field.kind, FieldKind::Toggle { .. });
        if toggle && !RuleOp::TOGGLE_OPS.contains(&rule.op) {
            rule.op = RuleOp::IsOn;
        } else if !toggle && !RuleOp::VALUE_OPS.contains(&rule.op) {
            rule.op = RuleOp::IsFilled;
        }
        if let FieldKind::Select { options, .. } | FieldKind::Multi { options, .. } = &field.kind
            && !options.contains(&rule.value)
            && let Some(first) = options.first()
        {
            rule.op = if matches!(field.kind, FieldKind::Multi { .. }) {
                RuleOp::Contains
            } else {
                RuleOp::Is
            };
            rule.value = first.clone();
        }
    }

    /// Points rule `index` at the field `name`, or at a new checkbox.
    fn set_rule_field(
        &mut self,
        index: usize,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rule = name.map(|n| self.rule_on(n));
        let ui = self.rule_ui(rule, window, cx);
        if ui.new {
            ui.value.update(cx, |s, cx| s.focus(window, cx));
        }
        if let Some(slot) = self.rules.get_mut(index) {
            *slot = ui;
        }
        self.error = None;
        cx.notify();
    }

    fn set_kind(&mut self, kind: ChipKind, window: &mut Window, cx: &mut Context<Self>) {
        self.kind = kind;
        self.error = None;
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
        if matches!(kind, ChipKind::If | ChipKind::ElseIf) && self.rules.is_empty() {
            let rule = self.start.take().map(|n| self.rule_on(n));
            self.add_rule(rule, window, cx);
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
                if source.trim().is_empty() {
                    self.add_rule(None, window, cx);
                } else {
                    self.load_condition(&source, window, cx);
                }
                self.raw = false;
                self.error = None;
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
        // A checkbox that isn't made yet has no name to write.
        let rules: Vec<Rule> = self
            .rules
            .iter()
            .filter(|r| !r.new)
            .map(|r| r.rule(cx))
            .collect();
        if rules.is_empty() {
            return String::new();
        }
        Condition {
            any: self.any,
            rules,
        }
        .to_source()
    }

    /// The builder's rules, and the checkboxes to make for them.
    fn resolve_rules(&self, cx: &App) -> Result<(Vec<Rule>, Vec<Field>), String> {
        let mut rules = Vec::new();
        let mut create: Vec<Field> = Vec::new();
        for ui in &self.rules {
            let mut rule = ui.rule(cx);
            if ui.new {
                let label = std::mem::take(&mut rule.value).trim().to_owned();
                if label.is_empty() {
                    return Err("Give the checkbox a name.".to_owned());
                }
                // Typing the name of one that exists means that one.
                let known = self.fields.iter().chain(&create).find(|f| {
                    matches!(f.kind, FieldKind::Toggle { .. })
                        && f.label().to_lowercase() == label.to_lowercase()
                });
                rule.field = match known {
                    Some(field) => field.name.clone(),
                    None => {
                        let name = field_name(&label, |n| {
                            self.taken_anywhere.iter().any(|t| t == n)
                                || create.iter().any(|f| f.name == n)
                        });
                        create.push(Field {
                            label: (label != name).then_some(label),
                            name: name.clone(),
                            insert: true,
                            kind: FieldKind::Toggle { default: false },
                        });
                        name
                    }
                };
            }
            rules.push(rule);
        }
        Ok((rules, create))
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
            ChipKind::If | ChipKind::ElseIf => {
                let (source, create) = if self.raw {
                    let source = self.condition_source(cx);
                    self.check_formula(&source)?;
                    (source, Vec::new())
                } else {
                    let (rules, create) = self.resolve_rules(cx)?;
                    let any = self.any;
                    (Condition { any, rules }.to_source(), create)
                };
                return Ok(Built::Condition {
                    source,
                    with_else: self.with_else,
                    create,
                });
            }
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
        let label = self.label.read(cx).value().trim().to_owned();
        if label.is_empty() {
            return Err("Give the field a name.".to_owned());
        }
        let toggle = matches!(field_kind, FieldKind::Toggle { .. });
        // What's only asked becomes an option, which every language shares.
        let taken = if self.insert && !toggle {
            &self.taken
        } else {
            &self.taken_anywhere
        };
        let name = self
            .original_name
            .clone()
            .unwrap_or_else(|| field_name(&label, |n| taken.iter().any(|t| t == n)));
        let field = Field {
            label: (label != name).then_some(label),
            name,
            insert: self.insert || toggle,
            kind: field_kind,
        };
        Ok(Built::Field(field))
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
                for kind in ChipKind::FORM {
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
        v_flex()
            .gap_1p5()
            .children(self.choices.iter().enumerate().map(|(i, c)| {
                h_flex()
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
                                    this.choices.remove(i);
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
                            }
                            cx.notify();
                        })),
                ),
            )
    }

    /// "Insert the answer here", for fields.
    fn insert_switch(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.option {
            return hint_text(
                "Not in the text: only asked, for conditions and formulas.",
                cx,
            );
        }
        v_flex()
            .gap_1()
            .child(
                Checkbox::new("insert")
                    .label("Insert the answer in the text")
                    .checked(self.insert)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.insert = *checked;
                        cx.notify();
                    })),
            )
            .child(hint_text(
                "Turn off to only ask, for a condition or formula.",
                cx,
            ))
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
                        .h(px(24.))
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
            let field_label = if rule.new {
                "New checkbox".to_owned()
            } else {
                field.map_or(rule.field.clone(), |f| f.label().to_owned())
            };
            let toggle =
                rule.new || matches!(field.map(|f| &f.kind), Some(FieldKind::Toggle { .. }));
            let ops: &[RuleOp] = if toggle {
                &RuleOp::TOGGLE_OPS
            } else {
                &RuleOp::VALUE_OPS
            };
            let names: Vec<(String, String, AppIcon)> = self
                .fields
                .iter()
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
                                            e.set_rule_field(i, Some(name.clone()), window, cx)
                                        });
                                    }),
                            );
                        }
                        let this = this.clone();
                        menu.separator().item(
                            PopupMenuItem::new("New checkbox")
                                .icon(AppIcon::Plus)
                                .on_click(move |_, window, cx| {
                                    let _ = this
                                        .update(cx, |e, cx| e.set_rule_field(i, None, window, cx));
                                }),
                        )
                    })
            };
            let op_menu = {
                let this = this.clone();
                let current = rule.op;
                let ops = ops.to_vec();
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
            let value = (rule.new || rule.op.takes_value()).then(|| match options {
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
                            .h(px(24.))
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
                                .tooltip("Remove rule")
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
                            pill("all", "All rules", None, !self.any, true, cx)
                                .h(px(24.))
                                .px_2()
                                .text_xs()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.any = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            pill("any", "Any rule", None, self.any, true, cx)
                                .h(px(24.))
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
                        .label("Add rule")
                        .on_click(cx.listener(|this, _, window, cx| {
                            let next = this
                                .fields
                                .iter()
                                .find(|f| !this.rules.iter().any(|r| r.field == f.name))
                                .map(|f| f.name.clone());
                            let rule = next.map(|n| this.rule_on(n));
                            this.add_rule(rule, window, cx);
                            cx.notify();
                        })),
                ),
            )
            .into_any_element()
    }

    fn condition_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let source = self.condition_source(cx);
        let hint = if self.kind == ChipKind::ElseIf {
            "Shown when the conditions before it don't hold and this one does."
        } else {
            ""
        };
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
            "Use the rule builder"
        } else {
            "Write as a formula"
        };
        v_flex()
            .gap_4()
            .child(section("Insert the text when", hint, cx).child(builder))
            .child(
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
            )
            .when(self.kind == ChipKind::If && self.is_new, |d| {
                d.child(
                    v_flex()
                        .gap_1()
                        .child(
                            Checkbox::new("with-else")
                                .label("Add an \"otherwise\" part")
                                .checked(self.with_else)
                                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                    this.with_else = *checked;
                                    cx.notify();
                                })),
                        )
                        .child(hint_text(
                            "Text there is inserted when the condition doesn't hold.",
                            cx,
                        )),
                )
            })
            .into_any_element()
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
                .child(self.insert_switch(cx))
                .into_any_element(),
            ChipKind::Multiline => v_flex()
                .gap_4()
                .child(label().child(name_input))
                .child(
                    section("Pre-filled text", "Already typed in, ready to change.", cx)
                        .child(Textarea::new(&self.long_default).h(px(72.))),
                )
                .child(self.insert_switch(cx))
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
                .child(self.insert_switch(cx))
                .into_any_element(),
            ChipKind::Toggle => v_flex()
                .gap_4()
                .child(
                    section("Name", "Shown next to the checkbox.", cx)
                        .child(div().child(Input::new(&self.label).small())),
                )
                .child(
                    Checkbox::new("checked")
                        .label("Checked to begin with")
                        .checked(self.checked)
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.checked = *checked;
                            cx.notify();
                        })),
                )
                .child(hint_text(
                    "It isn't inserted itself: use it in a condition, to decide what is.",
                    cx,
                ))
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
                    .child(section("Choices", hint, cx).child(self.choices(cx)))
                    .when(self.kind == ChipKind::Multi, |d| {
                        d.child(
                            section("Written as", "How several choices are joined.", cx)
                                .child(self.separators(cx)),
                        )
                    })
                    .child(self.insert_switch(cx))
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
            ChipKind::If | ChipKind::ElseIf => self.condition_settings(cx),
            ChipKind::Else | ChipKind::EndIf => hint_text("Part of a condition.", cx),
        }
    }
}

impl Render for TagEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        v_flex()
            .gap_5()
            .when(self.kind.is_field(), |d| {
                d.child(section("Type", "", cx).child(div().child(self.kind_menu(cx))))
            })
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
        .h(px(28.))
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
        .h(px(22.))
        .px_1p5()
        .rounded_sm()
        .bg(theme.muted)
        .text_xs()
        .font_family(theme.mono_font_family.clone())
        .cursor_pointer()
        .hover(|d| d.bg(theme.accent))
        .child(label.into())
}
