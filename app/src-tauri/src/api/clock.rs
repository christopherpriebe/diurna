//! The clock behind the API: "now" and the local time zone.
//!
//! The store has no clock and no time zone; this trait is where they come
//! from. [`SystemClock`] is the real one (local time zone through `chrono`);
//! [`FixedClock`] is frozen at one instant in a fixed UTC offset, for tests.

use chrono::{
    DateTime, Datelike, FixedOffset, Local, LocalResult, NaiveDate, Offset, TimeZone, Timelike, Utc,
};
use diurna_core::{Date, Minutes};

use super::error::ApiError;

const MS_PER_DAY: i64 = 86_400_000;

/// A local calendar date and time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    /// The local date.
    pub date: Date,
    /// Seconds since local midnight (wall clock, so 0..86400).
    pub second_of_day: u32,
}

impl LocalTime {
    /// The time of day as minutes since local midnight, rounded **up** when
    /// seconds have elapsed (10:20:30 is 621), as the quick-add parser wants.
    pub fn minute_of_day_rounded_up(&self) -> Minutes {
        self.second_of_day.div_ceil(60) as Minutes
    }
}

/// Source of the current time and local time zone conversions.
pub trait Clock: Send + Sync {
    /// The current instant in milliseconds since the Unix epoch.
    fn now_ms(&self) -> i64;

    /// The local date and time of day at the instant `ms`.
    ///
    /// # Errors
    ///
    /// Fails with an internal error if the instant is outside the supported
    /// calendar range.
    fn local_time(&self, ms: i64) -> Result<LocalTime, ApiError>;

    /// Epoch milliseconds of the first instant of the local `date`: midnight,
    /// or, on a day where daylight saving skips midnight, the first instant
    /// that exists. For an ambiguous midnight the earlier one is used.
    ///
    /// Timer actuals are computed as elapsed minutes since this instant, as in
    /// the prototype. On the two days a year when daylight saving changes the
    /// clock, they therefore differ from wall-clock minutes by 60 after the
    /// change (a timer started at 10:00 local after a spring-forward shows as
    /// 09:00 on the wall).
    fn midnight_ms(&self, date: Date) -> i64;

    /// Today's local date.
    ///
    /// # Errors
    ///
    /// See [`Clock::local_time`].
    fn today(&self) -> Result<Date, ApiError> {
        Ok(self.local_time(self.now_ms())?.date)
    }

    /// The current local time as minutes since midnight, rounded **up** when
    /// seconds have elapsed (10:20:30 is 621), as the quick-add parser wants.
    ///
    /// # Errors
    ///
    /// See [`Clock::local_time`].
    fn now_min(&self) -> Result<Minutes, ApiError> {
        Ok(self.today_and_now_min()?.1)
    }

    /// Today's local date and the current local time (as in
    /// [`Clock::now_min`]) from a **single** reading of the clock.
    ///
    /// Calling [`Clock::today`] and [`Clock::now_min`] separately reads the
    /// time twice, so a call that straddles midnight could pair one day with
    /// the other day's minutes. Use this when both are needed.
    ///
    /// # Errors
    ///
    /// See [`Clock::local_time`].
    fn today_and_now_min(&self) -> Result<(Date, Minutes), ApiError> {
        let local = self.local_time(self.now_ms())?;
        Ok((local.date, local.minute_of_day_rounded_up()))
    }
}

/// The real clock: system time in the machine's local time zone.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        Utc::now().timestamp_millis()
    }

    fn local_time(&self, ms: i64) -> Result<LocalTime, ApiError> {
        local_time_in(&Local, ms)
    }

    fn midnight_ms(&self, date: Date) -> i64 {
        midnight_in(&Local, date)
    }
}

/// A clock frozen at one instant, in a fixed UTC offset (no daylight saving).
#[derive(Debug, Clone, Copy)]
pub struct FixedClock {
    now_ms: i64,
    offset: FixedOffset,
}

impl FixedClock {
    /// Freezes the clock at `now_ms` (epoch milliseconds) in the zone
    /// `offset_secs` seconds east of UTC. An offset outside `chrono`'s range
    /// (more than 24 hours) is treated as UTC.
    pub fn new(now_ms: i64, offset_secs: i32) -> Self {
        FixedClock {
            now_ms,
            offset: FixedOffset::east_opt(offset_secs).unwrap_or(Offset::fix(&Utc)),
        }
    }
}

impl Clock for FixedClock {
    fn now_ms(&self) -> i64 {
        self.now_ms
    }

    fn local_time(&self, ms: i64) -> Result<LocalTime, ApiError> {
        local_time_in(&self.offset, ms)
    }

    fn midnight_ms(&self, date: Date) -> i64 {
        midnight_in(&self.offset, date)
    }
}

/// Local date and time of day at `ms` in `tz`.
fn local_time_in<Tz: TimeZone>(tz: &Tz, ms: i64) -> Result<LocalTime, ApiError> {
    let out_of_range = || ApiError::internal(format!("instant {ms} ms is out of range"));
    let dt: DateTime<Tz> = tz
        .timestamp_millis_opt(ms)
        .single()
        .ok_or_else(out_of_range)?;
    let local = dt.naive_local();
    let date = Date::new(local.year(), local.month() as u8, local.day() as u8)?;
    Ok(LocalTime {
        date,
        second_of_day: local.num_seconds_from_midnight(),
    })
}

