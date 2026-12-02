//! Plugin field values on items: the typed side of the `item_fields` table.
//!
//! The model (series-level and per-day slots, the merge rule, and what each
//! structural edit does with the rows) is described once, in the "Plugin data"
//! section of the crate docs. This module is its typed side: the checks on
//! what may be written, the JSON encoding, and [`Store::set_field`],
//! [`Store::clear_field`] and the merged reads [`Store::fields_for`] and
//! [`Store::fields_for_occurrences`]. The row-level SQL that moves, copies and
//! promotes field rows during those edits lives with the edits, in the
//! `scoped` module, next to the actuals and notes that travel with them.
//!
//! # Values
//!
//! Values are stored as the JSON of [`FieldValue`] (for example
//! `{"number":8.0}`), the same shape the SDK uses across the plugin boundary.
//! The store checks only what it can without a manifest: names are not empty,
//! the phase is `plan` or `actual`, and numbers, including those in rows
//! cells, are finite (JSON has no NaN; `serde_json` would write it as
//! `null`). Whether a key is declared and the
//! value fits its field-def is checked by the host before it calls the store
//! (`diurna_host::validate_field_write`). Values of keys that are no longer
//! declared are kept and returned like any other.
//!
//! [`FieldValue`]: diurna_sdk::FieldValue

use std::collections::{BTreeMap, HashMap, HashSet};

use diurna_core::{Date, Span};
use diurna_sdk::{CellValue, Field, FieldValue, Phase, PluginData};
use rusqlite::{params, Connection};

use crate::actuals::upsert_actual;
use crate::columns::{collect_rows, in_list, in_list_sql, opt_date_col, InRow, SqlDate, SqlPhase};
use crate::items::{checked_new_item, insert_item, load_item, new_id, require_item};
use crate::occurrences::check_occurrence;
use crate::NewItem;
use crate::{Store, StoreError};

/// Rejects an empty plugin or key: the store keys all plugin data by them.
pub(crate) fn check_names(plugin: &str, key: &str) -> Result<(), StoreError> {
    if plugin.is_empty() || key.is_empty() {
        return Err(StoreError::InvalidPluginData(
            "the plugin and the key must not be empty".into(),
        ));
    }
    Ok(())
}

/// Rejects names and values the store will not write; see the module docs.
pub(crate) fn check_write(plugin: &str, key: &str, value: &FieldValue) -> Result<(), StoreError> {
    check_names(plugin, key)?;
    let finite = match value {
        FieldValue::Number(n) => n.is_finite(),
        FieldValue::Rows(rows) => rows
            .iter()
            .flat_map(|row| &row.cells)
            .all(|cell| !matches!(cell.value, CellValue::Number(n) if !n.is_finite())),
        _ => true,
    };
    if !finite {
        return Err(StoreError::InvalidPluginData(format!(
            "{plugin}.{key}: number is not finite"
        )));
    }
    Ok(())
}

/// The value as stored: stable JSON of the SDK's serde shape.
pub(crate) fn encode(value: &FieldValue) -> Result<String, StoreError> {
    serde_json::to_string(value)
        .map_err(|e| StoreError::InvalidPluginData(format!("cannot encode value: {e}")))
}

/// Reads a stored value back; `table` and `key` name the row if it is bad.
pub(crate) fn decode(table: &'static str, key: &str, json: &str) -> Result<FieldValue, StoreError> {
    serde_json::from_str(json).map_err(|e| StoreError::MalformedValue {
        table,
        key: key.to_string(),
        detail: e.to_string(),
    })
}

/// Writes one field row, replacing the value of the same slot. The unique
/// index folds a null date to '', so that is the conflict target; an unchanged
/// value updates nothing and logs nothing.
fn upsert_field(
    conn: &Connection,
    item_id: &str,
    date: Option<Date>,
    plugin: &str,
    key: &str,
    phase: SqlPhase,
    json: &str,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO item_fields (item_id, date, plugin, key, phase, value_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (item_id, COALESCE(date, ''), plugin, key, phase)
         DO UPDATE SET value_json = excluded.value_json
             WHERE value_json IS NOT excluded.value_json",
        params![item_id, date.map(SqlDate), plugin, key, phase, json],
    )?;
    Ok(())
}

