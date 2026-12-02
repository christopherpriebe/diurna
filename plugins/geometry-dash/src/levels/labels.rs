//! What a level is called: the one naming rule that stats and proposals share.
//!
//! A level is called its entry's name ("Missing level" if the entry is gone).
//! Because names are not unique in the game, a name shared by several levels
//! gets a suffix so they can be told apart: ` #<id>` for a level with an ID,
//! and ` (n)`, its number among the ID-less levels of that name in the list,
//! for one without. The identities themselves are resolved in the parent
//! module.

use super::{LevelRef, Levels};
use crate::collection::LevelEntry;
use crate::runs::key;

/// How a level that is not in the list is called.
const MISSING: &str = "Missing level";

impl Levels {
    /// The level the entry `key` is: the entry's name, "Missing level" for an
    /// entry that is gone.
    pub(crate) fn entry_ref(&self, key: &str) -> LevelRef {
        let name = self
            .entry(key)
            .map_or(MISSING.to_owned(), |e| e.name.clone());
        LevelRef {
            key: key.to_owned(),
            name,
        }
    }

    /// `level` as a stat or a proposal says it (one rule for both): its name,
    /// with ` #<id>` when another level has the same name, and for a level
    /// without an ID that shares its name with other levels without one, its
    /// number among them in the list (`Deadlocked (2)`).
    pub(crate) fn display(&self, level: &LevelRef) -> String {
        self.label(&level.key, &level.name)
    }

    /// [`Levels::display`] for a level known by its entry `key` and `name`.
    pub(crate) fn label(&self, entry_key: &str, name: &str) -> String {
        if !self.is_ambiguous(name) {
            return name.to_owned();
        }
        if let Some(id) = self.id_of(entry_key) {
            return format!("{name} #{id}");
        }
        let by_name = key(name);
        let same: Vec<&LevelEntry> = self.idless_entries(&by_name).collect();
        match same.iter().position(|e| e.key == entry_key) {
            Some(at) if same.len() > 1 => format!("{name} ({})", at + 1),
            _ => name.to_owned(),
        }
    }

    /// Whether `name` goes with more than one level of the list.
    pub(crate) fn is_ambiguous(&self, name: &str) -> bool {
        let by_name = key(name);
        self.entries
            .iter()
            .filter(|e| key(&e.name) == by_name)
            .count()
            > 1
    }

    /// The entries without an ID whose name has the name key `by_name`, in
    /// list order.
    fn idless_entries<'a>(&'a self, by_name: &'a str) -> impl Iterator<Item = &'a LevelEntry> {
        self.entries
            .iter()
            .filter(move |e| e.id.is_none() && key(&e.name) == by_name)
    }
}
