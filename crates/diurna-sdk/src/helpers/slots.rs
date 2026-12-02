//! Free time: what is left of a day once the busy spans of the items are
//! subtracted.

use std::collections::BTreeMap;

use diurna_core::{Date, Minutes, Span, MINUTES_PER_DAY};

use crate::types::Item;
use crate::{Context, Week};

/// Options for [`Context::free_slots_with`].
///
/// The default window is 07:00 to 22:00 and slots shorter than 15 minutes are
/// dropped. The window is a convenience policy, not a statement about when
/// people are awake: planners that want other hours (or the whole day) widen
/// it, e.g. `day_start: 0, day_end: 1440` for the full 24 hours. Values are
/// clamped to `0..=1440`.
///
/// ```
/// use diurna_sdk::SlotOptions;
///
/// let opts = SlotOptions::default();
/// assert_eq!((opts.day_start, opts.day_end, opts.min_minutes), (420, 1320, 15));
///
/// let evenings = SlotOptions { day_start: 18 * 60, ..SlotOptions::default() };
/// assert_eq!(evenings.day_end, 1320);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotOptions {
    /// Start of the part of the day to look at, in minutes from midnight.
    /// Default 420 (07:00). Clamped to `0..=1440`.
    pub day_start: Minutes,
    /// End of the part of the day to look at, in minutes from midnight.
    /// Default 1320 (22:00). Clamped to `0..=1440`; a window that ends before
    /// it starts has no slots.
    pub day_end: Minutes,
    /// Slots shorter than this many minutes are dropped. Default 15.
    pub min_minutes: Minutes,
}

impl Default for SlotOptions {
    fn default() -> Self {
        SlotOptions {
            day_start: 7 * 60,
            day_end: 22 * 60,
            min_minutes: 15,
        }
    }
}

impl SlotOptions {
    /// The part of the day to look at, clamped to the day, or `None` if it is
    /// empty or inverted.
    fn window(&self) -> Option<Span> {
        let window = Span::new(
            self.day_start.clamp(0, MINUTES_PER_DAY),
            self.day_end.clamp(0, MINUTES_PER_DAY),
        );
        (!window.is_empty()).then_some(window)
    }

    /// True if `slot` is long enough to be reported. Empty spans never are,
    /// whatever `min_minutes` says.
    fn keeps(&self, slot: &Span) -> bool {
        !slot.is_empty() && slot.duration() >= self.min_minutes
    }
}

/// A stretch of free time on one day, see [`Context::free_slots`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreeSlot {
    /// The day.
    pub date: Date,
    /// The free time, in minutes from that day's midnight, within the
    /// window of [`SlotOptions`].
    pub span: Span,
}

/// The `occupied` spans of `items` cut into the days in `days`, one entry per
/// day (in date order, repeated days once). Pieces on other days are of no
/// interest and dropped.
fn busy_by_day(items: &[Item], days: impl IntoIterator<Item = Date>) -> BTreeMap<Date, Vec<Span>> {
    let mut busy: BTreeMap<Date, Vec<Span>> =
        days.into_iter().map(|day| (day, Vec::new())).collect();
    if busy.is_empty() {
        return busy;
    }
    for item in items {
        for (offset, piece) in item.occupied.split_days() {
            // A date past the supported range cannot be a requested day.
            let Ok(day) = item.date.add_days(i64::from(offset)) else {
                continue;
            };
            if let Some(spans) = busy.get_mut(&day) {
                spans.push(piece);
            }
        }
    }
    busy
}

/// What is left of `window` after subtracting `busy`, in order. `busy` may
/// overlap, touch and come in any order (it is sorted in place); the returned
/// gaps are non-empty, disjoint and lie within `window`.
fn subtract(window: Span, busy: &mut [Span]) -> Vec<Span> {
    busy.sort_by_key(|span| (span.start, span.end));
    let mut gaps = Vec::new();
    // Everything before `cursor` is busy or already reported.
    let mut cursor = window.start;
    for span in busy.iter() {
        if span.start > cursor {
            gaps.push(Span::new(cursor, span.start.min(window.end)));
        }
        cursor = cursor.max(span.end);
        if cursor >= window.end {
            return gaps;
        }
    }
    // `cursor < window.end` here: the loop returns as soon as it is reached.
    gaps.push(Span::new(cursor, window.end));
    gaps
}

