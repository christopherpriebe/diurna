//! The IPC contract between the UI's api client and the Tauri commands.
//!
//! `client.test.ts` checks that the UI sends the argument objects listed in
//! `app/ui/src/lib/api/contract.json` and that the fixture's `types` match the
//! UI's result types; this test sends exactly those objects through Tauri's
//! own IPC dispatch (argument key renaming, `Option`/`null` handling, integer
//! and DTO decoding) into the real command handlers and checks the results
//! against the same fixture. A renamed argument, command or DTO field
//! therefore fails here even though the UI and the Rust unit tests each pass on
//! their own.
//!
//! # What is checked
//!
//! - **Command names**: the registered set equals the fixture's set.
//! - **Success and result shapes**: every fixture entry is sent to a fresh app
//!   (mock runtime, in-memory store, fixed clock) seeded with the ids the
//!   fixture uses, and must succeed. A domain error (`{ code, message }`)
//!   would still show that the arguments decoded, but a seeded call has no
//!   reason to fail, so it is a failure too. The result must have the shape
//!   the fixture declares (`result_check`): the fields of every object, and
//!   the type of every field (`string`, `number`, `boolean`, `date`, a string
//!   union of `enums`, `FieldValue`, `FieldKind`, a type of the fixture, with
//!   `?` and `[]`). A few extra calls ([`extras`]) make the optional parts of
//!   other results non-null. Tests fail if any type is never seen or any
//!   nullable or array field is never non-null or non-empty, unless the
//!   fixture's `uncovered` lists it with a reason (and no longer once it is
//!   covered), so nothing can be listed without being exercised.
//! - **Nullability and types by Rust type**: the values cannot tell `u32`
//!   from `Option<u32>` when the seed always fills it, so `reflect` traces the
//!   DTOs with `serde-reflection` and holds each field's `?`, `[]` and base
//!   type against the fixture (`ipc_contract_nullability_matches_rust_types`).
//! - **Enums**: the fixture's `enums` list the variants of each string union
//!   of the UI, equal to what Rust serialises through an exhaustive match
//!   (`ipc_contract_enums_match`), and `field_values` and `field_kinds` hold
//!   one sample per variant of the SDK's `FieldValue` and `FieldKind`
//!   (`ipc_contract_field_variants_match`).
//! - **Every key matters**: Tauri and serde silently ignore an argument key
//!   Rust does not read, and an absent `Option` is `None`, so a renamed
//!   optional argument (`date` to `day`) would still succeed. For every key
//!   path in an entry's `args` (objects recursively, the first element of
//!   arrays) the call is repeated with that value replaced by one of the
//!   wrong JSON type, and must be rejected with Tauri's plain-string decoding
//!   error. A key Rust does not read is accepted and reported. The input DTOs
//!   also use `deny_unknown_fields`, so a renamed field inside an argument
//!   object fails the call itself.
//!
//! # Layout
//!
//! - `fixture`: parses `contract.json` (its format is described there).
//! - `result_check`: the type-expression grammar and the result checker.
//! - `reflect`: the fixture's field types against the Rust types.
//! - `enums`: the variants of every string union and SDK enum, as Rust
//!   serialises them.
//! - `harness`: the mock app, and the seed data the fixture's ids refer to.
//! - this file: the key walk and the tests.

use crate::common;
pub mod enums;
pub mod fixture;
pub mod harness;
pub mod reflect;
pub mod result_check;

use std::collections::{BTreeMap, BTreeSet};

use diurna_app::api;
use diurna_app::COMMAND_NAMES;
use diurna_builtin::overhead;
use diurna_sdk::{FieldValue, Segment};
use serde_json::{json, Value};

use fixture::{contract, Contract};
use harness::{seed, Harness};
use result_check::{check_result, coverage_problems, Seen, TypeExpr};

