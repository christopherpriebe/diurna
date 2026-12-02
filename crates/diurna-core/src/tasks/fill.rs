//! The fill: which todo goes into which open block.
//!
//! [`fill`] is a pure function. It knows nothing about stores, plugins or
//! screens: the caller turns todos into [`Unit`]s (with their *effective* due
//! date and priority already worked out) and open blocks into [`Target`]s
//! (with their capacity already worked out), and gets back a [`Fill`] with
//! the proposed [`Assignment`]s and the units it could not place.
//!
//! The store and the TypeScript demo run the same rules;
//! `crates/diurna-core/tests/fill_cases.json` holds the cases both check.
//!
//! Dates are calendar days ([`Date`]); every duration is in whole minutes, and
//! `start_min` counts minutes after local midnight.

use std::cmp::Reverse;
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::Priority;
use crate::Date;

/// How many days ahead of today blocks are considered, and so the horizon
/// that decides between [`Unplaced::NoSpaceBeforeDue`] and
/// [`Unplaced::NoSpace`]. The store builds targets for `today` through
/// `today + FILL_HORIZON_DAYS`.
pub const FILL_HORIZON_DAYS: i64 = 14;

/// One piece of work to place: an open leaf todo that has an estimate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit {
    /// Identifier of the todo, echoed in the output.
    pub id: String,
    /// Estimated minutes. Placed whole. Callers pass estimates within
    /// [`MIN_ESTIMATE_MIN`](super::MIN_ESTIMATE_MIN) to
    /// [`MAX_ESTIMATE_MIN`](super::MAX_ESTIMATE_MIN) (inclusive) and leave
    /// out todos without one; a zero estimate would fit anywhere, even a
    /// full block.
    pub estimate_min: u32,
    /// Effective due date: the earliest of its own and its ancestors'.
    pub due: Option<Date>,
    /// Effective priority.
    pub priority: Priority,
    /// Creation order, the last tie-breaker (lower first).
    pub position: i64,
}

/// One open block occurrence that can take work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    /// Identifier of the block occurrence, echoed in the output.
    pub item_id: String,
    /// The day of the occurrence.
    pub date: Date,
    /// Start of the occurrence in minutes after local midnight; orders blocks
    /// on the same day.
    pub start_min: u32,
    /// The occurrence's full remaining length in minutes (from `now` on, for
    /// a block in progress). Used to tell whether a unit could ever fit.
    pub remaining_min: u32,
    /// Minutes still free: `remaining_min` less the estimates of the work
    /// already linked to the occurrence.
    pub capacity_min: u32,
}

/// A proposal to put a unit into a target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    /// The [`Unit::id`].
    pub unit_id: String,
    /// The [`Target::item_id`].
    pub item_id: String,
    /// The [`Target::date`].
    pub date: Date,
    /// Minutes taken: the unit's estimate.
    pub minutes: u32,
    /// Whether the date is after the unit's due date.
    pub late: bool,
}

/// A block the user declined for a unit ("Not in this block"). It is never
/// offered for that unit on that date again.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Skip {
    /// The [`Unit::id`].
    pub unit_id: String,
    /// The [`Target::item_id`].
    pub item_id: String,
    /// The [`Target::date`]; a series has one item id for all its days.
    pub date: Date,
}

/// Why a unit was not placed. Checked in this order: [`Unplaced::TooBig`],
/// then [`Unplaced::NoSpaceBeforeDue`], then [`Unplaced::NoSpace`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unplaced {
    /// There are blocks, and the estimate is larger than the full remaining
    /// length of every one of them, so no block in the horizon could ever
    /// hold it. Never given when there are no blocks at all: with none, there
    /// is nothing the unit is too big for.
    TooBig,
    /// The unit has a due date within the horizon ([`FILL_HORIZON_DAYS`]
    /// from today, overdue included) and was not too big, so it is the lack
    /// of room that keeps it out. This includes having no blocks at all.
    NoSpaceBeforeDue,
    /// The unit was not too big and has no due date, or one beyond the
    /// horizon, and no block has room for it (or there are no blocks).
    NoSpace,
}

