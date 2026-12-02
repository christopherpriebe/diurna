//! What occurs when: the occurrence query over a date range
//! ([`Store::occurrences`]) and the checks other modules use to ask whether an
//! item occurs on a given day ([`check_occurrence`], [`require_occurrence`]).

use std::collections::HashMap;

use diurna_core::{Date, Exception, ExceptionKind, ExceptionSet, Occurrence, Recurrence, Span};
use rusqlite::{Connection, Row};

use crate::columns::{collect_rows, date_col, SqlDate};
use crate::items::{query_items, require_item, StoredItem};
use crate::{Store, StoreError};

/// One item as it appears on one day: a one-off item, a detached copy, or one
/// expanded occurrence of a recurring series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemOccurrence {
    /// The id of the item (for a series occurrence, the series id).
    pub item_id: String,
    /// The date the occurrence starts on.
    pub date: Date,
    /// Display title.
    pub title: String,
    /// The item type id.
    pub type_id: String,
    /// The planned span, in minutes from midnight of `date`. It may end after
    /// 1440 when the item crosses midnight.
    pub planned: Span,
    /// Whether this is an occurrence of a recurring series (as opposed to a
    /// one-off item or detached copy).
    pub recurring: bool,
    /// What actually happened, if an actual is logged for this occurrence: a
    /// span in minutes from midnight of `date`, which may end after 1440.
    pub actual: Option<Span>,
    /// The key of the proposal the item was accepted from (`items.source`);
    /// for a series occurrence, the series' source. `None` for items the user
    /// created.
    pub source: Option<String>,
    /// For a one-off that replaced an occurrence of a series: the series and
    /// the day it replaced (the copy may since have moved to another day).
    /// `None` for ordinary items and series occurrences.
    pub detached_from: Option<Occurrence>,
}

impl Store {
    /// Lists the occurrences visible in `from..=to`, ordered by date, then by
    /// planned start, then by item id.
    ///
    /// The query looks one day back, as the prototype does: every occurrence
    /// that *starts* in `[from - 1 day, to]` is returned, so last night's item
    /// that crosses midnight is there to draw its tail on `from`. Each result
    /// keeps its own start date. Series are expanded with
    /// [`Recurrence::expand_overlapping`], honouring their skip and detach
    /// exceptions; one-off items (including detached copies) are included when
    /// their date is in the same window. Each result carries the actual logged
    /// for it, if any. Returns nothing if `from > to`.
    ///
    /// # Errors
    ///
    /// Rows outside the window are not read. If a row inside it is malformed
    /// (for example an item date that passes the schema's shape check but is
    /// not a real day, such as `2026-13-45`), the whole query fails with
    /// [`StoreError::MalformedRow`] naming the row, instead of silently
    /// dropping it or panicking. Database failures give
    /// [`StoreError::Sqlite`].
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Rule};
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// store.create_item(&NewItem {
    ///     type_id: "core/event".into(),
    ///     title: "Sleep".into(),
    ///     date: Date::parse("2026-10-01")?,
    ///     start_min: 1410,
    ///     dur_min: 450,
    ///     recur: Some(Rule::Daily),
    ///     until: None,
    ///     source: None,
    /// })?;
    /// let day = Date::parse("2026-10-11")?;
    /// let dates: Vec<_> = store
    ///     .occurrences(day, day)?
    ///     .iter()
    ///     .map(|o| o.date.to_string())
    ///     .collect();
    /// assert_eq!(dates, ["2026-10-10", "2026-10-11"]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn occurrences(&self, from: Date, to: Date) -> Result<Vec<ItemOccurrence>, StoreError> {
        occurrences_in(&self.conn, from, to)
    }
}

