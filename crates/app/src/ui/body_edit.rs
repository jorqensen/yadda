//! Pure edits of a snippet body for the editor: keeping fields defined, renaming them,
//! folding a condition into one pill, and working with its texts.

use std::ops::Range;

use super::chips;
use yadda_core::expr::{Condition, Expr, Rule, RuleOp};
use yadda_core::{Block, Field, FieldKind, Tag, TagKind, blocks, defines_field, reads, tags_with};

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

/// Where the tag number `at` of `old` is in `new`, by number. `None` if it was removed.
pub fn moved_tag(old: &str, was: &[Tag], new: &str, is: &[Tag], at: usize) -> Option<usize> {
    let same = |(a, b): &(&Tag, &Tag)| old[a.range.clone()] == new[b.range.clone()];
    let before = was.iter().zip(is).take_while(same).count();
    let left = was.len().min(is.len()) - before;
    let pairs = was.iter().rev().zip(is.iter().rev()).take(left);
    let after = pairs.take_while(same).count();
    if at < before || was.len() == is.len() {
        Some(at)
    } else if at >= was.len() - after {
        Some(at + is.len() - was.len())
    } else {
        None
    }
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

/// The fields that `text` uses without defining them, and that aren't in `options` either.
pub fn undefined(options: &[Field], text: &str) -> Vec<String> {
    let mut known: Vec<String> = options.iter().map(|o| o.name.clone()).collect();
    let mut used: Vec<String> = Vec::new();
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

/// `text` with every rule of its conditions changed by `change`, which says whether it did.
fn edit_rules(text: &str, change: impl Fn(&mut Rule) -> bool) -> String {
    let mut out = text.to_owned();
    for tag in tags_with(&[], text).into_iter().rev() {
        let (TagKind::If(source) | TagKind::ElseIf(source)) = &tag.kind else {
            continue;
        };
        let Some(mut condition) = Condition::from_source(source) else {
            continue;
        };
        let mut changed = false;
        for rule in &mut condition.rules {
            changed |= change(rule);
        }
        if changed {
            let source = condition.to_source();
            let new = match tag.kind {
                TagKind::If(_) => TagKind::If(source),
                _ => TagKind::ElseIf(source),
            };
            out.replace_range(tag.range, &new.to_tag());
        }
    }
    out
}

/// `text` with the choices of the field `name` renamed, from the first to the second, in every
/// condition on them.
pub fn rename_choices(text: &str, name: &str, renames: &[(String, String)]) -> String {
    edit_rules(text, |rule| {
        if rule.field != name || !rule.op.takes_value() {
            return false;
        }
        let new = renames.iter().find(|(old, _)| *old == rule.value);
        if let Some((_, new)) = new {
            rule.value = new.clone();
        }
        new.is_some()
    })
}

/// The choices of the field `name` that a condition in `text` depends on.
pub fn used_choices(text: &str, name: &str) -> Vec<String> {
    tags_with(&[], text)
        .iter()
        .filter_map(|t| match &t.kind {
            TagKind::If(source) | TagKind::ElseIf(source) => Condition::from_source(source),
            _ => None,
        })
        .flat_map(|condition| condition.rules)
        .filter(|rule| rule.field == name && rule.op.takes_value())
        .map(|rule| rule.value)
        .collect()
}

/// `text` with the field `old` called `new`, where it's used and in conditions.
pub fn rename_field(text: &str, old: &str, new: &str) -> String {
    let mut out = text.to_owned();
    for tag in tags_with(&[], text).into_iter().rev() {
        if let TagKind::Field { field, .. } = &tag.kind
            && field.name == old
        {
            let start = tag.range.start + 2;
            let inside = &text[start..tag.range.end];
            let start = start + inside.len() - inside.trim_start().len();
            out.replace_range(start..start + old.len(), new);
        }
    }
    edit_rules(&out, |rule| {
        let is_it = rule.field == old;
        if is_it {
            rule.field = new.to_owned();
        }
        is_it
    })
}

/// The one rule a condition consists of, if the editor has settings for it: something that can
/// be asked about one of `fields`. Any other is edited as its formula.
pub fn simple_rule(source: &str, fields: &[Field]) -> Option<Rule> {
    let rules = Condition::from_source(source)?.rules;
    let [rule] = <[Rule; 1]>::try_from(rules).ok()?;
    let kind = &fields.iter().find(|f| f.name == rule.field)?.kind;
    if !RuleOp::for_field(kind).contains(&rule.op) {
        return None;
    }
    let known = match kind {
        FieldKind::Select { options, .. } | FieldKind::Multi { options, .. } => {
            !rule.op.takes_value() || options.contains(&rule.value)
        }
        _ => true,
    };
    known.then_some(rule)
}

/// The condition that's just `rule`.
pub fn condition(rule: Rule) -> String {
    Condition {
        any: false,
        rules: vec![rule],
    }
    .to_source()
}

/// The first thing to ask about a field: whether it's ticked, filled in, or its first choice.
pub fn first_rule(field: &Field) -> Option<Rule> {
    let op = *RuleOp::for_field(&field.kind).first()?;
    let value = match &field.kind {
        FieldKind::Select { options, .. } | FieldKind::Multi { options, .. } => {
            options.first()?.clone()
        }
        _ => String::new(),
    };
    Some(Rule {
        field: field.name.clone(),
        op,
        value,
    })
}

/// Whether the editor has settings for everything in `body`: no formulas, conditions that
/// depend on one field each, and none inside another.
pub fn is_simple(options: &[Field], body: &str) -> bool {
    let all = tags_with(options, body);
    let fields = chips::fields(options, &all);
    all.iter()
        .zip(depths(&all))
        .all(|(tag, depth)| match &tag.kind {
            TagKind::If(source) => depth == 0 && simple_rule(source, &fields).is_some(),
            TagKind::ElseIf(source) => simple_rule(source, &fields).is_some(),
            TagKind::Formula(_) => false,
            _ => true,
        })
}

/// Whether text at `range` can be made to depend on something: it has no condition in it, and
/// isn't in the text of one.
pub fn can_depend(all: &[Tag], range: &Range<usize>) -> bool {
    !all.iter()
        .any(|t| is_block_tag(t) && t.range.start < range.end && range.start < t.range.end)
        && !blocks(all).iter().any(|b| {
            let end = b.end.and_then(|end| all.get(end));
            all.get(b.open).is_some_and(|open| {
                open.range.end <= range.end && end.is_none_or(|end| range.start <= end.range.start)
            })
        })
}

/// The line that `range` is on, with its line break, if nothing else is on it.
fn own_line(text: &str, range: &Range<usize>) -> Option<Range<usize>> {
    let start = text[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let end = text[range.end..]
        .find('\n')
        .map_or(text.len(), |i| range.end + i + 1);
    let is_blank = |s: &str| s.trim().is_empty();
    (is_blank(&text[start..range.start]) && is_blank(&text[range.end..end])).then_some(start..end)
}

/// A condition taken apart: its tags, and the texts it picks from as they're inserted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    /// All of it, `{{#if}}` to `{{/if}}`.
    pub range: Range<usize>,
    /// Where each tag is, except the `{{/if}}`.
    pub marks: Vec<Range<usize>>,
    /// Where each of those tags' text is.
    pub spots: Vec<Range<usize>>,
    /// Those tags, and their texts.
    pub sources: Vec<String>,
    pub texts: Vec<String>,
    /// Nothing else is on its lines.
    pub own_lines: bool,
    /// Its tags have lines of their own.
    tag_lines: bool,
}

impl Parts {
    pub fn of(text: &str, all: &[Tag], block: &Block) -> Option<Self> {
        let marks: Vec<Range<usize>> = std::iter::once(block.open)
            .chain(block.branches.iter().copied())
            .chain([block.end?])
            .map(|i| all.get(i).map(|t| t.range.clone()))
            .collect::<Option<_>>()?;
        let spots: Vec<Range<usize>> = marks
            .windows(2)
            .map(|pair| Self::spot(text, &pair[0], &pair[1]))
            .collect();
        let (first, last) = (marks.first()?.clone(), marks.last()?.clone());
        let range = first.start..last.end;
        let own = |ranges: &[Range<usize>]| -> Vec<String> {
            ranges.iter().map(|r| text[r.clone()].to_owned()).collect()
        };
        let marks = marks[..spots.len()].to_vec();
        Some(Self {
            sources: own(&marks),
            texts: own(&spots),
            own_lines: own_line(text, &range).is_some(),
            tag_lines: own_line(text, &first).is_some(),
            range,
            marks,
            spots,
        })
    }

    /// The text between two tags, without the line breaks that only give those a line.
    fn spot(text: &str, tag: &Range<usize>, next: &Range<usize>) -> Range<usize> {
        let start = own_line(text, tag).map_or(tag.end, |line| line.end.min(next.start));
        let end = match own_line(text, next) {
            Some(line) if line.start > start => line.start - 1,
            Some(_) => start,
            None => next.start,
        };
        start..end
    }

    /// `text` with this instead of what it was made from.
    pub fn put_in(&self, text: &str) -> String {
        let is_edge = |t: &String| t.starts_with('\n') || t.ends_with('\n');
        // A tag next to a line break would take that with it.
        let lines = self.own_lines && (self.tag_lines || self.texts.iter().any(is_edge));
        let mut out = text[..self.range.start].to_owned();
        for (source, text) in self.sources.iter().zip(&self.texts) {
            out.push_str(source);
            if lines {
                out.push('\n');
            }
            out.push_str(text);
            if lines && !text.is_empty() {
                out.push('\n');
            }
        }
        out.push_str(&TagKind::EndIf.to_tag());
        out.push_str(&text[self.range.end..]);
        out
    }

    /// `text` with only this condition's text number `keep` left of it, or nothing.
    pub fn without(&self, text: &str, keep: Option<usize>) -> String {
        let kept = keep.and_then(|i| self.texts.get(i));
        let kept = kept.map_or("", String::as_str);
        let range = match own_line(text, &self.range) {
            Some(line) if kept.is_empty() => line,
            _ => self.range.clone(),
        };
        let mut out = text.to_owned();
        out.replace_range(range, kept);
        out
    }

    /// Adds `tag`, an `{{#elif}}` or `{{#else}}`, without a text yet: at the end, or before the
    /// `{{#else}}`. Returns its number.
    pub fn add(&mut self, tag: &TagKind) -> usize {
        let last = self.sources.len();
        let has_else = self.sources.last() == Some(&TagKind::Else.to_tag());
        let at = if has_else { last - 1 } else { last };
        self.sources.insert(at, tag.to_tag());
        self.texts.insert(at, String::new());
        at
    }

    /// Removes the tag number `index` with its text.
    pub fn remove(&mut self, index: usize) {
        if index > 0 && index < self.sources.len() {
            self.sources.remove(index);
            self.texts.remove(index);
        }
    }
}

/// Where the condition number `index` of the text is, counting every `{{#if}}`.
pub fn parts_of(text: &str, all: &[Tag], index: usize) -> Option<Parts> {
    let is_if = |(_, t): &(usize, &Tag)| matches!(t.kind, TagKind::If(_));
    let (open, _) = all.iter().enumerate().filter(is_if).nth(index)?;
    Parts::of(text, all, &block_of(all, open)?)
}

/// `new`, an edit of `old`, with the texts of the conditions that weren't changed as they were:
/// something added next to a condition on lines of its own, or removed there, changes which
/// line breaks belong to its texts.
pub fn keep_texts(options: &[Field], old: &str, new: &str) -> String {
    let find = |text: &str| -> Vec<Parts> {
        let all = tags_with(options, text);
        let found = blocks(&all);
        found
            .iter()
            .filter_map(|b| Parts::of(text, &all, b))
            .collect()
    };
    let before = find(old);
    let mut out = new.to_owned();
    // From the end, so those before stay where they are.
    for mut parts in find(new).into_iter().rev() {
        let source = &new[parts.range.clone()];
        let was = before.iter().find(|p| old[p.range.clone()] == *source);
        if let Some(was) = was.filter(|was| was.texts != parts.texts)
            && out.get(parts.range.clone()) == Some(source)
        {
            parts.texts.clone_from(&was.texts);
            out = parts.put_in(&out);
        }
    }
    out
}

/// Stands in for the control characters in a pill, which is on one line. In a private use area
/// that nothing else uses.
const STAND_IN: u32 = 0x10_F700;
/// Stands in for U+2028 and U+2029.
const STAND_IN_BREAK: u32 = 0x10_F800;
const LINE_SEPARATOR: u32 = 0x2028;

fn hide(c: char) -> char {
    let code = u32::from(c);
    let stand_in = match code {
        _ if c.is_control() => STAND_IN + code,
        0x2028 | 0x2029 => code - LINE_SEPARATOR + STAND_IN_BREAK,
        _ => return c,
    };
    char::from_u32(stand_in).unwrap_or(c)
}

fn show(c: char) -> char {
    let code = u32::from(c);
    let shown = match code {
        STAND_IN..=0x10_F79F => code - STAND_IN,
        STAND_IN_BREAK..=0x10_F801 => code - STAND_IN_BREAK + LINE_SEPARATOR,
        _ => return c,
    };
    char::from_u32(shown).unwrap_or(c)
}

/// A pill in packed text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pill {
    /// Where it is in the packed text.
    pub range: Range<usize>,
    /// Its tag, or the `{{#if}}` of the condition it stands for.
    pub tag: usize,
}

/// `range` of `text` as an input holds it: each condition is one pill, so without line breaks.
/// Also gives the pills.
pub fn pack(text: &str, all: &[Tag], range: Range<usize>) -> (String, Vec<Pill>) {
    let blocks = blocks(all);
    let mut out = String::with_capacity(range.len());
    let mut pills = Vec::new();
    let mut at = range.start;
    for (i, tag) in all.iter().enumerate() {
        if tag.range.start < at || tag.range.end > range.end {
            continue;
        }
        let end = blocks.iter().find(|b| b.open == i).and_then(|b| b.end);
        let end = end.and_then(|end| all.get(end)).map(|t| t.range.end);
        out.push_str(&text[at..tag.range.start]);
        let start = out.len();
        match end.filter(|end| *end <= range.end) {
            Some(end) => {
                out.extend(text[tag.range.start..end].chars().map(hide));
                at = end;
            }
            None => {
                out.push_str(&text[tag.range.clone()]);
                at = tag.range.end;
            }
        }
        pills.push(Pill {
            range: start..out.len(),
            tag: i,
        });
    }
    out.push_str(&text[at..range.end]);
    (out, pills)
}

/// The text that was packed.
pub fn unpack(packed: &str) -> String {
    packed.chars().map(show).collect()
}

/// Where `at` of the unpacked text is in `packed`; the end of the pill if it's in one.
pub fn packed_at(packed: &str, pills: &[Pill], at: usize) -> usize {
    let mut unpacked = 0;
    let found = packed.char_indices().find_map(|(i, c)| {
        let here = unpacked;
        unpacked += show(c).len_utf8();
        (here >= at).then_some(i)
    });
    let found = found.unwrap_or(packed.len());
    let inside = |p: &&Pill| p.range.start < found && found < p.range.end;
    pills.iter().find(inside).map_or(found, |p| p.range.end)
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

/// The range of `selection` to turn into something: without line breaks at its ends, so
/// those stay in the text.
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

pub fn is_block_tag(tag: &Tag) -> bool {
    matches!(
        tag.kind,
        TagKind::If(_) | TagKind::ElseIf(_) | TagKind::Else | TagKind::EndIf
    )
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
    use yadda_core::tags;

    fn apply(body: &str, edit: (Range<usize>, String)) -> String {
        let mut out = body.to_owned();
        out.replace_range(edit.0, &edit.1);
        out
    }

    fn options() -> Vec<Field> {
        yadda_core::option_fields(&[
            "{{o:toggle}}".to_owned(),
            "{{t:select options=\"A|B|C\"}}".to_owned(),
        ])
    }

    #[test]
    fn finds_tags_again_after_an_edit() {
        let moved = |old: &str, new: &str, at| {
            moved_tag(old, &tags_with(&[], old), new, &tags_with(&[], new), at)
        };
        assert_eq!(moved("{{a}} {{b}}", "x {{a}} {{b}}", 1), Some(1));
        assert_eq!(moved("{{a}} {{b}}", "{{@date}} {{a}} {{b}}", 1), Some(2));
        assert_eq!(moved("{{a}} {{b}}", "{{b}}", 1), Some(0));
        assert_eq!(moved("{{a}} {{b}}", "{{b}}", 0), None);
        assert_eq!(moved("{{a}} {{b}}", "{{a}}", 1), None);
        // Changed where it stands, by an undo.
        assert_eq!(moved("{{a}} {{b}}", "{{a case=upper}} {{b}}", 0), Some(0));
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
    fn renames_choices_in_conditions() {
        let renames = [("A", "B"), ("B", "A")].map(|(a, b)| (a.to_owned(), b.to_owned()));
        let body =
            "{{#if t = \"A\"}}a{{#elif t = \"B\"}}b{{#else}}c{{/if}}{{#if x = \"A\"}}{{/if}}";
        assert_eq!(
            rename_choices(body, "t", &renames),
            "{{#if t = \"B\"}}a{{#elif t = \"A\"}}b{{#else}}c{{/if}}{{#if x = \"A\"}}{{/if}}"
        );
        assert_eq!(used_choices(body, "t"), ["A", "B"]);
        assert_eq!(used_choices(body, "x"), ["A"]);
    }

    #[test]
    fn renames_a_field_everywhere() {
        assert_eq!(
            rename_field(
                "{{a label=\"a\"}} {{ a case=upper}} {{ab}}{{#if a and not b}}a{{/if}}\\{{a}}",
                "a",
                "new"
            ),
            "{{new label=\"a\"}} {{ new case=upper}} {{ab}}{{#if new and not b}}a{{/if}}\\{{a}}"
        );
    }

    #[test]
    fn knows_where_text_can_depend_on_something() {
        let body = "ab{{#if x}}cd{{/if}}ef";
        let all = tags(body);
        let can = |range| can_depend(&all, &range);
        assert!(can(0..2) && can(2..2) && can(20..20) && can(20..22));
        assert!(!can(11..11) && !can(11..13) && !can(13..13) && !can(0..22) && !can(0..12));
    }

    const INLINE: &str = "a {{#if x}}b{{#else}}c{{/if}} d";
    const LINES: &str = "a\n{{#if x}}\nb\n{{#else}}\nc\n{{/if}}\nd";

    fn parts(body: &str) -> Parts {
        parts_of(body, &tags(body), 0).unwrap()
    }

    #[test]
    fn takes_conditions_apart() {
        for body in [INLINE, LINES] {
            let parts = parts(body);
            assert_eq!(parts.texts, ["b", "c"]);
            assert_eq!(parts.sources, ["{{#if x}}", "{{#else}}"]);
            assert_eq!(parts.put_in(body), body);
        }
        assert!(parts(LINES).own_lines && !parts(INLINE).own_lines);
        for (body, text) in [
            ("{{#if x}}\n{{/if}}", ""),
            ("{{#if x}}\n\n{{/if}}", ""),
            ("{{#if x}}\nb\n\n{{/if}}\nc", "b\n"),
            ("a{{#if x}}\nb{{/if}}", "\nb"),
            ("{{#if x}}{{/if}}", ""),
        ] {
            assert_eq!(parts(body).texts, [text], "{body:?}");
        }
    }

    #[test]
    fn keeps_line_breaks_that_are_written() {
        let body = "a\n{{#if x}}b{{#else}}c{{/if}}\nd";
        for text in ["b\n", "\nb", "\n", "b\n\nc", "", "b"] {
            let mut edited = parts(body);
            edited.texts[0] = text.to_owned();
            let new = edited.put_in(body);
            assert_eq!(parts(&new).texts, [text, "c"], "{new:?}");
            let shown = |x| {
                let values = [("x".to_owned(), yadda_core::Value::Toggle(x))].into();
                let field = yadda_core::option_fields(&["{{x:toggle}}".to_owned()]);
                let now =
                    yadda_core::DateTime::new(yadda_core::Date::new(2026, 1, 1).unwrap(), 0, 0, 0);
                let context = yadda_core::Context {
                    now: now.unwrap(),
                    clipboard: None,
                };
                let template = yadda_core::parse_with(&field, &new).unwrap();
                template.render(&values, &context).text
            };
            assert_eq!(shown(false), "a\nc\nd");
            let expected = if text.is_empty() {
                "a\nd".to_owned()
            } else {
                format!("a\n{text}\nd")
            };
            assert_eq!(shown(true), expected, "{new:?}");
        }
    }

    #[test]
    fn removes_conditions_and_their_texts() {
        assert_eq!(parts(INLINE).without(INLINE, Some(0)), "a b d");
        assert_eq!(parts(INLINE).without(INLINE, Some(1)), "a c d");
        assert_eq!(parts(INLINE).without(INLINE, None), "a  d");
        assert_eq!(parts(LINES).without(LINES, Some(1)), "a\nc\nd");
        assert_eq!(parts(LINES).without(LINES, None), "a\nd");
        let mut edited = parts(INLINE);
        edited.remove(1);
        assert_eq!(edited.put_in(INLINE), "a {{#if x}}b{{/if}} d");
        assert_eq!(edited.add(&TagKind::Else), 1);
        assert_eq!(edited.add(&TagKind::ElseIf("y".to_owned())), 1);
        assert_eq!(
            edited.put_in(INLINE),
            "a {{#if x}}b{{#elif y}}{{#else}}{{/if}} d"
        );
    }

    #[test]
    fn keeps_texts_when_something_is_added_next_to_them() {
        let keep = |old: &str, new: &str| keep_texts(&[], old, new);
        let own = "a\n{{#if x}}\nb\n{{/if}}";
        assert_eq!(
            keep(own, "a\n{{#if x}}\nb\n{{/if}}c"),
            "a\n{{#if x}}b{{/if}}c"
        );
        assert_eq!(keep(own, "a{{#if x}}\nb\n{{/if}}"), "a{{#if x}}b{{/if}}");
        assert_eq!(keep(own, &format!("{own}\nc")), format!("{own}\nc"));
        // Onto a line of its own.
        assert_eq!(
            keep("a{{#if x}}\nb{{/if}}", "a\n{{#if x}}\nb{{/if}}"),
            "a\n{{#if x}}\n\nb\n{{/if}}"
        );
    }

    #[test]
    fn packs_conditions_into_pills() {
        let body = "a {{n}}\n{{#if x}}\n\tb {{n}}\n{{#if y}}c{{/if}}\n{{/if}}\nd{{/if}}";
        let all = tags(body);
        let (packed, pills) = pack(body, &all, 0..body.len());
        assert_eq!(packed.lines().count(), 3);
        assert_eq!(unpack(&packed), body);
        let of: Vec<usize> = pills.iter().map(|p| p.tag).collect();
        assert_eq!(of, [0, 1, 6]);
        assert!(!packed[pills[1].range.clone()].chars().any(char::is_control));
        for (i, _) in body.char_indices() {
            let at = packed_at(&packed, &pills, i);
            let is_in_pill = pills.iter().any(|p| p.range.end == at);
            assert!(is_in_pill || unpack(&packed[..at]).len() == i, "{i}");
        }
        // Inside a condition.
        let inner = parts_of(body, &all, 0).unwrap().spots[0].clone();
        let (packed, pills) = pack(body, &all, inner.clone());
        assert_eq!(unpack(&packed), body[inner]);
        assert_eq!(pills.len(), 2);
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
        let text = "{{#if o and x}}{{b label=\"B\"}}{{c}}{{/if}}{{#if b}}{{= len(x) & d}}{{/if}}";
        assert_eq!(undefined(&options(), text), ["c", "d", "x"]);
        assert!(undefined(&[], "plain {{@date}}").is_empty());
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
    fn tells_simple_conditions_from_others() {
        let options = yadda_core::option_fields(&[
            "{{ps:toggle}}".to_owned(),
            "{{t:select options=\"A|B\"}}".to_owned(),
        ]);
        for body in [
            "{{#if ps}}a {{name}} {{@date}}{{#else}}b{{/if}}",
            "{{#if t = \"A\"}}a{{#elif t = \"B\"}}{{x}}{{#else}}c{{/if}}",
            "{{#if not ps}}a{{/if}}",
            "{{#if not isempty(phone)}}Call {{phone}}{{/if}}",
        ] {
            assert!(is_simple(&options, body), "{body}");
        }
        for body in [
            "{{#if t = \"gone\"}}a{{/if}}",
            "{{#if len(phone) > 2}}{{phone}}{{/if}}",
            "{{#if ps and t = \"A\"}}a{{/if}}",
            "{{#if ps}}{{= upper(\"a\")}}{{/if}}",
            "{{#if ps}}a{{#else}}{{#if t = \"A\"}}b{{/if}}{{/if}}",
        ] {
            assert!(!is_simple(&options, body), "{body}");
        }
        for option in &options {
            let source = condition(first_rule(option).unwrap());
            assert!(simple_rule(&source, &options).is_some(), "{source}");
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
        let options = yadda_core::option_fields(&[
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
