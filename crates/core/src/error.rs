use std::fmt;
use std::ops::Range;

/// A template that couldn't be parsed. `span` is a byte range into the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub kind: ParseErrorKind,
    pub span: Range<usize>,
}

impl ParseError {
    pub(crate) fn new(kind: ParseErrorKind, span: Range<usize>) -> Self {
        Self { kind, span }
    }

    /// 1-based line and column (in chars) of the error's start, for display.
    pub fn line_col(&self, src: &str) -> (usize, usize) {
        let before = src.get(..self.span.start).unwrap_or(src);
        let line = before.matches('\n').count() + 1;
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        let col = before[line_start..].chars().count() + 1;
        (line, col)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// `{{` without a closing `}}` on the same line.
    UnclosedTag,
    /// `{{}}`
    EmptyTag,
    /// A syntax error; names what was expected.
    Expected(&'static str),
    /// A quoted value without its closing `"` on the same line.
    UnterminatedString,
    InvalidName(String),
    UnknownType(String),
    UnknownBuiltin(String),
    UnknownAttribute(String),
    DuplicateAttribute(String),
    MissingAttribute(&'static str),
    /// The offending specifier, e.g. `%Q`.
    InvalidDateFormat(String),
    /// Options are empty or repeated.
    InvalidOptions(&'static str),
    DefaultNotInOptions(String),
    /// A repeated field redefines its type or attributes.
    ConflictingDefinition(String),
    MultipleCursors,
    /// A formula that doesn't parse; the message says why.
    Formula(String),
    /// A formula reads a field the snippet doesn't have.
    UnknownField(String),
    /// `{{#name}}` where name isn't `if`, `elif` or `else`, or `{{/name}}` that isn't `/if`.
    UnknownBlock(String),
    /// `{{#if}}` without its `{{/if}}`.
    UnclosedBlock,
    /// A block tag out of place; says which.
    MisplacedBlock(&'static str),
}

impl fmt::Display for ParseErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnclosedTag => write!(f, "unclosed tag: missing '}}}}' on the same line"),
            Self::EmptyTag => write!(f, "empty tag"),
            Self::Expected(what) => write!(f, "expected {what}"),
            Self::UnterminatedString => write!(f, "missing closing '\"' on the same line"),
            Self::InvalidName(name) => write!(f, "invalid name '{name}'"),
            Self::UnknownType(ty) => write!(f, "unknown field type '{ty}'"),
            Self::UnknownBuiltin(name) => write!(f, "unknown built-in '@{name}'"),
            Self::UnknownAttribute(key) => write!(f, "unknown attribute '{key}'"),
            Self::DuplicateAttribute(key) => write!(f, "attribute '{key}' is given twice"),
            Self::MissingAttribute(key) => write!(f, "missing attribute '{key}'"),
            Self::InvalidDateFormat(spec) => write!(f, "invalid date format specifier '{spec}'"),
            Self::InvalidOptions(why) => write!(f, "invalid options: {why}"),
            Self::DefaultNotInOptions(value) => write!(f, "default '{value}' is not an option"),
            Self::ConflictingDefinition(name) => write!(
                f,
                "field '{name}' is already defined; repeat it as {{{{{name}}}}}"
            ),
            Self::MultipleCursors => write!(f, "only one {{{{@cursor}}}} is allowed"),
            Self::Formula(message) => write!(f, "formula: {message}"),
            Self::UnknownField(name) => write!(f, "unknown field '{name}'"),
            Self::UnknownBlock(name) => {
                write!(f, "unknown block '{name}' (use #if, #elif, #else and /if)")
            }
            Self::UnclosedBlock => write!(f, "this {{{{#if}}}} has no {{{{/if}}}}"),
            Self::MisplacedBlock(what) => write!(f, "{what}"),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.kind, self.span.start)
    }
}

impl std::error::Error for ParseError {}
