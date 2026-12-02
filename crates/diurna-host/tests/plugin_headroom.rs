//! Headroom of the in-tree plugins on the limits (D66, TD-10): the sample,
//! running, geometry-dash and climbing plugins, built the way the app builds
//! them (`diurna_wasm_build::build_plugin`, the optimised `plugin` profile),
//! must run every hook they declare within a tenth of the fuel and of the
//! wall-clock time of a call, over a realistic history: months of sessions
//! in a real store, the contexts built by the host's own `ContextBuilder`.
//!
//! The fuel check is exact and deterministic: the runtimes run under a tenth
//! of [`FUEL_PER_CALL`] (so a migration call, which gets ten times a call's
//! fuel, has a tenth of its budget), and any call that needs more fails the
//! test. The time check takes the fastest of three runs of each call, so a
//! busy machine does not fail it, and compares it with a tenth of the
//! [`CALL_DEADLINE`] (a tenth of ten times that for migration calls).
//!
//! Measured when this was written (fuel of the heaviest call of each plugin,
//! against the 100 million of a call, or the 1 billion of a migration call):
//! sample 0.6 million, running 1.9 million, geometry-dash 3.8 million,
//! climbing 2.6 million. Every call takes a few milliseconds at most. The
//! `upgrade` hook is measured on the sample, the one in-tree plugin that
//! implements it (D66: the others carry no upgrade of old data).
//!
//! Needs the target (`rustup target add wasm32-wasip2`); the test fails with
//! that hint when it is missing, unless `DIURNA_SKIP_WASM=1` is set.

use std::time::{Duration, Instant};

use diurna_host::{
    CalendarSource, CallLimits, ContextBuilder, LogBuffer, Moment, PassRequest, Registry, Reply,
    WasmEngine, WasmRuntime, CALL_DEADLINE, FUEL_PER_CALL, MIGRATION_BUDGET_FACTOR,
};
use diurna_sdk::prelude::*;
use diurna_sdk::{Invocation, Stored};
use diurna_store::{CollectionRules, NewItem, Store};

/// Monday 2026-10-12, 10:00: the day the scenarios happen on.
fn moment() -> Moment {
    Moment {
        today: day(0),
        now: 600,
        now_ms: 0,
    }
}

/// The date `offset` days from today.
fn day(offset: i64) -> Date {
    Date::new(2026, 10, 12)
        .and_then(|d| d.add_days(offset))
        .unwrap()
}

/// A plugin as a runtime under a tenth of the budgets, with a calendar.
struct Rig {
    id: &'static str,
    registry: Registry,
    store: Store,
    /// An item of the plugin's type, for the commands that act on one.
    selected: Option<(String, Date)>,
    /// What the hooks that take no calendar context are given.
    extras: Extras,
}

/// The inputs of the hooks that do not take a context.
#[derive(Default)]
struct Extras {
    parse: Option<ParseInput>,
    validate: Option<(Owner, Field)>,
    upgrade: Vec<Stored>,
    /// The id of the extension `timing` is called for.
    timing: Option<&'static str>,
}

/// The limits the headroom is measured under: a tenth of the fuel of a call,
/// and a deadline that a loaded machine does not reach (time is measured
/// separately, see [`measure`]).
fn tenth() -> CallLimits {
    CallLimits {
        fuel: FUEL_PER_CALL / 10,
        deadline: Duration::from_secs(30),
        ..CallLimits::default()
    }
}

impl Rig {
    /// Builds `plugin_dir` and registers it with a store as its calendar.
    /// `None` when `DIURNA_SKIP_WASM=1` skips the build.
    fn new(
        id: &'static str,
        plugin_dir: &str,
        artifact: &str,
        store: Store,
        selected: Option<(String, Date)>,
        extras: Extras,
    ) -> Option<Rig> {
        let bytes = diurna_wasm_build::build_plugin(plugin_dir, artifact)?;
        let engine = WasmEngine::with_limits(tenth()).unwrap();
        // Loading runs under ten times the limits, which is the fuel of a
        // whole call: the plugin loads within a tenth of its load budget.
        let runtime = WasmRuntime::with_log_buffer(&engine, &bytes, &LogBuffer::default())
            .unwrap_or_else(|e| panic!("{id} does not load within a tenth of its budget: {e}"));
        let registry = Registry::new();
        registry.register(runtime).unwrap();
        Some(Rig {
            id,
            registry,
            store,
            selected,
            extras,
        })
    }

