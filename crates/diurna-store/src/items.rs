//! Typed access to the `items` table: create, read, update and delete.
//!
//! Turning a row into domain types (`Date`, `Rule`) can fail on a row that
//! passed the schema's `GLOB` checks but is not a real date. That failure is
//! reported as [`StoreError::MalformedRow`] with the item id rather than as a
//! database error (see the `columns` module).

use diurna_core::{Date, Minutes, Occurrence, Rule};
pub use diurna_core::{MAX_DUR_MIN, MAX_END_MIN, MAX_START_MIN};
use rusqlite::{params, Connection, Row};

use crate::columns::{collect_rows, date_col, in_list, in_list_sql, opt_date_col, InRow, SqlDate};
use crate::{Store, StoreError};

/// Columns selected for every item read, in [`StoredItem::from_row`] order.
///
/// The last two columns are the series and day an item was detached from
/// (correlated lookups on the `item_exceptions_detached` index).
pub(crate) const ITEM_COLUMNS: &str =
    "id, type_id, title, date, start_min, dur_min, recur, until, source, running_date, running_since,
     (SELECT e.series_id FROM item_exceptions e WHERE e.kind = 'detached' AND e.detached_id = items.id),
     (SELECT e.date FROM item_exceptions e WHERE e.kind = 'detached' AND e.detached_id = items.id)";

/// A new item to store: a one-off when `recur` is `None`, a series otherwise.
///
/// For a series, `date` is its first day and `until` its inclusive last day.
/// `start_min` is minutes from local midnight of the occurrence date and
/// `dur_min` the planned length; the span `start_min..start_min + dur_min` may
/// pass 1440 (midnight-crossing items).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewItem {
    /// The item type id, such as `core/event`.
    pub type_id: String,
    /// Display title.
    pub title: String,
    /// The item's date, or the first day of the series.
    pub date: Date,
    /// Planned start, in minutes from midnight.
    pub start_min: Minutes,
    /// Planned duration in minutes.
    pub dur_min: Minutes,
    /// The repeat rule, for a series.
    pub recur: Option<Rule>,
    /// Last day of the series (inclusive).
    pub until: Option<Date>,
    /// `None` for user-created items, the proposal key otherwise.
    pub source: Option<String>,
}

impl NewItem {
    /// A one-off item made by the user: no repeat rule, no `until`, no
    /// proposal `source`. Set those fields with struct-update syntax for a
    /// series or an accepted proposal.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::new(2026, 10, 12)?;
    /// let id = store.create_item(&NewItem::one_off("core/event", "Standup", day, 540, 15))?;
    /// assert_eq!(store.get_item(&id)?.unwrap().title, "Standup");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn one_off(
        type_id: impl Into<String>,
        title: impl Into<String>,
        date: Date,
        start_min: Minutes,
        dur_min: Minutes,
    ) -> Self {
        NewItem {
            type_id: type_id.into(),
            title: title.into(),
            date,
            start_min,
            dur_min,
            recur: None,
            until: None,
            source: None,
        }
    }
}

/// A running timer: the occurrence it measures and when it started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunningTimer {
    /// The occurrence date the timer belongs to.
    pub date: Date,
    /// Start time in milliseconds since the Unix epoch.
    pub since_ms: i64,
}

/// An `items` row: a one-off item or a recurring series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredItem {
    /// Unique id.
    pub id: String,
    /// The item type id.
    pub type_id: String,
    /// Display title.
    pub title: String,
    /// The item's date, or the first day of the series.
    pub date: Date,
    /// Planned start, in minutes from midnight.
    pub start_min: Minutes,
    /// Planned duration in minutes.
    pub dur_min: Minutes,
    /// The repeat rule; `Some` exactly for a series.
    pub recur: Option<Rule>,
    /// Last day of the series (inclusive).
    pub until: Option<Date>,
    /// `None` for user-created items, the proposal key otherwise.
    pub source: Option<String>,
    /// The live timer, if one is running on this item.
    pub running: Option<RunningTimer>,
    /// For a one-off that replaced an occurrence of a series (an occurrence
    /// edited with [`EditScope::This`](crate::EditScope::This) or moved): the
    /// series and the day it replaced. `None` otherwise, and again after the
    /// copy is restored or turned into a series of its own.
    pub detached_from: Option<Occurrence>,
}

impl StoredItem {
    /// Whether this item is a recurring series.
    pub fn is_series(&self) -> bool {
        self.recur.is_some()
    }
}