/// The body of [`Store::set_field`], inside an open step: `json` is the
/// encoded value.
pub(crate) fn set_field_in(
    conn: &Connection,
    item_id: &str,
    date: Option<Date>,
    plugin: &str,
    key: &str,
    phase: SqlPhase,
    json: &str,
) -> Result<(), StoreError> {
    let item = require_item(conn, item_id)?;
    if let Some(date) = date {
        check_occurrence(conn, &item, date)?;
    } else if item.is_series() && !phase.is_plan() {
        return Err(StoreError::InvalidPluginData(format!(
            "an actual value of series {item_id:?} needs a day"
        )));
    }
    // A one-off's canonical slot is its own date (D23), whichever form
    // the caller used, so the value moves with the item.
    let date = if item.is_series() {
        date
    } else {
        Some(item.date)
    };
    upsert_field(conn, item_id, date, plugin, key, phase, json)
}

/// The body of [`Store::clear_field`], inside an open step; returns whether a
/// value was removed.
pub(crate) fn clear_field_in(
    conn: &Connection,
    item_id: &str,
    date: Option<Date>,
    plugin: &str,
    key: &str,
    phase: SqlPhase,
) -> Result<bool, StoreError> {
    // On a one-off both forms name the same value, and an undated row may
    // also be there as an inherited base (D23): remove both.
    let both_forms = match load_item(conn, item_id)? {
        Some(item) if !item.is_series() => date.is_none_or(|d| d == item.date),
        _ => false,
    };
    // `IS` compares NULLs as equal, which `=` does not.
    let removed = if both_forms {
        conn.execute(
            "DELETE FROM item_fields
             WHERE item_id = ?1 AND (date IS NULL OR date = (SELECT date FROM items WHERE id = ?1))
               AND plugin = ?2 AND key = ?3 AND phase = ?4",
            params![item_id, plugin, key, phase],
        )?
    } else {
        conn.execute(
            "DELETE FROM item_fields
             WHERE item_id = ?1 AND date IS ?2 AND plugin = ?3 AND key = ?4 AND phase = ?5",
            params![item_id, date.map(SqlDate), plugin, key, phase],
        )?
    };
    Ok(removed > 0)
}

/// The plan values of one plugin, encoded: its id and `(key, json)` pairs.
type EncodedPlan<'a> = (&'a str, Vec<(&'a str, String)>);

/// An item to create with the plan values of one or more plugins and,
/// perhaps, an actual, checked and encoded, ready to write inside an open
/// step.
pub(crate) struct NewPlanItem<'a> {
    item: NewItem,
    plans: Vec<EncodedPlan<'a>>,
    actual: Option<Span>,
}

impl<'a> NewPlanItem<'a> {
    /// Checks everything [`Store::create_item_with_plan`] checks before it
    /// opens a step.
    pub(crate) fn checked(
        item: &NewItem,
        plugin: &'a str,
        plan: &'a [Field],
        actual: Option<Span>,
    ) -> Result<Self, StoreError> {
        Self::checked_plans(item, &[(plugin, plan)], actual)
    }

    /// Like [`NewPlanItem::checked`] for the plan values of several plugins.
    pub(crate) fn checked_plans(
        item: &NewItem,
        plans: &[(&'a str, &'a [Field])],
        actual: Option<Span>,
    ) -> Result<Self, StoreError> {
        let item = checked_new_item(item)?;
        if let Some(span) = actual.filter(|s| s.end <= s.start) {
            return Err(StoreError::InvalidActual {
                start: span.start,
                end: span.end,
            });
        }
        let plans = plans
            .iter()
            .map(|&(plugin, plan)| {
                let values = plan
                    .iter()
                    .map(|f| {
                        check_write(plugin, &f.key, &f.value)?;
                        Ok((f.key.as_str(), encode(&f.value)?))
                    })
                    .collect::<Result<Vec<_>, StoreError>>()?;
                Ok((plugin, values))
            })
            .collect::<Result<Vec<_>, StoreError>>()?;
        Ok(NewPlanItem {
            item,
            plans,
            actual,
        })
    }

