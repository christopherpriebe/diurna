//! Notes: free text attached to an item as a whole or to one day of it.
//!
//! There is a single home for notes, the `item_notes` table (DECISIONS D5).
//! A row with a null `date` is the item's own note (for a series, the note
//! every occurrence shares); a row with a date is that day's note. The note
//! an occurrence shows is both, the series note first and the day note after
//! a blank line ([`Store::effective_note`]), which is also what detaching or
//! duplicating an occurrence gives the new item.

use diurna_core::Date;
use rusqlite::{params, Connection, OptionalExtension};

use crate::columns::SqlDate;
use crate::items::require_item;
use crate::occurrences::check_occurrence;
use crate::{Store, StoreError};

/// The item's own note (the row with a null date), if any.
pub(crate) fn series_note(conn: &Connection, id: &str) -> Result<Option<String>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT body FROM item_notes WHERE item_id = ?1 AND date IS NULL",
            [id],
            |r| r.get(0),
        )
        .optional()?)
}

/// The note for one day of an item, if any.
pub(crate) fn day_note(
    conn: &Connection,
    id: &str,
    date: Date,
) -> Result<Option<String>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT body FROM item_notes WHERE item_id = ?1 AND date = ?2",
            params![id, SqlDate(date)],
            |r| r.get(0),
        )
        .optional()?)
}

/// Stores a note for `id`: the item-level note when `date` is `None`. There
/// must not be one already.
pub(crate) fn insert_note(
    conn: &Connection,
    id: &str,
    date: Option<Date>,
    body: &str,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO item_notes (item_id, date, body) VALUES (?1, ?2, ?3)",
        params![id, date.map(SqlDate), body],
    )?;
    Ok(())
}

/// Joins the notes that exist and are not empty with a blank line.
pub(crate) fn join_notes(notes: impl IntoIterator<Item = Option<String>>) -> String {
    notes
        .into_iter()
        .flatten()
        .filter(|n| !n.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The note shown for the occurrence of `id` on `day`: the series note and the
/// day note joined by a blank line, or an empty string if there is neither.
pub(crate) fn effective_note(conn: &Connection, id: &str, day: Date) -> Result<String, StoreError> {
    Ok(join_notes([
        series_note(conn, id)?,
        day_note(conn, id, day)?,
    ]))
}

/// Deletes the note of `id` for `date` (`None` for the item's own note) and
/// reports whether there was one.
fn delete_note(conn: &Connection, id: &str, date: Option<Date>) -> Result<bool, StoreError> {
    // `IS` compares NULLs as equal, which `=` does not.
    let removed = conn.execute(
        "DELETE FROM item_notes WHERE item_id = ?1 AND date IS ?2",
        params![id, date.map(SqlDate)],
    )?;
    Ok(removed > 0)
}

impl Store {
    /// Sets a note of an item: its own note (the series note, for a series)
    /// when `date` is `None`, otherwise the note for that day of a series,
    /// replacing any existing one.
    ///
    /// A `body` that is empty after trimming deletes the note instead, as the
    /// prototype does for day notes, so blank notes are never stored. Any
    /// other text is stored exactly as given.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] for an unknown id and
    /// [`StoreError::NotASeries`] if `date` is given for a one-off item or
    /// detached copy (they have only their own note, as in the prototype, and
    /// a day note would not follow the item when it is moved), and
    /// [`StoreError::NotAnOccurrence`] if `date` is given and the series does
    /// not occur then (not on its rule's days, or skipped or detached).
    /// Database failures give [`StoreError::Sqlite`]. On error nothing is
    /// changed.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Rule};
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-12")?;
    /// let id = store.create_item(&NewItem {
    ///     type_id: "core/event".into(),
    ///     title: "Gym".into(),
    ///     date: Date::parse("2026-10-05")?,
    ///     start_min: 1080,
    ///     dur_min: 60,
    ///     recur: Some(Rule::Weekly),
    ///     until: None,
    ///     source: None,
    /// })?;
    /// store.set_note(&id, None, "Bring a towel")?;
    /// store.set_note(&id, Some(day), "Leg day")?;
    /// assert_eq!(store.effective_note(&id, day)?, "Bring a towel\n\nLeg day");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn set_note(
        &mut self,
        item_id: &str,
        date: Option<Date>,
        body: &str,
    ) -> Result<(), StoreError> {
        let tx = self.begin_step("Edit note")?;
        let item = require_item(&tx, item_id)?;
        if let Some(date) = date {
            // Day notes are a recurring item's; a one-off has just its own note.
            if !item.is_series() {
                return Err(StoreError::NotASeries(item.id));
            }
            check_occurrence(&tx, &item, date)?;
        }
        delete_note(&tx, item_id, date)?;
        if !body.trim().is_empty() {
            insert_note(&tx, item_id, date, body)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Reads a note of an item: its own note when `date` is `None`, otherwise
    /// the note for that day. `None` if there is no such note (or item).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure.
    pub fn get_note(
        &self,
        item_id: &str,
        date: Option<Date>,
    ) -> Result<Option<String>, StoreError> {
        match date {
            None => series_note(&self.conn, item_id),
            Some(date) => day_note(&self.conn, item_id, date),
        }
    }

    /// Deletes a note of an item (its own when `date` is `None`, otherwise
    /// that day's) and returns whether there was one. Clearing a note that
    /// does not exist is not an error.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure.
    pub fn clear_note(&mut self, item_id: &str, date: Option<Date>) -> Result<bool, StoreError> {
        let tx = self.begin_step("Clear note")?;
        let removed = delete_note(&tx, item_id, date)?;
        tx.commit()?;
        Ok(removed)
    }

    /// The note an occurrence shows: the item's own note, a blank line, then
    /// the day's note. If only one exists it is returned alone, and the result
    /// is empty when there is neither (or the item does not exist). This is
    /// the text a detached or duplicated occurrence starts with.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Rule};
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let (monday, next) = (Date::parse("2026-10-05")?, Date::parse("2026-10-12")?);
    /// let id = store.create_item(&NewItem {
    ///     type_id: "core/event".into(),
    ///     title: "Gym".into(),
    ///     date: monday,
    ///     start_min: 1080,
    ///     dur_min: 60,
    ///     recur: Some(Rule::Weekly),
    ///     until: None,
    ///     source: None,
    /// })?;
    /// assert_eq!(store.effective_note(&id, next)?, "");
    ///
    /// // Only one of the two notes: it is returned alone.
    /// store.set_note(&id, Some(next), "Leg day")?;
    /// assert_eq!(store.effective_note(&id, next)?, "Leg day");
    ///
    /// // Both: the series note first, a blank line, then the day's.
    /// store.set_note(&id, None, "Bring a towel")?;
    /// assert_eq!(store.effective_note(&id, next)?, "Bring a towel\n\nLeg day");
    /// assert_eq!(store.effective_note(&id, monday)?, "Bring a towel");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn effective_note(&self, item_id: &str, date: Date) -> Result<String, StoreError> {
        effective_note(&self.conn, item_id, date)
    }
}
