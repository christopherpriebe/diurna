//! [`FieldDef::check`]: does a value fit a field's declared kind? The host
//! uses it on plugin output (proposal fields) and, in the app, when a value
//! is written to an item. [`FieldError`] says why a value does not fit.
//!
//! The limits every value must stay within live in the sibling `limits`
//! module.

use std::collections::HashSet;

use thiserror::Error;

use super::{
    CellKind, ColumnDef, DurationSpec, FieldDef, FieldKind, NumberSpec, RowsSpec,
    MAX_FIELD_STRING_BYTES, MAX_ROWS, MAX_SEGMENTS, MAX_SEGMENT_MINUTES, MAX_VALUE_BYTES,
};
use crate::types::{CellValue, FieldValue, Row, Segment};

/// Largest value of a minutes-from-midnight `time`: 24:00.
const MAX_TIME: i32 = 24 * 60;

/// How far a number may be off its step grid before it is rejected.
const STEP_TOLERANCE: f64 = 1e-9;

/// Why a value does not fit a field. Returned by [`FieldDef::check`].
#[derive(Debug, Clone, PartialEq, Error)]
pub enum FieldError {
    /// The value is of another kind than the field declares.
    #[error("expected a {expected} value, found {found}")]
    WrongKind {
        /// The kind the field declares (`"number"`, `"text"`, ...).
        expected: &'static str,
        /// The kind of the value.
        found: &'static str,
    },
    /// A number is NaN or infinite.
    #[error("number is not finite")]
    NotFinite,
    /// A number or duration is below the field's minimum.
    #[error("{value} is below the minimum {min}")]
    BelowMin {
        /// The declared minimum.
        min: f64,
        /// The offending value.
        value: f64,
    },
    /// A number or duration is above the field's maximum.
    #[error("{value} is above the maximum {max}")]
    AboveMax {
        /// The declared maximum.
        max: f64,
        /// The offending value.
        value: f64,
    },
    /// A number is not on the field's step grid.
    #[error("{value} is not a multiple of {step} from the start of the range")]
    OffStep {
        /// The declared step.
        step: f64,
        /// The offending value.
        value: f64,
    },
    /// A choice value is not one of the field's options.
    #[error("{0:?} is not one of the options")]
    NotAnOption(String),
    /// A choices value names the same option twice.
    #[error("{0:?} is chosen twice")]
    DuplicateChoice(String),
    /// A time is outside `0..=1440` minutes.
    #[error("{0} is not a time of day (0 to 1440 minutes)")]
    TimeOutOfRange(i32),
    /// A reference is empty.
    #[error("the reference is empty")]
    EmptyRef,
    /// A string is longer than [`MAX_FIELD_STRING_BYTES`].
    #[error("string is longer than {max} bytes")]
    TooLong {
        /// The limit.
        max: usize,
    },
    /// A segments value has more than [`MAX_SEGMENTS`] pieces.
    #[error("more than {max} segments")]
    TooManySegments {
        /// The limit.
        max: usize,
    },
    /// A segment is longer than [`MAX_SEGMENT_MINUTES`].
    #[error("a segment is longer than {max} minutes")]
    SegmentTooLong {
        /// The limit, in minutes.
        max: u32,
    },
    /// A rows value has more rows than the field or [`MAX_ROWS`] allows.
    #[error("more than {max} rows")]
    TooManyRows {
        /// The limit.
        max: usize,
    },
    /// A row has two cells with the same key.
    #[error("row {row} has column {column:?} twice")]
    DuplicateCell {
        /// Zero-based row index.
        row: usize,
        /// The column key.
        column: String,
    },
    /// A row has no cell for a required column.
    #[error("row {row} is missing the required column {column:?}")]
    MissingCell {
        /// Zero-based row index.
        row: usize,
        /// The column key.
        column: String,
    },
    /// A cell does not fit its column.
    #[error("row {row}, column {column:?}: {error}")]
    BadCell {
        /// Zero-based row index.
        row: usize,
        /// The column key.
        column: String,
        /// What is wrong with the value.
        error: Box<FieldError>,
    },
    /// Two rows have the same value in a `unique` column.
    #[error("row {row} repeats a value of the unique column {column:?}")]
    NotUnique {
        /// Zero-based index of the second row.
        row: usize,
        /// The column key.
        column: String,
    },
    /// The encoded value is larger than [`MAX_VALUE_BYTES`].
    #[error("the value is larger than {max} bytes")]
    ValueTooLarge {
        /// The limit.
        max: usize,
    },
}

