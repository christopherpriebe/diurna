//! Where an item goes when it is filed into or out of a night (D52, D65).
//!
//! A night belongs to the date it starts on and its spans may pass 1440: the
//! night of the 12th that begins at 23:00 is `1380..1860`. Someone who types
//! "sleep 2am" on the 13th means the night that began the evening of the 12th,
//! so a new night whose start is in the early morning (before
//! [`NIGHT_CUTOFF`], as the sleep plugin reads a bedtime, D26) is filed under
//! the previous date with its start moved past midnight. Filing twice changes
//! nothing: a start at or after noon, or already past 1440, is left alone.
//!
//! Two pure rules live here, so the app and a CLI decide the same way:
//!
//! - [`file_night`] files a new night's start.
//! - [`Retype::placement`] decides whether an item whose type changes is
//!   filed into or out of the night frame.
//!
//! Whether a type is a night is the item type's declared layer (background),
//! known only to the plugin registry. The caller looks that up and passes the
//! answer in as a plain `bool`; no type id is named here.
//!
//! # Example
//!
//! ```
//! use diurna_core::placement::file_night;
//! use diurna_core::Date;
//!
//! // "sleep 2am" typed on the 13th is the night that began on the 12th.
//! let (date, start) = file_night(Date::parse("2026-10-13")?, 120)?;
//! assert_eq!((date.to_string(), start), ("2026-10-12".to_owned(), 1560));
//! # Ok::<(), diurna_core::CoreError>(())
//! ```

use crate::{CoreError, Date, Minutes, MINUTES_PER_DAY};

/// A night starting before this many minutes after midnight (12:00) is
/// filed under the previous date, with the start plus a day; on its own
/// date, a start before it is no night's start but a nap or a stray early
/// block.
pub const NIGHT_CUTOFF: Minutes = 12 * 60;

/// Where a night that starts at `start` on `date` is filed: the previous date
/// with `start` plus a day when `start` is in the early morning
/// (`0..`[`NIGHT_CUTOFF`]), else unchanged.
///
/// # Errors
///
/// [`CoreError::EpochDaysOutOfRange`] if the previous date is out of the
/// calendar's range.
pub fn file_night(date: Date, start: Minutes) -> Result<(Date, Minutes), CoreError> {
    if (0..NIGHT_CUTOFF).contains(&start) {
        Ok((date.add_days(-1)?, start + MINUTES_PER_DAY))
    } else {
        Ok((date, start))
    }
}

/// What [`Retype::placement`] needs to know about an item whose type changes.
///
/// The caller reads these from the store and the plugin registry; the rule
/// itself touches neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retype {
    /// Whether the change reaches a single item: a one-off, or the copy a
    /// `this` scope detaches from a series. Only then is an item placed
    /// (D62: a night series may sit in the morning frame, and an
    /// evening-frame event series stays drawable).
    pub single: bool,
    /// The date of the occurrence being changed: the item's own date for a
    /// one-off, the chosen day for a series.
    pub occurrence: Date,
    /// The occurrence's planned start, in minutes from midnight of
    /// `occurrence`.
    pub start_min: Minutes,
    /// Whether the item's current type is a night (background layer).
    pub was_night: bool,
    /// Whether the new type is a night (background layer).
    pub is_night: bool,
    /// The date a running timer on the item measures, if one is running.
    pub timer_date: Option<Date>,
    /// Whether the occurrence has an actual.
    pub has_actual: bool,
}

