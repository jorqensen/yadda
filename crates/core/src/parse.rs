use std::collections::HashMap;
use std::ops::Range;

use crate::date::DateFormat;
use crate::error::{ParseError, ParseErrorKind as Kind};
use crate::expr::Expr;
use crate::style::{Shift, Style, TextCase};
use crate::template::{Field, FieldKind, Segment, Tag, TagKind, Template};

const DEFAULT_SEPARATOR: &str = ", ";

/// Parses a snippet body. See the crate docs for the grammar.
pub fn parse(src: &str) -> Result<Template, ParseError> {
    let mut parser = Parser::new(src, None);
    parser.run()?;
    parser.flush_text();
    if let Some(open) = parser.blocks.first() {
        return Err(ParseError::new(Kind::UnclosedBlock, open.span.clone()));
    }
    if let Some((name, span)) = parser
        .reads
        .iter()
        .find(|(name, _)| !parser.by_name.contains_key(name))
    {
        return Err(ParseError::new(
            Kind::UnknownField(name.clone()),
            span.clone(),
        ));
    }
    Ok(Template {
        segments: parser.segments,
        fields: parser.fields,
    })
}

/// Every well-formed tag in `src`, in order, for showing tags as chips. Unlike [`parse`] it
/// doesn't stop at an error: a tag that doesn't parse is skipped and stays plain text.
pub fn tags(src: &str) -> Vec<Tag> {
    let mut parser = Parser::new(src, Some(Vec::new()));
    // Lenient mode never fails.
    let _ = parser.run();
    parser.tags.unwrap_or_default()
}

/// Whether the field tag `tag` defines its field, and isn't just a use of it: `{{name}}` or
/// `{{name case=upper}}`.
pub fn defines_field(tag: &str) -> bool {
    scan_tag(tag, 0).is_ok_and(|t| t.defines())
}

/// `src` with every field defined where it's first used, and only there. A first use that
/// isn't a definition, or differs from the field in `fields`, becomes its definition; later
/// ones become plain uses. How the answer is written at each spot is kept, as far as it suits
/// the field's type. Fields in `options` are defined outside the text.
pub fn settle(src: &str, options: &[Field], fields: &[Field]) -> String {
    let mut out = String::with_capacity(src.len());
    let mut seen: HashMap<String, Option<FieldKind>> = options
        .iter()
        .map(|o| (o.name.clone(), Some(o.kind.clone())))
        .collect();
    let (mut copied, mut pos) = (0, 0);
    while let Some(rel) = src[pos..].find("{{") {
        let open = pos + rel;
        let before = &src[pos..open];
        let escaped = (before.len() - before.trim_end_matches('\\').len()) % 2 == 1;
        let Some(tag) = (!escaped).then(|| scan_tag(src, open).ok()).flatten() else {
            pos = open + 2;
            continue;
        };
        pos = tag.span.end;
        let Head::Field { name, ty } = &tag.head else {
            continue;
        };
        let defines = tag.defines();
        let replacement = if let Some(kind) = seen.get(name) {
            let suits = |a: &RawAttr| {
                kind.as_ref()
                    .is_none_or(|k| Style::attributes(k).contains(&a.key.as_str()))
            };
            let spot = |a: &&RawAttr| Style::ATTRIBUTES.contains(&a.key.as_str());
            // A definition's format is the field's, not this spot's.
            let kept = |a: &&RawAttr| suits(a) && !(defines && a.key == "format");
            (defines || !tag.attrs.iter().all(suits)).then(|| {
                let attrs = tag.attrs.iter().filter(spot).filter(kept);
                attrs.fold(format!("{{{{{name}"), |out, a| {
                    out + " " + &a.key + "=" + &src[a.value_span.clone()]
                }) + "}}"
            })
        } else {
            let known = fields.iter().find(|f| f.name == *name);
            let now = new_field(&tag, name, ty.as_ref(), true).ok();
            let kind = known.or(now.as_ref()).map(|f| f.kind.clone());
            seen.insert(name.clone(), kind);
            known.and_then(|field| {
                let mut field = field.clone();
                // A bare use inserts the answer, and still does as the definition.
                field.insert |= !defines;
                let bare_date = !defines && matches!(field.kind, FieldKind::Date { .. });
                (now.as_ref() != Some(&field) || bare_date).then(|| {
                    let allowed = Style::attributes(&field.kind);
                    let style = Attrs { tag: &tag }.style(allowed).unwrap_or_default();
                    field.to_tag_with(&style)
                })
            })
        };
        if let Some(text) = replacement {
            out.push_str(&src[copied..open]);
            out.push_str(&text);
            copied = pos;
        }
    }
    out.push_str(&src[copied..]);
    out
}

