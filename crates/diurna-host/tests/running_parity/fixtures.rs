//! A runner's calendar as plain items: weeks of logged and planned runs,
//! nights of sleep and unrelated events, in the shape the host stores them.

use diurna_sdk::prelude::*;

/// Parses `s` (`YYYY-MM-DD`) as a date.
///
/// # Panics
///
/// If `s` is not a valid date.
pub fn d(s: &str) -> Date {
    Date::parse(s).expect("valid date")
}

/// A logged run: km, effort and pace in seconds per km.
#[derive(Clone, Copy)]
pub struct Logged {
    km: f64,
    effort: f64,
    pace: u32,
}

/// One run of a week: weekday offset from Monday, type, planned km, planned
/// pace (seconds per km), start minute, what was logged, and warm-up and
/// cool-down minutes.
pub struct Spec {
    day: i64,
    kind: &'static str,
    km: f64,
    pace: u32,
    start: i32,
    logged: Option<Logged>,
    prep: Option<(f64, f64)>,
}

/// A run on `day` (offset from Monday) of `kind` for `km`, planned at 6:00 min/km
/// from 07:00, with what was `logged` as `(km, effort, pace)`.
pub fn spec(day: i64, kind: &'static str, km: f64, logged: Option<(f64, f64, u32)>) -> Spec {
    Spec {
        day,
        kind,
        km,
        pace: 360,
        start: 7 * 60,
        logged: logged.map(|(km, effort, pace)| Logged { km, effort, pace }),
        prep: None,
    }
}

impl Spec {
    /// Starts the run at minute `start` of the day.
    pub fn at(mut self, start: i32) -> Spec {
        self.start = start;
        self
    }

    /// Gives the run a warm-up and a cool-down of these many minutes.
    pub fn prep(mut self, warmup: f64, cooldown: f64) -> Spec {
        self.prep = Some((warmup, cooldown));
        self
    }
}

/// The run items of the week starting on `monday`. Planned runs accepted from
/// a proposal get its key as `source`.
pub fn week(monday: &str, specs: Vec<Spec>) -> Vec<Item> {
    let monday = d(monday);
    let key = Week::containing(&monday).key();
    // The planner's naming: `long`, `tempo`, `intervals`, `easy-1`, `easy-2`.
    let mut easy = 0;
    specs
        .into_iter()
        .enumerate()
        .map(|(n, s)| {
            let date = monday.add_days(s.day).expect("date");
            let minutes = (s.km * f64::from(s.pace) / 60.0).round() as i32;
            let mut item = Item::new(
                format!("run-{date}-{n}"),
                "running/run",
                "Run",
                date,
                Span::new(s.start, s.start + minutes),
            );
            let name = if s.kind == "easy" {
                easy += 1;
                format!("easy-{easy}")
            } else {
                s.kind.to_owned()
            };
            item.source = Some(format!("run:{key}:{name}"));
            let mut plan = vec![
                Field::new("type", FieldValue::Choice(s.kind.into())),
                Field::new("distance", FieldValue::Number(s.km)),
                Field::new("pace", FieldValue::Duration(s.pace)),
            ];
            if let Some((warmup, cooldown)) = s.prep {
                plan.push(Field::new("warmup", FieldValue::Number(warmup)));
                plan.push(Field::new("cooldown", FieldValue::Number(cooldown)));
            }
            let mut actual = vec![];
            if let Some(l) = s.logged {
                actual = vec![
                    Field::new("distance", FieldValue::Number(l.km)),
                    Field::new("pace", FieldValue::Duration(l.pace)),
                    Field::new("effort", FieldValue::Number(l.effort)),
                ];
                let took = (l.km * f64::from(l.pace) / 60.0).round() as i32;
                item.actual = Some(Span::new(s.start + 3, s.start + 3 + took));
            }
            item.data = vec![
                // Another plugin's data on the same item must stay out of
                // the runner's numbers.
                PluginData {
                    plugin: "strava".into(),
                    plan: vec![Field::new("distance", FieldValue::Number(99.0))],
                    actual: vec![Field::new("distance", FieldValue::Number(98.0))],
                },
                PluginData {
                    plugin: "running".into(),
                    plan,
                    actual,
                },
            ];
            item
        })
        .collect()
}

