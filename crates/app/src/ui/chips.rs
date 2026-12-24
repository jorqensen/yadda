//! Tags shown as chips: a field, built-in, formula or condition drawn as an icon and a
//! plain-language name instead of its `{{…}}` source.

use std::ops::Range;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, Pixels, SharedString, Styled, Window,
    div, px,
};
use gpui_component::input::InlineTokenContext;
use gpui_component::{ActiveTheme, Icon, Sizable, h_flex};
use snippets_core::expr::Rule;
use snippets_core::{
    Field, FieldKind, Inserts, Optional, Shift, ShiftUnit, Style, Tag, TagKind, TextCase, Texts,
    tags_with,
};

use super::body_edit;
use super::icons::AppIcon;

/// Between a chip's name and what it says about its texts, which is shown lighter.
const DETAIL: char = '\u{2002}';

/// The kinds of chip.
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
    /// A formula or a condition that's edited as its source.
    Advanced,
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
    /// What the form can ask for.
    pub const FORM: [Self; 6] = [
        Self::Text,
        Self::Multiline,
        Self::Date,
        Self::Select,
        Self::Multi,
        Self::Toggle,
    ];
    /// What's inserted without asking, as the editor offers it.
    pub const VALUES: [Self; 4] = [Self::Today, Self::Time, Self::Clipboard, Self::Cursor];
    /// The fields the editor offers. A checkbox isn't one: it only decides about optional
    /// text, so it's made and listed with that.
    pub const FIELDS: [Self; 5] = [
        Self::Text,
        Self::Multiline,
        Self::Date,
        Self::Select,
        Self::Multi,
    ];
    /// Kinds filled in automatically when inserting.
    pub const AUTOMATIC: [Self; 4] = [Self::Today, Self::Time, Self::Clipboard, Self::Cursor];

    pub fn of(tag: &TagKind) -> Self {
        match tag {
            TagKind::Field { field, .. } => Self::of_field(&field.kind),
            TagKind::Date { .. } => Self::Today,
            TagKind::Time(_) => Self::Time,
            TagKind::Clipboard => Self::Clipboard,
            TagKind::Cursor => Self::Cursor,
            TagKind::Formula(_) => Self::Advanced,
            TagKind::If(_) => Self::If,
            TagKind::ElseIf(_) => Self::ElseIf,
            TagKind::Else => Self::Else,
            TagKind::EndIf => Self::EndIf,
        }
    }

    pub fn of_field(kind: &FieldKind) -> Self {
        match kind {
            FieldKind::Text { .. } => Self::Text,
            FieldKind::Multiline { .. } => Self::Multiline,
            FieldKind::Date { .. } => Self::Date,
            FieldKind::Select { .. } => Self::Select,
            FieldKind::Multi { .. } => Self::Multi,
            FieldKind::Toggle { .. } => Self::Toggle,
        }
    }

    pub fn family(self) -> Family {
        if Self::FORM.contains(&self) {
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
            Self::Advanced => AppIcon::Braces,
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
            Self::Advanced => "Advanced",
            Self::If => "Optional text",
            Self::ElseIf => "Otherwise if",
            Self::Else => "Otherwise",
            Self::EndIf => "End of optional text",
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
            Self::Advanced => "advanced",
            Self::If => "if",
            Self::ElseIf => "elif",
            Self::Else => "else",
            Self::EndIf => "endif",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::FORM
            .into_iter()
            .chain(Self::AUTOMATIC)
            .chain([
                Self::Advanced,
                Self::If,
                Self::ElseIf,
                Self::Else,
                Self::EndIf,
            ])
            .find(|k| k.key() == key)
    }
}

/// Every field of a snippet: its options, then those its text defines.
pub fn fields(options: &[Field], tags: &[Tag]) -> Vec<Field> {
    let inline = tags.iter().filter_map(|t| match &t.kind {
        TagKind::Field {
            field,
            first_use: true,
            ..
        } => Some(field.clone()),
        _ => None,
    });
    options.iter().cloned().chain(inline).collect()
}

/// The label of the field called `name`.
fn field_label(name: &str, fields: &[Field]) -> String {
    fields
        .iter()
        .find(|f| f.name == name)
        .map_or(name, Field::label)
        .to_owned()
}

/// What decides about optional text, in words, e.g. `Tone is Formal`.
fn describe_rule(rule: &Rule, fields: &[Field]) -> String {
    let (field, op) = (field_label(&rule.field, fields), rule.op.label());
    if rule.op.takes_value() {
        format!("{field} {op} {}", rule.value)
    } else {
        format!("{field} {op}")
    }
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let cut: String = s.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end())
}

