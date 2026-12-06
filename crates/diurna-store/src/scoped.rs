//! Edits that touch one occurrence of a recurring series, and the helpers
//! around them: scoped edits, moving, skipping, restoring and changing a
//! series' rule.
//!
//! These are ports of the prototype's `editTarget`, `moveSingle`, `skip` and
//! `restore`. Every public operation runs in one IMMEDIATE transaction, so a
//! failure half way (for example the schema rejecting the edit) leaves the
//! database exactly as it was.
//!
//! # The scope model
//!
//! A recurring series is one `items` row plus a rule; its occurrences are
//! computed, not stored. Editing "an occurrence" therefore means choosing how
//! far the edit reaches, which is the [`EditScope`] (`This` detaches the day
//! into a one-off, `Future` splits the series, `All` edits the row). A
//! one-off item has no occurrences to choose between, so every scope edits it
//! directly.
//!
//! # What moves with an occurrence
//!
//! Per-occurrence data lives in the per-day tables (`item_actuals`,
//! `item_notes`, `item_fields` and `todo_fill_skips`; rows with a null date
//! belong to the series as a whole), in `todos` (linked by `block_id` and
//! `block_date`) and in the running timer on the `items` row. The per-day
//! tables are described once, in the registry of the `day_tables` module,
//! with a typed setting per operation; every operation here walks it, and its
//! rustdoc says how to add a table. The todos, the exceptions and the timer
//! are handled by explicit code in this module, marked "Not per-day tables".
//! Rows are re-keyed with plain `UPDATE`s, so the data is handed over rather
//! than duplicated:
//!
//! | Operation | Moves | Where |
//! |---|---|---|
//! | detach | the day's actual, dated fields, fill skips, timer and todos; the series and day notes (merged) | the new one-off |
//! | split | everything dated on or after the cut, exceptions included | the new series |
//! | [`Store::move_single`] | the actual, dated fields, fill skips, timer date and todo dates | the new date |
//! | [`Store::restore`] | the copy's actual, fields, fill skips, timer, todos and (unmerged) note | back to the series |
//!
//! The series-level note and series-level fields (null date) are copied, not
//! moved, to a detached copy or a split-off series, since the old series
//! keeps them too.
//!
//! Plugin fields follow these rules like the other per-day data; the crate
//! docs ("Plugin data" in the `diurna-store` overview) tabulate what happens to
//! them for every operation. Two operations are specific to them and live at
//! the end of the child-row helpers: `copy_plan_fields_of_day` (used by
//! [`Store::duplicate_occurrence`]) and `promote_plan_fields` (used by
//! [`Store::set_recur`]).

use diurna_core::{Date, ExceptionSet, Occurrence, Rule};
use rusqlite::{params, Connection};

use crate::columns::{date_col, find_row, SqlDate};
use crate::day_tables::{
    detach_rows, move_day_rows, promote_plan_rows, restore_rows, skip_rows, split_rows, ItemDay,
    NOTES,
};
use crate::items::{
    apply_edit, clear_running, clear_running_on, insert_item, load_item, new_id, require_item,
    set_running,
};
use crate::items::{ItemEdit, NewItem, StoredItem};
use crate::notes::{day_note, effective_note, insert_note, join_notes, series_note};
use crate::occurrences::{check_series_occurs, recurrence_of};
use crate::{Store, StoreError};

/// How far an edit of a recurring occurrence reaches.
///
/// A recurring series is one `items` row plus a rule; its occurrences are
/// computed, not stored. To change one of them the store must first make it
/// something that can be changed on its own:
///
/// - [`EditScope::This`] *detaches* the day. A new one-off item takes the
///   occurrence's place and receives the edit; the series keeps a `detached`
///   exception pointing at the copy, so the day is not shown twice.
///   [`Store::restore`] undoes it.
/// - [`EditScope::Future`] *splits* the series. A new series starts on the
///   chosen day and receives the edit, and the old series ends the day
///   before.
/// - [`EditScope::All`] edits the series row itself.
///
/// A one-off item has no occurrences to choose between, so every scope edits
/// it directly. The per-day data of the occurrence (actual, dated fields,
/// notes, running timer, linked todos) follows it to the new item; see
/// [`Store::edit_occurrence`] for the details and an example.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditScope {
    /// Only this day: the occurrence is detached into its own one-off item.
    This,
    /// This day and every later one: the series is split at this day.
    Future,
    /// The whole series.
    All,
}

