//! Which `{{#if}}`, `{{#elif}}`, `{{#else}}` and `{{/if}}` belong together.

use crate::template::{Tag, TagKind};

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
