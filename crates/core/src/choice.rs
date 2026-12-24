//! If-blocks as the texts they insert: a dropdown with a text per choice, or optional text,
//! included when a condition holds.
//!
//! The texts read here are what's inserted: line breaks the grammar drops around block tags
//! aren't part of them, and writing a block adds them back where they're needed.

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

/// The texts a dropdown inserts, depending on the choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texts {
    /// The text for each choice that has one.
    pub choices: Vec<(String, String)>,
    /// For the choices without one.
    pub other: String,
}

/// Text that's inserted when a condition holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Optional {
    /// The condition's formula.
    pub condition: String,
    pub text: String,
    /// Inserted when it doesn't hold. Further cases (`{{#elif}}`) are optional text in here.
    pub otherwise: String,
}

/// What an if-block inserts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inserts {
    /// The texts of this dropdown, for at least two of its choices.
    Texts(String, Texts),
    Optional(Optional),
}

/// An if-block where it stands in a snippet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// From the `{{#if}}` to the end of the `{{/if}}`.
    pub range: Range<usize>,
    pub inserts: Inserts,
}

/// Every whole if-block in `src`, in order. One inside another's text comes after it.
/// `options` are fields defined outside `src`.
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
    let mut cases: Vec<(String, String)> = Vec::new();
    let mut otherwise = String::new();
    for pair in marks.windows(2) {
        let text = inner(src, &pair[0].range, &pair[1].range, closes_line);
        match &pair[0].kind {
            TagKind::If(source) | TagKind::ElseIf(source) => cases.push((source.clone(), text)),
            _ => otherwise = text,
        }
    }
    let inserts = match dropdown(fields, &cases, &otherwise) {
        Some((field, texts)) => Inserts::Texts(field, texts),
        None => {
            let mut cases = cases.into_iter();
            let (condition, text) = cases.next()?;
            let rest: Vec<(String, String)> = cases.collect();
            if !rest.is_empty() {
                otherwise = write_block(rest, &otherwise, "", "");
            }
            Inserts::Optional(Optional {
                condition,
                text,
                otherwise,
            })
        }
    };
    Some(Placed {
        range: marks.first()?.range.start..end.range.end,
        inserts,
    })
}

/// The dropdown that alone decides between `cases`, and its texts.
fn dropdown(
    fields: &[&Field],
    cases: &[(String, String)],
    otherwise: &str,
) -> Option<(String, Texts)> {
    // Text for one choice is optional text.
    if cases.len() < 2 {
        return None;
    }
    let mut name = None;
    let mut choices: Vec<(String, String)> = Vec::new();
    for (source, text) in cases {
        let rules = Condition::from_source(source)?.rules;
        let [rule] = <[Rule; 1]>::try_from(rules).ok()?;
        let field = fields.iter().find(|f| f.name == rule.field)?;
        let FieldKind::Select { options, .. } = &field.kind else {
            return None;
        };
        if name.get_or_insert(rule.field.clone()) != &rule.field
            || rule.op != RuleOp::Is
            || !options.contains(&rule.value)
            || choices.iter().any(|(value, _)| *value == rule.value)
            // It inserts nothing on purpose, unlike the other choices.
            || (text.is_empty() && !otherwise.is_empty())
        {
            return None;
        }
        choices.push((rule.value, text.clone()));
    }
    let texts = Texts {
        choices,
        other: otherwise.to_owned(),
    };
    Some((name?, texts))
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
    /// The if-block for the field `name`, to put between `before` and `after`.
    pub fn to_block(&self, name: &str, before: &str, after: &str) -> String {
        let cases = self
            .choices
            .iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(value, text)| {
                let rule = Rule {
                    field: name.to_owned(),
                    op: RuleOp::Is,
                    value: value.clone(),
                };
                let condition = Condition {
                    any: false,
                    rules: vec![rule],
                };
                (condition.to_source(), text.clone())
            })
            .collect();
        write_block(cases, &self.other, before, after)
    }
}

