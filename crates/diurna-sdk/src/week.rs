//! [`Week`]: an ISO 8601 week, the unit planners think in.

use std::fmt;

use diurna_core::{Date, IsoWeek};

/// Epoch day of 0000-01-01, the earliest representable date.
const MIN_EPOCH_DAYS: i64 = -719_528;
/// Epoch day of 9999-12-31, the latest representable date.
const MAX_EPOCH_DAYS: i64 = 2_932_896;

/// Index of an epoch day in the week, Monday = 0.
fn weekday_index(epoch_days: i64) -> i64 {
    // 1970-01-01 was a Thursday.
    (epoch_days + 3).rem_euclid(7)
}

/// First Monday whose whole week lies inside the supported date range.
fn first_start() -> i64 {
    MIN_EPOCH_DAYS + (7 - weekday_index(MIN_EPOCH_DAYS)) % 7
}

/// Last Monday whose whole week lies inside the supported date range.
fn last_start() -> i64 {
    let latest = MAX_EPOCH_DAYS - 6;
    latest - weekday_index(latest)
}

/// An ISO 8601 week: seven days from Monday to Sunday.
///
/// Weeks belong to the year that contains their Thursday, so the week of
/// 2024-12-30 is `2025-W01` and the week of 2021-01-01 is `2020-W53`. A
/// `Week` is a small `Copy` value that orders chronologically. All
/// operations are pure and infallible: they never read the clock, and moving
/// past the first or last week of the supported date range (years 0000 to
/// 9999) stays on that week rather than failing.
///
/// # Examples
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let today = Date::new(2026, 10, 21).unwrap(); // a Wednesday
/// let week = Week::containing(&today);
///
/// assert_eq!(week.key(), "2026-W43");
/// assert_eq!(week.start().to_string(), "2026-10-19"); // Monday
/// assert_eq!(week.end().to_string(), "2026-10-25"); // Sunday
/// assert!(week.contains(&today));
/// assert_eq!(week.next().key(), "2026-W44");
/// assert_eq!(week.prev().key(), "2026-W42");
/// assert_eq!(week.days().len(), 7);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Week {
    /// The Monday.
    start: Date,
}

impl Week {
    /// The week that contains `date`.
    ///
    /// At the very edge of the supported range (the first two days of year
    /// 0000 and the last days of year 9999 do not form a complete week) the
    /// nearest complete week is returned, so `contains(date)` can be false
    /// there.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// // Sunday 2026-10-25 is still in the week that started on Monday the 19th.
    /// let week = Week::containing(&Date::new(2026, 10, 25).unwrap());
    /// assert_eq!(week.start(), Date::new(2026, 10, 19).unwrap());
    /// ```
    pub fn containing(date: &Date) -> Week {
        let days = date.to_epoch_days();
        Week::from_start_days(days - weekday_index(days), *date)
    }

    /// The week that starts on epoch day `start_days` (a Monday), clamped to
    /// the supported range. The clamped Monday is always representable, so
    /// `fallback` (a date of the week being replaced) is only there to keep
    /// the function total.
    fn from_start_days(start_days: i64, fallback: Date) -> Week {
        let clamped = start_days.clamp(first_start(), last_start());
        Week {
            start: Date::from_epoch_days(clamped).unwrap_or(fallback),
        }
    }

    /// The week `weeks` weeks after this one (before it if negative).
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let week = Week::containing(&Date::new(2026, 10, 21).unwrap());
    /// assert_eq!(week.offset(4).key(), "2026-W47");
    /// assert_eq!(week.offset(-43).key(), "2025-W52");
    /// ```
    pub fn offset(&self, weeks: i64) -> Week {
        let target = self
            .start
            .to_epoch_days()
            .saturating_add(weeks.saturating_mul(7));
        Week::from_start_days(target, self.start)
    }

    /// The week before this one.
    pub fn prev(&self) -> Week {
        self.offset(-1)
    }

    /// The week after this one.
    pub fn next(&self) -> Week {
        self.offset(1)
    }

    /// Monday, the first day of the week.
    pub fn start(&self) -> Date {
        self.start
    }

    /// Sunday, the last day of the week (inclusive).
    pub fn end(&self) -> Date {
        self.days()[6]
    }

    /// The seven days of the week, Monday first.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let week = Week::containing(&Date::new(2026, 1, 1).unwrap());
    /// let days = week.days();
    /// assert_eq!(days[0].to_string(), "2025-12-29");
    /// assert_eq!(days[6].to_string(), "2026-01-04");
    /// ```
    pub fn days(&self) -> [Date; 7] {
        let first = self.start.to_epoch_days();
        // Every day of a `Week` is inside the supported range, so the
        // conversion cannot fail; the fallback keeps the function total.
        std::array::from_fn(|i| Date::from_epoch_days(first + i as i64).unwrap_or(self.start))
    }

    /// True if `date` falls in this week (Monday to Sunday inclusive).
    pub fn contains(&self, date: &Date) -> bool {
        let offset = self.start.days_until(*date);
        (0..7).contains(&offset)
    }

    /// The ISO year and week number.
    pub fn iso(&self) -> IsoWeek {
        self.start.iso_week()
    }

    /// The ISO week-based year, which differs from the calendar year of the
    /// start near New Year.
    pub fn iso_year(&self) -> i32 {
        self.iso().year
    }

    /// The ISO week number, 1 to 53.
    pub fn number(&self) -> u8 {
        self.iso().week
    }