    /// Writes the item, its plan values and its actual; returns the new id.
    pub(crate) fn insert(&self, conn: &Connection) -> Result<String, StoreError> {
        let id = new_id();
        insert_item(conn, &id, &self.item)?;
        let date = (self.item.recur.is_none()).then_some(self.item.date);
        for (plugin, values) in &self.plans {
            for (key, json) in values {
                upsert_field(conn, &id, date, plugin, key, SqlPhase::PLAN, json)?;
            }
        }
        if let Some(span) = self.actual {
            upsert_actual(conn, &id, self.item.date, span)?;
        }
        Ok(id)
    }
}

/// One stored field value, decoded.
struct FieldRow {
    /// `None` for a series-level value.
    date: Option<Date>,
    plugin: String,
    key: String,
    /// The phase the value is in.
    phase: SqlPhase,
    value: FieldValue,
}

impl FieldRow {
    /// The columns [`FieldRow::from_sql`] reads, in order.
    const COLUMNS: &'static str = "item_id, date, plugin, key, phase, value_json";

    /// Reads a row selected with [`FieldRow::COLUMNS`]: the item id and the
    /// decoded row.
    ///
    /// # Errors
    ///
    /// [`StoreError::MalformedRow`] for a date that is not a real day and
    /// [`StoreError::MalformedValue`] naming the row for an unknown phase or
    /// a value that is not a field value.
    fn from_sql(r: &rusqlite::Row<'_>) -> Result<(String, Self), StoreError> {
        let item_id: String = r.get(0)?;
        let plugin: String = r.get(2)?;
        let key: String = r.get(3)?;
        let date = opt_date_col(r, 1, "item_fields", &format!("{item_id}/{plugin}.{key}"))?;
        let row_key = format!(
            "{item_id}@{}/{plugin}.{key}",
            date.map_or_else(|| "*".to_string(), |d| d.to_string())
        );
        let phase = r.get::<_, SqlPhase>(4).in_row("item_fields", &row_key)?;
        let value = decode("item_fields", &row_key, &r.get::<_, String>(5)?)?;
        let row = Self {
            date,
            plugin,
            key,
            phase,
            value,
        };
        Ok((item_id, row))
    }
}

/// Reads the decoded rows of a statement selecting [`FieldRow::COLUMNS`].
fn query_field_rows(
    stmt: &mut rusqlite::Statement<'_>,
    params: impl rusqlite::Params,
) -> Result<Vec<(String, FieldRow)>, StoreError> {
    collect_rows(stmt, params, FieldRow::from_sql)
}

/// The merged value maps of one plugin: `(plan, actual)` by key.
type PhaseMaps = (BTreeMap<String, FieldValue>, BTreeMap<String, FieldValue>);

/// Merges `rows` (series-level first, then per-day, so the latter win) into
/// per-plugin data ordered by plugin and key.
fn merge<'a>(rows: impl Iterator<Item = &'a FieldRow>) -> Vec<PluginData> {
    let mut plugins: BTreeMap<&str, PhaseMaps> = BTreeMap::new();
    for row in rows {
        let (plan, actual) = plugins.entry(&row.plugin).or_default();
        let map = if row.phase.is_plan() { plan } else { actual };
        map.insert(row.key.clone(), row.value.clone());
    }
    let fields = |map: BTreeMap<String, FieldValue>| {
        map.into_iter()
            .map(|(key, value)| Field { key, value })
            .collect()
    };
    plugins
        .into_iter()
        .map(|(plugin, (plan, actual))| PluginData {
            plugin: plugin.to_string(),
            plan: fields(plan),
            actual: fields(actual),
        })
        .collect()
}