impl Store {
    /// Applies `edit` to an occurrence of `item_id` on `date`, reaching as far
    /// as `scope` says, and returns the id of the item that was edited.
    ///
    /// For a one-off item (or a detached copy), and for [`EditScope::All`],
    /// the item itself is edited and its id returned. For a series:
    ///
    /// - [`EditScope::This`] detaches the day. A new one-off item is created
    ///   from the series for `date`. It takes over that day's actual, running
    ///   timer, linked todos and dated plugin fields, and its note is the
    ///   series note, a blank line, and the day note (whichever exist). The
    ///   series gets a `detached` exception for the day.
    /// - [`EditScope::Future`] splits the series. If no day matching the rule
    ///   lies before `date` (for example `date` is the series start), the
    ///   series itself is edited. Otherwise a new series starting on
    ///   `date` takes over the actuals, day notes, dated fields, exceptions,
    ///   running timer and linked todos on or after `date`, and the old series
    ///   ends the day before.
    ///
    /// Dates are only checked for series: with [`EditScope::This`] or
    /// [`EditScope::Future`] `date` must be a real occurrence.
    ///
    /// The edit is applied last, after the structural change, and its
    /// failure rolls the whole operation back.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] for an unknown id,
    /// [`StoreError::InvalidInput`] for a start or duration out of range,
    /// [`StoreError::NotAnOccurrence`] if the series has no occurrence on
    /// `date` (including one already skipped or detached),
    /// [`StoreError::MalformedRow`] for unreadable rows, and
    /// [`StoreError::Sqlite`] on database failure. On any error nothing is
    /// changed.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Rule};
    /// use diurna_store::{EditScope, ItemEdit, NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// // A weekly series starting on Monday 2026-10-05.
    /// let series = store.create_item(&NewItem {
    ///     type_id: "core/event".into(),
    ///     title: "Gym".into(),
    ///     date: Date::parse("2026-10-05")?,
    ///     start_min: 1080,
    ///     dur_min: 60,
    ///     recur: Some(Rule::Weekly),
    ///     until: None,
    ///     source: None,
    /// })?;
    /// let rename = |title: &str| ItemEdit {
    ///     title: Some(title.into()),
    ///     ..ItemEdit::default()
    /// };
    ///
    /// // This: only 2026-10-12 changes, as a new one-off item.
    /// let day = Date::parse("2026-10-12")?;
    /// let copy = store.edit_occurrence(&series, day, EditScope::This, &rename("Gym (late)"))?;
    /// assert_ne!(copy, series);
    /// assert_eq!(store.get_item(&series)?.map(|i| i.title), Some("Gym".into()));
    /// assert_eq!(store.get_item(&copy)?.map(|i| i.title), Some("Gym (late)".into()));
    ///
    /// // Future: from 2026-10-19 on, a new series; the old one ends the day before.
    /// let cut = Date::parse("2026-10-19")?;
    /// let later = store.edit_occurrence(&series, cut, EditScope::Future, &rename("Yoga"))?;
    /// assert_ne!(later, series);
    /// let old = store.get_item(&series)?.expect("the old series stays");
    /// assert_eq!(old.until, Some(Date::parse("2026-10-18")?));
    ///
    /// // All: the series itself, so the id is unchanged.
    /// let same = store.edit_occurrence(&series, day, EditScope::All, &rename("Gym!"))?;
    /// assert_eq!(same, series);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn edit_occurrence(
        &mut self,
        item_id: &str,
        date: Date,
        scope: EditScope,
        edit: &ItemEdit,
    ) -> Result<String, StoreError> {
        edit.check()?;
        let tx = self.begin_step("Edit item")?;
        let item = require_item(&tx, item_id)?;
        let target = scope_target(&tx, &item, date, scope)?;
        apply_edit(&tx, &target, edit)?;
        tx.commit()?;
        Ok(target)
    }

    /// Moves a one-off (or detached) item to `new_date`, together with its
    /// actual, its running timer's date, its dated plugin fields, its fill
    /// skips and the `block_date` of its linked todos.
    ///
    /// Leftover actuals, dated fields or fill skips already stored on
    /// `new_date` (kept when a series was ended with [`Store::set_recur`]) are
    /// replaced by the moved day's counterparts, as in the prototype; others
    /// stay.
    ///
    /// To move one occurrence of a series use [`Store::move_occurrence`],
    /// which detaches and moves in one transaction.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] for an unknown id,
    /// [`StoreError::IsASeries`] if the item is a series, and
    /// [`StoreError::Sqlite`] on database failure (nothing is changed).
    pub fn move_single(&mut self, item_id: &str, new_date: Date) -> Result<(), StoreError> {
        let tx = self.begin_step("Move item")?;
        let item = require_item(&tx, item_id)?;
        if item.is_series() {
            return Err(StoreError::IsASeries(item.id));
        }
        move_item(&tx, &item, new_date)?;
        tx.commit()?;
        Ok(())
    }

    /// Moves the occurrence of `item_id` on `date` to `new_date` and returns
    /// the id of the item that moved.
    ///
    /// For a one-off (or detached) item this is [`Store::move_single`] (and
    /// `date` is not checked). For a series, `date` must be a real
    /// occurrence; it is detached into its own one-off item (see
    /// [`EditScope::This`]) and that item is moved, all in one transaction.
    ///
    /// # Errors
    ///
    /// As [`Store::edit_occurrence`] for series, and as
    /// [`Store::move_single`] for one-offs. On any error nothing is changed.
    pub fn move_occurrence(
        &mut self,
        item_id: &str,
        date: Date,
        new_date: Date,
    ) -> Result<String, StoreError> {
        let tx = self.begin_step("Move item")?;
        let item = require_item(&tx, item_id)?;
        let target = if item.is_series() {
            check_series_occurs(&tx, &item, date)?;
            let id = detach(&tx, &item, date)?;
            move_item(&tx, &require_item(&tx, &id)?, new_date)?;
            id
        } else {
            move_item(&tx, &item, new_date)?;
            item.id
        };
        tx.commit()?;
        Ok(target)
    }

    /// Moves the occurrence of `item_id` on `date` to `new_date` and applies
    /// `edit` to it, in one transaction and so one undo step; returns the id
    /// of the item that moved and was edited.
    ///
    /// The result is that of [`Store::move_occurrence`] followed by
    /// [`Store::edit_occurrence`] with [`EditScope::This`] on the moved item
    /// (a series occurrence is detached into a one-off first), but undoing it
    /// takes one step, not two. This is what dragging an item to another day
    /// and another time does.
    ///
    /// # Errors
    ///
    /// As [`Store::move_occurrence`], and [`StoreError::InvalidInput`] for an
    /// edit out of range. On any error nothing is changed.
    pub fn move_and_edit_occurrence(
        &mut self,
        item_id: &str,
        date: Date,
        new_date: Date,
        edit: &ItemEdit,
    ) -> Result<String, StoreError> {
        edit.check()?;
        let tx = self.begin_step("Move item")?;
        let item = require_item(&tx, item_id)?;
        let target = scope_target(&tx, &item, date, EditScope::This)?;
        move_item(&tx, &require_item(&tx, &target)?, new_date)?;
        apply_edit(&tx, &target, edit)?;
        tx.commit()?;
        Ok(target)
    }

    /// Turns a series into a one-off item or the reverse, or changes a
    /// series' rule.
    ///
    /// - `recur` of `None` on a series makes it a one-off item on
    ///   `occurrence_date`, which must be a real occurrence. As in the
    ///   prototype its end date is dropped. The exceptions are deleted
    ///   (detached copies live on as ordinary one-offs) and the todos of other
    ///   days are unlinked. The other days' actuals, day notes and dated
    ///   fields stay in place, never shown, as in the prototype. A timer
    ///   running on another day is cleared without recording anything (the
    ///   store has no clock, so it cannot convert it the way the prototype's
    ///   `stopRun` does, and its day no longer exists). The chosen day's note
    ///   is merged into the item's own note, so it follows the item if it is
    ///   moved.
    /// - `Some(rule)` on a one-off makes it a series starting on its date. If
    ///   the one-off is a detached copy, its parent's `detached` exception
    ///   becomes a `skip`, cutting the link. Its plan-phase plugin fields,
    ///   which a one-off keeps on its own date, become series-level values
    ///   (taking the place of undated ones), so they show on every
    ///   occurrence; actual-phase fields stay on that first day.
    /// - `Some(rule)` on a series changes the rule; the start, end and
    ///   exceptions stay.
    /// - `None` on a one-off does nothing; `occurrence_date` is only used
    ///   when a series is being ended.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] for an unknown id,
    /// [`StoreError::NotAnOccurrence`] if a series is being made a one-off on
    /// a day it does not occur, and [`StoreError::Sqlite`] on database
    /// failure. On any error nothing is changed.
    pub fn set_recur(
        &mut self,
        id: &str,
        occurrence_date: Date,
        recur: Option<Rule>,
    ) -> Result<(), StoreError> {
        let tx = self.begin_step("Change repeat")?;
        let item = require_item(&tx, id)?;
        match (item.is_series(), recur) {
            (false, None) => {}
            (false, Some(rule)) => {
                cut_link_to_parent(&tx, id)?;
                promote_plan_fields(&tx, &item)?;
                set_rule(&tx, id, rule)?;
            }
            (true, Some(rule)) => set_rule(&tx, id, rule)?,
            (true, None) => {
                check_series_occurs(&tx, &item, occurrence_date)?;
                end_series(&tx, &item, occurrence_date)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Removes one occurrence from a series: records a `skip` exception and
    /// deletes that day's actual, day note, dated plugin fields and fill
    /// skips, stops a timer running on it, and unlinks todos attached to it.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] for an unknown id,
    /// [`StoreError::NotASeries`] for a one-off item (delete it instead),
    /// [`StoreError::NotAnOccurrence`] if the series has no occurrence on
    /// `date`, and [`StoreError::Sqlite`] on database failure.
    pub fn skip(&mut self, series_id: &str, date: Date) -> Result<(), StoreError> {
        let tx = self.begin_step("Skip occurrence")?;
        let series = require_item(&tx, series_id)?;
        if !series.is_series() {
            return Err(StoreError::NotASeries(series.id));
        }
        check_series_occurs(&tx, &series, date)?;
        let at = ItemDay::new(series_id, date);
        tx.execute(
            "INSERT INTO item_exceptions (series_id, date, kind, detached_id)
             VALUES (?1, ?2, 'skip', NULL)",
            params![series_id, SqlDate(date)],
        )?;
        skip_rows(&tx, at)?;
        clear_running_on(&tx, series_id, date)?;
        tx.execute(
            "UPDATE todos SET block_id = NULL, block_date = NULL
             WHERE block_id = ?1 AND block_date = ?2",
            params![series_id, SqlDate(date)],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Undoes a detach: deletes the detached copy `detached_id`, removes the
    /// series' exception for its day, gives the copy's actual, dated plugin
    /// fields, fill skips and running timer back to the series on that day,
    /// and relinks the copy's todos. Returns the series and the day that were
    /// restored.
    ///
    /// The copy's note held the series note and the day note joined by a blank
    /// line. It is written back as the series' day note for that day, minus
    /// the series note prefix; if nothing but the series note is left, no day
    /// note is written.
    ///
    /// If the copy has already been deleted (deleting it leaves the
    /// exception, so the occurrence stays gone), the exception is still
    /// removed, which brings the occurrence back.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotDetached`] if no series has a `detached`
    /// exception pointing at `detached_id`, [`StoreError::NotAnOccurrence`] if
    /// the series' rule and range no longer include that day (the copy is
    /// left as it is), [`StoreError::MalformedRow`] for an unreadable row, and
    /// [`StoreError::Sqlite`] on database failure.
    pub fn restore(&mut self, detached_id: &str) -> Result<Occurrence, StoreError> {
        let tx = self.begin_step("Restore occurrence")?;
        let (series_id, date) = find_detached_exception(&tx, detached_id)?;
        // The series must still have that day (it may since have been shortened).
        let series = require_item(&tx, &series_id)?;
        if !recurrence_of(&series).is_some_and(|r| r.rule_matches(date)) {
            return Err(StoreError::NotAnOccurrence {
                item_id: series_id,
                date,
            });
        }
        tx.execute(
            "DELETE FROM item_exceptions WHERE series_id = ?1 AND date = ?2",
            params![series_id, SqlDate(date)],
        )?;
        if let Some(copy) = load_item(&tx, detached_id)? {
            return_to_series(&tx, &copy, &series_id, date)?;
        }
        tx.commit()?;
        Ok(Occurrence { series_id, date })
    }
}

// ---------------------------------------------------------------------------
// Child rows: the per-day data that follows an occurrence.
// ---------------------------------------------------------------------------

/// Re-links the todos attached to the block `from` so they attach to `to`.
fn retarget_todos(conn: &Connection, from: ItemDay, to: ItemDay) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE todos SET block_id = ?1, block_date = ?2 WHERE block_id = ?3 AND block_date = ?4",
        params![to.id, SqlDate(to.day), from.id, SqlDate(from.day)],
    )?;
    Ok(())
}

/// Moves the running timer of `from` to the item `to`, clearing it on `from`
/// first since at most one item may run. The timer's date becomes `new_date`
/// if given.
fn transfer_running(
    conn: &Connection,
    from: &StoredItem,
    to: &str,
    new_date: Option<Date>,
) -> Result<(), StoreError> {
    let Some(timer) = from.running else {
        return Ok(());
    };
    clear_running(conn, &from.id)?;
    set_running(conn, to, new_date.unwrap_or(timer.date), timer.since_ms)
}

/// Copies the plan-phase plugin fields that show on the day `from`: its
/// series-level values overlaid by its own, so a value dated `from` wins over
/// an undated one of the same `(plugin, key)`. The copies are stored on `to`'s
/// own date, which is where a one-off keeps its values (D23). Actual-phase
/// fields describe what happened to `from` and are not copied.
pub(crate) fn copy_plan_fields_of_day(
    conn: &Connection,
    from: ItemDay,
    to: ItemDay,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO item_fields (item_id, date, plugin, key, phase, value_json)
         SELECT ?3, ?4, f.plugin, f.key, f.phase, f.value_json
         FROM item_fields AS f
         WHERE f.item_id = ?1 AND f.phase = 'plan'
           AND (f.date = ?2 OR (f.date IS NULL AND NOT EXISTS (
                SELECT 1 FROM item_fields AS d
                WHERE d.item_id = f.item_id AND d.date = ?2
                  AND d.plugin = f.plugin AND d.key = f.key AND d.phase = f.phase)))",
        params![from.id, SqlDate(from.day), to.id, SqlDate(to.day)],
    )?;
    Ok(())
}

/// The day note to give back to a series on restore: the copy's note without
/// the series note it absorbed on detach, or `None` if nothing else is left.
fn split_off_day_note(copy_note: Option<&str>, series_note: Option<&str>) -> Option<String> {
    let copy_note = copy_note.filter(|n| !n.is_empty())?;
    let Some(series_note) = series_note.filter(|n| !n.is_empty()) else {
        return Some(copy_note.to_string());
    };
    if copy_note == series_note {
        return None;
    }
    let rest = copy_note
        .strip_prefix(series_note)
        .and_then(|r| r.strip_prefix("\n\n"));
    Some(rest.unwrap_or(copy_note).to_string())
}

// ---------------------------------------------------------------------------
// Series rules and exceptions.
// ---------------------------------------------------------------------------

/// Whether some day matching the series' rule lies before `date`.
fn has_rule_day_before(series: &StoredItem, date: Date) -> bool {
    recurrence_of(series)
        .and_then(|r| r.next_on_or_after(series.date, &ExceptionSet::new()))
        .is_some_and(|first| first < date)
}

/// Finds the series and day whose `detached` exception points at
/// `detached_id`.
fn find_detached_exception(
    conn: &Connection,
    detached_id: &str,
) -> Result<(String, Date), StoreError> {
    find_row(
        conn,
        "SELECT series_id, date FROM item_exceptions
         WHERE kind = 'detached' AND detached_id = ?1",
        [detached_id],
        |r| {
            let series_id: String = r.get(0)?;
            let key = format!("{series_id}@{detached_id}");
            let date = date_col(r, 1, "item_exceptions", &key)?;
            Ok((series_id, date))
        },
    )?
    .ok_or_else(|| StoreError::NotDetached(detached_id.to_string()))
}

/// Makes the detached copy `id` no longer the parent's replacement for its
/// day: the parent just skips it, so restoring or deleting the parent leaves
/// the copy (about to become a series of its own) alone.
fn cut_link_to_parent(conn: &Connection, id: &str) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE item_exceptions SET kind = 'skip', detached_id = NULL
         WHERE kind = 'detached' AND detached_id = ?1",
        [id],
    )?;
    Ok(())
}