/// Field changes for an existing item. `None` leaves a field as it is.
///
/// The date and recurrence are not editable here. Use [`Store::move_single`]
/// or [`Store::move_occurrence`] to move an item, [`Store::set_series_start`]
/// and [`Store::set_until`] for a series' first and last day, and
/// [`Store::set_recur`] to change its rule or turn it into a one-off or back.
/// The type is not editable either: [`Store::set_item_type`] changes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemEdit {
    /// New title.
    pub title: Option<String>,
    /// New planned start, in minutes from midnight.
    pub start_min: Option<Minutes>,
    /// New planned duration in minutes.
    pub dur_min: Option<Minutes>,
}

impl ItemEdit {
    /// Refuses a negative start or duration, a start past the end of the next
    /// day and a duration over a day.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidInput`] naming the field.
    pub(crate) fn check(&self) -> Result<(), StoreError> {
        check_start_min(self.start_min)?;
        check_dur_min(self.dur_min)
    }
}

/// Refuses a negative start, or one past [`MAX_START_MIN`].
fn check_start_min(value: Option<Minutes>) -> Result<(), StoreError> {
    match value {
        Some(m) if m < 0 => Err(StoreError::InvalidInput {
            field: "start_min",
            reason: "must not be negative",
        }),
        Some(m) if m > MAX_START_MIN => Err(StoreError::InvalidInput {
            field: "start_min",
            reason: "must be before the end of the next day (at most 2879)",
        }),
        _ => Ok(()),
    }
}

/// Refuses a negative duration, or one over [`MAX_DUR_MIN`].
fn check_dur_min(value: Option<Minutes>) -> Result<(), StoreError> {
    match value {
        Some(m) if m < 0 => Err(StoreError::InvalidInput {
            field: "dur_min",
            reason: "must not be negative",
        }),
        Some(m) if m > MAX_DUR_MIN => Err(StoreError::InvalidInput {
            field: "dur_min",
            reason: "must not be longer than a day (at most 1440)",
        }),
        _ => Ok(()),
    }
}

/// Refuses a span (`start_min` and `dur_min` together) that ends after
/// [`MAX_END_MIN`]: an occurrence is drawn on its own date and the day after,
/// so the part past that would be lost. Each value has been checked on its own
/// first; `blame` names the field to report.
fn check_span_end(start: Minutes, dur: Minutes, blame: &'static str) -> Result<(), StoreError> {
    if start.saturating_add(dur) > MAX_END_MIN {
        return Err(StoreError::InvalidInput {
            field: blame,
            reason: "start and duration together must end by the end of the next day (2880)",
        });
    }
    Ok(())
}

/// Refuses an empty item type id.
fn check_type_id(type_id: &str) -> Result<(), StoreError> {
    if type_id.is_empty() {
        return Err(StoreError::InvalidInput {
            field: "type_id",
            reason: "must not be empty",
        });
    }
    Ok(())
}

impl StoredItem {
    /// Reads a row selected with [`ITEM_COLUMNS`].
    ///
    /// # Errors
    ///
    /// [`StoreError::MalformedRow`] if a date or the rule is not valid.
    fn from_row(row: &Row<'_>) -> Result<Self, StoreError> {
        let id: String = row.get(0)?;
        let date = date_col(row, 3, "items", &id)?;
        let until = opt_date_col(row, 7, "items", &id)?;
        let recur = row
            .get::<_, Option<String>>(6)?
            .as_deref()
            .map(str::parse::<Rule>)
            .transpose()
            .map_err(|source| StoreError::MalformedRow {
                table: "items",
                key: id.clone(),
                source,
            })?;
        let running = match (
            opt_date_col(row, 9, "items", &id)?,
            row.get::<_, Option<i64>>(10)?,
        ) {
            (Some(date), Some(since_ms)) => Some(RunningTimer { date, since_ms }),
            // The schema keeps the two columns null together.
            _ => None,
        };
        let detached_from = match (
            row.get::<_, Option<String>>(11)?,
            opt_date_col(row, 12, "items", &id)?,
        ) {
            (Some(series_id), Some(date)) => Some(Occurrence { series_id, date }),
            _ => None,
        };
        Ok(StoredItem {
            type_id: row.get(1)?,
            title: row.get(2)?,
            start_min: row.get(4)?,
            dur_min: row.get(5)?,
            source: row.get(8)?,
            id,
            date,
            recur,
            until,
            running,
            detached_from,
        })
    }
}

