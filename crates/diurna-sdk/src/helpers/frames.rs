//! Comparing the spans of items that belong to different dates.
//!
//! Every span is relative to the midnight of its item's date, so two spans
//! can only be compared (with [`Span::overlap`]) once they share a frame. A
//! rule that asks "does this item cut into last night's sleep?" aligns the
//! night to the item's date first; when several such spans are added up they
//! are merged first so that no minute is counted twice.

use diurna_core::{Date, Minutes, Span, MINUTES_PER_DAY};

use crate::types::Item;

/// `span`, which is relative to the midnight of `from`, expressed relative to
/// the midnight of `to`. Saturates at the bounds of [`Minutes`].
fn into_frame(span: Span, from: Date, to: Date) -> Span {
    let days = to.days_until(from);
    let shift = days
        .saturating_mul(i64::from(MINUTES_PER_DAY))
        .clamp(i64::from(Minutes::MIN), i64::from(Minutes::MAX));
    span.shifted(shift as Minutes)
}

impl Item {
    /// The planned span of the item, expressed in minutes from the midnight of
    /// `date` instead of its own, so that it can be compared with spans of
    /// items on `date`.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// // The night of the 12th ends at 07:00 on the 13th.
    /// let date = Date::new(2026, 10, 12).unwrap();
    /// let night = Item::new("n", "core-sleep/night", "Sleep", date, Span::new(1380, 1860));
    /// let next_day = Date::new(2026, 10, 13).unwrap();
    /// assert_eq!(night.planned_in_frame_of(next_day), Span::new(-60, 420));
    /// // Seen from its own date, nothing changes.
    /// assert_eq!(night.planned_in_frame_of(date), night.planned);
    /// ```
    pub fn planned_in_frame_of(&self, date: Date) -> Span {
        into_frame(self.planned, self.date, date)
    }

    /// The span the item really took, expressed in minutes from the midnight
    /// of `date`: its logged actual, or its planned span while there is none.
    /// A rule about what time was spent (a night that was cut short or ran
    /// late) reads this rather than the plan.
    ///
    /// ```
    /// use diurna_sdk::prelude::*;
    ///
    /// let date = Date::new(2026, 10, 12).unwrap();
    /// let mut night = Item::new("n", "core-sleep/night", "Sleep", date, Span::new(1380, 1860));
    /// let next_day = Date::new(2026, 10, 13).unwrap();
    /// // Not logged yet: the plan.
    /// assert_eq!(night.actual_or_planned_in_frame_of(next_day), Span::new(-60, 420));
    /// // Went to bed at 02:00 and slept until 10:00.
    /// night.actual = Some(Span::new(1560, 2040));
    /// assert_eq!(night.actual_or_planned_in_frame_of(next_day), Span::new(120, 600));
    /// ```
    pub fn actual_or_planned_in_frame_of(&self, date: Date) -> Span {
        into_frame(self.actual.unwrap_or(self.planned), self.date, date)
    }

    /// Like [`planned_in_frame_of`](Item::planned_in_frame_of), for the
    /// `occupied` span (planned time plus attached time, and the actual).
    pub fn occupied_in_frame_of(&self, date: Date) -> Span {
        into_frame(self.occupied, self.date, date)
    }
}

/// The non-empty `spans` as sorted spans that neither overlap nor touch each
/// other. Spans that overlap or touch are joined into one.
///
/// All spans must be in the same frame (see [`Item::planned_in_frame_of`]).
///
/// ```
/// use diurna_sdk::{merge_spans, Span};
///
/// let merged = merge_spans([
///     Span::new(1400, 1860),
///     Span::new(1380, 1860),
///     Span::new(300, 300), // empty: dropped
///     Span::new(100, 200),
///     Span::new(200, 250), // touches the previous one: joined
/// ]);
/// assert_eq!(merged, [Span::new(100, 250), Span::new(1380, 1860)]);
/// ```
pub fn merge_spans(spans: impl IntoIterator<Item = Span>) -> Vec<Span> {
    let mut sorted: Vec<Span> = spans.into_iter().filter(|span| !span.is_empty()).collect();
    sorted.sort_by_key(|span| (span.start, span.end));
    let mut merged: Vec<Span> = Vec::new();
    for span in sorted {
        match merged.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            _ => merged.push(span),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::test_support::{d, item};

    #[test]
    fn frame_shifts_by_whole_days_in_both_directions() {
        let night = item("core-sleep/night", "2026-10-12", 1380, 1860);
        assert_eq!(
            night.planned_in_frame_of(d("2026-10-13")),
            Span::new(-60, 420)
        );
        assert_eq!(
            night.planned_in_frame_of(d("2026-10-11")),
            Span::new(2820, 3300)
        );
        assert_eq!(night.planned_in_frame_of(d("2026-10-12")), night.planned);
    }

    #[test]
    fn frame_of_occupied_uses_the_occupied_span() {
        let mut run = item("running/run", "2026-10-13", 450, 510);
        run.occupied = Span::new(405, 510);
        assert_eq!(
            run.occupied_in_frame_of(d("2026-10-12")),
            Span::new(1845, 1950)
        );
        assert_eq!(
            run.planned_in_frame_of(d("2026-10-12")),
            Span::new(1890, 1950)
        );
    }

    #[test]
    fn frame_saturates_instead_of_overflowing() {
        let far = item("x/y", "9999-12-31", 0, 60);
        let shifted = far.planned_in_frame_of(d("2000-01-01"));
        assert_eq!(shifted.end, Minutes::MAX);
    }

    #[test]
    fn merge_sorts_joins_overlapping_and_touching_spans_and_drops_empty_ones() {
        assert!(merge_spans([]).is_empty());
        assert_eq!(
            merge_spans([Span::new(10, 20), Span::new(30, 40)]),
            [Span::new(10, 20), Span::new(30, 40)]
        );
        assert_eq!(
            merge_spans([Span::new(30, 40), Span::new(10, 30), Span::new(35, 36)]),
            [Span::new(10, 40)]
        );
        assert!(merge_spans([Span::new(5, 5), Span::new(9, 3)]).is_empty());
    }
}
