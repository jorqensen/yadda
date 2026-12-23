//! Fields that hold the text they insert: a checkbox with a text for ticked and not ticked,
//! or a dropdown with a text per choice. In the source each is one if-block about that field
//! alone; any other block is a condition.
//!
//! The texts read here are what's inserted: line breaks the grammar drops around block tags
//! aren't part of them, and [`Texts::to_block`] adds them back where they're needed.

use std::ops::Range;

use crate::expr::{Condition, Rule, RuleOp};
use crate::options::tags_with;
use crate::parse::{standalone, tags};
use crate::template::{Field, FieldKind, Tag, TagKind};

/// An if-block's tags, as indexes into the snippet's tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// The `{{#if}}`.
    pub open: usize,
    /// `{{#elif}}`s and `{{#else}}`, in order.
    pub branches: Vec<usize>,
    /// The `{{/if}}`, if there is one.
    pub end: Option<usize>,
}

/// Every if-block, matched by nesting.
pub fn blocks(all: &[Tag]) -> Vec<Block> {
    let mut open: Vec<Block> = Vec::new();
    let mut done = Vec::new();
    for (i, tag) in all.iter().enumerate() {
        match tag.kind {
            TagKind::If(_) => open.push(Block {
                open: i,
                branches: Vec::new(),
                end: None,
            }),
            TagKind::ElseIf(_) | TagKind::Else => {
                if let Some(block) = open.last_mut() {
                    block.branches.push(i);
                }
            }
            TagKind::EndIf => {
                if let Some(mut block) = open.pop() {
                    block.end = Some(i);
                    done.push(block);
                }
            }
            _ => {}
        }
    }
    done.extend(open);
    done.sort_by_key(|b| b.open);
    done
}

/// The texts a field inserts, depending on its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Texts {
    Checkbox {
        on: String,
        off: String,
    },
    Dropdown {
        /// The text for each choice that has one.
        choices: Vec<(String, String)>,
        /// For the choices without one.
        other: String,
    },
}

/// A field's texts where they stand in a snippet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// From the `{{#if}}` to the end of the `{{/if}}`.
    pub range: Range<usize>,
    pub field: String,
    pub texts: Texts,
}

/// Every place in `src` where a checkbox or dropdown inserts its texts, in order. One inside
/// another's text comes after it. `options` are fields defined outside `src`.
pub fn placed(options: &[Field], src: &str) -> Vec<Placed> {
    let all = tags_with(options, src);
    let mut fields: Vec<&Field> = options.iter().collect();
    fields.extend(all.iter().filter_map(|t| match &t.kind {
        TagKind::Field { field, .. } => Some(field),
        _ => None,
    }));
    blocks(&all)
        .iter()
        .filter_map(|block| read(src, &all, &fields, block))
        .collect()
}

fn read(src: &str, all: &[Tag], fields: &[&Field], block: &Block) -> Option<Placed> {
    let marks: Vec<&Tag> = std::iter::once(block.open)
        .chain(block.branches.iter().copied())
        .chain(block.end)
        .filter_map(|i| all.get(i))
        .collect();
    let (_, end) = (block.end?, marks.last()?);
    let closes_line = standalone(src, end.range.start, end.range.end)
        .is_some_and(|e| src[end.range.end..e].ends_with('\n'));
    let mut rules: Vec<(Rule, String)> = Vec::new();
    let mut otherwise = None;
    for pair in marks.windows(2) {
        let text = inner(src, &pair[0].range, &pair[1].range, closes_line);
        match &pair[0].kind {
            TagKind::If(source) | TagKind::ElseIf(source) => {
                let mut condition = Condition::from_source(source)?;
                let rule = condition.rules.pop()?;
                if !condition.rules.is_empty() {
                    return None;
                }
                rules.push((rule, text));
            }
            _ => otherwise = Some(text),
        }
    }
    let name = rules.first()?.0.field.clone();
    let field = fields.iter().find(|f| f.name == name)?;
    let otherwise = otherwise.unwrap_or_default();
    let texts = match &field.kind {
        FieldKind::Toggle { .. } => {
            let [(rule, text)] = <[_; 1]>::try_from(rules).ok()?;
            match rule.op {
                RuleOp::IsOn => Texts::Checkbox {
                    on: text,
                    off: otherwise,
                },
                RuleOp::IsOff => Texts::Checkbox {
                    on: otherwise,
                    off: text,
                },
                _ => return None,
            }
        }
        FieldKind::Select { options, .. } => {
            let mut choices: Vec<(String, String)> = Vec::new();
            for (rule, text) in rules {
                if rule.field != name
                    || rule.op != RuleOp::Is
                    || !options.contains(&rule.value)
                    || choices.iter().any(|(value, _)| *value == rule.value)
                    // It inserts nothing on purpose, unlike the other choices.
                    || (text.is_empty() && !otherwise.is_empty())
                {
                    return None;
                }
                choices.push((rule.value, text));
            }
            Texts::Dropdown {
                choices,
                other: otherwise,
            }
        }
        _ => return None,
    };
    Some(Placed {
        range: marks.first()?.range.start..end.range.end,
        field: name,
        texts,
    })
}

