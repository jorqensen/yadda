//! Pure edits of a snippet body for the editor: removing a chip, and working with the parts
//! of an if-block.

use std::ops::Range;

use super::chips;
use snippets_core::{Field, Tag, TagKind, reads, tags_with};

/// The edit that removes the chip at `range`: the range to replace and its replacement.
/// Removing a field's first use moves its definition (label, type, choices) to the next use,
/// so the uses that remain keep their settings.
pub fn removal(body: &str, all: &[Tag], range: &Range<usize>) -> Option<(Range<usize>, String)> {
    let clicked = all.iter().find(|t| t.range == *range)?;
    let TagKind::Field {
        field,
        first_use: true,
        ..
    } = &clicked.kind
    else {
        return Some((range.clone(), String::new()));
    };
    let next = all.iter().find(|t| {
        t.range.start > range.start
            && matches!(&t.kind, TagKind::Field { field: f, .. } if f.name == field.name)
    });
    Some(match next {
        Some(next) => {
            let between = body.get(range.end..next.range.start)?;
            let definition = body.get(range.clone())?;
            (
                range.start..next.range.end,
                format!("{between}{definition}"),
            )
        }
        None => (range.clone(), String::new()),
    })
}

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

impl Block {
    fn contains(&self, index: usize) -> bool {
        self.open == index || self.branches.contains(&index) || self.end == Some(index)
    }

