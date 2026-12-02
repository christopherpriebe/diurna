//! The km the weekly-jump rule compares a week against.
//!
//! The planner sizes a week from a [`Reference`](crate::targets::Reference)
//! (`targets.rs`); the rule must measure against the same quantity, or
//! accepting the planner's own proposals would trip it. [`jump_reference`]
//! derives that quantity from the context and the planner's own
//! [`schedule`](crate::planner::schedule), reusing
//! [`targets::reachable`] for a week that is not over and
//! [`targets::skips_cutback`] for the cutback skip.

use diurna_sdk::prelude::*;

use crate::model::RUN_TYPE_ID;
use crate::planner::ScheduledWeek;
use crate::settings::Settings;
use crate::targets::{self, base_km};

/// How far back the jump rule looks for a week to compare against.
const LOOKBACK_WEEKS: i64 = 8;

/// What a week's planned km are compared against by the jump rule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct JumpReference {
    /// The km.
    pub km: f64,
    /// Whether the week is not over, so `km` is a plan, not logged km.
    pub in_progress: bool,
}

/// The km of `week` as the planner counts it: a completed week by its logged
/// km (its plan if nothing was logged), a week that is not over by what it
/// can still [reach](targets::reachable), counting the planner's placements
/// for it in `scheduled`.
fn week_level(ctx: &Context, scheduled: &[ScheduledWeek], week: Week) -> Option<JumpReference> {
    let (km, in_progress) = if week.end() < ctx.today {
        let totals = ctx.totals(RUN_TYPE_ID, "distance", week);
        (base_km(totals.actual, totals.plan), false)
    } else {
        let ghost_km = scheduled
            .iter()
            .find(|w| w.target.week == week)
            .map_or(0.0, |w| w.ghost_km);
        (targets::reachable(ctx, week, ghost_km), true)
    };
    (km > 0.0).then_some(JumpReference { km, in_progress })
}

/// The km the jump rule measures `week` against: the same base the planner
/// sizes it from. That is the week before it, except that a cutback week is
/// skipped in favour of the full week before that (like the planner), and an
/// empty week in favour of the nearest earlier one. `scheduled` is the
/// planner's [`schedule`](crate::planner::schedule) on the same context.
pub(crate) fn jump_reference(
    ctx: &Context,
    settings: &Settings,
    scheduled: &[ScheduledWeek],
    week: Week,
) -> Option<JumpReference> {
    let prev = week.prev();
    if targets::skips_cutback(prev, settings) {
        if let Some(full) = week_level(ctx, scheduled, prev.prev()) {
            return Some(full);
        }
    }
    week_level(ctx, scheduled, prev).or_else(|| {
        (2..=LOOKBACK_WEEKS)
            .map(|back| week.offset(-back))
            .filter(|w| !targets::skips_cutback(*w, settings))
            .find_map(|w| week_level(ctx, scheduled, w))
    })
}
