//! A run (from one percent to another) and how level names are carried and
//! compared.

use diurna_sdk::truncated;

/// A run from one percent to another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Run {
    /// Where the run started, in percent.
    pub start: f64,
    /// Where it ended, in percent: 100 for the end of the level.
    pub end: f64,
}

impl Run {
    /// Percent points covered.
    pub(crate) fn length(&self) -> f64 {
        self.end - self.start
    }

    /// Whether it started at 0, so it counts as progress on the level.
    pub(crate) fn starts_at_zero(&self) -> bool {
        self.start == 0.0
    }

    /// Whether it is a level completion: 0 to 100.
    pub(crate) fn completes(&self) -> bool {
        self.starts_at_zero() && self.end >= 100.0
    }
}

/// The longest level name kept, in characters. Names are embedded in stat
/// labels, reasons, titles and focus texts, which the host limits to 4096
/// bytes, and a text field can hold that much for a single name.
const MAX_NAME_CHARS: usize = 60;

/// A level name as the plugin carries it: as written when it fits, else its
/// blanks collapsed and cut to [`MAX_NAME_CHARS`] characters (never inside
/// one) with an ellipsis.
pub(crate) fn display_name(name: &str) -> String {
    if name.chars().count() <= MAX_NAME_CHARS {
        name.to_owned()
    } else {
        truncated(&collapse_blanks(name), MAX_NAME_CHARS)
    }
}

/// `name` with every run of blanks replaced by a single space.
fn collapse_blanks(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The key two spellings of a level name share: lower case, single blanks.
pub(crate) fn key(name: &str) -> String {
    collapse_blanks(name).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gd_level_keys_ignore_case_and_blanks() {
        assert_eq!(key("  Sonic   WAVE "), key("sonic wave"));
        assert_ne!(key("Sonic Wave"), key("Sonic Wave 2"));
    }

    #[test]
    fn gd_run_helpers() {
        let run = |start, end| Run { start, end };
        assert!(run(0.0, 100.0).completes());
        assert!(!run(34.0, 100.0).completes());
        assert!(!run(0.0, 99.0).completes());
        assert!(run(0.0, 5.0).starts_at_zero());
        assert_eq!(run(34.0, 100.0).length(), 66.0);
    }
}
