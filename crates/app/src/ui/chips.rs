//! Tags shown as chips: a field, built-in, formula or condition drawn as an icon and a
//! plain-language name instead of its `{{…}}` source.

use std::ops::Range;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, FontWeight, Hsla, IntoElement, ParentElement, Pixels, ShapedLine, Styled,
    Window, div, px,
};
use gpui_component::input::InlineTokenContext;
use gpui_component::{ActiveTheme, Icon, Sizable, Theme, h_flex};
use yadda_core::expr::{Condition, Rule};
use yadda_core::{Field, FieldKind, Shift, ShiftUnit, Tag, TagKind, TextCase, tags_with};

use super::body_edit::{self, Parts};
use super::icons::AppIcon;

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
    /// Decides whether text is inserted.
    Logic,
    /// Inserts nothing.
    Mark,
}

impl Family {
    /// The color of its chips, and of its icons elsewhere.
    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Field => theme.blue,
            Self::Automatic => theme.green,
            Self::Logic => theme.magenta,
            Self::Mark => theme.muted_foreground,
        }
    }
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
    /// What's inserted without asking.
    pub const VALUES: [Self; 3] = [Self::Clipboard, Self::Today, Self::Time];
    /// What the form can ask for that has an answer to insert. A checkbox only decides about
    /// other text.
    pub const FIELDS: [Self; 5] = [
        Self::Text,
        Self::Multiline,
        Self::Date,
        Self::Select,
        Self::Multi,
    ];

    pub fn of(tag: &TagKind) -> Self {
        match tag {
            TagKind::Field { field, .. } => Self::of_field(&field.kind),
            TagKind::Date { .. } => Self::Today,
            TagKind::Time(_) => Self::Time,
            TagKind::Clipboard(_) => Self::Clipboard,
            TagKind::Cursor => Self::Cursor,
            TagKind::Formula(_) => Self::Formula,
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
        } else if Self::VALUES.contains(&self) || self == Self::Formula {
            Family::Automatic
        } else if self == Self::Cursor {
            Family::Mark
        } else {
            Family::Logic
        }
    }

    /// Its icon, in its color.
    pub fn tinted_icon(self, theme: &Theme) -> Icon {
        Icon::new(self.icon()).text_color(self.family().color(theme))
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
            Self::Formula => AppIcon::Braces,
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
            Self::If | Self::ElseIf => "Conditional text",
            Self::Else => "Otherwise",
            Self::EndIf => "End",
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
        Self::FORM
            .into_iter()
            .chain(Self::VALUES)
            .chain([
                Self::Cursor,
                Self::Formula,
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

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let cut: String = s.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end())
}

/// What a chip says: the field's label, the built-in's name, the condition in words. `fields`
/// are the snippet's.
pub fn label(tag: &TagKind, fields: &[Field]) -> String {
    match tag {
        TagKind::Field { field, .. } => field.label().to_owned(),
        TagKind::Cursor => "Cursor".to_owned(),
        TagKind::If(source) => format!("If {}", in_words(source, fields)),
        TagKind::ElseIf(source) => format!("Or if {}", in_words(source, fields)),
        other => ChipKind::of(other).name().to_owned(),
    }
}

/// A condition as a sentence, e.g. `Paid is ticked`; one that's too complicated as its formula.
fn in_words(source: &str, fields: &[Field]) -> String {
    let Some(condition) = Condition::from_source(source) else {
        return shorten(source, 40);
    };
    let say = |rule: &Rule| {
        let field = fields.iter().find(|f| f.name == rule.field);
        let name = shorten(field.map_or(rule.field.as_str(), Field::label), 32);
        let value = if rule.op.takes_value() {
            format!(" {}", shorten(&rule.value, 32))
        } else {
            String::new()
        };
        format!("{name} {}{value}", rule.op.label())
    };
    let join = if condition.any { " or " } else { " and " };
    let said: Vec<String> = condition.rules.iter().map(say).collect();
    said.join(join)
}

/// What's changed about the answer or value on the way in, e.g. `Trimmed, Uppercase`.
pub fn describe_style(tag: &TagKind) -> Option<String> {
    let style = match tag {
        TagKind::Field { style, .. } if !is_silent(tag) => style,
        TagKind::Clipboard(style) => style,
        TagKind::Date { add, .. } => return add.map(describe_shift),
        _ => return None,
    };
    let parts = [
        style.trim.then(|| "Trimmed".to_owned()),
        style.one_line.then(|| "One line".to_owned()),
        style.max.map(|n| format!("Max {n}")),
        style.case.map(|c| case_name(c).to_owned()),
        style.bullets.then(|| "Bullets".to_owned()),
        style.add.map(describe_shift),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// What a case is called.
pub fn case_name(case: TextCase) -> &'static str {
    match case {
        TextCase::Upper => "Uppercase",
        TextCase::Lower => "Lowercase",
        TextCase::Title => "Capitalize words",
        TextCase::Sentence => "Capitalize first",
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

/// The start of `range` of `text` on one line, with its fields as their labels.
pub fn quote(text: &str, all: &[Tag], fields: &[Field], range: Range<usize>, max: usize) -> String {
    let (words, _) = summarize(text, all, fields, range);
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    shorten(&words, max)
}

/// What the pill of a condition says: the start of each of its texts.
pub fn condition_label(text: &str, all: &[Tag], fields: &[Field], parts: &Parts) -> String {
    let max = label_length(parts);
    let texts: Vec<String> = parts
        .spots
        .iter()
        .map(|spot| match quote(text, all, fields, spot.clone(), max) {
            words if words.is_empty() => "…".to_owned(),
            words => words,
        })
        .collect();
    if parts.texts.iter().all(|t| t.trim().is_empty()) {
        return "No text yet".to_owned();
    }
    texts.join(" / ")
}

/// A bit of a text shown on one line: words, or something that isn't plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Words(String),
    Chip(ChipKind, String),
}

/// The start of `range` of `text` on one line, about `max` characters, with what isn't plain
/// text as chips. A condition in it is one chip.
pub fn pieces(
    text: &str,
    all: &[Tag],
    fields: &[Field],
    range: Range<usize>,
    max: usize,
) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut left = max;
    let words = |out: &mut Vec<Piece>, range: Range<usize>, left: &mut usize| {
        let mut line = String::new();
        for c in text[range].chars() {
            let c = if c.is_whitespace() { ' ' } else { c };
            // Line breaks and indents are one space, and none at the start.
            let is_double = match line.chars().next_back() {
                Some(last) => last == ' ',
                None => match out.last() {
                    Some(Piece::Words(before)) => before.ends_with(' '),
                    Some(Piece::Chip(..)) => false,
                    None => true,
                },
            };
            if c == ' ' && is_double {
                continue;
            }
            if *left == 0 {
                line.truncate(line.trim_end().len());
                line.push('…');
                break;
            }
            *left -= 1;
            line.push(c);
        }
        if !line.is_empty() {
            out.push(Piece::Words(line));
        }
    };
    let mut pos = range.start;
    for (i, tag) in all.iter().enumerate() {
        if tag.range.start < pos || tag.range.end > range.end {
            continue;
        }
        words(&mut out, pos..tag.range.start, &mut left);
        pos = tag.range.end;
        let condition = body_edit::block_of(all, i)
            .filter(|b| b.open == i)
            .and_then(|b| Parts::of(text, all, &b))
            .filter(|parts| parts.range.end <= range.end);
        let said = match condition {
            Some(parts) => {
                pos = parts.range.end;
                condition_label(text, all, fields, &parts)
            }
            None if tag.kind == TagKind::Cursor || is_silent(&tag.kind) => continue,
            None => label(&tag.kind, fields),
        };
        if left == 0 {
            break;
        }
        let said = shorten(&said, 24);
        left = left.saturating_sub(said.chars().count());
        out.push(Piece::Chip(ChipKind::of(&tag.kind), said));
    }
    if left > 0 {
        words(&mut out, pos..range.end, &mut left);
    }
    if let Some(Piece::Words(last)) = out.last_mut() {
        last.truncate(last.trim_end().len());
        if last.is_empty() {
            out.pop();
        }
    }
    out
}

/// The pieces of each text of a condition.
pub fn condition_pieces(
    text: &str,
    all: &[Tag],
    fields: &[Field],
    parts: &Parts,
) -> Vec<Vec<Piece>> {
    let max = label_length(parts);
    let spots = parts.spots.iter();
    spots
        .map(|spot| pieces(text, all, fields, spot.clone(), max))
        .collect()
}

/// How much of each text the pill of a condition says.
fn label_length(parts: &Parts) -> usize {
    // On lines of its own there's room for more; the pill cuts off what doesn't fit.
    if parts.own_lines {
        (160 / parts.spots.len().max(1)).max(20)
    } else {
        28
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

/// A chip: the kind's icon in a box of its own, joined to `content`. `height` matches the
/// surrounding line. `hidden` draws a field that isn't inserted where it stands as an outline.
fn chip(
    kind: ChipKind,
    content: AnyElement,
    selected: bool,
    hidden: bool,
    height: Pixels,
    max_width: Pixels,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    // Selected (e.g. by Shift+arrows) shows as a stronger tint.
    let fg = kind.family().color(theme);
    let (bg, icon_bg) = if selected {
        (fg.opacity(0.28), fg.opacity(0.42))
    } else {
        (fg.opacity(0.1), fg.opacity(0.24))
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
                .rounded_r(radius)
                .when(!hidden, |d| d.bg(bg))
                .overflow_hidden()
                .child(content),
        )
        .into_any_element()
}

/// Width of a chip around its content, of a chip among [`Piece`]s, and of the line between two
/// texts.
const CHIP_EXTRA: f32 = 36.;
const PIECE_EXTRA: f32 = 28.;
const DIVIDER: f32 = 17.;

/// How wide `text` is on one line.
fn shape(text: &str, size: Pixels, window: &Window) -> ShapedLine {
    let style = window.text_style();
    let mut run = style.to_run(text.len());
    run.font.weight = FontWeight::MEDIUM;
    let system = window.text_system();
    system.shape_line(text.to_owned().into(), size, &[run], None)
}

/// `pieces` on one line of at most `width`, ending in "…" if there's more.
pub fn piece_line(
    pieces: &[Piece],
    width: Pixels,
    height: Pixels,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let (size, small) = (window.rem_size() * 0.875, window.rem_size() * 0.75);
    let more = shape("…", size, window).width();
    let mut left = width;
    let mut line = h_flex().h_full().flex_none().whitespace_nowrap();
    // Room for the "…", if it doesn't all fit.
    let kept = if pieces_width(pieces, window) > width {
        more
    } else {
        px(0.)
    };
    for piece in pieces {
        let room = left - kept;
        match piece {
            Piece::Words(words) => {
                let shaped = shape(words, size, window);
                if shaped.width() > room {
                    let end = shaped.index_for_x(room.max(px(0.))).unwrap_or(0);
                    let cut = words.get(..end).unwrap_or_default().trim_end();
                    let cut = cut.trim_end_matches('…');
                    return line.child(format!("{cut}…")).into_any_element();
                }
                left -= shaped.width();
                line = line.child(words.clone());
            }
            Piece::Chip(kind, label) => {
                let wide = shape(label, small, window).width() + px(PIECE_EXTRA);
                if wide > room {
                    return line.child("…").into_any_element();
                }
                left -= wide;
                let color = kind.family().color(theme);
                line = line.child(
                    h_flex()
                        .h(height)
                        .flex_none()
                        .px(px(5.))
                        .gap(px(4.))
                        .rounded(px(3.))
                        .bg(theme.background)
                        .border_1()
                        .border_color(color.opacity(0.45))
                        .text_color(color)
                        .text_xs()
                        .child(Icon::new(kind.icon()).size(px(11.)))
                        .child(label.clone()),
                );
            }
        }
    }
    line.into_any_element()
}

/// How wide `pieces` are on one line.
fn pieces_width(pieces: &[Piece], window: &Window) -> Pixels {
    let (size, small) = (window.rem_size() * 0.875, window.rem_size() * 0.75);
    let widths = pieces.iter().map(|piece| match piece {
        Piece::Words(words) => shape(words, size, window).width(),
        Piece::Chip(_, label) => shape(label, small, window).width() + px(PIECE_EXTRA),
    });
    // Rounding shouldn't cut anything off.
    widths.fold(px(1.), |sum, width| sum + width)
}

/// Splits `room` between texts that want `widths`: those that need less than their share leave
/// the rest to the others.
fn share(widths: &[Pixels], room: Pixels) -> Vec<Pixels> {
    let mut order: Vec<usize> = (0..widths.len()).collect();
    order.sort_by(|a, b| f32::from(widths[*a]).total_cmp(&f32::from(widths[*b])));
    let mut shares = widths.to_vec();
    let mut left = room.max(px(0.));
    for (n, i) in order.into_iter().enumerate() {
        shares[i] = widths[i].min(left / (widths.len() - n) as f32);
        left -= shares[i];
    }
    shares
}

/// Draws an editor's inline token as its chip. A condition's shows `texts`, the pieces of each
/// of its texts, with a line between them. `is_open` is for what the side panel shows.
pub fn render_token(
    token: &InlineTokenContext,
    texts: Option<&[Vec<Piece>]>,
    is_open: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (kind, hidden) = kind_of_token(token.token().id()).unwrap_or((ChipKind::Text, false));
    let label = token.token().label().clone();
    let height = token.line_height();
    let texts = texts.filter(|texts| texts.iter().any(|t| !t.is_empty()));
    let content = match texts {
        Some(texts) => {
            let color = kind.family().color(cx.theme());
            let widths: Vec<Pixels> = texts.iter().map(|t| pieces_width(t, window)).collect();
            let gaps = CHIP_EXTRA + DIVIDER * (texts.len() - 1) as f32;
            let shares = share(&widths, token.available_width() - px(gaps));
            let mut line = h_flex().h_full().font_weight(FontWeight::MEDIUM);
            for (i, (text, width)) in texts.iter().zip(shares).enumerate() {
                if i > 0 {
                    let divider = div().w(px(1.)).h_full().mx(px(8.)).flex_none();
                    line = line.child(divider.bg(color.opacity(0.35)));
                }
                line = if text.is_empty() {
                    line.child("…")
                } else {
                    line.child(piece_line(text, width, height - px(6.), window, cx))
                };
            }
            line.into_any_element()
        }
        None => div()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .child(label)
            .into_any_element(),
    };
    chip(
        kind,
        content,
        token.is_selected() || is_open,
        hidden,
        height,
        token.available_width(),
        cx,
    )
}

/// The first line of `body` with text, for a one-line summary, with each tag replaced by its chip label.
/// Tags that insert nothing are left out. Returns the text and the ranges of the labels,
/// for highlighting.
pub fn summary_line(options: &[Field], body: &str) -> (String, Vec<Range<usize>>) {
    let all = tags_with(options, body);
    let mut start = 0;
    for line in body.split_inclusive('\n') {
        let end = start + line.trim_end_matches(['\n', '\r']).len();
        // A line can hold nothing but the start of a condition.
        let found = summarize(body, &all, options, start..end);
        if !found.0.trim().is_empty() {
            return found;
        }
        start += line.len();
    }
    Default::default()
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
    summarize(body, &tags_with(options, body), options, start..end)
}

/// `range` of `body`, with the tags in it replaced by their labels.
fn summarize(
    body: &str,
    all: &[Tag],
    fields: &[Field],
    range: Range<usize>,
) -> (String, Vec<Range<usize>>) {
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
                _ => text.push_str(&label(&tag.kind, fields)),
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
    use yadda_core::tags;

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
        assert_eq!(summary_line(&[], "{{#if a}}\n\nb\n{{/if}}").0, "b");
        let (text, _) = summary_line(
            &[],
            "{{u:toggle}}{{#if u}}Urgent: {{= upper(\"x\")}}{{/if}}",
        );
        assert_eq!(text, "Urgent: …");
    }

    #[test]
    fn conditions_in_words() {
        let options = yadda_core::option_fields(&[
            "{{t:select label=\"Tone\" options=\"A|B\"}}".to_owned(),
            "{{ps:toggle label=\"P.S.\"}}".to_owned(),
        ]);
        let say = |src: &str| label(&tags_with(&options, src)[0].kind, &options);
        assert_eq!(say("{{#if ps}}"), "If P.S. is ticked");
        assert_eq!(say("{{#elif t = \"A\"}}"), "Or if Tone is A");
        assert_eq!(
            say("{{#if not ps and isempty(n)}}"),
            "If P.S. is not ticked and n is left empty"
        );
        assert_eq!(say("{{#if len(n) > 2}}"), "If len(n) > 2");
        assert_eq!(say("{{#else}}"), "Otherwise");
    }

    #[test]
    fn conditions_show_their_texts() {
        let say = |src: &str| {
            let all = tags(src);
            let parts = crate::ui::body_edit::parts_of(src, &all, 0).unwrap();
            condition_label(src, &all, &[], &parts)
        };
        assert_eq!(say("a {{#if x}}b{{/if}}"), "b");
        assert_eq!(say("a {{#if x}}b {{n}}{{#else}}{{/if}}"), "b n / …");
        assert_eq!(say("{{#if x}}\nb\nc\n{{#else}}\nd\n{{/if}}"), "b c / d");
        assert_eq!(say("{{#if x}}{{/if}}"), "No text yet");
        assert_eq!(
            say("a {{#if x}}one two three four five six seven{{/if}}"),
            "one two three four five six…"
        );
    }

    #[test]
    fn what_is_in_a_text_shows_as_chips() {
        let say = |src: &str, max| pieces(src, &tags(src), &[], 0..src.len(), max);
        let words = |s: &str| Piece::Words(s.to_owned());
        let chip = |kind, s: &str| Piece::Chip(kind, s.to_owned());
        assert_eq!(
            say("\n Paid\n  on {{d:date}}, {{@cursor}}ok ", 40),
            [
                words("Paid on "),
                chip(ChipKind::Date, "d"),
                words(", "),
                words("ok")
            ]
        );
        assert_eq!(
            say("a {{#if x}}b {{n}}{{/if}} c", 40),
            [words("a "), chip(ChipKind::If, "b n"), words(" c")]
        );
        assert_eq!(say("one two three", 7), [words("one two…")]);
        assert_eq!(say(" {{@cursor}} ", 40), []);
    }

    #[test]
    fn long_texts_share_the_room() {
        let share = |widths: &[f32], room: f32| -> Vec<f32> {
            let widths: Vec<Pixels> = widths.iter().map(|w| px(*w)).collect();
            super::share(&widths, px(room))
                .into_iter()
                .map(f32::from)
                .collect()
        };
        assert_eq!(share(&[10., 20.], 100.), [10., 20.]);
        assert_eq!(share(&[200., 20.], 100.), [80., 20.]);
        assert_eq!(share(&[200., 90.], 100.), [50., 50.]);
    }

    #[test]
    fn says_what_is_changed_on_the_way_in() {
        let said = |src: &str| {
            let found = tags(src);
            describe_style(&found[found.len() - 1].kind).unwrap_or_default()
        };
        assert_eq!(said("{{n label=\"Name\"}}"), "");
        assert_eq!(said("{{n}}{{n case=upper}}"), "Uppercase");
        assert_eq!(
            said("{{@clipboard trim=yes oneline=yes max=9 bullets=yes}}"),
            "Trimmed, One line, Max 9, Bullets"
        );
        assert_eq!(said("{{@date add=\"7 days\"}}"), "+ 7 days");
        assert_eq!(
            said("{{d:date add=\"-1 workday\"}}"),
            "\u{2212} 1 working day"
        );
        assert_eq!(said("{{n case=upper insert=no}}"), "");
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
