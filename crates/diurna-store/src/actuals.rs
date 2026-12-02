//! Actuals and the live timer.
//!
//! An *actual* is what really happened to an occurrence: a span in minutes
//! from local midnight of the occurrence's date (`item_actuals`, one per item
//! and date). It may end after 1440 when the occurrence ran past midnight and
//! always has `end > start`.
//!
//! The *timer* is the prototype's `running`: at most one item has a start
//! instant and the date of the occurrence it measures. Stopping it turns the
//! elapsed time into that day's actual.
//!
//! # No clock, no time zone
//!
//! The store never reads the clock and knows nothing about time zones. Timer
//! operations take "now" as epoch milliseconds, and a `midnight_ms` function
//! that gives the epoch milliseconds of the first instant of a local date
//! (usually midnight; on a day where daylight saving skips midnight, the first
//! instant that exists). The caller owns both, so tests can pin them. A timer
//! is stored by its start instant (epoch ms), and is converted with the
//! midnight of the date it belongs to, like the prototype's `minsSince`.
//!
//! Start and end are minutes from that day's first instant, counted in real
//! time. Across a daylight-saving change the duration is therefore the time
//! that really passed, and the end can differ by the shift from what the wall
//! clock showed. A timer from 23:00 across the autumn change, stopped when the
//! clock reads 01:30, records 23:00 to 02:30 of the next day (`1380..1590`)
//! and lasts 3½ hours.
//!
//! # Examples
//!
//! See [`Store::start_timer`] for a timer run from start to stop.

use diurna_core::{Date, Minutes, Span};
use rusqlite::{params, Connection, OptionalExtension};

use crate::columns::SqlDate;
use crate::items::{
    clear_running, clear_running_on, query_items, require_item, set_running, StoredItem,
};
use crate::occurrences::require_occurrence;
use crate::{Store, StoreError};

/// A timer that was converted into an actual by [`Store::stop_timer`] or by
/// [`Store::start_timer`] starting another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoppedTimer {
    /// The date of the occurrence that was measured.
    pub date: Date,
    /// The actual that was stored for it.
    pub actual: Span,
}

/// Milliseconds in a minute.
const MS_PER_MINUTE: i64 = 60_000;

/// Minutes from `midnight_ms` to `instant_ms`, rounded to the nearest minute
/// (halves up, like JavaScript's `Math.round`) and clamped to [`Minutes`].
fn minutes_between(midnight_ms: i64, instant_ms: i64) -> Minutes {
    let ms = instant_ms
        .saturating_sub(midnight_ms)
        .saturating_add(MS_PER_MINUTE / 2);
    let minutes = ms.div_euclid(MS_PER_MINUTE);
    Minutes::try_from(minutes).unwrap_or(if minutes < 0 {
        Minutes::MIN
    } else {
        Minutes::MAX
    })
}

/// The actual span of a timer started at `since_ms` and stopped at `now_ms`
/// on an occurrence whose date starts at `midnight_ms`. A timer shorter than
/// a minute still counts as one minute (the schema needs `end > start`).
fn timer_span(midnight_ms: i64, since_ms: i64, now_ms: i64) -> Span {
    let start = minutes_between(midnight_ms, since_ms);
    let end = minutes_between(midnight_ms, now_ms).max(start.saturating_add(1));
    Span::new(start, end)
}

/// Stores `span` as the actual of `id` on `day`, replacing any existing one.
pub(crate) fn upsert_actual(
    conn: &Connection,
    id: &str,
    day: Date,
    span: Span,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO item_actuals (item_id, date, start_min, end_min) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (item_id, date) DO UPDATE SET start_min = ?3, end_min = ?4",
        params![id, SqlDate(day), span.start, span.end],
    )?;
    Ok(())
}

/// Converts the running timer of `item`, if any, into that day's actual.
fn stop_item_timer(
    conn: &Connection,
    item: &StoredItem,
    now_ms: i64,
    midnight_ms: &impl Fn(Date) -> i64,
) -> Result<Option<StoppedTimer>, StoreError> {
    let Some(timer) = item.running else {
        return Ok(None);
    };
    let actual = timer_span(midnight_ms(timer.date), timer.since_ms, now_ms);
    upsert_actual(conn, &item.id, timer.date, actual)?;
    clear_running(conn, &item.id)?;
    Ok(Some(StoppedTimer {
        date: timer.date,
        actual,
    }))
}

/// Fails with [`StoreError::InvalidActual`] for an empty or inverted span.
pub(crate) fn check_actual(span: Span) -> Result<(), StoreError> {
    if span.end <= span.start {
        return Err(StoreError::InvalidActual {
            start: span.start,
            end: span.end,
        });
    }
    Ok(())
}

