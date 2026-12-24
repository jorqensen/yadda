//! Fuzzy matching for the spotlight: query characters must appear in order; matches at word
//! starts and runs of consecutive characters score higher, gaps score lower.

/// A snippet as the spotlight sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    pub name: String,
    /// Its text in each language.
    pub bodies: Vec<String>,
}

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// Index into the searched slice.
    pub index: usize,
    pub score: i32,
    /// Byte ranges in the name to highlight. Empty if only the body matched.
    pub highlights: Vec<std::ops::Range<usize>>,
}

const MATCH: i32 = 16;
const CONSECUTIVE: i32 = 16;
const WORD_START: i32 = 24;
const GAP: i32 = 1;
/// Name matches always rank above body-only matches.
const BODY_OFFSET: i32 = -100_000;
/// Only the start of long bodies is searched, to keep typing responsive.
const BODY_LIMIT: usize = 512;

/// Ranks `snippets` against `query`. An empty query returns everything in its original order.
pub fn search(query: &str, snippets: &[Snippet]) -> Vec<Match> {
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(fold)
        .collect();
    let mut matches: Vec<Match> = snippets
        .iter()
        .enumerate()
        .filter_map(|(index, s)| {
            if query.is_empty() {
                return Some(Match {
                    index,
                    score: 0,
                    highlights: Vec::new(),
                });
            }
            if let Some((score, positions)) = best_match(&query, &s.name) {
                return Some(Match {
                    index,
                    score,
                    highlights: byte_ranges(&s.name, &positions),
                });
            }
            s.bodies
                .iter()
                .filter_map(|body| {
                    let start: String = body.chars().take(BODY_LIMIT).collect();
                    best_match(&query, &start).map(|(score, _)| score)
                })
                .max()
                .map(|score| Match {
                    index,
                    score: score + BODY_OFFSET,
                    highlights: Vec::new(),
                })
        })
        .collect();
    // Stable sort: equal scores keep shorter names first, then the original order.
    matches.sort_by(|a, b| {
        b.score.cmp(&a.score).then_with(|| {
            snippets[a.index]
                .name
                .len()
                .cmp(&snippets[b.index].name.len())
        })
    });
    matches
}

/// Case-insensitive comparison key for one character.
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// The best-scoring alignment of `query` (already folded) in `text`, as a score and the
/// matched char indices.
fn best_match(query: &[char], text: &str) -> Option<(i32, Vec<usize>)> {
    let chars: Vec<char> = text.chars().collect();
    let (m, n) = (query.len(), chars.len());
    if m == 0 || m > n {
        return None;
    }
    let folded: Vec<char> = chars.iter().copied().map(fold).collect();
    let bonus: Vec<i32> = (0..n)
        .map(|j| {
            let start = j == 0
                || !chars[j - 1].is_alphanumeric()
                || (chars[j - 1].is_lowercase() && chars[j].is_uppercase());
            if start { WORD_START } else { 0 }
        })
        .collect();

    const NONE: i32 = i32::MIN / 2;
    // score[i][j]: best score with query[i] matched at text position j.
    let mut score = vec![vec![NONE; n]; m];
    let mut from = vec![vec![usize::MAX; n]; m];
    for i in 0..m {
        // Best (score[i-1][k] + GAP * k) over k < j - 1, for linear gap penalties.
        let mut best_gap = (NONE, usize::MAX);
        for j in i..n {
            if i > 0 && j >= 2 && score[i - 1][j - 2] != NONE {
                let candidate = score[i - 1][j - 2] + GAP * (j as i32 - 2);
                if candidate > best_gap.0 {
                    best_gap = (candidate, j - 2);
                }
            }
            if folded[j] != query[i] {
                continue;
            }
            let base = MATCH + bonus[j];
            if i == 0 {
                // Leading gap: a small penalty so earlier matches win ties.
                score[0][j] = base - GAP * j as i32;
                continue;
            }
            let consecutive = if j >= 1 && score[i - 1][j - 1] != NONE {
                score[i - 1][j - 1] + CONSECUTIVE
            } else {
                NONE
            };
            let gapped = if best_gap.0 != NONE {
                best_gap.0 - GAP * (j as i32 - 1)
            } else {
                NONE
            };
            let (prev, k) = if consecutive >= gapped {
                (consecutive, j.wrapping_sub(1))
            } else {
                (gapped, best_gap.1)
            };
            if prev != NONE {
                score[i][j] = prev + base;
                from[i][j] = k;
            }
        }
    }

    let (mut j, best) = score[m - 1]
        .iter()
        .copied()
        .enumerate()
        .max_by_key(|&(j, s)| (s, std::cmp::Reverse(j)))?;
    if best == NONE {
        return None;
    }
    let mut positions = vec![0; m];
    for i in (0..m).rev() {
        positions[i] = j;
        j = from[i][j];
    }
    Some((best, positions))
}

