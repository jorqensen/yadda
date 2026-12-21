//! Pure edits of a snippet body for the editor: removing a chip, and working with the parts
//! of an if-block.

use std::ops::Range;

use snippets_core::{Tag, TagKind};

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
}
