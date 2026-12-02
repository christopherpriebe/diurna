//! Reporting the entries of a free-text field that cannot be read.
//!
//! A plugin that keeps a list in a text field (`V4 sent, V5 project`) parses it
//! leniently and reports what it could not read from its `check` hook. The
//! host refuses output with a string above 4096 bytes or a list above 1000
//! entries, and a text field can hold 4096 bytes, so such a report must not
//! grow with the text: [`unreadable_entries_warning`] gives one warning per
//! item and field, and [`quoted`] and [`truncated`] keep quotes of the user's
//! text short. [`parse_entries`] reads the entries in the first place and
//! numbers the errors the way the warning reports them.

use crate::hooks::{FieldRef, Severity, Warning};

/// The longest quote of the user's text in a message, in characters.
const MAX_QUOTE_CHARS: usize = 40;

/// An entry of a text field that could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryError {
    /// 1-based position among the non-blank entries (not the text line:
    /// entries can share a line).
    pub entry: usize,
    /// What is wrong, for the user. No final period: the warning adds it.
    pub message: String,
}

/// Reads every non-blank entry with `parse`, in order: the values of the
/// entries that parse and the [`EntryError`]s of those that do not.
/// `entries` are the pieces of the field's text the plugin split off (by
/// `;` or a new line, say); they are trimmed here, and an error's
/// [`entry`](EntryError::entry) counts only the non-blank ones.
///
/// ```
/// use diurna_sdk::parse_entries;
///
/// let (values, errors) = parse_entries("4; x; 7".split(';'), |e| {
///     e.parse::<u32>().map_err(|_| format!("\"{e}\" is not a number"))
/// });
/// assert_eq!(values, [4, 7]);
/// assert_eq!(errors[0].entry, 2);
/// ```
pub fn parse_entries<'a, T>(
    entries: impl IntoIterator<Item = &'a str>,
    mut parse: impl FnMut(&str) -> Result<T, String>,
) -> (Vec<T>, Vec<EntryError>) {
    let mut values = Vec::new();
    let mut errors = Vec::new();
    let entries = entries.into_iter().map(str::trim).filter(|e| !e.is_empty());
    for (i, entry) in entries.enumerate() {
        match parse(entry) {
            Ok(value) => values.push(value),
            Err(message) => errors.push(EntryError {
                entry: i + 1,
                message,
            }),
        }
    }
    (values, errors)
}

/// `text` cut to `max_chars` characters (never inside one), with an ellipsis
/// (`…`) after them when something was cut.
///
/// ```
/// use diurna_sdk::truncated;
///
/// assert_eq!(truncated("Bloodbath", 20), "Bloodbath");
/// assert_eq!(truncated("Bloodbath", 5), "Blood\u{2026}");
/// ```
pub fn truncated(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}\u{2026}", &text[..end]),
        None => text.to_owned(),
    }
}

/// `text` in double quotes, cut to 40 characters (see [`truncated`]) so that a
/// message quoting a long entry stays within the host's string limit.
///
/// ```
/// use diurna_sdk::quoted;
///
/// assert_eq!(quoted("0-x"), "\"0-x\"");
/// assert_eq!(quoted(&"a".repeat(50)), format!("\"{}\u{2026}\"", "a".repeat(40)));
/// ```
pub fn quoted(text: &str) -> String {
    format!("\"{}\"", truncated(text, MAX_QUOTE_CHARS))
}

