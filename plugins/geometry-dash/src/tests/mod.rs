//! Native unit tests of the Geometry Dash plugin, written against the
//! `Plugin` trait (the surface the host calls), one file per topic.
//!
//! This module holds the fixtures they share: practice-session builders,
//! contexts, the host's check context (D41) and a helper that accepts
//! proposals.

use diurna_sdk::prelude::*;

use crate::GeometryDash;

mod levels;
mod limits;
mod manifest;
mod placement;
mod refs;
mod rows;
mod rules;
mod settings;
mod sizing;
mod stats;

/// The date written `YYYY-MM-DD`.
fn d(s: &str) -> Date {
    Date::parse(s).expect("valid date")
}

/// A session planned for 45 minutes at 17:00 on the level list entry `level`
/// (tests key their entries by name), not played.
fn session(id: &str, date: &str, level: &str) -> Item {
    let mut item = Item::new(
        id,
        "geometry-dash/practice",
        "Practice",
        d(date),
        Span::new(1020, 1065),
    );
    item.data.push(PluginData {
        plugin: "geometry-dash".into(),
        plan: vec![Field::new("level", FieldValue::Ref(level.into()))],
        actual: vec![],
    });
    item
}

/// A session played from 17:00 for `minutes`, with `runs` logged as rows
/// written in shorthand (see [`shorthand_rows`]).
fn played_for(id: &str, date: &str, runs: &str, minutes: i32) -> Item {
    let mut item = session(id, date, "Planned level");
    item.data[0].plan.clear();
    item.data[0]
        .actual
        .push(Field::new("runs", FieldValue::Rows(shorthand_rows(runs))));
    item.actual = Some(Span::new(1020, 1020 + minutes));
    item
}

/// Rows from a shorthand such as `Bloodbath (40m): 0-52, 34-100; Sonic Wave:
/// 0-12`: entries separated by `;` or a new line, each a level (the key of
/// its entry in the tests' level list) with an optional share of minutes in
/// parentheses, a colon and runs `start-end` (a single number is `0-end`).
/// The share goes on the entry's first row, which has no run when the entry
/// lists none.
fn shorthand_rows(text: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for entry in text.split([';', '\n']).filter(|e| !e.trim().is_empty()) {
        let (head, body) = entry.split_once(':').expect("Level: runs");
        let (name, minutes) = match head.trim().strip_suffix(')') {
            Some(inner) => {
                let (name, share) = inner.rsplit_once('(').expect("(40m)");
                let minutes: u32 = share.trim().trim_end_matches('m').parse().expect("minutes");
                (name.trim(), Some(minutes))
            }
            None => (head.trim(), None),
        };
        let runs: Vec<(f64, f64)> = body
            .split(',')
            .filter(|r| !r.trim().is_empty())
            .map(|r| match r.trim().split_once('-') {
                Some((a, b)) => (
                    a.trim().parse().expect("start"),
                    b.trim().parse().expect("end"),
                ),
                None => (0.0, r.trim().parse().expect("end")),
            })
            .collect();
        if runs.is_empty() {
            let mut row = Row::new().cell("level", CellValue::Ref(name.into()));
            if let Some(m) = minutes {
                row = row.cell("played", CellValue::Duration(m * 60));
            }
            rows.push(row);
        }
        for (i, (start, end)) in runs.into_iter().enumerate() {
            let played = minutes.filter(|_| i == 0);
            rows.push(ref_row(name, start, end, played));
        }
    }
    rows
}

/// A run to log as a row: level, start, end, minutes played.
type RunSpec<'a> = (&'a str, f64, f64, Option<u32>);

/// A session played from 17:00 for `minutes` whose rows are `runs`.
fn played_rows(id: &str, date: &str, minutes: i32, runs: &[RunSpec]) -> Item {
    played_refs(
        id,
        date,
        minutes,
        runs.iter().map(|r| run_row(*r)).collect(),
    )
}

/// The row for a run.
fn run_row((level, start, end, played): RunSpec) -> Row {
    ref_row(level, start, end, played)
}

/// `row` with the cells of a run from `start` to `end` and the minutes
/// `played`, if any.
fn with_run(row: Row, start: f64, end: f64, played: Option<u32>) -> Row {
    let row = row
        .cell("start", CellValue::Number(start))
        .cell("end", CellValue::Number(end));
    match played {
        Some(m) => row.cell("played", CellValue::Duration(m * 60)),
        None => row,
    }
}

/// A 45 minute session with `runs` logged as shorthand rows.
fn played(id: &str, date: &str, runs: &str) -> Item {
    played_for(id, date, runs, 45)
}

/// A played session whose only run is `0-best` on Bloodbath.
fn bloodbath(id: &str, date: &str, best: f64) -> Item {
    played(id, date, &format!("Bloodbath: 0-{best}"))
}

