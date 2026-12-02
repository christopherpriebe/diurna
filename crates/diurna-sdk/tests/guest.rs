//! Native tests of the guest glue behind `diurna_sdk::export!`: conversions
//! between the generated WIT types and the SDK types, and the adapter that
//! delegates the WIT exports to a `Plugin`. Run with
//! `cargo test -p diurna-sdk --features guest`.
#![cfg(feature = "guest")]

use diurna_sdk::guest::bindings::diurna::plugin::types as wit_types;
use diurna_sdk::guest::bindings::exports::diurna::plugin::{
    commands, commands::Guest as _, extension, extension::Guest as _, manifest,
    manifest::Guest as _, migrate, migrate::Guest as _, parser, parser::Guest as _, planner,
    planner::Guest as _, rules, rules::Guest as _, stats, stats::Guest as _, validator,
    validator::Guest as _,
};
use diurna_sdk::guest::{Adapter, ConvertError};
use std::cell::RefCell;
use std::rc::Rc;

use diurna_sdk::log;
use diurna_sdk::prelude::*;

fn day() -> Date {
    Date::new(2026, 10, 12).expect("valid date")
}

fn rich_item() -> Item {
    let mut item = Item::new("i1", "t/run", "Run", day(), Span::new(-30, 1500));
    item.actual = Some(Span::new(10, 20));
    item.occupied = Span::new(-60, 1600);
    item.source = Some("run:2026-W42:long".into());
    item.data.push(PluginData {
        plugin: "t".into(),
        plan: vec![
            Field::new("n", FieldValue::Number(1.5)),
            Field::new("t", FieldValue::Text("x".into())),
            Field::new("d", FieldValue::Duration(90)),
            Field::new("c", FieldValue::Choice("a".into())),
            Field::new("f", FieldValue::Flag(true)),
            Field::new("day", FieldValue::Day(day())),
        ],
        actual: vec![Field::new(
            "s",
            FieldValue::Segments(vec![Segment::new("shower", 10)]),
        )],
    });
    item
}

fn rows_value() -> FieldValue {
    FieldValue::Rows(vec![
        Row::new()
            .cell("level", CellValue::Text("Bloodbath".into()))
            .cell("start", CellValue::Number(0.0)),
        Row::new().cell("day", CellValue::Day(day())),
    ])
}

fn ctx() -> Context {
    Context {
        today: day(),
        now: 615,
        horizon_end: day().add_days(14).expect("date"),
        items: vec![rich_item()],
        settings: vec![Field::new("pace", FieldValue::Duration(300))],
        dismissed: vec!["run:2026-W41:easy".into()],
        collections: vec![Collection {
            id: "t/levels".into(),
            entries: vec![Entry {
                key: "e1".into(),
                fields: vec![Field::new("name", FieldValue::Text("Bloodbath".into()))],
            }],
            complete: false,
        }],
    }
}

fn view() -> View {
    View {
        kind: ViewKind::Month,
        start: Date::new(2026, 10, 1).expect("date"),
        end: Date::new(2026, 10, 31).expect("date"),
    }
}

fn info() -> Info {
    Info::new("t", "Test", "1.2.3")
        .item_type(
            ItemType::new("run", "Run", "#e8590c")
                .layer(Layer::Marker)
                .default_minutes(45)
                .field("kind", Kind::choice(["easy", "long"]), Phase::Plan)
                .field(
                    "km",
                    Kind::number().unit("km").range(1.0, 100.0),
                    Phase::Both,
                )
                .field("steps", Kind::segments(), Phase::Actual),
        )
        .item_type(ItemType::new("night", "Night", "#000000").layer(Layer::Background))
        .item_type(ItemType::new("task", "Task", "#ffffff").layer(Layer::Block))
        .history(["t/run", "core/event"], 28, 14)
        .history_range(["*"], 1, 2)
        .hooks(Hook::CLASSIC.iter().copied())
}

/// A manifest using every new part of the 0.2 shape.
fn rich_info() -> Info {
    let columns = Kind::rows()
        .column(
            ColumnDef::new("level", CellKind::text())
                .required()
                .help("Name")
                .placeholder("Bloodbath"),
        )
        .column(ColumnDef::new(
            "level_id",
            Kind::number().min(1.0).step(1.0),
        ))
        .column(ColumnDef::new(
            "played",
            Kind::duration().minutes().range(0, 3600),
        ))
        .column(
            ColumnDef::new("status", CellKind::choice(["a", "b"]))
                .default(CellValue::Choice("a".into())),
        )
        .column(ColumnDef::new("tags", CellKind::choices(["x", "y"])))
        .column(ColumnDef::new("at", CellKind::Time))
        .column(ColumnDef::new("on", CellKind::Day))
        .column(ColumnDef::new("flag", CellKind::Flag))
        .column(ColumnDef::new("parts", CellKind::Segments))
        .column(ColumnDef::new("lvl", CellKind::reference("t/levels")))
        .max_rows(50)
        .unique(["level"]);
    Info::new("t", "Test", "1.2.3")
        .item_type(
            ItemType::new("run", "Run", "#e8590c")
                .field_def(FieldDef::new("runs", columns, Phase::Both).help("Your runs"))
                .field("pace", Kind::duration().unit("/km"), Phase::Both)
                .field("notes", Kind::text().multiline(), Phase::Plan)
                .field("days", Kind::choices(["mon", "tue"]), Phase::Plan)
                .field("at", Kind::time(), Phase::Plan)
                .field("lvl", Kind::reference("t/levels"), Phase::Plan),
        )
        .extension(ExtensionDef::new("ext").applies_to(["*"]).field(
            "s",
            Kind::segments(),
            Phase::Plan,
        ))
        .setting(
            FieldDef::setting("bedtime", Kind::time())
                .label("Bed time")
                .placeholder("23:00")
                .default(FieldValue::Time(1380)),
        )
        .setting(
            FieldDef::setting(
                "rows",
                Kind::rows().column(ColumnDef::new("a", CellKind::Day)),
            )
            .default(FieldValue::Rows(vec![])),
        )
        .collection(
            CollectionDef::new("levels", "Levels", "name")
                .field("name", Kind::text())
                .field("level_id", Kind::number().min(1.0).step(1.0))
                .unique(["level_id"])
                .max_entries(500),
        )
        .reads("other/things")
        .parse_keywords(["gd"])
        .command(
            CommandDef::new("log", "Log a run")
                .keywords(["run", "log"])
                .target(CommandTarget::Item),
        )
        .command(CommandDef::new("day", "Day thing").target(CommandTarget::Day))
        .permission("net:example.org")
        .hooks([
            Hook::Timing,
            Hook::Parse,
            Hook::Command,
            Hook::Validate,
            Hook::Upgrade,
        ])
}