/// The warning about the unreadable entries of the text field `field` of the
/// item `item_id`, or `None` when there are none.
///
/// It names the first entry and counts the others instead of listing them, so
/// the plugin's output stays within the host's limits however much text the
/// field holds (4096 bytes can hold over 2000 bad entries).
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let errors = [
///     EntryError { entry: 2, message: "\"0-x\" is not a run".into() },
///     EntryError { entry: 3, message: "\"60-40\" ends before it starts".into() },
/// ];
/// let warning = unreadable_entries_warning("s1", "runs", &errors).unwrap();
/// assert_eq!(warning.severity, Severity::Warn);
/// assert_eq!(
///     warning.message,
///     "Couldn't read runs entry 2: \"0-x\" is not a run. 1 more entry can't be read."
/// );
/// assert!(unreadable_entries_warning("s1", "runs", &[]).is_none());
/// ```
pub fn unreadable_entries_warning(
    item_id: &str,
    field: &str,
    errors: &[EntryError],
) -> Option<Warning> {
    let first = errors.first()?;
    let more = match errors.len() - 1 {
        0 => String::new(),
        1 => " 1 more entry can't be read.".to_owned(),
        n => format!(" {n} more entries can't be read."),
    };
    Some(Warning::item(
        item_id,
        Severity::Warn,
        format!(
            "Couldn't read {field} entry {}: {}.{more}",
            first.entry, first.message
        ),
    ))
}

/// Like [`unreadable_entries_warning`] for the rows of a `rows` field: the
/// message says "row" and the warning points at the first bad row (a field
/// reference with its 0-based row), so the app shows it under that row. The
/// [`EntryError::entry`] of each error is the row's 1-based position.
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let errors = [EntryError { entry: 2, message: "\"V99\" is above V17".into() }];
/// let warning = unreadable_rows_warning("s1", "climbs", &errors).unwrap();
/// assert_eq!(warning.message, "Couldn't read climbs row 2: \"V99\" is above V17.");
/// assert_eq!(warning.field, Some(FieldRef::row("climbs", 1)));
/// ```
pub fn unreadable_rows_warning(
    item_id: &str,
    field: &str,
    errors: &[EntryError],
) -> Option<Warning> {
    let first = errors.first()?;
    let more = match errors.len() - 1 {
        0 => String::new(),
        1 => " 1 more row can't be read.".to_owned(),
        n => format!(" {n} more rows can't be read."),
    };
    let row = u32::try_from(first.entry.saturating_sub(1)).unwrap_or(u32::MAX);
    Some(
        Warning::item(
            item_id,
            Severity::Warn,
            format!(
                "Couldn't read {field} row {}: {}.{more}",
                first.entry, first.message
            ),
        )
        .at(FieldRef::row(field, row)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(entry: usize) -> EntryError {
        EntryError {
            entry,
            message: format!("bad {entry}"),
        }
    }

    #[test]
    fn parse_entries_numbers_the_non_blank_entries() {
        let (values, errors) = parse_entries(" a ;;b;  ;c".split(';'), |e| {
            if e == "b" {
                Err("no b".to_owned())
            } else {
                Ok(e.to_owned())
            }
        });
        assert_eq!(values, ["a", "c"]);
        assert_eq!(
            errors,
            [EntryError {
                entry: 2,
                message: "no b".into()
            }]
        );
    }

    #[test]
    fn truncated_never_cuts_inside_a_character() {
        let text = "\u{e9}".repeat(10);
        assert_eq!(truncated(&text, 10), text);
        assert_eq!(
            truncated(&text, 3),
            format!("{}\u{2026}", "\u{e9}".repeat(3))
        );
        assert_eq!(truncated(&text, 0), "\u{2026}");
    }

    #[test]
    fn quoted_keeps_forty_characters() {
        let exactly = "x".repeat(40);
        assert_eq!(quoted(&exactly), format!("\"{exactly}\""));
        let cut = quoted(&"x".repeat(41));
        assert_eq!(cut, format!("\"{}\u{2026}\"", "x".repeat(40)));
    }

    #[test]
    fn one_error_has_no_count() {
        let warning = unreadable_entries_warning("i", "climbs", &[error(4)]).unwrap();
        assert_eq!(warning.item_id(), Some("i"));
        assert_eq!(warning.message, "Couldn't read climbs entry 4: bad 4.");
    }

    #[test]
    fn more_errors_are_counted() {
        let errors: Vec<_> = (1..=4).map(error).collect();
        let warning = unreadable_entries_warning("i", "climbs", &errors).unwrap();
        assert_eq!(
            warning.message,
            "Couldn't read climbs entry 1: bad 1. 3 more entries can't be read."
        );
    }

    #[test]
    fn unreadable_rows_warning_names_the_first_row_and_counts_the_rest() {
        let errors: Vec<_> = (1..=3).map(error).collect();
        let warning = unreadable_rows_warning("i", "climbs", &errors).unwrap();
        assert_eq!(warning.item_id(), Some("i"));
        assert_eq!(warning.severity, Severity::Warn);
        assert_eq!(
            warning.message,
            "Couldn't read climbs row 1: bad 1. 2 more rows can't be read."
        );
        // The row of the field reference is 0-based.
        assert_eq!(warning.field, Some(FieldRef::row("climbs", 0)));
    }

    #[test]
    fn unreadable_rows_warning_counts_one_more_row_in_the_singular() {
        let errors = [error(2), error(5)];
        let warning = unreadable_rows_warning("i", "climbs", &errors).unwrap();
        assert_eq!(
            warning.message,
            "Couldn't read climbs row 2: bad 2. 1 more row can't be read."
        );
        assert_eq!(warning.field, Some(FieldRef::row("climbs", 1)));
    }

    #[test]
    fn unreadable_rows_warning_of_one_error_has_no_count() {
        let warning = unreadable_rows_warning("i", "climbs", &[error(4)]).unwrap();
        assert_eq!(warning.message, "Couldn't read climbs row 4: bad 4.");
        assert_eq!(warning.field, Some(FieldRef::row("climbs", 3)));
    }

    #[test]
    fn unreadable_rows_warning_without_errors_is_none() {
        assert!(unreadable_rows_warning("i", "climbs", &[]).is_none());
    }

    #[test]
    fn unreadable_rows_warning_survives_entry_zero() {
        // Entries are 1-based; a 0 must not underflow the 0-based row.
        let warning = unreadable_rows_warning("i", "climbs", &[error(0)]).unwrap();
        assert_eq!(warning.message, "Couldn't read climbs row 0: bad 0.");
        assert_eq!(warning.field, Some(FieldRef::row("climbs", 0)));
    }
}