struct Parser<'a> {
    src: &'a str,
    segments: Vec<Segment>,
    fields: Vec<Field>,
    by_name: HashMap<String, usize>,
    /// Literal text not yet pushed as a segment.
    text: String,
    has_cursor: bool,
    /// `Some` in lenient mode: tags are collected and bad ones skipped.
    tags: Option<Vec<Tag>>,
    /// `{{#if}}` blocks not yet closed, innermost last.
    blocks: Vec<OpenIf>,
    /// Field names formulas read, with their spans, checked once every field is known.
    reads: Vec<(String, Range<usize>)>,
}

/// An `{{#if}}` being parsed. `segments` collects the current branch meanwhile.
struct OpenIf {
    /// What came before the `{{#if}}`.
    outer: Vec<Segment>,
    branches: Vec<(Expr, Vec<Segment>)>,
    /// The current branch's condition; `None` inside `{{#else}}`.
    condition: Option<Expr>,
    /// Nothing comes before the `{{#if}}` on its line.
    at_line_start: bool,
    span: Range<usize>,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str, tags: Option<Vec<Tag>>) -> Self {
        Self {
            src,
            segments: Vec::new(),
            fields: Vec::new(),
            by_name: HashMap::new(),
            text: String::new(),
            has_cursor: false,
            tags,
            blocks: Vec::new(),
            reads: Vec::new(),
        }
    }

    fn run(&mut self) -> Result<(), ParseError> {
        let src = self.src;
        let mut pos = 0;
        while let Some(rel) = src[pos..].find("{{") {
            let open = pos + rel;
            // Backslashes are only special in a run right before `{{`: each pair becomes one
            // backslash, and an odd one out makes the `{{` literal.
            let before = &src[pos..open];
            let kept = before.trim_end_matches('\\');
            let run = before.len() - kept.len();
            self.text.push_str(kept);
            self.text.extend(std::iter::repeat_n('\\', run / 2));
            if run % 2 == 1 {
                self.text.push_str("{{");
                pos = open + 2;
            } else {
                let lenient = self.tags.is_some();
                match scan_tag(src, open) {
                    Ok(tag) => {
                        pos = tag.span.end;
                        // A tag that inserts nothing, alone on its line, takes the line with
                        // it, so blocks don't leave blank lines behind.
                        if self.is_silent(&tag)
                            && let Some(end) = standalone(src, open, pos)
                        {
                            let lead = &src[src[..open].rfind('\n').map_or(0, |i| i + 1)..open];
                            if self.text.ends_with(lead) {
                                self.text.truncate(self.text.len() - lead.len());
                            }
                            pos = end;
                        }
                        match self.add_tag(tag) {
                            Err(_) if lenient => {}
                            result => result?,
                        }
                    }
                    Err(_) if lenient => pos = open + 2,
                    Err(e) => return Err(e),
                }
            }
        }
        self.text.push_str(&src[pos..]);
        Ok(())
    }

    /// Block tags, toggles and fields defined with `insert=no` insert nothing.
    fn is_silent(&self, tag: &RawTag) -> bool {
        match &tag.head {
            Head::If(_) | Head::Elif(_) | Head::Else | Head::End => true,
            Head::Field { name, ty } => match self.by_name.get(name) {
                Some(&i) => matches!(
                    self.fields.get(i).map(|f| &f.kind),
                    Some(FieldKind::Toggle { .. })
                ),
                None => {
                    ty.as_ref().is_some_and(|(ty, _)| ty == "toggle")
                        || tag
                            .attrs
                            .iter()
                            .any(|a| a.key == "insert" && yes_no(&a.value) == Some(false))
                }
            },
            Head::Builtin { .. } | Head::Formula(_) => false,
        }
    }

    fn note_reads(&mut self, formula: &Formula) {
        for (name, span) in formula.expr.variables() {
            let span = formula.offset + span.start..formula.offset + span.end;
            self.reads.push((name.to_owned(), span));
        }
    }

    fn block(&mut self, tag: &RawTag) -> Result<(), ParseError> {
        let misplaced = |what| {
            Err(ParseError::new(
                Kind::MisplacedBlock(what),
                tag.span.clone(),
            ))
        };
        let kind = match &tag.head {
            Head::If(f) => TagKind::If(f.expr.source().to_owned()),
            Head::Elif(f) => TagKind::ElseIf(f.expr.source().to_owned()),
            Head::Else => TagKind::Else,
            _ => TagKind::EndIf,
        };
        self.record(tag, kind);
        if let Head::If(f) | Head::Elif(f) = &tag.head {
            self.note_reads(f);
        }
        self.flush_text();
        let body = std::mem::take(&mut self.segments);
        match &tag.head {
            Head::If(f) => self.blocks.push(OpenIf {
                outer: body,
                branches: Vec::new(),
                condition: Some(f.expr.clone()),
                at_line_start: self.at_line_start(tag),
                span: tag.span.clone(),
            }),
            Head::Elif(_) | Head::Else => {
                let Some(open) = self.blocks.last_mut() else {
                    return misplaced("{{#elif}} and {{#else}} belong inside {{#if}}…{{/if}}");
                };
                let Some(condition) = open.condition.take() else {
                    return misplaced("nothing can follow {{#else}} before {{/if}}");
                };
                open.branches.push((condition, body));
                if let Head::Elif(f) = &tag.head {
                    open.condition = Some(f.expr.clone());
                }
            }
            _ => {
                let Some(mut open) = self.blocks.pop() else {
                    self.segments = body;
                    return misplaced("this {{/if}} has no {{#if}}");
                };
                let otherwise = match open.condition.take() {
                    Some(condition) => {
                        open.branches.push((condition, body));
                        Vec::new()
                    }
                    None => body,
                };
                // An `{{/if}}` alone on its line has taken that line already.
                let rest = &self.src[tag.span.end..];
                let whole_lines = open.at_line_start
                    && (rest.is_empty() || rest.starts_with('\n'))
                    && standalone(self.src, tag.span.start, tag.span.end).is_none();
                self.segments = open.outer;
                self.push(
                    Segment::If {
                        branches: open.branches,
                        otherwise,
                    },
                    whole_lines,
                );
            }
        }
        Ok(())
    }

    fn flush_text(&mut self) {
        if !self.text.is_empty() {
            self.segments
                .push(Segment::Text(std::mem::take(&mut self.text)));
        }
    }

    /// `whole_lines`: the segment has its lines to itself, and takes them with it when it
    /// inserts nothing.
    fn push(&mut self, segment: Segment, whole_lines: bool) {
        self.flush_text();
        self.segments.push(if whole_lines {
            Segment::WholeLines(Box::new(segment))
        } else {
            segment
        });
    }

    fn at_line_start(&self, tag: &RawTag) -> bool {
        tag.span.start == 0 || self.src[..tag.span.start].ends_with('\n')
    }

    fn add_tag(&mut self, tag: RawTag) -> Result<(), ParseError> {
        // A silent tag alone on its line has taken that line already.
        let rest = &self.src[tag.span.end..];
        let whole_line = self.at_line_start(&tag)
            && (rest.is_empty() || rest.starts_with('\n'))
            && !self.is_silent(&tag);
        match &tag.head {
            Head::Formula(f) => {
                self.note_reads(f);
                self.record(&tag, TagKind::Formula(f.expr.source().to_owned()));
                self.push(Segment::Formula(f.expr.clone()), whole_line);
            }
            Head::If(_) | Head::Elif(_) | Head::Else | Head::End => self.block(&tag)?,
            Head::Builtin { name, span } => {
                let kind = match name.as_str() {
                    "date" => {
                        let attrs = Attrs::check(&tag, &["format", "add"])?;
                        TagKind::Date {
                            format: attrs.format()?.unwrap_or_else(DateFormat::default_date),
                            add: attrs.shift()?,
                        }
                    }
                    "time" => {
                        let attrs = Attrs::check(&tag, &["format"])?;
                        TagKind::Time(attrs.format()?.unwrap_or_else(DateFormat::default_time))
                    }
                    "clipboard" => {
                        let attrs = Attrs::check(&tag, Style::LINES)?;
                        TagKind::Clipboard(attrs.style(Style::LINES)?)
                    }
                    "cursor" => {
                        Attrs::check(&tag, &[])?;
                        if self.has_cursor {
                            return Err(ParseError::new(Kind::MultipleCursors, tag.span.clone()));
                        }
                        self.has_cursor = true;
                        TagKind::Cursor
                    }
                    _ => {
                        return Err(ParseError::new(
                            Kind::UnknownBuiltin(name.clone()),
                            span.clone(),
                        ));
                    }
                };
                let segment = match &kind {
                    TagKind::Date { format, add } => Segment::Date {
                        format: format.clone(),
                        add: *add,
                    },
                    TagKind::Time(format) => Segment::Date {
                        format: format.clone(),
                        add: None,
                    },
                    TagKind::Clipboard(style) => Segment::Clipboard(style.clone()),
                    _ => Segment::Cursor,
                };
                self.record(&tag, kind);
                // `{{@cursor}}` inserts nothing but wants its line.
                let whole_line = whole_line && !matches!(segment, Segment::Cursor);
                self.push(segment, whole_line);
            }
            Head::Field { name, ty } => {
                let first_use = !self.by_name.contains_key(name);
                let segment = match self.by_name.get(name) {
                    Some(&index) => self.repeat_field(&tag, name, ty.is_some(), index)?,
                    None => {
                        let field = new_field(&tag, name, ty.as_ref(), self.tags.is_some())?;
                        // The definition's format is the field's.
                        let mut style =
                            Attrs { tag: &tag }.style(Style::attributes(&field.kind))?;
                        style.format = None;
                        let index = self.fields.len();
                        let silent = !field.insert;
                        self.fields.push(field);
                        self.by_name.insert(name.clone(), index);
                        Segment::Field {
                            index,
                            style,
                            silent,
                        }
                    }
                };
                if self.tags.is_some()
                    && let Segment::Field { index, style, .. } = &segment
                    && let Some(field) = self.fields.get(*index)
                {
                    let kind = TagKind::Field {
                        field: field.clone(),
                        first_use,
                        style: style.clone(),
                    };
                    self.record(&tag, kind);
                }
                self.push(segment, whole_line);
            }
        }
        Ok(())
    }

    fn record(&mut self, tag: &RawTag, kind: TagKind) {
        if let Some(tags) = &mut self.tags {
            tags.push(Tag {
                range: tag.span.clone(),
                kind,
            });
        }
    }

    /// A later use of a field may only say how it's written there.
    fn repeat_field(
        &self,
        tag: &RawTag,
        name: &str,
        has_type: bool,
        index: usize,
    ) -> Result<Segment, ParseError> {
        let allowed = self
            .fields
            .get(index)
            .map_or(&[][..], |f| Style::attributes(&f.kind));
        let conflict = has_type || tag.attrs.iter().any(|a| !allowed.contains(&a.key.as_str()));
        if conflict {
            return Err(ParseError::new(
                Kind::ConflictingDefinition(name.to_owned()),
                tag.span.clone(),
            ));
        }
        let attrs = Attrs::check(tag, allowed)?;
        Ok(Segment::Field {
            index,
            style: attrs.style(allowed)?,
            silent: false,
        })
    }
}

