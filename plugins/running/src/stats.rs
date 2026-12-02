//! The stat lines: km in the view, done against planned, and the goal race.

use diurna_sdk::prelude::*;

use crate::model::{distance, fmt_num, runs};
use crate::planner;
use crate::settings::Settings;

/// Days from which the race countdown is shown in weeks.
const WEEKS_FROM: i64 = 14;

/// "Running, this week: 11.5 of 32 km" for the runs in `view`, plus the
/// countdown to a goal race that is still ahead.
///
/// For a view of exactly one week with no run accepted yet, the plan is what
/// the planner proposes for it; any other view counts the planned km of the
/// runs in it.
pub(crate) fn summarize(ctx: &Context, settings: &Settings, view: &View) -> Vec<Stat> {
    let (mut plan, mut actual, mut runs_in_view) = (0.0, 0.0, 0);
    for run in runs(ctx).filter(|r| view.contains(r.date)) {
        runs_in_view += 1;
        plan += distance(run, Phase::Plan);
        actual += distance(run, Phase::Actual);
    }
    let week = Week::containing(&view.start);
    let is_week =
        view.kind == ViewKind::Week && view.start == week.start() && view.end == week.end();
    let planned = if runs_in_view == 0 && is_week {
        planner::schedule(ctx, settings)
            .iter()
            .find(|w| w.target.week == week)
            .map_or(0.0, |w| w.target.km)
    } else {
        plan
    };
    let mut stats = vec![Stat::new(
        format!("Running, {}", view.phrase(ctx.today)),
        format!("{} of {} km", fmt_num(actual), fmt_num(planned)),
    )];
    if let Some(race) = settings.goal_race {
        let days = ctx.today.days_until(race);
        if days >= 0 {
            stats.push(Stat::new("Goal race", countdown(days)));
        }
    }
    stats
}

/// "today", "in 1 day", "in 9 days", "in 3w 6d".
fn countdown(days: i64) -> String {
    match days {
        0 => "today".to_owned(),
        1 => "in 1 day".to_owned(),
        d if d < WEEKS_FROM => format!("in {d} days"),
        d if d % 7 == 0 => format!("in {}w", d / 7),
        d => format!("in {}w {}d", d / 7, d % 7),
    }
}