/// What a chip says: the field's label, the built-in's name, the condition in words.
pub fn label(tag: &TagKind) -> String {
    match tag {
        TagKind::Field { field, .. } => field.label().to_owned(),
        TagKind::Cursor => "Cursor".to_owned(),
        TagKind::If(source) => format!("If {}", shorten(source, 40)),
        TagKind::ElseIf(source) => format!("Otherwise if {}", shorten(source, 32)),
        TagKind::Else => "Otherwise".to_owned(),
        TagKind::EndIf => "End".to_owned(),
        other => ChipKind::of(other).name().to_owned(),
    }
}

/// [`label`], with how the answer is written there if that's not as it was given.
pub fn chip_label(tag: &TagKind) -> String {
    let style = match tag {
        TagKind::Field { style, .. } if !is_silent(tag) => style.clone(),
        TagKind::Date { add, .. } => Style {
            add: *add,
            ..Default::default()
        },
        _ => Style::default(),
    };
    let detail = style
        .case
        .map(|c| case_name(Some(c)).to_owned())
        .or(style.add.map(describe_shift));
    match detail {
        Some(detail) => format!("{}{DETAIL}{detail}", label(tag)),
        None => label(tag),
    }
}

/// What a case is called.
pub fn case_name(case: Option<TextCase>) -> &'static str {
    match case {
        None => "As typed",
        Some(TextCase::Upper) => "Uppercase",
        Some(TextCase::Lower) => "Lowercase",
        Some(TextCase::Title) => "Capitalize words",
        Some(TextCase::Sentence) => "Capitalize first letter",
    }
}

pub fn unit_name(unit: ShiftUnit) -> &'static str {
    match unit {
        ShiftUnit::Days => "days",
        ShiftUnit::Workdays => "working days",
        ShiftUnit::Weeks => "weeks",
        ShiftUnit::Months => "months",
        ShiftUnit::Years => "years",
    }
}

/// E.g. `+ 7 days`.
fn describe_shift(shift: Shift) -> String {
    let sign = if shift.before { '\u{2212}' } else { '+' };
    let unit = unit_name(shift.unit);
    let unit = match shift.amount() {
        1 => unit.trim_end_matches('s'),
        _ => unit,
    };
    format!("{sign} {} {unit}", shift.amount())
}

/// How many texts a dropdown inserts.
pub fn describe_texts(texts: &Texts) -> String {
    let count = texts.choices.len() + usize::from(!texts.other.is_empty());
    format!("{count} texts")
}

/// The start of a formula's or block's source, on one line.
pub fn describe_source(source: &str) -> String {
    let source = body_edit::unpack(source);
    shorten(&source.split_whitespace().collect::<Vec<_>>().join(" "), 60)
}

/// The start of optional text, quoted.
pub fn optional_excerpt(optional: &Optional, fields: &[Field]) -> String {
    let quote = |text: &str| {
        let text = body_edit::unpack(text);
        let all = tags_with(fields, &text);
        let words = body_edit::excerpt(&text, &all, 0..text.len());
        format!("\u{201c}{}\u{201d}", shorten(&words, 28))
    };
    match (optional.text.as_str(), optional.otherwise.as_str()) {
        ("", "") => "no text yet".to_owned(),
        (text, "") => quote(text),
        ("", otherwise) => format!("otherwise {}", quote(otherwise)),
        (text, otherwise) => format!("{} or {}", quote(text), quote(otherwise)),
    }
}

