//! The overhead of an event reaches the occupancy the grid draws it from
//! (`api_overhead_*`), with a plugin switched off: the user's report was a
//! "Therapy" event with Drive 20 before and after and no hatch on the grid.
//! (The cause was in `api_capabilities.rs`: the UI never heard of the
//! recompute. These tests keep the backend half honest, through the commands
//! and the driver as the UI uses them.)

mod common;
#[allow(dead_code)]
#[path = "ipc_contract/harness.rs"]
mod harness;

use harness::Harness;
use serde_json::{json, Value};

/// A harness whose clock reads Wednesday 2026-10-21 and whose saved choice
/// switches the plugin "sample" off.
fn harness(seed: impl FnOnce(&mut diurna_store::Store)) -> Harness {
    Harness::with_clock(
        |store| {
            store
                .set_app_setting("plugins_off", r#"["sample"]"#)
                .expect("saved choice");
            seed(store);
        },
        Box::new(common::clock_at("2026-10-21", 9, 0, 0)),
    )
}

fn call(harness: &Harness, command: &str, args: Value) -> Value {
    harness
        .invoke(command, &args)
        .unwrap_or_else(|err| panic!("{command} failed: {err}"))
}

/// Shows the week of the report and lets the plugins settle.
fn show_week(harness: &Harness) {
    call(
        harness,
        "set_visible_window",
        json!({ "from": "2026-10-19", "to": "2026-10-25" }),
    );
    for _ in 0..10 {
        if harness
            .db()
            .recompute_pending(true)
            .expect("recompute")
            .is_none()
        {
            return;
        }
    }
    panic!("the plugins do not settle");
}

/// The occupancy entry of `id` in `plugin_state`.
fn entry(harness: &Harness, id: &str) -> Value {
    let state = call(harness, "plugin_state", json!({}));
    let occupancy = &state["occupancy"];
    assert_eq!(occupancy["from"], "2026-10-19", "{occupancy}");
    occupancy["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|o| o["item_id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no occupancy entry for {id}: {occupancy}"))
}

fn assert_drives(entry: &Value) {
    let attachments = entry["attachments"].as_array().expect("attachments");
    let spans: Vec<(i64, i64, &str)> = attachments
        .iter()
        .filter(|a| a["plugin"] == "core-overhead")
        .map(|a| {
            (
                a["span"]["start"].as_i64().expect("start"),
                a["span"]["end"].as_i64().expect("end"),
                a["label"].as_str().expect("label"),
            )
        })
        .collect();
    assert_eq!(spans, [(790, 810, "Drive"), (855, 875, "Drive")], "{entry}");
    assert_eq!(entry["occupied"]["start"].as_i64(), Some(790), "{entry}");
    assert_eq!(entry["occupied"]["end"].as_i64(), Some(875), "{entry}");
}

#[test]
fn api_overhead_written_after_the_week_settled_is_recomputed() {
    let harness = harness(|_| {});
    let id = call(
        &harness,
        "create_item",
        json!({ "item": {
            "type_id": "core/event", "title": "Therapy", "date": "2026-10-23",
            "start_min": 810, "dur_min": 45, "recur": null, "until": null,
        } }),
    )
    .as_str()
    .expect("an item id")
    .to_owned();
    show_week(&harness);
    assert!(harness.db().host().next_due_ms().is_none(), "settled");

    for (date, key) in [(json!("2026-10-23"), "before"), (json!(null), "after")] {
        call(
            &harness,
            "set_plugin_field",
            json!({
                "slot": { "item_id": id, "date": date, "plugin": "core-overhead", "key": key,
                    "phase": "plan" },
                "value": { "segments": [{ "label": "Drive", "minutes": 20 }] },
            }),
        );
        assert!(
            harness.db().host().next_due_ms().is_some(),
            "writing {key} at {date} makes the plugins recompute"
        );
    }
    show_week(&harness);
    assert_drives(&entry(&harness, &id));
}

/// Applies `plugins:update` events the way the UI does until the occupancy it
/// holds gives item `id` two attachments; returns what it saw otherwise.
fn merged_until_drawn(
    harness: &Harness,
    events: &std::sync::mpsc::Receiver<String>,
    held: &mut (i64, Value),
    id: &str,
) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut seen = Vec::new();
    loop {
        let drawn = {
            let o = &held.1;
            o["from"].as_str().is_some_and(|f| f <= "2026-10-19")
                && o["to"].as_str().is_some_and(|t| t >= "2026-10-26")
                && o["items"].as_array().is_some_and(|items| {
                    items.iter().any(|e| {
                        e["item_id"] == id
                            && e["attachments"].as_array().is_some_and(|a| a.len() == 2)
                    })
                })
        };
        if drawn {
            return Ok(());
        }
        let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) else {
            return Err(format!("not drawn; saw {seen:#?}"));
        };
        let Ok(payload) = events.recv_timeout(left) else {
            return Err(format!(
                "no more events; held revision {}; saw {seen:#?}",
                held.0
            ));
        };
        let update: Value = serde_json::from_str(&payload).expect("JSON");
        let revision = update["revision"].as_i64().expect("revision");
        seen.push(format!(
            "rev {revision} occupancy {}",
            update["occupancy"]["items"]
                .as_array()
                .map_or(-1, |i| i64::try_from(i.len()).unwrap_or(-1))
        ));
        let update = if revision < held.0 {
            // Dropped: the UI reads the whole state to catch up.
            call(harness, "plugin_state", json!({}))
        } else {
            update
        };
        let revision = update["revision"].as_i64().expect("revision");
        if revision >= held.0 {
            held.0 = revision;
            if !update["occupancy"].is_null() {
                held.1 = update["occupancy"].clone();
            }
        }
    }
}

