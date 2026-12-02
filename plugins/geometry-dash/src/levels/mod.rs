//! Which level a run belongs to.
//!
//! A level is an entry of the level list (`collection.rs`), and its identity
//! is the entry's key; the level ID is an attribute of the entry. A run's
//! `level`, a session's planned level and the `current_level` setting are refs
//! to the entry. A ref to an entry that is gone reads as "Missing level"
//! (D54).
//!
//! What a level is called, one rule for stats and proposals, is in `labels.rs`.

use crate::collection::LevelEntry;

mod labels;

/// A level as the settings and the plan name it: how to find it among the
/// levels played, and what to call it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LevelRef {
    /// Its identity: the key of its entry in the level list.
    pub key: String,
    /// Its name.
    pub name: String,
}

/// What the level list says about the levels.
#[derive(Debug, Default)]
pub(crate) struct Levels {
    /// The level list, in list order.
    entries: Vec<LevelEntry>,
}

impl Levels {
    /// The levels of the level list `entries`.
    pub(crate) fn new(entries: Vec<LevelEntry>) -> Levels {
        Levels { entries }
    }

    /// The entry with `key`.
    pub(crate) fn entry(&self, key: &str) -> Option<&LevelEntry> {
        self.entries.iter().find(|e| e.key == key)
    }

    /// The ID of the level with entry `key`, if it has one.
    pub(crate) fn id_of(&self, key: &str) -> Option<u64> {
        self.entry(key).and_then(|e| e.id)
    }
}
