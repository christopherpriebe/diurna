//! Calendar dates without a time zone.
//!
//! [`Date`] is the only date type in the core: a validated year, month and
//! day that parses from and prints as `YYYY-MM-DD` (the form stored in
//! SQLite and used by the WIT contract). Day arithmetic goes through a count
//! of days since 1970-01-01 ([`Date::to_epoch_days`]), converted with
//! Howard Hinnant's civil-calendar algorithms, so adding days never loops.
//! [`Weekday`] and [`IsoWeek`] are the derived calendar facts the grids need.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::CoreError;

/// Day of the week, Monday first (ISO 8601).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Weekday {
    /// Monday.
    Mon,
    /// Tuesday.
    Tue,
    /// Wednesday.
    Wed,
    /// Thursday.
    Thu,
    /// Friday.
    Fri,
    /// Saturday.
    Sat,
    /// Sunday.
    Sun,
}

impl Weekday {
    const ALL: [Weekday; 7] = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
        Weekday::Sat,
        Weekday::Sun,
    ];

    /// ISO weekday number: Monday is 1, Sunday is 7.
    pub fn number_from_monday(self) -> u8 {
        self as u8 + 1
    }
}

/// An ISO 8601 week: the week-based year and the week number (1-53).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IsoWeek {
    /// Week-based year; differs from the calendar year near New Year.
    pub year: i32,
    /// Week number, 1 to 53.
    pub week: u8,
}

/// A local calendar date in the proleptic Gregorian calendar, years
/// 0000 to 9999.
///
/// Fields are private so every `Date` is valid; construct one with
/// [`Date::new`], [`Date::parse`] or [`Date::from_epoch_days`]. Dates order
/// chronologically and serialise as `"YYYY-MM-DD"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Epoch day of 0000-01-01, the earliest representable date.
const MIN_EPOCH_DAYS: i64 = -719_528;
/// Epoch day of 9999-12-31, the latest representable date.
const MAX_EPOCH_DAYS: i64 = 2_932_896;

/// Howard Hinnant's days_from_civil, valid for any proleptic Gregorian year.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Howard Hinnant's civil_from_days. `days` must be small enough that
/// `days + 719_468` cannot overflow; callers range-check first.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if is_leap(year) => 29,
        _ => 28,
    }
}

impl Date {
    /// Builds a date, validating month and day against the calendar.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::DateOutOfRange`] if `year` is outside 0-9999, or
    /// `month` or `day` does not exist in that year (including 29 February in
    /// a non-leap year).
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    ///
    /// assert!(Date::new(2024, 2, 29).is_ok());
    /// assert!(Date::new(2025, 2, 29).is_err());
    /// ```
    pub fn new(year: i32, month: u8, day: u8) -> Result<Self, CoreError> {
        if !(0..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || day < 1
            || day > days_in_month(year, month)
        {
            return Err(CoreError::DateOutOfRange { year, month, day });
        }
        Ok(Date { year, month, day })
    }

    /// Parses a strict `YYYY-MM-DD` string: exactly four, two and two ASCII
    /// digits separated by hyphens, with no sign or surrounding whitespace.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::DateFormat`] if `s` is not in that form, or
    /// [`CoreError::DateOutOfRange`] if it is well formed but not a real
    /// calendar day.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    ///
    /// let date = Date::parse("2025-03-09")?;
    /// assert_eq!((date.year(), date.month(), date.day()), (2025, 3, 9));
    /// assert_eq!(date.to_string(), "2025-03-09");
    ///
    /// assert!(Date::parse("2025-3-9").is_err()); // not zero padded
    /// assert!(Date::parse("2025-02-30").is_err()); // no such day
    /// # Ok::<(), diurna_core::CoreError>(())
    /// ```
    pub fn parse(s: &str) -> Result<Self, CoreError> {
        let bad = || CoreError::DateFormat(s.to_string());
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return Err(bad());
        }
        let digits = |r: std::ops::Range<usize>| -> Result<u32, CoreError> {
            let part = &b[r];
            if !part.iter().all(u8::is_ascii_digit) {
                return Err(bad());
            }
            Ok(part
                .iter()
                .fold(0u32, |acc, d| acc * 10 + u32::from(d - b'0')))
        };
        let year = digits(0..4)?;
        let month = digits(5..7)?;
        let day = digits(8..10)?;
        // month and day are at most 99, so the narrowing is lossless.
        Date::new(year as i32, month as u8, day as u8)
    }

    /// Calendar year.
    pub fn year(self) -> i32 {
        self.year
    }

    /// Month, 1 to 12.
    pub fn month(self) -> u8 {
        self.month
    }

    /// Day of month, 1 to 31.
    pub fn day(self) -> u8 {
        self.day
    }

    /// Days since 1970-01-01 (negative before it). Also the basis for all day
    /// arithmetic in this crate.
    pub fn to_epoch_days(self) -> i64 {
        days_from_civil(
            i64::from(self.year),
            i64::from(self.month),
            i64::from(self.day),
        )
    }