#[test]
fn api_overhead_follows_the_users_session_through_the_driver() {
    let harness = Harness::with_clock(
        |store| {
            store
                .set_app_setting("plugins_off", r#"["sample"]"#)
                .expect("saved choice");
        },
        Box::new(common::FastClock::new()),
    );
    let (_driver, events) = harness.start_driver();
    let mut held = (-1_i64, Value::Null);
    // The UI starts: tells the window, reads the state.
    call(
        &harness,
        "set_visible_window",
        json!({ "from": "2026-10-19", "to": "2026-10-26" }),
    );
    let state = call(&harness, "plugin_state", json!({}));
    held.0 = state["revision"].as_i64().expect("revision");
    if !state["occupancy"].is_null() {
        held.1 = state["occupancy"].clone();
    }

    // The session: add on Wednesday, move to Friday, give it the overhead,
    // turn it into a block and back.
    let id = call(
        &harness,
        "create_item",
        json!({ "item": {
            "type_id": "core/event", "title": "Therapy", "date": "2026-10-21",
            "start_min": 780, "dur_min": 45, "recur": null, "until": null,
        } }),
    )
    .as_str()
    .expect("an item id")
    .to_owned();
    call(
        &harness,
        "move_occurrence",
        json!({ "item_id": id, "date": "2026-10-21", "new_date": "2026-10-23" }),
    );
    call(
        &harness,
        "update_item",
        json!({ "id": id, "edit": { "start_min": 810 } }),
    );
    for key in ["before", "after"] {
        call(
            &harness,
            "set_plugin_field",
            json!({
                "slot": { "item_id": id, "date": "2026-10-23", "plugin": "core-overhead", "key": key,
                    "phase": "plan" },
                "value": { "segments": [{ "label": "Drive", "minutes": 20 }] },
            }),
        );
    }
    merged_until_drawn(&harness, &events, &mut held, &id).expect("drawn after the overhead");

    for type_id in ["core/block", "core/event"] {
        call(
            &harness,
            "set_item_type",
            json!({ "item_id": id, "date": "2026-10-23", "scope": "all", "type_id": type_id }),
        );
        // What was drawn before must come again with the update of this edit.
        held.1 = Value::Null;
        merged_until_drawn(&harness, &events, &mut held, &id)
            .unwrap_or_else(|e| panic!("after {type_id}: {e}"));
    }
}