/// A planned night of sleep per day from `from` to `to`, with bedtimes that
/// vary from 23:00 to 01:30 so some nights run past midnight (start at or
/// after 1440).
pub fn nights(from: &str, to: &str) -> Vec<Item> {
    let (from, to) = (d(from), d(to));
    let mut out = vec![];
    let mut day = from;
    let mut n = 0;
    while day <= to {
        let start = [1380, 1410, 1440, 1470, 1500, 1530, 1440][n % 7];
        let mut item = Item::new(
            format!("night-{day}"),
            "core-sleep/night",
            "Sleep",
            day,
            Span::new(start, start + 450 + (n as i32 % 3) * 15),
        );
        item.data = vec![PluginData {
            plugin: "core-sleep".into(),
            plan: vec![Field::new("quality", FieldValue::Number(3.0 + n as f64))],
            actual: vec![],
        }];
        out.push(item);
        day = day.add_days(1).expect("date");
        n += 1;
    }
    out
}

/// An item of any other type, `[start, end)` minutes on `date`.
pub fn other(id: &str, type_id: &str, date: &str, start: i32, end: i32) -> Item {
    Item::new(id, type_id, id, d(date), Span::new(start, end))
}

/// Events and blocks around the runs, partly past midnight, plus an item of a
/// type the plugin never asks to see.
pub fn clutter(prefix: &str, dates: &[&str]) -> Vec<Item> {
    let mut out = vec![];
    for (n, date) in dates.iter().enumerate() {
        out.push(other(
            &format!("{prefix}-work-{n}"),
            "core/block",
            date,
            540,
            1020,
        ));
        out.push(other(
            &format!("{prefix}-dinner-{n}"),
            "core/event",
            date,
            1110 + (n as i32 % 3) * 30,
            1200,
        ));
    }
    // A party that ends at 02:00 the next day.
    out.push(other(
        &format!("{prefix}-party"),
        "core/event",
        dates[0],
        1260,
        1560,
    ));
    let mut todo = other(&format!("{prefix}-todo"), "core/task", dates[0], 600, 630);
    todo.data = vec![PluginData {
        plugin: "other-todos".into(),
        plan: vec![Field::new(
            "note",
            FieldValue::Text("not for running".into()),
        )],
        actual: vec![Field::new("done", FieldValue::Flag(true))],
    }];
    out.push(todo);
    out
}

/// Four weeks of history for a runner who is mid-way through W43 (Wednesday
/// 2026-10-21). W40 was a cutback week (24 of 24 km); W41 33.5 km; W42 31.5
/// of 32 km at effort 7; this week two accepted runs (the logged tempo run
/// `run:2026-W43:tempo` and the planned `run:2026-W43:easy-1`), the long run
/// still to be proposed.
pub fn runner_history() -> Vec<Item> {
    let mut items = vec![];
    items.extend(week(
        "2026-09-28",
        vec![
            spec(1, "easy", 8.0, Some((8.0, 4.0, 370))),
            spec(3, "easy", 8.0, Some((8.0, 5.0, 365))),
            spec(6, "long", 8.0, Some((8.0, 5.0, 380))).at(8 * 60),
        ],
    ));
    items.extend(week(
        "2026-10-05",
        vec![
            spec(1, "tempo", 11.0, Some((10.5, 7.0, 330))).at(6 * 60 + 30),
            spec(3, "easy", 11.0, Some((11.0, 5.0, 365))).at(18 * 60 + 15),
            spec(6, "long", 12.0, Some((12.0, 6.0, 375))).at(8 * 60 + 30),
        ],
    ));
    items.extend(week(
        "2026-10-12",
        vec![
            spec(1, "intervals", 9.0, Some((9.0, 8.0, 335))),
            spec(3, "easy", 10.0, Some((10.0, 5.0, 360))).at(19 * 60),
            spec(6, "long", 13.0, Some((12.5, 7.0, 372))).at(9 * 60),
        ],
    ));
    items.extend(week(
        "2026-10-19",
        vec![
            spec(1, "tempo", 8.0, Some((8.0, 7.0, 325))),
            spec(3, "easy", 12.0, None).at(18 * 60).prep(10.0, 5.0),
        ],
    ));
    items
}

/// Everything around the runs for [`runner_history`], 2026-09-26 to 10-30.
pub fn surroundings() -> Vec<Item> {
    let mut items = nights("2026-09-26", "2026-10-30");
    items.extend(clutter(
        "w",
        &["2026-10-20", "2026-10-21", "2026-10-22", "2026-10-26"],
    ));
    items.extend(clutter("p", &["2026-10-07", "2026-10-14", "2026-10-15"]));
    items
}
/// A number field.
pub fn num(key: &str, n: f64) -> Field {
    Field::new(key, FieldValue::Number(n))
}

/// A flag field.
pub fn flag(key: &str, on: bool) -> Field {
    Field::new(key, FieldValue::Flag(on))
}
