//! The registry of per-day tables: the tables whose rows belong to an item on
//! one day, and what each structural operation does with them.
//!
//! Detach, split, move, restore, skip and promoting plan fields (all in
//! `scoped.rs`) used to list their tables by hand, so a new per-day table had
//! to be added to several places and forgetting one lost data silently. Now
//! each table is one [`DayTable`] entry in [`DAY_TABLES`] with a typed setting
//! per operation, and the operations here ([`detach_rows`], [`split_rows`],
//! [`move_day_rows`], [`restore_rows`], [`skip_rows`], [`promote_plan_rows`])
//! walk the registry. Each operation has its own type ([`DetachDay`],
//! [`DetachSeriesRows`], [`RestoreRows`] or a plain `bool`), so it matches
//! exhaustively and a setting it cannot honour cannot be written. What does
//! not fit the registry stays as explicit code next to the call in `scoped.rs`
//! and is marked `Explicit` in the entry:
//!
//! - the running timer, a pair of columns on `items`;
//! - `todos`, which link to a block through `block_id`/`block_date` and can
//!   be unlinked;
//! - `item_exceptions`, which belong to the series, not to a day of it;
//! - the note, which detach merges, end-of-series merges and restore splits.
//!
//! Ending a series is not an operation of the registry: it leaves the rows of
//! the other days where they are (keyed by their dates and never shown), as
//! the prototype does, and only merges the day's note by hand.
//!
//! # Adding a table keyed to `items`
//!
//! Every table with a foreign key to `items` must be classified; the test
//! `every_table_keyed_to_items_is_classified` reads the baseline and fails
//! until it is, so the step cannot be forgotten. A table is
//! *per-day* if its rows belong to an item on one day (an `item_id` and a
//! nullable `date` column). To add one:
//!
//! 1. Add the table to `baseline.sql` (a schema change, see the schema
//!    module), with an `ON DELETE CASCADE` key `item_id` to `items`.
//! 2. Add a `const` entry here and list it in [`DAY_TABLES`]. Fill in every
//!    setting; the doc comments on [`DayTable`] and its types say what each
//!    means for each operation.
//! 3. If a per-day table cannot be described by the settings, list it in
//!    `BY_HAND` in the `tests` module with a one-line reason and handle it in
//!    `scoped.rs`, with a comment.
//! 4. If the table is keyed to `items` but is not per-day, list it in
//!    `NOT_PER_DAY` there, with the reason.
//! 5. Update the tables in the `scoped` and crate documentation.
//!
//! The undo round-trip tests then show whether the new rows survive undoing
//! each operation.

use diurna_core::Date;
use rusqlite::{params, Connection};

use crate::columns::SqlDate;
use crate::StoreError;

/// One day of one item: the key under which per-day data is stored.
///
/// The day is bound as its stored `YYYY-MM-DD` text ([`SqlDate`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ItemDay<'a> {
    pub(crate) id: &'a str,
    pub(crate) day: Date,
}

impl<'a> ItemDay<'a> {
    /// The key for item `id` on `day`.
    pub(crate) fn new(id: &'a str, day: Date) -> Self {
        Self { id, day }
    }

    /// Whether `other` is the very same item and day.
    fn is(self, other: ItemDay) -> bool {
        self.id == other.id && self.day == other.day
    }
}

/// Detach: what happens to the series' rows of the detached day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetachDay {
    /// The rows are re-keyed to the new one-off. Rows it already holds that are
    /// the same logical row (see [`DayTable::same_row`]) are replaced by the
    /// arriving ones; the others stay.
    Move,
    /// The rows are deleted; `scoped.rs` has already folded them into the
    /// one-off by hand.
    Delete,
}

/// Detach: what the new one-off gets of the series-level rows (null date).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetachSeriesRows {
    /// The table has no series-level rows, or the one-off gets none.
    None,
    /// The one-off receives copies; the series keeps its own.
    Copy,
    /// `scoped.rs` handles them by hand, next to the call.
    Explicit,
}