    /// Inverse of [`Date::to_epoch_days`].
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::EpochDaysOutOfRange`] if the result leaves years
    /// 0000-9999.
    pub fn from_epoch_days(days: i64) -> Result<Self, CoreError> {
        if !(MIN_EPOCH_DAYS..=MAX_EPOCH_DAYS).contains(&days) {
            return Err(CoreError::EpochDaysOutOfRange(days));
        }
        let (year, month, day) = civil_from_days(days);
        // In range, so year is 0..=9999, month 1..=12 and day 1..=31.
        Date::new(year as i32, month as u8, day as u8)
    }

    /// The date `days` days later (earlier if negative).
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::EpochDaysOutOfRange`] if the result leaves years
    /// 0000-9999.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Date;
    ///
    /// let date = Date::parse("2024-02-28")?;
    /// assert_eq!(date.add_days(1)?.to_string(), "2024-02-29"); // leap year
    /// assert_eq!(date.add_days(-59)?.to_string(), "2023-12-31");
    /// assert!(Date::parse("9999-12-31")?.add_days(1).is_err());
    /// # Ok::<(), diurna_core::CoreError>(())
    /// ```
    pub fn add_days(self, days: i64) -> Result<Self, CoreError> {
        let target = self
            .to_epoch_days()
            .checked_add(days)
            .ok_or(CoreError::EpochDaysOutOfRange(days))?;
        Date::from_epoch_days(target)
    }

    /// Signed number of days from `self` to `other` (negative if `other` is
    /// earlier).
    pub fn days_until(self, other: Date) -> i64 {
        other.to_epoch_days() - self.to_epoch_days()
    }

    /// Day of the week.
    ///
    /// ```
    /// use diurna_core::{Date, Weekday};
    ///
    /// assert_eq!(Date::parse("2025-03-09")?.weekday(), Weekday::Sun);
    /// # Ok::<(), diurna_core::CoreError>(())
    /// ```
    pub fn weekday(self) -> Weekday {
        // 1970-01-01 was a Thursday (index 3 with Monday = 0).
        let idx = (self.to_epoch_days() + 3).rem_euclid(7);
        Weekday::ALL[idx as usize]
    }

    /// ISO 8601 week-based year and week number. Weeks start on Monday and
    /// belong to the year that contains their Thursday, so 2024-12-30 is in
    /// week 1 of 2025.
    pub fn iso_week(self) -> IsoWeek {
        // The week belongs to the year containing its Thursday. For the
        // earliest dates that Thursday lies in year -1, hence the unchecked
        // civil conversion rather than `Date`.
        let wd = i64::from(self.weekday() as u8);
        let thursday = self.to_epoch_days() - wd + 3;
        let (year, _, _) = civil_from_days(thursday);
        let week = (thursday - days_from_civil(year, 1, 1)) / 7 + 1;
        IsoWeek {
            // The Thursday is within a few days of years 0-9999.
            year: year as i32,
            week: week as u8,
        }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl FromStr for Date {
    type Err = CoreError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Date::parse(s)
    }
}

