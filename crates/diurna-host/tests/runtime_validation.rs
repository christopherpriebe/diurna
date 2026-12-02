//! Output validation against the plugin's own declarations, the context and
//! the size limits.

mod common;

use std::sync::MutexGuard;

use common::*;
use diurna_host::{
    validate, CallError, LogBuffer, NativeRuntime, PluginRuntime, MAX_ENTRIES, MAX_STRING_BYTES,
};
use diurna_sdk::prelude::*;

fn rt() -> NativeRuntime<Scripted> {
    NativeRuntime::<Scripted>::with_log_buffer(&LogBuffer::default()).unwrap()
}

/// Locks the script and resets it.
fn script() -> MutexGuard<'static, ()> {
    let guard = SCRIPT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    *SCRIPT.lock().unwrap() = Script::default();
    guard
}

fn plan_with(proposals: Vec<Proposal>) -> Result<Vec<Proposal>, CallError> {
    let _g = script();
    SCRIPT.lock().unwrap().plan = proposals;
    rt().plan(&ctx())
}

fn p(key: &str) -> Proposal {
    proposal("scripted", key)
}

#[test]
fn runtime_validation_accepts_fields_that_match_the_type() {
    let ok = p("a")
        .field("distance", FieldValue::Number(12.5))
        .field("mood", FieldValue::Choice("good".into()))
        .field(
            "parts",
            FieldValue::Segments(vec![Segment::new("warm up", 10)]),
        );
    assert_eq!(plan_with(vec![ok.clone()]).unwrap(), [ok]);
}

#[test]
fn runtime_validation_rejects_an_undeclared_field() {
    invalid(
        plan_with(vec![p("a").field("colour", FieldValue::Text("red".into()))]),
        "colour",
    );
}

#[test]
fn runtime_validation_rejects_an_actual_only_field_in_a_plan() {
    invalid(
        plan_with(vec![p("a").field("notes", FieldValue::Text("x".into()))]),
        "notes",
    );
}

#[test]
fn runtime_validation_rejects_a_repeated_field() {
    invalid(
        plan_with(vec![p("a")
            .field("distance", FieldValue::Number(1.0))
            .field("distance", FieldValue::Number(2.0))]),
        "twice",
    );
}

#[test]
fn runtime_validation_rejects_values_that_do_not_fit_the_kind() {
    invalid(
        plan_with(vec![
            p("a").field("distance", FieldValue::Text("far".into()))
        ]),
        "distance",
    );
    invalid(
        plan_with(vec![p("a").field("distance", FieldValue::Number(101.0))]),
        "maximum",
    );
    invalid(
        plan_with(vec![p("a").field("distance", FieldValue::Number(-1.0))]),
        "minimum",
    );
    invalid(
        plan_with(vec![p("a").field("mood", FieldValue::Choice("meh".into()))]),
        "options",
    );
    // Blank labels and zero minutes are accepted; an oversized label is not.
    let blank = p("a").field("parts", FieldValue::Segments(vec![Segment::new("", 0)]));
    assert!(plan_with(vec![blank]).is_ok());
    let long = "x".repeat(MAX_STRING_BYTES + 1);
    let segments = FieldValue::Segments(vec![Segment::new(long, 5)]);
    invalid(plan_with(vec![p("a").field("parts", segments)]), "longer");
}

#[test]
fn runtime_validation_warnings_must_name_an_item_in_the_context() {
    let _g = script();
    let rt = rt();
    SCRIPT.lock().unwrap().check = vec![Warning::item("i1", Severity::Warn, "known")];
    assert_eq!(rt.check(&ctx(), None).unwrap().len(), 1);
    SCRIPT.lock().unwrap().check = vec![Warning::item("ghost", Severity::Warn, "unknown")];
    invalid(rt.check(&ctx(), None), "ghost");
}