/// The field `tag` defines. `lenient` also reads a use of a field that's defined elsewhere, e.g.
/// `{{due add="7 days"}}` by itself: its type follows from the attributes.
fn new_field(
    tag: &RawTag,
    name: &str,
    ty: Option<&(String, Range<usize>)>,
    lenient: bool,
) -> Result<Field, ParseError> {
    let is_use = lenient && !tag.defines();
    let has = |keys: [&str; 2]| tag.attrs.iter().any(|a| keys.contains(&a.key.as_str()));
    let untyped = if is_use && has(["format", "add"]) {
        "date"
    } else if is_use && has(["oneline", "bullets"]) {
        "multiline"
    } else {
        "text"
    };
    let ty_name = ty.map_or(untyped, |(t, _)| t.as_str());
    let (kind, attrs) = match ty_name {
        "text" | "multiline" => {
            let mut allowed = vec!["label", "default", "insert", "trim", "max", "case"];
            if ty_name == "multiline" {
                allowed.extend(["oneline", "bullets"]);
            }
            let attrs = Attrs::check(tag, &allowed)?;
            let default = attrs.string("default");
            let kind = if ty_name == "text" {
                FieldKind::Text { default }
            } else {
                FieldKind::Multiline { default }
            };
            (kind, attrs)
        }
        "date" => {
            let attrs = Attrs::check(tag, &["label", "format", "insert", "add"])?;
            let format = attrs.format()?.unwrap_or_else(DateFormat::default_date);
            (FieldKind::Date { format }, attrs)
        }
        "toggle" => {
            let attrs = Attrs::check(tag, &["label", "default"])?;
            let default = attrs.flag("default", false)?;
            (FieldKind::Toggle { default }, attrs)
        }
        "select" => {
            let attrs = Attrs::check(tag, &["label", "options", "default", "insert", "case"])?;
            let options = attrs.options()?;
            let default = match attrs.get("default") {
                Some(a) => Some(option_index(&options, a.value.trim(), a)?),
                None => None,
            };
            (FieldKind::Select { options, default }, attrs)
        }
        "multi" => {
            let attrs = Attrs::check(
                tag,
                &["label", "options", "default", "separator", "insert", "case"],
            )?;
            let options = attrs.options()?;
            let mut default = Vec::new();
            if let Some(a) = attrs.get("default") {
                for value in split_options(&a.value) {
                    let index = option_index(&options, &value, a)?;
                    if !default.contains(&index) {
                        default.push(index);
                    }
                }
            }
            let separator = attrs
                .string("separator")
                .unwrap_or_else(|| DEFAULT_SEPARATOR.to_owned());
            let kind = FieldKind::Multi {
                options,
                default,
                separator,
            };
            (kind, attrs)
        }
        other => {
            let span = ty.map_or(tag.span.clone(), |(_, s)| s.clone());
            return Err(ParseError::new(Kind::UnknownType(other.to_owned()), span));
        }
    };
    Ok(Field {
        name: name.to_owned(),
        label: attrs.string("label"),
        insert: attrs.flag("insert", true)?,
        kind,
    })
}