/// Restore: what happens to the rows of the day on the series when the
/// detached copy's rows come back to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RestoreRows {
    /// The rows are re-keyed to the series after every row the series holds on
    /// the day has been deleted: the copy's data is the day's data.
    Replace,
    /// The rows are re-keyed to the series, replacing only rows that are the
    /// same logical row (see [`DayTable::same_row`]); the series' others stay.
    /// A skip is a set entry, so a union loses nothing.
    Merge,
    /// `scoped.rs` handles the table by hand, next to the call.
    Explicit,
}

/// A per-day table and what each structural operation does with its rows.
///
/// Every table is keyed by an `item_id` column and a `date` column holding a
/// stored `YYYY-MM-DD` day; rows with a null date (only `item_fields` and
/// `item_notes` have them) belong to the item as a whole and never match a
/// day.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DayTable {
    /// The table name.
    pub(crate) name: &'static str,
    /// The columns besides the item and the day, copied with series-level
    /// rows. Empty for tables without such rows.
    pub(crate) payload: &'static [&'static str],
    /// What makes two rows of one item the same logical row when their days
    /// are compared, as SQL over the aliases `t` and `f`. A day holds at most
    /// one actual and one note; for fields it holds one value per plugin, key
    /// and phase; for a fill skip, one per todo.
    pub(crate) same_row: &'static str,
    /// Whether the table has a `phase` column, so that
    /// [`promote_plan_rows`] applies to it.
    pub(crate) plan_phase: bool,
    /// Detach: the day's rows, from the series to the new one-off.
    pub(crate) detach: DetachDay,
    /// Detach: the series-level rows, to the new one-off.
    pub(crate) detach_series_rows: DetachSeriesRows,
    /// Split: whether the rows dated on or after the cut go to the new series
    /// (otherwise they stay).
    pub(crate) follows_split: bool,
    /// Split: whether the new series gets copies of the series-level rows.
    pub(crate) split_copies_series_rows: bool,
    /// Moving a one-off to another day: whether its own day's rows go with it
    /// (otherwise they stay on the old day).
    pub(crate) follows_move: bool,
    /// Restore: the detached copy's rows, back to the series on the day.
    pub(crate) restore: RestoreRows,
    /// Skipping an occurrence: whether the occurrence's rows are deleted
    /// (otherwise they stay).
    pub(crate) deleted_on_skip: bool,
}

/// The daily actual: at most one per item and day.
pub(crate) const ACTUALS: DayTable = DayTable {
    name: "item_actuals",
    payload: &[],
    same_row: "1",
    plan_phase: false,
    detach: DetachDay::Move,
    detach_series_rows: DetachSeriesRows::None,
    follows_split: true,
    split_copies_series_rows: false,
    follows_move: true,
    restore: RestoreRows::Replace,
    deleted_on_skip: true,
};

/// Notes: the item's own (null date) and one per day. Detach merges the
/// series and day notes into the copy's own, ending a series merges the day
/// note into the item's, and restore splits the copy's note again, so those
/// three are by hand; the rest follows the registry.
pub(crate) const NOTES: DayTable = DayTable {
    name: "item_notes",
    payload: &["body"],
    same_row: "1",
    plan_phase: false,
    detach: DetachDay::Delete,
    detach_series_rows: DetachSeriesRows::Explicit,
    follows_split: true,
    split_copies_series_rows: true,
    follows_move: false,
    restore: RestoreRows::Explicit,
    deleted_on_skip: true,
};

/// Plugin fields: the item's own (null date) and one per day, plugin, key and
/// phase.
pub(crate) const FIELDS: DayTable = DayTable {
    name: "item_fields",
    payload: &["plugin", "key", "phase", "value_json"],
    same_row: "f.plugin = t.plugin AND f.key = t.key AND f.phase = t.phase",
    plan_phase: true,
    detach: DetachDay::Move,
    detach_series_rows: DetachSeriesRows::Copy,
    follows_split: true,
    split_copies_series_rows: true,
    follows_move: true,
    restore: RestoreRows::Replace,
    deleted_on_skip: true,
};

