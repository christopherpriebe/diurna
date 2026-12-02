//! The `command` and `parse` hooks through the runtime and the registry: the
//! edits of a prepared command are validated as a whole and stay in the
//! plugin's own namespace (D55), a plugin's refusal is not a failure, and a
//! readings list is checked against the plugin's types.

mod common;

use std::sync::Mutex;

use diurna_host::{
    validate, CallError, ContextBuilder, Health, LogBuffer, Moment, NativeRuntime, PluginRuntime,
    Registry, Reply, MAX_DETAILS, MAX_EDITS, MAX_READINGS, MAX_STRING_BYTES,
};
use diurna_sdk::prelude::*;
use diurna_store::{NewItem, Store};

/// What `Cmd::prepare` returns next; tests that use it hold [`LOCK`].
static ANSWER: Mutex<Option<Result<Prepared, String>>> = Mutex::new(None);
/// What `Cmd::parse` returns next.
static READINGS: Mutex<Vec<Reading>> = Mutex::new(Vec::new());
/// Serialises the tests that use the statics.
static LOCK: Mutex<()> = Mutex::new(());

/// A plugin with an item type with a plan field and an extension field, a
/// setting with a range, an own collection and a `reads` of nothing, whose
/// command and parser say what the statics say.
struct Cmd;

impl Plugin for Cmd {
    const HOOKS: &'static [Hook] = &[Hook::Timing, Hook::Command, Hook::Parse];

    fn describe() -> Info {
        Info::new("cmd", "Cmd", "0.1.0")
            .item_type(
                ItemType::new("thing", "Thing", "#2f9e44")
                    .field("count", Kind::number().range(0.0, 10.0), Phase::Plan)
                    .field("mood", Kind::choices(["a", "b", "c"]), Phase::Both),
            )
            .extension(ExtensionDef::new("pad").applies_to(["*"]).field(
                "pad_note",
                Kind::text(),
                Phase::Plan,
            ))
            .setting(FieldDef::setting("limit", Kind::number().range(0.0, 10.0)))
            .collection(CollectionDef::new("tags", "Tags", "label").field("label", Kind::text()))
            .command(CommandDef::new("go", "Go").target(CommandTarget::Item))
            .parse_keywords(["thing"])
    }

    fn prepare(_: &Invocation) -> Result<Prepared, String> {
        ANSWER
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .unwrap_or_else(|| Err("nothing scripted".into()))
    }