/// Reads every item row matching `where_sql` (a `WHERE ...` clause or empty).
pub(crate) fn query_items(
    conn: &Connection,
    where_sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<StoredItem>, StoreError> {
    let mut stmt = conn.prepare_cached(&format!("SELECT {ITEM_COLUMNS} FROM items {where_sql}"))?;
    collect_rows(&mut stmt, params, StoredItem::from_row)
}

/// Reads one item by id, if it exists.
pub(crate) fn load_item(conn: &Connection, id: &str) -> Result<Option<StoredItem>, StoreError> {
    Ok(query_items(conn, "WHERE id = ?1", [id])?.pop())
}

/// Reads one item by id, failing with [`StoreError::ItemNotFound`].
pub(crate) fn require_item(conn: &Connection, id: &str) -> Result<StoredItem, StoreError> {
    load_item(conn, id)?.ok_or_else(|| StoreError::ItemNotFound(id.to_string()))
}

/// `item` as it is stored: the type id, start, duration and source are valid
/// (what the schema's `CHECK`s would otherwise reject), a one-off has nothing
/// to end, so its `until` is dropped, and a series does not end before it
/// starts.
pub(crate) fn checked_new_item(item: &NewItem) -> Result<NewItem, StoreError> {
    check_type_id(&item.type_id)?;
    check_start_min(Some(item.start_min))?;
    check_dur_min(Some(item.dur_min))?;
    check_span_end(item.start_min, item.dur_min, "dur_min")?;
    if item.source.as_deref() == Some("") {
        return Err(StoreError::InvalidInput {
            field: "source",
            reason: "must not be empty",
        });
    }
    let mut item = item.clone();
    match (item.recur, item.until) {
        (None, _) => item.until = None,
        (Some(_), Some(until)) if until < item.date => {
            return Err(StoreError::InvalidUntil {
                date: item.date,
                until,
            });
        }
        _ => {}
    }
    Ok(item)
}

/// A fresh random item id.
pub(crate) fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Inserts `item` under `id` without validating series bounds.
pub(crate) fn insert_item(conn: &Connection, id: &str, item: &NewItem) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO items (id, type_id, title, date, start_min, dur_min, recur, until, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            id,
            item.type_id,
            item.title,
            SqlDate(item.date),
            item.start_min,
            item.dur_min,
            item.recur.map(Rule::as_str),
            item.until.map(SqlDate),
            item.source,
        ],
    )?;
    Ok(())
}

/// Applies `edit` to the row `id`, failing with [`StoreError::ItemNotFound`]
/// if there is none and [`StoreError::InvalidInput`] for a start or duration
/// out of range (see [`ItemEdit::check`]) or one that, over the stored values
/// of the fields the edit leaves alone, ends after [`MAX_END_MIN`].
pub(crate) fn apply_edit(conn: &Connection, id: &str, edit: &ItemEdit) -> Result<(), StoreError> {
    edit.check()?;
    if edit.start_min.is_some() || edit.dur_min.is_some() {
        let item = require_item(conn, id)?;
        let blame = if edit.dur_min.is_some() {
            "dur_min"
        } else {
            "start_min"
        };
        check_span_end(
            edit.start_min.unwrap_or(item.start_min),
            edit.dur_min.unwrap_or(item.dur_min),
            blame,
        )?;
    }
    let changed = conn.execute(
        "UPDATE items SET
             title     = COALESCE(?2, title),
             start_min = COALESCE(?3, start_min),
             dur_min   = COALESCE(?4, dur_min)
         WHERE id = ?1",
        params![id, edit.title, edit.start_min, edit.dur_min],
    )?;
    if changed == 0 {
        return Err(StoreError::ItemNotFound(id.to_string()));
    }
    Ok(())
}

/// Sets the type of the row `id`, failing with [`StoreError::ItemNotFound`]
/// if there is none and [`StoreError::InvalidInput`] for an empty type id.
/// Only [`Store::set_item_type`] retypes an item.
pub(crate) fn apply_type(conn: &Connection, id: &str, type_id: &str) -> Result<(), StoreError> {
    check_type_id(type_id)?;
    let changed = conn.execute(
        "UPDATE items SET type_id = ?2 WHERE id = ?1",
        params![id, type_id],
    )?;
    if changed == 0 {
        return Err(StoreError::ItemNotFound(id.to_string()));
    }
    Ok(())
}

/// Stops the timer of `id` without recording anything, whatever it measures.
pub(crate) fn clear_running(conn: &Connection, id: &str) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE items SET running_date = NULL, running_since = NULL WHERE id = ?1",
        [id],
    )?;
    Ok(())
}

