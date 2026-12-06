//! Dragging an item to another day and another time (D102): the
//! `edit_occurrence` command with a `new_date` moves and edits in one call, as
//! one undo step, and says which step it recorded. Sent as the UI sends it,
//! through the IPC.

use crate::ipc_contract::harness::Harness;
use serde_json::{json, Value};

/// A harness with a daily series "Deep work" from 2026-10-05, 09:00 to 10:00.
fn with_series() -> (Harness, String) {
    let harness = Harness::new(|_| {});
    let id = call(
        &harness,
        "create_item",
        json!({ "item": {
            "type_id": "core/event", "title": "Deep work", "date": "2026-10-05",
            "start_min": 540, "dur_min": 60, "recur": "daily", "until": null,
        } }),
    );
    let id = id.as_str().expect("an item id").to_owned();
    (harness, id)
}

/// Calls a command that must succeed.
fn call(harness: &Harness, command: &str, args: Value) -> Value {
    harness
        .invoke(command, &args)
        .unwrap_or_else(|err| panic!("{command} failed: {err}"))
}

/// The number of undo steps and the label of the newest.
fn steps(harness: &Harness) -> (i64, Option<String>) {
    let store = harness.db().lock_store();
    let count = store
        .conn()
        .query_row("SELECT COUNT(*) FROM undo_steps", [], |r| r.get(0))
        .expect("count");
    (count, store.next_undo().expect("undo").map(|s| s.label))
}

/// The item ids shown on `date`, with their start minute. (The range query
/// also returns the day before's occurrences, which may cross midnight.)
fn on(harness: &Harness, date: &str) -> Vec<(String, i64)> {
    call(harness, "occurrences", json!({ "from": date, "to": date }))
        .as_array()
        .expect("a list")
        .iter()
        .filter(|o| o["date"] == date)
        .map(|o| {
            (
                o["item_id"].as_str().expect("id").to_owned(),
                o["planned"]["start"].as_i64().expect("start"),
            )
        })
        .collect()
}

#[test]
fn a_move_with_a_new_start_is_one_call_one_step_and_names_the_step() {
    let (harness, series) = with_series();
    let (before, _) = steps(&harness);
    let done = call(
        &harness,
        "edit_occurrence",
        json!({ "item_id": series, "date": "2026-10-13", "scope": "this",
                "edit": { "start_min": 600 }, "new_date": "2026-10-15" }),
    );
    let copy = done["item_id"].as_str().expect("the copy").to_owned();
    assert_ne!(copy, series);
    let (after, label) = steps(&harness);
    assert_eq!((after, label.as_deref()), (before + 1, Some("Move item")));
    let newest = harness
        .db()
        .lock_store()
        .next_undo()
        .expect("undo")
        .map(|s| s.id);
    assert!(newest.is_some());
    assert_eq!(done["undo_step"].as_i64(), newest);

    // The copy is on the 15th at 10:00; the 13th lost its occurrence.
    assert!(on(&harness, "2026-10-15").contains(&(copy.clone(), 600)));
    assert!(!on(&harness, "2026-10-13")
        .iter()
        .any(|(id, _)| *id == series));

    // The step the call named undoes all of it: the series is back as it was.
    call(&harness, "undo_step", json!({ "step": done["undo_step"] }));
    assert_eq!(steps(&harness).0, before);
    assert!(on(&harness, "2026-10-13").contains(&(series.clone(), 540)));
    assert!(!on(&harness, "2026-10-15").iter().any(|(id, _)| *id == copy));
}

#[test]
fn a_move_without_a_new_date_is_the_edit_it_was() {
    let (harness, series) = with_series();
    let done = call(
        &harness,
        "edit_occurrence",
        json!({ "item_id": series, "date": "2026-10-13", "scope": "this",
                "edit": { "start_min": 600 } }),
    );
    let copy = done["item_id"].as_str().expect("the copy").to_owned();
    assert!(on(&harness, "2026-10-13").contains(&(copy, 600)));
    assert_eq!(steps(&harness).1.as_deref(), Some("Edit item"));
}