    fn parse(_: &ParseInput) -> Vec<Reading> {
        READINGS.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// A second plugin whose names the first must not touch.
struct Other;

impl Plugin for Other {
    const HOOKS: &'static [Hook] = &[];

    fn describe() -> Info {
        Info::new("other", "Other", "0.1.0")
            .item_type(ItemType::new("task", "Task", "#1c7ed6").field(
                "effort",
                Kind::number(),
                Phase::Plan,
            ))
            .setting(FieldDef::setting("secret", Kind::number()))
            .collection(CollectionDef::new("tags", "Tags", "label").field("label", Kind::text()))
    }
}

fn day() -> Date {
    Date::new(2026, 10, 12).unwrap()
}

fn thing(id: &str) -> Item {
    Item::new(id, "cmd/thing", "Thing", day(), Span::new(540, 600))
}

fn foreign(id: &str) -> Item {
    Item::new(id, "other/task", "Task", day(), Span::new(540, 600))
}

fn invocation() -> Invocation {
    Invocation {
        command: "go".into(),
        item: Some(thing("t1")),
        day: None,
        ctx: Context::new(
            day(),
            600,
            day(),
            vec![thing("t1"), thing("t2"), foreign("f1")],
            vec![],
        ),
    }
}

fn runtime() -> NativeRuntime<Cmd> {
    NativeRuntime::<Cmd>::with_log_buffer(&LogBuffer::default()).unwrap()
}

/// Locks the statics and scripts the answer of `prepare`.
fn script(answer: Result<Prepared, String>) -> std::sync::MutexGuard<'static, ()> {
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    *ANSWER.lock().unwrap() = Some(answer);
    READINGS.lock().unwrap().clear();
    guard
}

/// Prepares with one edit and returns the runtime's answer.
fn prepare_edit(edit: Edit) -> Result<Result<Prepared, String>, CallError> {
    let _g = script(Ok(Prepared::new("Do it").edit(edit)));
    runtime().prepare(&invocation())
}

/// Asserts the edit is refused as invalid output mentioning `needle`.
fn refused(edit: Edit, needle: &str) {
    match prepare_edit(edit.clone()) {
        Err(CallError::InvalidOutput(m)) => {
            assert!(m.contains(needle), "`{m}` should mention `{needle}`")
        }
        other => panic!("expected {edit:?} to be refused ({needle}), got {other:?}"),
    }
}

fn set_field(item: &str, phase: Phase, key: &str, value: FieldValue) -> Edit {
    Edit::SetField(FieldEdit {
        item_id: item.into(),
        phase,
        field: Field::new(key, value),
    })
}

fn put(collection: &str, key: Option<&str>, fields: Vec<Field>) -> Edit {
    Edit::PutEntry(EntryPut {
        collection: collection.into(),
        key: key.map(Into::into),
        fields,
    })
}

fn label(text: &str) -> Field {
    Field::new("label", FieldValue::Text(text.into()))
}

#[test]
fn commands_edits_within_the_namespace_are_accepted_and_normalised() {
    let edits = vec![
        // An own field, a field of an own extension (on another plugin's item too), choices
        // given out of declared order.
        set_field("t1", Phase::Plan, "count", FieldValue::Number(3.0)),
        set_field(
            "t1",
            Phase::Plan,
            "mood",
            FieldValue::Choices(vec!["c".into(), "a".into()]),
        ),
        set_field("f1", Phase::Plan, "pad_note", FieldValue::Text("x".into())),
        Edit::ClearField(FieldClear {
            item_id: "t2".into(),
            phase: Phase::Plan,
            key: "count".into(),
        }),
        Edit::SetSetting(Field::new("limit", FieldValue::Number(4.0))),
        Edit::ClearSetting("limit".into()),
        put("cmd/tags", Some("k1"), vec![label("alpha")]),
        Edit::DeleteEntry(EntryDelete {
            collection: "cmd/tags".into(),
            key: "k1".into(),
        }),
        Edit::CreateItem(
            Proposal::new("p", "cmd/thing", "New", day(), Span::new(600, 660), "r")
                .field("count", FieldValue::Number(1.0)),
        ),
        Edit::LogActual(ActualEdit {
            item_id: "t1".into(),
            actual: Span::new(540, 610),
        }),
    ];
    let _g = script(Ok(Prepared {
        summary: "Do it".into(),
        details: vec!["one".into()],
        edits,
    }));
    let Ok(Ok(prepared)) = runtime().prepare(&invocation()) else {
        panic!("a valid command was refused");
    };
    assert_eq!(prepared.edits.len(), 10);
    let Edit::SetField(mood) = &prepared.edits[1] else {
        panic!("the second edit is a set-field");
    };
    assert_eq!(
        mood.field.value,
        FieldValue::Choices(vec!["a".into(), "c".into()]),
        "choices come back in declared order"
    );
}

#[test]
fn commands_edits_outside_namespace_refused() {
    // Fields: not declared by the plugin for the item's type, or not an item
    // the plugin was shown, or a standing proposal.
    refused(
        set_field("f1", Phase::Plan, "effort", FieldValue::Number(1.0)),
        "effort",
    );
    refused(
        set_field("t1", Phase::Plan, "effort", FieldValue::Number(1.0)),
        "effort",
    );
    refused(
        set_field("nope", Phase::Plan, "count", FieldValue::Number(1.0)),
        "not in the invocation",
    );
    refused(
        set_field(
            "proposal:cmd:k",
            Phase::Plan,
            "count",
            FieldValue::Number(1.0),
        ),
        "proposal",
    );
    refused(
        Edit::ClearField(FieldClear {
            item_id: "f1".into(),
            phase: Phase::Plan,
            key: "effort".into(),
        }),
        "effort",
    );
    // Settings of another plugin, or one nobody declares.
    refused(
        Edit::SetSetting(Field::new("secret", FieldValue::Number(1.0))),
        "secret",
    );
    refused(Edit::ClearSetting("secret".into()), "secret");
    // Collections: another plugin's, with the same local name.
    refused(put("other/tags", None, vec![label("x")]), "other/tags");
    refused(
        Edit::DeleteEntry(EntryDelete {
            collection: "other/tags".into(),
            key: "k".into(),
        }),
        "other/tags",
    );
    // New items of another plugin's type; actuals of another plugin's items.
    refused(
        Edit::CreateItem(Proposal::new(
            "p",
            "other/task",
            "New",
            day(),
            Span::new(600, 660),
            "r",
        )),
        "other/task",
    );
    refused(
        Edit::LogActual(ActualEdit {
            item_id: "f1".into(),
            actual: Span::new(540, 600),
        }),
        "not one of plugin",
    );
}

#[test]
fn commands_edits_that_do_not_fit_their_declaration_are_refused() {
    refused(
        set_field("t1", Phase::Plan, "count", FieldValue::Number(11.0)),
        "maximum",
    );
    refused(
        set_field("t1", Phase::Actual, "count", FieldValue::Number(1.0)),
        "count",
    );
    refused(
        set_field("t1", Phase::Both, "count", FieldValue::Number(1.0)),
        "phase",
    );
    refused(
        Edit::SetSetting(Field::new("limit", FieldValue::Number(-1.0))),
        "minimum",
    );
    refused(
        put(
            "cmd/tags",
            None,
            vec![Field::new("colour", FieldValue::Text("x".into()))],
        ),
        "colour",
    );
    refused(put("cmd/tags", None, vec![]), "Required");
    refused(put("cmd/tags", None, vec![label("   ")]), "Required");
    refused(put("cmd/tags", Some(""), vec![label("x")]), "key");
    refused(
        Edit::CreateItem(
            Proposal::new("p", "cmd/thing", "New", day(), Span::new(600, 660), "r")
                .field("mood", FieldValue::Choices(vec!["z".into()])),
        ),
        "mood",
    );
    refused(
        Edit::LogActual(ActualEdit {
            item_id: "t1".into(),
            actual: Span::new(600, 600),
        }),
        "empty",
    );
    refused(
        Edit::LogActual(ActualEdit {
            item_id: "t1".into(),
            actual: Span::new(0, 10_000),
        }),
        "range",
    );
}

#[test]
fn commands_one_bad_edit_refuses_the_whole_command_and_counts_as_a_failure() {
    let good = set_field("t1", Phase::Plan, "count", FieldValue::Number(3.0));
    let bad = set_field("t1", Phase::Plan, "count", FieldValue::Number(99.0));
    let _g = script(Ok(Prepared::new("Do it").edit(good).edit(bad)));
    let registry = Registry::new();
    registry.register(runtime()).unwrap();

    let reply = registry.prepare("cmd", 1_000, &invocation()).unwrap();
    let Reply::Failed(message) = reply else {
        panic!("expected a failed call, got {reply:?}");
    };
    assert!(message.contains("edit 2"), "{message}");
    assert!(message.contains("maximum"), "{message}");
    assert_eq!(registry.health("cmd").unwrap().consecutive_failures(), 1);
}

#[test]
fn commands_the_plugin_declining_is_not_a_failure() {
    let _g = script(Err("Select an item first.".into()));
    let registry = Registry::new();
    registry.register(runtime()).unwrap();
    for _ in 0..5 {
        let reply = registry.prepare("cmd", 1_000, &invocation()).unwrap();
        assert_eq!(reply, Reply::Done(Err("Select an item first.".into())));
    }
    assert_eq!(registry.health("cmd").unwrap(), Health::Healthy);
}

#[test]
fn commands_a_refusal_message_is_bounded() {
    let _g = script(Err("x".repeat(MAX_STRING_BYTES * 3)));
    let Ok(Err(message)) = runtime().prepare(&invocation()) else {
        panic!("a refusal passes through");
    };
    assert!(message.len() <= MAX_STRING_BYTES, "{} bytes", message.len());
    assert!(message.starts_with("xxx"));
    // Cut on a character boundary.
    *ANSWER.lock().unwrap() = Some(Err("é".repeat(MAX_STRING_BYTES)));
    let Ok(Err(message)) = runtime().prepare(&invocation()) else {
        panic!("a refusal passes through");
    };
    assert!(message.len() <= MAX_STRING_BYTES);
}

#[test]
fn commands_create_item_errors_name_the_edit() {
    refused(
        Edit::CreateItem(Proposal::new(
            "p",
            "other/task",
            "New",
            day(),
            Span::new(600, 660),
            "r",
        )),
        "edit 1 (create-item)",
    );
    refused(
        Edit::CreateItem(
            Proposal::new("p", "cmd/thing", "New", day(), Span::new(600, 660), "r")
                .field("count", FieldValue::Number(99.0)),
        ),
        "edit 1 (create-item)",
    );
    // A span the store refuses is refused here, so the command is never offered.
    refused(
        Edit::CreateItem(Proposal::new(
            "p",
            "cmd/thing",
            "New",
            day(),
            Span::new(1500, 2940),
            "r",
        )),
        "edit 1 (create-item)",
    );
}

#[test]
fn commands_limits_on_edits_details_and_size() {
    let many: Vec<Edit> = (0..=MAX_EDITS)
        .map(|_| Edit::ClearSetting("limit".into()))
        .collect();
    let _g = script(Ok(Prepared {
        summary: "s".into(),
        details: vec![],
        edits: many,
    }));
    common::invalid(runtime().prepare(&invocation()), "too many edits");

    *ANSWER.lock().unwrap() = Some(Ok(Prepared {
        summary: "s".into(),
        details: vec!["d".into(); MAX_DETAILS + 1],
        edits: vec![],
    }));
    common::invalid(runtime().prepare(&invocation()), "detail lines");

    *ANSWER.lock().unwrap() = Some(Ok(Prepared::new("  ")));
    common::invalid(runtime().prepare(&invocation()), "blank summary");

    // 80 entries of 4000 bytes pass each check but are 320 KB together.
    let big: Vec<Edit> = (0..80)
        .map(|n| {
            put(
                "cmd/tags",
                Some(&format!("k{n}")),
                vec![label(&"x".repeat(4000))],
            )
        })
        .collect();
    *ANSWER.lock().unwrap() = Some(Ok(Prepared {
        summary: "s".into(),
        details: vec![],
        edits: big,
    }));
    common::invalid(runtime().prepare(&invocation()), "too large");
}

#[test]
fn commands_limits_accept_exactly_the_cap() {
    // Exactly MAX_EDITS edits.
    let edits: Vec<Edit> = (0..MAX_EDITS)
        .map(|_| Edit::ClearSetting("limit".into()))
        .collect();
    let _g = script(Ok(Prepared {
        summary: "s".into(),
        details: vec![],
        edits,
    }));
    let out = runtime().prepare(&invocation()).unwrap().unwrap();
    assert_eq!(out.edits.len(), MAX_EDITS);

    // Exactly MAX_DETAILS detail lines.
    *ANSWER.lock().unwrap() = Some(Ok(Prepared {
        summary: "s".into(),
        details: vec!["d".into(); MAX_DETAILS],
        edits: vec![],
    }));
    let out = runtime().prepare(&invocation()).unwrap().unwrap();
    assert_eq!(out.details.len(), MAX_DETAILS);
}

#[test]
fn commands_limits_accept_edits_of_exactly_the_byte_cap() {
    // 64 entries of about 4000 bytes, the first one padded until the encoded
    // size of all the edits is exactly the cap.
    let entries = |first: usize| -> Vec<Edit> {
        (0..64)
            .map(|n| {
                let len = if n == 0 { first } else { 4000 };
                put(
                    "cmd/tags",
                    Some(&format!("k{n}")),
                    vec![label(&"x".repeat(len))],
                )
            })
            .collect()
    };
    let prepared = |first: usize| Prepared {
        summary: "s".into(),
        details: vec![],
        edits: entries(first),
    };
    // Each padding byte is one encoded byte.
    let base = prepared(0).edits_size();
    let first = validate::MAX_EDITS_BYTES - base;
    assert!(first <= MAX_STRING_BYTES, "pad of {first} bytes");
    let exact = prepared(first);
    assert_eq!(exact.edits_size(), validate::MAX_EDITS_BYTES);

    let _g = script(Ok(exact));
    let out = runtime().prepare(&invocation()).unwrap().unwrap();
    assert_eq!(out.edits_size(), validate::MAX_EDITS_BYTES);

    // One byte more is refused.
    let over = prepared(first + 1);
    assert_eq!(over.edits_size(), validate::MAX_EDITS_BYTES + 1);
    *ANSWER.lock().unwrap() = Some(Ok(over));
    common::invalid(runtime().prepare(&invocation()), "too large");
}

#[test]
fn commands_a_plugin_without_the_hook_is_skipped() {
    struct Silent;
    impl Plugin for Silent {
        const HOOKS: &'static [Hook] = &[];
        fn describe() -> Info {
            Info::new("silent", "Silent", "0.1.0")
        }
    }
    let registry = Registry::new();
    registry
        .register(NativeRuntime::<Silent>::with_log_buffer(&LogBuffer::default()).unwrap())
        .unwrap();
    assert_eq!(
        registry.prepare("silent", 0, &invocation()).unwrap(),
        Reply::Skipped
    );
    let input = parse_input();
    assert_eq!(registry.parse("silent", 0, &input).unwrap(), Reply::Skipped);
    assert!(registry.prepare("ghost", 0, &invocation()).is_err());
}

#[test]
fn commands_context_holds_the_selected_item_and_collections() {
    let mut store = Store::open_in_memory().unwrap();
    let id = store
        .create_item(&NewItem::one_off("cmd/thing", "Thing", day(), 540, 60))
        .unwrap();
    let far = store
        .create_item(&NewItem::one_off(
            "cmd/thing",
            "Far",
            day().add_days(40).unwrap(),
            540,
            60,
        ))
        .unwrap();
    store
        .set_field(
            &id,
            None,
            "cmd",
            "count",
            Phase::Plan,
            &FieldValue::Number(2.0),
        )
        .unwrap();
    let rules = diurna_store::CollectionRules::new(Vec::<String>::new(), 10);
    store
        .put_collection_entry("cmd", "cmd/tags", &rules, None, &[label("alpha")])
        .unwrap();
    let registry = Registry::new();
    registry.register(runtime()).unwrap();
    let moment = Moment {
        today: day(),
        now: 600,
        now_ms: 0,
    };
    let builder = ContextBuilder::new(&registry, &store);

    let built = builder
        .command_context(moment, &[], "cmd", Some((&id, day())))
        .unwrap();
    let item = built.item.expect("the selected item");
    assert_eq!(item.id, id);
    assert_eq!(item.data[0].plan[0].value, FieldValue::Number(2.0));
    assert_eq!(built.context.collections[0].id, "cmd/tags");
    assert_eq!(built.context.collections[0].entries.len(), 1);

    // Outside the plugin's history window, the item still arrives.
    let far_day = day().add_days(40).unwrap();
    let built = builder
        .command_context(moment, &[], "cmd", Some((&far, far_day)))
        .unwrap();
    assert_eq!(built.item.unwrap().id, far);
    assert!(built.context.items.iter().all(|i| i.id != far));

    // Without a target there is no item; an unknown occurrence is an error.
    assert!(builder
        .command_context(moment, &[], "cmd", None)
        .unwrap()
        .item
        .is_none());
    assert!(builder
        .command_context(moment, &[], "cmd", Some(("missing", day())))
        .is_err());
}

fn parse_input() -> ParseInput {
    ParseInput {
        text: "thing x".into(),
        today: day(),
        now: 600,
        selected: day(),
        core: CoreReading {
            date: day(),
            planned: None,
            words: vec!["thing".into(), "x".into()],
        },
        settings: vec![],
    }
}

fn reading(score: f32) -> Reading {
    Reading {
        score,
        type_id: "cmd/thing".into(),
        title: "Thing".into(),
        date: day(),
        planned: Some(Span::new(540, 600)),
        plan: vec![Field::new("count", FieldValue::Number(2.0))],
        summary: "A thing".into(),
    }
}

fn parse_with(readings: Vec<Reading>) -> Result<Vec<Reading>, CallError> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    *READINGS.lock().unwrap() = readings;
    runtime().parse(&parse_input())
}

