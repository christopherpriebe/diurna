//! Typed encodings for the columns the store keeps as text.
//!
//! Dates and phases used to be formatted with `to_string()` at every bind and
//! parsed again at every read, each place with its own idea of what a bad
//! value is. Now each has one type that knows both directions:
//!
//! - [`SqlDate`] is a [`Date`] as `YYYY-MM-DD`. Binding is infallible; reading
//!   a value that is not a real day (`2026-13-45` passes the schema's shape
//!   check) fails the row read.
//! - [`SqlPhase`] is the phase column, `plan` or `actual`. A [`Phase::Both`]
//!   is not a phase a value can be stored in, so it is refused when the
//!   column value is made, which every writer has to do first.
//! - [`in_list`] and [`in_list_sql`] bind a list of any length for `IN (...)`.
//! - [`collect_rows`] and [`find_row`] run a query whose row decoder fails
//!   with a [`StoreError`] rather than a rusqlite error.
//!
//! The wrappers are private to the store because the orphan rule keeps
//! `ToSql`/`FromSql` off `diurna_core::Date`, and `diurna-core` stays free of
//! database types. A failed read surfaces inside rusqlite as a conversion
//! error; [`InRow::in_row`] turns it into [`StoreError::MalformedRow`] (dates)
//! or [`StoreError::MalformedValue`] (phases), naming the row, so corruption
//! is reported instead of skipped.

use diurna_core::{CoreError, Date};
use diurna_sdk::Phase;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{OptionalExtension, Row};

use crate::StoreError;

/// A day as stored: `YYYY-MM-DD` text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SqlDate(pub(crate) Date);

impl From<Date> for SqlDate {
    fn from(date: Date) -> Self {
        Self(date)
    }
}

impl ToSql for SqlDate {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(self.0.to_string()))
    }
}

/// Why a column could not be read; carried inside rusqlite's conversion
/// error and recovered by [`InRow::in_row`].
#[derive(Debug, thiserror::Error)]
enum BadColumn {
    #[error("{0}")]
    Date(CoreError),
    #[error("unknown phase {0:?}")]
    Phase(String),
}

impl FromSql for SqlDate {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        Date::parse(text)
            .map(Self)
            .map_err(|e| FromSqlError::Other(Box::new(BadColumn::Date(e))))
    }
}

/// The `phase` column of `item_fields`: `plan` or `actual`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SqlPhase(Phase);

impl SqlPhase {
    /// The plan phase.
    pub(crate) const PLAN: Self = Self(Phase::Plan);

    /// The column value for `phase`.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidPluginData`] for [`Phase::Both`]: a value is
    /// stored in the plan or the actual phase, not both.
    pub(crate) fn new(phase: Phase) -> Result<Self, StoreError> {
        match phase {
            Phase::Plan | Phase::Actual => Ok(Self(phase)),
            Phase::Both => Err(StoreError::InvalidPluginData(
                "a value is stored in the plan or the actual phase, not both".into(),
            )),
        }
    }

    /// The stored text.
    pub(crate) fn as_str(self) -> &'static str {
        match self.0 {
            Phase::Actual => "actual",
            // `new` admits only plan and actual.
            Phase::Plan | Phase::Both => "plan",
        }
    }

    /// The phase, which is [`Phase::Plan`] or [`Phase::Actual`].
    pub(crate) fn phase(self) -> Phase {
        self.0
    }

    /// Whether this is the plan phase.
    pub(crate) fn is_plan(self) -> bool {
        self.0 == Phase::Plan
    }
}

impl ToSql for SqlPhase {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(self.as_str()))
    }
}

impl FromSql for SqlPhase {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "plan" => Ok(Self(Phase::Plan)),
            "actual" => Ok(Self(Phase::Actual)),
            other => Err(FromSqlError::Other(Box::new(BadColumn::Phase(
                other.to_string(),
            )))),
        }
    }
}