    fn builder(&self) -> ContextBuilder<'_> {
        ContextBuilder::new(&self.registry, &self.store as &dyn CalendarSource)
    }

    /// Runs every hook the plugin declares; each call must finish with a
    /// reply and stay within a tenth of its budgets.
    fn exercise(&self) {
        let info = self.registry.info(self.id).unwrap();
        let week = Week::containing(&day(0));
        let window = (week.start(), week.end());
        let view = View::week_of(day(0));
        let pass = self
            .builder()
            .pass_for(
                moment(),
                &[],
                &PassRequest {
                    plan: &[self.id],
                    summarize: &[self.id],
                    check: Some(window),
                    ..PassRequest::default()
                },
            )
            .unwrap();
        let plan_ctx = pass.plan_context(self.id).unwrap().context;
        for &hook in &info.hooks {
            let what = |name: &str| format!("{} / {name}", self.id);
            match hook {
                Hook::Timing => {
                    // `Registry::timing_batch` has nothing to call with no items.
                    assert!(!plan_ctx.items.is_empty(), "items to time");
                    let extension = self.extras.timing.expect("a timing extension");
                    measure(&what("timing"), 1, || {
                        let out = self
                            .registry
                            .timing_batch(self.id, 0, extension, &plan_ctx.items, &[])
                            .unwrap();
                        assert!(out.error.is_none(), "{:?}", out.error);
                    });
                }
                Hook::Plan => measure(&what("plan"), 1, || {
                    let out = self.registry.plan(self.id, 0, &plan_ctx).unwrap();
                    assert!(out.error.is_none(), "{:?}", out.error);
                }),
                Hook::Check => {
                    let checks = pass.check_contexts();
                    let (_, ctx) = checks
                        .contexts
                        .iter()
                        .find(|(id, _)| id == self.id)
                        .expect("a check context");
                    measure(&what("check"), 1, || {
                        let out = self.registry.check(self.id, 0, ctx, Some(window)).unwrap();
                        assert!(out.error.is_none(), "{:?}", out.error);
                    });
                }
                Hook::Summarize => {
                    let ctx = pass.summarize_context(self.id).unwrap().context;
                    measure(&what("summarize"), 1, || {
                        let out = self.registry.summarize(self.id, 0, &ctx, &view).unwrap();
                        assert!(out.error.is_none(), "{:?}", out.error);
                    });
                }
                Hook::Parse => {
                    let input = self.extras.parse.as_ref().expect("a parse input");
                    measure(&what("parse"), 1, || {
                        let reply = self.registry.parse(self.id, 0, input).unwrap();
                        assert_done(&reply);
                    });
                }
                Hook::Command => {
                    assert!(!info.commands.is_empty(), "commands to prepare");
                    self.commands(&info, &what("command"));
                }
                Hook::Validate => {
                    let (owner, field) = self.extras.validate.as_ref().expect("a field");
                    measure(&what("validate"), 1, || {
                        let reply = self.registry.validate(self.id, 0, owner, field).unwrap();
                        assert_done(&reply);
                    });
                }
                Hook::Upgrade => {
                    assert!(!self.extras.upgrade.is_empty(), "values to upgrade");
                    measure(&what("upgrade"), MIGRATION_BUDGET_FACTOR, || {
                        let reply = self
                            .registry
                            .upgrade(self.id, 0, &self.extras.upgrade)
                            .unwrap();
                        assert_done(&reply);
                    });
                }
            }
        }
    }

    /// Prepares every command of the plugin.
    fn commands(&self, info: &Info, what: &str) {
        for command in &info.commands {
            let selected = match command.target {
                CommandTarget::Item => self.selected.as_ref().map(|(id, d)| (id.as_str(), *d)),
                _ => None,
            };
            let built = self
                .builder()
                .command_context(moment(), &[], self.id, selected)
                .unwrap();
            let name = format!("{what} {}", command.id);
            let inv = Invocation {
                command: command.id.clone(),
                item: built.item,
                day: (command.target == CommandTarget::Day).then_some(day(0)),
                ctx: built.context,
            };
            measure(&name, 1, || {
                let reply = self.registry.prepare(self.id, 0, &inv).unwrap();
                assert_done(&reply);
            });
        }
    }
}

/// Asserts that the plugin was called and answered (see [`Reply::Done`]).
fn assert_done<T: std::fmt::Debug>(reply: &Reply<T>) {
    assert!(matches!(reply, Reply::Done(_)), "{reply:?}");
}

/// Runs `call` three times and checks the fastest against a tenth of the
/// deadline of `factor` calls. Fuel is checked by the runtime's limits.
fn measure(what: &str, factor: u32, mut call: impl FnMut()) {
    let allowed = CALL_DEADLINE * factor / 10;
    let mut best = Duration::MAX;
    for _ in 0..3 {
        let started = Instant::now();
        call();
        best = best.min(started.elapsed());
    }
    eprintln!("{what}: {best:?} of {allowed:?}");
    assert!(
        best <= allowed,
        "{what} took {best:?}, over a tenth of its deadline ({allowed:?})"
    );
}