/// `yes` or `no`, also as `true`/`false` or `on`/`off`, ignoring case.
fn yes_no(value: &str) -> Option<bool> {
    match value.trim().to_lowercase().as_str() {
        "yes" | "true" | "on" => Some(true),
        "no" | "false" | "off" => Some(false),
        _ => None,
    }
}

fn option_index(options: &[String], value: &str, attr: &RawAttr) -> Result<usize, ParseError> {
    options.iter().position(|o| o == value).ok_or_else(|| {
        ParseError::new(
            Kind::DefaultNotInOptions(value.to_owned()),
            attr.value_span.clone(),
        )
    })
}

/// Splits on `|` (escape a literal pipe as `\|`) and trims each item.
fn split_options(src: &str) -> Vec<String> {
    let mut items = vec![String::new()];
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                chars.next();
                push_char(&mut items, '|');
            }
            '|' => items.push(String::new()),
            c => push_char(&mut items, c),
        }
    }
    items.into_iter().map(|s| s.trim().to_owned()).collect()
}

fn push_char(items: &mut [String], c: char) {
    if let Some(last) = items.last_mut() {
        last.push(c);
    }
}

fn is_name(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

// ---------------------------------------------------------------------------------------------
// Attribute validation

struct Attrs<'t> {
    tag: &'t RawTag,
}