/// What's inserted between two block tags. If the block's end takes its line with it
/// (`closes_line`), the last line break counts as the one after the block.
fn inner(src: &str, open: &Range<usize>, close: &Range<usize>, closes_line: bool) -> String {
    let start = standalone(src, open.start, open.end)
        .unwrap_or(open.end)
        .min(close.start);
    let mut text = &src[start..close.start];
    if standalone(src, close.start, close.end).is_some() {
        text = &text[..text.rfind('\n').map_or(0, |i| i + 1)];
    }
    if closes_line && let Some(rest) = text.strip_suffix('\n') {
        // A block ending there took that line break; now its own last one is.
        if let Some(before) = rest.strip_suffix("{{/if}}")
            && let Some(before) = before.trim_end_matches([' ', '\t']).strip_suffix('\n')
        {
            return format!("{before}{{{{/if}}}}");
        }
        return rest.to_owned();
    }
    text.to_owned()
}

impl Texts {
    /// Nothing is inserted, whatever the answer.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Checkbox { on, off } => on.is_empty() && off.is_empty(),
            Self::Dropdown { choices, other } => {
                other.is_empty() && choices.iter().all(|(_, text)| text.is_empty())
            }
        }
    }

    /// The if-block for the field `name`, to put between `before` and `after`.
    pub fn to_block(&self, name: &str, before: &str, after: &str) -> String {
        let when = |op, value: &str| {
            Condition {
                any: false,
                rules: vec![Rule {
                    field: name.to_owned(),
                    op,
                    value: value.to_owned(),
                }],
            }
            .to_source()
        };
        let mut parts: Vec<(TagKind, &str)> = Vec::new();
        let otherwise = match self {
            Self::Checkbox { on, off } if on.is_empty() && !off.is_empty() => {
                parts.push((TagKind::If(when(RuleOp::IsOff, "")), off));
                ""
            }
            Self::Checkbox { on, off } => {
                parts.push((TagKind::If(when(RuleOp::IsOn, "")), on));
                off
            }
            Self::Dropdown { choices, other } => {
                for (value, text) in choices.iter().filter(|(_, text)| !text.is_empty()) {
                    let source = when(RuleOp::Is, value);
                    let tag = if parts.is_empty() {
                        TagKind::If(source)
                    } else {
                        TagKind::ElseIf(source)
                    };
                    parts.push((tag, text));
                }
                if parts.is_empty() {
                    let value = choices.first().map_or("", |(value, _)| value);
                    parts.push((TagKind::If(when(RuleOp::Is, value)), ""));
                }
                other
            }
        };
        if !otherwise.is_empty() {
            parts.push((TagKind::Else, otherwise));
        }

        let is_blank = |s: &str| s.chars().all(|c| c == ' ' || c == '\t');
        let ends_line = |s: &str| s.rsplit_once('\n').is_some_and(|(_, l)| is_blank(l));
        // An `{{/if}}` alone on its line takes the line break after it, so then every text
        // brings its own.
        let closes_line = parts.last().is_some_and(|(_, text)| ends_line(text))
            && after
                .split_once('\n')
                .is_some_and(|(l, _)| is_blank(l.trim_end_matches('\r')));
        // Whether only spaces come before the next tag on its line. If only spaces follow it
        // too, the tag takes the line break with it, so it gets one extra to take.
        let mut at_start = is_blank(before.rsplit('\n').next().unwrap_or(""));
        let mut out = String::new();
        for (tag, text) in parts {
            let mut text = text.to_owned();
            if closes_line && !text.is_empty() {
                text.push('\n');
            }
            out.push_str(&tag.to_tag());
            if at_start && starts_with_silent_line(&text) {
                out.push('\n');
            }
            out.push_str(&text);
            at_start = ends_line(&text);
        }
        out.push_str(&TagKind::EndIf.to_tag());
        out
    }
}