fn proposal() -> Proposal {
    Proposal::new("k", "t/run", "Run", day(), Span::new(420, 480), "because")
        .field("km", FieldValue::Number(5.0))
        .mode(Mode::Standing)
}

fn reading() -> Reading {
    Reading {
        score: 0.75,
        type_id: "t/run".into(),
        title: "Run".into(),
        date: day(),
        planned: Some(Span::new(60, 120)),
        plan: vec![Field::new("km", FieldValue::Number(5.0))],
        summary: "A run".into(),
    }
}

fn parse_input() -> ParseInput {
    ParseInput {
        text: "gd bloodbath 0-52".into(),
        today: day(),
        now: 615,
        selected: day().add_days(1).expect("date"),
        core: CoreReading {
            date: day(),
            planned: Some(Span::new(1200, 1260)),
            words: vec!["gd".into(), "bloodbath".into()],
        },
        settings: vec![Field::new("pace", FieldValue::Duration(300))],
    }
}

fn all_edits() -> Vec<Edit> {
    vec![
        Edit::SetField(FieldEdit {
            item_id: "i1".into(),
            phase: Phase::Actual,
            field: Field::new("runs", rows_value()),
        }),
        Edit::ClearField(FieldClear {
            item_id: "i1".into(),
            phase: Phase::Both,
            key: "runs".into(),
        }),
        Edit::SetSetting(Field::new("bedtime", FieldValue::Time(1380))),
        Edit::ClearSetting("bedtime".into()),
        Edit::PutEntry(EntryPut {
            collection: "t/levels".into(),
            key: Some("e1".into()),
            fields: vec![Field::new("name", FieldValue::Text("x".into()))],
        }),
        Edit::PutEntry(EntryPut {
            collection: "t/levels".into(),
            key: None,
            fields: vec![],
        }),
        Edit::DeleteEntry(EntryDelete {
            collection: "t/levels".into(),
            key: "e1".into(),
        }),
        Edit::CreateItem(proposal()),
        Edit::LogActual(ActualEdit {
            item_id: "i1".into(),
            actual: Span::new(425, 490),
        }),
    ]
}

fn invocation() -> Invocation {
    Invocation {
        command: "log".into(),
        item: Some(rich_item()),
        day: Some(day()),
        ctx: ctx(),
    }
}

struct Fixture;

impl Plugin for Fixture {
    const HOOKS: &'static [Hook] = &[
        Hook::Timing,
        Hook::Plan,
        Hook::Check,
        Hook::Summarize,
        Hook::Parse,
        Hook::Command,
        Hook::Validate,
        Hook::Upgrade,
    ];

    fn describe() -> Info {
        info()
    }

    fn timing(extension_id: &str, item: &Item, settings: &[Field]) -> Vec<Attachment> {
        vec![Attachment::new(
            format!("{extension_id}:{}:{}", item.id, settings.len()),
            Span::new(item.planned.start - 15, item.planned.start),
        )]
    }

    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        if ctx.items.is_empty() {
            return Err("nothing to plan from".into());
        }
        Ok(vec![Proposal::new(
            "k",
            "t/run",
            "Run",
            ctx.today,
            Span::new(420, 480),
            "because",
        )
        .field("km", FieldValue::Number(5.0))
        .mode(Mode::Standing)])
    }

    fn check(ctx: &Context) -> Vec<Warning> {
        ctx.items
            .iter()
            .flat_map(|i| {
                [
                    Warning::item(&i.id, Severity::Warn, format!("{} on {}", i.title, i.date))
                        .at(FieldRef::row("runs", 1)),
                    Warning::item(&i.id, Severity::Info, "fyi"),
                    Warning::item(&i.id, Severity::Conflict, "clash"),
                ]
            })
            .chain([
                Warning::day(ctx.today, Severity::Info, "day"),
                Warning::plugin(Severity::Warn, "plugin"),
            ])
            .collect()
    }

    fn summarize(ctx: &Context, view: &View) -> Vec<Stat> {
        vec![Stat::new(
            "Items",
            format!(
                "{} {:?} {}..{}",
                ctx.items.len(),
                view.kind,
                view.start,
                view.end
            ),
        )]
    }

    fn parse(input: &ParseInput) -> Vec<Reading> {
        let mut reading = reading();
        reading.title = input.text.clone();
        vec![reading]
    }

    fn prepare(inv: &Invocation) -> Result<Prepared, String> {
        if inv.command != "log" {
            return Err(format!("unknown command {}", inv.command));
        }
        Ok(Prepared::new(format!(
            "Log for {}",
            inv.item.as_ref().map_or("?", |i| i.id.as_str())
        ))
        .detail("one detail")
        .edit(Edit::ClearSetting("k".into()))
        .edit(Edit::CreateItem(proposal())))
    }

    fn validate(owner: &Owner, field: &Field) -> Vec<Problem> {
        vec![
            Problem::new(format!("{owner:?} {}", field.key)),
            Problem::cell(2, "level", "bad level"),
        ]
    }

    fn upgrade(values: &[Stored]) -> Vec<Option<FieldValue>> {
        // Deliberately short: the adapter pads to one answer per value.
        values
            .iter()
            .take(1)
            .map(|_| Some(FieldValue::Time(1380)))
            .collect()
    }
}