/// Sets the repeat rule of `id`.
fn set_rule(conn: &Connection, id: &str, rule: Rule) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE items SET recur = ?2 WHERE id = ?1",
        params![id, rule.as_str()],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// The structural changes behind the public operations.
// ---------------------------------------------------------------------------

/// Inserts a new item that repeats `series`' title, type, time and source on
/// `date`, with its own `recur` and `until`, and returns its id.
fn insert_copy_of(
    conn: &Connection,
    series: &StoredItem,
    date: Date,
    recur: Option<Rule>,
    until: Option<Date>,
) -> Result<String, StoreError> {
    let id = new_id();
    insert_item(
        conn,
        &id,
        &NewItem {
            type_id: series.type_id.clone(),
            title: series.title.clone(),
            date,
            start_min: series.start_min,
            dur_min: series.dur_min,
            recur,
            until,
            source: series.source.clone(),
        },
    )?;
    Ok(id)
}

/// Scope `This`: replaces the occurrence on `date` with a new one-off item
/// and returns its id.
fn detach(conn: &Connection, series: &StoredItem, date: Date) -> Result<String, StoreError> {
    let id = insert_copy_of(conn, series, date, None, None)?;
    let (from, to) = (ItemDay::new(&series.id, date), ItemDay::new(&id, date));
    // The series note and the day note become the copy's single note.
    let note = effective_note(conn, &series.id, date)?;
    if !note.is_empty() {
        insert_note(conn, &id, None, &note)?;
    }
    // The per-day tables: see `day_tables`. The series' day note is deleted
    // there, now that the copy holds its text.
    detach_rows(conn, from, to)?;
    // Not per-day tables: the running timer, the todos and the exception.
    if series.running.is_some_and(|t| t.date == date) {
        transfer_running(conn, series, &id, None)?;
    }
    retarget_todos(conn, from, to)?;
    conn.execute(
        "INSERT INTO item_exceptions (series_id, date, kind, detached_id)
         VALUES (?1, ?2, 'detached', ?3)",
        params![series.id, SqlDate(date), id],
    )?;
    Ok(id)
}