/// The rows of `ids` that are series-level or dated within `first..=last`,
/// series-level first so that merging day values over them wins.
fn field_rows_between(
    conn: &Connection,
    ids: &HashSet<&str>,
    first: Date,
    last: Date,
) -> Result<Vec<(String, FieldRow)>, StoreError> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {} FROM item_fields
         WHERE item_id {}
           AND (date IS NULL OR date BETWEEN ?2 AND ?3)
         ORDER BY date IS NOT NULL, date",
        FieldRow::COLUMNS,
        in_list_sql(1)
    ))?;
    query_field_rows(
        &mut stmt,
        params![in_list(ids), SqlDate(first), SqlDate(last)],
    )
}

impl Store {
    /// Sets the value of a plugin field on an item, replacing the one with the
    /// same `(plugin, key, phase)` and date. `date` is `None` for the item as
    /// a whole (for a series, the value every occurrence starts from), or the
    /// occurrence the value belongs to. A series accepts a date only if it is
    /// a real occurrence (as for notes and actuals); a one-off item accepts
    /// `None` or its own date, which both write the value dated with the
    /// item's own date.
    ///
    /// Setting the value that is already stored changes nothing and leaves no
    /// undo step.
    ///
    /// `phase` must be [`Phase::Plan`] or [`Phase::Actual`]. The store does
    /// not know manifests: whether `key` is declared and `value` fits it is
    /// the caller's job (`diurna_host::validate_field_write`).
    ///
    /// This is one undo step, labelled `Edit field`.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidPluginData`] for an empty `plugin` or `key`,
    /// [`Phase::Both`], a number that is NaN or infinite, or a
    /// [`Phase::Actual`] value on a series without a `date` (an actual
    /// belongs to a day; it would read as logged on every occurrence);
    /// [`StoreError::ItemNotFound`]; [`StoreError::NotAnOccurrence`] if `date`
    /// is not an occurrence of the item; [`StoreError::Sqlite`] on database
    /// failure. On error nothing is changed.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Rule};
    /// use diurna_sdk::{FieldValue, Phase};
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let (monday, next) = (Date::parse("2026-10-05")?, Date::parse("2026-10-12")?);
    /// let id = store.create_item(&NewItem {
    ///     type_id: "running/run".into(),
    ///     title: "Run".into(),
    ///     date: monday,
    ///     start_min: 420,
    ///     dur_min: 45,
    ///     recur: Some(Rule::Weekly),
    ///     until: None,
    ///     source: None,
    /// })?;
    /// store.set_field(&id, None, "running", "distance", Phase::Plan, &FieldValue::Number(8.0))?;
    /// store.set_field(&id, Some(next), "running", "distance", Phase::Plan, &FieldValue::Number(12.0))?;
    ///
    /// let on = |day| store.fields_for(&id, day);
    /// assert_eq!(on(monday)?[0].plan[0].value, FieldValue::Number(8.0));
    /// assert_eq!(on(next)?[0].plan[0].value, FieldValue::Number(12.0));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn set_field(
        &mut self,
        item_id: &str,
        date: Option<Date>,
        plugin: &str,
        key: &str,
        phase: Phase,
        value: &FieldValue,
    ) -> Result<(), StoreError> {
        check_write(plugin, key, value)?;
        let json = encode(value)?;
        let phase = SqlPhase::new(phase)?;
        let tx = self.begin_step("Edit field")?;
        set_field_in(&tx, item_id, date, plugin, key, phase, &json)?;
        tx.commit()?;
        Ok(())
    }

    /// Creates an item and stores `plan` (plan-phase values of `plugin`) and,
    /// if given, its `actual` span on it in one undo step, `Add item`.
    ///
    /// This is how accepting a proposal turns it into an item: the values
    /// land where [`Store::set_field`] puts them, series-level for a series
    /// and on the item's own date for a one-off (D23); the actual is logged
    /// on the item's own date. One undo removes the item with its values and
    /// actual together. (Logging an actual on a standing proposal is how it
    /// becomes a real item.)
    ///
    /// As [`Store::create_item`], plus the checks of [`Store::set_field`] on
    /// every value (the host validates against the manifest first).
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidUntil`] as for `create_item`;
    /// [`StoreError::InvalidActual`] for an `actual` that ends before it
    /// starts (or is empty); [`StoreError::InvalidPluginData`] for an empty
    /// `plugin` or key or a number that is not finite; [`StoreError::Sqlite`]
    /// on database failure.
    /// Nothing is stored on error.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::{Date, Span};
    /// use diurna_sdk::{Field, FieldValue};
    /// use diurna_store::{NewItem, Store};
    ///
    /// let mut store = Store::open_in_memory()?;
    /// let day = Date::parse("2026-10-12")?;
    /// let id = store.create_item_with_plan(
    ///     &NewItem {
    ///         type_id: "running/run".into(),
    ///         title: "Long run".into(),
    ///         date: day,
    ///         start_min: 480,
    ///         dur_min: 90,
    ///         recur: None,
    ///         until: None,
    ///         source: Some("run:2026-W42:long".into()),
    ///     },
    ///     "running",
    ///     &[Field::new("distance", FieldValue::Number(34.0))],
    ///     None,
    /// )?;
    /// assert_eq!(store.fields_for(&id, day)?[0].plan[0].value, FieldValue::Number(34.0));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn create_item_with_plan(
        &mut self,
        item: &NewItem,
        plugin: &str,
        plan: &[Field],
        actual: Option<Span>,
    ) -> Result<String, StoreError> {
        self.create_item_with_plans(item, &[(plugin, plan)], actual)
    }

    /// Like [`Store::create_item_with_plan`], with the plan values of several
    /// plugins: each `(plugin, plan)` pair is written under its plugin, all in
    /// the one undo step `Add item`. Quick-add uses it to give a new block
    /// both an overhead preset (`core-overhead`) and `open` (`core`).
    ///
    /// # Errors
    ///
    /// As [`Store::create_item_with_plan`]. Nothing is stored on error.
    pub fn create_item_with_plans(
        &mut self,
        item: &NewItem,
        plans: &[(&str, &[Field])],
        actual: Option<Span>,
    ) -> Result<String, StoreError> {
        let new = NewPlanItem::checked_plans(item, plans, actual)?;
        let tx = self.begin_step("Add item")?;
        let id = new.insert(&tx)?;
        tx.commit()?;
        Ok(id)
    }

    /// Deletes the value of a plugin field (the series-level one when `date`
    /// is `None`, otherwise that day's) and returns whether there was one.
    /// Clearing a day's value lets the series-level value show again. For a
    /// one-off, `None` and its own date both remove the value, whichever form
    /// it was set in, together with any undated base value.
    /// Clearing a value that does not exist is not an error and leaves no undo
    /// step.
    ///
    /// This is one undo step, labelled `Clear field`.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidPluginData`] for [`Phase::Both`];
    /// [`StoreError::Sqlite`] on database failure.
    pub fn clear_field(
        &mut self,
        item_id: &str,
        date: Option<Date>,
        plugin: &str,
        key: &str,
        phase: Phase,
    ) -> Result<bool, StoreError> {
        let phase = SqlPhase::new(phase)?;
        let tx = self.begin_step("Clear field")?;
        let removed = clear_field_in(&tx, item_id, date, plugin, key, phase)?;
        tx.commit()?;
        Ok(removed)
    }

    /// The plugin data of one occurrence of an item: per plugin, its plan and
    /// actual fields, with a per-day value replacing the series-level value
    /// for the same `(plugin, key, phase)`. Plugins and fields come in
    /// alphabetical order. Nothing is checked against the item: an unknown id
    /// or a date that is no occurrence gives whatever series-level values
    /// exist (none for an unknown id).
    ///
    /// Use [`Store::fields_for_occurrences`] for many occurrences.
    ///
    /// # Errors
    ///
    /// [`StoreError::MalformedValue`] if a stored value is not a field value;
    /// [`StoreError::Sqlite`] on database failure.
    pub fn fields_for(&self, item_id: &str, date: Date) -> Result<Vec<PluginData>, StoreError> {
        Ok(self
            .fields_for_occurrences(&[(item_id, date)])?
            .into_iter()
            .next()
            .unwrap_or_default())
    }

    /// The series-level plugin data of an item only: what every occurrence
    /// starts from, without any per-day override (undated rows). The UI uses
    /// it beside [`Store::fields_for`] to tell which values a day overrides.
    /// For a one-off these are only the inherited base values (D23). Same
    /// ordering as [`Store::fields_for`].
    ///
    /// # Errors
    ///
    /// As [`Store::fields_for`].
    pub fn series_fields(&self, item_id: &str) -> Result<Vec<PluginData>, StoreError> {
        self.merged_fields("item_id = ?1 AND date IS NULL", params![item_id])
    }

    /// The plugin data stored for one day of an item only: the per-day
    /// overrides of that date, without the series-level values (the counterpart
    /// of [`Store::series_fields`]). Same ordering as [`Store::fields_for`].
    ///
    /// # Errors
    ///
    /// As [`Store::fields_for`].
    pub fn day_fields(&self, item_id: &str, date: Date) -> Result<Vec<PluginData>, StoreError> {
        self.merged_fields(
            "item_id = ?1 AND date = ?2",
            params![item_id, SqlDate(date)],
        )
    }

    /// The `item_fields` rows matching the SQL condition `filter` (with its
    /// `params`), decoded and merged per plugin.
    fn merged_fields(
        &self,
        filter: &str,
        params: impl rusqlite::Params,
    ) -> Result<Vec<PluginData>, StoreError> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {} FROM item_fields WHERE {filter}",
            FieldRow::COLUMNS
        ))?;
        let rows = query_field_rows(&mut stmt, params)?;
        Ok(merge(rows.iter().map(|(_, row)| row)))
    }

    /// [`Store::fields_for`] for many occurrences at once, in one query
    /// however many there are (the host builds the items of a whole window
    /// with it). The result has one entry per request, in the same order,
    /// including for repeated requests.
    ///
    /// # Errors
    ///
    /// As [`Store::fields_for`].
    pub fn fields_for_occurrences(
        &self,
        occurrences: &[(&str, Date)],
    ) -> Result<Vec<Vec<PluginData>>, StoreError> {
        fields_for_occurrences_in(&self.conn, occurrences)
    }
}

