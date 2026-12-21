//! Writing tags back as source text, so tags can be built from a form instead of typed.
//! [`crate::parse`] reads back exactly what's written here.

use crate::date::DateFormat;
use crate::template::{Field, FieldKind, TagKind};

const DEFAULT_SEPARATOR: &str = ", ";

impl Field {
    /// The tag that defines this field, e.g. `{{day:select options="Mon|Tue"}}`. Attributes
    /// that hold their default value are left out.
    ///
    /// An option ending in a backslash can't be written unambiguously; its backslash is
    /// dropped.
    pub fn to_tag(&self) -> String {
        let mut attrs = Vec::new();
        if let Some(label) = &self.label {
            attrs.push(("label", label.clone()));
        }
        let ty = match &self.kind {
            FieldKind::Text { default } | FieldKind::Multiline { default } => {
                if let Some(default) = default {
                    attrs.push(("default", default.clone()));
                }
                matches!(self.kind, FieldKind::Multiline { .. }).then_some("multiline")
            }
            FieldKind::Date { format } => {
                if *format != DateFormat::default_date() {
                    attrs.push(("format", format.to_source()));
                }
                Some("date")
            }
            FieldKind::Select { options, default } => {
                attrs.push(("options", join_options(options.iter())));
                if let Some(option) = default.and_then(|i| options.get(i)) {
                    attrs.push(("default", option.clone()));
                }
                Some("select")
            }
            FieldKind::Multi {
                options,
                default,
                separator,
            } => {
                attrs.push(("options", join_options(options.iter())));
                let chosen: Vec<&String> = default.iter().filter_map(|&i| options.get(i)).collect();
                if !chosen.is_empty() {
                    attrs.push(("default", join_options(chosen.into_iter())));
                }
                if separator != DEFAULT_SEPARATOR {
                    attrs.push(("separator", separator.clone()));
                }
                Some("multi")
            }
            FieldKind::Toggle { default } => {
                if *default {
                    attrs.push(("default", "yes".to_owned()));
                }
                Some("toggle")
            }
        };
        if !self.insert {
            attrs.push(("insert", "no".to_owned()));
        }
        let mut out = format!("{{{{{}", self.name);
        if let Some(ty) = ty {
            out.push(':');
            out.push_str(ty);
        }
        for (key, value) in attrs {
            out.push(' ');
            out.push_str(key);
            out.push('=');
            out.push_str(&quote(&value));
        }
        out.push_str("}}");
        out
    }
}

impl TagKind {
    /// The tag's source text. A field's later use is written as a bare reference.
    pub fn to_tag(&self) -> String {
        let builtin = |name: &str, format: &DateFormat, default: DateFormat| {
            if *format == default {
                format!("{{{{@{name}}}}}")
            } else {
                format!("{{{{@{name} format={}}}}}", quote(&format.to_source()))
            }
        };
        match self {
            Self::Field {
                field,
                first_use: true,
                ..
            } => field.to_tag(),
            Self::Field { field, format, .. } => match format {
                Some(f) => format!("{{{{{} format={}}}}}", field.name, quote(&f.to_source())),
                None => format!("{{{{{}}}}}", field.name),
            },
            Self::Date(f) => builtin("date", f, DateFormat::default_date()),
            Self::Time(f) => builtin("time", f, DateFormat::default_time()),
            Self::Clipboard => "{{@clipboard}}".to_owned(),
            Self::Cursor => "{{@cursor}}".to_owned(),
            Self::Formula(source) => format!("{{{{= {source}}}}}"),
            Self::If(source) => format!("{{{{#if {source}}}}}"),
            Self::ElseIf(source) => format!("{{{{#elif {source}}}}}"),
            Self::Else => "{{#else}}".to_owned(),
            Self::EndIf => "{{/if}}".to_owned(),
        }
    }
}

/// A field name made from a label: lowercase letters, digits and `_`, starting with a letter
/// or `_`, and not one `taken` reports as used (a number is added).
pub fn field_name(label: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut base = String::new();
    for c in label.trim().chars() {
        if c.is_alphanumeric() {
            base.extend(c.to_lowercase());
        } else if !base.is_empty() && !base.ends_with('_') {
            base.push('_');
        }
    }
    let base = base.trim_end_matches('_');
    let base = match base.chars().next() {
        None => "field".to_owned(),
        Some(c) if c.is_numeric() => format!("_{base}"),
        Some(_) => base.to_owned(),
    };
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}_{n}"))
        .find(|name| !taken(name))
        .unwrap_or(base)
}

fn join_options<'a>(items: impl Iterator<Item = &'a String>) -> String {
    items
        .map(|item| item.trim_end_matches('\\').replace('|', "\\|"))
        .collect::<Vec<_>>()
        .join("|")
}

/// A quoted attribute value. Inside quotes, `\"`, `\\` and `\n` are escapes.
fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
