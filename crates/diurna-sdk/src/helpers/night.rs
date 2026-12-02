//! The night-filing rule (D26, D52): a night is dated by the day it starts
//! on, but a start in the early morning belongs to the night before.

use diurna_core::{Date, Minutes, MINUTES_PER_DAY};

use crate::Context;

/// A night starting before this many minutes after midnight (12:00) is
/// filed under the previous date, with the start plus a day; on its own
/// date, a start before it is no night's start but a nap or a stray early
/// block.
pub const NIGHT_CUTOFF: Minutes = 12 * 60;

/// A night's start on the clock of the evening it begins: a start before
/// [`NIGHT_CUTOFF`] is after midnight (00:30 is 1470, not 30).
///
/// ```
/// use diurna_sdk::night_clock;
///
/// assert_eq!(night_clock(23 * 60), 23 * 60);
/// assert_eq!(night_clock(30), 24 * 60 + 30);
/// ```
pub fn night_clock(start: Minutes) -> Minutes {
    if start < NIGHT_CUTOFF {
        start.saturating_add(MINUTES_PER_DAY)
    } else {
        start
    }
}

impl Context {
    /// The bedtime on `date`, in minutes from its midnight (past 24h for a
    /// night that starts after midnight): the earliest start among the items
    /// of `night_type_id` that begin that evening, or `None` when no night is
    /// in the context.
    ///
    /// A night dated `date` begins that evening when it starts at or after
    /// [`NIGHT_CUTOFF`]; one dated the next day begins the evening before when
    /// it starts earlier (a start of 00:30 under `date + 1` is 1470 on
    /// `date`'s clock). Other starts are no bedtime of `date`.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let day = |d| Date::new(2026, 10, d).unwrap();
    /// let night = |id, d, start| Item::new(id, "core-sleep/night", "Sleep", day(d), Span::new(start, start + 480));
    /// let ctx = Context::new(
    ///     day(19),
    ///     0,
    ///     day(25),
    ///     vec![night("a", 19, 23 * 60), night("b", 21, 30)],
    ///     vec![],
    /// );
    /// assert_eq!(ctx.bedtime_on("core-sleep/night", day(19)), Some(23 * 60));
    /// assert_eq!(ctx.bedtime_on("core-sleep/night", day(20)), Some(24 * 60 + 30));
    /// assert_eq!(ctx.bedtime_on("core-sleep/night", day(21)), None);
    /// ```
    pub fn bedtime_on(&self, night_type_id: &str, date: Date) -> Option<Minutes> {
        let next = date.add_days(1).ok();
        self.items
            .iter()
            .filter(|item| item.type_id == night_type_id)
            .filter_map(|item| {
                if item.date == date && item.planned.start >= NIGHT_CUTOFF {
                    Some(item.planned.start)
                } else if Some(item.date) == next && item.planned.start < NIGHT_CUTOFF {
                    Some(item.planned.start + MINUTES_PER_DAY)
                } else {
                    None
                }
            })
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::test_support::{ctx, d};
    use crate::types::Item;
    use diurna_core::Span;

    const NIGHT: &str = "core-sleep/night";

    fn night_on(date: Date, start: Minutes) -> Item {
        Item::new("n", NIGHT, "Sleep", date, Span::new(start, start + 480))
    }

    /// The bedtime on 2026-10-19 given `items`.
    fn bedtime(items: Vec<Item>) -> Option<Minutes> {
        ctx(items).bedtime_on(NIGHT, d("2026-10-19"))
    }

    #[test]
    fn night_clock_moves_a_start_before_noon_past_midnight() {
        assert_eq!(night_clock(NIGHT_CUTOFF - 1), 2159);
        assert_eq!(night_clock(NIGHT_CUTOFF), 720);
        assert_eq!(night_clock(0), 1440);
        assert_eq!(night_clock(1439), 1439);
    }

    #[test]
    fn a_night_on_the_date_counts_from_the_cutoff() {
        let day = d("2026-10-19");
        assert_eq!(bedtime(vec![night_on(day, 720)]), Some(720));
        // Before the cutoff, on its own date, it is no night's start.
        assert_eq!(bedtime(vec![night_on(day, 719)]), None);
    }

    #[test]
    fn a_night_on_the_next_date_counts_before_the_cutoff() {
        let next = d("2026-10-20");
        assert_eq!(bedtime(vec![night_on(next, 719)]), Some(2159));
        assert_eq!(bedtime(vec![night_on(next, 30)]), Some(1470));
        // From the cutoff on, it begins that date's evening, not this one's.
        assert_eq!(bedtime(vec![night_on(next, 720)]), None);
    }

    #[test]
    fn the_earliest_start_is_the_bedtime() {
        let day = d("2026-10-19");
        let items = vec![
            night_on(day, 1380),
            night_on(day, 1320),
            night_on(d("2026-10-20"), 30),
        ];
        assert_eq!(bedtime(items), Some(1320));
    }

    #[test]
    fn only_items_of_the_night_type_count() {
        let day = d("2026-10-19");
        let mut nap = night_on(day, 1300);
        nap.type_id = "core-sleep/nap".into();
        assert_eq!(bedtime(vec![nap, night_on(day, 1380)]), Some(1380));
    }

    #[test]
    fn the_last_date_has_no_next_day_but_still_has_its_own_night() {
        let last = d("9999-12-31");
        assert!(last.add_days(1).is_err());
        let context = ctx(vec![night_on(last, 1380)]);
        assert_eq!(context.bedtime_on(NIGHT, last), Some(1380));
    }
}
