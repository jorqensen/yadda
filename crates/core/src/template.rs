use std::collections::HashMap;
use std::str::FromStr;

use crate::date::{Date, DateFormat, DateTime};
use crate::error::ParseError;
use crate::expr::{Env, Expr, Val};
use crate::style::{Shift, Style};

/// A parsed snippet body.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub(crate) segments: Vec<Segment>,
    pub(crate) fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Segment {
    Text(String),
    /// A reference to `fields[index]`, with how it's written here.
    Field {
        index: usize,
        style: Style,
        /// Inserts nothing (a definition with `insert=no`).
        silent: bool,
    },
    Date {
        format: DateFormat,
        add: Option<Shift>,
    },
    Clipboard(Style),
    Cursor,
    /// `{{= …}}`
    Formula(Expr),
    /// `{{#if}}…{{#elif}}…{{#else}}…{{/if}}`: the first branch whose condition holds, else
    /// `otherwise`.
    If {
        branches: Vec<(Expr, Vec<Segment>)>,
        otherwise: Vec<Segment>,
    },
    /// A segment with its lines to itself, so they go when it inserts nothing.
    WholeLines(Box<Segment>),
}

/// A form field. Each name appears once, however often the template uses it.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub label: Option<String>,
    /// Whether the defining tag inserts the answer. With `insert=no` the field is only asked
    /// (for conditions and formulas); later bare uses still insert it.
    pub insert: bool,
    pub kind: FieldKind,
}

impl Field {
    /// The text to show in the form: the label, or the name if there's no label.
    pub fn label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldKind {
    Text {
        default: Option<String>,
    },
    Multiline {
        default: Option<String>,
    },
    /// The picker should start at today.
    Date {
        format: DateFormat,
    },
    /// `default` indexes into `options`.
    Select {
        options: Vec<String>,
        default: Option<usize>,
    },
    /// `default` indexes into `options`.
    Multi {
        options: Vec<String>,
        default: Vec<usize>,
        separator: String,
    },
    /// A yes/no checkbox. It inserts nothing itself; conditions and formulas read it.
    Toggle {
        default: bool,
    },
}

/// A tag found by [`crate::tags`]: where it sits in the source and what it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    /// Byte range of the whole tag, `{{` to `}}`.
    pub range: std::ops::Range<usize>,
    pub kind: TagKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TagKind {
    /// A field, and how it's written at this spot. `first_use` is false for a later
    /// `{{name}}` that reuses it; only those have a `format` in their style.
    Field {
        field: Field,
        first_use: bool,
        style: Style,
    },
    /// `{{@date}}`, moved by `add`.
    Date {
        format: DateFormat,
        add: Option<Shift>,
    },
    /// `{{@time}}`
    Time(DateFormat),
    /// `{{@clipboard}}`, with how it's written.
    Clipboard(Style),
    Cursor,
    /// `{{= formula}}`, with the formula's trimmed source.
    Formula(String),
    /// `{{#if condition}}`
    If(String),
    /// `{{#elif condition}}`
    ElseIf(String),
    /// `{{#else}}`
    Else,
    /// `{{/if}}`
    EndIf,
}

/// A value entered in the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Inserted verbatim, whatever the field type.
    Text(String),
    Date(Date),
    /// An index into a select's options.
    Choice(usize),
    /// Indexes into a multi's options, inserted in this order.
    Choices(Vec<usize>),
    /// A toggle's state.
    Toggle(bool),
}

/// Form values by field name.
pub type Values = HashMap<String, Value>;

/// What the caller knows about the environment at render time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// Current local time, for `@date`, `@time` and empty date fields.
    pub now: DateTime,
    pub clipboard: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub text: String,
    /// Byte offset into `text` where `{{@cursor}}` was, if present.
    pub cursor: Option<usize>,
    /// Formulas that failed, as `formula: problem`. A failed formula inserts nothing and a
    /// failed condition counts as false.
    pub errors: Vec<String>,
}

impl Template {
    /// Unique fields in order of first appearance.
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }

    /// Whether a form must be shown before inserting.
    pub fn needs_form(&self) -> bool {
        !self.fields.is_empty()
    }

    /// Never fails: a missing or unusable value falls back to the field's default, then to
    /// nothing. A missing date falls back to today.
    pub fn render(&self, values: &Values, ctx: &Context) -> Rendered {
        let mut walk = Walk::new(self, values, ctx);
        walk.segments(&self.segments);
        walk.close_gaps();
        Rendered {
            text: walk.text,
            cursor: walk.cursor,
            errors: walk.errors,
        }
    }

    /// For each field (as in [`Self::fields`]), whether it matters with these values: it's
    /// used outside every condition that's false, or a formula or condition that's
    /// evaluated reads it. The form hides the others.
    pub fn visible_fields(&self, values: &Values, ctx: &Context) -> Vec<bool> {
        let mut walk = Walk::new(self, values, ctx);
        walk.segments(&self.segments);
        walk.visible
    }

    /// Evaluates a formula against this template's fields. Errors are short messages.
    #[cfg(test)]
    pub(crate) fn evaluate(
        &self,
        formula: &str,
        values: &Values,
        ctx: &Context,
    ) -> Result<String, String> {
        let expr = Expr::parse(formula).map_err(|e| e.message)?;
        let vars = self.vars(values, ctx);
        let env = Env {
            vars: &vars,
            now: ctx.now,
            clipboard: ctx.clipboard.as_deref().unwrap_or(""),
        };
        expr.eval(&env).map(|v| v.display())
    }

    /// Every field's value as formulas see it.
    fn vars(&self, values: &Values, ctx: &Context) -> HashMap<String, Val> {
        self.fields
            .iter()
            .map(|f| (f.name.clone(), field_val(f, values.get(&f.name), ctx)))
            .collect()
    }
}