#[test]
fn parser_readings_are_checked_against_the_plugins_types() {
    assert_eq!(parse_with(vec![reading(0.8)]).unwrap().len(), 1);

    common::invalid(parse_with(vec![reading(1.5)]), "score");
    common::invalid(parse_with(vec![reading(f32::NAN)]), "score");
    let other = Reading {
        type_id: "other/task".into(),
        ..reading(0.5)
    };
    common::invalid(parse_with(vec![other]), "other/task");
    let blank = Reading {
        title: " ".into(),
        ..reading(0.5)
    };
    common::invalid(parse_with(vec![blank]), "blank title");
    let inverted = Reading {
        planned: Some(Span::new(600, 540)),
        ..reading(0.5)
    };
    common::invalid(parse_with(vec![inverted]), "inverted");
    let unknown = Reading {
        plan: vec![Field::new("effort", FieldValue::Number(1.0))],
        ..reading(0.5)
    };
    common::invalid(parse_with(vec![unknown]), "effort");
    let range = Reading {
        plan: vec![Field::new("count", FieldValue::Number(20.0))],
        ..reading(0.5)
    };
    common::invalid(parse_with(vec![range]), "maximum");
    common::invalid(
        parse_with(vec![reading(0.5); MAX_READINGS + 1]),
        "too many readings",
    );
}