/// The JSON pointers of every key in `args`: object keys recursively, and for
/// arrays the first element (and its keys).
fn key_pointers(args: &Value) -> Vec<String> {
    fn walk(value: &Value, prefix: &str, out: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, child) in map {
                    let pointer = format!("{prefix}/{key}");
                    out.push(pointer.clone());
                    walk(child, &pointer, out);
                }
            }
            Value::Array(items) => {
                if let Some(first) = items.first() {
                    let pointer = format!("{prefix}/0");
                    walk(first, &pointer, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(args, "", &mut out);
    out
}

/// A value of the wrong JSON type for `original`: no command argument or
/// field is both a string and a boolean.
fn wrong_type(original: &Value) -> Value {
    if original.is_boolean() {
        json!("x")
    } else {
        json!(true)
    }
}

/// The key paths of `args` that `command` does not read: replacing the value
/// with one of the wrong type is not rejected with a decoding error (a plain
/// string, as opposed to a domain error object).
fn ignored_keys(command: &str, args: &Value) -> Vec<String> {
    key_pointers(args)
        .into_iter()
        .filter(|pointer| {
            let mut probe = args.clone();
            let slot = probe.pointer_mut(pointer).expect("pointer into args");
            *slot = wrong_type(slot);
            let outcome = Harness::for_command(command).invoke(command, &probe);
            !matches!(outcome, Err(Value::String(_)))
        })
        .collect()
}

/// Sends one call and checks its result against `spec`. A nullable result
/// must be non-null here: the seed gives every call something to return.
fn check_call(contract: &Contract, command: &str, args: &Value, spec: &str, seen: &mut Seen) {
    let what = format!("{command} {args}");
    let result = Harness::for_command(command)
        .invoke(command, args)
        .unwrap_or_else(|err| panic!("{what} was rejected: {err}"));
    let mut errors = Vec::new();
    check_result(contract, spec, &result, command, seen, &mut errors);
    assert!(errors.is_empty(), "{what} -> {result}: {errors:#?}");
    assert!(
        !(spec.ends_with('?') && result.is_null()),
        "{what} returned null; the seed should give it a result"
    );
}

#[test]
fn registered_commands_are_exactly_the_fixture_commands() {
    let registered: BTreeSet<&str> = COMMAND_NAMES.iter().copied().collect();
    assert_eq!(
        registered.len(),
        COMMAND_NAMES.len(),
        "a command is registered twice"
    );
    let contract = contract();
    let fixture: BTreeSet<&str> = contract
        .entries
        .iter()
        .map(|e| e.command.as_str())
        .collect();
    assert_eq!(
        fixture.len(),
        contract.entries.len(),
        "a command is listed twice"
    );
    assert_eq!(registered, fixture);
}

/// A call beyond the fixture's, to make parts of the results non-null or
/// non-empty that the fixture's own calls do not reach.
struct Extra {
    command: &'static str,
    args: Value,
    result: &'static str,
    /// Adds what the call needs on top of the seed.
    setup: fn(&Harness),
}

/// Gives `core-overhead` a `gym` preset, which a quick-add line can select.
fn gym_preset(harness: &Harness) {
    let preset = overhead::Preset::new(
        "gym",
        vec![Segment::new("Pack bag", 10)],
        vec![Segment::new("Shower", 15)],
    );
    let db = harness.db();
    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "core-overhead",
        "presets",
        FieldValue::Rows(overhead::presets_to_rows(&[preset])),
    )
    .expect("presets");
    harness.run_plugins();
}

/// Registers a plugin whose `plan` fails and runs it over the visible week.
fn fail_a_plugin(harness: &Harness) {
    common::register_failer(harness.db());
    harness.run_plugins();
}

/// The extra calls. Each is named after what it fills.
fn extras() -> Vec<Extra> {
    let nothing: fn(&Harness) = |_| {};
    let call = |command, args, result, setup| Extra {
        command,
        args,
        result,
        setup,
    };
    vec![
        // `Item.detached_from` needs a detached copy.
        call("get_item", json!({ "id": "d" }), "Item", nothing),
        // `Item.until` and `.source`: a finished series made from a proposal.
        call("get_item", json!({ "id": "r" }), "Item", |h| {
            h.exec("INSERT INTO items (id, type_id, title, date, start_min, dur_min, recur, until, source)
                VALUES ('r', 'core/event', 'Old run', '2026-01-05', 540, 60, 'daily', '2026-02-01', 'sleep:2026-01-04')")
        }),
        // `TypeChanged.filed_date`: an early one-off becomes a night, which is filed under the day before.
        call(
            "set_item_type",
            json!({ "item_id": "k", "date": "2026-10-12", "scope": "this", "type_id": "core-sleep/night" }),
            "TypeChanged",
            |h| {
                h.exec(
                    "INSERT INTO items (id, type_id, title, date, start_min, dur_min)
                VALUES ('k', 'core/event', 'Early', '2026-10-12', 120, 30)",
                )
            },
        ),
        // `TodoSearchHit.block_title` and `.block_start_min`: a todo linked to a block.
        call("search", json!({ "query": "deep" }), "SearchPage", |h| {
            h.exec(
                "INSERT INTO todos (id, text, block_id, block_date)
                VALUES ('y', 'deep linked', 'e', '2026-10-11')",
            )
        }),
        // `QuickReading.recur` and `.until`.
        call(
            "parse_readings",
            json!({ "input": "/event Standup weekdays until 2026-10-23", "selected_date": "2026-10-12" }),
            "QuickReading[]",
            nothing,
        ),
        // `QuickReading.plugin`, `.summary` and `.plan`: a plugin's parser.
        call(
            "parse_readings",
            json!({ "input": "/chore sweep", "selected_date": "2026-10-12" }),
            "QuickReading[]",
            |h| common::register_chorer(h.db()),
        ),
        // `PluginData.actual`: a value of the actual phase.
        call(
            "plugin_fields",
            json!({ "item_id": "i", "date": "2026-10-12" }),
            "PluginData[]",
            |h| {
                h.exec(
                    "INSERT INTO item_fields (item_id, date, plugin, key, phase, value_json)
                VALUES ('i', '2026-10-12', 'core-sleep', 'quality', 'actual', '{\"number\":4}')",
                )
            },
        ),
        // `QuickReading.preset`, and `.warnings` (`+todos` on something that is no block).
        call(
            "parse_readings",
            json!({ "input": "gym fri +todos", "selected_date": "2026-10-12" }),
            "QuickReading[]",
            gym_preset,
        ),
        // `Health.error`: a plugin whose call failed.
        call("list_plugins", json!({}), "Plugin[]", fail_a_plugin),
        // `LogLine.hook`: the line the host logs for a failed call.
        call(
            "plugin_logs",
            json!({ "plugin": "failer" }),
            "LogLine[]",
            fail_a_plugin,
        ),
        // `AddedTask.warnings`: words a task line cannot use.
        call(
            "add_task_line",
            json!({ "text": "Pay rent due 13/45 !high !low", "parent_id": null, "link": null }),
            "AddedTask",
            nothing,
        ),
    ]
}

/// Accepts one of two chores whose reasons count the items shown, so that the
/// next recompute changes the other: the `plugins:update` event (the payload
/// of `plugin_state`, as pushed after a recompute) then has a proposal in
/// `proposals.updated`, which no command's result has (`Proposal.plan` and
/// `ProposalDiff.updated`).
fn check_update_event(contract: &Contract, seen: &mut Seen) {
    let harness = Harness::for_command("accept_proposal");
    common::register_chorer(harness.db());
    harness.run_plugins();
    harness
        .invoke(
            "accept_proposal",
            &json!({ "plugin": "chorer", "key": "a", "actual": null }),
        )
        .expect("accept a chore");
    let update = common::flush(harness.db());
    let event = serde_json::to_value(update).expect("json");
    let mut errors = Vec::new();
    check_result(
        contract,
        "PluginsUpdate",
        &event,
        "event",
        seen,
        &mut errors,
    );
    assert!(errors.is_empty(), "{event}: {errors:#?}");
}

/// The `data:changed` event (D106): the payload the watcher pushes after
/// another process wrote, as the UI's `DataChanged`. No command returns it, so
/// it is made the way the app makes it, by a second connection's commit, and
/// polled. Both shapes of the contract are produced: a commit that records an
/// undo step names it (`newest_step` an integer), and one that records none
/// while the history is empty (an app setting, which is not an undo step) gives
/// `newest_step: null`.
fn check_data_event(contract: &Contract, seen: &mut Seen) {
    // A step: the outside process adds a todo.
    let event = outside_event(|store| {
        store.add_todo("From outside").expect("outside write");
    });
    assert!(event["newest_step"].is_i64(), "{event}");
    check_data_event_shape(contract, &event, seen);
    // No step: an app setting is written, and the history was empty.
    let event = outside_event(|store| {
        assert!(
            store.next_undo().expect("history").is_none(),
            "the history starts empty"
        );
        store
            .set_app_setting("plugins_off", "[]")
            .expect("outside setting");
    });
    assert!(event["newest_step"].is_null(), "{event}");
    check_data_event_shape(contract, &event, seen);
}

/// Opens a fresh data folder with the app's `Db` (and its watcher) over one
/// connection, lets `write` commit through a second one, and returns the
/// `data:changed` payload the watcher pushed, as JSON.
fn outside_event(write: impl FnOnce(&mut diurna_store::Store)) -> serde_json::Value {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("diurna.sqlite");
    // The other process's connection, and the app's inside `db`.
    let mut store = diurna_store::Store::open(&path).expect("store");
    let db = diurna_app::commands::Db::new(
        diurna_store::Store::open(&path).expect("store"),
        Box::new(common::clock()),
    )
    .expect("built-ins load");
    let (tx, rx) = std::sync::mpsc::channel();
    let _watcher = db
        .start_watcher_every(std::time::Duration::from_millis(20), move |change| {
            let _ = tx.send(change);
        })
        .expect("watcher");
    write(&mut store);
    let change = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("a change");
    serde_json::to_value(change).expect("json")
}

/// Validates a `data:changed` payload against the contract's `DataChanged`.
fn check_data_event_shape(contract: &Contract, event: &serde_json::Value, seen: &mut Seen) {
    let mut errors = Vec::new();
    check_result(contract, "DataChanged", event, "event", seen, &mut errors);
    assert!(errors.is_empty(), "{event}: {errors:#?}");
}

/// Sends one extra call and checks its result.
fn check_extra(contract: &Contract, extra: &Extra, seen: &mut Seen) {
    let harness = Harness::for_command(extra.command);
    (extra.setup)(&harness);
    let what = format!("{} {}", extra.command, extra.args);
    let result = harness
        .invoke(extra.command, &extra.args)
        .unwrap_or_else(|err| panic!("{what} was rejected: {err}"));
    let mut errors = Vec::new();
    check_result(
        contract,
        extra.result,
        &result,
        extra.command,
        seen,
        &mut errors,
    );
    assert!(errors.is_empty(), "{what} -> {result}: {errors:#?}");
}

#[test]
fn every_fixture_call_succeeds_with_the_declared_result() {
    let contract = contract();
    let mut seen = Seen::default();
    for entry in contract.entries.iter().filter(|e| can_run(&e.command)) {
        let spec = entry
            .result
            .as_deref()
            .unwrap_or_else(|| panic!("{} has no result type", entry.command));
        check_call(&contract, &entry.command, &entry.args, spec, &mut seen);
    }
    for extra in extras() {
        check_extra(&contract, &extra, &mut seen);
    }
    check_update_event(&contract, &mut seen);
    check_data_event(&contract, &mut seen);

    let skipped = |name: &str| common::sample_component().is_none() && WASM_TYPES.contains(&name);
    let declared: BTreeSet<String> = contract
        .types
        .keys()
        .filter(|name| !skipped(name))
        .cloned()
        .collect();
    assert_eq!(
        declared, seen.types,
        "every type of the fixture must be seen in a result (left: declared, right: seen)"
    );
    let problems = coverage_problems(
        &contract,
        &seen,
        contract.types.iter().filter(|(name, _)| !skipped(name)),
    );
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The type expressions name types that exist, and the checker rejects a
/// wrong leaf. (The real results are checked by
/// `every_fixture_call_succeeds_with_the_declared_result`.)
#[test]
fn ipc_contract_leaf_types_match() {
    let contract = contract();
    for (name, spec) in contract.all_types() {
        for (field, expr) in &spec.fields {
            for alternative in TypeExpr::parse(expr).names {
                let known = [
                    "string",
                    "number",
                    "boolean",
                    "date",
                    "FieldValue",
                    "FieldKind",
                ]
                .contains(&alternative)
                    || contract.enums.contains_key(alternative)
                    || contract.spec(alternative).is_some();
                assert!(known, "{name}.{field}: unknown type {alternative}");
            }
        }
    }
    // The checker itself rejects a wrong leaf: a string where a number is
    // declared, a value outside the union, a malformed date, a variant the
    // SDK does not have, a missing null.
    let bad = |spec: &str, value: Value| {
        let mut errors = Vec::new();
        check_result(
            &contract,
            spec,
            &value,
            "x",
            &mut Seen::default(),
            &mut errors,
        );
        !errors.is_empty()
    };
    assert!(bad("number", json!("5")));
    assert!(bad("string", json!(5)));
    assert!(bad("boolean", json!("true")));
    assert!(bad("string?", json!(5)));
    assert!(bad("string", Value::Null));
    assert!(bad("date", json!("2026-1-2")));
    assert!(bad("Priority", json!("urgent")));
    assert!(bad("Priority[]", json!(["low", "urgent"])));
    assert!(bad("FieldValue", json!({ "colour": "red" })));
    assert!(bad("FieldValue", json!({ "number": "8" })));
    assert!(bad("FieldKind", json!("nope")));
    assert!(!bad("date?", Value::Null));
    assert!(!bad("Priority[]", json!(["low", "high"])));
    assert!(!bad("FieldValue", json!({ "day": "2026-10-20" })));
    assert!(!bad("FieldKind", json!("flag")));
    // And through a type: a leaf of the wrong type inside an object.
    let mut span = json!({ "start": 1, "end": 2 });
    assert!(!bad("Span", span.clone()));
    span["end"] = json!("2");
    assert!(bad("Span", span));
}

/// Every field's `?`, `[]` and base type agree with the Rust type, whatever
/// the seed holds.
#[test]
fn ipc_contract_nullability_matches_rust_types() {
    let problems = reflect::problems(&contract());
    assert!(problems.is_empty(), "{problems:#?}");
}

/// The built-in ids the UI keeps copies of are the ones `diurna_core::builtin`
/// defines.
#[test]
fn ipc_contract_builtin_ids_match() {
    use diurna_core::builtin;
    let expected = BTreeMap::from([
        ("core_plugin", builtin::CORE_PLUGIN_ID),
        ("event_type", builtin::EVENT_TYPE_ID),
        ("block_type", builtin::BLOCK_TYPE_ID),
        ("sleep_plugin", builtin::SLEEP_PLUGIN_ID),
        ("sleep_night_type", builtin::SLEEP_NIGHT_TYPE_ID),
    ]);
    let ids = contract().builtin_ids;
    assert_eq!(ids.len(), expected.len(), "builtin_ids: {ids:?}");
    for (role, id) in expected {
        assert_eq!(
            ids.get(role).map(String::as_str),
            Some(id),
            "builtin_ids.{role}"
        );
    }
}

/// The fixture's enums are what Rust serialises, variant for variant.
#[test]
fn ipc_contract_enums_match() {
    let contract = contract();
    let rust = enums::rust_enums();
    assert_eq!(
        contract.enums.keys().collect::<Vec<_>>(),
        rust.keys().collect::<Vec<_>>(),
        "the fixture and the Rust test list different enums"
    );
    for (name, rust_values) in &rust {
        assert_eq!(&contract.enums[name], rust_values, "enum {name}");
    }
    let problems = enums::spellings_disagree();
    assert!(problems.is_empty(), "{problems:#?}");
    // Every enum named by a field is declared, and every declared one is
    // named by a field or has a reason in `enum_uses`.
    let used: BTreeSet<&str> = contract
        .all_types()
        .flat_map(|(_, t)| t.fields.values())
        .flat_map(|expr| TypeExpr::parse(expr).names)
        .collect();
    for name in contract.enums.keys() {
        assert!(
            used.contains(name.as_str()) != contract.enum_uses.contains_key(name),
            "enum {name} is either the type of a field or listed in enum_uses, not both or neither"
        );
    }
    for name in contract.enum_uses.keys() {
        assert!(
            contract.enums.contains_key(name),
            "enum_uses names {name}, which is no enum"
        );
    }
}

/// One sample per `FieldValue` and `FieldKind` variant: Rust serialises the
/// fixture's samples, and reads them back unchanged.
#[test]
fn ipc_contract_field_variants_match() {
    let contract = contract();
    let values = enums::field_value_samples();
    assert_eq!(
        contract.field_values.into_iter().collect::<Vec<_>>(),
        values.clone().into_iter().collect::<Vec<_>>(),
        "field_values"
    );
    let kinds = enums::field_kind_samples();
    assert_eq!(
        contract.field_kinds.into_iter().collect::<Vec<_>>(),
        kinds.clone().into_iter().collect::<Vec<_>>(),
        "field_kinds"
    );
    for (name, sample) in &values {
        let value: diurna_sdk::FieldValue =
            serde_json::from_value(sample.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(
            &serde_json::to_value(value).expect("json"),
            sample,
            "{name}"
        );
    }
    for (name, sample) in &kinds {
        let kind: diurna_sdk::FieldKind =
            serde_json::from_value(sample.clone()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(&serde_json::to_value(kind).expect("json"), sample, "{name}");
    }
}

#[test]
fn every_key_of_every_call_is_read_by_the_command() {
    for entry in contract().entries.iter().filter(|e| can_run(&e.command)) {
        let ignored = ignored_keys(&entry.command, &entry.args);
        assert!(
            ignored.is_empty(),
            "{}: the command ignores these argument keys: {ignored:?}",
            entry.command
        );
    }
}

/// Guards the key walk itself: renamed optional arguments, which still
/// succeed, must be reported.
#[test]
fn a_renamed_optional_argument_is_reported_as_ignored() {
    let cases = [
        (
            "set_note",
            json!({ "item_id": "i", "day": null, "body": "b" }),
            "/day",
        ),
        ("set_until", json!({ "id": "s", "untl": null }), "/untl"),
        (
            "get_note",
            json!({ "item_id": "i", "date": null, "extra": 1 }),
            "/extra",
        ),
    ];
    for (command, args, ignored) in cases {
        assert_eq!(ignored_keys(command, &args), [ignored], "{command}");
    }
}

#[test]
fn a_renamed_required_argument_is_a_decoding_error() {
    let err = Harness::new(seed)
        .invoke("get_item", &json!({ "itemId": "i" }))
        .expect_err("wrong key must be rejected");
    assert!(err.is_string(), "expected a decoding error, got {err}");
}

#[test]
fn an_unknown_command_is_rejected() {
    let err = Harness::new(seed)
        .invoke("no_such_command", &json!({}))
        .expect_err("unknown command must be rejected");
    assert!(err.is_string(), "expected a plain-string error, got {err}");
}

/// The input DTOs refuse unknown fields, so a renamed field inside an
/// argument object cannot be dropped silently.
#[test]
fn unknown_fields_in_input_objects_are_decoding_errors() {
    let harness = Harness::new(seed);
    let new_item = json!({ "type_id": "core/event", "title": "T", "date": "2026-10-12",
        "start_min": 60, "dur_min": 30 });
    let cases = [
        (
            "update_item",
            json!({ "id": "i", "edit": { "titel": "T" } }),
        ),
        (
            "create_item",
            json!({ "item": { "recurrence": "weekly", "type_id": "core/event", "title": "T",
                "date": "2026-10-12", "start_min": 60, "dur_min": 30 } }),
        ),
        (
            "quick_add",
            json!({ "reading": { "extra": 1, "type_id": "core/event", "title": "T",
                "date": "2026-10-12", "start_min": 60, "dur_min": 30 } }),
        ),
        (
            "add_task",
            json!({ "fields": { "text": "T", "due": null, "priority": null, "estimate": 30 },
                "parent_id": null, "link": null }),
        ),
        (
            "add_task",
            json!({ "fields": { "text": "T", "due": null, "priority": null, "estimate_min": null },
                "parent_id": null, "link": { "item_id": "i", "date": "2026-10-12", "extra": 1 } }),
        ),
        (
            "add_task_line",
            json!({ "text": "T", "parent_id": null,
                "link": { "item_id": "i", "date": "2026-10-12", "extra": 1 } }),
        ),
        (
            "apply_fill",
            json!({ "assignments": [{ "todo_id": "f1", "item_id": "b", "date": "2026-10-11",
                "minutes": 30, "late": false, "extra": 1 }] }),
        ),
        (
            "set_plugin_field",
            json!({ "slot": { "item_id": "i", "date": null, "plugin": "core-overhead",
                "key": "before", "phase": "plan", "day": null },
                "value": { "segments": [] } }),
        ),
        (
            "clear_plugin_field",
            json!({ "slot": { "item_id": "i", "date": null, "plugin": "core-overhead",
                "key": "before", "phase": "plan", "extra": 1 } }),
        ),
    ];
    for (command, args) in cases {
        let err = harness
            .invoke(command, &args)
            .expect_err("an unknown field must be rejected");
        assert!(
            err.is_string(),
            "{command}: expected a decoding error, got {err}"
        );
    }
    // The same objects without the stray field are accepted.
    harness
        .invoke("create_item", &json!({ "item": new_item }))
        .expect("a valid item");
}

/// A malformed date in the fill's inputs is a domain error, not a decoding
/// error: `apply_fill` carries its dates as strings.
#[test]
fn a_bad_date_in_the_fill_is_invalid() {
    let harness = Harness::for_command("apply_fill");
    let err = harness
        .invoke(
            "apply_fill",
            &json!({ "assignments": [{ "todo_id": "f1", "item_id": "b", "date": "soon",
                "minutes": 30, "late": false }] }),
        )
        .expect_err("a malformed date is invalid");
    assert_eq!(err["code"], "invalid", "{err}");
}

/// A domain error is a `{ code, message }` object, which is how the tests
/// above tell it apart from a decoding error.
#[test]
fn a_domain_error_is_a_code_and_message_object() {
    let harness = Harness::new(seed);
    let err = harness
        .invoke("get_actual", &json!({ "item_id": "i", "date": "nope" }))
        .expect_err("a malformed date is invalid");
    assert_eq!(err["code"], "invalid", "{err}");
    assert!(err["message"].is_string(), "{err}");
}

/// The commands that change items or their actuals, so plugins that read
/// them have to run again.
const CHANGING: &[&str] = &[
    "create_item",
    "update_item",
    "delete_item",
    "edit_occurrence",
    "set_item_type",
    "copy_days",
    "copy_range",
    "skip",
    "restore",
    "set_until",
    "set_series_start",
    "set_recur",
    "set_actual",
    "clear_actual",
    "start_timer",
    "stop_timer",
    "duplicate",
    "quick_add",
    "undo",
    "undo_step",
    "set_plugin_field",
    "clear_plugin_field",
    "set_plugin_setting",
    "clear_plugin_setting",
    "put_collection_entry",
    "delete_collection_entry",
    "move_collection_entry",
    "run_command",
    "accept_proposal",
    "dismiss_proposal",
    "edit_proposal",
];

/// The commands that report the visible window or re-enable a plugin.
const MARKING: &[&str] = &[
    "set_visible_window",
    "re_enable_plugin",
    "install_plugin",
    "uninstall_plugin",
    "set_plugin_enabled",
];

/// The commands that need the sample component (they are skipped when the
/// `wasm32-wasip2` target is missing and `DIURNA_SKIP_WASM=1`), and the result
/// types only they produce.
const WASM_COMMANDS: &[&str] = &["install_plugin", "uninstall_plugin"];
const WASM_TYPES: &[&str] = &["InstalledPlugin"];

/// Whether `command` can run here: those that need the component are skipped
/// without it.
fn can_run(command: &str) -> bool {
    !WASM_COMMANDS.contains(&command) || common::sample_component().is_some()
}

/// Everything dirty-free after the first recompute, a command either reports
/// to the scheduler (`next_due_ms` is set) or leaves it alone.
fn dirty_after(command: &str, args: &Value) -> bool {
    let harness = Harness::for_command(command);
    harness.run_plugins();
    assert_eq!(
        harness.db().host().next_due_ms(),
        None,
        "{command}: not settled"
    );
    harness
        .invoke(command, args)
        .unwrap_or_else(|err| panic!("{command} was rejected: {err}"));
    harness.db().host().next_due_ms().is_some()
}

#[test]
fn commands_that_change_items_report_them_to_the_scheduler() {
    for entry in &contract().entries {
        if CHANGING.contains(&entry.command.as_str()) {
            assert!(
                dirty_after(&entry.command, &entry.args),
                "{} did not report a change",
                entry.command
            );
        }
    }
}

#[test]
fn commands_that_change_the_window_or_a_plugin_mark_plugins_dirty() {
    // The window of the fixture is the one already shown, so show another.
    let harness = Harness::for_command("set_visible_window");
    harness.run_plugins();
    harness
        .invoke(
            "set_visible_window",
            &json!({ "from": "2026-10-18", "to": "2026-10-24" }),
        )
        .expect("a window");
    assert!(harness.db().host().next_due_ms().is_some());

    for entry in &contract().entries {
        let command = entry.command.as_str();
        if MARKING.contains(&command) && command != "set_visible_window" && can_run(command) {
            assert!(
                dirty_after(command, &entry.args),
                "{command} did not mark plugins dirty"
            );
        }
    }
}

#[test]
fn commands_that_do_not_touch_plugin_inputs_leave_the_scheduler_alone() {
    for entry in &contract().entries {
        let command = entry.command.as_str();
        if CHANGING.contains(&command) || MARKING.contains(&command) || !can_run(command) {
            continue;
        }
        assert!(
            !dirty_after(command, &entry.args),
            "{command} marked plugins dirty without changing anything they read"
        );
    }
}

/// The stale DTOs cannot come out of a command here (the built-ins do not
/// fail), nor can the problem of a refused table (no built-in has a table
/// yet), so they are serialised, filled in every part, and checked against the
/// fixture's `unseen` types like a result.
#[test]
fn stale_dtos_serialise_to_the_fixture_types() {
    use diurna_app::api::dto::{StaleHookDto, StalePluginDto, StaleTimingDto};
    use diurna_app::api::ProblemDto;

    let contract = contract();
    let plugin = StalePluginDto {
        plugin: "p".into(),
        hooks: vec![StaleHookDto::Plan, StaleHookDto::Summarize],
        error: Some("boom".into()),
    };
    let timing = StaleTimingDto {
        plugin: "p".into(),
        extension: "p/e".into(),
        error: Some("late".into()),
    };
    let problem = ProblemDto {
        row: Some(1),
        column: Some("name".into()),
        field: Some("tags".into()),
        message: "m".into(),
    };
    let mut seen = Seen::default();
    for (spec, value) in [
        ("StalePlugin", serde_json::to_value(plugin)),
        ("StaleTiming", serde_json::to_value(timing)),
        ("Problem", serde_json::to_value(problem)),
    ] {
        let value = value.expect("json");
        let mut errors = Vec::new();
        check_result(&contract, spec, &value, spec, &mut seen, &mut errors);
        assert!(errors.is_empty(), "{spec} {value}: {errors:#?}");
    }
    let declared: BTreeSet<&String> = contract.unseen.keys().collect();
    assert_eq!(declared, seen.types.iter().collect::<BTreeSet<_>>());
    let problems = coverage_problems(&contract, &seen, contract.unseen.iter());
    assert!(problems.is_empty(), "{problems:#?}");
}