/// The body of [`Store::fields_for_occurrences`], on any connection.
pub(crate) fn fields_for_occurrences_in(
    conn: &Connection,
    occurrences: &[(&str, Date)],
) -> Result<Vec<Vec<PluginData>>, StoreError> {
    let (Some(first), Some(last)) = (
        occurrences.iter().map(|o| o.1).min(),
        occurrences.iter().map(|o| o.1).max(),
    ) else {
        return Ok(Vec::new());
    };
    let wanted: HashSet<(&str, Date)> = occurrences.iter().map(|(id, date)| (*id, *date)).collect();
    let ids: HashSet<&str> = occurrences.iter().map(|o| o.0).collect();

    let mut by_item: HashMap<String, Vec<FieldRow>> = HashMap::new();
    for (item_id, row) in field_rows_between(conn, &ids, first, last)? {
        // The window query returns every day between the first and last
        // request, including days nobody asked for.
        let asked = row
            .date
            .is_none_or(|d| wanted.contains(&(item_id.as_str(), d)));
        if asked {
            by_item.entry(item_id).or_default().push(row);
        }
    }

    Ok(occurrences
        .iter()
        .map(|(id, date)| {
            // Rows are ordered series-level first, so day values win.
            let rows = by_item.get(*id).map(Vec::as_slice).unwrap_or_default();
            merge(rows.iter().filter(|r| r.date.is_none_or(|d| d == *date)))
        })
        .collect())
}
