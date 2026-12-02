//! The ids the host gives the items it shows to plugins.
//!
//! A plugin refers to an item by id only, in the [`Warning::item_id`]s it
//! returns. The id has to say which occurrence is meant, because a recurring
//! series has one stored id and many occurrences, and it must stay the same
//! across recomputes so warnings and cached timing results stay attached to
//! the right thing. The scheme:
//!
//! | Item | Id | Example |
//! | --- | --- | --- |
//! | occurrence of a recurring series | `<item id>@<date>` | `3f2a...@2026-10-12` |
//! | one-off item or detached copy | `<item id>` | `9c1e...` |
//! | standing proposal, materialised (D22) | `proposal:<plugin>:<key>` | `proposal:core-sleep:sleep:2026-10-12` |
//!
//! [`parse`] reverses it, which is how the app maps a warning back to what the
//! user sees. Stored item ids are generated uuids, so they contain neither
//! `@` nor a proposal prefix; plugin ids contain no `:`, so a proposal id is
//! split at its first `:` after the prefix and the key may contain anything.
//!
//! # Examples
//!
//! ```
//! use diurna_host::item_id::{self, ItemRef};
//! use diurna_sdk::Date;
//!
//! let day = Date::new(2026, 10, 12)?;
//! let id = item_id::occurrence("3f2a", day);
//! assert_eq!(id, "3f2a@2026-10-12");
//! assert_eq!(item_id::parse(&id), ItemRef::Occurrence { item_id: "3f2a".into(), date: day });
//!
//! let id = item_id::proposal("core-sleep", "sleep:2026-10-12");
//! assert_eq!(
//!     item_id::parse(&id),
//!     ItemRef::Proposal { plugin: "core-sleep".into(), key: "sleep:2026-10-12".into() },
//! );
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! [`Warning::item_id`]: diurna_sdk::Warning::item_id

use diurna_sdk::Date;

use crate::CalendarEntry;

/// Starts the id of every materialised standing proposal.
const PROPOSAL_PREFIX: &str = "proposal:";

/// The id of the item built from `entry`: [`occurrence`] for a series
/// occurrence, the stored id otherwise.
pub fn of_entry(entry: &CalendarEntry) -> String {
    if entry.recurring {
        occurrence(&entry.item_id, entry.date)
    } else {
        entry.item_id.clone()
    }
}

/// The id of the occurrence of series `item_id` on `date`.
pub fn occurrence(item_id: &str, date: Date) -> String {
    format!("{item_id}@{date}")
}

/// The id of the item that stands for the proposal `key` of `plugin`.
pub fn proposal(plugin: &str, key: &str) -> String {
    format!("{PROPOSAL_PREFIX}{plugin}:{key}")
}

/// What an item id refers to, see [`parse`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemRef {
    /// A one-off item or detached copy, by stored id.
    Item {
        /// The stored item id.
        id: String,
    },
    /// One occurrence of a recurring series.
    Occurrence {
        /// The stored id of the series.
        item_id: String,
        /// The day of the occurrence.
        date: Date,
    },
    /// A standing proposal shown as an item.
    Proposal {
        /// The proposing plugin.
        plugin: String,
        /// The proposal key.
        key: String,
    },
}

/// Reads an id made by [`of_entry`], [`occurrence`] or [`proposal`].
///
/// Anything that is neither a proposal id nor ends in `@<valid date>` is a
/// plain [`ItemRef::Item`].
pub fn parse(id: &str) -> ItemRef {
    if let Some((plugin, key)) = id
        .strip_prefix(PROPOSAL_PREFIX)
        .and_then(|rest| rest.split_once(':'))
    {
        return ItemRef::Proposal {
            plugin: plugin.to_owned(),
            key: key.to_owned(),
        };
    }
    if let Some((item_id, date)) = id.rsplit_once('@') {
        if let Ok(date) = Date::parse(date) {
            return ItemRef::Occurrence {
                item_id: item_id.to_owned(),
                date,
            };
        }
    }
    ItemRef::Item { id: id.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        let date = Date::new(2026, 10, 12).unwrap();
        assert_eq!(
            parse(&occurrence("abc", date)),
            ItemRef::Occurrence {
                item_id: "abc".into(),
                date
            }
        );
        assert_eq!(parse("abc"), ItemRef::Item { id: "abc".into() });
        assert_eq!(
            parse(&proposal("core-sleep", "sleep:2026-10-12")),
            ItemRef::Proposal {
                plugin: "core-sleep".into(),
                key: "sleep:2026-10-12".into()
            }
        );
        // Not a date after the `@`: a plain item.
        assert_eq!(parse("a@b"), ItemRef::Item { id: "a@b".into() });
    }
}
