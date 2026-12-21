//! Tags shown as chips: a field, built-in, formula or condition drawn as an icon and a
//! plain-language name instead of its `{{…}}` source.

use std::ops::Range;

use gpui::prelude::FluentBuilder;
use gpui::{App, FontWeight, IntoElement, ParentElement, Pixels, SharedString, Styled, div, px};
use gpui_component::{ActiveTheme, Icon, Sizable, h_flex};
use snippets_core::expr::Condition;
use snippets_core::{FieldKind, Tag, TagKind, tags};

use super::icons::AppIcon;

/// The kinds of tag the editor offers, in the order it offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipKind {
    Text,
    Multiline,
    Date,
    Select,
    Multi,
    Toggle,
    Today,
    Time,
    Clipboard,
    Cursor,
    Formula,
    If,
    ElseIf,
    Else,
    EndIf,
}

/// How a chip is tinted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Asked in the form.
    Field,
    /// Filled in when inserting.
    Automatic,
    /// Conditions and formulas.
    Logic,
}

impl ChipKind {
    /// Kinds the form asks the user to fill in.
    pub const ASKED: [Self; 6] = [
        Self::Text,
        Self::Multiline,
        Self::Date,
        Self::Select,
        Self::Multi,
        Self::Toggle,
    ];
    /// Kinds filled in automatically when inserting.
    pub const AUTOMATIC: [Self; 4] = [Self::Today, Self::Time, Self::Clipboard, Self::Cursor];
    /// Logic that can be added on its own; `ElseIf`, `Else` and `EndIf` belong to an `If`.
    pub const LOGIC: [Self; 2] = [Self::If, Self::Formula];

    pub fn of(tag: &TagKind) -> Self {
        match tag {
            TagKind::Field { field, .. } => match field.kind {
                FieldKind::Text { .. } => Self::Text,
                FieldKind::Multiline { .. } => Self::Multiline,
                FieldKind::Date { .. } => Self::Date,
                FieldKind::Select { .. } => Self::Select,
                FieldKind::Multi { .. } => Self::Multi,
                FieldKind::Toggle { .. } => Self::Toggle,
            },
            TagKind::Date(_) => Self::Today,
            TagKind::Time(_) => Self::Time,
            TagKind::Clipboard => Self::Clipboard,
            TagKind::Cursor => Self::Cursor,
            TagKind::Formula(_) => Self::Formula,
            TagKind::If(_) => Self::If,
            TagKind::ElseIf(_) => Self::ElseIf,
            TagKind::Else => Self::Else,
            TagKind::EndIf => Self::EndIf,
        }
    }

    pub fn family(self) -> Family {
        if Self::ASKED.contains(&self) {
            Family::Field
        } else if Self::AUTOMATIC.contains(&self) {
            Family::Automatic
        } else {
            Family::Logic
        }
    }

    pub fn is_field(self) -> bool {
        self.family() == Family::Field
    }

    /// Part of an if-block.
    pub fn is_block(self) -> bool {
        matches!(self, Self::If | Self::ElseIf | Self::Else | Self::EndIf)
    }

    pub fn icon(self) -> AppIcon {
        match self {
            Self::Text => AppIcon::Type,
            Self::Multiline => AppIcon::Text,
            Self::Date => AppIcon::Calendar,
            Self::Select => AppIcon::ChevronDown,
            Self::Multi => AppIcon::ListChecks,
            Self::Toggle => AppIcon::SquareCheck,
            Self::Today => AppIcon::Calendar,
            Self::Time => AppIcon::Clock,
            Self::Clipboard => AppIcon::Clipboard,
            Self::Cursor => AppIcon::TextCursorInput,
            Self::Formula => AppIcon::Sigma,
            Self::If => AppIcon::GitBranch,
            Self::ElseIf | Self::Else => AppIcon::CornerDownRight,
            Self::EndIf => AppIcon::CornerDownLeft,
        }
    }