/// A plugin with a rows field and an extension field, a history range of a
/// week back and two ahead, and a context of 2026-10-11 holding one item of
/// its type with two rows.
fn gym() -> (Info, Context) {
    let info = Info::new("gym", "Gym", "0.1.0")
        .item_type(
            ItemType::new("workout", "Workout", "#2f9e44")
                .field(
                    "climbs",
                    Kind::rows().column(ColumnDef::new("grade", CellKind::text())),
                    Phase::Actual,
                )
                .field("effort", Kind::number(), Phase::Plan),
        )
        .extension(ExtensionDef::new("prep").applies_to(["gym/workout"]).field(
            "warmup",
            Kind::number(),
            Phase::Plan,
        ))
        .history(["gym/workout"], 7, 2);
    let mut workout = Item::new(
        "w1",
        "gym/workout",
        "Workout",
        Date::new(2026, 10, 11).unwrap(),
        Span::new(540, 600),
    );
    workout.data = vec![PluginData {
        plugin: "gym".into(),
        plan: vec![],
        actual: vec![Field::new(
            "climbs",
            FieldValue::Rows(vec![
                Row::new().cell("grade", CellValue::Text("V3".into())),
                Row::new().cell("grade", CellValue::Text("V4".into())),
            ]),
        )],
    }];
    let other = Item::new(
        "e1",
        "core/event",
        "Meeting",
        Date::new(2026, 10, 11).unwrap(),
        Span::new(60, 120),
    );
    let ctx = Context::new(
        Date::new(2026, 10, 11).unwrap(),
        600,
        Date::new(2026, 10, 13).unwrap(),
        vec![workout, other],
        vec![],
    );
    (info, ctx)
}

fn day(d: u8) -> Date {
    Date::new(2026, 10, d).unwrap()
}

#[test]
fn validate_warning_day_outside_window_rejected() {
    let (info, ctx) = gym();
    let window = Some((day(12), day(18)));
    let about = |d| [Warning::day(d, Severity::Warn, "about a day")];
    // Inside the window.
    assert!(validate::warnings(&info, &ctx, window, &about(day(18))).is_ok());
    // Outside the window but inside the history range (a week back, two ahead).
    assert!(validate::warnings(&info, &ctx, window, &about(day(4))).is_ok());
    assert!(validate::warnings(&info, &ctx, None, &about(day(13))).is_ok());
    // Outside both.
    invalid(
        validate::warnings(&info, &ctx, window, &about(day(19))),
        "outside",
    );
    invalid(
        validate::warnings(&info, &ctx, window, &about(day(3))),
        "outside",
    );
    // Without a window only the history range counts.
    invalid(
        validate::warnings(&info, &ctx, None, &about(day(14))),
        "outside",
    );
}

#[test]
fn validate_warning_day_window_edges_are_inclusive_without_history() {
    let (mut info, ctx) = gym();
    // Nothing but the visible window can admit a day now (the gym history
    // range would otherwise cover the 11th and 12th).
    info.history.ranges.clear();
    let window = Some((day(12), day(18)));
    let about = |d| [Warning::day(d, Severity::Warn, "about a day")];
    assert!(validate::warnings(&info, &ctx, window, &about(day(12))).is_ok());
    assert!(validate::warnings(&info, &ctx, window, &about(day(18))).is_ok());
    invalid(
        validate::warnings(&info, &ctx, window, &about(day(11))),
        "outside",
    );
    invalid(
        validate::warnings(&info, &ctx, window, &about(day(19))),
        "outside",
    );
}

#[test]
fn validate_warning_subjects_item_must_be_in_the_context_plugin_always_fine() {
    let (info, ctx) = gym();
    let known = Warning::item("w1", Severity::Info, "known");
    let unknown = Warning::item("nope", Severity::Info, "unknown");
    let plugin = Warning::plugin(Severity::Warn, "check your settings");
    assert!(validate::warnings(&info, &ctx, None, &[known, plugin]).is_ok());
    invalid(
        validate::warnings(&info, &ctx, None, &[unknown]),
        "unknown item",
    );
    let empty = Warning::item("", Severity::Info, "x");
    invalid(
        validate::warnings(&info, &ctx, None, &[empty]),
        "empty item id",
    );
}

