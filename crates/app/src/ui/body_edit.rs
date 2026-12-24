//! Pure edits of a snippet body for the editor: packing a field with its texts into one
//! chip, keeping fields defined, and working with the parts of a condition.

use std::cmp::Reverse;
use std::ops::Range;

use super::chips;
use snippets_core::expr::{Condition, Expr, Rule, RuleOp};
use snippets_core::{
    Block, Field, FieldKind, Inserts, Optional, Tag, TagKind, blocks, defines_field, placed, reads,
    tags_with,
};

/// A chip can't hold line breaks or tabs, so inside one the editor's text has these
/// (private use) characters instead.
const PACKED: [(char, char); 2] = [('\n', '\u{10F00A}'), ('\t', '\u{10F009}')];
/// Stands for a removed choice in a condition, until its text is dropped.
const REMOVED: &str = "\u{10F0FF}";

/// The snippet's own text, from the editor's.
pub fn unpack(text: &str) -> String {
    PACKED.iter().fold(text.to_owned(), |s, (plain, packed)| {
        s.replace(*packed, &plain.to_string())
    })
}

/// The editor's text for `body`: every if-block on one line, to show as one chip. Also gives where `at` in `body` is in it; inside a chip, that's its end.
pub fn pack(options: &[Field], body: &str, at: usize) -> (String, usize) {
    let mut out = String::with_capacity(body.len());
    let mut copied = 0;
    let mut place = None;
    for range in outermost(options, body) {
        if place.is_none() && at <= range.start {
            place = Some(out.len() + at - copied);
        }
        out.push_str(&body[copied..range.start]);
        for c in body[range.clone()].chars().filter(|c| *c != '\r') {
            out.push(PACKED.iter().find(|(p, _)| *p == c).map_or(c, |(_, p)| *p));
        }
        copied = range.end;
        if place.is_none() && at <= range.end {
            place = Some(out.len());
        }
    }
    let place = place.unwrap_or(out.len() + at.saturating_sub(copied));
    out.push_str(&body[copied..]);
    (out, place)
}

/// Where the if-blocks are that aren't inside another's.
pub fn outermost(options: &[Field], text: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for p in placed(options, text) {
        if out.last().is_none_or(|last| p.range.start >= last.end) {
            out.push(p.range);
        }
    }
    out
}

/// Every tag, and every whole if-block, in order: what a panel can edit. It doesn't depend on
/// the options, so places can be compared across a change of them.
pub fn items(text: &str) -> Vec<Range<usize>> {
    let all = tags_with(&[], text);
    let whole = blocks(&all)
        .into_iter()
        .filter_map(|b| Some(all.get(b.open)?.range.start..all.get(b.end?)?.range.end));
    let mut out: Vec<Range<usize>> = all.iter().map(|t| t.range.clone()).chain(whole).collect();
    out.sort_by_key(|r| (r.start, Reverse(r.end)));
    out
}

/// The one edit that turns `old` into `new`: the range to replace and its replacement. It
/// never starts or ends inside one of `chips` (ranges in `old`).
pub fn difference<'a>(
    old: &str,
    new: &'a str,
    chips: impl Iterator<Item = Range<usize>>,
) -> Option<(Range<usize>, &'a str)> {
    if old == new {
        return None;
    }
    let same = |a: &str, b: &str, back: bool| -> usize {
        let count = |pairs: &mut dyn Iterator<Item = (char, char)>| {
            pairs
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a.len_utf8())
                .sum()
        };
        if back {
            count(&mut a.chars().rev().zip(b.chars().rev()))
        } else {
            count(&mut a.chars().zip(b.chars()))
        }
    };
    let mut start = same(old, new, false);
    let mut end = old.len() - same(&old[start..], &new[start..], true);
    for chip in chips {
        if chip.start < start && start < chip.end {
            start = chip.start;
        }
        if chip.start < end && end < chip.end {
            end = chip.end;
        }
    }
    let new_end = new.len() - (old.len() - end);
    Some((start..end, &new[start..new_end]))
}

/// The fields `text` uses without `options`, each with whether it's defined there: not just
/// used as `{{name}}` or `{{name case=upper}}`.
pub fn definitions(text: &str) -> Vec<(Field, bool)> {
    tags_with(&[], text)
        .into_iter()
        .filter_map(|t| match t.kind {
            TagKind::Field {
                field,
                first_use: true,
                ..
            } => {
                let defined = defines_field(&text[t.range.clone()]);
                Some((field, defined))
            }
            _ => None,
        })
        .collect()
}