type A = Adapter<Fixture>;

#[test]
fn item_round_trips_through_wit() {
    let item = rich_item();
    let wit: wit_types::Item = item.clone().into();
    assert_eq!(wit.date, "2026-10-12");
    assert_eq!((wit.planned.start, wit.planned.end), (-30, 1500));
    let actual = wit.actual.as_ref().expect("actual");
    assert_eq!((actual.start, actual.end), (10, 20));
    assert_eq!((wit.occupied.start, wit.occupied.end), (-60, 1600));
    assert_eq!(wit.source.as_deref(), Some("run:2026-W42:long"));
    // Plan fields stay in `plan`, actual fields in `actual`.
    let data = &wit.data[0];
    assert_eq!(data.plan.len(), 6);
    assert_eq!(data.actual.len(), 1);
    assert_eq!(data.actual[0].key, "s");
    assert!(matches!(&data.plan[0].value, wit_types::FieldValue::Number(n) if *n == 1.5));
    assert!(matches!(&data.plan[1].value, wit_types::FieldValue::Text(t) if t == "x"));
    assert!(matches!(
        &data.plan[2].value,
        wit_types::FieldValue::Duration(90)
    ));
    assert!(matches!(&data.plan[3].value, wit_types::FieldValue::Choice(c) if c == "a"));
    assert!(matches!(
        &data.plan[4].value,
        wit_types::FieldValue::Flag(true)
    ));
    assert!(matches!(&data.plan[5].value, wit_types::FieldValue::Day(d) if d == "2026-10-12"));
    assert!(matches!(
        &data.actual[0].value,
        wit_types::FieldValue::Segments(s) if s.len() == 1 && s[0].label == "shower" && s[0].minutes == 10
    ));
    assert_eq!(Item::try_from(wit).expect("valid"), item);
}

#[test]
fn context_round_trips_through_wit() {
    let ctx = ctx();
    let wit: wit_types::Context = ctx.clone().into();
    assert_eq!(wit.today, "2026-10-12");
    assert_eq!(wit.horizon_end, "2026-10-26");
    assert_eq!(wit.now, 615);
    assert_eq!(wit.settings[0].key, "pace");
    assert_eq!(wit.dismissed, ["run:2026-W41:easy"]);
    assert_eq!(wit.collections[0].id, "t/levels");
    assert!(!wit.collections[0].complete);
    assert_eq!(Context::try_from(wit).expect("valid"), ctx);
}

#[test]
fn manifest_round_trips_through_wit() {
    let wit: manifest::Info = info().into();
    assert_eq!(wit.id, "t");
    assert_eq!(wit.version, "1.2.3");
    assert_eq!(
        (
            wit.history.ranges[0].days_back,
            wit.history.ranges[0].days_ahead
        ),
        (28, 14)
    );
    assert_eq!(wit.history.ranges[1].type_ids, ["*"]);
    assert_eq!(wit.hooks.len(), 4);
    let layers: Vec<_> = wit.item_types.iter().map(|t| t.layer).collect();
    assert_eq!(
        layers,
        [
            manifest::Layer::Marker,
            manifest::Layer::Background,
            manifest::Layer::Block
        ]
    );
    let run = &wit.item_types[0];
    assert_eq!(run.id, "t/run");
    assert_eq!(run.default_minutes, 45);
    let phases: Vec<_> = run.fields.iter().map(|f| f.phase).collect();
    assert_eq!(
        phases,
        [
            wit_types::Phase::Plan,
            wit_types::Phase::Both,
            wit_types::Phase::Actual
        ]
    );
    assert!(
        matches!(&run.fields[0].kind, manifest::FieldKind::Choice(c) if c == &["easy", "long"])
    );
    assert!(matches!(
        &run.fields[1].kind,
        manifest::FieldKind::Number(n)
            if n.unit.as_deref() == Some("km") && n.min == Some(1.0) && n.max == Some(100.0)
    ));
    assert!(matches!(run.fields[2].kind, manifest::FieldKind::Segments));
    assert_eq!(Info::try_from(wit).expect("valid"), info());
}

#[test]
fn levels_map_one_to_one() {
    use diurna_sdk::guest::bindings::diurna::plugin::host::Level as W;
    use diurna_sdk::log::Level;
    assert!(matches!(W::from(Level::Debug), W::Debug));
    assert!(matches!(W::from(Level::Info), W::Info));
    assert!(matches!(W::from(Level::Warn), W::Warn));
    assert!(matches!(W::from(Level::Error), W::Error));
}

#[test]
fn invalid_host_date_is_a_convert_error() {
    let mut wit: wit_types::Context = ctx().into();
    wit.today = "tomorrow".into();
    assert_eq!(Context::try_from(wit), Err(ConvertError("tomorrow".into())));
}

#[test]
fn adapter_describe_delegates_to_the_plugin() {
    // Everything but the hooks, which come from the trait const.
    let mut expected = info();
    expected.hooks = Fixture::HOOKS.to_vec();
    assert_eq!(Info::try_from(A::describe()).expect("valid"), expected);
}