#[test]
fn validate_warning_field_refs_name_a_declared_field_and_an_existing_row() {
    let (info, ctx) = gym();
    let at = |id: &str, field: FieldRef| {
        validate::warnings(
            &info,
            &ctx,
            None,
            &[Warning::item(id, Severity::Warn, "m").at(field)],
        )
    };
    // The plugin's own field, an extension field, a row inside the value.
    assert!(at("w1", FieldRef::new("effort")).is_ok());
    assert!(at("w1", FieldRef::new("warmup")).is_ok());
    assert!(at("w1", FieldRef::row("climbs", 1)).is_ok());
    // Not declared for the type; the item is another plugin's type.
    invalid(at("w1", FieldRef::new("colour")), "does not declare");
    invalid(at("e1", FieldRef::new("effort")), "does not declare");
    // Rows: past the end, a field that is not rows, a value that is not there.
    invalid(at("w1", FieldRef::row("climbs", 2)), "has 2 rows");
    invalid(at("w1", FieldRef::row("effort", 0)), "not a rows field");
    // Only with an item subject.
    let day_ref = Warning::day(day(11), Severity::Warn, "m").at(FieldRef::new("effort"));
    invalid(
        validate::warnings(&info, &ctx, None, &[day_ref]),
        "not about an item",
    );
    let plugin_ref = Warning::plugin(Severity::Warn, "m").at(FieldRef::new("effort"));
    invalid(
        validate::warnings(&info, &ctx, None, &[plugin_ref]),
        "not about an item",
    );
}

#[test]
fn validate_proposals_accept_rows_values_and_put_them_in_declared_form() {
    let info = Info::new("gym", "Gym", "0.1.0").item_type(
        ItemType::new("workout", "Workout", "#2f9e44")
            .field(
                "plan",
                Kind::rows()
                    .column(ColumnDef::new("name", CellKind::text()).required())
                    .column(ColumnDef::new("days", CellKind::choices(["mon", "tue"])))
                    .unique(["name"]),
                Phase::Plan,
            )
            .field("days", Kind::choices(["mon", "tue", "wed"]), Phase::Plan),
    );
    let proposal = |fields: Vec<Field>| {
        let mut p = Proposal::new("k", "gym/workout", "W", day(12), Span::new(600, 660), "r");
        p.plan = fields;
        p
    };
    let rows = |rows: Vec<Row>| Field::new("plan", FieldValue::Rows(rows));
    let row = |name: &str| Row::new().cell("name", CellValue::Text(name.into()));

    let mut ok = vec![proposal(vec![
        rows(vec![Row::new()
            .cell("days", CellValue::Choices(vec!["tue".into(), "mon".into()]))
            .cell("name", CellValue::Text("a".into()))]),
        Field::new(
            "days",
            FieldValue::Choices(vec!["wed".into(), "mon".into()]),
        ),
    ])];
    assert!(validate::proposals(&info, &ok).is_ok());
    validate::normalise_proposals(&info, &mut ok);
    let FieldValue::Rows(normal) = &ok[0].plan[0].value else {
        panic!("rows");
    };
    assert_eq!(normal[0].cells[0].key, "name", "cells in column order");
    assert_eq!(
        normal[0].get("days"),
        Some(&CellValue::Choices(vec!["mon".into(), "tue".into()]))
    );
    assert_eq!(
        ok[0].plan[1].value,
        FieldValue::Choices(vec!["mon".into(), "wed".into()])
    );

    // Rows are checked by the field's rules: a missing required cell, a repeat
    // in a unique column.
    invalid(
        validate::proposals(&info, &[proposal(vec![rows(vec![Row::new()])])]),
        "required",
    );
    invalid(
        validate::proposals(&info, &[proposal(vec![rows(vec![row("a"), row("a")])])]),
        "unique",
    );
}