/// Creates an item of `type_id` on `offset` days from today with its logged
/// time and fields, and returns its id.
fn add(
    store: &mut Store,
    type_id: &str,
    title: &str,
    offset: i64,
    (start, minutes): (i32, i32),
    actual: Option<Span>,
    fields: &[(&str, &str, Phase, FieldValue)],
) -> String {
    let date = day(offset);
    let id = store
        .create_item(&NewItem::one_off(type_id, title, date, start, minutes))
        .unwrap();
    if let Some(span) = actual {
        store.set_actual(&id, date, span).unwrap();
    }
    for (plugin, key, phase, value) in fields {
        store
            .set_field(&id, Some(date), plugin, key, *phase, value)
            .unwrap();
    }
    id
}

fn num(n: f64) -> FieldValue {
    FieldValue::Number(n)
}

fn text(s: &str) -> FieldValue {
    FieldValue::Text(s.into())
}

fn sample_rig() -> Option<Rig> {
    let mut store = Store::open_in_memory().unwrap();
    let mut last = None;
    // Three weeks around today: four tasks and an event a day.
    for offset in -14..=7 {
        for (n, start) in [480, 600, 780, 900].into_iter().enumerate() {
            let past = offset < 0;
            let id = add(
                &mut store,
                "sample/task",
                &format!("Task {offset}/{n}"),
                offset,
                (start, 30),
                past.then(|| Span::new(start, start + 25)),
                &[("sample", "effort", Phase::Plan, num(3.0 + n as f64))],
            );
            last = Some((id, day(offset)));
        }
        add(
            &mut store,
            "core/event",
            "Meeting",
            offset,
            (660, 60),
            None,
            &[],
        );
    }
    let rules = CollectionRules::new(Vec::<String>::new(), 100);
    for n in 0..20 {
        store
            .put_collection_entry(
                "sample",
                "sample/tags",
                &rules,
                None,
                &[Field::new("label", text(&format!("Tag {n}")))],
            )
            .unwrap();
    }
    let extras = Extras {
        timing: Some("sample/buffer"),
        upgrade: (0..150)
            .map(|n| Stored {
                owner: Owner::Setting,
                key: "max_minutes".into(),
                value: FieldValue::Duration(60 * (30 + n)),
            })
            .collect(),
        parse: Some(ParseInput {
            text: "sample review 2pm".into(),
            today: day(0),
            now: 600,
            selected: day(0),
            core: CoreReading {
                date: day(0),
                planned: Some(Span::new(840, 900)),
                words: vec!["sample".into(), "review".into()],
            },
            settings: vec![],
        }),
        ..Extras::default()
    };
    Rig::new(
        "sample",
        "sample",
        "diurna_sample_plugin.wasm",
        store,
        last,
        extras,
    )
}

fn running_rig() -> Option<Rig> {
    let mut store = Store::open_in_memory().unwrap();
    let kinds = ["easy", "tempo", "easy", "long"];
    let mut last = None;
    // Thirteen weeks of four runs a week, plus a week ahead; the plugin asks
    // for four weeks back, the store holds three months.
    for week in -13..=1_i64 {
        for (n, kind) in kinds.iter().enumerate() {
            let offset = week * 7 + [0, 2, 4, 6][n];
            let km = 6.0 + (week + 13) as f64 * 0.3 + n as f64 * 2.0;
            let past = offset < 0;
            let mut fields = vec![
                (
                    "running",
                    "type",
                    Phase::Plan,
                    FieldValue::Choice((*kind).into()),
                ),
                ("running", "distance", Phase::Plan, num(km)),
                ("running", "pace", Phase::Plan, FieldValue::Duration(330)),
                ("running", "warmup", Phase::Plan, num(10.0)),
                ("running", "cooldown", Phase::Plan, num(5.0)),
            ];
            if past {
                fields.push(("running", "distance", Phase::Actual, num(km + 0.2)));
                fields.push(("running", "pace", Phase::Actual, FieldValue::Duration(325)));
                fields.push(("running", "effort", Phase::Actual, num(6.0)));
            }
            let id = add(
                &mut store,
                "running/run",
                "Run",
                offset,
                (420, (km * 5.5) as i32),
                past.then(|| Span::new(420, 420 + (km * 5.4) as i32)),
                &fields,
            );
            last = Some((id, day(offset)));
        }
        // Meetings and a late-night block in the way of the plan.
        for d in 0..7 {
            add(
                &mut store,
                "core/event",
                "Meeting",
                week * 7 + d,
                (600, 60),
                None,
                &[],
            );
        }
    }
    Rig::new(
        "running",
        "running",
        "diurna_running_plugin.wasm",
        store,
        last,
        Extras {
            timing: Some("running/prep"),
            ..Extras::default()
        },
    )
}

