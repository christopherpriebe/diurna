//! The climbing plugin: log the boulders and routes of a session by grade,
//! see the hardest send and a grade pyramid per discipline, and get warnings
//! about climbing too many days in a row and about hard sessions too close
//! together.
//!
//! Build the component with `cargo xtask build-plugins` (or `cargo build
//! --target wasm32-wasip2 -p diurna-climbing-plugin`) and install it with
//! `cargo xtask install <wasm>` or from Settings, Plugins in the app. It is
//! not a built-in: the same [`Plugin`] implementation runs natively in the
//! unit tests and as the component.
//!
//! The climbs are a list of rows with a write check. There is no planner: the
//! plugin proposes nothing, it only checks and summarises. What contract 0.2
//! does not offer yet is listed under "Still missing".
//!
//! # What it provides
//!
//! - **Item type** `climbing/session` ("Climbing session", block layer, 90
//!   minutes by default) with the fields
//!
//!   | Field | Kind | Phase | Meaning |
//!   | --- | --- | --- | --- |
//!   | `focus` | text | plan | what to work on, e.g. "Crimps and heel hooks" |
//!   | `target` | text | plan | the grade aimed for, e.g. `V5` or `7a` (the syntax of a grade below) |
//!   | `climbs` | rows | actual | the climbs of the session, one row per grade and status |
//!
//!   A session counts as played when it has an actual span or a readable
//!   climb. A session may mix boulders and routes. Each climb's grade says
//!   which it is.
//! - **The `climbs` rows** (`rows.rs`). Each row is a grade, how it went and
//!   how many times:
//!
//!   | Column | Kind | Meaning |
//!   | --- | --- | --- |
//!   | `grade` | text, required, with help | `V4`, `6B+`, `6b+`, `5.11a` (see Grades) |
//!   | `status` | choice sent or project, required (new rows start as sent) | how it went |
//!   | `count` | whole number 1 to 99, optional | how many times; no count is once |
//!
//!   The write check (the plugin's `validate`) refuses a grade that is
//!   no grade, under its "Grade" cell, with the reason (`"V99" is above V17,
//!   the top of the V-scale`). Rows the plugin still cannot read are skipped
//!   and the rule warning names the first one ("Couldn't read climbs row 2:
//!   ...") and points at that row.
//! - **The `target` text** (`climbs.rs`) takes grades separated by `;`, `,` or
//!   a new line, without a status: `V5`, `V5; 7a`. An entry that cannot be read
//!   is skipped and a rule warning names the first one (one warning per
//!   session, followed by "2 more entries can't be read.", with quoted text cut
//!   to 40 characters: the host limits a plugin's output and a 4096 byte field
//!   can hold over 2000 bad entries).
//! - **Grades** (`grade.rs`). Grades are normalised to a discipline and a
//!   rank; ranks compare across scales.
//!
//!   | Written as | Scale | Discipline |
//!   | --- | --- | --- |
//!   | `VB`, `V0` to `V17` (`v` may be lower case) | V-scale | boulder |
//!   | `3`, `4`, `4+`, `5`, `5+`, `6A` to `8C+`, `9A` (upper case letters) | Font | boulder |
//!   | `4a` to `9c`, `6a+` etc. (lower case letters) | French | route |
//!   | `5.5` to `5.9`, `5.10a` to `5.15d` | YDS | route |
//!
//!   Case tells Font from French, the common convention (`6A+` is a boulder,
//!   `6a+` a route). `6` to `9` need a letter and `5.10` to `5.15` need a
//!   letter from `a` to `d`; the warning says so.
//!
//!   Boulder ranks are V grades, `VB` being 0. Font converts with this table,
//!   a Font grade between two V grades taking the lower one:
//!
//!   | V | VB | V0 | V1 | V2 | V3 | V4 | V5 | V6 | V7 | V8 | V9 | V10 | V11 | V12 | V13 | V14 | V15 | V16 | V17 |
//!   | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
//!   | Font | 3 | 4, 4+ | 5 | 5+ | 6A, 6A+ | 6B, 6B+ | 6C, 6C+ | 7A | 7A+ | 7B, 7B+ | 7C | 7C+ | 8A | 8A+ | 8B | 8B+ | 8C | 8C+ | 9A |
//!
//!   Route ranks are French grades (4a is 0, 9c is 28). YDS converts with
//!   this table, French 6b+ spanning two YDS grades (both `5.10d` and `5.11a`
//!   are rank 6b+, shown as `5.10d/5.11a` when YDS is preferred):
//!
//!   | French | 4a | 4b | 4c | 5a | 5b | 5c | 6a | 6a+ | 6b | 6b+ | 6c | 6c+ | 7a | 7a+ | 7b |
//!   | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
//!   | YDS | 5.4 | 5.5 | 5.6 | 5.7 | 5.8 | 5.9 | 5.10a | 5.10b | 5.10c | 5.10d, 5.11a | 5.11b | 5.11c | 5.11d | 5.12a | 5.12b |
//!
//!   | French | 7b+ | 7c | 7c+ | 8a | 8a+ | 8b | 8b+ | 8c | 8c+ | 9a | 9a+ | 9b | 9b+ | 9c |
//!   | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
//!   | YDS | 5.12c | 5.12d | 5.13a | 5.13b | 5.13c | 5.13d | 5.14a | 5.14b | 5.14c | 5.14d | 5.15a | 5.15b | 5.15c | 5.15d |
//!
//!   Grades are shown in the preferred scales (settings). Because ranks are
//!   V grades and French grades, a grade that shares a rank with a neighbour
//!   shows as both (`6B/6B+`, `5.10d/5.11a`): `6B+` logged is displayed as V4
//!   or `6B/6B+`, never as `6B+` alone, and `5.11a` as `6b+` or
//!   `5.10d/5.11a`. `5.16` and above, and `V18` and above, are errors.
//! - **Settings** (a value outside the declared range, or of the wrong kind,
//!   counts as unset):
//!
//!   | Key | Meaning | Range | Default |
//!   | --- | --- | --- | --- |
//!   | `boulder_scale` | scale boulder grades are shown in | V-scale, Font | V-scale |
//!   | `route_scale` | scale route grades are shown in | French, YDS | French |
//!   | `rest_hours` | hours between hard sessions; 0 turns the warning off | 0 to 168 | 48 |
//!   | `max_consecutive_days` | climbing days in a row before the warning | 1 to 7 | 2 |
//!
//! - **Rules** (`rules.rs`, `hard.rs`). Warnings 2 and 3 attach to the later
//!   session and only to sessions dated today or later (a day that is over
//!   cannot be changed); earlier days count towards them. They need the days
//!   before the visible window, which the host's check context carries (D41).
//!   1. A `climbs` row or entry, or a `target` entry, that cannot be read, on any
//!      session in view, one warning per session and field.
//!   2. *Days in a row*: the first session of a day that makes a row of
//!      climbing days longer than `max_consecutive_days`. Past days only
//!      count when a session was played on them, so a planned session that
//!      never happened breaks the row.
//!   3. *Hard sessions too close*: a hard session that starts less than
//!      `rest_hours` after the end of the previous hard session (actual times
//!      if logged, else planned). A session is hard in a discipline when its
//!      hardest send or project is within a band below the hardest send so
//!      far (the session's own included): one V grade for boulders, two steps
//!      of the route table (about one letter grade: 6b to 6c) for routes.
//!      With no send so far in the discipline there is nothing to be easy
//!      against, so any climb in it is hard. A session with no climbs
//!      logged (not played yet, or played and not logged yet) is judged by its
//!      `target` the same way; with no target it is not hard. Boulders and
//!      routes are never compared with each other.
//! - **Stats** (`stats.rs`; at most seven lines). `summarize` gets the range
//!   on screen (the [`View`]: a day, a week or a month); the time line and the
//!   hardest send in the view follow it, the rest is the history the plugin
//!   asks for ("in 90 days"): only sessions from 90 days back to 14 ahead count
//!   for it, so browsing further back (the host adds the items of the view)
//!   does not change the pyramids, the projects or the hardest send overall. A
//!   discipline with no climb in the history gets no lines.
//!   - `Climbing sessions, this week`: the actual time against the planned
//!     time of the sessions in the view, "1h 15m of 3h". The label ends with
//!     the view ("today", "in the week of 12 Oct", "this month").
//!   - `Hardest boulder send` / `Hardest route send`: "V4 this week, V5 in 90
//!     days" ("none this week" when there was none, "no sends yet" when only
//!     projects were logged); the first part names the view. When nothing was
//!     logged at all, one line, `Hardest send`: "no sends logged yet".
//!   - `Boulder pyramid (90 days)` / `Route pyramid (90 days)`: sends per
//!     grade, the four hardest grades with sends, hardest first, rows
//!     separated by ` · `, each a bar and the exact count: `V5 ▇ 1 · V4 ▇▇▇▇▇ 5
//!     · V3 ▇ 1`. A bar has a block per send; when the largest row has more
//!     than 12 sends the bars scale to it, `ceil(n * 12 / largest)` blocks and
//!     at least one (rows of 40, 20 and 5 get 12, 6 and 2).
//!   - `Boulder projects` / `Route projects`: the hardest three grades with
//!     an open project: "V6 in 3 sessions (4 attempts), V5 in 1 session".
//!     Climbs have no names, so a project is a grade: it is *open* from the
//!     first session that projects the grade until a session logs a send at
//!     the same grade (in the same session counts), and *attempts* add up the
//!     counts. This cannot tell two problems of one grade apart (see gap 5).
//!
//! # Still missing (contract 0.2)
//!
//! - **No plugin state or collections used yet**: contract 0.2 has collections
//!   (D54), but this plugin declares none, so the hardest send ever, the
//!   all-time pyramid and a project's history are re-derived from a 90 day
//!   window, so a send older than that is invisible and a project opened
//!   before the window looks new.
//! - **No identity for individual problems or routes**: projects are counted
//!   per grade, so two V5 problems are one project, a send of a different V5
//!   closes it. A collection of problems and routes the session refers to
//!   (D54) would fix that.
//! - **Stats are one label and one string**: the pyramid is text, rows
//!   separated by ` · ` because the sidebar collapses new lines.
//! - **Field choices are static**: a grade picker cannot follow the preferred
//!   scale, so the grade is free text checked on write.
//! - **A duration setting cannot show its unit as hours** and the rest time is
//!   a number with unit `h`.
//! - **A plugin cannot summarise an item for the calendar** (a hardest-send
//!   subtitle), and rules cannot see how strenuous other plugins' items were or
//!   whether a session happened (no item status).