#[test]
fn validate_timing_problems_and_upgrades_are_checked() {
    let (info, _) = gym();
    // One list per item.
    assert!(validate::timing(2, &[vec![], vec![]]).is_ok());
    invalid(validate::timing(2, &[vec![]]), "asked about 2");
    invalid(
        validate::timing(1, &[vec![Attachment::new("x", Span::new(0, 5000))]]),
        "range",
    );
    // Problems are bounded.
    assert!(validate::problems(&[Problem::cell(0, "grade", "bad")]).is_ok());
    let long = "x".repeat(MAX_STRING_BYTES + 1);
    invalid(validate::problems(&[Problem::new(long)]), "problem message");
    // An upgrade answers once per value (anything else is invalid output).
    let stored = |key: &str| Stored {
        owner: Owner::ItemType("gym/workout".into()),
        key: key.into(),
        value: FieldValue::Text("old".into()),
    };
    let rows = FieldValue::Rows(vec![Row::new().cell("grade", CellValue::Text("V3".into()))]);
    let mut good = vec![Some(rows.clone()), None];
    let dropped = validate::upgraded(&info, &[stored("climbs"), stored("effort")], &mut good);
    assert_eq!(dropped, Ok(vec![]));
    assert_eq!(good[0], Some(rows));
    invalid(
        validate::upgraded(&info, &[stored("climbs")], &mut []),
        "asked about 1",
    );
    invalid(
        validate::upgraded(&info, &[], &mut [None]),
        "answered for 1 values, asked about 0",
    );
}

#[test]
fn validate_upgraded_drops_a_bad_value_and_keeps_the_others() {
    let (info, _) = gym();
    let stored = |key: &str| Stored {
        owner: Owner::ItemType("gym/workout".into()),
        key: key.into(),
        value: FieldValue::Text("old".into()),
    };
    let rows = FieldValue::Rows(vec![Row::new().cell("grade", CellValue::Text("V3".into()))]);
    let too_long = FieldValue::Rows(vec![
        Row::new().cell("grade", CellValue::Text("x".repeat(5000)))
    ]);
    let mut out = vec![
        Some(rows.clone()),                          // fine
        Some(FieldValue::Text("still text".into())), // not the declared kind
        Some(FieldValue::Number(1.0)),               // a field the plugin does not declare
        Some(too_long),                              // fails the field's own check
        None,
    ];
    let values = [
        stored("climbs"),
        stored("climbs"),
        stored("gone"),
        stored("climbs"),
        stored("effort"),
    ];
    let dropped = validate::upgraded(&info, &values, &mut out).unwrap();
    assert_eq!(out[0], Some(rows), "the good answer stays");
    assert_eq!(
        &out[1..],
        [None, None, None, None],
        "the others keep the old value"
    );
    assert_eq!(dropped.len(), 3);
    assert!(
        dropped[0].contains("not of the declared kind"),
        "{dropped:?}"
    );
    assert!(dropped[1].contains("not declared"), "{dropped:?}");
    assert!(dropped[2].contains("longer than"), "{dropped:?}");
}

#[test]
fn validate_warning_row_refs_look_at_the_phase_the_field_is_declared_for() {
    // `climbs` is an actual-phase field: a longer plan value of the same key
    // must not make a row of the actual value look valid.
    let (info, mut ctx) = gym();
    let rows = |n: usize| {
        FieldValue::Rows(
            (0..n)
                .map(|i| Row::new().cell("grade", CellValue::Text(format!("V{i}"))))
                .collect(),
        )
    };
    ctx.items[0].data = vec![PluginData {
        plugin: "gym".into(),
        plan: vec![Field::new("climbs", rows(5))],
        actual: vec![Field::new("climbs", rows(2))],
    }];
    let at = |row: u32| {
        validate::warnings(
            &info,
            &ctx,
            None,
            &[Warning::item("w1", Severity::Warn, "m").at(FieldRef::row("climbs", row))],
        )
    };
    assert!(at(1).is_ok());
    invalid(at(3), "has 2 rows");
}

#[test]
fn validate_warning_row_ref_into_a_field_the_item_has_no_rows_for_is_rejected() {
    let (info, mut ctx) = gym();
    // The field is declared, but the item holds no value for it at all.
    ctx.items[0].data = vec![];
    let result = validate::warnings(
        &info,
        &ctx,
        None,
        &[Warning::item("w1", Severity::Warn, "m").at(FieldRef::row("climbs", 0))],
    );
    invalid(
        result,
        "points at row 0 of `climbs`, which the item has no rows for",
    );
}

