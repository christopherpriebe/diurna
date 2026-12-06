//! Pure text helpers behind [`Store::search`](crate::Store::search): the
//! case-insensitive substring rule and the note snippets built from it.
//!
//! Nothing here touches the database. All offsets are in characters (Unicode
//! scalar values), never bytes.

use super::{Snippet, TextRange};

/// Characters of context kept before a match in a [`Snippet`].
const SNIPPET_BEFORE: usize = 30;
/// Characters of context kept after a match in a [`Snippet`].
const SNIPPET_AFTER: usize = 60;
/// The mark for a snippet cut at one end.
const ELLIPSIS: char = '…';

/// Finds `query` in `text` ignoring case, as `text.toLowerCase().indexOf(q)`
/// does, and returns the match as character offsets into `text`.
///
/// Each character is lowercased on its own, so offsets always refer to the
/// original `text` even where lowercasing changes a character's length.
/// An empty `query` matches nothing.
pub(super) fn find_match(text: &str, query: &str) -> Option<TextRange> {
    // Lowercasing can change a character's length (U+0130 gives two), so keep
    // the index of the source character each lowercased one came from.
    let mut folded: Vec<char> = Vec::new();
    let mut origin: Vec<usize> = Vec::new();
    for (i, c) in text.chars().enumerate() {
        for l in c.to_lowercase() {
            folded.push(l);
            origin.push(i);
        }
    }
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() || needle.len() > folded.len() {
        return None;
    }
    let at = folded.windows(needle.len()).position(|w| w == needle)?;
    Some(TextRange {
        start: origin[at],
        end: origin[at + needle.len() - 1] + 1,
    })
}

/// Whether [`find_match`] would find `query` in `text`, without building the
/// match: a one-character query is a lazy scan with no allocation, any other
/// folds the text once. The search uses it to count the hits it does not show.
pub(super) fn contains(text: &str, query: &str) -> bool {
    let mut needle = query.chars().flat_map(char::to_lowercase);
    let (Some(first), None) = (needle.next(), needle.next()) else {
        // Empty (no match) or longer than one character.
        return find_match(text, query).is_some();
    };
    text.chars()
        .flat_map(char::to_lowercase)
        .any(|c| c == first)
}

/// Whether [`snippet`] would give one for `query` in `text` (the match is
/// looked for in the whitespace-collapsed text, so a query with whitespace in
/// it can differ from [`contains`] on the raw text), without building it.
pub(super) fn note_contains(text: &str, query: &str) -> bool {
    if query.chars().any(char::is_whitespace) {
        find_match(&collapse_whitespace(text), query).is_some()
    } else {
        // A match of non-whitespace characters is the same in both texts.
        contains(text, query)
    }
}

/// Collapses every run of whitespace to one space (the prototype's
/// `replace(/\s+/g, ' ')`; nothing is trimmed).
fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(c);
            in_space = false;
        }
    }
    out
}

/// Port of the prototype's `snip`: the part of `text` around the first match
/// of `query`, with whitespace collapsed and both ends cut (and marked with
/// `…`) beyond [`SNIPPET_BEFORE`] / [`SNIPPET_AFTER`] characters of context.
/// `None` if `text` does not contain `query`.
pub(super) fn snippet(text: &str, query: &str) -> Option<Snippet> {
    let text = collapse_whitespace(text);
    let found = find_match(&text, query)?;
    let chars: Vec<char> = text.chars().collect();
    let from = found.start.saturating_sub(SNIPPET_BEFORE);
    let to = (found.end + SNIPPET_AFTER).min(chars.len());
    let mut out = String::new();
    // The leading ellipsis shifts the highlight right by one character.
    let lead = usize::from(from > 0);
    if from > 0 {
        out.push(ELLIPSIS);
    }
    out.extend(&chars[from..to]);
    if to < chars.len() {
        out.push(ELLIPSIS);
    }
    Some(Snippet {
        text: out,
        highlight: TextRange {
            start: found.start - from + lead,
            end: found.end - from + lead,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_match_is_case_insensitive_and_counts_chars() {
        let r = find_match("Ärger mit ÖL", "öl").unwrap();
        assert_eq!((r.start, r.end), (10, 12));
        assert!(find_match("abc", "abcd").is_none());
    }

    #[test]
    fn find_match_survives_length_changing_lowercase() {
        // U+0130 lowercases to two characters; offsets still index the source.
        let r = find_match("İx", "x").unwrap();
        assert_eq!((r.start, r.end), (1, 2));
    }

    #[test]
    fn find_match_of_empty_query_is_none() {
        assert!(find_match("abc", "").is_none());
        assert!(find_match("", "").is_none());
    }

    #[test]
    fn find_match_returns_the_first_occurrence() {
        let r = find_match("abcabc", "BC").unwrap();
        assert_eq!((r.start, r.end), (1, 3));
    }

    #[test]
    fn contains_and_note_contains_agree_with_the_matches_they_stand_for() {
        let texts = [
            "",
            "x",
            "Ärger mit ÖL",
            "İx",
            "a  b\n\tc",
            " a b ",
            "plain note",
            "ǅ",
            "Straße",
        ];
        let queries = [
            "x", "X", "ö", "i", "b", "a b", "a  b", "b c", "\u{307}", "ǆ", "ss", "plain", "zz",
            "ÄR", "l", "a b ",
        ];
        for text in texts {
            for query in queries {
                assert_eq!(
                    contains(text, query),
                    find_match(text, query).is_some(),
                    "contains({text:?}, {query:?})"
                );
                assert_eq!(
                    note_contains(text, query),
                    snippet(text, query).is_some(),
                    "note_contains({text:?}, {query:?})"
                );
            }
        }
        assert!(!contains("abc", ""));
    }

    #[test]
    fn collapse_whitespace_squeezes_runs_without_trimming() {
        assert_eq!(collapse_whitespace(" a \n\t b  "), " a b ");
    }

    #[test]
    fn snippet_without_cut_has_no_ellipsis() {
        let s = snippet("short  note", "note").unwrap();
        assert_eq!(s.text, "short note");
        assert_eq!((s.highlight.start, s.highlight.end), (6, 10));
        assert!(snippet("short note", "zzz").is_none());
    }

    #[test]
    fn snippet_cuts_and_marks_ends() {
        let text = format!("{}needle{}", "a".repeat(40), "b".repeat(80));
        let s = snippet(&text, "needle").unwrap();
        assert!(s.text.starts_with('…') && s.text.ends_with('…'));
        // 30 before + 6 + 60 after, plus the two ellipses.
        assert_eq!(s.text.chars().count(), 30 + 6 + 60 + 2);
        assert_eq!((s.highlight.start, s.highlight.end), (31, 37));
    }

    #[test]
    fn snippet_cut_only_at_the_end_keeps_the_highlight_in_place() {
        let text = format!("needle{}", "b".repeat(80));
        let s = snippet(&text, "needle").unwrap();
        assert!(!s.text.starts_with('…') && s.text.ends_with('…'));
        assert_eq!((s.highlight.start, s.highlight.end), (0, 6));
    }
}
