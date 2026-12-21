/// Approximates how many Left-arrow presses move the caret back over `s`.
///
/// Editors move the caret by grapheme cluster, not by `char`. This handles the common cases
/// without a Unicode-segmentation dependency: CRLF, combining marks, variation selectors,
/// emoji skin tones, ZWJ sequences and flag pairs.
pub fn caret_steps(s: &str) -> usize {
    let mut steps = 0;
    let mut prev = None;
    let mut open_flag = false;
    for c in s.chars() {
        let joined = matches!((prev, c), (Some('\u{200D}'), _) | (Some('\r'), '\n'));
        prev = Some(c);
        if joined || is_extender(c) {
            continue;
        }
        if is_regional_indicator(c) {
            open_flag = !open_flag;
            if !open_flag {
                continue;
            }
        } else {
            open_flag = false;
        }
        steps += 1;
    }
    steps
}

/// Characters that attach to the previous one.
fn is_extender(c: char) -> bool {
    matches!(
        u32::from(c),
        0x0300..=0x036F         // combining diacritics
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE20..=0xFE2F
            | 0xFE00..=0xFE0F   // variation selectors
            | 0xE0100..=0xE01EF
            | 0x1F3FB..=0x1F3FF // skin tones
            | 0xE0020..=0xE007F // tag characters
            | 0x200D // zero-width joiner
    )
}

fn is_regional_indicator(c: char) -> bool {
    matches!(u32::from(c), 0x1F1E6..=0x1F1FF)
}

#[cfg(test)]
mod tests {
    use super::caret_steps;

    #[test]
    fn counts_plain_text() {
        assert_eq!(caret_steps(""), 0);
        assert_eq!(caret_steps("abc"), 3);
        assert_eq!(caret_steps("æøå"), 3);
        assert_eq!(caret_steps("日本"), 2);
    }

    #[test]
    fn newlines() {
        assert_eq!(caret_steps("a\r\nb"), 3);
        assert_eq!(caret_steps("a\nb"), 3);
        assert_eq!(caret_steps("\n\n"), 2);
        assert_eq!(caret_steps("\r"), 1);
    }

    #[test]
    fn clusters() {
        assert_eq!(caret_steps("e\u{301}"), 1);
        assert_eq!(caret_steps("😀"), 1);
        assert_eq!(caret_steps("👍🏽"), 1);
        assert_eq!(caret_steps("❤\u{FE0F}"), 1);
        assert_eq!(caret_steps("👨\u{200D}👩\u{200D}👧 x"), 3);
        assert_eq!(caret_steps("🇩🇰🇸🇪"), 2);
        assert_eq!(caret_steps("🇩🇰a🇸"), 3);
    }
}
