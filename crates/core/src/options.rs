//! Options: fields kept beside a snippet's text instead of inside it. They're only asked,
//! for conditions and formulas, so they have no place in the text, and every translation
//! shares them.
//!
//! An option is a field written as its tag (`{{ps:toggle label="Add a P.S."}}`). To parse
//! or insert a snippet, the options its text uses go in front of it, one per line; lines
//! holding only a silent tag insert nothing.

use std::ops::Range;

use crate::error::ParseError;
use crate::expr::Expr;
use crate::parse::{self, parse};
use crate::template::{Field, FieldKind, Tag, TagKind, Template};

/// The fields in a list of option tags. Anything that isn't one field tag, and a second
/// option of the same name, is skipped.
pub fn option_fields(options: &[String]) -> Vec<Field> {
    let mut fields: Vec<Field> = Vec::new();
    for source in options {
        if let [
            Tag {
                range,
                kind: TagKind::Field { field, .. },
            },
        ] = parse::tags(source).as_slice()
            && *range == (0..source.len())
            && !fields.iter().any(|f| f.name == field.name)
        {
            let mut field = field.clone();
            field.insert = is_toggle(&field);
            fields.push(field);
        }
    }
    fields
}

fn is_toggle(field: &Field) -> bool {
    matches!(field.kind, FieldKind::Toggle { .. })
}

fn prelude<'a>(options: impl Iterator<Item = &'a Field>) -> String {
    options.map(|f| f.to_tag() + "\n").collect()
}

/// Every well-formed tag of `body`, as [`crate::tags`], knowing its options: `{{tone}}` is
/// a use of the option `tone`, not a new field.
pub fn tags_with(options: &[Field], body: &str) -> Vec<Tag> {
    let mut source = prelude(options.iter());
    let offset = source.len();
    source.push_str(body);
    parse::tags(&source)
        .into_iter()
        .filter(|t| t.range.start >= offset)
        .map(|t| Tag {
            range: t.range.start - offset..t.range.end - offset,
            kind: t.kind,
        })
        .collect()
}

/// Whether a condition or formula reads the field `name`.
pub fn reads(formula: &str, name: &str) -> bool {
    Expr::parse(formula).is_ok_and(|e| e.variables().iter().any(|(n, _)| *n == name))
}

/// Whether `body` uses the option `name`, in a condition, a formula or as text.
pub fn uses_option(options: &[Field], body: &str, name: &str) -> bool {
    tags_with(options, body).iter().any(|t| used_by(t, name))
}

fn used_by(tag: &Tag, name: &str) -> bool {
    match &tag.kind {
        TagKind::If(f) | TagKind::ElseIf(f) | TagKind::Formula(f) => reads(f, name),
        TagKind::Field { field, .. } => field.name == name,
        _ => false,
    }
}

fn used_prelude(options: &[Field], body: &str) -> String {
    let all = tags_with(options, body);
    prelude(
        options
            .iter()
            .filter(|o| all.iter().any(|t| used_by(t, &o.name))),
    )
}

/// The snippet's full source: the options `body` uses, then `body`. Unused ones are left
/// out, so the form doesn't ask something that changes nothing.
pub fn with_options(options: &[Field], body: &str) -> String {
    used_prelude(options, body) + body
}

/// Parses `body` with its options. Error positions are in `body`.
pub fn parse_with(options: &[Field], body: &str) -> Result<Template, ParseError> {
    let prelude = used_prelude(options, body);
    let offset = prelude.len();
    parse(&(prelude + body)).map_err(|e| ParseError {
        span: e.span.start.saturating_sub(offset)..e.span.end.saturating_sub(offset),
        ..e
    })
}

/// Moves the fields that are only asked out of the text: returns them as option tags, and
/// the texts without them. `bodies` is one snippet in each of its languages. A field stays
/// where it is if the languages define it differently, or if it's inside a condition (it's
/// only asked when that holds). `None` if there's nothing to move.
pub fn lift_options(bodies: &[&str]) -> Option<(Vec<String>, Vec<String>)> {
    if bodies.iter().any(|b| parse(b).is_err()) {
        return None;
    }
    let mut options: Vec<Field> = Vec::new();
    // Defined in a way that can't move.
    let mut fixed: Vec<String> = Vec::new();
    for body in bodies {
        let mut depth = 0usize;
        for tag in parse::tags(body) {
            match tag.kind {
                TagKind::If(_) => depth += 1,
                TagKind::EndIf => depth = depth.saturating_sub(1),
                TagKind::Field {
                    field,
                    first_use: true,
                    ..
                } => {
                    let known = options.iter().find(|o| o.name == field.name);
                    if depth > 0
                        || (field.insert && !is_toggle(&field))
                        || known.is_some_and(|o| o.kind != field.kind)
                    {
                        fixed.push(field.name);
                    } else if known.is_none() {
                        options.push(field);
                    }
                }
                _ => {}
            }
        }
    }
    options.retain(|o| !fixed.contains(&o.name));
    if options.is_empty() {
        return None;
    }
    let bodies = bodies
        .iter()
        .map(|body| {
            let mut out = (*body).to_owned();
            // From the end, so the ranges before stay right.
            for tag in parse::tags(body).into_iter().rev() {
                if let TagKind::Field {
                    field,
                    first_use: true,
                    ..
                } = &tag.kind
                    && options.iter().any(|o| o.name == field.name)
                {
                    let range = with_line(&out, tag.range);
                    out.replace_range(range, "");
                }
            }
            out
        })
        .collect();
    Some((options.iter().map(Field::to_tag).collect(), bodies))
}

/// `range`, grown to its whole line if nothing else is on it.
fn with_line(text: &str, range: Range<usize>) -> Range<usize> {
    let start = text[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let end = text[range.end..]
        .find('\n')
        .map_or(text.len(), |i| range.end + i + 1);
    let alone =
        text[start..range.start].trim().is_empty() && text[range.end..end].trim().is_empty();
    if alone { start..end } else { range }
}