/// The occurrences a todo was refused for ("Not in this block"). The skip
/// names a block occurrence, so it follows the occurrence: to the one-off a
/// detach creates, to the series a split starts, to a new day when the
/// occurrence moves and back on restore. It is dropped with a skipped
/// occurrence. A restore merges the copy's skips into the series' own rather
/// than replacing them, since a skip is a set entry and a union loses nothing.
pub(crate) const FILL_SKIPS: DayTable = DayTable {
    name: "todo_fill_skips",
    payload: &[],
    same_row: "f.todo_id = t.todo_id",
    plan_phase: false,
    detach: DetachDay::Move,
    detach_series_rows: DetachSeriesRows::None,
    follows_split: true,
    split_copies_series_rows: false,
    follows_move: true,
    restore: RestoreRows::Merge,
    deleted_on_skip: true,
};

/// Every per-day table the registry drives, in the order operations visit
/// them.
pub(crate) const DAY_TABLES: [DayTable; 4] = [ACTUALS, NOTES, FIELDS, FILL_SKIPS];

// ---------------------------------------------------------------------------
// Statements on one table.
// ---------------------------------------------------------------------------

impl DayTable {
    /// Deletes the rows stored for `at`.
    pub(crate) fn delete_day(&self, conn: &Connection, at: ItemDay) -> Result<(), StoreError> {
        conn.execute(
            &format!("DELETE FROM {} WHERE item_id = ?1 AND date = ?2", self.name),
            params![at.id, SqlDate(at.day)],
        )?;
        Ok(())
    }

    /// Re-keys the rows stored for `from` so they belong to `to`.
    fn retarget_day(
        &self,
        conn: &Connection,
        from: ItemDay,
        to: ItemDay,
    ) -> Result<(), StoreError> {
        conn.execute(
            &format!(
                "UPDATE {} SET item_id = ?1, date = ?2 WHERE item_id = ?3 AND date = ?4",
                self.name
            ),
            params![to.id, SqlDate(to.day), from.id, SqlDate(from.day)],
        )?;
        Ok(())
    }

    /// Deletes the rows of `replaced` that have a counterpart (see
    /// [`DayTable::same_row`]) on `by`, so that re-keying the rows of `by`
    /// onto `replaced` cannot collide with them. Rows of `replaced` without a
    /// counterpart stay.
    fn delete_replaced_by(
        &self,
        conn: &Connection,
        replaced: ItemDay,
        by: ItemDay,
    ) -> Result<(), StoreError> {
        conn.execute(
            &format!(
                "DELETE FROM {name} AS t WHERE t.item_id = ?1 AND t.date = ?2
                 AND EXISTS (SELECT 1 FROM {name} AS f
                             WHERE f.item_id = ?3 AND f.date = ?4 AND {same})",
                name = self.name,
                same = self.same_row
            ),
            params![replaced.id, SqlDate(replaced.day), by.id, SqlDate(by.day)],
        )?;
        Ok(())
    }

    /// The rows of `from` replace their counterparts on `to` and are re-keyed
    /// there. Nothing to do when both are the same.
    fn move_day_rows(
        &self,
        conn: &Connection,
        from: ItemDay,
        to: ItemDay,
    ) -> Result<(), StoreError> {
        if from.is(to) {
            return Ok(());
        }
        self.delete_replaced_by(conn, to, from)?;
        self.retarget_day(conn, from, to)
    }