impl Optional {
    /// The if-block, to put between `before` and `after`.
    pub fn to_block(&self, before: &str, after: &str) -> String {
        let case = (self.condition.clone(), self.text.clone());
        write_block(vec![case], &self.otherwise, before, after)
    }
}

/// An if-block with a condition and text for each of `cases`, to put between `before` and
/// `after`.
fn write_block(cases: Vec<(String, String)>, otherwise: &str, before: &str, after: &str) -> String {
    let mut parts: Vec<(TagKind, String)> = Vec::new();
    for (source, text) in cases {
        let tag = if parts.is_empty() {
            TagKind::If(source)
        } else {
            TagKind::ElseIf(source)
        };
        parts.push((tag, text));
    }
    if !otherwise.is_empty() {
        parts.push((TagKind::Else, otherwise.to_owned()));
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
    for (tag, mut text) in parts {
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

    fn inserts(src: &str) -> Vec<Inserts> {
        placed(&options(), src)
            .into_iter()
            .map(|p| p.inserts)
            .collect()
    }

    fn optional(condition: &str, text: &str, otherwise: &str) -> Inserts {
        Inserts::Optional(Optional {
            condition: condition.to_owned(),
            text: text.to_owned(),
            otherwise: otherwise.to_owned(),
        })
    }

    fn tone(a: &str, b: &str, other: &str) -> Inserts {
        let texts = Texts {
            choices: vec![("A".into(), a.into()), ("B".into(), b.into())],
            other: other.into(),
        };
        Inserts::Texts("tone".into(), texts)
    }

    fn write(inserts: &Inserts, before: &str, after: &str) -> String {
        let block = match inserts {
            Inserts::Texts(name, texts) => texts.to_block(name, before, after),
            Inserts::Optional(optional) => optional.to_block(before, after),
        };
        format!("{before}{block}{after}")
    }

    fn render(src: &str, b: bool, tone: usize) -> String {
        let values = Values::from([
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
        write(&p.inserts, before, after)
    }

    #[test]
    fn reads_dropdowns() {
        assert_eq!(
            inserts("{{#if tone = \"A\"}}x{{#elif tone = \"B\"}}y{{#else}}z{{/if}}"),
            [tone("x", "y", "z")]
        );
    }

    #[test]
    fn other_blocks_are_optional_text() {
        for (src, expected) in [
            ("{{#if ps}}x{{/if}}", optional("ps", "x", "")),
            (
                "{{#if not ps}}x{{#else}}y{{/if}}",
                optional("not ps", "x", "y"),
            ),
            (
                "{{#if tone = \"A\"}}x{{/if}}",
                optional("tone = \"A\"", "x", ""),
            ),
            ("{{#if unknown}}x{{/if}}", optional("unknown", "x", "")),
            (
                "{{#if ps}}x{{#elif b}}y{{#else}}z{{/if}}",
                optional("ps", "x", "{{#if b}}y{{#else}}z{{/if}}"),
            ),
        ] {
            assert_eq!(inserts(src), [expected], "{src}");
        }
        for src in [
            "{{#if tone <> \"A\"}}x{{#elif tone = \"B\"}}y{{/if}}",
            "{{#if tone = \"A\"}}x{{#elif tone = \"Z\"}}y{{/if}}",
            "{{#if tone = \"A\"}}x{{#elif tone = \"A\"}}y{{/if}}",
            "{{#if tone = \"A\"}}x{{#elif ps}}y{{/if}}",
            "{{#if tone = \"A\"}}{{#elif tone = \"B\"}}x{{#else}}y{{/if}}",
        ] {
            assert!(matches!(inserts(src)[..], [Inserts::Optional(_)]), "{src}");
        }
        assert!(inserts("{{#if ps}}x").is_empty());
    }

    #[test]
    fn nested_ones_come_after_their_parent() {
        let inner = "{{#if tone = \"A\"}}c{{#elif tone = \"B\"}}d{{/if}}";
        let found = placed(
            &options(),
            &format!("{{{{#if tone = \"A\"}}}}a{inner}{{{{#elif tone = \"B\"}}}}b{{{{/if}}}}"),
        );
        assert_eq!(found.len(), 2);
        assert!(found[0].range.start < found[1].range.start);
        assert!(found[1].range.end < found[0].range.end);
    }

    #[test]
    fn rewriting_inserts_the_same() {
        let tone = "{{#if tone = \"A\"}}";
        let elif = "{{#elif tone = \"B\"}}";
        for src in [
            format!("Hi {tone}there{elif}you{{{{/if}}}}, you"),
            format!("a\n{tone}\nx\n{elif}\ny\n{{{{/if}}}}\nz"),
            format!("a\n{tone}\n\nx\n{elif}\n\ny\n{{{{/if}}}}\nz"),
            format!("a\n{tone}\n\nx\n{elif}\ny\n{{{{/if}}}}"),
            format!("a\n{tone}\nx\n\n{elif}\ny\n\n{{{{/if}}}}\nz"),
            format!("a\n{tone}\n{{{{#if b}}}}\nx\n{{{{/if}}}}\n{elif}\ny\n{{{{/if}}}}\nz"),
            format!("a {tone}\nx\n{elif}\ny\n{{{{/if}}}} z"),
            format!("{tone}\nx\n{elif}\ny\n{{{{#else}}}}\nw\n{{{{/if}}}}\nz"),
            "Hi {{#if b}}there{{/if}}, you".to_owned(),
            "a\n{{#if b}}\nx\n{{/if}}\nz".to_owned(),
            "a\n{{#if b}}\n\nx\n{{/if}}\nz".to_owned(),
            "a\n{{#if b}}\n\nx\n{{/if}}".to_owned(),
            "a\n{{#if b}}\nx\n\n{{/if}}\nz".to_owned(),
            "a\n{{#if b}}\nx\n{{#else}}\ny\n{{/if}}\nz".to_owned(),
            "a\n{{#if b}}\nx\n{{#elif tone = \"A\"}}\ny\n{{/if}}\nz".to_owned(),
            "a\n{{#if b}}\nx\n{{#elif tone = \"A\"}}\ny\n{{#else}}\nw\n{{/if}}\nz".to_owned(),
            "a {{#if b}}x{{#elif tone = \"A\"}}y{{#else}}w{{/if}} z".to_owned(),
            "a\n{{#if b}}\n{{#if tone = \"A\"}}\nx\n{{/if}}\n{{/if}}\nz".to_owned(),
        ] {
            let new = rewritten(&src);
            for tone in 0..2 {
                for b in [true, false] {
                    assert_eq!(
                        render(&new, b, tone),
                        render(&src, b, tone),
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
        let samples = ["x", "\nx", "x\n", "\n\nx\ny\n\n", "\n", "  \nx"];
        for (before, after) in [
            ("", ""),
            ("a\n", "\nb"),
            ("a ", " b"),
            ("a ", "\nb"),
            ("", "b"),
        ] {
            for a in samples {
                for b in samples {
                    for other in ["", "z", "\nz\n"] {
                        let written = tone(a, b, other);
                        let src = write(&written, before, after);
                        assert_eq!(inserts(&src), [written], "{src:?}");
                        let expected = format!("{before}{a}{after}");
                        assert_eq!(render(&src, false, 0), expected, "{src:?}");

                        let written = optional("b", a, other);
                        let src = write(&written, before, after);
                        assert_eq!(inserts(&src), [written], "{src:?}");
                        assert_eq!(render(&src, true, 0), expected, "{src:?}");
                        let written = optional("b", "", b);
                        let src = write(&written, before, after);
                        assert_eq!(inserts(&src), [written], "{src:?}");
                    }
                }
            }
        }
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
