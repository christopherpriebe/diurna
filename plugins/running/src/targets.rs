//! How many km each planned week gets: the sizing rule.
//!
//! A week is sized from a [`Reference`], what the planner knows about the week
//! before it: last week's logged km for the current week, and for the next
//! week what the current week can still [reach](reachable). [`target`] turns
//! a reference into the week's km and the reason shown on its proposals. How
//! those km divide into runs is `split.rs`; the weekly-jump rule measures
//! against the same quantities (`jump.rs`).

use diurna_sdk::prelude::*;

use crate::model::{distance, floor1, fmt_num, is_logged, round1, runs, RUN_TYPE_ID};
use crate::settings::Settings;

/// Share of the plan the actual km must reach for the week to grow.
const REACHED: f64 = 0.90;
/// Highest average effort that still allows growth.
const CALM_EFFORT: f64 = 7.0;
/// Share of the km a cutback week drops.
const CUTBACK: f64 = 0.20;

/// What the planner knows about the week before the one it sizes.
#[derive(Debug, Clone)]
pub(crate) struct Reference {
    /// How the reason names the week: "Last week" or "This week".
    label: &'static str,
    /// Planned km.
    plan: f64,
    /// Logged km.
    actual: f64,
    /// Average logged effort, if any run has one.
    effort: Option<f64>,
    /// The week is not over: `plan` is what it is assumed to reach.
    projected: bool,
}

impl Reference {
    /// A finished (or logged) week from the items, or `None` when it has
    /// neither plan nor logged km.
    pub(crate) fn logged(ctx: &Context, label: &'static str, week: Week) -> Option<Reference> {
        let totals = ctx.totals(RUN_TYPE_ID, "distance", week);
        (totals.plan > 0.0 || totals.actual > 0.0).then(|| Reference {
            label,
            plan: totals.plan,
            actual: totals.actual,
            effort: ctx.average(RUN_TYPE_ID, "effort", week),
            projected: false,
        })
    }

    /// The current week as far as it can still go: `km` is what it will
    /// have reached (see [`reachable`]), assumed to be on plan.
    pub(crate) fn projected(km: f64, effort: Option<f64>) -> Reference {
        Reference {
            label: "This week",
            plan: km,
            actual: km,
            effort,
            projected: true,
        }
    }

    /// This reference under another name, for the week after a cutback.
    pub(crate) fn relabelled(&self, label: &'static str) -> Reference {
        Reference {
            label,
            ..self.clone()
        }
    }
}

/// The km planned for one week and why.
#[derive(Debug, Clone)]
pub(crate) struct WeekTarget {
    /// The week.
    pub week: Week,
    /// Planned km, to a tenth.
    pub km: f64,
    /// Shown on each proposal of the week.
    pub reason: String,
}

/// Whether `week` is a cutback week under the settings.
pub(crate) fn is_cutback(week: Week, settings: &Settings) -> bool {
    settings.cutback_every > 0 && u32::from(week.number()) % settings.cutback_every == 0
}

/// Whether `week` is a cutback week that sizing looks past, to the full week
/// before it. With a cutback every week (N = 1) there is no full week to look
/// to, so nothing is skipped. The planner and the jump rule both ask this, so
/// they cannot disagree.
pub(crate) fn skips_cutback(week: Week, settings: &Settings) -> bool {
    is_cutback(week, settings) && settings.cutback_every > 1
}

/// What the current week is sized from: last week, or, when last week was a
/// cutback week, the full week before it (its km say little about fitness).
pub(crate) fn last_reference(
    ctx: &Context,
    settings: &Settings,
    current: Week,
) -> Option<Reference> {
    let last = current.prev();
    if skips_cutback(last, settings) {
        if let Some(full) = Reference::logged(ctx, "Last full week", last.prev()) {
            return Some(full);
        }
    }
    Reference::logged(ctx, "Last week", last)
}

/// The km a week is sized from: what was logged, or the plan when nothing was.
pub(crate) fn base_km(actual: f64, plan: f64) -> f64 {
    if actual > 0.0 {
        actual
    } else {
        plan
    }
}

/// What the week after `current` is sized from, given what the current week
/// was sized from (`last`, `None` when it was not planned) and `ghost_km`, the
/// km of the proposals placed for the current week.
///
/// - After a cutback week the next week resumes from `last`, the base of the
///   cutback week.
/// - Otherwise the current week is projected: it is assumed to reach the km it
///   [can still reach](reachable), at its logged (or else last week's) effort.
/// - Without a plan for the current week, only what it has logged counts.
pub(crate) fn next_reference(
    ctx: &Context,
    settings: &Settings,
    current: Week,
    last: Option<&Reference>,
    ghost_km: f64,
) -> Option<Reference> {
    match last {
        Some(base) if skips_cutback(current, settings) => {
            Some(base.relabelled("Before the cutback week"))
        }
        Some(last) => {
            let effort = ctx.average(RUN_TYPE_ID, "effort", current).or(last.effort);
            Some(Reference::projected(
                reachable(ctx, current, ghost_km),
                effort,
            ))
        }
        None => Reference::logged(ctx, "This week", current),
    }
}

/// Sizes `week` from `reference`. The base is the km logged in the reference
/// week; a good week (at least 90% of its plan at an average effort of 7 or
/// less) grows it by the increase, any other holds it. Without logged km the
/// plan is held. A cutback week is 80% of the base.
pub(crate) fn target(week: Week, reference: &Reference, settings: &Settings) -> WeekTarget {
    let logged = reference.actual > 0.0;
    let base = base_km(reference.actual, reference.plan);
    let reached = reference.plan <= 0.0 || reference.actual >= REACHED * reference.plan - 1e-9;
    let calm = reference.effort.is_none_or(|e| e <= CALM_EFFORT);
    let (km, verdict) = if is_cutback(week, settings) {
        (
            base * (1.0 - CUTBACK),
            format!("cutback week, -{}%", fmt_num(CUTBACK * 100.0)),
        )
    } else if logged && reached && calm {
        (
            // Down, so that +15% never rounds over the jump rule's limit.
            floor1(base * (1.0 + settings.increase / 100.0)),
            format!("+{}%", fmt_num(settings.increase)),
        )
    } else {
        (base, "hold".to_owned())
    };
    let seen = match (reference.projected, reference.plan > 0.0) {
        (true, _) => format!("{} {} km planned", reference.label, fmt_num(reference.plan)),
        (false, true) => format!(
            "{} {} of {} km",
            reference.label,
            fmt_num(reference.actual),
            fmt_num(reference.plan)
        ),
        (false, false) => format!("{} {} km", reference.label, fmt_num(reference.actual)),
    };
    let effort = reference
        .effort
        .map_or(String::new(), |e| format!(", effort {}", fmt_num(e)));
    WeekTarget {
        week,
        km: round1(km),
        reason: format!("{seen}{effort}: {verdict}."),
    }
}

/// What `week` can still reach: the km logged so far, plus the plan of the
/// accepted runs still to come (today on) that are not logged, plus
/// `ghost_km`, the km of the week's proposals not accepted (the planner's own
/// placements, see [`crate::planner`]). The projected next week is sized from
/// this, and the jump rule measures against it, so both agree.
pub(crate) fn reachable(ctx: &Context, week: Week, ghost_km: f64) -> f64 {
    let items: f64 = runs(ctx)
        .filter(|r| week.contains(&r.date))
        .map(|r| {
            if is_logged(r) {
                distance(r, Phase::Actual)
            } else if r.date >= ctx.today {
                distance(r, Phase::Plan)
            } else {
                0.0
            }
        })
        .sum();
    items + ghost_km
}
