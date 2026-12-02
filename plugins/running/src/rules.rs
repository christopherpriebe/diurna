//! The two rules: hard runs on consecutive days, and a planned week that
//! jumps too far over the last logged one.

use std::collections::BTreeMap;

use diurna_sdk::prelude::*;

use crate::jump::jump_reference;
use crate::model::{distance, fmt_num, run_type, runs};
use crate::planner;
use crate::settings::Settings;

/// Largest planned increase over the last logged week, as a share.
const MAX_JUMP: f64 = 0.15;
/// Slack for float noise: exactly +15% is not over the limit.
const TOLERANCE: f64 = 1e-6;

/// Warnings for the runs of the context.
pub(crate) fn check(ctx: &Context) -> Vec<Warning> {
    let mut warnings = consecutive_hard_runs(ctx);
    warnings.extend(weekly_jump(ctx));
    warnings
}

/// A warning on every hard run that falls the day after another hard run.
fn consecutive_hard_runs(ctx: &Context) -> Vec<Warning> {
    let mut hard: Vec<_> = runs(ctx)
        .filter_map(|i| run_type(i).filter(|t| t.is_hard()).map(|t| (i, t)))
        .collect();
    hard.sort_by(|a, b| {
        (a.0.date, a.0.planned.start, &a.0.id).cmp(&(b.0.date, b.0.planned.start, &b.0.id))
    });
    let mut warnings = Vec::new();
    for (later, later_type) in &hard {
        let Some((_, earlier_type)) = hard
            .iter()
            .find(|(i, _)| i.date.days_until(later.date) == 1)
        else {
            continue;
        };
        warnings.push(Warning::item(
            &later.id,
            Severity::Warn,
            format!(
                "Hard runs on consecutive days: {} after {}.",
                later_type.name(),
                earlier_type.name()
            ),
        ));
    }
    warnings
}

/// What the runs of one week add up to.
#[derive(Default)]
struct WeekSum {
    plan: f64,
    actual: f64,
    /// The week's earliest run, where the warning goes.
    first: Option<(Date, Minutes, String)>,
}

/// A warning on the first run of a week (not yet over) whose planned km are
/// more than 15% above the reference the planner sizes it from (see
/// [`jump_reference`]), so accepting the planner's own proposals
/// stays quiet unless `weekly_increase` is itself above 15%.
fn weekly_jump(ctx: &Context) -> Vec<Warning> {
    let mut weeks: BTreeMap<Week, WeekSum> = BTreeMap::new();
    for run in runs(ctx) {
        let sum = weeks.entry(Week::containing(&run.date)).or_default();
        sum.plan += distance(run, Phase::Plan);
        sum.actual += distance(run, Phase::Actual);
        let key = (run.date, run.planned.start, run.id.clone());
        if sum.first.as_ref().is_none_or(|f| key < *f) {
            sum.first = Some(key);
        }
    }
    let settings = Settings::read(ctx);
    let scheduled = planner::schedule(&planner::history_view(ctx), &settings);
    let mut warnings = Vec::new();
    for (week, sum) in &weeks {
        if sum.plan <= 0.0 || week.end() < ctx.today {
            continue;
        }
        let Some(reference) = jump_reference(ctx, &settings, &scheduled, *week) else {
            continue;
        };
        let Some((_, _, id)) = &sum.first else {
            continue;
        };
        let what = if reference.in_progress {
            "the week before"
        } else {
            "the last logged week"
        };
        let reference = reference.km;
        if sum.plan > reference * (1.0 + MAX_JUMP) + TOLERANCE {
            warnings.push(Warning::item(
                id,
                Severity::Warn,
                format!(
                    "Week {} plans {} km, +{:.0}% over {what} ({} km).",
                    week.key(),
                    fmt_num(sum.plan),
                    (sum.plan / reference - 1.0) * 100.0,
                    fmt_num(reference)
                ),
            ));
        }
    }
    warnings
}
