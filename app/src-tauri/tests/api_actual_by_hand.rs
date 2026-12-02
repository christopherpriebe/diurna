//! Logging an actual by hand (`api_actual_*`), as the detail panel and the
//! proposal card do: the typed times arrive as a span in minutes from the
//! midnight of the occurrence's date, which passes 1440 when it ran past
//! midnight. What is saved is returned, and the plugins are told, so the rest
//! of the day is planned around what really happened.
//!
//! Today is Sunday 2026-10-11 (the harness clock). The case from the user's
//! report: a night planned 23:00 to 08:00 and logged 02:00 to 10:00.

mod common;
#[allow(dead_code)]
#[path = "ipc_contract/harness.rs"]
mod harness;

use harness::Harness;
use serde_json::{json, Value};

const SLEEP: &str = "core-sleep";
const NIGHT: &str = "core-sleep/night";

/// Calls a command that must succeed.
fn call(harness: &Harness, command: &str, args: Value) -> Value {
    harness
        .invoke(command, &args)
        .unwrap_or_else(|err| panic!("{command} failed: {err}"))
}

/// A harness with no items whose plugins have planned the visible week.
fn planned() -> Harness {
    let harness = Harness::new(|_| {});
    harness.run_plugins();
    harness
}

/// Creates an item; returns its id.
fn create(harness: &Harness, type_id: &str, date: &str, start_min: i32, dur_min: i32) -> String {
    call(
        harness,
        "create_item",
        json!({ "item": {
            "type_id": type_id, "title": "Thing", "date": date,
            "start_min": start_min, "dur_min": dur_min, "recur": null, "until": null,
        } }),
    )
    .as_str()
    .expect("an item id")
    .to_owned()
}

/// Logs an actual the way the panel does.
fn log(harness: &Harness, id: &str, date: &str, start_min: i32, end_min: i32) {
    call(
        harness,
        "set_actual",
        json!({ "item_id": id, "date": date, "start_min": start_min, "end_min": end_min }),
    );
}

/// The actual `get_actual` answers.
fn actual(harness: &Harness, id: &str, date: &str) -> Value {
    call(
        harness,
        "get_actual",
        json!({ "item_id": id, "date": date }),
    )
}

/// The occurrences of `item_id` between two dates.
fn occurrences_of(harness: &Harness, id: &str, from: &str, to: &str) -> Vec<Value> {
    call(harness, "occurrences", json!({ "from": from, "to": to }))
        .as_array()
        .expect("a list")
        .iter()
        .filter(|o| o["item_id"] == id)
        .cloned()
        .collect()
}

#[test]
fn api_actual_a_regular_item_is_saved_and_returned() {
    let harness = planned();
    let id = create(&harness, "core/event", "2026-10-12", 540, 60);

    log(&harness, &id, "2026-10-12", 555, 640);

    assert_eq!(
        actual(&harness, &id, "2026-10-12"),
        json!({ "start": 555, "end": 640 })
    );
    let found = occurrences_of(&harness, &id, "2026-10-12", "2026-10-12");
    assert_eq!(found[0]["actual"], json!({ "start": 555, "end": 640 }));
    // Typing it again replaces it, and it is one undo step each time.
    log(&harness, &id, "2026-10-12", 560, 650);
    assert_eq!(
        actual(&harness, &id, "2026-10-12"),
        json!({ "start": 560, "end": 650 })
    );
    call(&harness, "undo", json!({}));
    assert_eq!(
        actual(&harness, &id, "2026-10-12"),
        json!({ "start": 555, "end": 640 })
    );
}