/// The kind's name as shown in [`FieldError::WrongKind`].
fn kind_name(kind: &FieldKind) -> &'static str {
    match kind {
        FieldKind::Number(_) => "number",
        FieldKind::Text(_) => "text",
        FieldKind::Duration(_) => "duration",
        FieldKind::Choice(_) => "choice",
        FieldKind::Choices(_) => "choices",
        FieldKind::Flag => "flag",
        FieldKind::Day => "day",
        FieldKind::Time => "time",
        FieldKind::Segments => "segments",
        FieldKind::Ref(_) => "ref",
        FieldKind::Rows(_) => "rows",
    }
}

/// The column kind's name; same words as [`kind_name`].
fn cell_kind_name(kind: &CellKind) -> &'static str {
    match kind {
        CellKind::Number(_) => "number",
        CellKind::Text(_) => "text",
        CellKind::Duration(_) => "duration",
        CellKind::Choice(_) => "choice",
        CellKind::Choices(_) => "choices",
        CellKind::Flag => "flag",
        CellKind::Day => "day",
        CellKind::Time => "time",
        CellKind::Segments => "segments",
        CellKind::Ref(_) => "ref",
    }
}

/// The name of the kind a value has; same words as [`kind_name`].
fn value_name(value: &FieldValue) -> &'static str {
    match value {
        FieldValue::Number(_) => "number",
        FieldValue::Text(_) => "text",
        FieldValue::Duration(_) => "duration",
        FieldValue::Choice(_) => "choice",
        FieldValue::Choices(_) => "choices",
        FieldValue::Flag(_) => "flag",
        FieldValue::Day(_) => "day",
        FieldValue::Time(_) => "time",
        FieldValue::Segments(_) => "segments",
        FieldValue::Ref(_) => "ref",
        FieldValue::Rows(_) => "rows",
    }
}

/// The name of the kind a cell value has; same words as [`kind_name`].
fn cell_value_name(value: &CellValue) -> &'static str {
    match value {
        CellValue::Number(_) => "number",
        CellValue::Text(_) => "text",
        CellValue::Duration(_) => "duration",
        CellValue::Choice(_) => "choice",
        CellValue::Choices(_) => "choices",
        CellValue::Flag(_) => "flag",
        CellValue::Day(_) => "day",
        CellValue::Time(_) => "time",
        CellValue::Segments(_) => "segments",
        CellValue::Ref(_) => "ref",
    }
}

/// Fails with [`FieldError::TooLong`] if `s` has more than
/// [`MAX_FIELD_STRING_BYTES`] bytes.
fn check_string_len(s: &str) -> Result<(), FieldError> {
    if s.len() > MAX_FIELD_STRING_BYTES {
        Err(FieldError::TooLong {
            max: MAX_FIELD_STRING_BYTES,
        })
    } else {
        Ok(())
    }
}