#[test]
fn runtime_validation_limits_entries_per_call() {
    let many: Vec<Proposal> = (0..=MAX_ENTRIES).map(|i| p(&format!("k{i}"))).collect();
    invalid(plan_with(many), "too many");
    let at_limit: Vec<Proposal> = (0..MAX_ENTRIES).map(|i| p(&format!("k{i}"))).collect();
    assert_eq!(plan_with(at_limit).unwrap().len(), MAX_ENTRIES);

    let _g = script();
    SCRIPT.lock().unwrap().summarize = (0..=MAX_ENTRIES)
        .map(|i| Stat::new(format!("s{i}"), "1"))
        .collect();
    invalid(rt().summarize(&ctx(), &view()), "too many");
    SCRIPT.lock().unwrap().check = (0..=MAX_ENTRIES)
        .map(|_| Warning::item("i1", Severity::Info, "m"))
        .collect();
    invalid(rt().check(&ctx(), None), "too many");
}

#[test]
fn runtime_validation_limits_string_sizes() {
    let long = "x".repeat(MAX_STRING_BYTES + 1);
    let mut title = p("a");
    title.title = long.clone();
    invalid(plan_with(vec![title]), "title");
    let mut reason = p("a");
    reason.reason = long.clone();
    invalid(plan_with(vec![reason]), "reason");
    invalid(plan_with(vec![p(&long)]), "key");

    let mut fine = p("a");
    fine.title = "x".repeat(MAX_STRING_BYTES);
    assert!(plan_with(vec![fine]).is_ok());

    let _g = script();
    SCRIPT.lock().unwrap().summarize = vec![Stat::new("l", long.clone())];
    invalid(rt().summarize(&ctx(), &view()), "value");
    SCRIPT.lock().unwrap().check = vec![Warning::item("i1", Severity::Info, long)];
    invalid(rt().check(&ctx(), None), "message");
}

#[test]
fn validate_label_and_column_strings_are_limited_to_the_string_cap() {
    let long = "x".repeat(MAX_STRING_BYTES + 1);
    let at_cap = "x".repeat(MAX_STRING_BYTES);

    let label = |text: &str| [Attachment::new(text, Span::new(0, 5))];
    assert!(validate::attachments(&label(&at_cap)).is_ok());
    invalid(
        validate::attachments(&label(&long)),
        &format!("attachment label is longer than {MAX_STRING_BYTES} bytes"),
    );

    let column = |text: &str| [Problem::cell(0, text, "bad")];
    assert!(validate::problems(&column(&at_cap)).is_ok());
    invalid(
        validate::problems(&column(&long)),
        &format!("problem column is longer than {MAX_STRING_BYTES} bytes"),
    );

    let stat = |label: &str| [Stat::new(label, "1")];
    assert!(validate::stats(&stat(&at_cap)).is_ok());
    invalid(
        validate::stats(&stat(&long)),
        &format!("stat label is longer than {MAX_STRING_BYTES} bytes"),
    );
}

#[test]
fn runtime_validation_spans_stay_within_the_span_limits() {
    // Attachments may reach further than a planned span.
    let _g = script();
    SCRIPT.lock().unwrap().timing = vec![Attachment::new("x", Span::new(0, 5000))];
    invalid(
        rt().timing_one("scripted/pad", &item("scripted/thing")),
        "range",
    );
    SCRIPT.lock().unwrap().timing = vec![Attachment::new("x", Span::new(-2880, 4320))];
    assert!(rt()
        .timing_one("scripted/pad", &item("scripted/thing"))
        .is_ok());
}