/// Scope `Future`: cuts the series at `date` (after its start) and returns
/// the id of the new series that continues from there.
fn split(conn: &Connection, series: &StoredItem, date: Date) -> Result<String, StoreError> {
    let id = insert_copy_of(conn, series, date, series.recur, series.until)?;
    // The per-day tables: series-level rows are copied, everything dated on
    // or after the cut moves to the new series.
    split_rows(conn, &series.id, &id, date)?;
    // Not per-day tables: the exceptions (they belong to the series) and the
    // todos (linked by block), then the running timer below.
    conn.execute(
        "UPDATE item_exceptions SET series_id = ?1 WHERE series_id = ?2 AND date >= ?3",
        params![id, series.id, SqlDate(date)],
    )?;
    conn.execute(
        "UPDATE todos SET block_id = ?1 WHERE block_id = ?2 AND block_date >= ?3",
        params![id, series.id, SqlDate(date)],
    )?;
    if series.running.is_some_and(|t| t.date >= date) {
        transfer_running(conn, series, &id, None)?;
    }
    let last = date.add_days(-1)?;
    conn.execute(
        "UPDATE items SET until = ?2 WHERE id = ?1",
        params![series.id, SqlDate(last)],
    )?;
    Ok(id)
}

/// The item an edit of the occurrence of `item` on `date` reaches under
/// `scope`, after the structural change that makes it editable on its own:
/// the item itself for a one-off or [`EditScope::All`], a new detached copy
/// for [`EditScope::This`] and a new series (or the series itself, when no day
/// precedes `date`) for [`EditScope::Future`].
pub(crate) fn scope_target(
    conn: &Connection,
    item: &StoredItem,
    date: Date,
    scope: EditScope,
) -> Result<String, StoreError> {
    Ok(match (item.recur, scope) {
        (None, _) | (_, EditScope::All) => item.id.clone(),
        (Some(_), EditScope::This) => {
            check_series_occurs(conn, item, date)?;
            detach(conn, item, date)?
        }
        (Some(_), EditScope::Future) => {
            check_series_occurs(conn, item, date)?;
            if has_rule_day_before(item, date) {
                split(conn, item, date)?
            } else {
                // Nothing precedes `date`, so a split would leave an
                // empty stub behind: edit the series itself.
                item.id.clone()
            }
        }
    })
}