    /// The week as a string like `"2026-W43"`: the ISO year, `-W`, and the
    /// two-digit week number. Planners use it in proposal keys such as
    /// `run:2026-W43:long`. Also the [`Display`](fmt::Display) form.
    pub fn key(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Week {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let iso = self.iso();
        write!(f, "{:04}-W{:02}", iso.year, iso.week)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn week_of(s: &str) -> Week {
        Week::containing(&d(s))
    }

    #[test]
    fn week_containing_any_day_gives_monday_to_sunday() {
        // 2026-10-19 is a Monday.
        for day in 19..=25 {
            let week = week_of(&format!("2026-10-{day}"));
            assert_eq!(week.start(), d("2026-10-19"));
            assert_eq!(week.end(), d("2026-10-25"));
            assert_eq!(week.key(), "2026-W43");
        }
        let days = week_of("2026-10-21").days();
        assert_eq!(days[0], d("2026-10-19"));
        assert_eq!(days[3], d("2026-10-22"));
        assert_eq!(days[6], d("2026-10-25"));
    }

    #[test]
    fn week_prev_and_next_are_inverse() {
        let week = week_of("2026-10-21");
        assert_eq!(week.next().start(), d("2026-10-26"));
        assert_eq!(week.prev().start(), d("2026-10-12"));
        assert_eq!(week.next().prev(), week);
        assert_eq!(week.offset(0), week);
        assert_eq!(week.offset(52).offset(-52), week);
        assert!(week.prev() < week && week < week.next());
    }

    #[test]
    fn week_contains_is_monday_to_sunday_inclusive() {
        let week = week_of("2026-10-21");
        assert!(!week.contains(&d("2026-10-18")));
        assert!(week.contains(&d("2026-10-19")));
        assert!(week.contains(&d("2026-10-25")));
        assert!(!week.contains(&d("2026-10-26")));
    }

    #[test]
    fn week_2020_w53_spans_the_new_year() {
        // 2020 has 53 ISO weeks; 2021-01-01 is a Friday in 2020-W53.
        let w53 = week_of("2020-12-31");
        assert_eq!(w53.key(), "2020-W53");
        assert_eq!((w53.iso_year(), w53.number()), (2020, 53));
        assert_eq!(w53.start(), d("2020-12-28"));
        assert_eq!(w53.end(), d("2021-01-03"));
        for day in ["2020-12-28", "2020-12-31", "2021-01-01", "2021-01-03"] {
            assert!(w53.contains(&d(day)), "{day}");
            assert_eq!(week_of(day), w53, "{day}");
        }
        let w01 = w53.next();
        assert_eq!(w01.key(), "2021-W01");
        assert_eq!(w01.start(), d("2021-01-04"));
        assert_eq!(w01.prev(), w53);
        assert_eq!(w53.prev().key(), "2020-W52");
    }

    #[test]
    fn week_december_days_can_belong_to_next_iso_year() {
        // 2024-12-29 is a Sunday, 12-30 and 12-31 are Monday and Tuesday of
        // 2025-W01, and 2025-01-01..05 are the rest of it.
        let before = week_of("2024-12-29");
        assert_eq!(before.key(), "2024-W52");
        let w01 = week_of("2024-12-30");
        assert_eq!(w01.key(), "2025-W01");
        assert_eq!(week_of("2024-12-31"), w01);
        assert_eq!(week_of("2025-01-01"), w01);
        assert_eq!(week_of("2025-01-05"), w01);
        assert_eq!(w01.prev(), before);
        assert_eq!(w01.next().key(), "2025-W02");
    }

    #[test]
    fn week_january_days_can_belong_to_previous_iso_year() {
        // 2027-01-01 is a Friday in 2026-W53, which ends on 2027-01-03.
        let w53 = week_of("2027-01-01");
        assert_eq!(w53.key(), "2026-W53");
        assert_eq!(week_of("2027-01-03"), w53);
        assert_eq!(week_of("2027-01-04").key(), "2027-W01");
        assert_eq!(week_of("2026-12-29"), w53);
        // 2026-01-01 is a Thursday: 2026-W01 starts on 2025-12-29.
        let w01 = week_of("2026-01-01");
        assert_eq!(w01.key(), "2026-W01");
        assert_eq!(w01.start(), d("2025-12-29"));
        assert_eq!(w01.days()[3], d("2026-01-01"));
    }

    #[test]
    fn week_key_format_and_display() {
        assert_eq!(week_of("2026-02-03").key(), "2026-W06");
        assert_eq!(week_of("2026-02-03").to_string(), "2026-W06");
        // The year is zero-padded to four digits.
        assert!(week_of("0100-06-01").key().starts_with("0100-W"));
        assert_eq!(week_of("0100-06-01").key().len(), 8);
    }

    #[test]
    fn week_iso_matches_core() {
        let day = d("2026-10-21");
        let week = Week::containing(&day);
        assert_eq!(week.iso(), day.iso_week());
    }

    #[test]
    fn week_saturates_at_the_edges_of_the_calendar() {
        let first = week_of("0000-01-01");
        assert!(first.start() >= d("0000-01-01"));
        assert_eq!(first.start().weekday(), diurna_core::Weekday::Mon);
        assert_eq!(first.prev(), first);
        assert_eq!(first.offset(i64::MIN), first);
        // Every day of the first week is a real date.
        assert_eq!(first.days()[0], first.start());

        let last = week_of("9999-12-31");
        assert_eq!(last.start().weekday(), diurna_core::Weekday::Mon);
        assert_eq!(last.end(), last.days()[6]);
        assert!(last.end() <= d("9999-12-31"));
        assert_eq!(last.next(), last);
        assert_eq!(last.offset(i64::MAX), last);
        assert_eq!(last.prev().next(), last);
    }

    #[test]
    fn week_range_constants_match_core() {
        assert_eq!(d("0000-01-01").to_epoch_days(), MIN_EPOCH_DAYS);
        assert_eq!(d("9999-12-31").to_epoch_days(), MAX_EPOCH_DAYS);
    }
}
