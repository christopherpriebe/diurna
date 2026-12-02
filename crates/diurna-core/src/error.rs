//! The error type shared by the core crate's parsing and validation.

use thiserror::Error;

/// Errors produced by the core domain types.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CoreError {
    /// A date string was not in `YYYY-MM-DD` form.
    #[error("invalid date format {0:?}, expected YYYY-MM-DD")]
    DateFormat(String),
    /// A date had well-formed fields that do not exist on the calendar.
    #[error("invalid date {year:04}-{month:02}-{day:02}")]
    DateOutOfRange {
        /// Year component.
        year: i32,
        /// Month component.
        month: u8,
        /// Day component.
        day: u8,
    },
    /// A day count since 1970-01-01 falls outside years 0000-9999.
    #[error("day count {0} since 1970-01-01 is outside the supported date range")]
    EpochDaysOutOfRange(i64),
    /// A recurrence rule string was not recognised.
    #[error("unknown recurrence rule {0:?}")]
    UnknownRecurrence(String),
    /// An exception kind string was not recognised.
    #[error("unknown exception kind {0:?}")]
    UnknownExceptionKind(String),
    /// An exception row's kind and detached id do not agree: a skip must
    /// have no id and a detach must have one.
    #[error("exception kind {kind:?} does not match detached id {detached_id:?}")]
    MismatchedException {
        /// The `kind` column value.
        kind: String,
        /// The `detached_id` column value.
        detached_id: Option<String>,
    },
}