/// Moves a one-off to `new_date` together with its per-day data.
pub(crate) fn move_item(
    conn: &Connection,
    item: &StoredItem,
    new_date: Date,
) -> Result<(), StoreError> {
    let (from, to) = (
        ItemDay::new(&item.id, item.date),
        ItemDay::new(&item.id, new_date),
    );
    conn.execute(
        "UPDATE items SET date = ?2 WHERE id = ?1",
        params![item.id, SqlDate(new_date)],
    )?;
    // The per-day tables. Leftover rows on the target day (kept when a
    // series was ended) give way to the ones moving there, as in the
    // prototype; those the moved day has no counterpart for stay.
    move_day_rows(conn, from, to)?;
    // Not per-day tables: the running timer and the todos.
    conn.execute(
        "UPDATE items SET running_date = ?3 WHERE id = ?1 AND running_date = ?2",
        params![item.id, SqlDate(item.date), SqlDate(new_date)],
    )?;
    retarget_todos(conn, from, to)?;
    Ok(())
}

/// Turns `series` into a one-off on `date`. Its exceptions go and the todos
/// of other days are unlinked and a running timer on another day is stopped
/// without recording anything (its day no longer exists; the prototype kept it
/// running on a day nobody sees). Actuals, day notes and dated fields of
/// other days stay where they are, keyed by their dates and never shown, as in
/// the prototype. That day's note is merged into the item's own.
fn end_series(conn: &Connection, series: &StoredItem, date: Date) -> Result<(), StoreError> {
    let day = SqlDate(date);
    conn.execute(
        "UPDATE items SET running_date = NULL, running_since = NULL
         WHERE id = ?1 AND running_date <> ?2",
        params![series.id, day],
    )?;
    conn.execute(
        "DELETE FROM item_exceptions WHERE series_id = ?1",
        [&series.id],
    )?;
    conn.execute(
        "UPDATE todos SET block_id = NULL, block_date = NULL
         WHERE block_id = ?1 AND block_date <> ?2",
        params![series.id, day],
    )?;
    // The per-day tables keep the other days' rows where they are (see the
    // `day_tables` module); only the day's note is merged into the item's own.
    if let Some(day_note) = day_note(conn, &series.id, date)? {
        let merged = join_notes([series_note(conn, &series.id)?, Some(day_note)]);
        conn.execute(
            "DELETE FROM item_notes WHERE item_id = ?1 AND (date IS NULL OR date = ?2)",
            params![series.id, day],
        )?;
        insert_note(conn, &series.id, None, &merged)?;
    }
    conn.execute(
        "UPDATE items SET recur = NULL, until = NULL, date = ?2 WHERE id = ?1",
        params![series.id, day],
    )?;
    Ok(())
}