impl<'t> Attrs<'t> {
    /// Rejects unknown and repeated attributes.
    fn check(tag: &'t RawTag, allowed: &[&str]) -> Result<Self, ParseError> {
        for (i, attr) in tag.attrs.iter().enumerate() {
            if !allowed.contains(&attr.key.as_str()) {
                return Err(ParseError::new(
                    Kind::UnknownAttribute(attr.key.clone()),
                    attr.key_span.clone(),
                ));
            }
            if tag.attrs[..i].iter().any(|a| a.key == attr.key) {
                return Err(ParseError::new(
                    Kind::DuplicateAttribute(attr.key.clone()),
                    attr.key_span.clone(),
                ));
            }
        }
        Ok(Self { tag })
    }

    fn get(&self, key: &str) -> Option<&'t RawAttr> {
        self.tag.attrs.iter().find(|a| a.key == key)
    }

    fn string(&self, key: &str) -> Option<String> {
        self.get(key).map(|a| a.value.clone())
    }

    fn flag(&self, key: &str, absent: bool) -> Result<bool, ParseError> {
        match self.get(key) {
            None => Ok(absent),
            Some(a) => yes_no(&a.value)
                .ok_or_else(|| ParseError::new(Kind::Expected("yes or no"), a.value_span.clone())),
        }
    }

    fn format(&self) -> Result<Option<DateFormat>, ParseError> {
        let Some(attr) = self.get("format") else {
            return Ok(None);
        };
        DateFormat::parse(&attr.value)
            .map(Some)
            .map_err(|spec| ParseError::new(Kind::InvalidDateFormat(spec), attr.value_span.clone()))
    }

    fn shift(&self) -> Result<Option<Shift>, ParseError> {
        let Some(attr) = self.get("add") else {
            return Ok(None);
        };
        let expected = "a number of days, workdays, weeks, months or years, like \"7 days\"";
        Shift::parse(&attr.value)
            .map(Some)
            .ok_or_else(|| ParseError::new(Kind::Expected(expected), attr.value_span.clone()))
    }

    fn case(&self) -> Result<Option<TextCase>, ParseError> {
        let Some(attr) = self.get("case") else {
            return Ok(None);
        };
        let expected = "upper, lower, title or sentence";
        TextCase::from_key(&attr.value)
            .map(Some)
            .ok_or_else(|| ParseError::new(Kind::Expected(expected), attr.value_span.clone()))
    }

    fn max(&self) -> Result<Option<u32>, ParseError> {
        let Some(attr) = self.get("max") else {
            return Ok(None);
        };
        let max = attr.value.trim().parse().ok();
        max.filter(|n| (1..=Style::MAX_LENGTH).contains(n))
            .map(Some)
            .ok_or_else(|| {
                ParseError::new(
                    Kind::Expected("a number from 1 to 9999"),
                    attr.value_span.clone(),
                )
            })
    }

    /// How the answer is written at this tag, from the `allowed` attributes.
    fn style(&self, allowed: &[&str]) -> Result<Style, ParseError> {
        let mut style = Style::default();
        if allowed.contains(&"format") {
            style.format = self.format()?;
        }
        if allowed.contains(&"trim") {
            style.trim = self.flag("trim", false)?;
        }
        if allowed.contains(&"oneline") {
            style.one_line = self.flag("oneline", false)?;
        }
        if allowed.contains(&"max") {
            style.max = self.max()?;
        }
        if allowed.contains(&"case") {
            style.case = self.case()?;
        }
        if allowed.contains(&"bullets") {
            style.bullets = self.flag("bullets", false)?;
        }
        if allowed.contains(&"add") {
            style.add = self.shift()?;
        }
        Ok(style)
    }

    fn options(&self) -> Result<Vec<String>, ParseError> {
        let Some(attr) = self.get("options") else {
            return Err(ParseError::new(
                Kind::MissingAttribute("options"),
                self.tag.span.clone(),
            ));
        };
        let options = split_options(&attr.value);
        let invalid = |why| ParseError::new(Kind::InvalidOptions(why), attr.value_span.clone());
        if options.iter().any(String::is_empty) {
            return Err(invalid("an option is empty"));
        }
        if options
            .iter()
            .enumerate()
            .any(|(i, o)| options[..i].contains(o))
        {
            return Err(invalid("an option is repeated"));
        }
        Ok(options)
    }
}

