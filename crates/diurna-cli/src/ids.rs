//! Short ids: what the listings print and what commands accept back.
//!
//! The store's ids are random UUIDs (`a1b2c3d4-e5f6-...`). The listings show
//! the first eight hex digits; a command takes the whole id or any prefix of
//! at least [`MIN_PREFIX`] digits (dashes and capitals are ignored) that names
//! exactly one thing.

use diurna_api::{ApiError, ErrorCode};

use crate::error::CliError;

/// The fewest characters of an id a command accepts.
pub const MIN_PREFIX: usize = 4;

/// How many characters of an id the listings print.
const SHORT_LEN: usize = 8;

/// How many candidates an "ambiguous" message lists before it says "and N
/// more".
const LISTED: usize = 8;

/// The id as the listings print it: its first eight characters without the
/// dashes. Shorter ids (there are none in a real database) print whole.
pub fn short_id(id: &str) -> String {
    id.chars().filter(|c| *c != '-').take(SHORT_LEN).collect()
}

/// What a user typed as an id, as it is compared: lower case, no dashes.
///
/// # Errors
///
/// `invalid` if fewer than [`MIN_PREFIX`] characters are left.
pub fn normalize(given: &str) -> Result<String, CliError> {
    let bare: String = given
        .chars()
        .filter(|c| *c != '-')
        .flat_map(char::to_lowercase)
        .collect();
    if bare.chars().count() < MIN_PREFIX {
        return Err(CliError::Api(ApiError::invalid(format!(
            "`{given}` is too short for an id: give at least {MIN_PREFIX} characters (the listings print {SHORT_LEN})"
        ))));
    }
    Ok(bare)
}

/// Whether `id` starts with the normalized `prefix` (dashes in `id` ignored).
pub fn starts_with(id: &str, prefix: &str) -> bool {
    id.chars()
        .filter(|c| *c != '-')
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .starts_with(prefix)
}

/// The one id among `matches` (each an id and a label to show in a message),
/// the candidates for what `given` named; `what` is the word for them in
/// messages (`todo`, `item`).
///
/// # Errors
///
/// `not_found` if there are none; `invalid`, listing the candidates, if there
/// are several.
pub fn pick(
    given: &str,
    what: &str,
    mut matches: Vec<(String, String)>,
) -> Result<String, CliError> {
    match matches.len() {
        0 => Err(CliError::Api(ApiError::new(
            ErrorCode::NotFound,
            format!(
                "no {what} has an id starting with `{given}` ({})",
                if what == "todo" {
                    "task list shows the ids"
                } else {
                    "day or week shows the ids"
                }
            ),
        ))),
        1 => Ok(matches.swap_remove(0).0),
        count => {
            let mut listed: Vec<String> = matches
                .iter()
                .take(LISTED)
                .map(|(id, label)| format!("{} {label}", short_id(id)))
                .collect();
            if count > LISTED {
                listed.push(format!("and {} more", count - LISTED));
            }
            Err(CliError::Api(ApiError::invalid(format!(
                "`{given}` starts the ids of {count} {what}s: {}; give more characters",
                listed.join(", ")
            ))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "a1b2c3d4-e5f6-4789-8abc-def012345678";

    fn code(error: CliError) -> (String, String) {
        (error.code(), error.to_string())
    }

    #[test]
    fn a_short_id_is_the_first_eight_characters_without_dashes() {
        assert_eq!(short_id(ID), "a1b2c3d4");
        assert_eq!(short_id("ab-cd"), "abcd");
        assert_eq!(short_id(""), "");
    }

    #[test]
    fn normalizing_drops_dashes_and_capitals() {
        assert_eq!(normalize("A1B2-c3D4").expect("long enough"), "a1b2c3d4");
        assert_eq!(normalize(ID).expect("whole id").len(), 32);
    }

    #[test]
    fn fewer_than_four_characters_are_too_short() {
        for given in ["", "a", "a1b", "a-1-b", "---"] {
            let (code, message) = code(normalize(given).expect_err(given));
            assert_eq!(code, "invalid", "{given:?}");
            assert!(message.contains("at least 4"), "{message}");
        }
        assert!(normalize("a1b2").is_ok());
    }

    #[test]
    fn prefixes_match_across_the_dashes_of_the_id() {
        for prefix in ["a1b2", "a1b2c3d4", "a1b2c3d4e5", "a1b2c3d4e5f64789"] {
            assert!(starts_with(ID, prefix), "{prefix}");
        }
        assert!(starts_with("A1B2-C3D4", "a1b2c3"));
        assert!(!starts_with(ID, "a1b3"));
        assert!(!starts_with(ID, "a1b2c3d4e5f64789x"));
    }

    fn candidate(id: &str, label: &str) -> (String, String) {
        (id.to_owned(), label.to_owned())
    }

    #[test]
    fn one_match_is_its_id() {
        assert_eq!(
            pick("a1b2", "todo", vec![candidate(ID, "Buy milk")]).expect("one"),
            ID
        );
    }

    #[test]
    fn no_match_is_not_found() {
        let (code, message) = code(pick("a1b2", "todo", Vec::new()).expect_err("none"));
        assert_eq!(code, "not_found");
        assert!(
            message.contains("no todo") && message.contains("`a1b2`"),
            "{message}"
        );
    }

    #[test]
    fn several_matches_are_invalid_and_listed_with_their_short_ids() {
        let many = vec![
            candidate("abcd1111-0000-4000-8000-000000000000", "Buy milk"),
            candidate("abcd2222-0000-4000-8000-000000000000", "Write report"),
        ];
        let (code, message) = code(pick("abcd", "todo", many).expect_err("two"));
        assert_eq!(code, "invalid");
        assert_eq!(
            message,
            "`abcd` starts the ids of 2 todos: abcd1111 Buy milk, abcd2222 Write report; give more characters"
        );
    }

    #[test]
    fn a_long_list_of_candidates_is_cut_short() {
        let many: Vec<_> = (0..11)
            .map(|n| candidate(&format!("abcd{n:04}-0000-4000-8000-000000000000"), "x"))
            .collect();
        let (_, message) = code(pick("abcd", "item", many).expect_err("many"));
        assert!(
            message.contains("11 items") && message.contains("and 3 more"),
            "{message}"
        );
        assert!(!message.contains("abcd0008"), "{message}");
    }

    #[test]
    fn not_found_says_where_the_ids_are() {
        let todo = pick("ffff", "todo", Vec::new()).expect_err("none");
        assert_eq!(
            code(todo),
            (
                "not_found".to_owned(),
                "no todo has an id starting with `ffff` (task list shows the ids)".to_owned()
            )
        );
        let item = pick("ffff", "item", Vec::new()).expect_err("none");
        assert_eq!(
            code(item),
            (
                "not_found".to_owned(),
                "no item has an id starting with `ffff` (day or week shows the ids)".to_owned()
            )
        );
    }
}
