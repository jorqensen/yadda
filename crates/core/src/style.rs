//! How an answer or the clipboard is written at one spot in the text: its case, how long it can
//! be, or a date moved by some days. It belongs to the tag, not the field, so other places that
//! use the field keep their own.

use crate::date::{Date, DateFormat};
use crate::template::FieldKind;

/// The most a date can be moved by, in any unit.
const MAX_AMOUNT: u32 = 9999;

/// What a tag changes about the answer, or the clipboard, where it stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    /// Overrides a date field's format.
    pub format: Option<DateFormat>,
    /// Without spaces and line breaks at the start and end.
    pub trim: bool,
    /// Line breaks and the spaces around them become one space.
    pub one_line: bool,
    /// At most this many characters.
    pub max: Option<u32>,
    pub case: Option<TextCase>,
    /// Every line that isn't empty starts with a bullet.
    pub bullets: bool,
    /// Moves a date.
    pub add: Option<Shift>,
}

impl Style {
    /// The attributes that are about one spot, unlike those that define the field.
    pub(crate) const ATTRIBUTES: [&'static str; 7] =
        ["format", "trim", "oneline", "max", "case", "bullets", "add"];
    /// Those for text that can have several lines, like the clipboard.
    pub(crate) const LINES: &'static [&'static str] =
        &["trim", "oneline", "max", "case", "bullets"];
    /// The most characters `max` can allow.
    pub const MAX_LENGTH: u32 = 9999;

    /// Those a later use of a field of this kind can have.
    pub(crate) fn attributes(kind: &FieldKind) -> &'static [&'static str] {
        match kind {
            FieldKind::Date { .. } => &["format", "add"],
            FieldKind::Toggle { .. } => &[],
            FieldKind::Text { .. } => &["trim", "max", "case"],
            FieldKind::Multiline { .. } => Self::LINES,
            FieldKind::Select { .. } | FieldKind::Multi { .. } => &["case"],
        }
    }

    /// `text` as it's written here. The order is always the same, so nobody has to think
    /// about it.
    pub(crate) fn apply(&self, text: &str) -> String {
        let text = if self.trim { text.trim() } else { text };
        let mut out = if self.one_line {
            let lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
            lines.collect::<Vec<_>>().join(" ")
        } else {
            text.to_owned()
        };
        if let Some((end, _)) = self.max.and_then(|n| out.char_indices().nth(n as usize)) {
            out.truncate(end);
        }
        if let Some(case) = self.case {
            out = case.apply(&out);
        }
        if self.bullets {
            let bullet = |line: &str| match line.trim() {
                text if text.is_empty() || text.starts_with("- ") => line.to_owned(),
                _ => format!("- {line}"),
            };
            out = out.split('\n').map(bullet).collect::<Vec<_>>().join("\n");
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextCase {
    Upper,
    Lower,
    /// Each Word Starts With A Capital.
    Title,
    /// Only the first letter is made a capital; the rest stays as typed.
    Sentence,
}

impl TextCase {
    pub const ALL: [Self; 4] = [Self::Upper, Self::Lower, Self::Title, Self::Sentence];

    /// Its name in a tag, e.g. `case=upper`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Upper => "upper",
            Self::Lower => "lower",
            Self::Title => "title",
            Self::Sentence => "sentence",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let key = key.trim().to_lowercase();
        Self::ALL.into_iter().find(|c| c.key() == key)
    }

    pub fn apply(self, text: &str) -> String {
        match self {
            Self::Upper => text.to_uppercase(),
            Self::Lower => text.to_lowercase(),
            Self::Title => title(text),
            Self::Sentence => {
                let mut out = String::with_capacity(text.len());
                let mut done = false;
                for c in text.chars() {
                    if !done && c.is_alphanumeric() {
                        out.extend(c.to_uppercase());
                        done = true;
                    } else {
                        out.push(c);
                    }
                }
                out
            }
        }
    }
}

/// Capitalises each word and lowers the rest.
pub(crate) fn title(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
        start = !c.is_alphanumeric() && c != '\'';
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftUnit {
    Days,
    /// Monday to Friday; holidays aren't known.
    Workdays,
    Weeks,
    Months,
    Years,
}

impl ShiftUnit {
    pub const ALL: [Self; 5] = [
        Self::Days,
        Self::Workdays,
        Self::Weeks,
        Self::Months,
        Self::Years,
    ];

    /// Its name in a tag, e.g. `add="7 days"`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Days => "days",
            Self::Workdays => "workdays",
            Self::Weeks => "weeks",
            Self::Months => "months",
            Self::Years => "years",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        let key = key.to_lowercase();
        Self::ALL
            .into_iter()
            .find(|u| u.key() == key || u.key().strip_suffix('s') == Some(&key))
    }
}

/// How far a date is moved: `7 days` later, or earlier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shift {
    amount: u32,
    pub unit: ShiftUnit,
    /// Earlier instead of later.
    pub before: bool,
}

impl Shift {
    /// `None` if the amount is 0 or too large.
    pub fn new(amount: u32, unit: ShiftUnit, before: bool) -> Option<Self> {
        (1..=MAX_AMOUNT).contains(&amount).then_some(Self {
            amount,
            unit,
            before,
        })
    }

    pub fn amount(self) -> u32 {
        self.amount
    }

    /// Reads `7 days`, `-1 month`.
    pub(crate) fn parse(source: &str) -> Option<Self> {
        let source = source.trim();
        let (before, rest) = match source.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, source.strip_prefix('+').unwrap_or(source)),
        };
        let rest = rest.trim_start();
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (amount, unit) = rest.split_at(digits);
        Self::new(
            amount.parse().ok()?,
            ShiftUnit::from_key(unit.trim())?,
            before,
        )
    }

    /// The form [`Self::parse`] reads.
    pub(crate) fn to_source(self) -> String {
        let sign = if self.before { "-" } else { "" };
        format!("{sign}{} {}", self.amount, self.unit.key())
    }

    /// `date` moved. One that would be out of range stays as it is.
    pub fn apply(self, date: Date) -> Date {
        let sign = if self.before { -1 } else { 1 };
        let n = i64::from(self.amount) * sign;
        let moved = match self.unit {
            ShiftUnit::Days => date.add_days(n),
            ShiftUnit::Weeks => date.add_days(n * 7),
            ShiftUnit::Months => date.add_months(n),
            ShiftUnit::Years => date.add_months(n * 12),
            ShiftUnit::Workdays => {
                let mut left = self.amount;
                let mut at = Some(date);
                while let Some(day) = at.filter(|_| left > 0) {
                    at = day.add_days(sign);
                    let is_weekday = at.is_some_and(|d| d.weekday() < 5);
                    left -= u32::from(is_weekday);
                }
                at
            }
        };
        moved.unwrap_or(date)
    }
}