impl Serialize for Date {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Date::parse(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    #[test]
    fn date_parse_and_display_roundtrip() {
        assert_eq!(d("2025-03-09").to_string(), "2025-03-09");
        assert_eq!(d("0001-01-01").year(), 1);
    }

    #[test]
    fn date_parse_rejects_bad_input() {
        for s in [
            "",
            "2025-3-9",
            "2025/03/09",
            "2025-13-01",
            "2025-00-10",
            "2025-02-29",
            "2025-04-31",
            "2025-03-00",
            "20250309",
            "2025-03-09 ",
            "+025-03-09",
            "abcd-ef-gh",
        ] {
            assert!(Date::parse(s).is_err(), "{s:?} should be rejected");
        }
        assert!(Date::parse("2024-02-29").is_ok());
        assert!(Date::parse("1900-02-29").is_err());
        assert!(Date::parse("2000-02-29").is_ok());
    }

    #[test]
    fn date_parse_reports_the_documented_error() {
        // Shape problems are a format error that carries the input.
        assert_eq!(
            Date::parse("2025-3-9"),
            Err(CoreError::DateFormat("2025-3-9".into()))
        );
        // A well-formed string that is no calendar day is out of range.
        assert_eq!(
            Date::parse("2025-02-30"),
            Err(CoreError::DateOutOfRange {
                year: 2025,
                month: 2,
                day: 30
            })
        );
    }

    #[test]
    fn date_new_refuses_years_outside_0_to_9999() {
        assert_eq!(
            Date::new(-1, 12, 31),
            Err(CoreError::DateOutOfRange {
                year: -1,
                month: 12,
                day: 31
            })
        );
        assert_eq!(
            Date::new(10_000, 1, 1),
            Err(CoreError::DateOutOfRange {
                year: 10_000,
                month: 1,
                day: 1
            })
        );
        assert!(Date::new(0, 1, 1).is_ok());
        assert!(Date::new(9999, 12, 31).is_ok());
    }

    #[test]
    fn date_add_days_crosses_months_and_years() {
        assert_eq!(d("2025-01-31").add_days(1).unwrap(), d("2025-02-01"));
        assert_eq!(d("2024-02-28").add_days(1).unwrap(), d("2024-02-29"));
        assert_eq!(d("2025-12-31").add_days(1).unwrap(), d("2026-01-01"));
        assert_eq!(d("2026-01-01").add_days(-1).unwrap(), d("2025-12-31"));
        assert_eq!(d("2025-03-09").add_days(0).unwrap(), d("2025-03-09"));
        assert_eq!(d("2025-01-01").add_days(365).unwrap(), d("2026-01-01"));
        assert_eq!(d("2025-01-01").days_until(d("2025-03-01")), 59);
        assert!(d("9999-12-31").add_days(1).is_err());
        assert!(d("0000-01-01").add_days(-1).is_err());
    }

    #[test]
    fn date_add_days_extremes_are_errors() {
        assert_eq!(
            d("2025-03-09").add_days(i64::MAX),
            Err(CoreError::EpochDaysOutOfRange(i64::MAX))
        );
        assert!(d("2025-03-09").add_days(i64::MIN).is_err());
        assert!(d("9999-12-31").add_days(i64::MAX).is_err());
        assert!(d("0000-01-01").add_days(i64::MIN).is_err());
        assert!(Date::from_epoch_days(i64::MAX).is_err());
        assert!(Date::from_epoch_days(i64::MIN).is_err());
        assert_eq!(
            Date::from_epoch_days(MAX_EPOCH_DAYS + 1),
            Err(CoreError::EpochDaysOutOfRange(MAX_EPOCH_DAYS + 1))
        );
        assert_eq!(
            d("9999-12-31").add_days(1),
            Err(CoreError::EpochDaysOutOfRange(MAX_EPOCH_DAYS + 1))
        );
    }

    #[test]
    fn date_epoch_day_bounds_match_calendar() {
        assert_eq!(d("0000-01-01").to_epoch_days(), MIN_EPOCH_DAYS);
        assert_eq!(d("9999-12-31").to_epoch_days(), MAX_EPOCH_DAYS);
        assert_eq!(
            Date::from_epoch_days(MIN_EPOCH_DAYS).unwrap(),
            d("0000-01-01")
        );
        assert_eq!(
            Date::from_epoch_days(MAX_EPOCH_DAYS).unwrap(),
            d("9999-12-31")
        );
        assert!(Date::from_epoch_days(MIN_EPOCH_DAYS - 1).is_err());
    }

    #[test]
    fn date_iso_week_at_minimum_date() {
        // 0000-01-01 is a Saturday in the last week of year -1.
        let w = d("0000-01-01").iso_week();
        assert_eq!((w.year, w.week), (-1, 52));
        let w = d("9999-12-31").iso_week();
        assert_eq!((w.year, w.week), (9999, 52));
    }

    #[test]
    fn date_epoch_days_roundtrip() {
        assert_eq!(d("1970-01-01").to_epoch_days(), 0);
        assert_eq!(d("2000-03-01").to_epoch_days(), 11_017);
        for n in (-700_000..800_000).step_by(997) {
            assert_eq!(Date::from_epoch_days(n).unwrap().to_epoch_days(), n);
        }
    }

    #[test]
    fn date_weekday() {
        assert_eq!(d("1970-01-01").weekday(), Weekday::Thu);
        assert_eq!(d("2024-02-29").weekday(), Weekday::Thu);
        assert_eq!(d("2025-03-09").weekday(), Weekday::Sun);
        assert_eq!(d("2025-03-10").weekday(), Weekday::Mon);
        assert_eq!(d("1969-12-31").weekday(), Weekday::Wed);
        assert_eq!(Weekday::Mon.number_from_monday(), 1);
        assert_eq!(Weekday::Sun.number_from_monday(), 7);
    }

    #[test]
    fn date_iso_week() {
        let w = |s: &str| {
            let w = d(s).iso_week();
            (w.year, w.week)
        };
        assert_eq!(w("2025-01-01"), (2025, 1));
        assert_eq!(w("2024-12-30"), (2025, 1));
        assert_eq!(w("2021-01-03"), (2020, 53));
        assert_eq!(w("2020-12-31"), (2020, 53));
        assert_eq!(w("2026-01-01"), (2026, 1));
        assert_eq!(w("2027-01-01"), (2026, 53));
        assert_eq!(w("2025-03-09"), (2025, 10));
        assert_eq!(w("2025-03-10"), (2025, 11));
        assert_eq!(w("2019-12-30"), (2020, 1));
    }

    #[test]
    fn date_ordering() {
        assert!(d("2025-03-09") < d("2025-03-10"));
        assert!(d("2024-12-31") < d("2025-01-01"));
    }

    #[test]
    fn date_serde_is_ymd_string() {
        let json = serde_json::to_string(&d("2025-03-09")).unwrap();
        assert_eq!(json, "\"2025-03-09\"");
        assert_eq!(
            serde_json::from_str::<Date>(&json).unwrap(),
            d("2025-03-09")
        );
        assert!(serde_json::from_str::<Date>("\"2025-02-30\"").is_err());
    }
}