#[test]
fn parser_readings_accept_exactly_the_cap() {
    assert_eq!(
        parse_with(vec![reading(0.5); MAX_READINGS]).unwrap().len(),
        MAX_READINGS
    );
    assert_eq!(MAX_READINGS, 16);
}

#[test]
fn parser_readings_planned_span_must_be_one_the_calendar_can_store() {
    // Ordered and inside the span limits, but the store would refuse them:
    // too long a day, and a start past the last day the store allows.
    for planned in [Span::new(0, 1441), Span::new(1500, 2940)] {
        let unstorable = Reading {
            planned: Some(planned),
            ..reading(0.5)
        };
        common::invalid(
            parse_with(vec![unstorable]),
            &format!(
                "has a planned span ({} to {}) the calendar cannot store",
                planned.start, planned.end
            ),
        );
    }
    for planned in [Span::new(0, 1440), Span::new(1400, 2840)] {
        let fine = Reading {
            planned: Some(planned),
            ..reading(0.5)
        };
        assert_eq!(parse_with(vec![fine]).unwrap().len(), 1, "{planned:?}");
    }
}

#[test]
fn parser_readings_put_plan_choices_in_declared_order() {
    // `mood` is a choices field of the type; a reading may fill it.
    let r = Reading {
        plan: vec![Field::new(
            "mood",
            FieldValue::Choices(vec!["c".into(), "b".into()]),
        )],
        ..reading(0.5)
    };
    let out = parse_with(vec![r]).unwrap();
    assert_eq!(
        out[0].plan[0].value,
        FieldValue::Choices(vec!["b".into(), "c".into()])
    );
}

#[test]
fn commands_validate_prepared_is_usable_without_a_runtime() {
    let info = Cmd::manifest();
    let mut p = Prepared::new("x").edit(Edit::ClearSetting("limit".into()));
    assert!(validate::prepared(&info, &invocation(), &mut p).is_ok());
    let _ = Other::manifest();
}