/// Where nothing was inserted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gap {
    /// By something on lines of its own.
    Lines(usize),
    /// By a condition inside a line.
    Words(usize),
}

/// One pass over the tree: renders text and notes which fields were reached.
struct Walk<'a> {
    fields: &'a [Field],
    values: &'a Values,
    ctx: &'a Context,
    vars: HashMap<String, Val>,
    text: String,
    cursor: Option<usize>,
    errors: Vec<String>,
    visible: Vec<bool>,
    /// Where something that takes the space around it along inserted nothing.
    gaps: Vec<Gap>,
}

impl<'a> Walk<'a> {
    fn new(template: &'a Template, values: &'a Values, ctx: &'a Context) -> Self {
        Self {
            fields: &template.fields,
            values,
            ctx,
            vars: template.vars(values, ctx),
            text: String::new(),
            cursor: None,
            errors: Vec::new(),
            visible: vec![false; template.fields.len()],
            gaps: Vec::new(),
        }
    }

    fn segments(&mut self, segments: &[Segment]) {
        for segment in segments {
            match segment {
                Segment::Text(s) => self.text.push_str(s),
                Segment::Field {
                    index,
                    style,
                    silent,
                } => {
                    if let Some(field) = self.fields.get(*index) {
                        if let Some(v) = self.visible.get_mut(*index) {
                            *v = true;
                        }
                        if *silent {
                            continue;
                        }
                        let value = self.values.get(&field.name);
                        render_field(&mut self.text, field, value, style, self.ctx);
                    }
                }
                Segment::Date { format, add } => {
                    let now = match add {
                        Some(add) => self.ctx.now.on(add.apply(self.ctx.now.date())),
                        None => self.ctx.now,
                    };
                    format.write(&mut self.text, now);
                }
                Segment::Clipboard(style) => {
                    let text = self.ctx.clipboard.as_deref().unwrap_or("");
                    self.text.push_str(&style.apply(text));
                }
                Segment::Cursor => self.cursor = Some(self.text.len()),
                Segment::Formula(expr) => {
                    if let Some(value) = self.eval(expr) {
                        self.text.push_str(&value.display());
                    }
                }
                Segment::If {
                    branches,
                    otherwise,
                } => {
                    let start = self.text.len();
                    let taken = branches
                        .iter()
                        .find(|(condition, _)| self.eval(condition).is_some_and(|v| v.truthy()));
                    match taken {
                        Some((_, body)) => self.segments(body),
                        None => self.segments(otherwise),
                    }
                    if self.text.len() == start {
                        self.gaps.push(Gap::Words(start));
                    }
                }
                Segment::WholeLines(segment) => {
                    let (start, gaps) = (self.text.len(), self.gaps.len());
                    self.segments(std::slice::from_ref(segment));
                    if self.text.len() == start {
                        // Instead of those of what's in it.
                        self.gaps.truncate(gaps);
                        self.gaps.push(Gap::Lines(start));
                    }
                }
            }
        }
    }

    /// Removes the empty lines left by fields and blocks that inserted nothing: their own
    /// line, and one of the blank lines around it if there's one on both sides. The line the
    /// cursor goes on stays. A condition inside a line takes one of the spaces around it.
    fn close_gaps(&mut self) {
        let mut gaps = std::mem::take(&mut self.gaps);
        gaps.dedup();
        // From the end, so the positions before stay right.
        for gap in gaps.into_iter().rev() {
            let (Gap::Lines(at) | Gap::Words(at)) = gap;
            let (Some(before), Some(after)) = (self.text.get(..at), self.text.get(at..)) else {
                continue;
            };
            let blank_after = after.len() - after.trim_start_matches('\n').len();
            let mut cut = if matches!(gap, Gap::Words(_)) {
                match spare_space(before, after) {
                    Some(Side::Before) => at - 1..at,
                    Some(Side::After) => at..at + 1,
                    None => continue,
                }
            } else if after.is_empty() {
                before.trim_end_matches('\n').len()..at
            } else if before.is_empty() {
                0..blank_after
            } else if before.ends_with("\n\n") {
                at..at + blank_after.min(2)
            } else {
                at..at + blank_after.min(1)
            };
            if let Some(cursor) = &mut self.cursor {
                if *cursor > at {
                    cut.end = cut.end.min(*cursor);
                    *cursor -= cut.len();
                } else {
                    cut.start = cut.start.max(*cursor);
                }
            }
            self.text.replace_range(cut, "");
        }
    }

