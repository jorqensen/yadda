use std::collections::HashMap;
use std::ops::Range;

use crate::date::DateFormat;
use crate::error::{ParseError, ParseErrorKind as Kind};
use crate::template::{Field, FieldKind, Segment, Tag, TagKind, Template};

const DEFAULT_SEPARATOR: &str = ", ";

/// Parses a snippet body. See the crate docs for the grammar.
pub fn parse(src: &str) -> Result<Template, ParseError> {
    let mut parser = Parser::new(src, None);
    parser.run()?;
    parser.flush_text();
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

    fn flush_text(&mut self) {
        if !self.text.is_empty() {
            self.segments
                .push(Segment::Text(std::mem::take(&mut self.text)));
        }
    }

    fn push(&mut self, segment: Segment) {
        self.flush_text();
        self.segments.push(segment);
    }

    fn add_tag(&mut self, tag: RawTag) -> Result<(), ParseError> {
        match &tag.head {
            Head::Builtin { name, span } => {
                let kind = match name.as_str() {
                    "date" => {
                        let attrs = Attrs::check(&tag, &["format"])?;
                        TagKind::Date(attrs.format()?.unwrap_or_else(DateFormat::default_date))
                    }
                    "time" => {
                        let attrs = Attrs::check(&tag, &["format"])?;
                        TagKind::Time(attrs.format()?.unwrap_or_else(DateFormat::default_time))
                    }
                    "clipboard" => {
                        Attrs::check(&tag, &[])?;
                        TagKind::Clipboard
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
                    TagKind::Date(f) | TagKind::Time(f) => Segment::Date(f.clone()),
                    TagKind::Clipboard => Segment::Clipboard,
                    _ => Segment::Cursor,
                };
                self.record(&tag, kind);
                self.push(segment);
            }
            Head::Field { name, ty } => {
                let first_use = !self.by_name.contains_key(name);
                let segment = match self.by_name.get(name) {
                    Some(&index) => self.repeat_field(&tag, name, ty.is_some(), index)?,
                    None => {
                        let field = new_field(&tag, name, ty.as_ref())?;
                        let index = self.fields.len();
                        self.fields.push(field);
                        self.by_name.insert(name.clone(), index);
                        Segment::Field {
                            index,
                            format: None,
                        }
                    }
                };
                if self.tags.is_some()
                    && let Segment::Field { index, format } = &segment
                    && let Some(field) = self.fields.get(*index)
                {
                    let kind = TagKind::Field {
                        field: field.clone(),
                        first_use,
                        format: format.clone(),
                    };
                    self.record(&tag, kind);
                }
                self.push(segment);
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

    /// A later use of a field may only add `format` (for date fields).
    fn repeat_field(
        &self,
        tag: &RawTag,
        name: &str,
        has_type: bool,
        index: usize,
    ) -> Result<Segment, ParseError> {
        let is_date = matches!(
            self.fields.get(index).map(|f| &f.kind),
            Some(FieldKind::Date { .. })
        );
        let conflict = has_type || tag.attrs.iter().any(|a| !(is_date && a.key == "format"));
        if conflict {
            return Err(ParseError::new(
                Kind::ConflictingDefinition(name.to_owned()),
                tag.span.clone(),
            ));
        }
        let attrs = Attrs::check(tag, &["format"])?;
        Ok(Segment::Field {
            index,
            format: attrs.format()?,
        })
    }
}

fn new_field(
    tag: &RawTag,
    name: &str,
    ty: Option<&(String, Range<usize>)>,
) -> Result<Field, ParseError> {
    let ty_name = ty.map_or("text", |(t, _)| t.as_str());
    let (kind, attrs) = match ty_name {
        "text" | "multiline" => {
            let attrs = Attrs::check(tag, &["label", "default"])?;
            let default = attrs.string("default");
            let kind = if ty_name == "text" {
                FieldKind::Text { default }
            } else {
                FieldKind::Multiline { default }
            };
            (kind, attrs)
        }
        "date" => {
            let attrs = Attrs::check(tag, &["label", "format"])?;
            let format = attrs.format()?.unwrap_or_else(DateFormat::default_date);
            (FieldKind::Date { format }, attrs)
        }
        "select" => {
            let attrs = Attrs::check(tag, &["label", "options", "default"])?;
            let options = attrs.options()?;
            let default = match attrs.get("default") {
                Some(a) => Some(option_index(&options, a.value.trim(), a)?),
                None => None,
            };
            (FieldKind::Select { options, default }, attrs)
        }
        "multi" => {
            let attrs = Attrs::check(tag, &["label", "options", "default", "separator"])?;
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
        kind,
    })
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

    fn format(&self) -> Result<Option<DateFormat>, ParseError> {
        let Some(attr) = self.get("format") else {
            return Ok(None);
        };
        DateFormat::parse(&attr.value)
            .map(Some)
            .map_err(|spec| ParseError::new(Kind::InvalidDateFormat(spec), attr.value_span.clone()))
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

enum Head {
    Field {
        name: String,
        ty: Option<(String, Range<usize>)>,
    },
    Builtin {
        name: String,
        span: Range<usize>,
    },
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

struct Cursor<'a> {
    src: &'a str,
    pos: usize,
    /// Where the tag's `{{` is, for "unclosed tag" errors.
    open: usize,
}

impl Cursor<'_> {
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