/// A unit that got no placement, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotPlaced {
    /// The [`Unit::id`].
    pub unit_id: String,
    /// The reason.
    pub reason: Unplaced,
}

/// The result of [`fill`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Fill {
    /// The proposed placements, in the order of rule 1 of [`fill`].
    pub assignments: Vec<Assignment>,
    /// The units that got no placement, each with its reason, in the order of rule 1
    /// of [`fill`].
    pub unplaced: Vec<NotPlaced>,
}

/// Proposes where to put `units` among `targets`.
///
/// - `units` are the todos to place; callers pass each todo once (a unit that
///   appears twice is placed twice).
/// - `targets` are the open blocks. They are taken in date, then start, then
///   id order; they are sorted here, so the caller need not.
/// - `skips` are the blocks the user declined, per unit and date.
/// - `today` decides what is overdue and where the horizon ends.
///
/// # Rules
///
/// 1. **Order.** Units are taken by due date (earliest first; an overdue unit
///    counts as due today, and a unit without a due date comes last), then by
///    priority (high first), then by `position`, and finally by id so that
///    the order is total.
/// 2. **Pass 1, on time.** Each unit in that order goes into the first target
///    that is not skipped for it, falls on or before the unit's due date (an
///    overdue unit may use today, competing as if due today; a unit without a
///    due date may use any day), and has `capacity_min` of at least the
///    unit's estimate. That target's capacity then drops by the estimate.
/// 3. **Pass 2, late.** A unit still unplaced that has a due date goes into
///    the first target *after* the due date that is not skipped and has
///    enough capacity. Pass 2 runs only after pass 1 has placed everything it
///    can, so on-time work gets space before late work, except that overdue
///    todos compete in pass 1 as if due today (and are flagged late).
/// 4. **Never split.** A unit is placed whole, with `minutes` equal to its
///    estimate, or not at all.
/// 5. **Late flag.** An [`Assignment`] is `late` when its date is after the
///    unit's real due date. That is every pass 2 placement, and also an
///    overdue unit placed in pass 1 (it was placed first, being the most
///    urgent, but it is still past due).
/// 6. **Unplaced reasons.** See [`Unplaced`].
///
/// Skips apply in both passes: a block the user said "not this one" to is
/// never offered for that unit again, late or not.
///
/// The result lists assignments, and unplaced units, in the order of rule 1.
/// The same input always gives the same output.
///
/// # Examples
///
/// ```
/// use diurna_core::tasks::{fill, Priority, Target, Unit};
/// use diurna_core::Date;
///
/// let today = Date::new(2026, 10, 20)?;
/// let units = [Unit {
///     id: "write".into(),
///     estimate_min: 45,
///     due: None,
///     priority: Priority::Normal,
///     position: 1,
/// }];
/// let targets = [Target {
///     item_id: "block-1".into(),
///     date: today,
///     start_min: 540,
///     remaining_min: 90,
///     capacity_min: 90,
/// }];
/// let result = fill(&units, &targets, &[], today);
/// assert_eq!(result.assignments.len(), 1);
/// assert_eq!(result.assignments[0].item_id, "block-1");
/// assert!(result.unplaced.is_empty());
/// # Ok::<(), diurna_core::CoreError>(())
/// ```
pub fn fill(units: &[Unit], targets: &[Target], skips: &[Skip], today: Date) -> Fill {
    let skipped: SkipSet = skips
        .iter()
        .map(|s| (s.unit_id.as_str(), s.item_id.as_str(), s.date))
        .collect();
    let mut order: Vec<&Unit> = units.iter().collect();
    order.sort_by(|a, b| urgency(a, today).cmp(&urgency(b, today)));

    let mut free: Vec<Target> = targets.to_vec();
    free.sort_by(|a, b| (a.date, a.start_min, &a.item_id).cmp(&(b.date, b.start_min, &b.item_id)));

    let mut placed: Vec<Option<Assignment>> = vec![None; order.len()];

    // Pass 1: on time. An overdue unit may use today (and later it is late).
    for (slot, unit) in placed.iter_mut().zip(&order) {
        let limit = unit.due.map(|due| due.max(today));
        *slot = place(unit, &mut free, &skipped, |date| {
            limit.is_none_or(|limit| date <= limit)
        });
    }

    // Pass 2: late, after the due date.
    for (slot, unit) in placed.iter_mut().zip(&order) {
        if slot.is_none() {
            if let Some(due) = unit.due {
                *slot = place(unit, &mut free, &skipped, |date| date > due);
            }
        }
    }

    let mut result = Fill::default();
    for (slot, unit) in placed.into_iter().zip(&order) {
        match slot {
            Some(assignment) => result.assignments.push(assignment),
            None => result.unplaced.push(NotPlaced {
                unit_id: unit.id.clone(),
                reason: reason(unit, targets, today),
            }),
        }
    }
    result
}