/// Rows of a Geometry Dash session in the current format: levels as refs.
fn gd_rows(levels: &[String], n: usize, count: usize) -> FieldValue {
    FieldValue::Rows(
        (0..count)
            .map(|r| {
                let start = if (n + r).is_multiple_of(3) { 0.0 } else { 10.0 };
                Row::new()
                    .cell(
                        "level",
                        CellValue::Ref(levels[(n + r * 5) % levels.len()].clone()),
                    )
                    .cell("start", CellValue::Number(start))
                    .cell("end", CellValue::Number(start + 15.0 + (n % 40) as f64))
            })
            .collect(),
    )
}

fn gd_rig() -> Option<Rig> {
    let mut store = Store::open_in_memory().unwrap();
    let rules = CollectionRules::new(["level_id"], 5000);
    let levels: Vec<String> = (0..25)
        .map(|n| {
            store
                .put_collection_entry(
                    "geometry-dash",
                    "geometry-dash/levels",
                    &rules,
                    None,
                    &[
                        Field::new("name", text(&format!("Level {n}"))),
                        Field::new("level_id", num(5_000_000.0 + n as f64)),
                    ],
                )
                .unwrap()
                .key
        })
        .collect();
    let mut last = None;
    // Six months of four sessions a week, and a week ahead.
    let mut n = 0;
    for offset in -182..=7_i64 {
        if offset.rem_euclid(7) % 2 == 1 {
            continue;
        }
        let past = offset < 0;
        let id = add(
            &mut store,
            "geometry-dash/practice",
            "Session",
            offset,
            (1020, 45),
            past.then(|| Span::new(1020, 1065)),
            &if past {
                vec![(
                    "geometry-dash",
                    "runs",
                    Phase::Actual,
                    gd_rows(&levels, n, 2 + n % 2),
                )]
            } else {
                vec![
                    (
                        "geometry-dash",
                        "level",
                        Phase::Plan,
                        FieldValue::Ref(levels[n % 25].clone()),
                    ),
                    ("geometry-dash", "focus", Phase::Plan, text("Push past 52%")),
                ]
            },
        );
        last = Some((id, day(offset)));
        n += 1;
    }
    let runs = gd_rows(&levels, 3, 20);
    Rig::new(
        "geometry-dash",
        "geometry-dash",
        "diurna_geometry_dash_plugin.wasm",
        store,
        last,
        Extras {
            validate: Some((
                Owner::ItemType("geometry-dash/practice".into()),
                Field::new("runs", runs),
            )),
            ..Extras::default()
        },
    )
}

fn climbing_rig() -> Option<Rig> {
    let mut store = Store::open_in_memory().unwrap();
    let grades = ["V3", "V4", "V4", "V5", "6b+", "6c", "7a"];
    let mut last = None;
    // Fifteen weeks, three sessions a week.
    for (n, offset) in (-105..=7_i64)
        .filter(|o| [0, 2, 5].contains(&o.rem_euclid(7)))
        .enumerate()
    {
        let past = offset < 0;
        let rows = FieldValue::Rows(
            (0..6)
                .map(|r| {
                    Row::new()
                        .cell(
                            "grade",
                            CellValue::Text(grades[(n + r) % grades.len()].into()),
                        )
                        .cell(
                            "status",
                            CellValue::Choice(if r % 4 == 3 { "project" } else { "sent" }.into()),
                        )
                        .cell("count", CellValue::Number(1.0 + (r % 3) as f64))
                })
                .collect(),
        );
        let id = add(
            &mut store,
            "climbing/session",
            "Climbing",
            offset,
            (1080, 90),
            past.then(|| Span::new(1080, 1165)),
            &if past {
                vec![("climbing", "climbs", Phase::Actual, rows)]
            } else {
                vec![("climbing", "target", Phase::Plan, text("V5"))]
            },
        );
        last = Some((id, day(offset)));
    }
    Rig::new(
        "climbing",
        "climbing",
        "diurna_climbing_plugin.wasm",
        store,
        last,
        Extras {
            validate: Some((
                Owner::ItemType("climbing/session".into()),
                Field::new(
                    "climbs",
                    FieldValue::Rows(
                        (0..20)
                            .map(|r| {
                                Row::new()
                                    .cell("grade", CellValue::Text(grades[r % grades.len()].into()))
                                    .cell("status", CellValue::Choice("sent".into()))
                            })
                            .collect(),
                    ),
                ),
            )),
            ..Extras::default()
        },
    )
}

#[test]
fn every_in_tree_plugin_stays_within_a_tenth_of_its_budgets() {
    let rigs = [sample_rig(), running_rig(), gd_rig(), climbing_rig()];
    for rig in rigs.into_iter().flatten() {
        rig.exercise();
    }
}