    /// Copies the series-level (null date) rows of `from` to `to`.
    fn copy_series_rows(&self, conn: &Connection, from: &str, to: &str) -> Result<(), StoreError> {
        let columns = self.payload.join(", ");
        conn.execute(
            &format!(
                "INSERT INTO {name} (item_id, date, {columns})
                 SELECT ?2, NULL, {columns} FROM {name} WHERE item_id = ?1 AND date IS NULL",
                name = self.name
            ),
            params![from, to],
        )?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// The operations.
// ---------------------------------------------------------------------------

/// Detach: gives the new one-off `to` the series-level rows (as copies) and
/// the dated rows of `from`, which is the series on the day that is detached.
/// `to` is dated the same day.
pub(crate) fn detach_rows(conn: &Connection, from: ItemDay, to: ItemDay) -> Result<(), StoreError> {
    for table in &DAY_TABLES {
        match table.detach_series_rows {
            DetachSeriesRows::Copy => table.copy_series_rows(conn, from.id, to.id)?,
            DetachSeriesRows::None | DetachSeriesRows::Explicit => {}
        }
        match table.detach {
            DetachDay::Move => table.move_day_rows(conn, from, to)?,
            DetachDay::Delete => table.delete_day(conn, from)?,
        }
    }
    Ok(())
}

/// Split: gives the new series `new_id` the series-level rows (as copies) and
/// every row of `old_id` dated on or after `cut`.
pub(crate) fn split_rows(
    conn: &Connection,
    old_id: &str,
    new_id: &str,
    cut: Date,
) -> Result<(), StoreError> {
    for table in &DAY_TABLES {
        if table.split_copies_series_rows {
            table.copy_series_rows(conn, old_id, new_id)?;
        }
        if table.follows_split {
            // The new series is fresh, so nothing there can collide.
            conn.execute(
                &format!(
                    "UPDATE {} SET item_id = ?1 WHERE item_id = ?2 AND date >= ?3",
                    table.name
                ),
                params![new_id, old_id, SqlDate(cut)],
            )?;
        }
    }
    Ok(())
}

/// Moving a one-off: re-keys its rows of day `from` to day `to` (same item).
pub(crate) fn move_day_rows(
    conn: &Connection,
    from: ItemDay,
    to: ItemDay,
) -> Result<(), StoreError> {
    for table in DAY_TABLES.iter().filter(|t| t.follows_move) {
        table.move_day_rows(conn, from, to)?;
    }
    Ok(())
}

/// Restore: gives the series `to` the rows of the detached copy `from`.
pub(crate) fn restore_rows(
    conn: &Connection,
    from: ItemDay,
    to: ItemDay,
) -> Result<(), StoreError> {
    for table in &DAY_TABLES {
        match table.restore {
            RestoreRows::Replace => {
                table.delete_day(conn, to)?;
                table.retarget_day(conn, from, to)?;
            }
            RestoreRows::Merge => table.move_day_rows(conn, from, to)?,
            RestoreRows::Explicit => {}
        }
    }
    Ok(())
}

/// Skipping an occurrence: removes what is stored for it.
pub(crate) fn skip_rows(conn: &Connection, at: ItemDay) -> Result<(), StoreError> {
    for table in DAY_TABLES.iter().filter(|t| t.deleted_on_skip) {
        table.delete_day(conn, at)?;
    }
    Ok(())
}

/// Making a one-off a series: its plan-phase rows dated `day` (its own date,
/// where a one-off keeps them) become series-level, replacing undated rows of
/// the same logical row. Actual-phase rows stay dated. Applies to the tables
/// with a [`DayTable::plan_phase`].
pub(crate) fn promote_plan_rows(conn: &Connection, id: &str, day: Date) -> Result<(), StoreError> {
    for table in DAY_TABLES.iter().filter(|t| t.plan_phase) {
        conn.execute(
            &format!(
                "DELETE FROM {name} AS t WHERE t.item_id = ?1 AND t.date IS NULL AND t.phase = 'plan'
                 AND EXISTS (SELECT 1 FROM {name} AS f
                             WHERE f.item_id = t.item_id AND f.date = ?2 AND f.phase = 'plan'
                               AND {same})",
                name = table.name,
                same = table.same_row
            ),
            params![id, SqlDate(day)],
        )?;
        conn.execute(
            &format!(
                "UPDATE {} SET date = NULL WHERE item_id = ?1 AND date = ?2 AND phase = 'plan'",
                table.name
            ),
            params![id, SqlDate(day)],
        )?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;

    /// Tables keyed to `items` that hold per-day rows but are handled by
    /// explicit code instead of the registry, each with the reason.
    const BY_HAND: [(&str, &str); 2] = [
        (
            "item_exceptions",
            "belongs to the series, not to a day of it: detach adds one, split moves the later ones, skip adds one, restore removes one",
        ),
        (
            "todos",
            "links to a block through block_id and block_date; moved with the block, unlinked by skip and end of series, and kept by restore whatever its day",
        ),
    ];

    /// Tables keyed to `items` whose rows are not per-day data at all, each
    /// with the reason. Empty today: every such table is per-day. A table
    /// belongs here when the item is its owner but no row belongs to a day, so
    /// that classifying it is a decision and not an oversight.
    const NOT_PER_DAY: [(&str, &str); 0] = [];

    /// The names `pragma_table_info` reports for `table`.
    fn columns(conn: &Connection, table: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM pragma_table_info(?1)")
            .unwrap();
        let names = stmt
            .query_map([table], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        names
    }

    /// The tables with a foreign key to `items`, read from the schema, as
    /// `(table, foreign key column)`.
    fn keyed_to_items(conn: &Connection) -> Vec<(String, String)> {
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT m.name, fk.\"from\" FROM sqlite_master AS m, pragma_foreign_key_list(m.name) AS fk
                 WHERE m.type = 'table' AND lower(fk.\"table\") = 'items' ORDER BY m.name",
            )
            .unwrap();
        let keyed = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        keyed
    }

    /// The tables keyed to `items` that are in none of the three lists.
    fn unclassified(conn: &Connection) -> Vec<String> {
        let mut missing: Vec<String> = keyed_to_items(conn)
            .into_iter()
            .map(|(table, _)| table)
            .filter(|table| {
                !DAY_TABLES.iter().any(|t| t.name == table)
                    && !BY_HAND.iter().any(|(name, _)| name == table)
                    && !NOT_PER_DAY.iter().any(|(name, _)| name == table)
            })
            .collect();
        missing.dedup();
        missing
    }

    #[test]
    fn every_table_keyed_to_items_is_classified() {
        let store = Store::open_in_memory().unwrap();
        let conn = store.conn();
        assert_eq!(
            unclassified(conn),
            Vec::<String>::new(),
            "a table with a key to items is in none of DAY_TABLES, BY_HAND and NOT_PER_DAY"
        );

        // The registry names real tables, keyed to items through `item_id`,
        // with the columns it says.
        let found = keyed_to_items(conn);
        for table in &DAY_TABLES {
            assert!(
                found
                    .iter()
                    .any(|(name, key)| name == table.name && key == "item_id"),
                "{} is not keyed to items through item_id",
                table.name
            );
            let cols = columns(conn, table.name);
            for needed in ["date"].iter().chain(table.payload) {
                assert!(
                    cols.iter().any(|c| c == needed),
                    "{} has no column {needed}",
                    table.name
                );
            }
            assert_eq!(
                table.plan_phase,
                cols.iter().any(|c| c == "phase"),
                "{}: plan_phase must match the phase column",
                table.name
            );
            let copies_series_rows = table.split_copies_series_rows
                || table.detach_series_rows == DetachSeriesRows::Copy;
            assert!(
                !copies_series_rows || !table.payload.is_empty(),
                "{}: copying series-level rows needs payload columns",
                table.name
            );
        }

        // The other lists name real tables, each in one list only.
        let mut seen: Vec<&str> = DAY_TABLES.iter().map(|t| t.name).collect();
        for (name, reason) in BY_HAND.iter().chain(&NOT_PER_DAY) {
            assert!(
                found.iter().any(|(table, _)| table == name),
                "{name} is on a list but is not keyed to items"
            );
            assert!(!reason.is_empty(), "{name} has no reason");
            assert!(!seen.contains(name), "{name} is in two lists");
            seen.push(name);
        }
    }

    #[test]
    fn classification_check_fails_for_a_new_table() {
        let store = Store::open_in_memory().unwrap();
        store
            .conn()
            .execute_batch(
                "CREATE TABLE item_reminders (
                     item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
                     date TEXT NOT NULL
                 );
                 CREATE TABLE item_labels (
                     item_id TEXT NOT NULL REFERENCES ITEMS(id) ON DELETE CASCADE,
                     label TEXT NOT NULL
                 );
                 CREATE TABLE item_unrelated (name TEXT NOT NULL);",
            )
            .unwrap();
        // Any table keyed to items is caught, with a date column or without,
        // whatever the case of the referenced name.
        assert_eq!(
            unclassified(store.conn()),
            ["item_labels", "item_reminders"]
        );
    }
}
