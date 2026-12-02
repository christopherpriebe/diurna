//! The level list: the plugin's collection `geometry-dash/levels`.
//!
//! One entry per level the user plays. A run, a session's planned level and
//! the `current_level` setting are refs to its entries. Names are not unique
//! in the game; the level ID is, so `level_id` is the collection's `unique`
//! field (entries without an ID are allowed: a level known only by name).
//!
//! Keys of entries are opaque. Entries made in the UI have uuids.
//!
//! The plugin only reads the list from the context's snapshot
//! ([`read_entries`]); everything that writes it is an edit of a command or
//! the app's collection editor.

use diurna_sdk::prelude::*;

use crate::runs::display_name;

/// Full id of the collection.
pub(crate) const LEVELS_ID: &str = "geometry-dash/levels";
/// Entry field: the level's name, the entry's title.
pub(crate) const NAME: &str = "name";
/// Entry field: the level's ID in the game.
pub(crate) const LEVEL_ID: &str = "level_id";
/// Entry field: notes.
pub(crate) const NOTES: &str = "notes";
/// The largest level ID accepted: well below 2^53, so it is exact as a number.
pub(crate) const MAX_LEVEL_ID: f64 = 1e12;
/// The most levels in the list. The snapshot in a context holds as many, so
/// it is always complete.
pub(crate) const MAX_LEVELS: u32 = 5000;

/// The collection's declaration, see the module docs.
pub(crate) fn def() -> CollectionDef {
    CollectionDef::new("levels", "Levels", NAME)
        .field_def(FieldDef::setting(NAME, Kind::text()).label("Name"))
        .field_def(
            FieldDef::setting(
                LEVEL_ID,
                Kind::number().min(1.0).max(MAX_LEVEL_ID).step(1.0),
            )
            .label("Level ID")
            .help("The ID shown in the game"),
        )
        .field_def(FieldDef::setting(NOTES, Kind::text().multiline()).label("Notes"))
        .unique([LEVEL_ID])
        .max_entries(MAX_LEVELS)
}

/// The level ID a number stands for: a whole number from 1 to
/// [`MAX_LEVEL_ID`], else `None`.
pub(crate) fn level_id(n: f64) -> Option<u64> {
    (n.is_finite() && n >= 1.0 && n.fract() == 0.0 && n <= MAX_LEVEL_ID).then_some(n as u64)
}

/// A level of the list, read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LevelEntry {
    /// The entry's key.
    pub key: String,
    /// The level's name (trimmed); the ID's digits, else "Level", when blank.
    pub name: String,
    /// The level's ID, if the entry has one.
    pub id: Option<u64>,
}

/// The entries of the level list in the context's snapshot, in list order.
pub(crate) fn read_entries(ctx: &Context) -> Vec<LevelEntry> {
    let Some(snapshot) = ctx.collections.iter().find(|c| c.id == LEVELS_ID) else {
        return Vec::new();
    };
    snapshot.entries.iter().map(read_entry).collect()
}

/// One entry, read leniently: a `level_id` or `name` that does not fit the
/// declaration (an entry stored before a limit changed) reads as missing.
fn read_entry(entry: &Entry) -> LevelEntry {
    let field = |key: &str| entry.fields.iter().find(|f| f.key == key).map(|f| &f.value);
    let id = match field(LEVEL_ID) {
        Some(FieldValue::Number(n)) => level_id(*n),
        _ => None,
    };
    let name = match field(NAME) {
        Some(FieldValue::Text(t)) if !t.trim().is_empty() => display_name(t.trim()),
        _ => id.map_or_else(|| "Level".to_owned(), |id| id.to_string()),
    };
    LevelEntry {
        key: entry.key.clone(),
        name,
        id,
    }
}