#[test]
fn adapter_describe_declares_the_hooks_of_the_trait() {
    let hooks = Info::try_from(A::describe()).expect("valid").hooks;
    assert_eq!(hooks, Fixture::HOOKS);
    assert_eq!(hooks.len(), 8);
}

#[test]
fn adapter_timing_is_batched_and_gets_the_extension_id_items_and_settings() {
    let first: wit_types::Item = rich_item().into();
    let mut second_item = rich_item();
    second_item.id = "i2".into();
    second_item.planned = Span::new(600, 660);
    let settings: Vec<wit_types::Field> = ctx().settings.into_iter().map(Into::into).collect();
    let out = A::timing("t/ext".into(), vec![first, second_item.into()], settings);
    assert_eq!(out.len(), 2, "one list per item");
    assert_eq!(out[0].len(), 1);
    assert_eq!(out[0][0].label, "t/ext:i1:1");
    assert_eq!((out[0][0].span.start, out[0][0].span.end), (-45, -30));
    assert_eq!(out[1][0].label, "t/ext:i2:1");
    assert_eq!((out[1][0].span.start, out[1][0].span.end), (585, 600));
    assert!(A::timing("t/ext".into(), vec![], vec![]).is_empty());
}

#[test]
fn adapter_plan_converts_proposals_and_errors() {
    let out = A::plan(ctx().into()).expect("proposals");
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].mode, planner::Mode::Standing);
    assert_eq!(out[0].date, "2026-10-12");
    assert_eq!(out[0].plan[0].key, "km");
    assert!(matches!(out[0].plan[0].value, wit_types::FieldValue::Number(n) if n == 5.0));

    let mut empty = ctx();
    empty.items.clear();
    assert_eq!(
        A::plan(empty.into()).err().as_deref(),
        Some("nothing to plan from")
    );
}

#[test]
fn adapter_check_and_summarize_convert_output() {
    use diurna_sdk::guest::bindings::exports::diurna::plugin::rules::Severity as W;
    let warnings = A::check(ctx().into());
    assert_eq!(warnings.len(), 5);
    assert!(warnings[..3]
        .iter()
        .all(|w| matches!(&w.subject, rules::Subject::Item(id) if id == "i1")));
    let at = warnings[0].field.as_ref().expect("field ref");
    assert_eq!((at.key.as_str(), at.row), ("runs", Some(1)));
    assert!(warnings[1].field.is_none());
    assert!(matches!(&warnings[3].subject, rules::Subject::Day(d) if d == "2026-10-12"));
    assert!(matches!(warnings[4].subject, rules::Subject::Plugin));
    assert!(matches!(warnings[0].severity, W::Warn));
    assert_eq!(warnings[0].message, "Run on 2026-10-12");
    assert!(matches!(warnings[1].severity, W::Info));
    assert_eq!(warnings[1].message, "fyi");
    assert!(matches!(warnings[2].severity, W::Conflict));
    assert_eq!(warnings[2].message, "clash");

    let stats = A::summarize(ctx().into(), view().into());
    assert_eq!(
        (stats[0].label.as_str(), stats[0].value.as_str()),
        ("Items", "1 Month 2026-10-01..2026-10-31")
    );
}

#[test]
fn adapter_parse_converts_input_and_readings() {
    let out = A::parse(parse_input().into());
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].title, "gd bloodbath 0-52");
    assert_eq!(out[0].date, "2026-10-12");
    assert_eq!(out[0].score, 0.75);
    assert_eq!(
        Reading::try_from(out[0].clone()).expect("valid").planned,
        Some(Span::new(60, 120))
    );
}

#[test]
fn adapter_prepare_converts_edits_and_errors() {
    let prepared = A::prepare(invocation().into()).expect("prepared");
    assert_eq!(prepared.summary, "Log for i1");
    assert_eq!(prepared.details, ["one detail"]);
    assert_eq!(prepared.edits.len(), 2);
    assert!(matches!(&prepared.edits[0], commands::Edit::ClearSetting(k) if k == "k"));
    assert!(matches!(&prepared.edits[1], commands::Edit::CreateItem(p) if p.key == "k"));

    let mut other = invocation();
    other.command = "nope".into();
    assert_eq!(
        A::prepare(other.into()).err().as_deref(),
        Some("unknown command nope")
    );

    let mut bad: commands::Invocation = invocation().into();
    bad.day = Some("someday".into());
    let (out, logs) = capture_logs(|| A::prepare(bad));
    let err = out.expect_err("malformed input fails");
    assert!(err.contains("invalid date"), "{err}");
    assert_eq!(logs.len(), 1);
}

#[test]
fn adapter_validate_converts_owner_field_and_problems() {
    let field: wit_types::Field = Field::new("runs", rows_value()).into();
    let problems = A::validate(validator::Owner::ItemType("t/run".into()), field);
    assert_eq!(problems.len(), 2);
    assert_eq!(problems[0].message, "ItemType(\"t/run\") runs");
    assert_eq!((problems[0].row, problems[0].column.clone()), (None, None));
    assert_eq!(
        (
            problems[1].row,
            problems[1].column.as_deref(),
            problems[1].message.as_str()
        ),
        (Some(2), Some("level"), "bad level")
    );
}

#[test]
fn adapter_upgrade_answers_once_per_value() {
    let stored = |key: &str| -> migrate::Stored {
        Stored {
            owner: Owner::Setting,
            key: key.into(),
            value: FieldValue::Duration(82_800),
        }
        .into()
    };
    let out = A::upgrade(vec![stored("bedtime"), stored("target"), stored("other")]);
    assert_eq!(out.len(), 3);
    assert!(matches!(out[0], Some(wit_types::FieldValue::Time(1380))));
    assert!(out[1].is_none() && out[2].is_none());
    assert!(A::upgrade(vec![]).is_empty());
}