/// Turns a failed column read into the error that names the row.
pub(crate) trait InRow<T> {
    /// Maps a conversion failure of [`SqlDate`] to
    /// [`StoreError::MalformedRow`] and one of [`SqlPhase`] to
    /// [`StoreError::MalformedValue`], for the row of `table` called `key`;
    /// any other failure is [`StoreError::Sqlite`].
    fn in_row(self, table: &'static str, key: &str) -> Result<T, StoreError>;
}

impl<T> InRow<T> for rusqlite::Result<T> {
    fn in_row(self, table: &'static str, key: &str) -> Result<T, StoreError> {
        self.map_err(|e| match e {
            rusqlite::Error::FromSqlConversionFailure(idx, ty, source) => {
                match source.downcast::<BadColumn>() {
                    Ok(bad) => match *bad {
                        BadColumn::Date(source) => StoreError::MalformedRow {
                            table,
                            key: key.to_string(),
                            source,
                        },
                        BadColumn::Phase(_) => StoreError::MalformedValue {
                            table,
                            key: key.to_string(),
                            detail: bad.to_string(),
                        },
                    },
                    Err(other) => StoreError::Sqlite(rusqlite::Error::FromSqlConversionFailure(
                        idx, ty, other,
                    )),
                }
            }
            other => StoreError::Sqlite(other),
        })
    }
}

/// Reads the day in column `idx` of `row`, a `table` row called `key`.
///
/// # Errors
///
/// [`StoreError::MalformedRow`] if it is not a real day.
pub(crate) fn date_col(
    row: &Row<'_>,
    idx: usize,
    table: &'static str,
    key: &str,
) -> Result<Date, StoreError> {
    Ok(row.get::<_, SqlDate>(idx).in_row(table, key)?.0)
}

/// Like [`date_col`] for a nullable column.
pub(crate) fn opt_date_col(
    row: &Row<'_>,
    idx: usize,
    table: &'static str,
    key: &str,
) -> Result<Option<Date>, StoreError> {
    Ok(row
        .get::<_, Option<SqlDate>>(idx)
        .in_row(table, key)?
        .map(|d| d.0))
}

/// Runs `stmt` and decodes each row with `decode`, in row order.
///
/// A rusqlite row closure can only fail with a rusqlite error, which the
/// store's own decoding errors (a malformed date, an unknown kind) are not;
/// so `decode`'s result rides through as the closure's value and is unwrapped
/// here, after the cursor is done with the rows.
///
/// # Errors
///
/// The first error `decode` returns, or [`StoreError::Sqlite`].
pub(crate) fn collect_rows<T>(
    stmt: &mut rusqlite::Statement<'_>,
    params: impl rusqlite::Params,
    mut decode: impl FnMut(&Row<'_>) -> Result<T, StoreError>,
) -> Result<Vec<T>, StoreError> {
    stmt.query_map(params, |row| Ok(decode(row)))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .collect()
}

/// Runs the single-row query `sql` and decodes its first row with `decode`;
/// `None` if it returns no row. The counterpart of [`collect_rows`].
///
/// # Errors
///
/// The error `decode` returns, or [`StoreError::Sqlite`].
pub(crate) fn find_row<T>(
    conn: &rusqlite::Connection,
    sql: &str,
    params: impl rusqlite::Params,
    decode: impl FnOnce(&Row<'_>) -> Result<T, StoreError>,
) -> Result<Option<T>, StoreError> {
    conn.query_row(sql, params, |row| Ok(decode(row)))
        .optional()?
        .transpose()
}

/// The SQL condition `IN (SELECT value FROM json_each(?n))`, to be written
/// after a column and bound with [`in_list`] as parameter `n`.
pub(crate) fn in_list_sql(n: usize) -> String {
    format!("IN (SELECT value FROM json_each(?{n}))")
}

/// A list to bind for [`in_list_sql`]: one JSON array parameter instead of
/// one placeholder per element, so the statement is the same size for any
/// length and stays under SQLite's limit on bound variables. This is the one
/// way the store binds a list of unknown length.
pub(crate) fn in_list<S: AsRef<str>>(values: impl IntoIterator<Item = S>) -> String {
    serde_json::Value::Array(
        values
            .into_iter()
            .map(|v| serde_json::Value::String(v.as_ref().to_owned()))
            .collect(),
    )
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn select<T: FromSql>(sql: &str) -> rusqlite::Result<T> {
        Connection::open_in_memory()?.query_row(sql, [], |r| r.get(0))
    }

    #[test]
    fn phase_column_rejects_both() {
        assert!(matches!(
            SqlPhase::new(Phase::Both),
            Err(StoreError::InvalidPluginData(_))
        ));
        assert_eq!(
            SqlPhase::new(Phase::Plan).map(SqlPhase::as_str).ok(),
            Some("plan")
        );
        assert_eq!(
            SqlPhase::new(Phase::Actual).map(SqlPhase::as_str).ok(),
            Some("actual")
        );
    }

    #[test]
    fn phase_column_reads_only_plan_and_actual() {
        assert_eq!(
            select::<SqlPhase>("SELECT 'actual'").ok(),
            SqlPhase::new(Phase::Actual).ok()
        );
        let bad = select::<SqlPhase>("SELECT 'both'").in_row("item_fields", "k");
        assert!(
            matches!(bad, Err(StoreError::MalformedValue { .. })),
            "{bad:?}"
        );
    }

    #[test]
    fn date_column_round_trips_and_names_a_bad_row() {
        let day = Date::parse("2026-10-30").unwrap();
        assert_eq!(select::<SqlDate>("SELECT '2026-10-30'").unwrap().0, day);
        let bad = select::<SqlDate>("SELECT '2026-13-45'").in_row("items", "abc");
        match bad {
            Err(StoreError::MalformedRow { table, key, .. }) => {
                assert_eq!((table, key.as_str()), ("items", "abc"));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn in_list_unpacks_in_sql() {
        let conn = Connection::open_in_memory().unwrap();
        let ids = in_list(["a", "c"]);
        let n: i64 = conn
            .query_row(
                &format!(
                    "SELECT count(*) FROM (SELECT 'a' AS v UNION SELECT 'b' UNION SELECT 'c')
                     WHERE v {}",
                    in_list_sql(1)
                ),
                [ids],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 2);
    }
}
