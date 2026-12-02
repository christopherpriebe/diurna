//! What a pass has to read: the dated, type-filtered ranges behind the plan
//! and check requests.
//!
//! Every requested context is a range of start dates plus, for plan contexts,
//! the item types the plugin asked for. The pass loads the *union* of these
//! so that overlapping contexts share one read; [`Wanted`] is one such range
//! and [`merge_ranges`] makes the union.

use diurna_core::CoreError;
use diurna_sdk::Date;

use super::{CheckRequest, ReaderRequest};

/// A range of start dates (inclusive), and which item types are wanted in it
/// (`None` for all).
#[derive(Clone, Copy)]
pub(super) struct Wanted<'a> {
    pub(super) from: Date,
    pub(super) to: Date,
    pub(super) types: Option<&'a [String]>,
}

impl Wanted<'_> {
    /// Whether something of `type_id` starting on `date` is in the range.
    pub(super) fn wants(&self, date: Date, type_id: &str) -> bool {
        date >= self.from
            && date <= self.to
            && self
                .types
                .is_none_or(|types| types.iter().any(|t| t == type_id))
    }
}

/// Everything a pass asks for, split by what it applies to.
pub(super) struct Windows<'a> {
    /// Ranges for real (stored) items.
    pub(super) items: Vec<Wanted<'a>>,
    /// Ranges for standing proposals.
    pub(super) proposals: Vec<Wanted<'a>>,
}

impl<'a> Windows<'a> {
    /// The ranges needed for `plans` and `check`, each starting one day
    /// early so that items running past midnight into the context's first
    /// day are loaded (see the `context` module docs).
    ///
    /// Only the ranges themselves are read, not the days between them: a
    /// visible window months away must not drag in everything in between.
    /// Proposals of the plan contexts start at yesterday rather than a day
    /// before the history, because only `today` onwards is ever planned.
    ///
    /// # Errors
    ///
    /// [`CoreError`] if a range reaches outside the supported dates.
    pub(super) fn new(
        today: Date,
        plans: &'a [ReaderRequest],
        summaries: &'a [ReaderRequest],
        check: Option<&'a CheckRequest>,
    ) -> Result<Self, CoreError> {
        let yesterday = today.add_days(-1)?;
        let mut windows = Windows {
            items: Vec::new(),
            proposals: Vec::new(),
        };
        let mut add_ranges = |ranges: &'a [super::Range]| -> Result<(), CoreError> {
            for r in ranges {
                windows.items.push(Wanted {
                    from: r.start.add_days(-1)?,
                    to: r.end,
                    types: r.types(),
                });
                windows.proposals.push(Wanted {
                    from: yesterday,
                    to: r.end,
                    types: r.types(),
                });
            }
            Ok(())
        };
        for p in plans.iter().chain(summaries) {
            add_ranges(&p.ranges)?;
        }
        if let Some(c) = check {
            // D41: the history request of every plugin, like its plan context.
            for p in &c.plugins {
                add_ranges(&p.ranges)?;
            }
            let wanted = Wanted {
                from: c.visible_from.add_days(-1)?,
                to: c.visible_to,
                types: None,
            };
            windows.items.push(wanted);
            windows.proposals.push(wanted);
        }
        Ok(windows)
    }
}

/// The ranges of `wanted` with those that overlap or touch merged, in date
/// order. Reading each merged range once yields every entry exactly once.
pub(super) fn merge_ranges(wanted: &[Wanted<'_>]) -> Vec<(Date, Date)> {
    let mut ranges: Vec<(Date, Date)> = wanted.iter().map(|w| (w.from, w.to)).collect();
    ranges.sort();
    let mut merged: Vec<(Date, Date)> = Vec::new();
    for (from, to) in ranges {
        match merged.last_mut() {
            Some((_, end)) if end.add_days(1).is_ok_and(|next| from <= next) => {
                *end = (*end).max(to);
            }
            _ => merged.push((from, to)),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(day: u8) -> Date {
        Date::new(2026, 10, day).unwrap()
    }

    fn range(from: u8, to: u8) -> Wanted<'static> {
        Wanted {
            from: d(from),
            to: d(to),
            types: None,
        }
    }

    #[test]
    fn overlapping_and_touching_ranges_merge_but_gaps_stay() {
        let merged = merge_ranges(&[range(20, 22), range(1, 5), range(3, 8), range(9, 10)]);
        assert_eq!(merged, [(d(1), d(10)), (d(20), d(22))]);
    }

    #[test]
    fn a_range_inside_another_does_not_shrink_it() {
        assert_eq!(merge_ranges(&[range(1, 10), range(2, 3)]), [(d(1), d(10))]);
    }

    #[test]
    fn wants_checks_dates_inclusively_and_types() {
        let types = vec!["a/x".to_owned()];
        let w = Wanted {
            from: d(2),
            to: d(4),
            types: Some(&types),
        };
        assert!(w.wants(d(2), "a/x") && w.wants(d(4), "a/x"));
        assert!(!w.wants(d(1), "a/x") && !w.wants(d(5), "a/x"));
        assert!(!w.wants(d(3), "a/y"));
        assert!(range(2, 4).wants(d(3), "anything"));
    }
}
