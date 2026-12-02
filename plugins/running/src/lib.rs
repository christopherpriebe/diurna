//! The running plugin: sizes the coming weeks from what you actually ran and
//! proposes the runs in free time, so a bad week reshapes the plan.
//!
//! Build the component with
//! `cargo xtask build-plugins` (or `cargo build --target wasm32-wasip2 -p
//! diurna-running-plugin`) and install it with `cargo xtask install <wasm>` or
//! from Settings, Plugins in the app. It is not a built-in: the same
//! [`Plugin`] implementation runs natively in the unit tests and against the
//! component in the host's parity tests.
//!
//! # What it provides
//!
//! - **Item type** `running/run` (block layer, 45 minutes by default) with
//!   the fields `type` (easy, tempo, intervals, long; plan), `distance` (km;
//!   both), `pace` (a duration per km in minutes and seconds, "5:40 /km";
//!   both) and `effort` (a whole number from 1 to 10; actual).
//! - **Extension** `running/prep` on `running/run` with the plan fields
//!   `warmup` and `cooldown` (whole minutes). Its `timing` turns them into a
//!   "Warm-up" attachment before the run and a "Cool-down" attachment after
//!   it, so a run occupies its preparation too (D39).
//! - **Settings** (a value outside the declared range counts as unset):
//!
//!   | Key | Kind | Meaning | Default |
//!   | --- | --- | --- | --- |
//!   | `run_days` | choices (mon to sun) | run on those weekdays; the long-run day is always one | tue, thu, sun |
//!   | `long_run_day` | choice | weekday of the long run | `sun` |
//!   | `weekly_increase` | number, % | growth after a good week | 10 |
//!   | `cutback_every` | whole number | every Nth ISO week is a cutback, 0 for never | 4 |
//!   | `goal_race` | day | date of the goal race, shown as a countdown | none |
//!   | `warmup_minutes` | whole number | warm-up on proposed runs | 10 |
//!   | `cooldown_minutes` | whole number | cool-down on proposed runs | 5 |
//!
//!   Every default is declared except the run days: nothing chosen counts as
//!   unset, and the plugin runs on tue, thu, sun then.
//!
//! - **Planner** (ghost proposals; the user accepts the runs). It plans the
//!   current week (from today on) from last week and the next week from the
//!   current one, assumed to reach its target. Sizing is
//!   `targets.rs`, the split into runs `split.rs`, placement `place.rs`, and
//!   `planner.rs` drives them.
//!   1. Last week's logged km against its planned km, and its average effort.
//!      After a cutback week the full week before it is used instead.
//!   2. The base is the km logged. A good week (at least 90% of its plan at an
//!      average effort of 7 or less) grows it by the increase setting; any
//!      other week holds it. With nothing logged the plan is held, and with
//!      neither there is nothing to propose. Every Nth week (by ISO week
//!      number) is a cutback: 80% of the base. The week after a cutback is
//!      sized from the same base as the cutback week. The next week is sized
//!      from what the current week can still reach: the km logged so far, the
//!      accepted but unlogged plan from today on, and this pass's placed
//!      proposals. Growth rounds down to a tenth, so +15% never rounds over the
//!      jump rule's limit.
//!   3. A long run of about 30% on the long-run day, one tempo (odd ISO
//!      weeks) or intervals (even) session on the first other run day not
//!      next to the long run, the rest easy and evenly sized.
//!   4. Each run goes on its run day in the first free slot between 06:00 and
//!      21:00 that fits the run plus warm-up and cool-down, outside planned
//!      sleep and other items (the history asks for those). The run's length
//!      is its km at the average pace of the logged runs (6:00 per km without
//!      any), scaled by type. Today only gets slots after now; days before
//!      today and after the horizon get none. When the run day has no room
//!      the run moves to the nearest day that is not a run day and does,
//!      avoiding the neighbours of another hard run when it can ("Moved from
//!      Thu: no room." joins the reason); when no day has room, or the run is
//!      longer than the 06:00 to 21:00 window, the run is left out. A hard run
//!      also leaves a preferred day next to another hard run (in the calendar
//!      or placed earlier) when a better day has room.
//!   5. `reason`: "Last week 31 of 32 km, effort 6: +10%." Keys are
//!      `run:<ISO week>:<long|tempo|intervals|easy-N>`, e.g.
//!      `run:2026-W43:long`.
//! - **Rules** (`rules.rs`): a warning when a hard run (tempo, intervals,
//!   long) falls the day after another, and when a week that is not over plans
//!   more than 15% over its reference (`jump.rs`): the logged km of the last
//!   completed week before it (its plan if nothing was logged), or what the
//!   previous week can still reach if that is not over yet. That is the
//!   quantity the planner sizes from, derived from the same
//!   `planner::schedule` and with the same cutback skip (a
//!   cutback week is looked past, to the full week before it), so accepting
//!   and running the proposals as proposed never trips the rule with an
//!   increase of 15% or less. A larger `weekly_increase` trips it by design.
//!   The rule needs the weeks before the visible window: the host's check
//!   context carries the plugin's history request (D41).
//! - **Stats** (`stats.rs`): `summarize` gets the range on screen (the
//!   [`View`]: a day, a week or a month). The first line is the km in it, logged
//!   against planned, with the view in its label ("Running, this week",
//!   "Running, in the week of 12 Oct"). For a whole week with no run accepted
//!   yet the plan is the proposed week's km; for any other view it is the
//!   planned km of the runs in it. Then the countdown to the goal race.
//!
//! # Known limits (D40)
//!
//! - The plugin is not told about dismissals (WIT 0.1). After a ghost of the
//!   current week is dismissed and its day passes, next-week runs accepted
//!   ahead were sized from km the week can no longer reach, and the rule
//!   reports them as a jump. Accepting week by week avoids it.
//! - Running noticeably less than planned while accepting ahead is a real gap
//!   the rule reports.
//! - A run longer than the 06:00 to 21:00 window is left out, as is a run no
//!   day has room for.

