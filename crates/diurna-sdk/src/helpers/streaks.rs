//! Unbroken rows of consecutive days, for "too many training days in a row"
//! rules.

use diurna_core::Date;

use crate::Context;

/// For every distinct date of `dates`, how many consecutive days end on it:
/// 1 for a date whose previous day is not in `dates`, one more than the
/// previous date's row otherwise.
///
/// `dates` must be in ascending order; repeated dates (several items on one
/// day) count once.
///
/// ```
/// use diurna_sdk::prelude::*;
///
/// let day = |s: &str| Date::parse(s).unwrap();
/// let rows = day_streaks([
///     day("2026-10-19"),
///     day("2026-10-19"),
///     day("2026-10-20"),
///     day("2026-10-22"),
/// ]);
/// assert_eq!(
///     rows,
///     [(day("2026-10-19"), 1), (day("2026-10-20"), 2), (day("2026-10-22"), 1)]
/// );
/// ```
pub fn day_streaks(dates: impl IntoIterator<Item = Date>) -> Vec<(Date, usize)> {
    let mut rows: Vec<(Date, usize)> = Vec::new();
    for date in dates {
        match rows.last() {
            Some(&(previous, _)) if previous == date => {}
            Some(&(previous, row)) if previous.days_until(date) == 1 => rows.push((date, row + 1)),
            _ => rows.push((date, 1)),
        }
    }
    rows
}

impl Context {
    /// The days from today on that are the `limit + 1`th or a later day of an
    /// unbroken row of `dates`, with how long the row is on each: the days to
    /// warn about for "too many training days in a row".
    ///
    /// `dates` are the days that count, ascending (repeats count once). Pass
    /// the days before today that were really played as well as the planned
    /// days from today on, so a row that began before the visible window is
    /// counted whole.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let day = |d| Date::new(2026, 10, d).unwrap();
    /// let ctx = Context::new(day(21), 0, day(30), vec![], vec![]);
    /// let over = ctx.streaks_over([day(19), day(20), day(21), day(22), day(25)], 2);
    /// assert_eq!(over, [(day(21), 3), (day(22), 4)]);
    /// ```
    pub fn streaks_over(
        &self,
        dates: impl IntoIterator<Item = Date>,
        limit: usize,
    ) -> Vec<(Date, usize)> {
        day_streaks(dates)
            .into_iter()
            .filter(|&(date, row)| date >= self.today && row > limit)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    #[test]
    fn no_dates_give_no_rows() {
        assert!(day_streaks([]).is_empty());
    }

    #[test]
    fn a_gap_restarts_the_row() {
        let rows = day_streaks(["2026-10-30", "2026-10-31", "2026-11-01", "2026-11-03"].map(day));
        let lengths: Vec<usize> = rows.iter().map(|(_, n)| *n).collect();
        assert_eq!(lengths, [1, 2, 3, 1]);
    }

    /// A context with `today` and nothing else.
    fn on(today: &str) -> Context {
        Context {
            today: day(today),
            now: 0,
            horizon_end: day("2026-11-30"),
            items: vec![],
            settings: vec![],
            dismissed: vec![],
            collections: vec![],
        }
    }

    #[test]
    fn streaks_over_leaves_out_days_before_today() {
        let dates = ["2026-10-19", "2026-10-20", "2026-10-21", "2026-10-22"].map(day);
        // 21 is over the limit (row 3) but before today; only 22 is reported.
        let over = on("2026-10-22").streaks_over(dates, 2);
        assert_eq!(over, [(day("2026-10-22"), 4)]);
    }

    #[test]
    fn streaks_over_needs_a_row_longer_than_the_limit() {
        let dates = ["2026-10-20", "2026-10-21", "2026-10-22"].map(day);
        // Day 21 is today and its row is exactly the limit: not over.
        let over = on("2026-10-21").streaks_over(dates, 2);
        assert_eq!(over, [(day("2026-10-22"), 3)]);
    }
}