/// The kind and label of the one chip that stands for a whole if-block. `options` are the
/// snippet's, `fields` those and the ones in its text.
pub fn block_label(inserts: &Inserts, options: &[Field], fields: &[Field]) -> (ChipKind, String) {
    let advanced = (ChipKind::Advanced, ChipKind::Advanced.name().to_owned());
    if !body_edit::is_simple(inserts, fields) {
        return advanced;
    }
    let (kind, name, detail) = match inserts {
        Inserts::Texts(name, texts) => {
            let label = field_label(name, fields);
            (ChipKind::Select, label, describe_texts(texts))
        }
        Inserts::Optional(optional) => {
            let (kind, label) = match body_edit::checkbox_of(optional, options) {
                Some(checkbox) => (ChipKind::Toggle, checkbox.label().to_owned()),
                None => match body_edit::rule_of(optional, fields) {
                    Some(rule) => (ChipKind::If, describe_rule(&rule, fields)),
                    None => return advanced,
                },
            };
            (kind, label, optional_excerpt(optional, fields))
        }
    };
    (kind, format!("{}{DETAIL}{detail}", shorten(&name, 40)))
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

/// The [`token_id`] of a field with its texts.
pub fn kind_id(kind: ChipKind, index: usize) -> String {
    format!("{}:{index}", kind.key())
}

/// The kind encoded in a [`token_id`], and whether it's marked as not inserted.
pub fn kind_of_token(id: &str) -> Option<(ChipKind, bool)> {
    let key = id.split(':').next()?;
    let hidden = key.ends_with('~');
    Some((ChipKind::from_key(key.trim_end_matches('~'))?, hidden))
}

/// A chip: the kind's icon in a box of its own, joined to `label`. `height` matches the surrounding line. `hidden`
/// draws a field that isn't inserted where it stands as an outline. Past `max_width` the
/// text ends in an ellipsis, the detail's first.
pub fn chip(
    kind: ChipKind,
    label: SharedString,
    selected: bool,
    hidden: bool,
    height: Pixels,
    max_width: Pixels,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    // Fields (asked for) are blue, logic magenta, automatic values neutral. Selected (e.g. by
    // Shift+arrows) shows as a stronger tint.
    let tint = match kind.family() {
        Family::Field => Some(theme.blue),
        Family::Logic => Some(theme.magenta),
        Family::Automatic => None,
    };
    let (bg, icon_bg, fg) = match (tint, selected) {
        (Some(c), false) => (c.opacity(0.1), c.opacity(0.24), c),
        (Some(c), true) => (c.opacity(0.28), c.opacity(0.42), c),
        (None, false) => (
            theme.foreground.opacity(0.07),
            theme.foreground.opacity(0.15),
            theme.foreground.opacity(0.75),
        ),
        (None, true) => (
            theme.foreground.opacity(0.18),
            theme.foreground.opacity(0.28),
            theme.foreground.opacity(0.9),
        ),
    };
    if kind == ChipKind::EndIf {
        // Only marks where the tinted text ends.
        return div()
            .h(height - px(4.))
            .w(px(4.))
            .rounded(px(2.))
            .bg(fg.opacity(if selected { 0.8 } else { 0.3 }))
            .into_any_element();
    }
    let (name, detail) = match label.split_once(DETAIL) {
        Some((name, detail)) => (SharedString::from(name.to_owned()), Some(detail.to_owned())),
        None => (label, None),
    };
    let radius = px(4.);
    h_flex()
        .h(height - px(4.))
        .max_w(max_width)
        .rounded(radius)
        .when(hidden, |d| {
            d.border_1().border_dashed().border_color(fg.opacity(0.6))
        })
        .text_color(fg)
        .text_sm()
        .whitespace_nowrap()
        .child(
            h_flex()
                .h_full()
                .flex_none()
                .px(px(4.))
                .rounded_l(if hidden { radius - px(1.) } else { radius })
                .bg(icon_bg)
                .child(Icon::new(kind.icon()).xsmall()),
        )
        .child(
            h_flex()
                .h_full()
                .min_w_0()
                .px(px(6.))
                .gap(px(8.))
                .rounded_r(radius)
                .when(!hidden, |d| d.bg(bg))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_family(theme.mono_font_family.clone())
                        .font_weight(FontWeight::MEDIUM)
                        .child(name),
                )
                // The snippet's own words, so in the text's font.
                .children(detail.map(|detail| {
                    let mut d = div()
                        .min_w_0()
                        .truncate()
                        .text_color(fg.opacity(0.75))
                        .child(detail);
                    d.style().flex_shrink = Some(1000.);
                    d
                })),
        )
        .into_any_element()
}

/// Draws an editor's inline token as its chip.
pub fn render_token(token: &InlineTokenContext, _: &mut Window, cx: &mut App) -> AnyElement {
    let (kind, hidden) = kind_of_token(token.token().id()).unwrap_or((ChipKind::Text, false));
    chip(
        kind,
        token.token().label().clone(),
        token.is_selected(),
        hidden,
        token.line_height(),
        token.available_width(),
        cx,
    )
}

/// A line of `body` for a one-line summary, with each tag replaced by its chip label.
/// Tags that insert nothing are left out. Returns the text and the ranges of the labels,
/// for highlighting.
pub fn summary_line(options: &[Field], body: &str) -> (String, Vec<Range<usize>>) {
    let line_start = body
        .lines()
        .find(|l| !l.trim().is_empty())
        .map_or(0, |l| l.as_ptr() as usize - body.as_ptr() as usize);
    let line = body[line_start..].lines().next().unwrap_or("");
    summarize(options, body, line_start..line_start + line.len())
}

/// The start of `body`, at most `lines` lines, written like [`summary_line`].
pub fn excerpt(options: &[Field], body: &str, lines: usize) -> (String, Vec<Range<usize>>) {
    let start = body.len() - body.trim_start().len();
    let end = start
        + body[start..]
            .split_inclusive('\n')
            .take(lines)
            .map(str::len)
            .sum::<usize>();
    summarize(options, body, start..end)
}