impl FieldDef {
    /// Checks that `value` fits this field's kind. It does not look at the
    /// field's phase or key; that is up to the caller.
    ///
    /// - Number: finite, within `min`/`max` if the field declares them, and on
    ///   the `step` grid (`min`, or 0, plus a whole number of steps, within
    ///   1e-9).
    /// - Text: at most [`MAX_FIELD_STRING_BYTES`] bytes.
    /// - Duration: within `min`/`max` seconds if declared.
    /// - Choice: one of the declared options.
    /// - Choices: distinct, each one of the declared options. The host
    ///   normalises them to the declared order on write.
    /// - Flag: always fine.
    /// - Day: always fine (a [`Date`](crate::Date) is valid by construction).
    /// - Time: `0..=1440` minutes.
    /// - Segments: at most [`MAX_SEGMENTS`], each with a label of at most
    ///   [`MAX_FIELD_STRING_BYTES`] bytes and at most
    ///   [`MAX_SEGMENT_MINUTES`] minutes. Blank labels and zero minutes are
    ///   accepted: they are what a user can type into a form.
    /// - Ref: not empty (whether the entry exists is for the host to check).
    /// - Rows: at most `max_rows` (and [`MAX_ROWS`]) rows; no cell key
    ///   twice in a row; every required column present; each cell
    ///   fits its column's kind; the `unique` columns differ between rows; and
    ///   the encoded value is at most [`MAX_VALUE_BYTES`]. A cell for a column
    ///   the field no longer declares is kept, not rejected (columns can
    ///   change between plugin versions), but it must still be sane: a finite
    ///   number, strings of at most [`MAX_FIELD_STRING_BYTES`] bytes, a time of
    ///   day, and segments within the segment limits. No key may appear twice
    ///   in a row, declared or not.
    ///
    /// # Errors
    ///
    /// The [`FieldError`] for the first problem found.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    /// use diurna_sdk::FieldError;
    ///
    /// let effort = FieldDef::new("effort", Kind::number().range(1.0, 10.0), Phase::Actual);
    /// assert!(effort.check(&FieldValue::Number(7.0)).is_ok());
    /// assert!(matches!(
    ///     effort.check(&FieldValue::Number(11.0)),
    ///     Err(FieldError::AboveMax { .. })
    /// ));
    /// ```
    pub fn check(&self, value: &FieldValue) -> Result<(), FieldError> {
        match (&self.kind, value) {
            (FieldKind::Number(spec), FieldValue::Number(n)) => check_number(spec, *n),
            (FieldKind::Text(_), FieldValue::Text(s)) => check_string_len(s),
            (FieldKind::Duration(spec), FieldValue::Duration(d)) => check_duration(spec, *d),
            (FieldKind::Flag, FieldValue::Flag(_)) | (FieldKind::Day, FieldValue::Day(_)) => Ok(()),
            (FieldKind::Choice(options), FieldValue::Choice(choice)) => {
                check_option(options, choice)
            }
            (FieldKind::Choices(options), FieldValue::Choices(choices)) => {
                check_choices(options, choices)
            }
            (FieldKind::Time, FieldValue::Time(t)) => check_time(*t),
            (FieldKind::Segments, FieldValue::Segments(segments)) => check_segments(segments),
            (FieldKind::Ref(_), FieldValue::Ref(key)) => check_ref(key),
            (FieldKind::Rows(spec), FieldValue::Rows(rows)) => check_rows(spec, rows, value),
            (kind, value) => Err(FieldError::WrongKind {
                expected: kind_name(kind),
                found: value_name(value),
            }),
        }
    }
}

impl FieldKind {
    /// Whether `value` is of the variant this kind stores (a number for
    /// `Number`, rows for `Rows`, ...), ignoring bounds, options and every
    /// other rule of [`FieldDef::check`]. The host uses it to find stored
    /// values written under an older declaration (see
    /// [`Plugin::upgrade`](crate::Plugin::upgrade)).
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let kind = FieldKind::from(Kind::number().range(0.0, 1.0));
    /// assert!(kind.holds(&FieldValue::Number(5.0))); // out of bounds, right variant
    /// assert!(!kind.holds(&FieldValue::Text("5".into())));
    /// ```
    pub fn holds(&self, value: &FieldValue) -> bool {
        kind_name(self) == value_name(value)
    }
}