/// The body of [`Store::occurrences`], on any connection (so a mutator can
/// read inside its open step).
pub(crate) fn occurrences_in(
    conn: &Connection,
    from: Date,
    to: Date,
) -> Result<Vec<ItemOccurrence>, StoreError> {
    if from > to {
        return Ok(Vec::new());
    }
    let lookback = from.add_days(-1).unwrap_or(from);
    let (lo, hi) = (SqlDate(lookback), SqlDate(to));

    let exceptions = load_exceptions(conn, lookback, to)?;
    let actuals = load_actuals(conn, lookback, to)?;
    let series = query_items(
        conn,
        "WHERE recur IS NOT NULL AND date <= ?2 AND (until IS NULL OR until >= ?1)",
        [lo, hi],
    )?;
    let one_offs = query_items(
        conn,
        "WHERE recur IS NULL AND date BETWEEN ?1 AND ?2",
        [lo, hi],
    )?;

    let mut out = Vec::new();
    let no_exceptions = ExceptionSet::new();
    for item in series {
        let Some(rule) = item.recur else { continue };
        let recurrence = Recurrence::new(rule, item.date, item.until);
        let set = exceptions.get(&item.id).unwrap_or(&no_exceptions);
        for occ in recurrence.expand_overlapping(&item.id, from, to, set) {
            out.push(ItemOccurrence {
                item_id: item.id.clone(),
                date: occ.date,
                title: item.title.clone(),
                type_id: item.type_id.clone(),
                planned: Span::from_duration(item.start_min, item.dur_min),
                recurring: true,
                actual: actuals.get(&(item.id.clone(), occ.date)).copied(),
                source: item.source.clone(),
                detached_from: None,
            });
        }
    }
    for item in one_offs {
        out.push(ItemOccurrence {
            actual: actuals.get(&(item.id.clone(), item.date)).copied(),
            planned: Span::from_duration(item.start_min, item.dur_min),
            item_id: item.id,
            date: item.date,
            title: item.title,
            type_id: item.type_id,
            recurring: false,
            source: item.source,
            detached_from: item.detached_from,
        });
    }
    out.sort_by(|a, b| {
        (a.date, a.planned.start, &a.item_id).cmp(&(b.date, b.planned.start, &b.item_id))
    });
    Ok(out)
}

/// The query behind [`load_actuals`]; the `item_actuals_date` index serves it.
const ACTUALS_IN_RANGE_SQL: &str = "SELECT item_id, date, start_min, end_min FROM item_actuals
         WHERE date BETWEEN ?1 AND ?2";

/// The query behind [`load_exceptions`]; the `item_exceptions_date` index
/// serves it.
const EXCEPTIONS_IN_RANGE_SQL: &str =
    "SELECT series_id, date, kind, detached_id FROM item_exceptions
         WHERE date BETWEEN ?1 AND ?2";

/// Actuals dated in `lo..=hi`, keyed by item id and date.
fn load_actuals(
    conn: &Connection,
    lo: Date,
    hi: Date,
) -> Result<HashMap<(String, Date), Span>, StoreError> {
    let mut stmt = conn.prepare_cached(ACTUALS_IN_RANGE_SQL)?;
    let rows = collect_rows(&mut stmt, [SqlDate(lo), SqlDate(hi)], |r| {
        let item_id: String = r.get(0)?;
        let date = date_col(r, 1, "item_actuals", &item_id)?;
        Ok(((item_id, date), Span::new(r.get(2)?, r.get(3)?)))
    })?;
    Ok(rows.into_iter().collect())
}

/// Exceptions dated in `lo..=hi`, grouped by series id.
fn load_exceptions(
    conn: &Connection,
    lo: Date,
    hi: Date,
) -> Result<HashMap<String, ExceptionSet>, StoreError> {
    let mut stmt = conn.prepare_cached(EXCEPTIONS_IN_RANGE_SQL)?;
    let rows = collect_rows(&mut stmt, [SqlDate(lo), SqlDate(hi)], |r| {
        let series_id: String = r.get(0)?;
        let exception = exception_from_row(r, &series_id, 1)?;
        Ok((series_id, exception))
    })?;
    let mut map: HashMap<String, ExceptionSet> = HashMap::new();
    for (series_id, exception) in rows {
        map.entry(series_id).or_default().insert(exception);
    }
    Ok(map)
}