#![warn(missing_docs)]

use diurna_sdk::prelude::*;

mod climbs;
mod grade;
mod hard;
mod model;
mod rows;
mod rules;
mod settings;
mod stats;

#[cfg(test)]
mod tests;

use model::PLUGIN_ID;
use settings::Settings;

/// The climbing plugin: the [`Plugin`] implementation behind both the
/// component and the native tests. See the [crate docs](crate) for what it
/// provides.
///
/// # Examples
///
/// A session whose `climbs` rows hold two V4 sends, a V5 project and a 6b+
/// send gives a hardest send and a pyramid per discipline:
///
/// ```
/// use diurna_climbing_plugin::Climbing;
/// use diurna_sdk::prelude::*;
///
/// let today = Date::parse("2026-10-22").unwrap();
/// let mut session = Item::new(
///     "s1",
///     "climbing/session",
///     "Climbing",
///     today,
///     Span::new(1020, 1110),
/// );
/// session.actual = Some(Span::new(1020, 1100));
/// let climb = |grade: &str, status: &str| {
///     Row::new()
///         .cell("grade", CellValue::Text(grade.into()))
///         .cell("status", CellValue::Choice(status.into()))
/// };
/// let climbs = vec![
///     climb("V4", "sent").cell("count", CellValue::Number(2.0)),
///     climb("V5", "project"),
///     climb("6b+", "sent"),
/// ];
/// session.data.push(PluginData {
///     plugin: "climbing".into(),
///     plan: vec![],
///     actual: vec![Field::new("climbs", FieldValue::Rows(climbs))],
/// });
/// let ctx = Context {
///     today,
///     now: 480,
///     horizon_end: today.add_days(13).unwrap(),
///     items: vec![session],
///     settings: vec![],
///     dismissed: vec![],
///     collections: vec![],
/// };
/// let stats = Climbing::summarize(&ctx, &View::week_of(ctx.today));
/// assert_eq!(stats[0], Stat::new("Climbing sessions, this week", "1h 20m of 1h 30m"));
/// assert_eq!(stats[1], Stat::new("Hardest boulder send", "V4 this week, V4 in 90 days"));
/// assert_eq!(stats[2], Stat::new("Boulder pyramid (90 days)", "V4 \u{2587}\u{2587} 2"));
/// ```
pub struct Climbing;

impl Plugin for Climbing {
    const HOOKS: &'static [Hook] = &[Hook::Check, Hook::Summarize, Hook::Validate];

    fn describe() -> Info {
        let mut info = Info::new(PLUGIN_ID, "Climbing", env!("CARGO_PKG_VERSION"))
            .item_type(
                ItemType::new("session", "Climbing session", "#d9480f")
                    .default_minutes(90)
                    .field_def(FieldDef::new("focus", Kind::text(), Phase::Plan))
                    .field_def(
                        FieldDef::new("target", Kind::text(), Phase::Plan)
                            .label("Target grade (V5, 7a; also 6B+ or 5.11a)"),
                    )
                    .field_def(rows::def()),
            )
            .history(
                [model::SESSION_TYPE_ID],
                stats::HISTORY_DAYS,
                stats::HISTORY_DAYS_AHEAD,
            );
        info.settings = settings::defs();
        info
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
                if type_id == model::SESSION_TYPE_ID && field.key == rows::CLIMBS =>
            {
                rows::problems(list)
            }
            _ => Vec::new(),
        }
    }
}

diurna_sdk::export!(Climbing);