fn capture_logs<R>(f: impl FnOnce() -> R) -> (R, Vec<(log::Level, String)>) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&seen);
    let out = log::with_sink(move |l, m| sink.borrow_mut().push((l, m.to_owned())), f);
    let logs = seen.borrow().clone();
    (out, logs)
}

#[test]
fn adapter_plan_reports_a_malformed_host_date_through_the_error_channel() {
    let mut wit: wit_types::Context = ctx().into();
    wit.horizon_end = "nope".into();
    let (out, logs) = capture_logs(|| A::plan(wit));
    let err = out.expect_err("plan should fail");
    assert!(
        err.contains("invalid date") && err.contains("nope"),
        "{err}"
    );
    assert_eq!(logs, [(log::Level::Error, err)]);
}

#[test]
fn adapter_traps_on_a_malformed_host_date_after_logging_it() {
    for hook in 0..4 {
        let mut wit: wit_types::Context = ctx().into();
        wit.horizon_end = "nope".into();
        let (out, logs) = capture_logs(|| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match hook {
                0 => drop(A::check(wit)),
                1 => drop(A::summarize(wit, view().into())),
                2 => {
                    let mut item: wit_types::Item = rich_item().into();
                    item.date = "nope".into();
                    drop(A::timing("t/ext".into(), vec![item], vec![]));
                }
                _ => {
                    let mut bad: stats::View = view().into();
                    bad.end = "nope".into();
                    drop(A::summarize(ctx().into(), bad));
                }
            }))
        });
        assert!(out.is_err(), "hook {hook} should trap");
        assert_eq!(logs.len(), 1, "hook {hook}");
        assert_eq!(logs[0].0, log::Level::Error);
        assert!(logs[0].1.contains("invalid date"), "{:?}", logs[0]);
    }
}

// ---- round trips of every type of the 0.2 contract ----

/// Converts to the WIT type and back.
fn round_trip<S, W>(value: S)
where
    S: Clone + PartialEq + std::fmt::Debug + Into<W>,
    W: TryInto<S>,
    <W as TryInto<S>>::Error: std::fmt::Debug,
{
    let wit: W = value.clone().into();
    let back: S = wit.try_into().expect("converts back");
    assert_eq!(back, value);
}

#[test]
fn every_value_kind_round_trips() {
    let values = [
        FieldValue::Number(1.5),
        FieldValue::Text("x".into()),
        FieldValue::Duration(90),
        FieldValue::Choice("a".into()),
        FieldValue::Choices(vec!["a".into(), "b".into()]),
        FieldValue::Flag(true),
        FieldValue::Day(day()),
        FieldValue::Time(1440),
        FieldValue::Segments(vec![Segment::new("s", 5)]),
        FieldValue::Ref("e1".into()),
        rows_value(),
        FieldValue::Rows(vec![]),
    ];
    for value in values {
        round_trip::<_, wit_types::FieldValue>(value.clone());
        round_trip::<_, wit_types::Field>(Field::new("k", value));
    }
    let cells = [
        CellValue::Number(1.5),
        CellValue::Text("x".into()),
        CellValue::Duration(90),
        CellValue::Choice("a".into()),
        CellValue::Choices(vec!["a".into()]),
        CellValue::Flag(false),
        CellValue::Day(day()),
        CellValue::Time(0),
        CellValue::Segments(vec![Segment::new("s", 5)]),
        CellValue::Ref("e1".into()),
    ];
    for cell in cells {
        round_trip::<_, wit_types::CellValue>(cell.clone());
        round_trip::<_, wit_types::Cell>(Cell {
            key: "k".into(),
            value: cell,
        });
    }
    round_trip::<_, wit_types::Row>(Row::new().cell("a", CellValue::Time(5)));
    round_trip::<_, wit_types::Segment>(Segment::new("s", 5));
    for phase in [Phase::Plan, Phase::Actual, Phase::Both] {
        round_trip::<_, wit_types::Phase>(phase);
    }
}

#[test]
fn collections_and_entries_round_trip() {
    let entry = Entry {
        key: "e1".into(),
        fields: vec![Field::new("name", FieldValue::Ref("r".into()))],
    };
    round_trip::<_, wit_types::Entry>(entry.clone());
    round_trip::<_, wit_types::Collection>(Collection {
        id: "t/levels".into(),
        entries: vec![entry],
        complete: true,
    });
    round_trip::<_, wit_types::Context>(ctx());
}