    /// The kind's name, for the editor.
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Multiline => "Long text",
            Self::Date => "Date",
            Self::Select => "Dropdown",
            Self::Multi => "Multiple choice",
            Self::Toggle => "Checkbox",
            Self::Today => "Today's date",
            Self::Time => "Current time",
            Self::Clipboard => "Clipboard",
            Self::Cursor => "Cursor position",
            Self::Formula => "Formula",
            Self::If => "Condition",
            Self::ElseIf => "Otherwise if",
            Self::Else => "Otherwise",
            Self::EndIf => "End of condition",
        }
    }

    /// Stable key, stored in an inline token's ID.
    fn key(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Multiline => "multiline",
            Self::Date => "date",
            Self::Select => "select",
            Self::Multi => "multi",
            Self::Toggle => "toggle",
            Self::Today => "today",
            Self::Time => "time",
            Self::Clipboard => "clipboard",
            Self::Cursor => "cursor",
            Self::Formula => "formula",
            Self::If => "if",
            Self::ElseIf => "elif",
            Self::Else => "else",
            Self::EndIf => "endif",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ASKED
            .into_iter()
            .chain(Self::AUTOMATIC)
            .chain([
                Self::Formula,
                Self::If,
                Self::ElseIf,
                Self::Else,
                Self::EndIf,
            ])
            .find(|k| k.key() == key)
    }
}

/// The label of the field called `name`, from the snippet's tags.
fn field_label(name: &str, all: &[Tag]) -> String {
    all.iter()
        .find_map(|t| match &t.kind {
            TagKind::Field { field, .. } if field.name == name => Some(field.label().to_owned()),
            _ => None,
        })
        .unwrap_or_else(|| name.to_owned())
}

/// A condition in words, e.g. `Tone is Formal and Urgent is on`. A formula the builder
/// can't show is given as written.
pub fn describe_condition(source: &str, all: &[Tag]) -> String {
    let Some(condition) = Condition::from_source(source) else {
        return source.to_owned();
    };
    let join = if condition.any { " or " } else { " and " };
    condition
        .rules
        .iter()
        .map(|rule| {
            let field = field_label(&rule.field, all);
            if rule.op.takes_value() {
                format!("{field} {} {}", rule.op.label(), rule.value)
            } else {
                format!("{field} {}", rule.op.label())
            }
        })
        .collect::<Vec<_>>()
        .join(join)
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let cut: String = s.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end())
}

/// What a chip says: the field's label, the built-in's name, the condition in words.
/// `all` is every tag of the snippet, for field labels.
pub fn label(tag: &TagKind, all: &[Tag]) -> String {
    match tag {
        TagKind::Field { field, .. } => field.label().to_owned(),
        TagKind::Cursor => "Cursor".to_owned(),
        TagKind::Formula(source) => format!("= {}", shorten(source, 32)),
        TagKind::If(source) => format!("If {}", shorten(&describe_condition(source, all), 40)),
        TagKind::ElseIf(source) => {
            format!(
                "Otherwise if {}",
                shorten(&describe_condition(source, all), 32)
            )
        }
        TagKind::Else => "Otherwise".to_owned(),
        TagKind::EndIf => "End".to_owned(),
        other => ChipKind::of(other).name().to_owned(),
    }
}

/// Whether a tag inserts nothing where it stands: a checkbox, a block marker, or a field
/// defined with "insert the answer" off.
pub fn is_silent(tag: &TagKind) -> bool {
    match tag {
        TagKind::Field {
            field, first_use, ..
        } => matches!(field.kind, FieldKind::Toggle { .. }) || (*first_use && !field.insert),
        other => ChipKind::of(other).is_block(),
    }
}

/// An inline token ID for a tag: its kind and position, e.g. `date:2`. A `~` after the kind
/// marks a field that's asked but not inserted there.
pub fn token_id(tag: &TagKind, index: usize) -> String {
    let kind = ChipKind::of(tag);
    let hidden = kind.is_field() && kind != ChipKind::Toggle && is_silent(tag);
    format!("{}{}:{index}", kind.key(), if hidden { "~" } else { "" })
}

/// The kind encoded in a [`token_id`], and whether it's marked as not inserted.
pub fn kind_of_token(id: &str) -> Option<(ChipKind, bool)> {
    let key = id.split(':').next()?;
    let hidden = key.ends_with('~');
    Some((ChipKind::from_key(key.trim_end_matches('~'))?, hidden))
}