// ---------------------------------------------------------------------------------------------
// Tag syntax

struct RawTag {
    span: Range<usize>,
    head: Head,
    attrs: Vec<RawAttr>,
}

impl RawTag {
    /// Says more about a field than how it's written at this spot.
    fn defines(&self) -> bool {
        matches!(&self.head, Head::Field { ty: Some(_), .. })
            || self
                .attrs
                .iter()
                .any(|a| !Style::ATTRIBUTES.contains(&a.key.as_str()))
    }
}

enum Head {
    Field {
        name: String,
        ty: Option<(String, Range<usize>)>,
    },
    Builtin {
        name: String,
        span: Range<usize>,
    },
    /// `{{= formula}}`
    Formula(Formula),
    /// `{{#if formula}}`
    If(Formula),
    /// `{{#elif formula}}`
    Elif(Formula),
    /// `{{#else}}`
    Else,
    /// `{{/if}}`
    End,
}

/// A formula in a tag. `offset` is where its source starts, for spans.
struct Formula {
    expr: Expr,
    offset: usize,
}

struct RawAttr {
    key: String,
    key_span: Range<usize>,
    value: String,
    /// Includes the quotes, if any.
    value_span: Range<usize>,
}

/// Scans the tag whose `{{` is at `open`, up to and including its `}}`.
fn scan_tag(src: &str, open: usize) -> Result<RawTag, ParseError> {
    let mut c = Cursor {
        src,
        pos: open + 2,
        open,
    };
    c.skip_ws();
    if c.at_close() {
        return Err(ParseError::new(Kind::EmptyTag, open..c.pos + 2));
    }

    // Formula and block tags have no attributes: everything up to `}}` is theirs.
    let head = if c.eat('=') {
        Some(Head::Formula(c.formula()?))
    } else if c.eat('#') {
        let (word, span) = c.word("#if, #elif or #else")?;
        Some(match word.as_str() {
            "if" => Head::If(c.formula()?),
            "elif" => Head::Elif(c.formula()?),
            "else" => {
                c.close()?;
                Head::Else
            }
            _ => {
                return Err(ParseError::new(
                    Kind::UnknownBlock(format!("#{word}")),
                    span,
                ));
            }
        })
    } else if c.eat('/') {
        let (word, span) = c.word("/if")?;
        if word != "if" {
            return Err(ParseError::new(
                Kind::UnknownBlock(format!("/{word}")),
                span,
            ));
        }
        c.close()?;
        Some(Head::End)
    } else {
        None
    };
    if let Some(head) = head {
        return Ok(RawTag {
            span: open..c.pos,
            head,
            attrs: Vec::new(),
        });
    }

    let head = if c.eat('@') {
        let (name, span) = c.name("a built-in name")?;
        Head::Builtin { name, span }
    } else {
        let (name, _) = c.name("a field name")?;
        let ty = if c.eat(':') {
            Some(c.word("a field type")?)
        } else {
            None
        };
        Head::Field { name, ty }
    };

    let mut attrs = Vec::new();
    loop {
        let had_ws = c.skip_ws();
        if c.at_close() {
            c.pos += 2;
            break;
        }
        c.check_line_end()?;
        if !had_ws {
            return Err(c.expected("a space or '}}'"));
        }
        let (key, key_span) = c.word("an attribute")?;
        if !c.eat('=') {
            c.check_line_end()?;
            return Err(c.expected("'=' after the attribute name"));
        }
        let (value, value_span) = c.value()?;
        attrs.push(RawAttr {
            key,
            key_span,
            value,
            value_span,
        });
    }

    Ok(RawTag {
        span: open..c.pos,
        head,
        attrs,
    })
}

