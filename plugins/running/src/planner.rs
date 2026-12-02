//! The planner proper: sizes the weeks, splits them into runs and places the
//! runs, producing the proposals.
//!
//! The sizing rule is in `targets.rs`, the split into runs in `split.rs` and
//! the placement in `place.rs`; this module drives them. [`schedule`] is
//! shared with the rules and stats so that all three agree on what the
//! planner would propose for a context.

use diurna_sdk::builtin::{BLOCK_TYPE_ID, EVENT_TYPE_ID, SLEEP_NIGHT_TYPE_ID};
use diurna_sdk::prelude::*;

use crate::model::{average_pace, round1, RunType, RUN_TYPE_ID};
use crate::place::{Moved, Placer, Wanted, MAX_RUN_MINUTES};
use crate::settings::{Settings, DAY_LABELS};
use crate::split::{split_week, PlannedRun};
use crate::targets::{self, WeekTarget};

/// Shortest run the planner proposes, in minutes.
const MIN_RUN_MINUTES: i32 = 10;
/// How many days before today the plugin asks to see items.
pub(crate) const DAYS_BACK: u32 = 28;
/// How many days after today the plugin asks to see items.
pub(crate) const DAYS_AHEAD: u32 = 14;

/// The types the plugin asks to see.
pub(crate) const HISTORY_TYPES: [&str; 4] = [
    RUN_TYPE_ID,
    SLEEP_NIGHT_TYPE_ID,
    EVENT_TYPE_ID,
    BLOCK_TYPE_ID,
];

/// One planned week: its target and the runs placed for it.
#[derive(Debug, Clone)]
pub(crate) struct ScheduledWeek {
    /// The week's size and reason.
    pub target: WeekTarget,
    /// The proposals placed for it (runs that are already accepted, or that
    /// have no room, are not among them).
    pub runs: Vec<Proposal>,
    /// Their km in total.
    pub ghost_km: f64,
}

/// The context as the planner sees it from the host: only the items of the
/// types and days of its history request. A check context carries more (the
/// whole visible window), and free time must be judged on the same items as
/// when planning.
pub(crate) fn history_view(ctx: &Context) -> Context {
    let from = ctx
        .today
        .add_days(-i64::from(DAYS_BACK))
        .unwrap_or(ctx.today);
    let to = ctx
        .today
        .add_days(i64::from(DAYS_AHEAD))
        .unwrap_or(ctx.today);
    let mut view = ctx.clone();
    // A Day view's window ends tomorrow, but the planner places up to the end
    // of its history range.
    view.horizon_end = to;
    view.items
        .retain(|i| HISTORY_TYPES.contains(&i.type_id.as_str()) && i.date >= from && i.date <= to);
    view
}

/// The weeks the planner plans for `ctx`: the current week (from today on,
/// sized from last week) and the next (sized from what the current week can
/// still reach, see [`targets::next_reference`]).
pub(crate) fn schedule(ctx: &Context, settings: &Settings) -> Vec<ScheduledWeek> {
    let current = Week::containing(&ctx.today);
    let mut planner = WeekPlanner::new(ctx, settings);
    let mut weeks = Vec::new();

    let last = targets::last_reference(ctx, settings, current);
    let mut current_ghost_km = 0.0;
    if let Some(last) = &last {
        let week = planner.place_week(targets::target(current, last, settings));
        current_ghost_km = week.ghost_km;
        weeks.push(week);
    }
    let next = targets::next_reference(ctx, settings, current, last.as_ref(), current_ghost_km);
    if let Some(reference) = next {
        let target = targets::target(current.next(), &reference, settings);
        weeks.push(planner.place_week(target));
    }
    weeks
}

/// Turns week targets into proposals, placing the runs one after another so
/// that each sees the days the earlier ones took.
struct WeekPlanner<'a> {
    settings: &'a Settings,
    /// Average pace of the logged runs, in seconds per km.
    pace: u32,
    /// Keys of the proposals already accepted (the `source` of the items).
    accepted: Vec<&'a str>,
    placer: Placer<'a>,
}

impl<'a> WeekPlanner<'a> {
    fn new(ctx: &'a Context, settings: &'a Settings) -> Self {
        WeekPlanner {
            settings,
            pace: average_pace(ctx),
            accepted: ctx
                .items
                .iter()
                .filter_map(|i| i.source.as_deref())
                .collect(),
            placer: Placer::new(ctx),
        }
    }

    /// Splits `target` into runs and places them.
    fn place_week(&mut self, target: WeekTarget) -> ScheduledWeek {
        let planned = split_week(target.week, target.km, self.settings);
        let mut reserved = [false; 7];
        for run in &planned {
            reserved[run.day] = true;
        }
        self.placer.start_week(target.week, reserved);
        let mut runs = Vec::new();
        let mut ghost_km = 0.0;
        for (run, name) in planned.iter().zip(key_names(&planned)) {
            let key = format!("run:{}:{name}", target.week.key());
            // An accepted run is an item now, and counts as one.
            if self.accepted.contains(&key.as_str()) {
                continue;
            }
            if let Some(proposal) = self.propose(&target, run, key) {
                ghost_km += run.km;
                runs.push(proposal);
            }
        }
        ScheduledWeek {
            target,
            runs,
            ghost_km,
        }
    }

    /// The proposal for `run` of the week of `target`, or `None` when it
    /// cannot fit a day or no day has room.
    fn propose(&mut self, target: &WeekTarget, run: &PlannedRun, key: String) -> Option<Proposal> {
        let settings = self.settings;
        let run_pace = (f64::from(self.pace) * run.kind.pace_factor()).round();
        let minutes = (run.km * run_pace / 60.0)
            .round()
            .max(f64::from(MIN_RUN_MINUTES));
        let len = minutes + f64::from(settings.warmup + settings.cooldown);
        // A run that cannot fit a day is left out.
        if !len.is_finite() || len > f64::from(MAX_RUN_MINUTES) {
            return None;
        }
        let placed = self.placer.place(&Wanted {
            day: run.day,
            len: len as i32,
            hard: run.kind.is_hard(),
        })?;
        let start = placed.start + settings.warmup;
        let from = DAY_LABELS[run.day];
        let mut reason = target.reason.clone();
        match placed.moved {
            Moved::No => {}
            Moved::NoRoom => reason.push_str(&format!(" Moved from {from}: no room.")),
            Moved::HardNeighbour => {
                reason.push_str(&format!(" Moved from {from}: next to a hard run."));
            }
        }
        let mut proposal = Proposal::new(
            key,
            RUN_TYPE_ID,
            run.kind.title(),
            placed.date,
            Span::new(start, start + minutes as i32),
            reason,
        )
        .field("type", FieldValue::Choice(run.kind.name().to_owned()))
        .field("distance", FieldValue::Number(round1(run.km)))
        .field("pace", FieldValue::Duration(run_pace as u32));
        if settings.warmup > 0 {
            proposal = proposal.field("warmup", FieldValue::Number(f64::from(settings.warmup)));
        }
        if settings.cooldown > 0 {
            proposal = proposal.field("cooldown", FieldValue::Number(f64::from(settings.cooldown)));
        }
        Some(proposal)
    }
}

/// The key suffix of each run: `long`, `tempo`, `intervals`, or `easy-N`
/// numbering the easy runs in order.
fn key_names(planned: &[PlannedRun]) -> Vec<String> {
    let mut easy = 0;
    planned
        .iter()
        .map(|run| {
            if run.kind == RunType::Easy {
                easy += 1;
                format!("easy-{easy}")
            } else {
                run.kind.name().to_owned()
            }
        })
        .collect()
}
