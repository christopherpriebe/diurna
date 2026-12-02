//! Native unit tests of the climbing plugin, written against the `Plugin`
//! trait (the surface the host calls) where they can, one file per topic.
//!
//! This module holds the fixtures they share: session builders, contexts and
//! the host's check context (D41).

use diurna_sdk::prelude::*;

use crate::Climbing;

mod climbs;
mod grade;
mod manifest;
mod rows;
mod rules;
mod settings;
mod stats;

/// The date written `YYYY-MM-DD`.
fn d(s: &str) -> Date {
    Date::parse(s).expect("valid date")
}

/// A session planned from 17:00 to 18:30 (90 minutes), nothing logged.
fn session(id: &str, date: &str) -> Item {
    Item::new(
        id,
        "climbing/session",
        "Climbing",
        d(date),
        Span::new(1020, 1110),
    )
}

/// A session planned from 17:00 to 18:30 with a `target` grade.
fn targeted(id: &str, date: &str, target: &str) -> Item {
    let mut item = session(id, date);
    item.data.push(PluginData {
        plugin: "climbing".into(),
        plan: vec![Field::new("target", FieldValue::Text(target.into()))],
        actual: vec![],
    });
    item
}

/// A session played from 17:00 for `minutes` with `climbs` logged as rows
/// written in shorthand (see [`shorthand_rows`]).
fn played_for(id: &str, date: &str, climbs: &str, minutes: i32) -> Item {
    let mut item = session(id, date);
    item.actual = Some(Span::new(1020, 1020 + minutes));
    item.data.push(PluginData {
        plugin: "climbing".into(),
        plan: vec![],
        actual: vec![Field::new(
            "climbs",
            FieldValue::Rows(shorthand_rows(climbs)),
        )],
    });
    item
}

/// Rows from a shorthand such as `V4 sent x3, V5 project; 6b+ sent`: entries
/// separated by `;`, `,` or a new line, each a grade, a status word and an
/// optional `xN` count. A part that is missing or not understood is left out of
/// its row, which is then one the plugin cannot read.
fn shorthand_rows(text: &str) -> Vec<Row> {
    text.split([';', ',', '\n'])
        .filter(|entry| !entry.trim().is_empty())
        .map(|entry| {
            let mut row = Row::new();
            let mut words = entry.split_whitespace();
            if let Some(grade) = words.next() {
                row = row.cell("grade", CellValue::Text(grade.into()));
            }
            for word in words {
                match word {
                    "sent" | "project" => row = row.cell("status", CellValue::Choice(word.into())),
                    _ => {
                        if let Some(n) = word.strip_prefix('x').and_then(|n| n.parse::<f64>().ok())
                        {
                            row = row.cell("count", CellValue::Number(n));
                        }
                    }
                }
            }
            row
        })
        .collect()
}

/// A climb to log as a row: grade, status and count (none is once).
type ClimbSpec<'a> = (&'a str, &'a str, Option<u32>);

/// The row for a climb.
fn climb_row((grade, status, count): ClimbSpec) -> Row {
    let row = Row::new()
        .cell("grade", CellValue::Text(grade.into()))
        .cell("status", CellValue::Choice(status.into()));
    match count {
        Some(n) => row.cell("count", CellValue::Number(f64::from(n))),
        None => row,
    }
}

/// A session played from 17:00 for `minutes` whose `climbs` are the rows
/// `climbs`.
fn played_rows(id: &str, date: &str, minutes: i32, climbs: &[ClimbSpec]) -> Item {
    let mut item = played_for(id, date, "", minutes);
    item.data[0].actual[0].value = FieldValue::Rows(climbs.iter().map(|c| climb_row(*c)).collect());
    item
}

/// A 90 minute session with `climbs` logged as shorthand rows.
fn played(id: &str, date: &str, climbs: &str) -> Item {
    played_for(id, date, climbs, 90)
}

/// A context for `today` at 08:00 with a horizon of two weeks. Monday
/// 2026-10-19 starts 2026-W43.
fn ctx_on(today: &str, items: Vec<Item>, settings: Vec<Field>) -> Context {
    let today = d(today);
    Context::new(
        today,
        480,
        today.add_days(13).expect("date"),
        items,
        settings,
    )
}

/// A context on Thursday 2026-10-22 with default settings.
fn ctx(items: Vec<Item>) -> Context {
    ctx_on("2026-10-22", items, vec![])
}

/// A context on Thursday 2026-10-22 with `settings`.
fn ctx_with(items: Vec<Item>, settings: Vec<Field>) -> Context {
    ctx_on("2026-10-22", items, settings)
}

/// What the plugin summarises for `c` over `view`.
fn stats_in(c: &Context, view: &View) -> Vec<Stat> {
    Climbing::summarize(c, view)
}

/// The value of the stat labelled `label`.
fn value_of(stats: &[Stat], label: &str) -> String {
    stats
        .iter()
        .find(|s| s.label == label)
        .map(|s| s.value.clone())
        .unwrap_or_else(|| panic!("no stat {label} in {stats:?}"))
}

/// A number setting.
fn num(key: &str, n: f64) -> Field {
    Field::new(key, FieldValue::Number(n))
}

/// A choice setting.
fn choice(key: &str, value: &str) -> Field {
    Field::new(key, FieldValue::Choice(value.into()))
}

/// The check context the host builds for the visible window `from..=to`
/// (D41) out of a whole `calendar`: the window's items plus the plugin's own
/// history request. Tests build their contexts through this, so a rule cannot
/// pass on a context the host never sends.
fn check_context(calendar: &Context, from: Date, to: Date) -> Context {
    let info = Climbing::manifest();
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
    Climbing::check(&check_context(calendar, week.start(), week.end()))
}

/// What `check` says for the Week view of today's week, after the host's
/// output validation accepted it.
fn host_accepts(calendar: &Context) -> Vec<Warning> {
    let warnings = host_check(calendar);
    let week = Week::containing(&calendar.today);
    let window = Some((week.start(), week.end()));
    diurna_host::validate::warnings(&Climbing::manifest(), calendar, window, &warnings)
        .expect("the host accepts the warnings");
    warnings
}
