//! Time spans measured in minutes from local midnight.
//!
//! Every time in Diurna is a [`Minutes`] count relative to the midnight that
//! starts the owning item's date. That keeps the model free of time zones and
//! daylight-saving shifts, and lets one item cross midnight without a second
//! date: a sleep from 23:30 to 07:00 is `1410..1860`, and a span that began
//! the evening before has a negative start. [`Span`] is the half-open range
//! over these values; [`Span::overlap`] answers "how much of this fits in
//! that" and [`Span::split_days`] cuts a span at midnights so each day can
//! draw its own piece.

use serde::{Deserialize, Serialize};

/// Minutes from local midnight of an item's date. May exceed
/// [`MINUTES_PER_DAY`] or be negative for spans that cross midnight. Matches
/// the WIT `minutes` type (`s32`).
pub type Minutes = i32;

/// Minutes in a (civil) day.
pub const MINUTES_PER_DAY: Minutes = 1440;

/// The longest planned duration, in minutes: one day.
pub const MAX_DUR_MIN: Minutes = MINUTES_PER_DAY;

/// The latest planned start, in minutes from midnight of the item's date.
///
/// A start may lie in the next day's frame (a night that begins at 00:30 is
/// filed under the evening before, as `1470`), but an occurrence is drawn on
/// its own date and the day after only, so a start on the second day after
/// (2880 and later) would never be seen.
pub const MAX_START_MIN: Minutes = 2 * MINUTES_PER_DAY - 1;

/// The latest end of a planned span, in minutes from midnight of the item's
/// date: the end of the next day. An occurrence is drawn on its own date and
/// the day after, so a span that reaches further would lose its tail; that is
/// why the limit is on `start + duration`, not only on each.
pub const MAX_END_MIN: Minutes = 2 * MINUTES_PER_DAY;

/// Upper bound on the number of pieces [`Span::split_days`] returns.
pub const MAX_SPLIT_DAYS: usize = 366;

/// A half-open time range `[start, end)` in [`Minutes`] relative to an
/// item's date.
///
/// A sleep from 23:30 to 07:00 the next day is `Span { start: 1410, end: 1860 }`;
/// one that began the evening before the item's date has a negative start.
/// The type does not enforce `start <= end`: an inverted span is treated as
/// empty by [`Span::duration`] and [`Span::overlap`], and [`Span::is_valid`]
/// tells the two apart. All arithmetic saturates rather than overflowing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Span {
    /// Start, in minutes from local midnight.
    pub start: Minutes,
    /// End, in minutes from local midnight.
    pub end: Minutes,
}

impl Span {
    /// Builds a span from explicit start and end.
    pub const fn new(start: Minutes, end: Minutes) -> Self {
        Span { start, end }
    }

    /// Builds a span from a start and a duration in minutes. The end
    /// saturates at the bounds of [`Minutes`].
    pub const fn from_duration(start: Minutes, duration: Minutes) -> Self {
        Span {
            start,
            end: start.saturating_add(duration),
        }
    }

    /// Whether this span can be stored as a planned span: it starts between
    /// `0` and [`MAX_START_MIN`], is at most [`MAX_DUR_MIN`] long and ends by
    /// [`MAX_END_MIN`], so the whole of it is drawn.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Span;
    ///
    /// assert!(Span::new(1500, 2880).is_plannable());
    /// assert!(!Span::new(1500, 2940).is_plannable());
    /// assert!(!Span::new(-30, 0).is_plannable());
    /// ```
    pub const fn is_plannable(&self) -> bool {
        self.start >= 0
            && self.start <= MAX_START_MIN
            && self.end >= self.start
            && self.end.saturating_sub(self.start) <= MAX_DUR_MIN
            && self.end <= MAX_END_MIN
    }

    /// Length in minutes; zero for inverted spans, saturating at `i32::MAX`.
    pub const fn duration(&self) -> Minutes {
        if self.end > self.start {
            self.end.saturating_sub(self.start)
        } else {
            0
        }
    }

    /// True if the span covers no time.
    pub const fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    /// True if the span is non-inverted (`end >= start`).
    pub const fn is_valid(&self) -> bool {
        self.end >= self.start
    }

    /// True if the span reaches outside `[0, 1440]` of its own date.
    pub const fn crosses_midnight(&self) -> bool {
        !self.is_empty() && (self.start < 0 || self.end > MINUTES_PER_DAY)
    }

