use std::collections::HashMap;
use std::str::FromStr;

use crate::date::{Date, DateFormat, DateTime};
use crate::error::ParseError;

/// A parsed snippet body.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub(crate) segments: Vec<Segment>,
    pub(crate) fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Segment {
    Text(String),
    /// A reference to `fields[index]`. `format` overrides a date field's format here only.
    Field {
        index: usize,
        format: Option<DateFormat>,
    },
    Date(DateFormat),
    Clipboard,
    Cursor,
}

/// A form field. Each name appears once, however often the template uses it.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub label: Option<String>,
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
    /// A field. `first_use` is false for a later `{{name}}` that reuses it; `format`
    /// overrides a date field's format at that spot.
    Field {
        field: Field,
        first_use: bool,
        format: Option<DateFormat>,
    },
    /// `{{@date}}`
    Date(DateFormat),
    /// `{{@time}}`
    Time(DateFormat),
    Clipboard,
    Cursor,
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
        let mut text = String::new();
        let mut cursor = None;
        for segment in &self.segments {
            match segment {
                Segment::Text(s) => text.push_str(s),
                Segment::Field { index, format } => {
                    if let Some(field) = self.fields.get(*index) {
                        let value = values.get(&field.name);
                        render_field(&mut text, field, value, format.as_ref(), ctx);
                    }
                }
                Segment::Date(format) => format.write(&mut text, ctx.now),
                Segment::Clipboard => text.push_str(ctx.clipboard.as_deref().unwrap_or("")),
                Segment::Cursor => cursor = Some(text.len()),
            }
        }
        Rendered { text, cursor }
    }
}

fn render_field(
    out: &mut String,
    field: &Field,
    value: Option<&Value>,
    format_override: Option<&DateFormat>,
    ctx: &Context,
) {
    match (&field.kind, value) {
        (_, Some(Value::Text(s))) => out.push_str(s),
        (FieldKind::Text { default } | FieldKind::Multiline { default }, _) => {
            out.push_str(default.as_deref().unwrap_or(""));
        }
        (FieldKind::Date { format }, value) => {
            let date = match value {
                Some(Value::Date(d)) => *d,
                _ => ctx.now.date(),
            };
            format_override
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
}

impl FromStr for Template {
    type Err = ParseError;

    fn from_str(src: &str) -> Result<Self, Self::Err> {
        crate::parse(src)
    }
}