/// Whether the first of several lines is empty, or only holds a block tag that needs the
/// line to itself.
fn starts_with_silent_line(text: &str) -> bool {
    let Some((line, _)) = text.split_once('\n') else {
        return false;
    };
    let line = line.trim();
    line.is_empty()
        || matches!(
            tags(line).as_slice(),
            [Tag { range, kind: TagKind::If(_) }] if *range == (0..line.len())
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::{Date, DateTime};
    use crate::template::{Context, Value, Values};
    use crate::{option_fields, parse_with, settle};

    fn options() -> Vec<Field> {
        option_fields(&[
            "{{ps:toggle label=\"Add a P.S.\"}}".to_owned(),
            "{{b:toggle}}".to_owned(),
            "{{tone:select options=\"A|B|C\"}}".to_owned(),
        ])
    }

    fn texts(src: &str) -> Vec<Texts> {
        placed(&options(), src)
            .into_iter()
            .map(|p| p.texts)
            .collect()
    }

    fn checkbox(on: &str, off: &str) -> Texts {
        Texts::Checkbox {
            on: on.to_owned(),
            off: off.to_owned(),
        }
    }

    fn render(src: &str, ps: bool, b: bool, tone: usize) -> String {
        let values = Values::from([
            ("ps".to_owned(), Value::Toggle(ps)),
            ("b".to_owned(), Value::Toggle(b)),
            ("tone".to_owned(), Value::Choice(tone)),
        ]);
        let ctx = Context {
            now: DateTime::midnight(Date::new(2026, 1, 1).unwrap()),
            clipboard: None,
        };
        parse_with(&options(), src)
            .unwrap()
            .render(&values, &ctx)
            .text
    }

    /// `src` with its first block read and written again.
    fn rewritten(src: &str) -> String {
        let p = placed(&options(), src).remove(0);
        let (before, after) = (&src[..p.range.start], &src[p.range.end..]);
        let block = p.texts.to_block(&p.field, before, after);
        format!("{before}{block}{after}")
    }

    #[test]
    fn reads_checkboxes_and_dropdowns() {
        assert_eq!(texts("{{#if ps}}x{{/if}}"), [checkbox("x", "")]);
        assert_eq!(texts("{{#if ps}}x{{#else}}y{{/if}}"), [checkbox("x", "y")]);
        assert_eq!(texts("{{#if not ps}}x{{/if}}"), [checkbox("", "x")]);
        assert_eq!(
            texts("{{#if tone = \"B\"}}x{{#elif tone = \"A\"}}y{{#else}}z{{/if}}"),
            [Texts::Dropdown {
                choices: vec![("B".into(), "x".into()), ("A".into(), "y".into())],
                other: "z".into(),
            }]
        );
    }

    #[test]
    fn other_blocks_are_conditions() {
        for src in [
            "{{#if ps and b}}x{{/if}}",
            "{{#if ps}}x{{#elif b}}y{{/if}}",
            "{{#if tone <> \"A\"}}x{{/if}}",
            "{{#if tone = \"Z\"}}x{{/if}}",
            "{{#if tone = \"A\"}}x{{#elif tone = \"A\"}}y{{/if}}",
            "{{#if tone = \"A\"}}{{#else}}y{{/if}}",
            "{{#if unknown}}x{{/if}}",
            "{{name}}{{#if name}}x{{/if}}",
            "{{#if ps}}x",
        ] {
            assert!(texts(src).is_empty(), "{src}");
        }
    }

    #[test]
    fn nested_ones_come_after_their_parent() {
        let found = placed(&options(), "{{#if ps}}a{{#if b}}c{{/if}}{{/if}}");
        let names: Vec<_> = found.iter().map(|p| p.field.as_str()).collect();
        assert_eq!(names, ["ps", "b"]);
    }

    #[test]
    fn rewriting_inserts_the_same() {
        for src in [
            "Hi {{#if ps}}there{{/if}}, you",
            "a\n{{#if ps}}\nx\n{{/if}}\nz",
            "a\n{{#if ps}}\n\nx\n{{/if}}\nz",
            "a\n{{#if ps}}\n\nx\n{{/if}}",
            "a\n{{#if ps}}\nx\n\n{{/if}}\nz",
            "a\n{{#if ps}}\nx\n{{#else}}\ny\n{{/if}}\nz",
            "a\n{{#if ps}}\n\nx\n{{#else}}\n\ny\n{{/if}}\nz",
            "a\n{{#if ps}}\n{{#if b}}\nx\n{{/if}}\n{{/if}}\nz",
            "a {{#if ps}}\nx\n{{/if}} z",
            "{{#if tone = \"A\"}}\nx\n{{#elif tone = \"B\"}}\ny\n{{#else}}\nw\n{{/if}}\nz",
        ] {
            let new = rewritten(src);
            for tone in 0..3 {
                for b in [true, false] {
                    assert_eq!(
                        render(&new, true, b, tone),
                        render(src, true, b, tone),
                        "{src:?} became {new:?}"
                    );
                }
            }
            // And from then on it's stable.
            assert_eq!(rewritten(&new), new);
        }
    }

    #[test]
    fn texts_survive_being_written() {
        let samples = ["", "x", "\nx", "x\n", "\n\nx\ny\n\n", "\n", "  \nx"];
        for (before, after) in [
            ("", ""),
            ("a\n", "\nb"),
            ("a ", " b"),
            ("a ", "\nb"),
            ("", "b"),
        ] {
            for on in samples {
                for off in samples {
                    let written = checkbox(on, off);
                    let block = written.to_block("ps", before, after);
                    let src = format!("{before}{block}{after}");
                    assert_eq!(texts(&src), [written], "{src:?}");
                    if !on.is_empty() {
                        let expected = format!("{before}{on}{after}");
                        assert_eq!(render(&src, true, false, 0), expected, "{src:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn an_empty_one_keeps_its_place() {
        let empty = checkbox("", "");
        assert!(empty.is_empty());
        assert_eq!(empty.to_block("ps", "", ""), "{{#if ps}}{{/if}}");
        let empty = Texts::Dropdown {
            choices: vec![("A".into(), String::new())],
            other: String::new(),
        };
        assert_eq!(texts(&empty.to_block("tone", "", "")), [empty]);
    }

    #[test]
    fn settles_definitions_on_the_first_use() {
        let fields = option_fields(&["{{n label=\"Name\"}}".to_owned()]);
        assert_eq!(
            settle("{{n}} {{n label=\"Name\"}} \\{{n}}", &[], &fields),
            "{{n label=\"Name\"}} {{n}} \\{{n}}"
        );
        assert_eq!(settle("{{ n }} {{x}}", &fields, &[]), "{{ n }} {{x}}");
        assert_eq!(settle("{{n label=\"Old\"}}", &fields, &[]), "{{n}}");
        assert_eq!(
            settle("{{n label=\"Old\"}}{{n}}", &[], &fields),
            "{{n label=\"Name\" insert=\"no\"}}{{n}}"
        );
    }
}