#[test]
fn a_new_date_is_refused_with_a_scope_that_is_not_this_and_changes_nothing() {
    let (harness, series) = with_series();
    let before = steps(&harness);
    for scope in ["future", "all"] {
        let err = harness
            .invoke(
                "edit_occurrence",
                &json!({ "item_id": series, "date": "2026-10-13", "scope": scope,
                         "edit": { "start_min": 600 }, "new_date": "2026-10-15" }),
            )
            .expect_err("refused");
        assert_eq!(err["code"], "invalid", "{scope}: {err}");
    }
    assert_eq!(steps(&harness), before);
}

#[test]
fn a_refused_move_changes_nothing() {
    let (harness, series) = with_series();
    let before = steps(&harness);
    // A day before the series starts is no occurrence.
    let err = harness
        .invoke(
            "edit_occurrence",
            &json!({ "item_id": series, "date": "2026-10-01", "scope": "this",
                     "edit": { "start_min": 600 }, "new_date": "2026-10-15" }),
        )
        .expect_err("not an occurrence");
    assert_eq!(err["code"], "not_an_occurrence", "{err}");
    // A start out of range, after the day check would have passed.
    let err = harness
        .invoke(
            "edit_occurrence",
            &json!({ "item_id": series, "date": "2026-10-13", "scope": "this",
                     "edit": { "start_min": -1 }, "new_date": "2026-10-15" }),
        )
        .expect_err("invalid");
    assert_eq!(err["code"], "invalid", "{err}");
    assert_eq!(steps(&harness), before);
    assert!(on(&harness, "2026-10-13").contains(&(series, 540)));
}

#[test]
fn a_date_only_move_detaches_a_series_day_and_keeps_its_time() {
    // What the detail panel's date field sends (D104): an empty edit and a new date.
    let (harness, series) = with_series();
    let (before, _) = steps(&harness);
    let done = call(
        &harness,
        "edit_occurrence",
        json!({ "item_id": series, "date": "2026-10-13", "scope": "this",
                "edit": {}, "new_date": "2026-10-14" }),
    );
    let copy = done["item_id"].as_str().expect("the copy").to_owned();
    assert_ne!(copy, series);
    assert_eq!(
        steps(&harness),
        (before + 1, Some("Move item".to_owned())),
        "one step, labelled as a move"
    );
    // The copy keeps 09:00; the 13th lost its occurrence; the 14th has the copy next to the series' own.
    assert!(on(&harness, "2026-10-14").contains(&(copy, 540)));
    assert!(!on(&harness, "2026-10-13")
        .iter()
        .any(|(id, _)| *id == series));
    assert!(on(&harness, "2026-10-14").contains(&(series, 540)));
}

#[test]
fn a_date_only_move_of_a_one_off_moves_it_in_place() {
    let harness = Harness::new(|_| {});
    let id = call(
        &harness,
        "create_item",
        json!({ "item": {
            "type_id": "core/event", "title": "Dentist", "date": "2026-10-07",
            "start_min": 840, "dur_min": 60, "recur": null, "until": null,
        } }),
    );
    let id = id.as_str().expect("an item id").to_owned();
    // A one-off has no series to detach from: the same item moves, whatever the scope says about the date.
    let done = call(
        &harness,
        "edit_occurrence",
        json!({ "item_id": id, "date": "2026-10-07", "scope": "this",
                "edit": {}, "new_date": "2026-10-14" }),
    );
    assert_eq!(done["item_id"], json!(id));
    assert!(on(&harness, "2026-10-14").contains(&(id.clone(), 840)));
    assert!(on(&harness, "2026-10-07").is_empty());
    assert_eq!(steps(&harness).1.as_deref(), Some("Move item"));
}
