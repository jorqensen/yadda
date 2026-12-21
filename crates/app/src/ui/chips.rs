//! Tags shown as chips: a field or built-in drawn as an icon and a plain-language name
//! instead of its `{{…}}` source.

use std::ops::Range;

use gpui::{App, FontWeight, IntoElement, ParentElement, Pixels, SharedString, Styled, div, px};
use gpui_component::{ActiveTheme, Icon, Sizable, h_flex};
use snippets_core::{FieldKind, TagKind, tags};

use super::icons::AppIcon;

/// The kinds of tag the editor offers, in the order it offers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipKind {
    Text,
    Multiline,
    Date,
    Select,
    Multi,
    Today,
    Time,
    Clipboard,
    Cursor,
}

impl ChipKind {
    /// Kinds the form asks the user to fill in.
    pub const ASKED: [Self; 5] = [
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
            TagKind::Field { field, .. } => match field.kind {
                FieldKind::Text { .. } => Self::Text,
                FieldKind::Multiline { .. } => Self::Multiline,
                FieldKind::Date { .. } => Self::Date,
                FieldKind::Select { .. } => Self::Select,
                FieldKind::Multi { .. } => Self::Multi,
            },
            TagKind::Date(_) => Self::Today,
            TagKind::Time(_) => Self::Time,
            TagKind::Clipboard => Self::Clipboard,
            TagKind::Cursor => Self::Cursor,
        }
    }

    pub fn is_field(self) -> bool {
        Self::ASKED.contains(&self)
    }

    pub fn icon(self) -> AppIcon {
        match self {
            Self::Text => AppIcon::Type,
            Self::Multiline => AppIcon::Text,
            Self::Date => AppIcon::Calendar,
            Self::Select => AppIcon::ChevronDown,
            Self::Multi => AppIcon::ListChecks,
            Self::Today => AppIcon::Calendar,
            Self::Time => AppIcon::Clock,
            Self::Clipboard => AppIcon::Clipboard,
            Self::Cursor => AppIcon::TextCursorInput,
        }
    }

    /// The kind's name, for the field dialog.
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Multiline => "Long text",
            Self::Date => "Date",
            Self::Select => "Dropdown",
            Self::Multi => "Multiple choice",
            Self::Today => "Today's date",
            Self::Time => "Current time",
            Self::Clipboard => "Clipboard",
            Self::Cursor => "Cursor position",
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
            Self::Today => "today",
            Self::Time => "time",
            Self::Clipboard => "clipboard",
            Self::Cursor => "cursor",
        }
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ASKED
            .into_iter()
            .chain(Self::AUTOMATIC)
            .find(|k| k.key() == key)
    }
}

/// What a chip says: the field's label, or the built-in's name.
pub fn label(tag: &TagKind) -> String {
    match tag {
        TagKind::Field { field, .. } => field.label().to_owned(),
        TagKind::Cursor => "Cursor".to_owned(),
        other => ChipKind::of(other).name().to_owned(),
    }
}

/// An inline token ID for a tag: its kind and position, e.g. `date:2`.
pub fn token_id(kind: ChipKind, index: usize) -> String {
    format!("{}:{index}", kind.key())
}

/// The kind encoded in a [`token_id`].
pub fn kind_of_token(id: &str) -> Option<ChipKind> {
    ChipKind::from_key(id.split(':').next()?)
}

/// A chip: the kind's icon and `label`. `height` matches the surrounding line.
pub fn chip(
    kind: ChipKind,
    label: SharedString,
    selected: bool,
    height: Pixels,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    // Fields (asked for) are tinted with the accent colour; automatic values are neutral.
    // Selected (e.g. by Shift+arrows) shows as a stronger tint.
    let (bg, fg) = match (kind.is_field(), selected) {
        (true, false) => (theme.blue.opacity(0.12), theme.blue),
        (true, true) => (theme.blue.opacity(0.3), theme.blue),
        (false, false) => (theme.muted.opacity(0.8), theme.foreground.opacity(0.75)),
        (false, true) => (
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
        .bg(bg)
        .text_color(fg)
        .font_weight(FontWeight::MEDIUM)
        .child(Icon::new(kind.icon()).xsmall())
        .child(div().whitespace_nowrap().child(label))
}

/// A line of `body` for a one-line summary, with each tag replaced by its chip label.
/// Returns the text and the ranges of the labels, for highlighting.
pub fn summary_line(body: &str) -> (String, Vec<Range<usize>>) {
    let line = body.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let mut text = String::new();
    let mut labels = Vec::new();
    let mut pos = 0;
    for tag in tags(line) {
        text.push_str(&line[pos..tag.range.start]);
        if tag.kind != TagKind::Cursor {
            let start = text.len();
            text.push_str(&label(&tag.kind));
            labels.push(start..text.len());
        }
        pos = tag.range.end;
    }
    text.push_str(&line[pos..]);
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
    fn token_ids_round_trip() {
        for kind in ChipKind::ASKED.into_iter().chain(ChipKind::AUTOMATIC) {
            assert_eq!(kind_of_token(&token_id(kind, 3)), Some(kind));
        }
        assert_eq!(kind_of_token("nope:1"), None);
    }
}