    /// Minutes shared with `other` (zero when disjoint or merely touching).
    /// Port of the prototype's `overlap(a, b, c, d)`.
    ///
    /// Both spans must be relative to the same date; shift one with
    /// [`Span::shifted`] to compare items on different days.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Span;
    ///
    /// let work = Span::new(540, 1020);
    /// assert_eq!(work.overlap(&Span::new(1000, 1100)), 20);
    /// // Touching spans share no minute.
    /// assert_eq!(work.overlap(&Span::new(1020, 1100)), 0);
    /// assert!(work.overlaps(&Span::new(0, 541)));
    ///
    /// // A sleep that crosses midnight, against a 06:00-07:00 run the next
    /// // day (shifted by one day to share the sleep's frame of reference).
    /// let sleep = Span::new(1410, 1860);
    /// let run = Span::new(360, 420).shifted(1440);
    /// assert_eq!(sleep.overlap(&run), 60);
    /// ```
    pub const fn overlap(&self, other: &Span) -> Minutes {
        let lo = if self.start > other.start {
            self.start
        } else {
            other.start
        };
        let hi = if self.end < other.end {
            self.end
        } else {
            other.end
        };
        if hi > lo {
            hi.saturating_sub(lo)
        } else {
            0
        }
    }

    /// True if the two spans share at least one minute.
    pub const fn overlaps(&self, other: &Span) -> bool {
        self.overlap(other) > 0
    }

    /// The span moved by `minutes` (use multiples of [`MINUTES_PER_DAY`] to
    /// change day). Each end saturates at the bounds of [`Minutes`].
    pub const fn shifted(&self, minutes: Minutes) -> Span {
        Span {
            start: self.start.saturating_add(minutes),
            end: self.end.saturating_add(minutes),
        }
    }

