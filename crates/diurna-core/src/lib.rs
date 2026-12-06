//! Domain types for Diurna's calendar: dates, time spans and
//! recurrence. Pure logic only (no I/O, no clock, no database), so the same
//! code can back the app, the store and, later, plugins.
//!
//! The shapes mirror the WIT `types` interface in
//! `docs/plugin-architecture.md`: a date is a `"YYYY-MM-DD"` string, a time
//! is an `s32` count of minutes from local midnight of the item's date, and
//! a span is a `{ start, end }` record.
//!
//! # How the pieces fit
//!
//! - [`Date`] is a validated proleptic Gregorian calendar day (years
//!   0000-9999) with day arithmetic, weekday and ISO week. There is no time
//!   zone: dates and times are local wall-clock values.
//! - [`Span`] is a half-open range of [`Minutes`] relative to an item's date.
//!   It may start before midnight (negative) or end after it (more than
//!   [`MINUTES_PER_DAY`]), which is how a sleep from 23:30 to 07:00 is
//!   stored, and [`Span::split_days`] cuts such a span into per-day pieces.
//! - [`Recurrence`] expands a [`Rule`] into dated [`Occurrence`]s, with
//!   per-day [`Exception`]s collected in an [`ExceptionSet`]. There are two
//!   range queries: [`Recurrence::expand`] is exact (start dates inside the
//!   range) and [`Recurrence::expand_overlapping`] also looks one day back so
//!   that an occurrence crossing midnight can draw its tail in the view.
//! - [`fmt_time`], [`fmt_range`] and [`fmt_dur`] render minutes the way the
//!   prototype does.
//! - [`quick`] parses the quick-add line (`gym tue 6pm 1h`) into structured
//!   readings, given the current day and time by the caller.
//! - [`slash`] is the table of slash commands (`/sleep`, `/block`, `/todo`)
//!   and the resolver that reads the first token of the quick-add line.
//! - [`builtin`] holds the ids of the built-in plugins and item types
//!   (`core`, `core/event`, `core/block`, the sleep night type), defined once.
//! - [`placement`] holds the pure rules for filing a night under the date it
//!   starts on and for moving an item into or out of the night frame when its
//!   type changes.
//! - [`tasks`] is the todo model and the fill that places todos into blocks.
//! - [`CoreError`] is the single error type for parsing and validation.
//!
//! # Example
//!
//! ```
//! use diurna_core::{Date, Span};
//!
//! let night = Date::parse("2025-03-09")?;
//! // Sleep from 23:30 to 07:00 the next morning.
//! let sleep = Span::new(1410, 1860);
//! assert!(sleep.crosses_midnight());
//! assert_eq!(sleep.duration(), 450);
//!
//! // Another item on the following day sees the tail of the sleep.
//! let next_day = night.add_days(1)?;
//! let morning_run = Span::new(360, 420);
//! assert_eq!(next_day.to_string(), "2025-03-10");
//! assert_eq!(sleep.overlap(&morning_run.shifted(1440)), 60);
//! # Ok::<(), diurna_core::CoreError>(())
//! ```

#![warn(missing_docs)]

pub mod builtin;
mod date;
mod error;
mod fmt;
pub mod placement;
pub mod quick;
mod recur;
pub mod slash;
mod span;
pub mod tasks;

pub use date::{Date, IsoWeek, Weekday};
pub use error::CoreError;
pub use fmt::{fmt_dur, fmt_range, fmt_time};
pub use recur::{
    Exception, ExceptionKind, ExceptionSet, Occurrence, Recurrence, Rule, SEARCH_SPAN_DAYS,
};
pub use span::{
    Minutes, Span, MAX_DUR_MIN, MAX_END_MIN, MAX_SPLIT_DAYS, MAX_START_MIN, MINUTES_PER_DAY,
};