    /// Evaluates a formula and marks the fields it reads as visible. Errors are collected.
    fn eval(&mut self, expr: &Expr) -> Option<Val> {
        for (name, _) in expr.variables() {
            if let Some(i) = self.fields.iter().position(|f| f.name == name)
                && let Some(v) = self.visible.get_mut(i)
            {
                *v = true;
            }
        }
        let env = Env {
            vars: &self.vars,
            now: self.ctx.now,
            clipboard: self.ctx.clipboard.as_deref().unwrap_or(""),
        };
        match expr.eval(&env) {
            Ok(value) => Some(value),
            Err(problem) => {
                self.errors.push(format!("{}: {problem}", expr.source()));
                None
            }
        }
    }
}

enum Side {
    Before,
    After,
}

/// On which side of an empty place there's a space too many: it's next to another one, at the
/// start or end of a line, or before punctuation.
fn spare_space(before: &str, after: &str) -> Option<Side> {
    let starts_line = before.is_empty() || before.ends_with('\n');
    if after.starts_with(' ') && (starts_line || before.ends_with(' ')) {
        return Some(Side::After);
    }
    let ends = after.is_empty() || after.starts_with(['\n', '.', ',', ';', ':', '!', '?', ')']);
    (before.ends_with(' ') && ends).then_some(Side::Before)
}

/// A field's value as formulas see it.
fn field_val(field: &Field, value: Option<&Value>, ctx: &Context) -> Val {
    match (&field.kind, value) {
        (FieldKind::Toggle { .. }, Some(Value::Toggle(on))) => Val::Bool(*on),
        (FieldKind::Toggle { default }, _) => Val::Bool(*default),
        (_, Some(Value::Text(s))) => Val::Text(s.clone()),
        (FieldKind::Text { default } | FieldKind::Multiline { default }, _) => {
            Val::Text(default.clone().unwrap_or_default())
        }
        (FieldKind::Date { .. }, Some(Value::Date(d))) => Val::Text(d.to_string()),
        (FieldKind::Date { .. }, _) => Val::Text(ctx.now.date().to_string()),
        (FieldKind::Select { options, default }, value) => {
            let index = match value {
                Some(Value::Choice(i)) => Some(*i),
                _ => *default,
            };
            Val::Text(
                index
                    .and_then(|i| options.get(i))
                    .cloned()
                    .unwrap_or_default(),
            )
        }
        (
            FieldKind::Multi {
                options, default, ..
            },
            value,
        ) => {
            let indexes = match value {
                Some(Value::Choices(v)) => v.as_slice(),
                Some(Value::Choice(i)) => std::slice::from_ref(i),
                _ => default.as_slice(),
            };
            Val::List(
                indexes
                    .iter()
                    .filter_map(|&i| options.get(i).cloned().map(Val::Text))
                    .collect(),
            )
        }
    }
}

fn render_field(
    out: &mut String,
    field: &Field,
    value: Option<&Value>,
    style: &Style,
    ctx: &Context,
) {
    let start = out.len();
    match (&field.kind, value) {
        (FieldKind::Toggle { .. }, _) => {}
        (_, Some(Value::Text(s))) => out.push_str(s),
        (FieldKind::Text { default } | FieldKind::Multiline { default }, _) => {
            out.push_str(default.as_deref().unwrap_or(""));
        }
        (FieldKind::Date { format }, value) => {
            let date = match value {
                Some(Value::Date(d)) => *d,
                _ => ctx.now.date(),
            };
            let date = style.add.map_or(date, |add| add.apply(date));
            style
                .format
                .as_ref()
                .unwrap_or(format)
                .write(out, DateTime::midnight(date));
        }
        (FieldKind::Select { options, default }, value) => {
            let index = match value {
                Some(Value::Choice(i)) => Some(*i),
                _ => *default,
            };
            if let Some(option) = index.and_then(|i| options.get(i)) {
                out.push_str(option);
            }
        }
        (
            FieldKind::Multi {
                options,
                default,
                separator,
            },
            value,
        ) => {
            let indexes = match value {
                Some(Value::Choices(v)) => v.as_slice(),
                Some(Value::Choice(i)) => std::slice::from_ref(i),
                _ => default.as_slice(),
            };
            let chosen: Vec<&str> = indexes
                .iter()
                .filter_map(|&i| options.get(i).map(String::as_str))
                .collect();
            out.push_str(&chosen.join(separator));
        }
    }
    let text = style.apply(&out[start..]);
    out.truncate(start);
    out.push_str(&text);
}

impl FromStr for Template {
    type Err = ParseError;

    fn from_str(src: &str) -> Result<Self, Self::Err> {
        crate::parse(src)
    }
}
