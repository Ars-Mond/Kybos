//! Third-party notices that release builds embed for the About section.

/// The notices that the release workflow generates, as Markdown; empty in builds without them, such as local ones.
pub(crate) const TEXT: &str = include_str!(concat!(env!("OUT_DIR"), "/third-party-notices.md"));

/// Breaks every line of `text` into lines of at most `width` characters.
///
/// A line breaks at the last space that fits, or right after `width` characters inside a longer word. Continuation lines lose their leading spaces, and trailing spaces are dropped.
pub(crate) fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut rest = line.trim_end();
        loop {
            let Some((cut, _)) = rest.char_indices().nth(width) else {
                lines.push(rest.to_owned());
                break;
            };
            // `cut` comes from `char_indices` and `at` below from `rfind(' ')`, so every slice starts and ends on a character boundary.
            let head = &rest[..cut];
            let space = if rest[cut..].starts_with(' ') {
                Some(cut)
            } else {
                head.rfind(' ').filter(|&at| at > 0)
            };
            if let Some(at) = space {
                lines.push(rest[..at].trim_end().to_owned());
                rest = rest[at..].trim_start();
            } else {
                lines.push(head.to_owned());
                rest = &rest[cut..];
            }
            if rest.is_empty() {
                break;
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_lines_stay_as_they_are() {
        assert_eq!(wrap("one\n\n  two  ", 10), ["one", "", "  two"]);
        assert!(wrap("", 10).is_empty());
    }

    #[test]
    fn long_lines_break_at_the_last_space_that_fits() {
        assert_eq!(
            wrap("the quick brown fox jumps", 10),
            ["the quick", "brown fox", "jumps"]
        );
        assert_eq!(wrap("exactly ten chars", 10), ["exactly", "ten chars"]);
        assert_eq!(wrap("0123456789 next", 10), ["0123456789", "next"]);
    }

    #[test]
    fn words_longer_than_the_width_are_split() {
        assert_eq!(wrap("abcdefghijkl mn", 5), ["abcde", "fghij", "kl mn"]);
    }

    #[test]
    fn widths_count_characters_not_bytes() {
        assert_eq!(wrap("лицензия текст", 8), ["лицензия", "текст"]);
    }
}
