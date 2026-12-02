//! The Geometry Dash plugin: log the runs of a practice session level by
//! level, see per-level statistics, and get practice sessions proposed in free
//! time, sized from how the best run has moved lately.
//!
//! Build the component with `cargo xtask build-plugins` (or `cargo build
//! --target wasm32-wasip2 -p diurna-geometry-dash-plugin`) and install it
//! with `cargo xtask install <wasm>` or from Settings, Plugins in the app. It
//! is not a built-in: the same [`Plugin`] implementation runs natively in the
//! unit tests and as the component.
//!
//! The runs are a list of rows, the practice window and days use the `time`
//! and `choices` kinds, the levels are a collection and a run's level a ref to
//! it, and the plugin validates its own values. What contract 0.2 does not
//! offer yet is listed under "Still missing".
//!
//! # What it provides
//!
//! - **Item type** `geometry-dash/practice` ("GD session", block layer, 45
//!   minutes by default) with the fields
//!
//!   | Field | Kind | Phase | Meaning |
//!   | --- | --- | --- | --- |
//!   | `level` | ref to the level list | plan | the level planned |
//!   | `focus` | text, several lines | plan | what to work on, e.g. "Push past 52% on Bloodbath" |
//!   | `runs` | rows | actual | the runs played, one row each |
//!
//!   The session's time is its actual span. A session counts as played when it
//!   has an actual span or any runs.
//! - **The level list** (`collection.rs`): the collection `geometry-dash/levels`
//!   ("Levels", at most 5000, so a snapshot is always complete). Entries have a
//!   `name` (the title), a `level_id` (a whole number from 1, optional, unique:
//!   the ID shown in the game) and `notes`. Levels are added in the collection
//!   editor, or inline from the picker of a run's level ("Add "name"").
//! - **The `runs` rows** (`rows.rs`). Each row is one run:
//!
//!   | Column | Kind | Meaning |
//!   | --- | --- | --- |
//!   | `level` | ref to the level list, required | the level |
//!   | `start` | percent 0 to 100, optional (0 when empty, nothing is prefilled) | where the run started |
//!   | `end` | percent 0 to 100, optional | where it ended; without it the row is time on the level with no run |
//!   | `played` | duration in minutes, optional | time spent on this row |
//!
//!   - A run starting at 0 counts as progress on the level; one starting above
//!     0 is start-position practice and does not. A run from 0 to 100 is a
//!     level completion.
//!   - A level's play time is the sum of `played` over its rows in the
//!     session. A level that is alone in a session and has no `played` has the
//!     whole actual span; one among several without a time is "shared"; a
//!     lone level in a session without an actual span is "time not logged".
//!   - A row with a level and a `played` time but no `end` is play time with no
//!     run (a level not yet attempted, practice mode): it counts for the
//!     level's time, and not for best runs. A session of such rows is played.
//!   - The write check refuses a run that ends before it starts and a `start`
//!     without an `end`, under its "To" cell. Rows the plugin cannot read (no level) are skipped; a row with a bad run keeps its level and its time.
//! - **Level identity** (`levels.rs`). Names are not unique in the game, the
//!   ID is, so a level is an entry of the list and its identity is the entry's
//!   key; the ID is an attribute of the entry. Stats group by key; a level's
//!   label is its entry's name, plus ` #<id>` when two levels in a stat share
//!   a name (`Level: Bloodbath #2`). A ref to an entry that was deleted reads
//!   "Missing level" (D54). A proposal refers to its level by ref; a level
//!   with no entry gives a proposal with no `level`.
//! - **Commands**: "Make this the current level" (on a session: sets
//!   `current_level` to its last level). There is no "Add level" command,
//!   because commands take no arguments: levels are added in the list editor or
//!   from the picker.
//! - **Settings** (a value outside the declared range counts as unset):
//!
//!   | Key | Kind | Meaning | Default |
//!   | --- | --- | --- | --- |
//!   | `practice_days` | choices (Mon to Sun) | practice on those weekdays | Tue, Thu, Sat |
//!   | `sessions_per_week` | whole number 1 to 7 | target sessions | 3 |
//!   | `session_minutes` | number 15 to 180 | usual session length | 45 |
//!   | `current_level` | ref to the level list | the level being practiced | the last level of the latest played session |
//!   | `window_start`, `window_end` | time | when sessions fit | 16:00, 22:00 |
//!   | `wind_down_minutes` | number 0 to 240 | quiet time between a session and bedtime | 60 |
//!   | `max_in_a_row` | whole number 1 to 7 | practice days in a row before the rule warns | 3 |
//!
//!   The defaults of the numbers are declared. The practice days and the
//!   window declare none: an empty choice counts as unset, and so does an
//!   empty window, and the help says what an unset value does.
//! - **Planner** (ghost proposals; the user accepts the sessions). It plans
//!   the current week (from today on) and the next with the same sizing.
//!   `progress.rs` reads the trend, `sizing.rs` turns it into a week and
//!   `planner.rs` places it.
//!   1. *Progress* is read from the played sessions on the current level that
//!      have a run from 0. Sessions without one (no runs at all, or only
//!      start-position runs) say nothing about progress and are left out of
//!      the trend; they still count for play time. A session sets a record
//!      when its best run from 0 beats the best of an earlier session on the
//!      level; the oldest visible session with a run from 0 is the baseline,
//!      not a record. A 0 to 100 run completes the level.
//!   2. *Sizing*. With fewer than four sessions with a run from 0, the usual
//!      week (`sessions_per_week` x `session_minutes`). With a record among
//!      the latest four sessions, the usual week too: it is working. With
//!      none (a stall), one more session and a quarter longer (rounded to 5
//!      minutes, at most two hours unless the usual length is longer),
//!      capped by the number of practice days, and the first session proposed
//!      gets the `focus` "Push past 52% on Bloodbath" (unless a session of the
//!      week already has a focus). A completed level gets nothing; the next
//!      level takes over once a session with runs on it is logged.
//!   3. *Days*. The sessions go on the practice days, spread evenly when there
//!      are fewer sessions than days. Each practice item of the week is matched to one
//!      slot, by the key it was accepted from (wherever it was moved), then by
//!      its date. An item that matches none (a session by hand) stands in for
//!      a slot already behind us, or else for the last open one. A moved
//!      session leaves its day free for the next slot that needs one.
//!   4. *Time*. The first free slot in the window that fits, outside planned
//!      sleep and other items, ending a wind-down before the night planned for
//!      that day (a night filed under the next day just after midnight
//!      counts). Today only gets slots after now; days before today and after
//!      the horizon get none. When the day has no room the session moves to
//!      the nearest day without a session that does ("Moved from Thu: no
//!      room." joins the reason).
//!   5. *Keys* are `gd:<ISO week>:<n>`, n being the slot's position in the
//!      week, e.g. `gd:2026-W43:2`; they do not change when other sessions are
//!      accepted. `reason`: "Best run 52% on Bloodbath has not moved in the
//!      last 4 sessions: 4 sessions of 55 min, the first with the focus "Push
//!      past 52% on Bloodbath"."
//! - **Rules** (`rules.rs`): a warning on a session
//!   that ends within the wind-down before that day's bedtime; and a warning
//!   on the practice day that makes a row longer than `max_in_a_row`. A day
//!   before today only counts in a row if a session was played on it. The last
//!   needs the days before the visible window: the host's check context
//!   carries the plugin's history request (D41).
//! - **Validation**: see "The `runs` rows".
//! - **Stats** (`stats.rs`; at most five lines). `summarize` gets the range on
//!   screen (the [`View`]: a day, a week or a month) and ends the labels of
//!   the range-dependent lines with it ("this week", "in the week of 12 Oct", "on
//!   Thu 22 Oct", "this month").
//!   - `GD sessions, this week`: the actual time against the planned time of
//!     the sessions in the view, "50m of 1h 30m".
//!   - `Current level`: "Bloodbath, best run 52%", "Bloodbath, completed
//!     (nothing is planned for it)", "Sonic Wave, nothing played yet" or
//!     "none yet". It does not depend on the view: it is
//!     where you stand, read only from the history range (90 days back, 14
//!     ahead; the host adds the items of the view on top, so they are left out).
//!   - `Level: Bloodbath` for each of the three levels played most recently
//!     in the view: best run from 0, longest run, completions and play time
//!     over the sessions in the view, e.g. "best from 0 52%, longest run 66%
//!     (34–100%), completed once, 1h 10m played".
//!
//! # Still missing (contract 0.2)
//!
//! - **No charts or per-level views**: a stat is a label and a string, so the
//!   per-level statistics are text lines, capped to the three latest levels.
//! - **Completing a level does not advance `current_level`**: the planner stops
//!   proposing and the stat says so; the user picks the next level (the
//!   "Make this the current level" command in the palette).
//! - **Identity beyond 90 days**: the stats and the planner read the 90 days of
//!   history, so a level played longer ago is forgotten there (the list keeps it).
//! - **No availability across all plugins**: free time only avoids the types
//!   the plugin names in its history request, other planners' ghosts are
//!   invisible, and bedtime is read from the sleep plugin's item type and date
//!   convention, which is a guess (hence the noon rule and the next-day case).
//! - **Dismissals are not used yet**: the host passes the keys the user
//!   dismissed (`Context::dismissed`) but the planner does not read them. It
//!   re-sizes the week from what exists, so a session by hand on another day
//!   stands in for a slot, and an accepted session moved to another day is
//!   only recognised by its `source` key.
//! - **One history window for all types**: sessions need 90 days back but
//!   sleep, events and blocks only the coming fortnight.
//! - **Per-weekday windows**: the window is one pair of times for every day.