/// A chip: the kind's icon and `label`. `height` matches the surrounding line. `hidden`
/// draws a field that isn't inserted where it stands as an outline.
pub fn chip(
    kind: ChipKind,
    label: SharedString,
    selected: bool,
    hidden: bool,
    height: Pixels,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    // Fields (asked for) are blue, logic magenta, automatic values neutral. Selected (e.g. by
    // Shift+arrows) shows as a stronger tint.
    let tint = match kind.family() {
        Family::Field => Some(theme.blue),
        Family::Logic if kind == ChipKind::Formula => Some(theme.cyan),
        Family::Logic => Some(theme.magenta),
        Family::Automatic => None,
    };
    let (bg, fg) = match (tint, selected) {
        (Some(c), false) => (c.opacity(0.12), c),
        (Some(c), true) => (c.opacity(0.3), c),
        (None, false) => (theme.muted.opacity(0.8), theme.foreground.opacity(0.75)),
        (None, true) => (
            theme.foreground.opacity(0.18),
            theme.foreground.opacity(0.9),
        ),
    };
    // Styled like an inline word (a mention), not a button: the text's own size, a tight
    // tint and no border, so the spaces around it read as they do between words.
    h_flex()
        .h(height - px(4.))
        .px(px(3.))
        .gap(px(3.))
        .rounded(px(4.))
        .map(|d| {
            if hidden {
                d.border_1().border_dashed().border_color(fg.opacity(0.6))
            } else {
                d.bg(bg)
            }
        })
        .text_color(fg)
        .font_weight(FontWeight::MEDIUM)
        .child(Icon::new(kind.icon()).xsmall())
        .child(div().whitespace_nowrap().child(label))
}

/// A line of `body` for a one-line summary, with each tag replaced by its chip label.
/// Tags that insert nothing are left out. Returns the text and the ranges of the labels,
/// for highlighting.
pub fn summary_line(body: &str) -> (String, Vec<Range<usize>>) {
    let all = tags(body);
    let line_start = body
        .lines()
        .find(|l| !l.trim().is_empty())
        .map_or(0, |l| l.as_ptr() as usize - body.as_ptr() as usize);
    let line = body[line_start..].lines().next().unwrap_or("");
    let line_end = line_start + line.len();
    let mut text = String::new();
    let mut labels = Vec::new();
    let mut pos = line_start;
    for tag in all
        .iter()
        .filter(|t| t.range.start >= line_start && t.range.end <= line_end)
    {
        text.push_str(&body[pos..tag.range.start]);
        if tag.kind != TagKind::Cursor && !is_silent(&tag.kind) {
            let start = text.len();
            text.push_str(&label(&tag.kind, &all));
            labels.push(start..text.len());
        }
        pos = tag.range.end;
    }
    text.push_str(&body[pos..line_end]);
    (text, labels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_replaces_tags() {
        let (text, labels) =
            summary_line("\nHi {{name label=\"Name\"}}, see you {{@date}}{{@cursor}} {{bad");
        assert_eq!(text, "Hi Name, see you Today's date {{bad");
        assert_eq!(&text[labels[0].clone()], "Name");
        assert_eq!(&text[labels[1].clone()], "Today's date");
    }

    #[test]
    fn summary_skips_silent_tags() {
        let (text, _) = summary_line("{{u:toggle}}{{#if u}}Urgent: {{= upper(\"x\")}}{{/if}}");
        assert_eq!(text, "Urgent: = upper(\"x\")");
    }

    #[test]
    fn conditions_in_words() {
        let all = tags("{{tone:select label=\"Tone\" options=\"A|B\"}}{{u:toggle}}");
        assert_eq!(
            describe_condition("tone = \"A\" and u", &all),
            "Tone is A and u is on"
        );
        assert_eq!(describe_condition("len(x) > 2", &all), "len(x) > 2");
    }

    #[test]
    fn token_ids_round_trip() {
        let all = tags(
            "{{a}}{{b insert=no}}{{b}}{{t:toggle}}{{#if t}}{{#elif t}}{{#else}}{{/if}}{{= 1}}",
        );
        let ids: Vec<_> = all
            .iter()
            .enumerate()
            .map(|(i, t)| kind_of_token(&token_id(&t.kind, i)).unwrap())
            .collect();
        assert_eq!(
            ids,
            [
                (ChipKind::Text, false),
                (ChipKind::Text, true),
                (ChipKind::Text, false),
                (ChipKind::Toggle, false),
                (ChipKind::If, false),
                (ChipKind::ElseIf, false),
                (ChipKind::Else, false),
                (ChipKind::EndIf, false),
                (ChipKind::Formula, false),
            ]
        );
        assert_eq!(kind_of_token("nope:1"), None);
    }
}