/// First instant of `date` in `tz`, in epoch milliseconds.
///
/// Scans forward minute by minute from 00:00 until a local time exists, which
/// covers daylight-saving gaps at midnight. A date that never existed in the
/// zone falls back to UTC midnight rather than failing.
fn midnight_in<Tz: TimeZone>(tz: &Tz, date: Date) -> i64 {
    let first = NaiveDate::from_ymd_opt(date.year(), date.month().into(), date.day().into())
        .and_then(|d| d.and_hms_opt(0, 0, 0));
    if let Some(first) = first {
        for minute in 0..=24 * 60 {
            let candidate = first + chrono::Duration::minutes(minute);
            match tz.from_local_datetime(&candidate) {
                LocalResult::Single(t) => return t.timestamp_millis(),
                LocalResult::Ambiguous(earlier, later) => {
                    return earlier.timestamp_millis().min(later.timestamp_millis())
                }
                LocalResult::None => {}
            }
        }
    }
    date.to_epoch_days() * MS_PER_DAY
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i32 = 3600;

    fn d(s: &str) -> Date {
        Date::parse(s).expect("valid test date")
    }

    #[test]
    fn midnight_in_a_fixed_offset() {
        let utc = FixedClock::new(0, 0);
        assert_eq!(utc.midnight_ms(d("1970-01-02")), MS_PER_DAY);
        // Local midnight in UTC+2 happens two hours earlier than UTC midnight.
        let plus2 = FixedClock::new(0, 2 * HOUR);
        assert_eq!(
            plus2.midnight_ms(d("1970-01-02")),
            MS_PER_DAY - 2 * 3_600_000
        );
        let minus5 = FixedClock::new(0, -5 * HOUR);
        assert_eq!(
            minus5.midnight_ms(d("1970-01-02")),
            MS_PER_DAY + 5 * 3_600_000
        );
    }

    #[test]
    fn local_time_and_rounding_up() {
        // 2026-10-11 10:20:30 in UTC+2 = 08:20:30 UTC.
        let utc_ms =
            d("2026-10-11").to_epoch_days() * MS_PER_DAY + (8 * 3600 + 20 * 60 + 30) * 1000;
        let clock = FixedClock::new(utc_ms, 2 * HOUR);
        assert_eq!(clock.today().ok(), Some(d("2026-10-11")));
        assert_eq!(clock.now_min().ok(), Some(621));
        let exact = FixedClock::new(utc_ms - 30_000, 2 * HOUR);
        assert_eq!(exact.now_min().ok(), Some(620));
    }

    #[test]
    fn today_and_now_min_come_from_one_reading() {
        // 23:59:30 UTC+2 on the 11th rounds up to 24:00, the end of the day.
        let utc_ms =
            d("2026-10-11").to_epoch_days() * MS_PER_DAY + (21 * 3600 + 59 * 60 + 30) * 1000;
        let clock = FixedClock::new(utc_ms, 2 * HOUR);
        assert_eq!(
            clock.today_and_now_min().ok(),
            Some((d("2026-10-11"), 1440))
        );
    }

    #[test]
    fn local_date_can_differ_from_utc_date() {
        // 23:30 UTC on the 11th is already the 12th in UTC+2.
        let utc_ms = d("2026-10-11").to_epoch_days() * MS_PER_DAY + (23 * 3600 + 30 * 60) * 1000;
        let clock = FixedClock::new(utc_ms, 2 * HOUR);
        assert_eq!(clock.today().ok(), Some(d("2026-10-12")));
        assert_eq!(clock.now_min().ok(), Some(90));
    }

    #[test]
    fn midnight_skipped_by_daylight_saving_is_the_first_instant_that_exists() {
        // A zone whose midnight does not exist on one day: model it with a
        // type that rejects 00:00 to 00:59 local time on that date.
        #[derive(Clone, Copy, Debug)]
        struct Gap;
        #[derive(Clone, Copy, Debug)]
        struct GapOffset(FixedOffset);
        impl std::fmt::Display for GapOffset {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }
        impl chrono::Offset for GapOffset {
            fn fix(&self) -> FixedOffset {
                self.0
            }
        }
        impl TimeZone for Gap {
            type Offset = GapOffset;
            fn from_offset(_: &GapOffset) -> Self {
                Gap
            }
            fn offset_from_local_date(&self, _: &NaiveDate) -> LocalResult<GapOffset> {
                LocalResult::Single(GapOffset(Utc.fix()))
            }
            fn offset_from_local_datetime(
                &self,
                local: &chrono::NaiveDateTime,
            ) -> LocalResult<GapOffset> {
                if local.date() == NaiveDate::from_ymd_opt(2026, 3, 29).expect("date")
                    && local.hour() == 0
                {
                    LocalResult::None
                } else {
                    LocalResult::Single(GapOffset(Utc.fix()))
                }
            }
            fn offset_from_utc_date(&self, _: &NaiveDate) -> GapOffset {
                GapOffset(Utc.fix())
            }
            fn offset_from_utc_datetime(&self, _: &chrono::NaiveDateTime) -> GapOffset {
                GapOffset(Utc.fix())
            }
        }
        let day = d("2026-03-29");
        // 00:00-00:59 do not exist; the first instant is 01:00.
        assert_eq!(
            midnight_in(&Gap, day),
            day.to_epoch_days() * MS_PER_DAY + 3_600_000
        );
    }
}