/// Five sessions on Bloodbath: best run from 0 of 40, 45, 52, 52 and 52. The
/// first is the baseline; two of the last four are records.
fn progressing() -> Vec<Item> {
    vec![
        bloodbath("p1", "2026-10-06", 40.0),
        bloodbath("p2", "2026-10-08", 45.0),
        bloodbath("p3", "2026-10-10", 52.0),
        bloodbath("p4", "2026-10-13", 52.0),
        bloodbath("p5", "2026-10-15", 52.0),
    ]
}

/// Five sessions on Bloodbath whose last four never beat the first best of
/// 52%.
fn stalled() -> Vec<Item> {
    vec![
        bloodbath("s1", "2026-10-01", 52.0),
        bloodbath("s2", "2026-10-03", 50.0),
        bloodbath("s3", "2026-10-06", 51.0),
        bloodbath("s4", "2026-10-08", 52.0),
        bloodbath("s5", "2026-10-10", 49.0),
    ]
}

/// A context for `today` at `now` minutes from midnight, with a horizon of
/// two weeks. The week of Monday 2026-10-19 is 2026-W43.
fn ctx_on(today: &str, now: i32, items: Vec<Item>, settings: Vec<Field>) -> Context {
    let today = d(today);
    let ctx = Context::new(
        today,
        now,
        today.add_days(13).expect("date"),
        items,
        settings,
    );
    // The level list holds every level the items and settings refer to, keyed
    // and named alike.
    let mut keys: Vec<String> = Vec::new();
    let mut note = |value: &FieldValue| match value {
        FieldValue::Ref(key) => keys.push(key.clone()),
        FieldValue::Rows(rows) => keys.extend(rows.iter().filter_map(|r| match r.get("level") {
            Some(CellValue::Ref(key)) => Some(key.clone()),
            _ => None,
        })),
        _ => {}
    };
    for item in &ctx.items {
        for data in &item.data {
            data.plan
                .iter()
                .chain(&data.actual)
                .for_each(|f| note(&f.value));
        }
    }
    for setting in ctx.settings.iter().filter(|f| f.key == "current_level") {
        note(&setting.value);
    }
    keys.sort();
    keys.dedup();
    let entries: Vec<(&str, &str, Option<u64>)> = keys
        .iter()
        .map(|k| (k.as_str(), k.as_str(), None))
        .collect();
    with_levels(ctx, &entries)
}

/// What the plugin summarises for `c`, over October 2026 (the month of the
/// tests' `today`, which holds the sessions most tests log).
fn summarize(c: &Context) -> Vec<Stat> {
    GeometryDash::summarize(c, &october())
}

/// The value of the stat labelled `label`.
fn value_of(stats: &[Stat], label: &str) -> String {
    stats
        .iter()
        .find(|s| s.label == label)
        .map(|s| s.value.clone())
        .unwrap_or_else(|| panic!("no stat {label} in {stats:?}"))
}

/// The month view of October 2026.
fn october() -> View {
    View {
        kind: ViewKind::Month,
        start: d("2026-10-01"),
        end: d("2026-10-31"),
    }
}

/// A view of `kind` from `start` to `end`.
fn view(kind: ViewKind, start: &str, end: &str) -> View {
    View {
        kind,
        start: d(start),
        end: d(end),
    }
}

/// A context on Monday 2026-10-19, 08:00, with default settings.
fn ctx(items: Vec<Item>) -> Context {
    ctx_on("2026-10-19", 480, items, vec![])
}

/// A context on Monday 2026-10-19 with `settings`.
fn ctx_with(items: Vec<Item>, settings: Vec<Field>) -> Context {
    ctx_on("2026-10-19", 480, items, settings)
}

/// A number setting.
fn num(key: &str, n: f64) -> Field {
    Field::new(key, FieldValue::Number(n))
}

/// A time setting.
fn time(key: &str, minutes: i32) -> Field {
    Field::new(key, FieldValue::Time(minutes))
}

/// A choices setting.
fn choices(key: &str, options: &[&str]) -> Field {
    Field::new(
        key,
        FieldValue::Choices(options.iter().map(|o| (*o).to_owned()).collect()),
    )
}

/// The `current_level` setting: a ref to the level list entry `level`.
fn current_level(level: &str) -> Field {
    Field::new("current_level", FieldValue::Ref(level.into()))
}

/// What the plugin proposes for `ctx`.
fn plan(ctx: &Context) -> Vec<Proposal> {
    GeometryDash::plan(ctx).expect("plan")
}

/// The proposal with `key`.
fn proposal<'a>(proposals: &'a [Proposal], key: &str) -> &'a Proposal {
    proposals
        .iter()
        .find(|p| p.key == key)
        .unwrap_or_else(|| panic!("no proposal {key} in {proposals:?}"))
}