/// If the tag at `open..end` is alone on its line (only spaces or tabs around it), where the
/// line ends, after its line break.
pub(crate) fn standalone(src: &str, open: usize, end: usize) -> Option<usize> {
    let line_start = src[..open].rfind('\n').map_or(0, |i| i + 1);
    if !src[line_start..open].chars().all(|c| c == ' ' || c == '\t') {
        return None;
    }
    let rest = &src[end..];
    let line_len = rest.find('\n').map_or(rest.len(), |i| i + 1);
    rest[..line_len]
        .chars()
        .all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
        .then_some(end + line_len)
}

struct Cursor<'a> {
    src: &'a str,
    pos: usize,
    /// Where the tag's `{{` is, for "unclosed tag" errors.
    open: usize,
}

impl Cursor<'_> {
    /// A formula up to the tag's `}}`, which is consumed. A `}}` inside quotes doesn't end it.
    fn formula(&mut self) -> Result<Formula, ParseError> {
        let start = self.pos;
        let bytes = self.src.as_bytes();
        let mut i = start;
        let mut quote = None;
        loop {
            match bytes.get(i) {
                None | Some(b'\n' | b'\r') => {
                    return Err(match quote {
                        Some(_) => ParseError::new(Kind::UnterminatedString, start..i),
                        None => ParseError::new(Kind::UnclosedTag, self.open..self.open + 2),
                    });
                }
                Some(b'\\')
                    if quote.is_some() && !matches!(bytes.get(i + 1), Some(b'\n' | b'\r')) =>
                {
                    i += 2;
                }
                Some(&q @ (b'"' | b'\'')) => {
                    if quote == Some(q) {
                        quote = None;
                    } else if quote.is_none() {
                        quote = Some(q);
                    }
                    i += 1;
                }
                Some(b'}') if quote.is_none() && bytes.get(i + 1) == Some(&b'}') => break,
                Some(_) => i += 1,
            }
        }
        let expr = Expr::parse(&self.src[start..i]).map_err(|e| {
            ParseError::new(
                Kind::Formula(e.message),
                start + e.span.start..start + e.span.end,
            )
        })?;
        self.pos = i + 2;
        Ok(Formula {
            expr,
            offset: start,
        })
    }

    /// Optional spaces, then `}}`.
    fn close(&mut self) -> Result<(), ParseError> {
        self.skip_ws();
        if !self.at_close() {
            self.check_line_end()?;
            return Err(self.expected("'}}'"));
        }
        self.pos += 2;
        Ok(())
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.pos += c.len_utf8();
        }
        found
    }

    fn skip_ws(&mut self) -> bool {
        let start = self.pos;
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.pos += 1;
        }
        self.pos > start
    }

    fn at_close(&self) -> bool {
        self.src[self.pos..].starts_with("}}")
    }

    /// Tags can't span lines, so running into a line end means the tag was never closed.
    fn check_line_end(&self) -> Result<(), ParseError> {
        match self.peek() {
            None | Some('\n' | '\r') => {
                Err(ParseError::new(Kind::UnclosedTag, self.open..self.open + 2))
            }
            Some(_) => Ok(()),
        }
    }

    fn expected(&self, what: &'static str) -> ParseError {
        let len = self.peek().map_or(0, char::len_utf8);
        ParseError::new(Kind::Expected(what), self.pos..self.pos + len)
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> (String, Range<usize>) {
        let start = self.pos;
        while let Some(c) = self.peek().filter(|&c| keep(c)) {
            self.pos += c.len_utf8();
        }
        (self.src[start..self.pos].to_owned(), start..self.pos)
    }

    /// Reads up to the next structural character.
    fn word(&mut self, what: &'static str) -> Result<(String, Range<usize>), ParseError> {
        let word =
            self.take_while(|c| !matches!(c, ' ' | '\t' | '\n' | '\r' | ':' | '}' | '=' | '"'));
        if word.0.is_empty() {
            self.check_line_end()?;
            return Err(self.expected(what));
        }
        Ok(word)
    }

    fn name(&mut self, what: &'static str) -> Result<(String, Range<usize>), ParseError> {
        let (name, span) = self.word(what)?;
        if !is_name(&name) {
            return Err(ParseError::new(Kind::InvalidName(name), span));
        }
        Ok((name, span))
    }

    /// A quoted string (escapes: `\"`, `\\`, `\n`) or a bare value up to whitespace or `}`.
    fn value(&mut self) -> Result<(String, Range<usize>), ParseError> {
        let start = self.pos;
        if !self.eat('"') {
            let value = self.take_while(|c| !matches!(c, ' ' | '\t' | '\n' | '\r' | '"' | '}'));
            if value.0.is_empty() {
                self.check_line_end()?;
                return Err(self.expected("a value"));
            }
            return Ok(value);
        }
        let mut value = String::new();
        loop {
            let Some(c) = self.peek().filter(|c| !matches!(c, '\n' | '\r')) else {
                return Err(ParseError::new(Kind::UnterminatedString, start..self.pos));
            };
            self.pos += c.len_utf8();
            match c {
                '"' => return Ok((value, start..self.pos)),
                '\\' => match self.peek() {
                    Some(e @ ('"' | '\\')) => {
                        self.pos += 1;
                        value.push(e);
                    }
                    Some('n') => {
                        self.pos += 1;
                        value.push('\n');
                    }
                    // Other backslashes are kept, e.g. `\|` for split_options.
                    _ => value.push('\\'),
                },
                c => value.push(c),
            }
        }
    }
}