#[test]
fn api_actual_a_stored_night_logged_across_midnight_is_saved_under_the_evening() {
    let harness = planned();
    let night = create(&harness, NIGHT, "2026-10-12", 1380, 540);

    // Went to bed at 02:00 (the next day's) and got up at 10:00.
    log(&harness, &night, "2026-10-12", 1560, 2040);

    assert_eq!(
        actual(&harness, &night, "2026-10-12"),
        json!({ "start": 1560, "end": 2040 })
    );
    // It belongs to the 12th and also shows in the 13th's column, once.
    let on_13 = occurrences_of(&harness, &night, "2026-10-13", "2026-10-13");
    assert_eq!(on_13.len(), 1);
    assert_eq!(on_13[0]["date"], "2026-10-12");
    assert_eq!(on_13[0]["actual"], json!({ "start": 1560, "end": 2040 }));
    // An end at or before the start is refused with a reason, not swallowed.
    let refused = harness
        .invoke(
            "set_actual",
            &json!({ "item_id": night, "date": "2026-10-12", "start_min": 2040, "end_min": 1560 }),
        )
        .expect_err("an inverted span is refused");
    assert_eq!(refused["code"], "invalid", "{refused}");
    assert_eq!(
        actual(&harness, &night, "2026-10-12"),
        json!({ "start": 1560, "end": 2040 })
    );
}

#[test]
fn api_actual_a_standing_night_accepted_with_an_actual_across_midnight() {
    let harness = planned();
    let offered = call(&harness, "list_proposals", json!({}));
    assert!(offered
        .as_array()
        .expect("a list")
        .iter()
        .any(|p| p["plugin"] == SLEEP && p["key"] == "sleep:2026-10-12"));

    let accepted = call(
        &harness,
        "accept_proposal",
        json!({ "plugin": SLEEP, "key": "sleep:2026-10-12", "actual": { "start": 1560, "end": 2040 } }),
    );

    let id = accepted["item_id"].as_str().expect("an item id").to_owned();
    assert_eq!(
        actual(&harness, &id, "2026-10-12"),
        json!({ "start": 1560, "end": 2040 })
    );
    let item = call(&harness, "get_item", json!({ "id": id }));
    assert_eq!(item["date"], "2026-10-12");
    assert_eq!(item["type_id"], NIGHT);
    // Accepting and logging are one step.
    call(&harness, "undo", json!({}));
    assert!(call(&harness, "get_item", json!({ "id": id })).is_null());
}

#[test]
fn api_actual_logging_one_makes_the_plugins_recompute() {
    let harness = planned();
    let night = create(&harness, NIGHT, "2026-10-12", 1380, 540);
    harness.run_plugins();
    assert_eq!(harness.db().host().next_due_ms(), None, "settled");

    log(&harness, &night, "2026-10-12", 1560, 2040);

    assert!(
        harness.db().host().next_due_ms().is_some(),
        "the planners and rules that read nights are dirty"
    );
    let result = harness
        .db()
        .recompute_pending(true)
        .expect("recompute")
        .expect("something was due")
        .result;
    let entry = result
        .occupancy
        .iter()
        .find(|o| o.item_id == night)
        .expect("the night in the occupancy");
    assert_eq!(entry.planned.start, 1380);
    assert_eq!(entry.planned.end, 1920);
    // The plan, joined by what really happened (to 10:00).
    assert_eq!((entry.occupied.start, entry.occupied.end), (1380, 2040));
}

#[test]
fn api_actual_clearing_one_makes_the_plugins_recompute_too() {
    let harness = planned();
    let night = create(&harness, NIGHT, "2026-10-12", 1380, 540);
    log(&harness, &night, "2026-10-12", 1560, 2040);
    harness.run_plugins();
    assert_eq!(harness.db().host().next_due_ms(), None);

    call(
        &harness,
        "clear_actual",
        json!({ "item_id": night, "date": "2026-10-12" }),
    );
    assert!(harness.db().host().next_due_ms().is_some());
}

#[test]
fn api_actual_a_late_wake_up_makes_the_morning_after_it_conflict_with_sleep() {
    let harness = planned();
    let night = create(&harness, NIGHT, "2026-10-12", 1380, 540);
    // 08:00 to 09:00 on the 13th: after the planned night, which ends at 08:00.
    let morning = create(&harness, "core/event", "2026-10-13", 480, 60);
    harness.run_plugins();

    let warned = |harness: &Harness| {
        let state = call(harness, "plugin_state", json!({}));
        state["warnings"]
            .as_array()
            .expect("warnings")
            .iter()
            .any(|w| w["item_id"] == morning && w["plugin"] == SLEEP)
    };
    assert!(!warned(&harness), "clear of the planned night");

    log(&harness, &night, "2026-10-12", 1560, 2040);
    harness.run_plugins();

    assert!(warned(&harness), "the real sleep ran to 10:00");
}