/// `range` of `body`, with the tags in it replaced by their labels.
fn summarize(options: &[Field], body: &str, range: Range<usize>) -> (String, Vec<Range<usize>>) {
    let all = tags_with(options, body);
    let mut text = String::new();
    let mut labels = Vec::new();
    let mut pos = range.start;
    for tag in all
        .iter()
        .filter(|t| t.range.start >= range.start && t.range.end <= range.end)
    {
        text.push_str(&body[pos..tag.range.start]);
        if tag.kind != TagKind::Cursor && !is_silent(&tag.kind) {
            let start = text.len();
            match tag.kind {
                TagKind::Formula(_) => text.push('…'),
                _ => text.push_str(&label(&tag.kind)),
            }
            labels.push(start..text.len());
        }
        pos = tag.range.end;
    }
    text.push_str(&body[pos..range.end]);
    (text, labels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use snippets_core::tags;

    #[test]
    fn excerpt_keeps_the_first_lines() {
        let (text, labels) = excerpt(&[], "\n\nHi {{name}},\nbye\nmore", 2);
        assert_eq!(text, "Hi name,\nbye\n");
        assert_eq!(&text[labels[0].clone()], "name");
        assert_eq!(excerpt(&[], " \n", 2).0, "");
    }

    #[test]
    fn summary_replaces_tags() {
        let (text, labels) = summary_line(
            &[],
            "\nHi {{name label=\"Name\"}}, see you {{@date}}{{@cursor}} {{bad",
        );
        assert_eq!(text, "Hi Name, see you Today's date {{bad");
        assert_eq!(&text[labels[0].clone()], "Name");
        assert_eq!(&text[labels[1].clone()], "Today's date");
    }

    #[test]
    fn summary_skips_silent_tags() {
        let (text, _) = summary_line(
            &[],
            "{{u:toggle}}{{#if u}}Urgent: {{= upper(\"x\")}}{{/if}}",
        );
        assert_eq!(text, "Urgent: …");
    }

    #[test]
    fn blocks_in_words() {
        let fields = fields(
            &[],
            &tags(
                "{{t:select label=\"Tone\" options=\"A|B|C\"}}{{ps:toggle label=\"Add a P.S.\"}}",
            ),
        );
        let texts = Texts {
            choices: vec![("A".into(), "x".into()), ("B".into(), "y".into())],
            other: "z".into(),
        };
        assert_eq!(
            block_label(&Inserts::Texts("t".into(), texts), &fields, &fields),
            (ChipKind::Select, "Tone\u{2002}3 texts".to_owned())
        );
        let say = |condition: &str, text: &str, otherwise: &str| {
            let optional = Optional {
                condition: condition.to_owned(),
                text: text.to_owned(),
                otherwise: otherwise.to_owned(),
            };
            let (kind, label) = block_label(&Inserts::Optional(optional), &fields, &fields);
            (kind, label.replace(DETAIL, "|"))
        };
        assert_eq!(
            say("ps", "\nHi\u{10F00A}{{t}}", ""),
            (
                ChipKind::Toggle,
                "Add a P.S.|\u{201c}Hi Tone\u{201d}".to_owned()
            )
        );
        assert_eq!(
            say("ps", "a", "b").1,
            "Add a P.S.|\u{201c}a\u{201d} or \u{201c}b\u{201d}"
        );
        assert_eq!(
            say("t = \"A\"", "a", "b"),
            (
                ChipKind::If,
                "Tone is A|\u{201c}a\u{201d} or \u{201c}b\u{201d}".to_owned()
            )
        );
        assert_eq!(
            say("ps and t = \"A\"", "a", "b"),
            (ChipKind::Advanced, "Advanced".to_owned())
        );
        assert_eq!(say("ps", "", "").1, "Add a P.S.|no text yet");
        assert_eq!(
            say("ps", "", "b").1,
            "Add a P.S.|otherwise \u{201c}b\u{201d}"
        );
    }

    #[test]
    fn chips_say_how_answers_are_written() {
        let said = |src: &str| {
            let found = tags(src);
            chip_label(&found[found.len() - 1].kind).replace(DETAIL, "|")
        };
        assert_eq!(said("{{n label=\"Name\"}}"), "Name");
        assert_eq!(
            said("{{n label=\"Name\"}}{{n case=upper}}"),
            "Name|Uppercase"
        );
        assert_eq!(said("{{@date add=\"7 days\"}}"), "Today's date|+ 7 days");
        assert_eq!(
            said("{{d:date add=\"-1 workday\"}}"),
            "d|\u{2212} 1 working day"
        );
        assert_eq!(said("{{n case=upper insert=no}}"), "n");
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
                (ChipKind::Advanced, false),
            ]
        );
        assert_eq!(kind_of_token("nope:1"), None);
    }
}