/// The body of [`Store::set_actual`], inside an open step.
pub(crate) fn set_actual_in(
    conn: &Connection,
    item_id: &str,
    date: Date,
    span: Span,
) -> Result<(), StoreError> {
    require_occurrence(conn, item_id, date)?;
    upsert_actual(conn, item_id, date, span)?;
    clear_running_on(conn, item_id, date)
}

impl Store {
    /// Logs the actual span of the occurrence of `item_id` on `date`, or
    /// replaces the one already there. `span` is in minutes from local
    /// midnight of `date` and may pass 1440 (or start before 0) when the
    /// occurrence crossed midnight.
    ///
    /// As in the prototype, logging an actual stops a timer that is running on
    /// that same occurrence, without converting it: the span you entered wins.
    /// A timer on another occurrence is left alone.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::InvalidActual`] unless `span.end > span.start`,
    /// [`StoreError::ItemNotFound`] for an unknown id,
    /// [`StoreError::NotAnOccurrence`] if the item does not occur on `date`
    /// (a one-off item occurs only on its own date; a series on its rule's
    /// days, not skipped or detached ones), and [`StoreError::Sqlite`] on
    /// database failure. On error nothing is changed.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Span};
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-11")?;
    /// let id = store.create_item(&NewItem {
    ///     type_id: "core/event".into(),
    ///     title: "Run".into(),
    ///     date: day,
    ///     start_min: 420,
    ///     dur_min: 45,
    ///     recur: None,
    ///     until: None,
    ///     source: None,
    /// })?;
    /// store.set_actual(&id, day, Span::new(430, 480))?;
    /// assert_eq!(store.get_actual(&id, day)?, Some(Span::new(430, 480)));
    /// assert_eq!(store.occurrences(day, day)?[0].actual, Some(Span::new(430, 480)));
    /// store.clear_actual(&id, day)?;
    /// assert_eq!(store.get_actual(&id, day)?, None);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn set_actual(&mut self, item_id: &str, date: Date, span: Span) -> Result<(), StoreError> {
        check_actual(span)?;
        let tx = self.begin_step("Log actual")?;
        set_actual_in(&tx, item_id, date, span)?;
        tx.commit()?;
        Ok(())
    }

    /// Reads the actual of the occurrence of `item_id` on `date`; `None` if
    /// none is logged (or the item does not exist).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure.
    pub fn get_actual(&self, item_id: &str, date: Date) -> Result<Option<Span>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT start_min, end_min FROM item_actuals WHERE item_id = ?1 AND date = ?2",
                params![item_id, SqlDate(date)],
                |r| Ok(Span::new(r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    /// Removes the actual of the occurrence of `item_id` on `date` (the
    /// prototype's `clearact`) and returns whether there was one. A running
    /// timer is not touched. Clearing an actual that does not exist is not an
    /// error.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] on database failure.
    pub fn clear_actual(&mut self, item_id: &str, date: Date) -> Result<bool, StoreError> {
        let tx = self.begin_step("Clear actual")?;
        let removed = tx.execute(
            "DELETE FROM item_actuals WHERE item_id = ?1 AND date = ?2",
            params![item_id, SqlDate(date)],
        )?;
        tx.commit()?;
        Ok(removed > 0)
    }

    /// The item whose timer is running, if any.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::MalformedRow`] if the row is unreadable and
    /// [`StoreError::Sqlite`] on database failure.
    pub fn running_item(&self) -> Result<Option<StoredItem>, StoreError> {
        Ok(query_items(&self.conn, "WHERE running_since IS NOT NULL", [])?.pop())
    }

    /// Starts the timer on the occurrence of `item_id` on `date` at `now_ms`
    /// (epoch milliseconds), after stopping the timer of any other item: that
    /// one is converted into its day's actual, as [`Store::stop_timer`] does,
    /// and returned. Port of the prototype's `startnow`.
    ///
    /// The store has no clock and no time zone. `now_ms` is the caller's
    /// current time, and `midnight_ms` gives the epoch milliseconds of the
    /// first instant of a local date: midnight, or on a day where daylight
    /// saving skips midnight, the first instant that exists. A stopped
    /// timer's span is counted in real elapsed minutes from that instant (see
    /// the module docs for daylight-saving days). It is
    /// only called for the date of a timer that has to be stopped. Starting a
    /// timer on an item whose own timer runs on the same day is a no-op that
    /// keeps its start (`None` is returned); if it runs on another day, that
    /// timer is stopped first and its actual recorded, like any other item's.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] for an unknown id,
    /// [`StoreError::NotAnOccurrence`] if the item does not occur on `date`,
    /// and [`StoreError::Sqlite`] on database failure. On error nothing is
    /// changed, including the other timer.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Span};
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-11")?;
    /// let id = store.create_item(&NewItem {
    ///     type_id: "core/event".into(),
    ///     title: "Run".into(),
    ///     date: day,
    ///     start_min: 420,
    ///     dur_min: 45,
    ///     recur: None,
    ///     until: None,
    ///     source: None,
    /// })?;
    /// // The caller's clock and time zone: here, local midnight is epoch 0.
    /// let midnight = |_: Date| 0;
    /// let minute = 60_000;
    /// store.start_timer(&id, day, 430 * minute, midnight)?;
    /// let stopped = store.stop_timer(&id, 475 * minute, midnight)?;
    /// assert_eq!(stopped.map(|s| s.actual), Some(Span::new(430, 475)));
    /// assert_eq!(store.get_actual(&id, day)?, Some(Span::new(430, 475)));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn start_timer(
        &mut self,
        item_id: &str,
        date: Date,
        now_ms: i64,
        midnight_ms: impl Fn(Date) -> i64,
    ) -> Result<Option<StoppedTimer>, StoreError> {
        let tx = self.begin_step("Start timer")?;
        require_occurrence(&tx, item_id, date)?;
        let running = query_items(&tx, "WHERE running_since IS NOT NULL", [])?;
        // Only one timer runs at a time, so this is the item's own if it is
        // running on `date` already: nothing to do, and `since` stays.
        if running
            .iter()
            .any(|i| i.id == item_id && i.running.is_some_and(|t| t.date == date))
        {
            return Ok(None);
        }
        // Any other timer stops and is recorded, including the item's own on
        // another day.
        let mut stopped = None;
        for other in &running {
            stopped = stop_item_timer(&tx, other, now_ms, &midnight_ms)?;
        }
        set_running(&tx, item_id, date, now_ms)?;
        tx.commit()?;
        Ok(stopped)
    }

    /// Stops the timer of `item_id` at `now_ms` (epoch milliseconds) and turns
    /// it into the actual of the occurrence it measured (the prototype's
    /// `stopRun`). The span runs from the start instant to `now_ms`, both
    /// counted in real elapsed minutes from `midnight_ms(date)` and rounded to
    /// the nearest minute; a span of less than a minute becomes one minute. So
    /// across a daylight-saving change the duration is the time that passed,
    /// and the end can differ by the shift from what the wall clock showed
    /// (a timer from 23:00 across the autumn change, stopped when the clock
    /// reads 01:30, ends at 1590 and lasts 3½ hours). An actual already logged
    /// for that day is replaced.
    ///
    /// Returns what was stored, or `None` if the item has no running timer.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::ItemNotFound`] for an unknown id and
    /// [`StoreError::Sqlite`] on database failure. On error nothing is
    /// changed.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Span};
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-11")?;
    /// let id = store.create_item(&NewItem {
    ///     type_id: "core/event".into(),
    ///     title: "Run".into(),
    ///     date: day,
    ///     start_min: 420,
    ///     dur_min: 45,
    ///     recur: None,
    ///     until: None,
    ///     source: None,
    /// })?;
    /// let midnight = |_: Date| 0; // local midnight is epoch 0 in this example
    /// let minute = 60_000;
    ///
    /// // Nothing is running yet.
    /// assert_eq!(store.stop_timer(&id, 0, midnight)?, None);
    ///
    /// // Started at 07:10:20 and stopped at 07:55:30: rounded to the minute.
    /// store.start_timer(&id, day, 430 * minute + 20_000, midnight)?;
    /// let stopped = store.stop_timer(&id, 475 * minute + 30_000, midnight)?;
    /// assert_eq!(stopped.map(|s| s.actual), Some(Span::new(430, 476)));
    ///
    /// // A timer stopped within its first minute still lasts one minute.
    /// store.start_timer(&id, day, 500 * minute, midnight)?;
    /// let stopped = store.stop_timer(&id, 500 * minute + 5_000, midnight)?;
    /// assert_eq!(stopped.map(|s| s.actual), Some(Span::new(500, 501)));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn stop_timer(
        &mut self,
        item_id: &str,
        now_ms: i64,
        midnight_ms: impl Fn(Date) -> i64,
    ) -> Result<Option<StoppedTimer>, StoreError> {
        let tx = self.begin_step("Stop timer")?;
        let item = require_item(&tx, item_id)?;
        let stopped = stop_item_timer(&tx, &item, now_ms, &midnight_ms)?;
        tx.commit()?;
        Ok(stopped)
    }
}