#![warn(missing_docs)]

use diurna_sdk::in_span_window;
use diurna_sdk::prelude::*;

mod jump;
mod model;
mod place;
mod planner;
mod rules;
mod settings;
mod split;
mod stats;
mod targets;

#[cfg(test)]
mod tests;

use model::{RunType, PLUGIN_ID, RUN_TYPE_ID};
use settings::{Settings, MAX_PREP_MINUTES};

/// The running plugin.
pub struct Running;

/// Default length of a run created by hand, in minutes.
const DEFAULT_RUN_MINUTES: u32 = 45;
/// Id of the extension that turns warm-up and cool-down into attachments.
const PREP_ID: &str = "running/prep";

impl Plugin for Running {
    const HOOKS: &'static [Hook] = Hook::CLASSIC;

    fn describe() -> Info {
        let mut info = Info::new(PLUGIN_ID, "Running", env!("CARGO_PKG_VERSION"))
            .item_type(
                ItemType::new("run", "Run", "#e8590c")
                    .default_minutes(DEFAULT_RUN_MINUTES)
                    .field("type", Kind::choice(RunType::OPTIONS), Phase::Plan)
                    .field("distance", Kind::number().unit("km").min(0.0), Phase::Both)
                    .field(
                        "pace",
                        Kind::duration()
                            .unit("/km")
                            .precision(DurationPrecision::Seconds),
                        Phase::Both,
                    )
                    .field(
                        "effort",
                        Kind::number().range(1.0, 10.0).step(1.0),
                        Phase::Actual,
                    ),
            )
            .extension(
                ExtensionDef::new("prep")
                    .applies_to([RUN_TYPE_ID])
                    .field(
                        "warmup",
                        Kind::number()
                            .unit("min")
                            .range(0.0, MAX_PREP_MINUTES)
                            .step(1.0),
                        Phase::Plan,
                    )
                    .field(
                        "cooldown",
                        Kind::number()
                            .unit("min")
                            .range(0.0, MAX_PREP_MINUTES)
                            .step(1.0),
                        Phase::Plan,
                    ),
            )
            .history(
                planner::HISTORY_TYPES,
                planner::DAYS_BACK,
                planner::DAYS_AHEAD,
            );
        info.settings = settings::defs();
        info
    }

    fn timing(extension_id: &str, item: &Item, _: &[Field]) -> Vec<Attachment> {
        if extension_id != PREP_ID {
            return Vec::new();
        }
        let minutes = |key| match item.field(PLUGIN_ID, key, Phase::Plan) {
            Some(FieldValue::Number(n)) if n.is_finite() => {
                n.round().clamp(0.0, MAX_PREP_MINUTES) as i32
            }
            _ => 0,
        };
        let (start, end) = (item.planned.start, item.planned.end);
        let before = Span::new(start.saturating_sub(minutes("warmup")), start);
        let after = Span::new(end, end.saturating_add(minutes("cooldown")));
        // The host rejects every attachment of an item if one lies outside
        // the span window, so such a one is left out.
        [("Warm-up", before), ("Cool-down", after)]
            .into_iter()
            .filter(|(_, span)| !span.is_empty() && in_span_window(span))
            .map(|(label, span)| Attachment::new(label, span))
            .collect()
    }

    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let settings = Settings::read(ctx);
        Ok(planner::schedule(ctx, &settings)
            .into_iter()
            .flat_map(|week| week.runs)
            .collect())
    }

    fn check(ctx: &Context) -> Vec<Warning> {
        rules::check(ctx)
    }

    fn summarize(ctx: &Context, view: &View) -> Vec<Stat> {
        stats::summarize(ctx, &Settings::read(ctx), view)
    }
}

diurna_sdk::export!(Running);