#![warn(missing_docs)]

use diurna_sdk::prelude::*;

mod collection;
mod commands;
mod levels;
mod model;
mod planner;
mod progress;
mod rows;
mod rules;
mod runs;
mod settings;
mod sizing;
mod stats;

#[cfg(test)]
mod tests;

use model::PLUGIN_ID;
use settings::Settings;

/// The Geometry Dash plugin: the [`Plugin`] implementation behind both the
/// component and the native tests. See the [crate docs](crate) for what it
/// provides.
///
/// # Examples
///
/// With nothing logged the planner proposes the usual week, three sessions on
/// Tuesday, Thursday and Saturday, and keys that name the ISO week:
///
/// ```
/// use diurna_geometry_dash_plugin::GeometryDash;
/// use diurna_sdk::prelude::*;
///
/// let today = Date::parse("2026-10-19").unwrap(); // a Monday
/// let ctx = Context {
///     today,
///     now: 8 * 60,
///     horizon_end: today.add_days(13).unwrap(),
///     items: vec![],
///     settings: vec![],
///     dismissed: vec![],
///     collections: vec![],
/// };
/// let proposals = GeometryDash::plan(&ctx).unwrap();
/// let this_week: Vec<_> = proposals
///     .iter()
///     .filter(|p| p.key.starts_with("gd:2026-W43:"))
///     .map(|p| (p.key.as_str(), p.date.to_string()))
///     .collect();
/// assert_eq!(
///     this_week,
///     [
///         ("gd:2026-W43:1", "2026-10-20".to_owned()),
///         ("gd:2026-W43:2", "2026-10-22".to_owned()),
///         ("gd:2026-W43:3", "2026-10-24".to_owned()),
///     ]
/// );
/// ```
pub struct GeometryDash;