#[test]
fn every_manifest_type_round_trips() {
    round_trip::<_, manifest::Info>(rich_info());
    round_trip::<_, manifest::Info>(info());
    for hook in [
        Hook::Timing,
        Hook::Plan,
        Hook::Check,
        Hook::Summarize,
        Hook::Parse,
        Hook::Command,
        Hook::Validate,
        Hook::Upgrade,
    ] {
        round_trip::<_, manifest::Hook>(hook);
    }
    for layer in [Layer::Block, Layer::Background, Layer::Marker] {
        round_trip::<_, manifest::Layer>(layer);
    }
    for precision in [DurationPrecision::Seconds, DurationPrecision::Minutes] {
        round_trip::<_, manifest::DurationPrecision>(precision);
    }
    for target in [CommandTarget::None, CommandTarget::Item, CommandTarget::Day] {
        round_trip::<_, manifest::CommandTarget>(target);
    }
    let kinds = [
        FieldKind::from(Kind::number().unit("km").range(0.0, 9.0).step(0.5)),
        FieldKind::from(Kind::text().multiline()),
        FieldKind::from(Kind::duration().unit("/km").range(1, 2).minutes()),
        FieldKind::choice(["a", "b"]),
        FieldKind::choices(["a", "b"]),
        FieldKind::Flag,
        FieldKind::Day,
        FieldKind::Time,
        FieldKind::Segments,
        FieldKind::reference("t/levels"),
        FieldKind::from(
            Kind::rows().column(
                ColumnDef::new("a", CellKind::Day)
                    .required()
                    .default(CellValue::Day(day())),
            ),
        ),
    ];
    for kind in kinds {
        round_trip::<_, manifest::FieldKind>(kind);
    }
    let cell_kinds = [
        CellKind::from(Kind::number().step(1.0)),
        CellKind::text(),
        CellKind::from(Kind::duration().minutes()),
        CellKind::choice(["a"]),
        CellKind::choices(["a"]),
        CellKind::Flag,
        CellKind::Day,
        CellKind::Time,
        CellKind::Segments,
        CellKind::reference("t/levels"),
    ];
    for kind in cell_kinds {
        round_trip::<_, manifest::CellKind>(kind);
    }
    round_trip::<_, manifest::HistoryRange>(HistoryRange::new(["*"], 1, 2));
    round_trip::<_, manifest::HistoryRequest>(HistoryRequest::default());
    round_trip::<_, manifest::CommandDef>(CommandDef::new("c", "C").keywords(["k"]));
}

#[test]
fn every_hook_io_type_round_trips() {
    round_trip::<_, extension::Attachment>(Attachment::new("l", Span::new(-5, 5)));
    round_trip::<_, planner::Mode>(Mode::Ghost);
    round_trip::<_, planner::Mode>(Mode::Standing);
    round_trip::<_, planner::Proposal>(proposal());
    for severity in [Severity::Info, Severity::Warn, Severity::Conflict] {
        round_trip::<_, rules::Severity>(severity);
    }
    for subject in [
        Subject::Item("i".into()),
        Subject::Day(day()),
        Subject::Plugin,
    ] {
        round_trip::<_, rules::Subject>(subject);
    }
    round_trip::<_, rules::FieldRef>(FieldRef::row("runs", 3));
    round_trip::<_, rules::Warning>(Warning::item("i", Severity::Warn, "m").at(FieldRef::new("k")));
    round_trip::<_, rules::Warning>(Warning::day(day(), Severity::Info, "m"));
    round_trip::<_, rules::Warning>(Warning::plugin(Severity::Conflict, "m"));
    round_trip::<_, stats::Stat>(Stat::new("l", "v"));
    for kind in [ViewKind::Day, ViewKind::Week, ViewKind::Month] {
        round_trip::<_, stats::ViewKind>(kind);
    }
    round_trip::<_, stats::View>(view());
    for owner in [
        Owner::ItemType("t/run".into()),
        Owner::Extension("t/ext".into()),
        Owner::Setting,
        Owner::Collection("t/levels".into()),
    ] {
        round_trip::<_, validator::Owner>(owner.clone());
        round_trip::<_, migrate::Stored>(Stored {
            owner,
            key: "k".into(),
            value: rows_value(),
        });
    }
    round_trip::<_, validator::Problem>(Problem::cell(1, "c", "m"));
    round_trip::<_, validator::Problem>(Problem::new("m"));
    round_trip::<_, parser::CoreReading>(parse_input().core);
    round_trip::<_, parser::ParseInput>(parse_input());
    round_trip::<_, parser::Reading>(reading());
    round_trip::<_, commands::Invocation>(invocation());
    for edit in all_edits() {
        round_trip::<_, commands::Edit>(edit);
    }
    round_trip::<_, commands::Prepared>(Prepared {
        summary: "s".into(),
        details: vec!["d".into()],
        edits: all_edits(),
    });
}

#[test]
fn a_malformed_date_anywhere_is_a_convert_error() {
    let mut subject = rules::Subject::Day("x".into());
    assert!(Subject::try_from(std::mem::replace(&mut subject, rules::Subject::Plugin)).is_err());
    let mut input: parser::ParseInput = parse_input().into();
    input.core.date = "x".into();
    assert_eq!(ParseInput::try_from(input), Err(ConvertError("x".into())));
    let mut edit = commands::Edit::CreateItem(proposal().into());
    if let commands::Edit::CreateItem(p) = &mut edit {
        p.date = "y".into();
    }
    assert_eq!(Edit::try_from(edit), Err(ConvertError("y".into())));
    let mut row: wit_types::Row = Row::new().cell("d", CellValue::Day(day())).into();
    row.cells[0].value = wit_types::CellValue::Day("z".into());
    assert_eq!(Row::try_from(row), Err(ConvertError("z".into())));
}

// ---- one-to-one variant mappings ----
//
// A round trip cannot see two variants swapped in both directions of the
// conversion macro, so each variant is pinned to the WIT variant it must
// become, and each WIT variant to the SDK one it must read as.

/// Every `Sdk` variant converts to the `Wit` variant on its row and back.
macro_rules! maps_one_to_one {
    ($sdk:ty => $wit:ty { $($s:ident => $w:ident),+ $(,)? }) => {
        $(
            assert!(
                matches!(<$wit>::from(<$sdk>::$s), <$wit>::$w),
                concat!(stringify!($sdk), "::", stringify!($s), " must become ", stringify!($w)),
            );
            assert_eq!(
                <$sdk>::from(<$wit>::$w),
                <$sdk>::$s,
                concat!(stringify!($w), " must read as ", stringify!($s)),
            );
        )+
    };
}

#[test]
fn severities_map_one_to_one() {
    maps_one_to_one!(Severity => rules::Severity {
        Info => Info,
        Warn => Warn,
        Conflict => Conflict,
    });
}

