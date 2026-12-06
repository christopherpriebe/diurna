//! Error type for the store crate.

use diurna_core::tasks::{MAX_SPLIT_THRESHOLD_MIN, MIN_SPLIT_THRESHOLD_MIN};
use diurna_core::{CoreError, Date};
use thiserror::Error;

/// Errors raised while opening or querying the database.
#[derive(Debug, Error)]
pub enum StoreError {
    /// An error reported by SQLite. This includes violations of the schema's
    /// constraints, which the store's own checks (see
    /// [`StoreError::InvalidInput`]) are meant to catch first, so one that
    /// reaches the caller points at a bug.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// The database was made by an older build of Diurna. Diurna keeps no
    /// backwards compatibility for its database (D66): it is not migrated, the
    /// user deletes it and starts fresh.
    #[error("this database was made by an older build of Diurna; delete it to start fresh")]
    DatabaseTooOld,
    /// A database made before D77 has the search triggers that scan the whole
    /// index; opening it brings them to the current shape, and that failed. The
    /// repair runs in one transaction, so the database is as it was.
    #[error("could not bring the search index up to date (the database was not changed): {0}")]
    SearchRowMapRepair(#[source] rusqlite::Error),
    /// The file is a SQLite database, but not one of Diurna's: it carries
    /// another application's id, or it has tables and no id. It is left
    /// untouched.
    #[error("this file is a database, but not one made by Diurna; it was not changed")]
    NotADiurnaDatabase,
    /// The database was written by a newer version of Diurna.
    #[error("database schema version {found} is newer than the supported version {supported}")]
    SchemaTooNew {
        /// Version stored in the database.
        found: u32,
        /// Highest version this build understands.
        supported: u32,
    },
    /// A stored row passed the schema's checks but does not describe a valid
    /// domain value, for example a date such as `2026-13-45` (the schema only
    /// checks the `YYYY-MM-DD` shape). Queries stop with this error rather
    /// than skipping the row, so corruption is never hidden.
    #[error("malformed {table} row {key:?}: {source}")]
    MalformedRow {
        /// The table the row came from.
        table: &'static str,
        /// The row's key, such as the item id, or `series_id@date` for an
        /// exception.
        key: String,
        /// Why the row could not be read.
        #[source]
        source: CoreError,
    },
    /// No item has this id.
    #[error("no item with id {0:?}")]
    ItemNotFound(String),
    /// The operation needs a recurring series, but the item is a one-off.
    #[error("item {0:?} is not a recurring series")]
    NotASeries(String),
    /// The operation needs a one-off (or detached) item, but the item is a
    /// recurring series. Detach the occurrence first.
    #[error("item {0:?} is a recurring series")]
    IsASeries(String),
    /// The item has no occurrence on this date. For a series the rule does not
    /// match, the date is outside its range, or it was skipped or detached
    /// already; a one-off item occurs only on its own date.
    #[error("item {item_id:?} has no occurrence on {date}")]
    NotAnOccurrence {
        /// The item id.
        item_id: String,
        /// The requested date.
        date: Date,
    },
    /// The item is not a detached copy of a series occurrence.
    #[error("item {0:?} is not a detached copy of a series occurrence")]
    NotDetached(String),
    /// A series' last day is before its first day.
    #[error("series end {until} is before its start {date}")]
    InvalidUntil {
        /// The series' first day.
        date: Date,
        /// The rejected last day.
        until: Date,
    },
    /// An actual span must end after it starts.
    #[error("actual span {start}..{end} does not end after it starts")]
    InvalidActual {
        /// The rejected start, in minutes from midnight.
        start: i32,
        /// The rejected end, in minutes from midnight.
        end: i32,
    },
    /// No todo has this id.
    #[error("no todo with id {0:?}")]
    TodoNotFound(String),
    /// A todo's text is empty once trimmed.
    #[error("a todo needs some text")]
    EmptyTodo,
    /// A todo's estimate is outside 1 to 1440 minutes.
    #[error("estimate of {0} minutes is outside 1 to 1440")]
    InvalidEstimate(u32),
    /// The "Split todos longer than" threshold is outside
    /// [`MIN_SPLIT_THRESHOLD_MIN`] to [`MAX_SPLIT_THRESHOLD_MIN`] minutes.
    #[error(
        "the split threshold must be {min} to {max} minutes or off, not {0}",
        min = MIN_SPLIT_THRESHOLD_MIN,
        max = MAX_SPLIT_THRESHOLD_MIN
    )]
    InvalidSplitThreshold(u32),
    /// Moving a todo under itself or one of its own descendants would make a
    /// cycle in the todo tree.
    #[error("moving todo {0:?} there would make a cycle")]
    TodoCycle(String),
    /// A todo (or the subtree being moved) would end up deeper than the 32
    /// levels a todo tree may have.
    #[error("todo {0:?} would be deeper than 32 levels")]
    TodoTooDeep(String),
    /// A todo with open subtasks cannot be newly linked to a block: link its
    /// subtasks (or let the link cover them by linking the parent first).
    #[error("todo {0:?} has open subtasks and cannot be linked")]
    HasOpenChildren(String),
    /// The newest undo step could not be replayed, typically because rows it
    /// restores were changed outside the store's methods since it was
    /// recorded. Nothing was changed, and the step was **discarded** from the
    /// history so that it cannot block the older steps; the next
    /// [`Store::undo`](crate::Store::undo) reverts the one before it.
    #[error("could not undo \"{label}\" (the step was discarded): {source}")]
    UndoFailed {
        /// The label of the discarded step.
        label: String,
        /// Why replaying it failed.
        #[source]
        source: rusqlite::Error,
    },
    /// [`Store::undo_if`](crate::Store::undo_if) was asked for a step that is
    /// not the newest: a later change was recorded since, the step was undone
    /// already, or there is no history. Nothing was changed.
    #[error("step {step} is no longer the latest change: a later change came first")]
    UndoSuperseded {
        /// The step that was asked for.
        step: i64,
    },
    /// A value was refused before it reached the database: an empty item
    /// type id or proposal source, or a start or duration out of range
    /// (negative, a start after the end of the next day, a duration over a
    /// day, or a start and duration that together end after the end of the
    /// next day). The schema's `CHECK`s stay as a backstop, but a violation of
    /// one is a bug and surfaces as [`StoreError::Sqlite`].
    #[error("invalid {field}: {reason}")]
    InvalidInput {
        /// The field that was refused, such as `dur_min`.
        field: &'static str,
        /// Why, in a few words.
        reason: &'static str,
    },
    /// A plugin field, setting or dismissal was refused before it was
    /// written: an empty plugin or key, a number that is not finite, or a
    /// field written to the phase `both` (a stored value is `plan` or
    /// `actual`).
    #[error("invalid plugin data: {0}")]
    InvalidPluginData(String),
    /// A stored plugin value passed the schema's `json_valid` check but is not
    /// a field value, so it cannot be read back. Queries stop with this error
    /// rather than skipping the row, so corruption is never hidden.
    #[error("malformed {table} row {key:?}: {detail}")]
    MalformedValue {
        /// The table the row came from.
        table: &'static str,
        /// The row's key, such as `item@date/plugin.key`.
        key: String,
        /// Why the value could not be read.
        detail: String,
    },
    /// A backup target that cannot be used: not an absolute path, not valid
    /// UTF-8, or a file that already exists (a backup never overwrites).
    #[error("invalid backup path: {0}")]
    InvalidBackupPath(String),
    /// Another entry of the collection already has the same value in a field
    /// the collection declares `unique`.
    #[error("{collection}: another entry already has this {field}")]
    NotUnique {
        /// The collection id.
        collection: String,
        /// The `unique` field whose value is taken.
        field: String,
        /// The key of the entry that has the value.
        existing: String,
    },
    /// The collection already holds as many entries as it allows.
    #[error("{collection} is full (at most {max} entries)")]
    CollectionFull {
        /// The collection id.
        collection: String,
        /// Its `max_entries`.
        max: u32,
    },
    /// The collection has no entry with this key.
    #[error("{collection} has no entry {key:?}")]
    EntryNotFound {
        /// The collection id.
        collection: String,
        /// The missing key.
        key: String,
    },
    /// Date arithmetic left the supported calendar range.
    #[error("date out of range: {0}")]
    Date(#[from] CoreError),
}

impl StoreError {
    /// Whether the file itself is the problem: it is not a SQLite database,
    /// SQLite finds it corrupt, or it is another application's database
    /// ([`StoreError::NotADiurnaDatabase`]). The app offers to move such a file
    /// aside and start fresh (D129). A database of an older or newer build, a
    /// locked or unreadable file and every other error are not damaged files.
    pub fn is_damaged_file(&self) -> bool {
        match self {
            StoreError::NotADiurnaDatabase => true,
            StoreError::Sqlite(rusqlite::Error::SqliteFailure(e, _)) => matches!(
                e.code,
                rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt
            ),
            _ => false,
        }
    }
}