    /// Splits the span at midnights into per-day pieces.
    ///
    /// Each entry is `(day_offset, piece)` where `day_offset` is days relative
    /// to the item's date and `piece` is in minutes from that day's midnight,
    /// within `[0, 1440]`. Empty spans yield no pieces.
    ///
    /// At most [`MAX_SPLIT_DAYS`] pieces are returned, so untrusted spans
    /// cannot force huge allocations; longer spans are truncated to their
    /// first `MAX_SPLIT_DAYS` days.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_core::Span;
    ///
    /// // 23:30 to 07:00 the next morning.
    /// let sleep = Span::new(1410, 1860);
    /// assert_eq!(
    ///     sleep.split_days(),
    ///     vec![(0, Span::new(1410, 1440)), (1, Span::new(0, 420))],
    /// );
    ///
    /// // A span that began the evening before its date has a negative start.
    /// let early = Span::new(-90, 360);
    /// assert_eq!(
    ///     early.split_days(),
    ///     vec![(-1, Span::new(1350, 1440)), (0, Span::new(0, 360))],
    /// );
    ///
    /// assert!(Span::new(50, 50).split_days().is_empty());
    /// ```
    pub fn split_days(&self) -> Vec<(i32, Span)> {
        if self.is_empty() {
            return Vec::new();
        }
        let day = i64::from(MINUTES_PER_DAY);
        let (start, end) = (i64::from(self.start), i64::from(self.end));
        let first = start.div_euclid(day);
        let last = (end - 1)
            .div_euclid(day)
            .min(first + MAX_SPLIT_DAYS as i64 - 1);
        (first..=last)
            .map(|d| {
                let base = d * day;
                // Both values are within [0, 1440], and `d` is within i32
                // because it is a minute count divided by 1440.
                let piece = Span::new(
                    (start.max(base) - base) as i32,
                    (end.min(base + day) - base) as i32,
                );
                (d as i32, piece)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_duration() {
        assert_eq!(Span::new(420, 470).duration(), 50);
        assert_eq!(Span::new(100, 100).duration(), 0);
        assert_eq!(Span::new(200, 100).duration(), 0);
        assert_eq!(Span::from_duration(60, 30), Span::new(60, 90));
    }

    #[test]
    fn span_overlap_matches_prototype() {
        let a = Span::new(60, 120);
        assert_eq!(a.overlap(&Span::new(90, 200)), 30);
        assert_eq!(a.overlap(&Span::new(0, 500)), 60);
        assert_eq!(a.overlap(&Span::new(70, 80)), 10);
        assert_eq!(a.overlap(&Span::new(120, 180)), 0);
        assert_eq!(a.overlap(&Span::new(300, 400)), 0);
        assert_eq!(
            a.overlap(&Span::new(90, 200)),
            Span::new(90, 200).overlap(&a)
        );
        assert!(a.overlaps(&Span::new(119, 130)));
        assert!(!a.overlaps(&Span::new(120, 130)));
    }

    #[test]
    fn span_midnight_crossing_sleep() {
        let sleep = Span::new(1410, 1860);
        assert_eq!(sleep.duration(), 450);
        assert!(sleep.crosses_midnight());
        assert!(!Span::new(420, 470).crosses_midnight());
        // A 06:00-07:00 item on the next day's own date sees the tail of it.
        let next_morning = Span::new(360, 420).shifted(MINUTES_PER_DAY);
        assert_eq!(sleep.overlap(&next_morning), 60);
        assert_eq!(
            sleep.split_days(),
            vec![(0, Span::new(1410, 1440)), (1, Span::new(0, 420))]
        );
    }

    #[test]
    fn span_crosses_midnight_is_exclusive_at_the_day_end() {
        // Ending exactly at midnight stays inside the day.
        assert!(!Span::new(1380, 1440).crosses_midnight());
        assert!(!Span::new(0, 1440).crosses_midnight());
        assert!(Span::new(1380, 1441).crosses_midnight());
    }

    #[test]
    fn span_is_plannable_bounds_start_duration_and_order() {
        // The start may be 2879 but not 2880, even for an empty span.
        assert!(Span::new(2879, 2880).is_plannable());
        assert!(!Span::new(2880, 2880).is_plannable());
        // One minute over the longest duration.
        assert!(Span::new(0, 1440).is_plannable());
        assert!(!Span::new(0, 1441).is_plannable());
        // An inverted span is never plannable.
        assert!(!Span::new(20, 10).is_plannable());
    }

    #[test]
    fn span_negative_start() {
        let s = Span::new(-90, 360);
        assert!(s.crosses_midnight());
        assert_eq!(s.duration(), 450);
        assert_eq!(
            s.split_days(),
            vec![(-1, Span::new(1350, 1440)), (0, Span::new(0, 360))]
        );
    }

    #[test]
    fn span_split_days_edges() {
        assert_eq!(
            Span::new(60, 120).split_days(),
            vec![(0, Span::new(60, 120))]
        );
        // Ending exactly at midnight does not spill into the next day.
        assert_eq!(
            Span::new(1380, 1440).split_days(),
            vec![(0, Span::new(1380, 1440))]
        );
        assert!(Span::new(50, 50).split_days().is_empty());
        assert_eq!(
            Span::new(1440, 1500).split_days(),
            vec![(1, Span::new(0, 60))]
        );
        assert_eq!(Span::new(1380, 2940).split_days().len(), 3);
    }

    #[test]
    fn span_shift_and_validity() {
        assert_eq!(Span::new(10, 20).shifted(-30), Span::new(-20, -10));
        assert!(Span::new(10, 10).is_valid());
        assert!(!Span::new(20, 10).is_valid());
        assert!(Span::new(20, 10).is_empty());
    }

    #[test]
    fn span_extreme_values() {
        let full = Span::new(i32::MIN, i32::MAX);
        assert_eq!(full.duration(), i32::MAX);
        assert_eq!(Span::from_duration(i32::MAX, i32::MAX).end, i32::MAX);
        assert_eq!(Span::from_duration(i32::MIN, -5).end, i32::MIN);
        assert_eq!(full.overlap(&full), i32::MAX);
        assert_eq!(full.overlap(&Span::new(0, 10)), 10);
        assert!(full.overlaps(&Span::new(i32::MAX - 1, i32::MAX)));
        assert_eq!(Span::new(0, i32::MAX).shifted(1), Span::new(1, i32::MAX));
        assert_eq!(Span::new(i32::MIN, 0).shifted(-1), Span::new(i32::MIN, -1));
        assert_eq!(full.shifted(i32::MAX), Span::new(-1, i32::MAX));
        assert!(full.crosses_midnight());
    }

    #[test]
    fn span_split_days_is_bounded() {
        let pieces = Span::new(-2_000_000_000, 2_000_000_000).split_days();
        assert_eq!(pieces.len(), MAX_SPLIT_DAYS);
        let first = pieces[0].0;
        assert_eq!(first, (-2_000_000_000i32).div_euclid(MINUTES_PER_DAY));
        assert_eq!(
            pieces[0].1,
            Span::new(-2_000_000_000 - first * MINUTES_PER_DAY, MINUTES_PER_DAY)
        );
        for (i, (day, piece)) in pieces.iter().enumerate() {
            assert_eq!(*day, first + i as i32);
            assert!(piece.start >= 0 && piece.end <= MINUTES_PER_DAY);
        }
        // Extremes must not overflow.
        assert_eq!(
            Span::new(i32::MIN, i32::MAX).split_days().len(),
            MAX_SPLIT_DAYS
        );
        let tail = Span::new(i32::MAX - 10, i32::MAX).split_days();
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].1.duration(), 10);
        // Spans within the cap are not truncated.
        assert_eq!(Span::new(0, 1440 * 5).split_days().len(), 5);
    }

    #[test]
    fn span_serde_matches_wit_record() {
        let json = serde_json::to_string(&Span::new(1410, 1860)).unwrap();
        assert_eq!(json, r#"{"start":1410,"end":1860}"#);
    }
}