/// The [`Skip`]s as `(unit id, item id, date)` triples, for lookup while placing.
type SkipSet<'a> = HashSet<(&'a str, &'a str, Date)>;

/// The sort key of rule 1.
fn urgency(unit: &Unit, today: Date) -> (bool, Date, Reverse<Priority>, i64, &str) {
    (
        unit.due.is_none(),
        unit.due.map_or(today, |due| due.max(today)),
        Reverse(unit.priority),
        unit.position,
        &unit.id,
    )
}

/// Puts `unit` into the first target on a day `allowed` accepts that is not
/// skipped and has room, lowering its capacity.
fn place(
    unit: &Unit,
    free: &mut [Target],
    skipped: &SkipSet,
    allowed: impl Fn(Date) -> bool,
) -> Option<Assignment> {
    let target = free.iter_mut().find(|t| {
        allowed(t.date)
            && t.capacity_min >= unit.estimate_min
            && !skipped.contains(&(unit.id.as_str(), t.item_id.as_str(), t.date))
    })?;
    target.capacity_min -= unit.estimate_min;
    Some(Assignment {
        unit_id: unit.id.clone(),
        item_id: target.item_id.clone(),
        date: target.date,
        minutes: unit.estimate_min,
        late: unit.due.is_some_and(|due| target.date > due),
    })
}