#[test]
fn runtime_validation_proposals_stay_within_what_the_store_accepts() {
    // The store refuses these (see `Span::is_plannable`), so a ghost drawn for
    // one could never be accepted: the host refuses them first.
    for (n, planned) in [
        Span::new(0, 4321),
        Span::new(-2881, 0),
        Span::new(-30, 30),
        Span::new(2880, 2900),
        Span::new(1500, 2940),
        Span::new(0, 1441),
    ]
    .into_iter()
    .enumerate()
    {
        let mut bad = p("a");
        bad.planned = planned;
        let message = match plan_with(vec![bad]) {
            Err(CallError::InvalidOutput(m)) => m,
            other => panic!("{planned:?} (case {n}): expected InvalidOutput, got {other:?}"),
        };
        assert!(message.contains("proposal `a`"), "{message}");
    }
    for planned in [
        Span::new(0, 1440),
        Span::new(1500, 2880),
        Span::new(2879, 2879),
        Span::new(1400, 2840),
    ] {
        let mut fine = p("a");
        fine.planned = planned;
        assert!(plan_with(vec![fine]).is_ok(), "{planned:?}");
    }
}

#[test]
fn runtime_validation_accepts_plan_fields_of_the_plugins_own_extensions() {
    let info = Info::new("gym", "Gym", "0.1.0")
        .item_type(ItemType::new("workout", "Workout", "#2f9e44").field(
            "reps",
            Kind::number(),
            Phase::Plan,
        ))
        .extension(
            ExtensionDef::new("prep")
                .applies_to(["gym/workout"])
                .field("warmup", Kind::number().min(0.0), Phase::Plan)
                .field("note", Kind::text(), Phase::Actual),
        )
        .extension(ExtensionDef::new("other").applies_to(["core/event"]).field(
            "elsewhere",
            Kind::number(),
            Phase::Plan,
        ));
    let proposal = |field: Field| {
        let mut p = Proposal::new(
            "k",
            "gym/workout",
            "Workout",
            Date::new(2026, 10, 12).unwrap(),
            Span::new(600, 660),
            "r",
        );
        p.plan.push(field);
        p
    };
    let warmup = Field::new("warmup", FieldValue::Number(10.0));
    assert!(validate::proposals(&info, &[proposal(warmup)]).is_ok());
    // Not a plan field, not applying to the type, or out of bounds.
    for (bad, needle) in [
        (
            Field::new("note", FieldValue::Text("x".into())),
            "field `note`, which is not a plan field of `gym/workout`",
        ),
        (
            Field::new("elsewhere", FieldValue::Number(1.0)),
            "field `elsewhere`, which is not a plan field of `gym/workout`",
        ),
        (
            Field::new("warmup", FieldValue::Number(-1.0)),
            "field `warmup`: ",
        ),
    ] {
        invalid(validate::proposals(&info, &[proposal(bad)]), needle);
    }
    invalid(
        validate::proposals(
            &info,
            &[proposal(Field::new("warmup", FieldValue::Number(-1.0)))],
        ),
        "minimum",
    );
}

#[test]
fn runtime_validation_module_is_usable_on_its_own() {
    let info = rt().info().clone();
    assert!(validate::proposals(&info, &[p("a")]).is_ok());
    assert!(validate::stats(&[Stat::new("a", "b")]).is_ok());
    assert!(validate::attachments(&[Attachment::new("a", Span::new(0, 1))]).is_ok());
    assert!(validate::warnings(&info, &ctx(), None, &[]).is_ok());
}

#[test]
fn runtime_logs_are_truncated_at_a_char_boundary() {
    use diurna_host::{Level, MAX_LOG_MESSAGE_BYTES};
    let buffer = LogBuffer::new(10);
    let rt = NativeRuntime::<Loud>::new(std::sync::Arc::new(buffer.clone())).unwrap();
    rt.plan(&ctx()).unwrap();
    let lines = buffer.lines("loud");
    assert_eq!(lines.len(), 2);
    assert!(lines[0].message.len() <= MAX_LOG_MESSAGE_BYTES);
    assert!(lines[0].message.len() >= MAX_LOG_MESSAGE_BYTES - 1);
    assert!(lines[0].message.starts_with("aé"));
    assert_eq!(
        (lines[1].level, lines[1].message.as_str()),
        (Level::Warn, "short")
    );
}