/// The fields that `texts` use without defining them, and that aren't in `options` either.
pub fn undefined(options: &[Field], texts: &[String]) -> Vec<String> {
    let mut known: Vec<String> = options.iter().map(|o| o.name.clone()).collect();
    let mut used: Vec<String> = Vec::new();
    for text in texts {
        for (field, defined) in definitions(text) {
            let names = if defined { &mut known } else { &mut used };
            names.push(field.name);
        }
        for tag in tags_with(&[], text) {
            if let TagKind::If(s) | TagKind::ElseIf(s) | TagKind::Formula(s) = &tag.kind
                && let Ok(formula) = Expr::parse(s)
            {
                used.extend(formula.variables().iter().map(|(n, _)| (*n).to_owned()));
            }
        }
    }
    used.sort();
    used.dedup();
    used.retain(|n| !known.contains(n));
    used
}

/// `text` for when `name` becomes an option: without a tag that defines it but inserts
/// nothing.
pub fn without_silent_definition(text: &str, name: &str) -> String {
    let mut out = text.to_owned();
    let tag = tags_with(&[], text).into_iter().find(|t| {
        matches!(&t.kind, TagKind::Field { field, first_use: true, .. } if field.name == name)
            && chips::is_silent(&t.kind)
    });
    if let Some(tag) = tag {
        out.replace_range(tag.range, "");
    }
    out
}

/// `text` with the choices of the field `name` renamed (`Some`) or removed (`None`) in every
/// condition on them. The texts of removed ones stay until [`drop_removed`], so the tags
/// stay as many.
pub fn rename_choices(text: &str, name: &str, changes: &[(String, Option<String>)]) -> String {
    let mut out = text.to_owned();
    for tag in tags_with(&[], text).into_iter().rev() {
        let (TagKind::If(source) | TagKind::ElseIf(source)) = &tag.kind else {
            continue;
        };
        let Some(mut condition) = Condition::from_source(source) else {
            continue;
        };
        let single = condition.rules.len() == 1;
        let mut changed = false;
        for rule in &mut condition.rules {
            if rule.field != name || !rule.op.takes_value() {
                continue;
            }
            match changes.iter().find(|(old, _)| *old == rule.value) {
                Some((_, Some(new))) => rule.value = new.clone(),
                Some((_, None)) if single && rule.op == RuleOp::Is => {
                    rule.value = REMOVED.to_owned()
                }
                _ => continue,
            }
            changed = true;
        }
        if changed {
            let source = condition.to_source();
            let tag_text = match tag.kind {
                TagKind::If(_) => TagKind::If(source),
                _ => TagKind::ElseIf(source),
            };
            out.replace_range(tag.range, &tag_text.to_tag());
        }
    }
    out
}

/// Drops the texts of choices that [`rename_choices`] removed.
pub fn drop_removed(text: &str) -> String {
    let mut out = text.to_owned();
    while let Some((range, replacement)) = first_removed(&out) {
        out.replace_range(range, &replacement);
    }
    out
}

fn first_removed(text: &str) -> Option<(Range<usize>, String)> {
    let all = tags_with(&[], text);
    let i = all.iter().position(
        |t| matches!(&t.kind, TagKind::If(s) | TagKind::ElseIf(s) if s.contains(REMOVED)),
    )?;
    let start = all[i].range.start;
    let next = block_of(&all, i).and_then(|b| {
        let next = b.branches.iter().copied().find(|&j| j > i).or(b.end)?;
        Some((all.get(next)?, all.get(b.end?)?))
    });
    let Some((next, end)) = next else {
        return Some((all[i].range.clone(), String::new()));
    };
    if matches!(all[i].kind, TagKind::ElseIf(_)) {
        return Some((start..next.range.start, String::new()));
    }
    Some(match &next.kind {
        TagKind::ElseIf(source) => (start..next.range.end, TagKind::If(source.clone()).to_tag()),
        // Only the text for every other choice is left.
        TagKind::Else => (
            start..end.range.end,
            text[next.range.end..end.range.start].to_owned(),
        ),
        _ => (start..end.range.end, String::new()),
    })
}

fn contains(block: &Block, index: usize) -> bool {
    block.open == index || block.branches.contains(&index) || block.end == Some(index)
}