/// Why `unit` could not be placed (rule 6).
fn reason(unit: &Unit, targets: &[Target], today: Date) -> Unplaced {
    if !targets.is_empty() && targets.iter().all(|t| unit.estimate_min > t.remaining_min) {
        return Unplaced::TooBig;
    }
    match unit.due {
        Some(due) if today.days_until(due) <= FILL_HORIZON_DAYS => Unplaced::NoSpaceBeforeDue,
        _ => Unplaced::NoSpace,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::new(year, month, day).expect("valid date")
    }

    /// A day of October 2026, the month of [`today`].
    fn day(d: u8) -> Date {
        date(2026, 10, d)
    }

    fn today() -> Date {
        day(20)
    }

    fn unit(id: &str, est: u32, due: Option<Date>, priority: Priority, position: i64) -> Unit {
        Unit {
            id: id.into(),
            estimate_min: est,
            due,
            priority,
            position,
        }
    }

    /// A unit of 30 minutes with the given due date and position.
    fn plain(id: &str, due: Option<Date>, position: i64) -> Unit {
        unit(id, 30, due, Priority::Normal, position)
    }

    fn block(id: &str, date: Date, start: u32, len: u32) -> Target {
        Target {
            item_id: id.into(),
            date,
            start_min: start,
            remaining_min: len,
            capacity_min: len,
        }
    }

    fn run(units: &[Unit], targets: &[Target]) -> Fill {
        fill(units, targets, &[], today())
    }

    fn not_placed(unit: &str, reason: Unplaced) -> NotPlaced {
        NotPlaced {
            unit_id: unit.into(),
            reason,
        }
    }

    fn skip(unit: &str, item: &str, date: Date) -> Skip {
        Skip {
            unit_id: unit.into(),
            item_id: item.into(),
            date,
        }
    }

    /// (unit, item, late) of each assignment.
    fn placements(f: &Fill) -> Vec<(&str, &str, bool)> {
        f.assignments
            .iter()
            .map(|a| (a.unit_id.as_str(), a.item_id.as_str(), a.late))
            .collect()
    }

    #[test]
    fn tasks_fill_orders_by_due_priority_position() {
        let units = [
            unit("none-high", 30, None, Priority::High, 0),
            unit("d22-low", 30, Some(day(22)), Priority::Low, 1),
            unit("d21-normal-b", 30, Some(day(21)), Priority::Normal, 5),
            unit("d21-normal-a", 30, Some(day(21)), Priority::Normal, 2),
            unit("d21-high", 30, Some(day(21)), Priority::High, 9),
        ];
        // One block per unit, big enough for one each, in time order.
        let targets: Vec<Target> = (0..5)
            .map(|i| block(&format!("b{i}"), day(20), 540 + i * 60, 30))
            .collect();
        let f = run(&units, &targets);
        let order: Vec<&str> = f.assignments.iter().map(|a| a.unit_id.as_str()).collect();
        assert_eq!(
            order,
            [
                "d21-high",
                "d21-normal-a",
                "d21-normal-b",
                "d22-low",
                "none-high"
            ]
        );
        // The earliest unit takes the earliest block.
        assert_eq!(f.assignments[0].item_id, "b0");
        assert_eq!(f.assignments[4].item_id, "b4");
    }

    #[test]
    fn tasks_fill_respects_capacity_and_never_splits() {
        let units = [
            plain("a", Some(day(25)), 0),
            plain("b", Some(day(25)), 1),
            plain("c", Some(day(25)), 2),
            unit("huge", 100, Some(day(25)), Priority::High, 3),
        ];
        let targets = [block("x", day(20), 540, 60), block("y", day(21), 540, 45)];
        let f = run(&units, &targets);
        // x takes a and b (60), y takes c (30 of 45), huge fits nowhere whole.
        assert_eq!(
            placements(&f),
            [("a", "x", false), ("b", "x", false), ("c", "y", false)]
        );
        assert!(f.assignments.iter().all(|a| a.minutes == 30));
        assert_eq!(f.unplaced, [not_placed("huge", Unplaced::TooBig)]);
    }

    #[test]
    fn tasks_fill_capacity_is_the_given_capacity_not_remaining() {
        // Work already linked is reflected in capacity_min.
        let mut taken = block("x", day(20), 540, 90);
        taken.capacity_min = 20;
        let f = run(
            &[plain("a", None, 0)],
            &[taken, block("y", day(21), 540, 90)],
        );
        assert_eq!(placements(&f), [("a", "y", false)]);
    }

    #[test]
    fn tasks_fill_sorts_targets_defensively() {
        let targets = [
            block("late", day(21), 540, 60),
            block("early", day(20), 600, 60),
        ];
        let f = run(&[plain("a", None, 0)], &targets);
        assert_eq!(placements(&f), [("a", "early", false)]);
    }

    #[test]
    fn tasks_fill_on_time_before_late() {
        // "late" is due the 20th and first in order, but there is no block on
        // or before the 20th with room. "ontime" is due the 22nd and fits the
        // block on the 21st. Pass 1 gives "ontime" that block before pass 2
        // looks at "late", so "late" cannot take it.
        let units = [
            unit("late", 30, Some(day(20)), Priority::High, 0),
            plain("ontime", Some(day(22)), 1),
        ];
        let f = run(&units, &[block("d21", day(21), 540, 30)]);
        assert_eq!(placements(&f), [("ontime", "d21", false)]);
        assert_eq!(f.unplaced, [not_placed("late", Unplaced::NoSpaceBeforeDue)]);

        // With room for both, the late unit goes after its due date, flagged.
        let targets = [
            block("d21", day(21), 540, 30),
            block("d23", day(23), 540, 30),
        ];
        let f = run(&units, &targets);
        assert_eq!(
            placements(&f),
            [("late", "d23", true), ("ontime", "d21", false)]
        );

        // Late work takes the first block after the due date with room.
        let targets = [
            block("d21", day(21), 540, 20),
            block("d22", day(22), 540, 90),
        ];
        let f = run(&[plain("late", Some(day(20)), 0)], &targets);
        assert_eq!(placements(&f), [("late", "d22", true)]);
    }

    #[test]
    fn tasks_fill_overdue_first() {
        // Overdue counts as today: it ties with a unit due today and goes
        // ahead of one due tomorrow, whatever their priorities.
        let units = [
            unit("tomorrow-high", 30, Some(day(21)), Priority::High, 0),
            unit("overdue-low", 30, Some(day(10)), Priority::Low, 1),
            unit("today-normal", 30, Some(day(20)), Priority::Normal, 2),
        ];
        let targets = [
            block("only", day(20), 540, 60),
            block("next", day(21), 540, 60),
        ];
        let f = run(&units, &targets);
        // today-normal outranks overdue-low by priority; both take "only";
        // tomorrow-high goes to "next". The overdue one is flagged late.
        assert_eq!(
            placements(&f),
            [
                ("today-normal", "only", false),
                ("overdue-low", "only", true),
                ("tomorrow-high", "next", false)
            ]
        );

        // With room for one on the 20th, overdue beats tomorrow's high.
        let targets = [
            block("only", day(20), 540, 30),
            block("next", day(21), 540, 60),
        ];
        let units = [
            unit("tomorrow-high", 30, Some(day(21)), Priority::High, 0),
            unit("overdue-low", 30, Some(day(10)), Priority::Low, 1),
        ];
        let f = run(&units, &targets);
        assert_eq!(
            placements(&f),
            [
                ("overdue-low", "only", true),
                ("tomorrow-high", "next", false)
            ]
        );
    }

    #[test]
    fn tasks_fill_skips() {
        let units = [plain("a", Some(day(25)), 0), plain("b", None, 1)];
        let targets = [block("x", day(20), 540, 60), block("y", day(21), 540, 60)];
        let skips = [skip("a", "x", day(20))];
        let f = fill(&units, &targets, &skips, today());
        // a moves to y; b is unaffected by a's skip and takes x.
        assert_eq!(placements(&f), [("a", "y", false), ("b", "x", false)]);

        // A skip for another date of the same item does not apply.
        let other_day = [skip("a", "x", day(22))];
        let f = fill(&units, &targets, &other_day, today());
        assert_eq!(placements(&f), [("a", "x", false), ("b", "x", false)]);

        // Skips hold in pass 2 as well: a late block that was declined is not offered.
        let late = [plain("a", Some(day(20)), 0)];
        let targets = [block("x", day(21), 540, 60), block("y", day(22), 540, 60)];
        let skips = [skip("a", "x", day(21))];
        let f = fill(&late, &targets, &skips, today());
        assert_eq!(placements(&f), [("a", "y", true)]);
    }

    /// Two 60-minute blocks, on the 20th and the 21st.
    fn two_blocks() -> [Target; 2] {
        [block("x", day(20), 540, 60), block("y", day(21), 540, 60)]
    }

    #[test]
    fn tasks_fill_unplaced_too_big() {
        // Bigger than every block's full length.
        let f = run(&[unit("big", 61, None, Priority::Normal, 0)], &two_blocks());
        assert_eq!(f.unplaced, [not_placed("big", Unplaced::TooBig)]);

        // Too big wins over no_space_before_due.
        let f = run(
            &[unit("big", 100, Some(day(21)), Priority::Normal, 0)],
            &two_blocks(),
        );
        assert_eq!(f.unplaced, [not_placed("big", Unplaced::TooBig)]);
    }

    #[test]
    fn tasks_fill_unplaced_no_space_before_due() {
        // Fits a block in principle, but capacity is used up; due within the horizon.
        let full = [
            unit("f1", 60, Some(day(21)), Priority::Normal, 0),
            unit("f2", 60, Some(day(21)), Priority::Normal, 1),
            unit("near", 30, Some(day(21)), Priority::Normal, 2),
        ];
        let f = run(&full, &two_blocks());
        assert_eq!(f.unplaced, [not_placed("near", Unplaced::NoSpaceBeforeDue)]);
    }

    #[test]
    fn tasks_fill_unplaced_horizon_edge() {
        // Due on the last day of the horizon is still within it; one day later is not.
        let in_horizon = date(2026, 11, 3); // today + 14
        let beyond = date(2026, 11, 4);
        let both = [
            unit("f1", 60, Some(day(21)), Priority::High, 0),
            unit("f2", 60, Some(day(21)), Priority::High, 1),
            unit("in", 30, Some(in_horizon), Priority::Normal, 2),
            unit("out", 30, Some(beyond), Priority::Normal, 3),
        ];
        let f = run(&both, &two_blocks());
        assert_eq!(
            f.unplaced,
            [
                not_placed("in", Unplaced::NoSpaceBeforeDue),
                not_placed("out", Unplaced::NoSpace)
            ]
        );
    }

    #[test]
    fn tasks_fill_unplaced_without_due_date_is_no_space() {
        let none = [
            unit("f1", 60, None, Priority::High, 0),
            unit("f2", 60, None, Priority::High, 1),
            plain("rest", None, 2),
        ];
        let f = run(&none, &two_blocks());
        assert_eq!(f.unplaced, [not_placed("rest", Unplaced::NoSpace)]);
    }

    #[test]
    fn tasks_fill_unplaced_without_targets_is_never_too_big() {
        // No targets at all is never TooBig; the due date decides.
        let f = run(&[plain("a", Some(day(21)), 0), plain("b", None, 1)], &[]);
        assert_eq!(
            f.unplaced,
            [
                not_placed("a", Unplaced::NoSpaceBeforeDue),
                not_placed("b", Unplaced::NoSpace)
            ]
        );
        assert!(f.assignments.is_empty());
    }

    #[test]
    fn tasks_fill_is_deterministic() {
        let units: Vec<Unit> = (0..12)
            .map(|i| {
                unit(
                    &format!("u{i}"),
                    15 + (i as u32 % 4) * 15,
                    if i % 3 == 0 {
                        None
                    } else {
                        Some(day(20 + (i as u8 % 5)))
                    },
                    [Priority::Low, Priority::Normal, Priority::High][i % 3],
                    (i % 4) as i64, // positions tie; ids break the tie
                )
            })
            .collect();
        let targets: Vec<Target> = (0..6)
            .map(|i| {
                block(
                    &format!("b{i}"),
                    day(20 + i as u8 / 2),
                    540 + (i as u32 % 2) * 120,
                    60,
                )
            })
            .collect();
        let first = run(&units, &targets);
        assert_eq!(run(&units, &targets), first);

        // Shuffling the input does not change the output.
        let mut rev_units = units.clone();
        rev_units.reverse();
        let mut rev_targets = targets.clone();
        rev_targets.reverse();
        assert_eq!(run(&rev_units, &rev_targets), first);
    }

    #[test]
    fn tasks_fill_nothing_to_do() {
        assert_eq!(run(&[], &[]), Fill::default());
        let f = run(&[], &[block("x", day(20), 540, 60)]);
        assert_eq!(f, Fill::default());
    }
}