#[test]
fn view_kinds_map_one_to_one() {
    maps_one_to_one!(ViewKind => stats::ViewKind {
        Day => Day,
        Week => Week,
        Month => Month,
    });
}

#[test]
fn modes_map_one_to_one() {
    maps_one_to_one!(Mode => planner::Mode {
        Ghost => Ghost,
        Standing => Standing,
    });
}

#[test]
fn hooks_map_one_to_one() {
    maps_one_to_one!(Hook => manifest::Hook {
        Timing => Timing,
        Plan => Plan,
        Check => Check,
        Summarize => Summarize,
        Parse => Parse,
        Command => Command,
        Validate => Validate,
        Upgrade => Upgrade,
    });
    // Every hook is on a row above.
    assert_eq!(Hook::ALL.len(), 8);
}

#[test]
fn command_targets_map_one_to_one() {
    maps_one_to_one!(CommandTarget => manifest::CommandTarget {
        None => None,
        Item => Item,
        Day => Day,
    });
}

#[test]
fn duration_precisions_map_one_to_one() {
    maps_one_to_one!(DurationPrecision => manifest::DurationPrecision {
        Seconds => Seconds,
        Minutes => Minutes,
    });
}

#[test]
fn field_values_map_one_to_one() {
    use wit_types::FieldValue as W;
    let sdk_to_wit = |v: FieldValue| W::from(v);
    let wit_to_sdk = |v: W| FieldValue::try_from(v).expect("valid");

    assert!(matches!(sdk_to_wit(FieldValue::Number(1.5)), W::Number(n) if n == 1.5));
    assert!(matches!(sdk_to_wit(FieldValue::Text("t".into())), W::Text(s) if s == "t"));
    assert!(matches!(
        sdk_to_wit(FieldValue::Duration(90)),
        W::Duration(90)
    ));
    assert!(matches!(sdk_to_wit(FieldValue::Choice("a".into())), W::Choice(s) if s == "a"));
    assert!(matches!(
        sdk_to_wit(FieldValue::Choices(vec!["a".into(), "b".into()])),
        W::Choices(c) if c == ["a", "b"]
    ));
    assert!(matches!(sdk_to_wit(FieldValue::Flag(true)), W::Flag(true)));
    assert!(matches!(sdk_to_wit(FieldValue::Day(day())), W::Day(d) if d == "2026-10-12"));
    assert!(matches!(sdk_to_wit(FieldValue::Time(615)), W::Time(615)));
    assert!(matches!(
        sdk_to_wit(FieldValue::Segments(vec![Segment::new("s", 5)])),
        W::Segments(s) if s.len() == 1 && s[0].label == "s" && s[0].minutes == 5
    ));
    assert!(matches!(sdk_to_wit(FieldValue::Ref("e1".into())), W::Ref(r) if r == "e1"));
    let W::Rows(rows) = sdk_to_wit(FieldValue::Rows(vec![
        Row::new().cell("a", CellValue::Time(5)),
        Row::new(),
    ])) else {
        panic!("rows must stay rows");
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].cells.len(), 1);
    assert_eq!(rows[0].cells[0].key, "a");
    assert!(matches!(
        rows[0].cells[0].value,
        wit_types::CellValue::Time(5)
    ));
    assert!(rows[1].cells.is_empty());

    assert_eq!(wit_to_sdk(W::Number(1.5)), FieldValue::Number(1.5));
    assert_eq!(
        wit_to_sdk(W::Text("t".into())),
        FieldValue::Text("t".into())
    );
    assert_eq!(wit_to_sdk(W::Duration(90)), FieldValue::Duration(90));
    assert_eq!(
        wit_to_sdk(W::Choice("a".into())),
        FieldValue::Choice("a".into())
    );
    assert_eq!(
        wit_to_sdk(W::Choices(vec!["a".into(), "b".into()])),
        FieldValue::Choices(vec!["a".into(), "b".into()])
    );
    assert_eq!(wit_to_sdk(W::Flag(true)), FieldValue::Flag(true));
    assert_eq!(
        wit_to_sdk(W::Day("2026-10-12".into())),
        FieldValue::Day(day())
    );
    assert_eq!(wit_to_sdk(W::Time(615)), FieldValue::Time(615));
    assert_eq!(
        wit_to_sdk(W::Segments(vec![wit_types::Segment {
            label: "s".into(),
            minutes: 5
        }])),
        FieldValue::Segments(vec![Segment::new("s", 5)])
    );
    assert_eq!(
        wit_to_sdk(W::Ref("e1".into())),
        FieldValue::Ref("e1".into())
    );
    let wit_rows = vec![
        wit_types::Row {
            cells: vec![wit_types::Cell {
                key: "a".into(),
                value: wit_types::CellValue::Time(5),
            }],
        },
        wit_types::Row { cells: vec![] },
    ];
    assert_eq!(
        wit_to_sdk(W::Rows(wit_rows)),
        FieldValue::Rows(vec![Row::new().cell("a", CellValue::Time(5)), Row::new()])
    );
}