impl Plugin for GeometryDash {
    const HOOKS: &'static [Hook] = &[
        Hook::Plan,
        Hook::Check,
        Hook::Summarize,
        Hook::Validate,
        Hook::Command,
    ];

    fn describe() -> Info {
        let mut info = Info::new(PLUGIN_ID, "Geometry Dash", env!("CARGO_PKG_VERSION"))
            .item_type(
                ItemType::new("practice", "GD session", "#7048e8")
                    .default_minutes(settings::DEFAULT_MINUTES.unsigned_abs())
                    .field_def(
                        FieldDef::new("level", Kind::reference(collection::LEVELS_ID), Phase::Plan)
                            .label("Level")
                            .help("The level to practice, from your level list."),
                    )
                    .field_def(
                        FieldDef::new("focus", Kind::text().multiline(), Phase::Plan)
                            .label("Focus"),
                    )
                    .field_def(rows::def()),
            )
            .collection(collection::def())
            .history(
                planner::HISTORY_TYPES,
                planner::DAYS_BACK,
                planner::DAYS_AHEAD,
            );
        info.settings = settings::defs();
        info.commands = commands::defs();
        info
    }

    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        Ok(planner::plan(ctx, &Settings::read(ctx)))
    }

    fn check(ctx: &Context) -> Vec<Warning> {
        rules::check(ctx)
    }

    fn summarize(ctx: &Context, view: &View) -> Vec<Stat> {
        stats::summarize(ctx, &Settings::read(ctx), view)
    }

    fn validate(owner: &Owner, field: &Field) -> Vec<Problem> {
        match (owner, &field.value) {
            (Owner::ItemType(type_id), FieldValue::Rows(list))
                if type_id == model::PRACTICE_TYPE_ID && field.key == rows::RUNS =>
            {
                rows::problems(list)
            }
            _ => Vec::new(),
        }
    }

    fn prepare(inv: &Invocation) -> Result<Prepared, String> {
        commands::prepare(inv)
    }
}

diurna_sdk::export!(GeometryDash);