/// Makes the plan-phase plugin fields a one-off keeps on its own date (D23)
/// series-level, for when it becomes a series: they replace undated rows of the
/// same field and lose their date. Actual-phase fields stay dated.
fn promote_plan_fields(conn: &Connection, item: &StoredItem) -> Result<(), StoreError> {
    promote_plan_rows(conn, &item.id, item.date)
}

/// Gives a detached copy's per-day data back to its series and deletes it.
fn return_to_series(
    conn: &Connection,
    copy: &StoredItem,
    series_id: &str,
    date: Date,
) -> Result<(), StoreError> {
    let (from, to) = (
        ItemDay::new(&copy.id, copy.date),
        ItemDay::new(series_id, date),
    );
    // The per-day tables. The series' own data for that day was moved to the
    // copy on detach, so what the copy holds replaces it.
    restore_rows(conn, from, to)?;
    // Not per-day tables: the timer and the todos below, then the note.
    if copy.running.is_some() {
        transfer_running(conn, copy, series_id, Some(date))?;
    }
    // All of the copy's todos go back, whatever day they are linked to.
    conn.execute(
        "UPDATE todos SET block_id = ?1, block_date = ?2 WHERE block_id = ?3",
        params![series_id, SqlDate(date), copy.id],
    )?;
    let copy_note = series_note(conn, &copy.id)?;
    let own_note = series_note(conn, series_id)?;
    if let Some(note) = split_off_day_note(copy_note.as_deref(), own_note.as_deref()) {
        NOTES.delete_day(conn, to)?;
        insert_note(conn, series_id, Some(date), &note)?;
    }
    conn.execute("DELETE FROM items WHERE id = ?1", [&copy.id])?;
    Ok(())
}