impl Retype {
    /// Where the converted item moves to, as a new date and start in minutes
    /// from that date's midnight, or `None` if it stays.
    ///
    /// Converting *to* a night from a start before noon files the item under
    /// the previous date, a day later in minutes ([`file_night`]). Converting
    /// *from* a night whose start is 1440 or later unfiles it to the next
    /// date, a day earlier in minutes. Nothing moves when the item is not
    /// [`single`](Self::single), when both types or neither are nights, or
    /// when the occurrence has an actual that day or a running timer on it (a
    /// running timer counts as logged, D52).
    ///
    /// # Errors
    ///
    /// [`CoreError::EpochDaysOutOfRange`] if the neighbouring date is out of
    /// the calendar's range.
    pub fn placement(&self) -> Result<Option<(Date, Minutes)>, CoreError> {
        let timing = self.timer_date == Some(self.occurrence);
        if !self.single || self.was_night == self.is_night || timing || self.has_actual {
            return Ok(None);
        }
        if self.is_night {
            let (filed, start) = file_night(self.occurrence, self.start_min)?;
            return Ok((filed != self.occurrence).then_some((filed, start)));
        }
        if self.start_min >= MINUTES_PER_DAY {
            let next = self.occurrence.add_days(1)?;
            return Ok(Some((next, self.start_min - MINUTES_PER_DAY)));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).expect("test date")
    }

    #[test]
    fn an_early_morning_start_is_filed_under_the_previous_date_past_midnight() {
        assert_eq!(
            file_night(d("2026-10-13"), 120).ok(),
            Some((d("2026-10-12"), 1560))
        );
        assert_eq!(
            file_night(d("2026-10-01"), 0).ok(),
            Some((d("2026-09-30"), 1440))
        );
    }

    #[test]
    fn other_starts_and_filing_twice_change_nothing() {
        for start in [720, 1380, 1560] {
            assert_eq!(
                file_night(d("2026-10-13"), start).ok(),
                Some((d("2026-10-13"), start))
            );
        }
        let (date, start) = file_night(d("2026-10-13"), 120).expect("filed");
        assert_eq!(file_night(date, start).ok(), Some((date, start)));
    }

    /// An event at `start` on 2026-10-13, about to become a night.
    fn to_night(start: Minutes) -> Retype {
        Retype {
            single: true,
            occurrence: d("2026-10-13"),
            start_min: start,
            was_night: false,
            is_night: true,
            timer_date: None,
            has_actual: false,
        }
    }

    /// A night at `start` on 2026-10-13, about to become an event.
    fn from_night(start: Minutes) -> Retype {
        Retype {
            was_night: true,
            is_night: false,
            ..to_night(start)
        }
    }

    #[test]
    fn a_morning_item_becoming_a_night_is_filed_under_the_previous_date() {
        assert_eq!(
            to_night(120).placement().ok(),
            Some(Some((d("2026-10-12"), 1560)))
        );
        // An evening start already belongs to its own date.
        assert_eq!(to_night(1380).placement().ok(), Some(None));
    }

    #[test]
    fn a_night_past_midnight_becoming_something_else_moves_to_the_next_date() {
        assert_eq!(
            from_night(1560).placement().ok(),
            Some(Some((d("2026-10-14"), 120)))
        );
        assert_eq!(from_night(1380).placement().ok(), Some(None));
    }

    #[test]
    fn nothing_moves_unless_exactly_one_side_is_a_night() {
        let both = Retype {
            was_night: true,
            ..to_night(120)
        };
        let neither = Retype {
            is_night: false,
            ..to_night(120)
        };
        assert_eq!(both.placement().ok(), Some(None));
        assert_eq!(neither.placement().ok(), Some(None));
    }

    #[test]
    fn a_logged_occurrence_or_a_series_scope_is_never_placed() {
        let actual = Retype {
            has_actual: true,
            ..to_night(120)
        };
        let timer_today = Retype {
            timer_date: Some(d("2026-10-13")),
            ..to_night(120)
        };
        let series = Retype {
            single: false,
            ..to_night(120)
        };
        for case in [actual, timer_today, series] {
            assert_eq!(case.placement().ok(), Some(None));
        }
        // A timer on another day does not count.
        let timer_elsewhere = Retype {
            timer_date: Some(d("2026-10-12")),
            ..to_night(120)
        };
        assert!(timer_elsewhere.placement().ok().flatten().is_some());
    }
}