impl FieldDef {
    /// Puts `value` into the form the field declares, for the write paths
    /// that store it (the host does this after [`check`](FieldDef::check)):
    ///
    /// - a `choices` value lists its options in the declared order (the stored
    ///   JSON is compared as a whole, so two selections of the same options
    ///   must look the same);
    /// - a `rows` value gets its cells in column order
    ///   ([`RowsSpec::normalise`]), and the `choices` cells of declared
    ///   columns the same order as above.
    ///
    /// Values of other kinds, and values that do not fit the kind at all, are
    /// left as they are.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let def = FieldDef::setting("days", Kind::choices(["mon", "tue", "wed"]));
    /// let mut value = FieldValue::Choices(vec!["wed".into(), "mon".into()]);
    /// def.normalise(&mut value);
    /// assert_eq!(value, FieldValue::Choices(vec!["mon".into(), "wed".into()]));
    /// ```
    pub fn normalise(&self, value: &mut FieldValue) {
        match (&self.kind, value) {
            (FieldKind::Choices(options), FieldValue::Choices(chosen)) => {
                sort_to_options(options, chosen);
            }
            (FieldKind::Rows(spec), FieldValue::Rows(rows)) => {
                spec.normalise(rows);
                for row in rows {
                    for cell in &mut row.cells {
                        let column = spec.columns.iter().find(|c| c.key == cell.key);
                        if let (
                            Some(ColumnDef {
                                kind: CellKind::Choices(options),
                                ..
                            }),
                            CellValue::Choices(chosen),
                        ) = (column, &mut cell.value)
                        {
                            sort_to_options(options, chosen);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Orders `chosen` like `options`; values that are not options (a value that
/// fails the check anyway) go last, in the order they had.
fn sort_to_options(options: &[String], chosen: &mut [String]) {
    chosen.sort_by_key(|c| options.iter().position(|o| o == c).unwrap_or(usize::MAX));
}

impl ColumnDef {
    /// Checks that `value` fits this column's kind; the rules are those of
    /// [`FieldDef::check`] for the same kind. Used for the cells of a rows
    /// field and for a column's `default`.
    ///
    /// # Errors
    ///
    /// The [`FieldError`] for the problem found.
    pub fn check(&self, value: &CellValue) -> Result<(), FieldError> {
        match (&self.kind, value) {
            (CellKind::Number(spec), CellValue::Number(n)) => check_number(spec, *n),
            (CellKind::Text(_), CellValue::Text(s)) => check_string_len(s),
            (CellKind::Duration(spec), CellValue::Duration(d)) => check_duration(spec, *d),
            (CellKind::Flag, CellValue::Flag(_)) | (CellKind::Day, CellValue::Day(_)) => Ok(()),
            (CellKind::Choice(options), CellValue::Choice(choice)) => check_option(options, choice),
            (CellKind::Choices(options), CellValue::Choices(choices)) => {
                check_choices(options, choices)
            }
            (CellKind::Time, CellValue::Time(t)) => check_time(*t),
            (CellKind::Segments, CellValue::Segments(segments)) => check_segments(segments),
            (CellKind::Ref(_), CellValue::Ref(key)) => check_ref(key),
            (kind, value) => Err(FieldError::WrongKind {
                expected: cell_kind_name(kind),
                found: cell_value_name(value),
            }),
        }
    }
}

/// The number rules of [`FieldDef::check`]: finite, within bounds, on the
/// step grid.
fn check_number(spec: &NumberSpec, n: f64) -> Result<(), FieldError> {
    if !n.is_finite() {
        return Err(FieldError::NotFinite);
    }
    match (spec.min, spec.max) {
        (Some(min), _) if n < min => return Err(FieldError::BelowMin { min, value: n }),
        (_, Some(max)) if n > max => return Err(FieldError::AboveMax { max, value: n }),
        _ => {}
    }
    match spec.step {
        Some(step) if step > 0.0 && step.is_finite() => {
            let base = spec.min.unwrap_or(0.0);
            let nearest = base + ((n - base) / step).round() * step;
            if (nearest - n).abs() > STEP_TOLERANCE {
                return Err(FieldError::OffStep { step, value: n });
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// The duration rules of [`FieldDef::check`]: within `min`/`max` seconds.
fn check_duration(spec: &DurationSpec, seconds: u32) -> Result<(), FieldError> {
    match (spec.min, spec.max) {
        (Some(min), _) if seconds < min => Err(FieldError::BelowMin {
            min: f64::from(min),
            value: f64::from(seconds),
        }),
        (_, Some(max)) if seconds > max => Err(FieldError::AboveMax {
            max: f64::from(max),
            value: f64::from(seconds),
        }),
        _ => Ok(()),
    }
}

/// Fails with [`FieldError::NotAnOption`] unless `choice` is in `options`.
fn check_option(options: &[String], choice: &str) -> Result<(), FieldError> {
    if options.iter().any(|o| o == choice) {
        Ok(())
    } else {
        Err(FieldError::NotAnOption(choice.to_owned()))
    }
}

/// Every choice is an option, and none is chosen twice.
fn check_choices(options: &[String], choices: &[String]) -> Result<(), FieldError> {
    let mut seen = HashSet::new();
    for choice in choices {
        check_option(options, choice)?;
        if !seen.insert(choice.as_str()) {
            return Err(FieldError::DuplicateChoice(choice.clone()));
        }
    }
    Ok(())
}

/// A time of day is `0..=1440` minutes from midnight.
fn check_time(minutes: i32) -> Result<(), FieldError> {
    if (0..=MAX_TIME).contains(&minutes) {
        Ok(())
    } else {
        Err(FieldError::TimeOutOfRange(minutes))
    }
}

/// A reference is a non-empty string within the string limit.
fn check_ref(key: &str) -> Result<(), FieldError> {
    if key.is_empty() {
        return Err(FieldError::EmptyRef);
    }
    check_string_len(key)
}

/// At most [`MAX_SEGMENTS`] segments, each within the minute and label limits.
fn check_segments(segments: &[Segment]) -> Result<(), FieldError> {
    if segments.len() > MAX_SEGMENTS {
        return Err(FieldError::TooManySegments { max: MAX_SEGMENTS });
    }
    segments.iter().try_for_each(|s| {
        if s.minutes > MAX_SEGMENT_MINUTES {
            return Err(FieldError::SegmentTooLong {
                max: MAX_SEGMENT_MINUTES,
            });
        }
        check_string_len(&s.label)
    })
}

/// The rows rules of [`FieldDef::check`]. `value` is the same rows value as
/// `rows`, wrapped, so the size check can encode it.
fn check_rows(spec: &RowsSpec, rows: &[Row], value: &FieldValue) -> Result<(), FieldError> {
    let max = spec
        .max_rows
        .map_or(MAX_ROWS, |m| (m as usize).min(MAX_ROWS));
    if rows.len() > max {
        return Err(FieldError::TooManyRows { max });
    }
    for (index, row) in rows.iter().enumerate() {
        check_row(spec, index, row)?;
    }
    check_unique_columns(spec, rows)?;
    // The size check comes last: it encodes the value, which is only worth
    // doing for a value that is otherwise fine. A value that cannot be
    // encoded cannot be stored either.
    match serde_json::to_vec(value) {
        Ok(bytes) if bytes.len() <= MAX_VALUE_BYTES => Ok(()),
        _ => Err(FieldError::ValueTooLarge {
            max: MAX_VALUE_BYTES,
        }),
    }
}

/// Checks one row: no repeated cell key, every declared column present when
/// required and fitting, and the undeclared cells sane.
fn check_row(spec: &RowsSpec, index: usize, row: &Row) -> Result<(), FieldError> {
    check_distinct_cells(index, row)?;
    check_declared_cells(spec, index, row)?;
    check_undeclared_cells(spec, index, row)
}

/// Wraps what is wrong with one cell with its position.
fn bad_cell(row: usize, column: &str, error: FieldError) -> FieldError {
    FieldError::BadCell {
        row,
        column: column.to_owned(),
        error: Box::new(error),
    }
}

/// No cell key appears twice in the row, declared or not.
fn check_distinct_cells(index: usize, row: &Row) -> Result<(), FieldError> {
    let mut seen = HashSet::new();
    for cell in &row.cells {
        if !seen.insert(cell.key.as_str()) {
            return Err(FieldError::DuplicateCell {
                row: index,
                column: cell.key.clone(),
            });
        }
    }
    Ok(())
}

/// Each declared column has its required cell, and a present cell fits it.
fn check_declared_cells(spec: &RowsSpec, index: usize, row: &Row) -> Result<(), FieldError> {
    for column in &spec.columns {
        match row.get(&column.key) {
            Some(value) => column
                .check(value)
                .map_err(|error| bad_cell(index, &column.key, error))?,
            None if column.required => {
                return Err(FieldError::MissingCell {
                    row: index,
                    column: column.key.clone(),
                })
            }
            None => {}
        }
    }
    Ok(())
}

/// Cells of columns the field no longer declares are kept, but they still
/// have to be sane: they are stored and sent to the app like any other.
fn check_undeclared_cells(spec: &RowsSpec, index: usize, row: &Row) -> Result<(), FieldError> {
    for cell in &row.cells {
        if !spec.columns.iter().any(|c| c.key == cell.key) {
            check_free_cell(&cell.value).map_err(|error| bad_cell(index, &cell.key, error))?;
        }
    }
    Ok(())
}

/// The checks that need no column: finite numbers, bounded strings, a time of
/// day, bounded segments. For cells whose column is not declared.
fn check_free_cell(value: &CellValue) -> Result<(), FieldError> {
    match value {
        CellValue::Number(n) if !n.is_finite() => Err(FieldError::NotFinite),
        CellValue::Text(s) | CellValue::Choice(s) => check_string_len(s),
        CellValue::Choices(choices) => choices.iter().try_for_each(|c| check_string_len(c)),
        CellValue::Time(t) => check_time(*t),
        CellValue::Segments(segments) => check_segments(segments),
        CellValue::Ref(key) => check_ref(key),
        CellValue::Number(_) | CellValue::Duration(_) | CellValue::Flag(_) | CellValue::Day(_) => {
            Ok(())
        }
    }
}

/// Checks that each `unique` column has no value twice. Rows without a cell
/// in the column do not take part.
fn check_unique_columns(spec: &RowsSpec, rows: &[Row]) -> Result<(), FieldError> {
    for key in &spec.unique {
        let mut seen: Vec<&CellValue> = Vec::new();
        for (index, row) in rows.iter().enumerate() {
            let Some(value) = row.get(key) else { continue };
            if seen.contains(&value) {
                return Err(FieldError::NotUnique {
                    row: index,
                    column: key.clone(),
                });
            }
            seen.push(value);
        }
    }
    Ok(())
}