/// Builds an [`Exception`] from `item_exceptions` columns `date`, `kind` and
/// `detached_id`, which start at `first` in `row`.
fn exception_from_row(
    row: &Row<'_>,
    series_id: &str,
    first: usize,
) -> Result<Exception, StoreError> {
    let key = format!("{series_id}@exception");
    let date = date_col(row, first, "item_exceptions", &key)?;
    let kind: String = row.get(first + 1)?;
    let detached_id: Option<String> = row.get(first + 2)?;
    let kind = ExceptionKind::from_columns(&kind, detached_id.as_deref()).map_err(|source| {
        StoreError::MalformedRow {
            table: "item_exceptions",
            key: format!("{series_id}@{date}"),
            source,
        }
    })?;
    Ok(Exception { date, kind })
}

/// The recurrence of a series, or `None` for a one-off item.
pub(crate) fn recurrence_of(item: &StoredItem) -> Option<Recurrence> {
    item.recur
        .map(|rule| Recurrence::new(rule, item.date, item.until))
}

/// Fails unless `series` occurs on `date`, taking its exceptions into account.
/// A one-off item always passes.
pub(crate) fn check_series_occurs(
    conn: &Connection,
    series: &StoredItem,
    date: Date,
) -> Result<(), StoreError> {
    let Some(recurrence) = recurrence_of(series) else {
        return Ok(());
    };
    let exceptions = load_series_exceptions(conn, &series.id)?;
    if recurrence.occurs_on(date, &exceptions) {
        Ok(())
    } else {
        Err(StoreError::NotAnOccurrence {
            item_id: series.id.clone(),
            date,
        })
    }
}

/// Fails unless `item` has an occurrence on `date`: a series must occur there
/// (see [`check_series_occurs`]); a one-off item has exactly one, on its own date.
pub(crate) fn check_occurrence(
    conn: &Connection,
    item: &StoredItem,
    date: Date,
) -> Result<(), StoreError> {
    if item.is_series() {
        check_series_occurs(conn, item, date)
    } else if item.date == date {
        Ok(())
    } else {
        Err(StoreError::NotAnOccurrence {
            item_id: item.id.clone(),
            date,
        })
    }
}

/// Reads the item `item_id` and checks that it has an occurrence on `date`
/// (see [`check_occurrence`]), so callers can attach data to that occurrence.
///
/// Fails with [`StoreError::ItemNotFound`] or [`StoreError::NotAnOccurrence`].
pub(crate) fn require_occurrence(
    conn: &Connection,
    item_id: &str,
    date: Date,
) -> Result<StoredItem, StoreError> {
    let item = require_item(conn, item_id)?;
    check_occurrence(conn, &item, date)?;
    Ok(item)
}

/// All exceptions of one series.
pub(crate) fn load_series_exceptions(
    conn: &Connection,
    series_id: &str,
) -> Result<ExceptionSet, StoreError> {
    let mut stmt = conn.prepare_cached(
        "SELECT date, kind, detached_id FROM item_exceptions WHERE series_id = ?1",
    )?;
    let rows = stmt
        .query_map([series_id], |r| Ok(exception_from_row(r, series_id, 0)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut set = ExceptionSet::new();
    for exception in rows {
        set.insert(exception?);
    }
    Ok(set)
}

#[cfg(test)]
mod tests {
    use super::{ACTUALS_IN_RANGE_SQL, EXCEPTIONS_IN_RANGE_SQL};
    use crate::Store;

    /// The plan SQLite chooses for `sql` with two date bounds, one line per step.
    fn plan(store: &Store, sql: &str) -> Vec<String> {
        store
            .conn()
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap()
            .query_map(["2026-10-01", "2026-10-31"], |r| r.get::<_, String>(3))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    /// `occurrences()` reads actuals and exceptions by date range; both must
    /// use their date index instead of scanning every row ever logged.
    #[test]
    fn occurrences_range_query_uses_the_date_indexes() {
        let store = Store::open_in_memory().unwrap();
        for (sql, index) in [
            (ACTUALS_IN_RANGE_SQL, "item_actuals_date"),
            (EXCEPTIONS_IN_RANGE_SQL, "item_exceptions_date"),
        ] {
            let steps = plan(&store, sql);
            assert!(
                steps.iter().any(|s| s.contains(index)),
                "plan for {sql:?} does not use {index}: {steps:?}"
            );
            assert!(
                !steps.iter().any(|s| s.starts_with("SCAN")),
                "plan for {sql:?} scans the table: {steps:?}"
            );
        }
    }
}