/// Stops the timer of `id` only if it measures the occurrence on `day`; a
/// timer on another day is left running.
pub(crate) fn clear_running_on(conn: &Connection, id: &str, day: Date) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE items SET running_date = NULL, running_since = NULL
         WHERE id = ?1 AND running_date = ?2",
        params![id, SqlDate(day)],
    )?;
    Ok(())
}

/// Starts the timer of `id` on the occurrence on `day` at
/// `since_ms` (epoch milliseconds). The caller makes sure no other item is
/// running, as the schema allows only one.
pub(crate) fn set_running(
    conn: &Connection,
    id: &str,
    day: Date,
    since_ms: i64,
) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE items SET running_date = ?2, running_since = ?3 WHERE id = ?1",
        params![id, SqlDate(day), since_ms],
    )?;
    Ok(())
}

impl Store {
    /// Stores a new one-off item or recurring series and returns its id (a
    /// random UUID).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::InvalidInput`] for an empty `type_id` or
    /// `source`, or a `start_min` or `dur_min` that is negative or over
    /// [`MAX_START_MIN`] or [`MAX_DUR_MIN`], or whose sum is over
    /// [`MAX_END_MIN`],
    /// [`StoreError::InvalidUntil`] for a series that ends before it starts,
    /// and [`StoreError::Sqlite`] on database failure.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Rule};
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let id = store.create_item(&NewItem {
    ///     type_id: "core/event".into(),
    ///     title: "Gym".into(),
    ///     date: Date::parse("2026-10-11")?,
    ///     start_min: 1080,
    ///     dur_min: 60,
    ///     recur: Some(Rule::Weekly),
    ///     until: None,
    ///     source: None,
    /// })?;
    /// assert_eq!(store.get_item(&id)?.map(|i| i.title), Some("Gym".to_string()));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn create_item(&mut self, item: &NewItem) -> Result<String, StoreError> {
        let item = checked_new_item(item)?;
        let id = new_id();
        let tx = self.begin_step("Add item")?;
        insert_item(&tx, &id, &item)?;
        tx.commit()?;
        Ok(id)
    }

    /// Sets (or with `None` removes) the last day of a recurring series.
    /// Occurrences after it disappear from the calendar; data stored for them
    /// is kept, except that a timer running on a day after the new end is
    /// stopped without recording an actual.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] for an unknown id,
    /// [`StoreError::NotASeries`] for a one-off item, and
    /// [`StoreError::InvalidUntil`] if `until` is before the series' first
    /// day. The prototype stores such a value and shows an empty series;
    /// refusing it keeps the end date from being mistaken for "forever" later.
    pub fn set_until(&mut self, id: &str, until: Option<Date>) -> Result<(), StoreError> {
        let tx = self.begin_step("Change series end")?;
        let series = require_item(&tx, id)?;
        if !series.is_series() {
            return Err(StoreError::NotASeries(series.id));
        }
        if let Some(until) = until.filter(|u| *u < series.date) {
            return Err(StoreError::InvalidUntil {
                date: series.date,
                until,
            });
        }
        tx.execute(
            "UPDATE items SET until = ?2 WHERE id = ?1",
            params![id, until.map(SqlDate)],
        )?;
        if let Some(until) = until {
            tx.execute(
                "UPDATE items SET running_date = NULL, running_since = NULL
                 WHERE id = ?1 AND running_date > ?2",
                params![id, SqlDate(until)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Moves a series' first day to `date`, as the prototype does when the
    /// date of a whole series is edited: the rule now anchors on the new day
    /// (a weekly series follows the new weekday) and an `until` earlier than
    /// `date` is cleared. Actuals, notes and exceptions keep their own dates.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] for an unknown id and
    /// [`StoreError::NotASeries`] for a one-off item (use
    /// [`Store::move_single`]).
    pub fn set_series_start(&mut self, id: &str, date: Date) -> Result<(), StoreError> {
        let tx = self.begin_step("Move series")?;
        let series = require_item(&tx, id)?;
        if !series.is_series() {
            return Err(StoreError::NotASeries(series.id));
        }
        tx.execute(
            "UPDATE items SET date = ?2, until = CASE WHEN until < ?2 THEN NULL ELSE until END
             WHERE id = ?1",
            params![id, SqlDate(date)],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Reads one item by id; `None` if there is no such item.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::MalformedRow`] if the stored row is not a valid
    /// item (see the error's documentation) and [`StoreError::Sqlite`] on
    /// database failure.
    pub fn get_item(&self, id: &str) -> Result<Option<StoredItem>, StoreError> {
        load_item(&self.conn, id)
    }

    /// The items whose id, written without its dashes, starts with `prefix`
    /// (compared exactly: no wildcards), by date and then id. For a command
    /// that takes a shortened id. An empty prefix is every item.
    ///
    /// The comparison is case-sensitive and ids are lowercase UUIDs, so the
    /// caller passes a lowercase prefix without dashes; an uppercase or
    /// dashed prefix matches nothing.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::MalformedRow`] if a matching row is not a valid
    /// item and [`StoreError::Sqlite`] on database failure.
    pub fn items_with_id_prefix(&self, prefix: &str) -> Result<Vec<StoredItem>, StoreError> {
        query_items(
            &self.conn,
            "WHERE substr(replace(id, '-', ''), 1, length(?1)) = ?1 ORDER BY date, id",
            [prefix],
        )
    }

    /// Which of the proposal keys in `keys` have been accepted: the distinct
    /// `(type_id, source)` pairs of all items whose `source` is one of
    /// `keys`, wherever in the calendar they are. A proposal counts as
    /// accepted when the pair of its own type and key is among them.
    ///
    /// The lookup uses the index on `source` and takes the keys as one
    /// parameter, so it is cheap for any number of keys.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure.
    pub fn accepted_sources(
        &self,
        keys: &[&str],
    ) -> Result<std::collections::HashSet<(String, String)>, StoreError> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT DISTINCT type_id, source FROM items WHERE source {}",
            in_list_sql(1)
        ))?;
        let rows = stmt.query_map([in_list(keys)], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The date of the earliest stored item whose type is one of `type_ids`
    /// (a series counts from its first date), or `None` if there is none.
    /// An empty `type_ids` matches no type.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure.
    pub fn earliest_item_date(&self, type_ids: &[String]) -> Result<Option<Date>, StoreError> {
        let found: rusqlite::Result<Option<SqlDate>> = self.conn.query_row(
            &format!(
                "SELECT MIN(date) FROM items WHERE type_id {}",
                in_list_sql(1)
            ),
            [in_list(type_ids)],
            |r| r.get(0),
        );
        Ok(found.in_row("items", "date")?.map(|d| d.0))
    }

    /// Applies `edit` to the item `id` itself. For a recurring series this
    /// changes every occurrence; to change one occurrence or the future ones
    /// use [`Store::edit_occurrence`].
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] if there is no such item and
    /// [`StoreError::InvalidInput`] for a negative start or duration, a start
    /// after [`MAX_START_MIN`], a duration over [`MAX_DUR_MIN`] or a start and
    /// duration (the stored one for a field not in `edit`) that end after
    /// [`MAX_END_MIN`].
    pub fn update_item(&mut self, id: &str, edit: &ItemEdit) -> Result<(), StoreError> {
        edit.check()?;
        let tx = self.begin_step("Edit item")?;
        apply_edit(&tx, id, edit)?;
        tx.commit()
    }

    /// The distinct item types of the detached copies of series `series_id`,
    /// in order: the one-offs that replaced its occurrences, whose type may
    /// differ from the series' after a "this day" type change. Empty for an
    /// item without copies or an unknown id. [`Store::delete_item`] deletes
    /// these copies with the series, so a caller that reports what a delete
    /// changed needs them.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure.
    pub fn detached_types(&self, series_id: &str) -> Result<Vec<String>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT DISTINCT i.type_id FROM item_exceptions e
             JOIN items i ON i.id = e.detached_id
             WHERE e.series_id = ?1 AND e.kind = 'detached'
             ORDER BY i.type_id",
        )?;
        let types = stmt
            .query_map([series_id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(types)
    }

    /// Deletes an item. Deleting a series also deletes its detached copies
    /// (the one-off items its `detached` exceptions point at), and todos that
    /// were attached to any of them become unattached. The item's actuals,
    /// notes, fields and exceptions go with it. Runs in one transaction.
    ///
    /// Deleting a detached copy on its own leaves the series' exception in
    /// place, so the occurrence does not reappear; use [`Store::restore`] for
    /// that.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] if there is no such item and
    /// [`StoreError::Sqlite`] on database failure.
    pub fn delete_item(&mut self, id: &str) -> Result<(), StoreError> {
        let tx = self.begin_step("Delete item")?;
        require_item(&tx, id)?;
        // Read the copies first: deleting the series cascades its exception rows away.
        let detached = tx
            .prepare(
                "SELECT detached_id FROM item_exceptions
                 WHERE series_id = ?1 AND kind = 'detached'",
            )?
            .query_map([id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for copy in detached {
            tx.execute("DELETE FROM items WHERE id = ?1", [copy])?;
        }
        tx.execute("DELETE FROM items WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }
}