/// The plan value `key` of a proposal.
fn plan_field<'a>(p: &'a Proposal, key: &str) -> Option<&'a FieldValue> {
    p.plan.iter().find(|f| f.key == key).map(|f| &f.value)
}

/// The proposals whose key belongs to the ISO `week` (`2026-W43`).
fn in_week<'a>(proposals: &'a [Proposal], week: &str) -> Vec<&'a Proposal> {
    let prefix = format!("gd:{week}:");
    proposals
        .iter()
        .filter(|p| p.key.starts_with(&prefix))
        .collect()
}

/// A planned night starting at `start` minutes on `date` and ending at `end`.
fn night(date: &str, start: i32, end: i32) -> Item {
    Item::new(
        "night",
        "core-sleep/night",
        "Sleep",
        d(date),
        Span::new(start, end),
    )
}

/// An event the sessions must avoid.
fn event(id: &str, date: &str, start: i32, end: i32) -> Item {
    Item::new(id, "core/event", "Busy", d(date), Span::new(start, end))
}

/// The item a user gets by accepting `p`.
fn accepted(p: &Proposal) -> Item {
    let mut item = Item::new(
        format!("accepted-{}", p.key),
        &p.type_id,
        &p.title,
        p.date,
        p.planned,
    );
    item.source = Some(p.key.clone());
    item.data.push(PluginData {
        plugin: "geometry-dash".into(),
        plan: p.plan.clone(),
        actual: vec![],
    });
    item
}

/// The check context the host builds for the visible window `from..=to`
/// (D41) out of a whole `calendar`: the window's items plus the plugin's own
/// history request. Tests build their contexts through this, so a rule cannot
/// pass on a context the host never sends.
fn check_context(calendar: &Context, from: Date, to: Date) -> Context {
    let info = GeometryDash::manifest();
    let back = calendar
        .today
        .add_days(-i64::from(info.history.ranges[0].days_back))
        .expect("date");
    let ahead = calendar
        .today
        .add_days(i64::from(info.history.ranges[0].days_ahead))
        .expect("date");
    let in_window = |i: &Item| i.date >= from && i.date <= to;
    let in_history = |i: &Item| {
        info.history.ranges[0].type_ids.contains(&i.type_id) && i.date >= back && i.date <= ahead
    };
    let mut ctx = calendar.clone();
    ctx.horizon_end = to;
    ctx.items.retain(|i| in_window(i) || in_history(i));
    ctx
}

/// What `check` says for the Week view (Monday to Sunday) of today's week.
fn host_check(calendar: &Context) -> Vec<Warning> {
    let week = Week::containing(&calendar.today);
    GeometryDash::check(&check_context(calendar, week.start(), week.end()))
}

/// What `check` says for the Week view of today's week, after the host's
/// output validation accepted it.
fn host_accepts(calendar: &Context) -> Vec<Warning> {
    let warnings = host_check(calendar);
    let week = Week::containing(&calendar.today);
    let window = Some((week.start(), week.end()));
    diurna_host::validate::warnings(&GeometryDash::manifest(), calendar, window, &warnings)
        .expect("the host accepts the warnings");
    warnings
}

// ---- the level list ----

/// The id of the level list.
const LEVELS: &str = "geometry-dash/levels";

/// `ctx` with the level list holding `entries` (key, name, level ID).
fn with_levels(mut ctx: Context, entries: &[(&str, &str, Option<u64>)]) -> Context {
    ctx.collections.retain(|c| c.id != LEVELS);
    ctx.collections.push(Collection {
        id: LEVELS.into(),
        entries: entries
            .iter()
            .map(|(key, name, id)| level_entry(key, name, *id))
            .collect(),
        complete: true,
    });
    ctx
}

/// An entry of the level list.
fn level_entry(key: &str, name: &str, id: Option<u64>) -> Entry {
    let mut fields = vec![Field::new("name", FieldValue::Text(name.into()))];
    if let Some(id) = id {
        fields.push(Field::new("level_id", FieldValue::Number(id as f64)));
    }
    Entry {
        key: key.into(),
        fields,
    }
}

/// A row for a run on the level list entry `level`.
fn ref_row(level: &str, start: f64, end: f64, played: Option<u32>) -> Row {
    with_run(
        Row::new().cell("level", CellValue::Ref(level.into())),
        start,
        end,
        played,
    )
}

/// A session played from 17:00 for `minutes` whose `runs` are the rows `rows`.
fn played_refs(id: &str, date: &str, minutes: i32, rows: Vec<Row>) -> Item {
    let mut item = played_for(id, date, "", minutes);
    item.data[0].actual.clear();
    item.data[0]
        .actual
        .push(Field::new("runs", FieldValue::Rows(rows)));
    item
}