/// Merges matched char indices into byte ranges of `text`.
fn byte_ranges(text: &str, positions: &[usize]) -> Vec<std::ops::Range<usize>> {
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut wanted = positions.iter().peekable();
    for (ci, (bi, c)) in text.char_indices().enumerate() {
        if wanted.peek() != Some(&&ci) {
            continue;
        }
        wanted.next();
        let end = bi + c.len_utf8();
        match ranges.last_mut() {
            Some(last) if last.end == bi => last.end = end,
            _ => ranges.push(bi..end),
        }
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippets(names: &[&str]) -> Vec<Snippet> {
        names
            .iter()
            .map(|n| Snippet {
                name: (*n).to_owned(),
                bodies: Vec::new(),
            })
            .collect()
    }

    fn ranked(query: &str, names: &[&str]) -> Vec<String> {
        let list = snippets(names);
        search(query, &list)
            .into_iter()
            .map(|m| list[m.index].name.clone())
            .collect()
    }

    fn highlights(query: &str, name: &str) -> Vec<String> {
        let list = snippets(&[name]);
        let m = &search(query, &list)[0];
        m.highlights
            .iter()
            .map(|r| name[r.clone()].to_owned())
            .collect()
    }

    #[test]
    fn empty_query_keeps_order() {
        assert_eq!(ranked("", &["b", "a", "c"]), ["b", "a", "c"]);
        assert_eq!(ranked("   ", &["b", "a"]), ["b", "a"]);
    }

    #[test]
    fn requires_ordered_subsequence() {
        assert_eq!(ranked("abc", &["a_b_c", "acb", "cba"]), ["a_b_c"]);
        assert!(ranked("xyz", &["abc"]).is_empty());
        assert!(ranked("abcd", &["abc"]).is_empty());
    }

    #[test]
    fn case_insensitive_and_unicode() {
        assert_eq!(ranked("SIG", &["Signature"]), ["Signature"]);
        assert_eq!(ranked("øl", &["Ølbestilling"]), ["Ølbestilling"]);
        assert_eq!(ranked("ÆB", &["æble"]), ["æble"]);
    }

    #[test]
    fn word_starts_beat_middles() {
        assert_eq!(
            ranked("ms", &["items", "Meeting summary"]),
            ["Meeting summary", "items"]
        );
        assert_eq!(ranked("oo", &["foo", "Out of office"])[0], "Out of office");
    }

    #[test]
    fn camel_case_counts_as_word_start() {
        assert_eq!(ranked("gc", &["magic", "getConfig"])[0], "getConfig");
    }

    #[test]
    fn consecutive_beats_scattered() {
        assert_eq!(ranked("add", &["xaxdxd", "xaddx"])[0], "xaddx");
    }

    #[test]
    fn prefers_shorter_on_ties() {
        assert_eq!(
            ranked("sig", &["Signature long", "Signature"]),
            ["Signature", "Signature long"]
        );
    }

    #[test]
    fn spaces_in_query_are_ignored() {
        assert_eq!(ranked("out off", &["Out of office"]), ["Out of office"]);
    }

    #[test]
    fn body_matches_rank_below_name_matches() {
        let list = vec![
            Snippet {
                name: "Greeting".into(),
                bodies: vec!["Hi".into(), "address unknown".into()],
            },
            Snippet {
                name: "Address".into(),
                bodies: Vec::new(),
            },
        ];
        let results = search("addr", &list);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].index, 1);
        assert_eq!(results[1].index, 0);
        assert!(results[1].highlights.is_empty());
    }

    #[test]
    fn highlights_merge_into_byte_ranges() {
        assert_eq!(highlights("adr", "Address"), ["A", "dr"]);
        assert_eq!(highlights("mt", "Meeting time"), ["M", "t"]);
        assert_eq!(highlights("øb", "Øl bestilling"), ["Ø", "b"]);
    }

    #[test]
    fn best_alignment_not_greedy() {
        // Greedy matching would take the first 'a'; the word start scores better.
        assert_eq!(highlights("ab", "xa Abc"), ["Ab"]);
    }
}