/// The block that the tag at `index` is part of.
pub fn block_of(all: &[Tag], index: usize) -> Option<Block> {
    blocks(all).into_iter().find(|b| contains(b, index))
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
        .filter(|(i, t)| is_block_tag(t) && !whole.iter().any(|b| contains(b, *i)))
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
pub fn excerpt(body: &str, all: &[Tag], range: Range<usize>) -> String {
    let mut out = String::new();
    let mut at = range.start;
    for tag in all
        .iter()
        .filter(|t| t.range.start >= range.start && t.range.end <= range.end)
    {
        out.push_str(body.get(at..tag.range.start).unwrap_or(""));
        if !chips::is_silent(&tag.kind) {
            out.push_str(&chips::label(&tag.kind));
        }
        at = tag.range.end;
    }
    out.push_str(body.get(at..range.end).unwrap_or(""));
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `text` holds no conditions or formulas: what a text that's inserted only
/// sometimes can hold in the editor, so they're never inside each other.
pub fn is_plain(text: &str) -> bool {
    !tags_with(&[], text)
        .iter()
        .any(|t| is_block_tag(t) || matches!(t.kind, TagKind::Formula(_)))
}

/// Whether the editor has settings for an if-block: optional text that one answer among
/// `fields` decides about, or a dropdown's texts. Any other is edited as source.
pub fn is_simple(inserts: &Inserts, fields: &[Field]) -> bool {
    match inserts {
        Inserts::Texts(_, texts) => {
            texts.choices.iter().all(|(_, text)| is_plain(text)) && is_plain(&texts.other)
        }
        Inserts::Optional(optional) => {
            rule_of(optional, fields).is_some()
                && is_plain(&optional.text)
                && is_plain(&optional.otherwise)
        }
    }
}

/// The one answer that decides about optional text, if the editor can offer it.
pub fn rule_of(optional: &Optional, fields: &[Field]) -> Option<Rule> {
    let rules = Condition::from_source(&optional.condition)?.rules;
    let [rule] = <[Rule; 1]>::try_from(rules).ok()?;
    let field = fields.iter().find(|f| f.name == rule.field)?;
    let known = match &field.kind {
        FieldKind::Select { options, .. } | FieldKind::Multi { options, .. } => {
            !rule.op.takes_value() || options.contains(&rule.value)
        }
        _ => true,
    };
    (known && RuleOp::for_field(&field.kind).contains(&rule.op)).then_some(rule)
}

/// The checkbox among `options` that decides about optional text by being ticked.
pub fn checkbox_of<'a>(optional: &Optional, options: &'a [Field]) -> Option<&'a Field> {
    let rule = rule_of(optional, options).filter(|r| r.op == RuleOp::IsOn)?;
    options.iter().find(|f| f.name == rule.field)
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

    fn apply(body: &str, edit: (Range<usize>, String)) -> String {
        let mut out = body.to_owned();
        out.replace_range(edit.0, &edit.1);
        out
    }

    fn options() -> Vec<Field> {
        snippets_core::option_fields(&[
            "{{o:toggle}}".to_owned(),
            "{{t:select options=\"A|B|C\"}}".to_owned(),
        ])
    }

    #[test]
    fn packs_fields_with_texts_onto_one_line() {
        let body = "a\n{{#if t = \"A\"}}b\n\t{{#if o}}\nc{{/if}}{{#elif t = \"B\"}}x{{/if}}\nd \ne";
        let (packed, at) = pack(&options(), body, body.len() - 1);
        assert_eq!(unpack(&packed), body);
        assert_eq!(packed.matches('\n').count(), 3);
        assert_eq!(at, packed.len() - 1);
        let chip = outermost(&options(), &packed).remove(0);
        assert!(!packed[chip.clone()].contains(['\n', '\t']));
        // The same place before the chip; its end from inside it.
        assert_eq!(pack(&options(), body, 1).1, 1);
        assert_eq!(pack(&options(), body, 15).1, chip.end);
        assert_eq!(pack(&options(), "ab", 1), ("ab".to_owned(), 1));
    }

    #[test]
    fn finds_the_smallest_edit_around_chips() {
        let edit = |old: &str, new: &str, chips: &[Range<usize>]| {
            let (range, text) = difference(old, new, chips.iter().cloned()).unwrap();
            let mut out = old.to_owned();
            out.replace_range(range.clone(), text);
            assert_eq!(out, new);
            range
        };
        assert_eq!(edit("abcd", "abXd", &[]), 2..3);
        assert_eq!(edit("aa", "aaa", &[]), 2..2);
        assert_eq!(edit("aæb", "aøb", &[]), 1..3);
        assert_eq!(
            edit("ab[cd]e", "ab[cX]e", &[Range { start: 2, end: 6 }]),
            2..6
        );
        assert_eq!(
            edit("ab[cd]e", "ab[cXd]e", &[Range { start: 2, end: 6 }]),
            2..6
        );
        assert!(difference("a", "a", std::iter::empty()).is_none());
    }

    #[test]
    fn renames_and_removes_choices_everywhere() {
        let change = |body: &str, changes: &[(&str, Option<&str>)]| {
            let changes: Vec<_> = changes
                .iter()
                .map(|(a, b)| ((*a).to_owned(), b.map(str::to_owned)))
                .collect();
            drop_removed(&rename_choices(body, "t", &changes))
        };
        let body = "{{#if t = \"A\"}}a{{#elif t = \"B\"}}b{{#else}}c{{/if}}";
        assert_eq!(
            change(body, &[("A", Some("B")), ("B", Some("A"))]),
            "{{#if t = \"B\"}}a{{#elif t = \"A\"}}b{{#else}}c{{/if}}"
        );
        assert_eq!(
            change(body, &[("A", None)]),
            "{{#if t = \"B\"}}b{{#else}}c{{/if}}"
        );
        assert_eq!(
            change(body, &[("B", None)]),
            "{{#if t = \"A\"}}a{{#else}}c{{/if}}"
        );
        assert_eq!(change(body, &[("A", None), ("B", None)]), "c");
        assert_eq!(change("{{#if t = \"A\"}}a{{/if}}b", &[("A", None)]), "b");
        // Other fields and combined conditions aren't dropped.
        let other = "{{#if x = \"A\"}}a{{/if}}{{#if t = \"A\" and o}}b{{/if}}";
        assert_eq!(change(other, &[("A", None)]), other);
    }

    #[test]
    fn tells_definitions_from_uses() {
        let found: Vec<_> = definitions("{{a}} {{b label=\"B\"}} {{b}} {{ c }}")
            .into_iter()
            .map(|(f, defined)| (f.name, defined))
            .collect();
        let expected = [("a", false), ("b", true), ("c", false)];
        assert_eq!(found, expected.map(|(n, d)| (n.to_owned(), d)));
        assert_eq!(
            without_silent_definition("a{{x insert=no}}{{x}}", "x"),
            "a{{x}}"
        );
        assert_eq!(
            without_silent_definition("a{{x label=\"X\"}}", "x"),
            "a{{x label=\"X\"}}"
        );
    }

    #[test]
    fn finds_undefined_fields() {
        let texts = [
            "{{#if o and x}}{{b label=\"B\"}}{{c}}{{/if}}".to_owned(),
            "{{#if b}}{{= len(x) & d}}{{/if}}".to_owned(),
        ];
        assert_eq!(undefined(&options(), &texts), ["c", "d", "x"]);
        assert!(undefined(&[], &["plain {{@date}}".to_owned()]).is_empty());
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
        assert_eq!(excerpt(body, &all, 0..body.len()), "a Name b");
    }

    #[test]
    fn tells_simple_blocks_from_advanced_ones() {
        let options = snippets_core::option_fields(&[
            "{{ps:toggle}}".to_owned(),
            "{{t:select options=\"A|B\"}}".to_owned(),
        ]);
        let simple = |body: &str| {
            let fields = chips::fields(&options, &tags_with(&options, body));
            is_simple(&placed(&options, body)[0].inserts, &fields)
        };
        assert!(simple("{{#if ps}}a {{name}} {{@date}}{{#else}}b{{/if}}"));
        assert!(simple(
            "{{#if t = \"A\"}}a{{#elif t = \"B\"}}{{x}}{{#else}}c{{/if}}"
        ));
        for body in [
            "{{#if not ps}}a{{/if}}",
            "{{#if t = \"A\"}}a{{/if}}",
            "{{#if not isempty(phone)}}Call {{phone}}{{/if}}",
        ] {
            assert!(simple(body), "{body}");
        }
        for body in [
            "{{#if t = \"gone\"}}a{{/if}}",
            "{{#if len(phone) > 2}}{{phone}}{{/if}}",
            "{{#if ps and t = \"A\"}}a{{/if}}",
            "{{#if ps}}{{= upper(\"a\")}}{{/if}}",
            "{{#if ps}}a{{#else}}{{#if t = \"A\"}}b{{/if}}{{/if}}",
        ] {
            assert!(!simple(body), "{body}");
        }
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