impl Context {
    /// The free time in `week` between 07:00 and 22:00, in slots of at least
    /// 15 minutes. Shorthand for [`free_slots_with`](Context::free_slots_with)
    /// with [`SlotOptions::default`].
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let monday = Date::new(2026, 10, 19).unwrap();
    /// let meeting = Item::new("m", "core/event", "Meeting", monday, Span::new(9 * 60, 10 * 60));
    /// let ctx = Context {
    ///     today: monday,
    ///     now: 0,
    ///     horizon_end: monday,
    ///     items: vec![meeting],
    ///     settings: vec![],
    ///     dismissed: vec![],
    ///     collections: vec![],
    /// };
    ///
    /// let slots = ctx.free_slots(Week::containing(&monday));
    /// // Monday is split around the meeting, the other six days are free.
    /// assert_eq!(slots.len(), 8);
    /// assert_eq!(slots[0].span, Span::new(7 * 60, 9 * 60));
    /// assert_eq!(slots[1].span, Span::new(10 * 60, 22 * 60));
    /// ```
    pub fn free_slots(&self, week: Week) -> Vec<FreeSlot> {
        self.free_slots_with(week.days(), &SlotOptions::default())
    }

    /// The free time on `days` within the window of `opts`, sorted by date
    /// and then start. `days` may come in any order and repeat.
    ///
    /// Busy time is the `occupied` span (planned time plus attached time such
    /// as a commute or a shower) of every item in the context, whatever its
    /// type: the SDK knows no type ids. The actual span of a logged item is
    /// not used. Spans are split at midnight: a night from 23:00 to 07:00 on
    /// day D blocks D from 23:00 and D+1 until 07:00, and an item that starts
    /// the evening before its date (a negative start) blocks the previous
    /// day. Overlapping and touching busy spans merge, and what is left of
    /// the window, if at least [`SlotOptions::min_minutes`] long, is returned.
    ///
    /// Only items in the context block anything, so a planner must name every
    /// type it wants to avoid in its history request, e.g. `"core/event"`,
    /// `"core/block"` and `"core-sleep/night"`. For future days the host
    /// includes the standing proposals of the requested types as items too
    /// (D22), so next week's planned sleep blocks free time before anyone
    /// logs it. Ghost proposals are not items and block nothing.
    ///
    /// Slots are not trimmed to the present: free time earlier today (before
    /// `ctx.now`) and on past days is returned like any other. Planners
    /// filter by `ctx.today` and `ctx.now` themselves.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let monday = Date::new(2026, 10, 19).unwrap();
    /// // Night from 23:00 on Sunday to 07:00 on Monday.
    /// let sunday = monday.add_days(-1).unwrap();
    /// let night = Item::new("n", "core-sleep/night", "Sleep", sunday, Span::new(23 * 60, 31 * 60));
    /// let ctx = Context {
    ///     today: sunday,
    ///     now: 0,
    ///     horizon_end: monday,
    ///     items: vec![night],
    ///     settings: vec![],
    ///     dismissed: vec![],
    ///     collections: vec![],
    /// };
    ///
    /// // Look at the early morning, 05:00 to 09:00.
    /// let opts = SlotOptions { day_start: 5 * 60, day_end: 9 * 60, min_minutes: 30 };
    /// let slots = ctx.free_slots_with([monday], &opts);
    /// assert_eq!(slots.len(), 1);
    /// assert_eq!(slots[0].span, Span::new(7 * 60, 9 * 60));
    /// ```
    pub fn free_slots_with(
        &self,
        days: impl IntoIterator<Item = Date>,
        opts: &SlotOptions,
    ) -> Vec<FreeSlot> {
        let Some(window) = opts.window() else {
            return Vec::new();
        };
        busy_by_day(&self.items, days)
            .into_iter()
            .flat_map(|(date, mut busy)| {
                subtract(window, &mut busy)
                    .into_iter()
                    .filter(|gap| opts.keeps(gap))
                    .map(move |span| FreeSlot { date, span })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;

    /// The whole day in slots of at least one minute.
    fn full_day() -> SlotOptions {
        window(0, 1440, 1)
    }

    fn window(day_start: Minutes, day_end: Minutes, min_minutes: Minutes) -> SlotOptions {
        SlotOptions {
            day_start,
            day_end,
            min_minutes,
        }
    }

    /// The `(start, end)` pairs of the slots on `date`.
    fn day_slots(slots: &[FreeSlot], date: &str) -> Vec<(Minutes, Minutes)> {
        slots
            .iter()
            .filter(|s| s.date == d(date))
            .map(|s| (s.span.start, s.span.end))
            .collect()
    }

    /// All slots as `(date, start, end)`.
    fn spans(slots: &[FreeSlot]) -> Vec<(String, Minutes, Minutes)> {
        slots
            .iter()
            .map(|s| (s.date.to_string(), s.span.start, s.span.end))
            .collect()
    }

    #[test]
    fn helpers_free_slots_empty_week_is_the_whole_window() {
        let slots = ctx(vec![]).free_slots(w43());
        assert_eq!(slots.len(), 7);
        assert!(slots.iter().all(|s| s.span == Span::new(420, 1320)));
        let dates: Vec<_> = slots.iter().map(|s| s.date).collect();
        assert_eq!(dates, w43().days());
    }

    #[test]
    fn helpers_free_slots_subtract_occupied_not_planned() {
        // Planned 09:00-10:00, but a commute widens occupied to 08:30-10:15.
        let mut meeting = item("core/event", "2026-10-19", 540, 600);
        meeting.occupied = Span::new(510, 615);
        let slots = ctx(vec![meeting]).free_slots(w43());
        assert_eq!(day_slots(&slots, "2026-10-19"), [(420, 510), (615, 1320)]);
    }

    #[test]
    fn helpers_free_slots_overlapping_and_touching_items_merge() {
        let slots = ctx(vec![
            item("core/event", "2026-10-20", 600, 720),
            item("core/event", "2026-10-20", 660, 700), // inside
            item("core/event", "2026-10-20", 700, 800), // overlaps the end
            item("core/event", "2026-10-20", 800, 840), // touches
            item("core/event", "2026-10-20", 900, 960), // separate, unsorted
            item("core/event", "2026-10-20", 420, 480), // at window start
        ])
        .free_slots(w43());
        assert_eq!(
            day_slots(&slots, "2026-10-20"),
            [(480, 600), (840, 900), (960, 1320)]
        );
    }

    #[test]
    fn helpers_free_slots_midnight_crossing_sleep_blocks_both_days() {
        // 23:00 on Monday to 07:00 on Tuesday, looked at over the whole day.
        let night = item("core-sleep/night", "2026-10-19", 23 * 60, 31 * 60);
        let slots = ctx(vec![night]).free_slots_with(w43().days(), &full_day());
        assert_eq!(day_slots(&slots, "2026-10-19"), [(0, 1380)]);
        assert_eq!(day_slots(&slots, "2026-10-20"), [(420, 1440)]);
        assert_eq!(day_slots(&slots, "2026-10-21"), [(0, 1440)]);

        // With the default window the night only shows on Tuesday morning,
        // and a night that starts at 20:00 also cuts the evening.
        let late = item("core-sleep/night", "2026-10-19", 20 * 60, 33 * 60);
        let slots = ctx(vec![late]).free_slots(w43());
        assert_eq!(day_slots(&slots, "2026-10-19"), [(420, 1200)]);
        assert_eq!(day_slots(&slots, "2026-10-20"), [(540, 1320)]);
    }

    #[test]
    fn helpers_free_slots_every_items_overhead_blocks_including_sleep() {
        // Planned 23:00-07:00, with 30 minutes of wind-down before it.
        let mut night = item("core-sleep/night", "2026-10-19", 23 * 60, 31 * 60);
        night.occupied = Span::new(22 * 60 + 30, 31 * 60);
        let slots = ctx(vec![night]).free_slots_with(w43().days(), &full_day());
        assert_eq!(day_slots(&slots, "2026-10-19"), [(0, 1350)]);
        assert_eq!(day_slots(&slots, "2026-10-20"), [(420, 1440)]);
    }

    #[test]
    fn helpers_free_slots_window_is_clamped_to_the_day() {
        let c = ctx(vec![]);
        let day = [d("2026-10-19")];
        let slots = c.free_slots_with(day, &window(-100, 5000, 1));
        assert_eq!(day_slots(&slots, "2026-10-19"), [(0, 1440)]);
        assert!(c.free_slots_with(day, &window(1500, 2000, 0)).is_empty());
        assert!(c.free_slots_with(day, &window(-500, -100, 0)).is_empty());
    }

    #[test]
    fn helpers_free_slots_include_past_time_today() {
        let mut c = ctx(vec![]);
        c.today = d("2026-10-21");
        c.now = 20 * 60;
        let slots = c.free_slots(w43());
        assert_eq!(day_slots(&slots, "2026-10-19"), [(420, 1320)]);
        assert_eq!(day_slots(&slots, "2026-10-21"), [(420, 1320)]);
    }

    #[test]
    fn helpers_free_slots_item_from_the_previous_day_spills_in() {
        // Sunday 2026-10-18 22:00 to Monday 2026-10-19 08:30, dated Sunday and
        // outside the requested week.
        let spill = item("core/block", "2026-10-18", 22 * 60, 24 * 60 + 510);
        let slots = ctx(vec![spill]).free_slots(w43());
        assert_eq!(day_slots(&slots, "2026-10-19"), [(510, 1320)]);
        assert_eq!(day_slots(&slots, "2026-10-20"), [(420, 1320)]);
    }

    #[test]
    fn helpers_free_slots_negative_start_blocks_the_previous_day() {
        // Dated Tuesday but began Monday at 21:00 (-180) and ends 00:30.
        let early = item("core/block", "2026-10-20", -180, 30);
        let slots = ctx(vec![early]).free_slots(w43());
        assert_eq!(day_slots(&slots, "2026-10-19"), [(420, 1260)]);
        assert_eq!(day_slots(&slots, "2026-10-20"), [(420, 1320)]);
    }

    #[test]
    fn helpers_free_slots_item_spilling_out_of_the_week() {
        // Sunday night into the next Monday: the next week sees it.
        let sunday_night = item("core-sleep/night", "2026-10-25", 23 * 60, 33 * 60);
        let c = ctx(vec![sunday_night]);
        let next = c.free_slots(w43().next());
        assert_eq!(day_slots(&next, "2026-10-26"), [(540, 1320)]);
        let this = c.free_slots(w43());
        assert_eq!(day_slots(&this, "2026-10-25"), [(420, 1320)]);
    }

    #[test]
    fn helpers_free_slots_options_window_and_minimum() {
        let c = ctx(vec![
            item("core/event", "2026-10-19", 600, 615),
            item("core/event", "2026-10-19", 625, 700),
        ]);
        let opts = window(9 * 60, 12 * 60, 30);
        let slots = c.free_slots_with([d("2026-10-19")], &opts);
        // 09:00-10:00 and 11:40-12:00 (20 min, dropped); 10:15-10:25 dropped.
        assert_eq!(spans(&slots), [("2026-10-19".to_string(), 540, 600)]);
        let opts = SlotOptions {
            min_minutes: 5,
            ..opts
        };
        let slots = c.free_slots_with([d("2026-10-19")], &opts);
        assert_eq!(
            day_slots(&slots, "2026-10-19"),
            [(540, 600), (615, 625), (700, 720)]
        );
    }

    #[test]
    fn helpers_free_slots_degenerate_windows_and_days() {
        let c = ctx(vec![]);
        let inverted = window(600, 500, 0);
        assert!(c.free_slots_with(w43().days(), &inverted).is_empty());
        let empty = window(600, 600, 0);
        assert!(c.free_slots_with(w43().days(), &empty).is_empty());
        assert!(c
            .free_slots_with(std::iter::empty(), &SlotOptions::default())
            .is_empty());
    }

    #[test]
    fn helpers_free_slots_fully_blocked_day_and_ordering() {
        let c = ctx(vec![
            item("core/event", "2026-10-21", 0, 1440),
            item("core/event", "2026-10-20", 600, 660),
        ]);
        // Days given out of order and repeated.
        let days = [
            d("2026-10-21"),
            d("2026-10-20"),
            d("2026-10-19"),
            d("2026-10-20"),
        ];
        let slots = c.free_slots_with(days, &SlotOptions::default());
        assert_eq!(
            spans(&slots),
            [
                ("2026-10-19".to_string(), 420, 1320),
                ("2026-10-20".to_string(), 420, 600),
                ("2026-10-20".to_string(), 660, 1320),
            ]
        );
    }

    #[test]
    fn helpers_free_slots_ignore_empty_and_inverted_spans() {
        let slots = ctx(vec![
            item("core/event", "2026-10-19", 600, 600),
            item("core/event", "2026-10-19", 700, 650),
        ])
        .free_slots(w43());
        assert_eq!(day_slots(&slots, "2026-10-19"), [(420, 1320)]);
    }

    #[test]
    fn helpers_free_slots_extreme_spans_do_not_panic() {
        let slots = ctx(vec![
            item("core/event", "2026-10-19", i32::MIN, i32::MAX),
            item("core/event", "9999-12-31", 0, 3000),
        ])
        .free_slots(w43());
        // Garbage in, no panic out: the huge span is cut off long before it
        // reaches the week, the other one is past the last supported date.
        assert_eq!(slots.len(), 7);
    }

    #[test]
    fn subtract_returns_the_gaps_of_a_window() {
        let w = Span::new(100, 200);
        assert_eq!(subtract(w, &mut []), [w]);
        let mut busy = [
            Span::new(150, 160),
            Span::new(100, 120),
            Span::new(110, 130),
        ];
        assert_eq!(
            subtract(w, &mut busy),
            [Span::new(130, 150), Span::new(160, 200)]
        );
        assert!(subtract(w, &mut [Span::new(0, 1440)]).is_empty());
    }
}