    pub fn has_else(&self, all: &[Tag]) -> bool {
        self.branches
            .iter()
            .any(|&i| matches!(all.get(i).map(|t| &t.kind), Some(TagKind::Else)))
    }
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

/// The block that the tag at `index` is part of.
pub fn block_of(all: &[Tag], index: usize) -> Option<Block> {
    blocks(all).into_iter().find(|b| b.contains(index))
}

/// How deep each tag sits inside if-blocks: an `{{#elif}}`, `{{#else}}` or `{{/if}}` is at
/// its `{{#if}}`'s depth.
pub fn depths(all: &[Tag]) -> Vec<usize> {
    let mut depth = 0usize;
    all.iter()
        .map(|tag| match tag.kind {
            TagKind::If(_) => {
                depth += 1;
                depth - 1
            }
            TagKind::ElseIf(_) | TagKind::Else => depth.saturating_sub(1),
            TagKind::EndIf => {
                depth = depth.saturating_sub(1);
                depth
            }
            _ => depth,
        })
        .collect()
}

/// Removes a block's tags, keeping the text shown when its first condition holds and
/// dropping the other branches.
pub fn remove_block(body: &str, all: &[Tag], block: &Block) -> Option<(Range<usize>, String)> {
    let open = &all.get(block.open)?.range;
    let end = &all.get(block.end?)?.range;
    let first_end = match block.branches.first() {
        Some(&i) => all.get(i)?.range.start,
        None => end.start,
    };
    let kept = body.get(open.end..first_end)?;
    Some((open.start..end.end, kept.to_owned()))
}

/// Where to add a branch to a block, and its tag: an "otherwise if" goes before the
/// `{{#else}}` (or the end), an "otherwise" before the end. `None` if the block already has
/// an `{{#else}}` and one is asked for, or has no end.
pub fn add_branch(all: &[Tag], block: &Block, otherwise: bool) -> Option<(usize, String)> {
    let end = all.get(block.end?)?.range.start;
    if otherwise {
        return (!block.has_else(all)).then(|| (end, TagKind::Else.to_tag()));
    }
    let before = block
        .branches
        .iter()
        .find(|&&i| matches!(all.get(i).map(|t| &t.kind), Some(TagKind::Else)))
        .and_then(|&i| all.get(i))
        .map_or(end, |t| t.range.start);
    Some((before, TagKind::ElseIf("yes".to_owned()).to_tag()))
}

/// The range of `selection` to make optional: without line breaks at its ends, so the
/// marks stay on the lines of the text itself.
pub fn trim_selection(body: &str, selection: Range<usize>) -> Range<usize> {
    let Some(text) = body.get(selection.clone()) else {
        return selection;
    };
    let is_break = |c: char| c == '\n' || c == '\r';
    let trimmed = text.trim_matches(is_break);
    if trimmed.is_empty() {
        return selection;
    }
    let start = selection.start + (text.len() - text.trim_start_matches(is_break).len());
    start..start + trimmed.len()
}

/// Block tags that lost their counterpart, in order: an `{{/if}}` without its `{{#if}}`, or
/// the other way around.
pub fn orphans(all: &[Tag]) -> Vec<Range<usize>> {
    let whole: Vec<Block> = blocks(all)
        .into_iter()
        .filter(|b| b.end.is_some())
        .collect();
    all.iter()
        .enumerate()
        .filter(|(i, t)| is_block_tag(t) && !whole.iter().any(|b| b.contains(*i)))
        .map(|(_, t)| t.range.clone())
        .collect()
}

pub fn is_block_tag(tag: &Tag) -> bool {
    matches!(
        tag.kind,
        TagKind::If(_) | TagKind::ElseIf(_) | TagKind::Else | TagKind::EndIf
    )
}

/// A one-line summary of `range`, with tags as their labels.
pub fn excerpt(body: &str, all: &[Tag], fields: &[Field], range: Range<usize>) -> String {
    let mut out = String::new();
    let mut at = range.start;
    for tag in all
        .iter()
        .filter(|t| t.range.start >= range.start && t.range.end <= range.end)
    {
        out.push_str(body.get(at..tag.range.start).unwrap_or(""));
        if !chips::is_silent(&tag.kind) {
            out.push_str(&chips::label(&tag.kind, fields));
        }
        at = tag.range.end;
    }
    out.push_str(body.get(at..range.end).unwrap_or(""));
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `range` holds only whole if-blocks, so it can be wrapped in another one.
pub fn is_balanced(all: &[Tag], range: &Range<usize>) -> bool {
    let mut depth = 0usize;
    for tag in all
        .iter()
        .filter(|t| t.range.start >= range.start && t.range.end <= range.end)
    {
        match tag.kind {
            TagKind::If(_) => depth += 1,
            TagKind::ElseIf(_) | TagKind::Else if depth == 0 => return false,
            TagKind::EndIf if depth == 0 => return false,
            TagKind::EndIf => depth -= 1,
            _ => {}
        }
    }
    depth == 0
}

/// `body` without the option `name`: conditions on it go but keep their text, and so do
/// places that insert its answer. An "otherwise if" on it goes with its text. Formulas
/// that read it are left, and show as broken.
pub fn without_option(options: &[Field], body: &str, name: &str) -> String {
    let mut out = body.to_owned();
    loop {
        let all = tags_with(options, &out);
        let edit = all.iter().enumerate().find_map(|(i, tag)| match &tag.kind {
            TagKind::If(source) if reads(source, name) => Some(
                block_of(&all, i)
                    .and_then(|b| remove_block(&out, &all, &b))
                    .unwrap_or_else(|| (tag.range.clone(), String::new())),
            ),
            TagKind::ElseIf(source) if reads(source, name) => {
                let next = block_of(&all, i).and_then(|b| {
                    let next = b.branches.iter().copied().find(|&j| j > i).or(b.end)?;
                    all.get(next).map(|t| t.range.start)
                });
                let end = next.unwrap_or(tag.range.end);
                Some((tag.range.start..end, String::new()))
            }
            TagKind::Field { field, .. } if field.name == name => {
                Some((tag.range.clone(), String::new()))
            }
            _ => None,
        });
        // Each round removes at least one tag, so this ends.
        match edit {
            Some((range, text)) => out.replace_range(range, &text),
            None => return out,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snippets_core::tags;

    fn remove(body: &str, nth: usize) -> String {
        let all = tags(body);
        let (range, text) = removal(body, &all, &all[nth].range).unwrap();
        let mut out = body.to_owned();
        out.replace_range(range, &text);
        out
    }

    fn apply(body: &str, edit: (Range<usize>, String)) -> String {
        let mut out = body.to_owned();
        out.replace_range(edit.0, &edit.1);
        out
    }

    #[test]
    fn removes_a_chip() {
        assert_eq!(remove("a {{x}} b {{@date}}", 1), "a {{x}} b ");
        assert_eq!(remove("a {{x}} b", 0), "a  b");
    }

    #[test]
    fn keeps_a_reused_field_defined() {
        let body = "{{n label=\"Name\"}} and {{n}} and {{n}}";
        assert_eq!(remove(body, 0), " and {{n label=\"Name\"}} and {{n}}");
        assert_eq!(remove(body, 1), "{{n label=\"Name\"}} and  and {{n}}");
    }

    const NESTED: &str = "{{t:toggle}}{{#if t}}a{{#if t}}b{{#else}}c{{/if}}{{#elif not t}}d{{/if}}";

    #[test]
    fn finds_blocks_by_nesting() {
        let all = tags(NESTED);
        let outer = Block {
            open: 1,
            branches: vec![5],
            end: Some(6),
        };
        let inner = Block {
            open: 2,
            branches: vec![3],
            end: Some(4),
        };
        assert_eq!(blocks(&all), [outer.clone(), inner.clone()]);
        assert_eq!(block_of(&all, 6), Some(outer));
        assert_eq!(block_of(&all, 3), Some(inner));
        assert_eq!(block_of(&all, 0), None);
        assert_eq!(depths(&all), [0, 0, 1, 1, 1, 0, 0]);
    }

    #[test]
    fn removes_a_block_keeping_its_first_branch() {
        let all = tags(NESTED);
        let outer = block_of(&all, 1).unwrap();
        assert_eq!(
            apply(NESTED, remove_block(NESTED, &all, &outer).unwrap()),
            "{{t:toggle}}a{{#if t}}b{{#else}}c{{/if}}"
        );
        let inner = block_of(&all, 2).unwrap();
        assert_eq!(
            apply(NESTED, remove_block(NESTED, &all, &inner).unwrap()),
            "{{t:toggle}}{{#if t}}ab{{#elif not t}}d{{/if}}"
        );
    }

    #[test]
    fn adds_branches() {
        let body = "{{t:toggle}}{{#if t}}a{{#else}}b{{/if}}";
        let all = tags(body);
        let block = block_of(&all, 1).unwrap();
        assert_eq!(add_branch(&all, &block, true), None);
        let (at, tag) = add_branch(&all, &block, false).unwrap();
        let mut out = body.to_owned();
        out.insert_str(at, &tag);
        assert_eq!(out, "{{t:toggle}}{{#if t}}a{{#elif yes}}{{#else}}b{{/if}}");

        let body = "{{t:toggle}}{{#if t}}a{{/if}}";
        let all = tags(body);
        let block = block_of(&all, 1).unwrap();
        let (at, tag) = add_branch(&all, &block, true).unwrap();
        let mut out = body.to_owned();
        out.insert_str(at, &tag);
        assert_eq!(out, "{{t:toggle}}{{#if t}}a{{#else}}{{/if}}");
    }

    #[test]
    fn finds_tags_that_lost_their_counterpart() {
        let found = |body: &str| -> Vec<String> {
            orphans(&tags(body))
                .into_iter()
                .map(|r| body[r].to_owned())
                .collect()
        };
        assert!(found("{{#if x}}a{{#else}}b{{/if}}").is_empty());
        assert_eq!(found("a{{/if}}"), ["{{/if}}"]);
        assert_eq!(found("a{{#else}}b{{/if}}"), ["{{#else}}", "{{/if}}"]);
        assert_eq!(found("{{#if x}}a{{#if y}}b{{/if}}"), ["{{#if x}}"]);
    }

    #[test]
    fn excerpts_read_as_text() {
        let body = "a\n{{n label=\"Name\"}} {{#if n}}b{{/if}}";
        let all = tags(body);
        let fields = chips::fields(&[], &all);
        assert_eq!(excerpt(body, &all, &fields, 0..body.len()), "a Name b");
    }

    #[test]
    fn only_whole_blocks_can_be_wrapped() {
        let body = "1{{#if x}}2{{#else}}3{{/if}}4";
        let all = tags(body);
        let at = |s: &str| body.find(s).unwrap();
        assert!(is_balanced(&all, &(0..body.len())));
        assert!(is_balanced(&all, &(at("2")..at("2") + 1)));
        assert!(!is_balanced(&all, &(0..at("2"))));
        assert!(!is_balanced(&all, &(at("2")..at("3"))));
        assert!(!is_balanced(&all, &(at("3")..body.len())));
    }

    #[test]
    fn trims_line_breaks_off_a_selection() {
        let body = "a\nP.S. b\n\nc";
        assert_eq!(&body[trim_selection(body, 1..10)], "P.S. b");
        assert_eq!(trim_selection(body, 0..1), 0..1);
        assert_eq!(trim_selection(body, 8..10), 8..10);
        assert_eq!(trim_selection(body, 3..3), 3..3);
    }

    #[test]
    fn removes_an_option_keeping_its_text() {
        let options = snippets_core::option_fields(&[
            "{{o:toggle}}".to_owned(),
            "{{t:select options=\"A|B\"}}".to_owned(),
        ]);
        assert_eq!(
            without_option(
                &options,
                "a {{#if o}}b{{#if o}}c{{/if}}{{/if}} {{#if t}}d{{/if}}",
                "o"
            ),
            "a bc {{#if t}}d{{/if}}"
        );
        assert_eq!(
            without_option(
                &options,
                "{{#if o}}a{{#elif t}}b{{#else}}c{{/if}}{{t}}",
                "t"
            ),
            "{{#if o}}a{{#else}}c{{/if}}"
        );
    }
}