#[test]
fn cell_values_map_one_to_one() {
    use wit_types::CellValue as W;
    let sdk_to_wit = |v: CellValue| W::from(v);
    let wit_to_sdk = |v: W| CellValue::try_from(v).expect("valid");

    assert!(matches!(sdk_to_wit(CellValue::Number(1.5)), W::Number(n) if n == 1.5));
    assert!(matches!(sdk_to_wit(CellValue::Text("t".into())), W::Text(s) if s == "t"));
    assert!(matches!(
        sdk_to_wit(CellValue::Duration(90)),
        W::Duration(90)
    ));
    assert!(matches!(sdk_to_wit(CellValue::Choice("a".into())), W::Choice(s) if s == "a"));
    assert!(matches!(
        sdk_to_wit(CellValue::Choices(vec!["a".into(), "b".into()])),
        W::Choices(c) if c == ["a", "b"]
    ));
    assert!(matches!(sdk_to_wit(CellValue::Flag(true)), W::Flag(true)));
    assert!(matches!(sdk_to_wit(CellValue::Day(day())), W::Day(d) if d == "2026-10-12"));
    assert!(matches!(sdk_to_wit(CellValue::Time(615)), W::Time(615)));
    assert!(matches!(
        sdk_to_wit(CellValue::Segments(vec![Segment::new("s", 5)])),
        W::Segments(s) if s.len() == 1 && s[0].label == "s" && s[0].minutes == 5
    ));
    assert!(matches!(sdk_to_wit(CellValue::Ref("e1".into())), W::Ref(r) if r == "e1"));

    assert_eq!(wit_to_sdk(W::Number(1.5)), CellValue::Number(1.5));
    assert_eq!(wit_to_sdk(W::Text("t".into())), CellValue::Text("t".into()));
    assert_eq!(wit_to_sdk(W::Duration(90)), CellValue::Duration(90));
    assert_eq!(
        wit_to_sdk(W::Choice("a".into())),
        CellValue::Choice("a".into())
    );
    assert_eq!(
        wit_to_sdk(W::Choices(vec!["a".into(), "b".into()])),
        CellValue::Choices(vec!["a".into(), "b".into()])
    );
    assert_eq!(wit_to_sdk(W::Flag(true)), CellValue::Flag(true));
    assert_eq!(
        wit_to_sdk(W::Day("2026-10-12".into())),
        CellValue::Day(day())
    );
    assert_eq!(wit_to_sdk(W::Time(615)), CellValue::Time(615));
    assert_eq!(
        wit_to_sdk(W::Segments(vec![wit_types::Segment {
            label: "s".into(),
            minutes: 5
        }])),
        CellValue::Segments(vec![Segment::new("s", 5)])
    );
    assert_eq!(wit_to_sdk(W::Ref("e1".into())), CellValue::Ref("e1".into()));
}

#[test]
fn cell_kinds_map_one_to_one() {
    use manifest::CellKind as W;
    let sdk_to_wit = |k: CellKind| W::from(k);
    let wit_to_sdk = |k: W| CellKind::from(k);

    let number = NumberSpec {
        unit: Some("kg".into()),
        min: Some(1.0),
        max: Some(9.0),
        step: Some(0.5),
    };
    let duration = DurationSpec {
        unit: Some("min".into()),
        min: Some(2),
        max: Some(8),
        precision: DurationPrecision::Minutes,
    };
    let options = || vec!["a".to_owned(), "b".to_owned()];

    assert!(matches!(
        sdk_to_wit(CellKind::Number(number.clone())),
        W::Number(n) if n.unit.as_deref() == Some("kg")
            && n.min == Some(1.0) && n.max == Some(9.0) && n.step == Some(0.5)
    ));
    assert!(matches!(
        sdk_to_wit(CellKind::Text(TextSpec { multiline: true })),
        W::Text(t) if t.multiline
    ));
    assert!(matches!(
        sdk_to_wit(CellKind::Duration(duration.clone())),
        W::Duration(d) if d.unit.as_deref() == Some("min") && d.min == Some(2)
            && d.max == Some(8) && matches!(d.precision, manifest::DurationPrecision::Minutes)
    ));
    assert!(matches!(sdk_to_wit(CellKind::Choice(options())), W::Choice(o) if o == ["a", "b"]));
    assert!(matches!(sdk_to_wit(CellKind::Choices(options())), W::Choices(o) if o == ["a", "b"]));
    assert!(matches!(sdk_to_wit(CellKind::Flag), W::Flag));
    assert!(matches!(sdk_to_wit(CellKind::Day), W::Day));
    assert!(matches!(sdk_to_wit(CellKind::Time), W::Time));
    assert!(matches!(sdk_to_wit(CellKind::Segments), W::Segments));
    assert!(matches!(sdk_to_wit(CellKind::Ref("t/levels".into())), W::Ref(r) if r == "t/levels"));

    let wit_number = manifest::NumberSpec {
        unit: Some("kg".into()),
        min: Some(1.0),
        max: Some(9.0),
        step: Some(0.5),
    };
    let wit_duration = manifest::DurationSpec {
        unit: Some("min".into()),
        min: Some(2),
        max: Some(8),
        precision: manifest::DurationPrecision::Minutes,
    };
    assert_eq!(wit_to_sdk(W::Number(wit_number)), CellKind::Number(number));
    assert_eq!(
        wit_to_sdk(W::Text(manifest::TextSpec { multiline: true })),
        CellKind::Text(TextSpec { multiline: true })
    );
    assert_eq!(
        wit_to_sdk(W::Duration(wit_duration)),
        CellKind::Duration(duration)
    );
    assert_eq!(
        wit_to_sdk(W::Choice(options())),
        CellKind::Choice(options())
    );
    assert_eq!(
        wit_to_sdk(W::Choices(options())),
        CellKind::Choices(options())
    );
    assert_eq!(wit_to_sdk(W::Flag), CellKind::Flag);
    assert_eq!(wit_to_sdk(W::Day), CellKind::Day);
    assert_eq!(wit_to_sdk(W::Time), CellKind::Time);
    assert_eq!(wit_to_sdk(W::Segments), CellKind::Segments);
    assert_eq!(
        wit_to_sdk(W::Ref("t/levels".into())),
        CellKind::Ref("t/levels".into())
    );
}
