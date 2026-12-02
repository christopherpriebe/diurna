//! End-to-end plugin flows through the IPC harness (`api_plugins_*`): the
//! commands run as the UI calls them, so what they report to the plugin host
//! (`Touch`, including the undo command's `everything`) is part of the test.

mod common;
#[allow(dead_code)]
#[path = "ipc_contract/harness.rs"]
mod harness;

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use common::FastClock;
use harness::Harness;
use serde_json::{json, Value};

const SLEEP: &str = "core-sleep";

/// A harness with no items whose plugins have planned the visible week.
fn planned() -> Harness {
    let harness = Harness::new(|_| {});
    harness.run_plugins();
    harness
}

/// Calls a command that must succeed.
fn call(harness: &Harness, command: &str, args: Value) -> Value {
    harness
        .invoke(command, &args)
        .unwrap_or_else(|err| panic!("{command} failed: {err}"))
}

/// The proposals on offer.
fn offered(harness: &Harness) -> Vec<Value> {
    call(harness, "list_proposals", json!({}))
        .as_array()
        .expect("a list")
        .clone()
}

fn is_offered(harness: &Harness, key: &str) -> bool {
    offered(harness)
        .iter()
        .any(|p| p["plugin"] == SLEEP && p["key"] == key)
}

/// The key of tonight's sleep proposal.
fn first_night_key(harness: &Harness) -> String {
    offered(harness)
        .iter()
        .find(|p| p["plugin"] == SLEEP)
        .and_then(|p| p["key"].as_str())
        .expect("a sleep proposal")
        .to_owned()
}

fn revision(harness: &Harness) -> u64 {
    call(harness, "plugin_state", json!({}))["revision"]
        .as_u64()
        .expect("a revision")
}

/// Undoes the latest change as a command and lets the plugins catch up.
fn undo_and_recompute(harness: &Harness) {
    assert!(
        !call(harness, "undo", json!({})).is_null(),
        "a step to undo"
    );
    harness.run_plugins();
}

#[test]
fn api_plugins_undo_accept_brings_the_proposal_back() {
    let harness = planned();
    let key = first_night_key(&harness);
    let accepted = call(
        &harness,
        "accept_proposal",
        json!({ "plugin": SLEEP, "key": key, "actual": null }),
    );
    assert!(!is_offered(&harness, &key));
    // The accept's own recompute may run before the undo or after it.
    harness.run_plugins();
    assert!(!is_offered(&harness, &key));
    let item_id = accepted["item_id"].as_str().expect("an item id").to_owned();
    let before = revision(&harness);

    undo_and_recompute(&harness);

    assert!(call(&harness, "get_item", json!({ "id": item_id })).is_null());
    assert!(is_offered(&harness, &key), "back on offer");
    assert!(revision(&harness) > before);
}

#[test]
fn api_plugins_undo_dismiss_brings_the_proposal_back() {
    let harness = planned();
    let key = first_night_key(&harness);
    let dismissed = call(
        &harness,
        "dismiss_proposal",
        json!({ "plugin": SLEEP, "key": key }),
    );
    assert!(!is_offered(&harness, &key));
    harness.run_plugins();
    assert!(!is_offered(&harness, &key), "stays dismissed");
    let before = revision(&harness);

    undo_and_recompute(&harness);

    assert!(is_offered(&harness, &key), "back on offer");
    assert!(revision(&harness) > before);
    assert!(revision(&harness) > dismissed["revision"].as_u64().expect("revision"));
}

#[test]
fn api_plugins_undo_accept_with_actual_removes_item_and_actual() {
    let harness = planned();
    let key = first_night_key(&harness);
    let date = offered(&harness)
        .iter()
        .find(|p| p["key"] == key)
        .map(|p| p["date"].as_str().expect("a date").to_owned())
        .expect("the proposal");
    let accepted = call(
        &harness,
        "accept_proposal",
        json!({ "plugin": SLEEP, "key": key, "actual": { "start": 1400, "end": 1850 } }),
    );
    let item_id = accepted["item_id"].as_str().expect("an item id").to_owned();
    let actual = json!({ "item_id": item_id, "date": date });
    assert!(!call(&harness, "get_actual", actual.clone()).is_null());
    harness.run_plugins();
    let before = revision(&harness);

    undo_and_recompute(&harness);

    assert!(call(&harness, "get_item", json!({ "id": item_id })).is_null());
    assert!(call(&harness, "get_actual", actual).is_null());
    assert!(is_offered(&harness, &key), "back on offer");
    assert!(revision(&harness) > before);
}

/// The occupancy entry of item `id` in a `plugins:update` payload.
fn occupancy_of<'a>(update: &'a Value, id: &str) -> Option<&'a Value> {
    update["occupancy"]["items"]
        .as_array()
        .and_then(|items| items.iter().find(|i| i["item_id"] == id))
}

/// The warnings on item `id` in a `plugins:update` payload.
fn warnings_on<'a>(update: &'a Value, id: &str) -> Vec<&'a Value> {
    update["warnings"]
        .as_array()
        .map(|warnings| warnings.iter().filter(|w| w["item_id"] == id).collect())
        .unwrap_or_default()
}

/// Reads events until one satisfies `done`, within a bound. On failure the
/// panic lists each event's revision and item `id`'s attachments and warnings
/// rather than the full payloads.
fn event_until(events: &Receiver<String>, id: &str, done: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut seen = Vec::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let Ok(payload) = events.recv_timeout(left) else {
            break;
        };
        let update: Value = serde_json::from_str(&payload).expect("a JSON payload");
        if done(&update) {
            return update;
        }
        seen.push(format!(
            "revision {}: attachments {}, warnings {:?}",
            update["revision"],
            occupancy_of(&update, id).map_or(&Value::Null, |item| &item["attachments"]),
            warnings_on(&update, id),
        ));
    }
    panic!("no matching plugins:update event; saw {seen:#?}");
}

#[test]
fn api_plugins_event_follows_a_create_item_command() {
    let harness = Harness::with_clock(|_| {}, Box::new(FastClock::new()));
    harness.run_plugins();
    let (driver, events) = harness.start_driver();

    // An event that cuts into tonight's sleep, with overhead on both sides.
    let id = call(
        &harness,
        "create_item",
        json!({ "item": {
            "type_id": "core/event", "title": "Late meeting", "date": "2026-10-11",
            "start_min": 1400, "dur_min": 60, "recur": null, "until": null,
        } }),
    );
    let id = id.as_str().expect("an item id").to_owned();
    for (key, label, minutes) in [("before", "Pack", 15), ("after", "Wind down", 20)] {
        call(
            &harness,
            "set_plugin_field",
            json!({
                "slot": { "item_id": id, "date": null, "plugin": "core-overhead", "key": key,
                    "phase": "plan" },
                "value": { "segments": [{ "label": label, "minutes": minutes }] },
            }),
        );
    }

    // The driver, not the test, runs the recompute; wait for the event that
    // carries everything (an earlier one may only have seen the item).
    let update = event_until(&events, &id, |update| {
        let attachments = occupancy_of(update, &id)
            .map_or(0, |item| item["attachments"].as_array().map_or(0, Vec::len));
        attachments == 2 && !warnings_on(update, &id).is_empty()
    });
    drop(driver);

    let item = occupancy_of(&update, &id).expect("the item's occupancy");
    let attachments = item["attachments"].as_array().expect("attachments");
    assert!(attachments.iter().all(|a| a["plugin"] == "core-overhead"));
    let labels: Vec<&str> = attachments
        .iter()
        .filter_map(|a| a["label"].as_str())
        .collect();
    assert!(
        labels.contains(&"Pack") && labels.contains(&"Wind down"),
        "{labels:?}"
    );
    let conflict = warnings_on(&update, &id)
        .into_iter()
        .find(|w| w["plugin"] == SLEEP)
        .expect("a sleep warning on the new item");
    assert_eq!(conflict["severity"], "conflict");
    assert!(update["checked"]
        .as_array()
        .expect("checked")
        .contains(&SLEEP.into()));
}

// --- reads while plugins run -------------------------------------------------

/// A planner that takes its time, standing in for a WASM plugin that uses its
/// whole deadline (a native plugin cannot be interrupted, but the lock
/// behaviour does not depend on the runtime).
struct SlowPlanner;

/// How long [`SlowPlanner`] plans for. A third of it is the margin the test
/// gives a read to finish while the plugin runs, so it is generous for a
/// machine running other test binaries at the same time.
const SLOW_PLAN: Duration = Duration::from_millis(1200);

/// Set once [`SlowPlanner`] is inside `plan`.
static SLOW_PLANNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl diurna_sdk::Plugin for SlowPlanner {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> diurna_sdk::Info {
        diurna_sdk::Info::new("slow", "Slow", "0.1.0")
            .item_type(diurna_sdk::ItemType::new("thing", "Thing", "#2f9e44"))
    }

    fn plan(_: &diurna_sdk::Context) -> Result<Vec<diurna_sdk::Proposal>, String> {
        SLOW_PLANNING.store(true, std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(SLOW_PLAN);
        Ok(vec![])
    }
}

/// Measurement behind the D28 lock order: a recompute holds the store lock
/// while plugins run, so a read that needs the store waits for them. Typing in
/// the quick-add box must not.
#[test]
fn api_plugins_reads_do_not_wait_for_slow_plugins() {
    use diurna_app::commands::Db;

    let db = Db::new(common::store(), Box::new(common::clock())).expect("built-ins");
    let runtime = diurna_host::NativeRuntime::<SlowPlanner>::with_log_buffer(
        &diurna_host::LogBuffer::default(),
    )
    .expect("the slow plugin loads");
    db.host()
        .register(runtime, db.clock().now_ms() as u64)
        .expect("register");

    let recomputing = {
        let db = db.clone();
        std::thread::spawn(move || {
            let started = Instant::now();
            db.recompute_pending(true).expect("recompute");
            started.elapsed()
        })
    };
    let begin = Instant::now();
    while !SLOW_PLANNING.load(std::sync::atomic::Ordering::SeqCst) {
        assert!(begin.elapsed() < Duration::from_secs(10), "no recompute");
        std::thread::yield_now();
    }

    // The store lock is now held by the recompute (a plugin is running).
    let started = Instant::now();
    let readings = db
        .parse_readings("gym 6pm 1h", "2026-10-11")
        .expect("parse");
    let parse = started.elapsed();
    assert_eq!(readings[0].title, "Gym");

    // Reads that need the store do wait: this is the cost the cache avoids.
    let started = Instant::now();
    drop(db.lock_store());
    let store_read = started.elapsed();

    let recompute = recomputing.join().expect("recompute thread");
    eprintln!("recompute {recompute:?}, parse {parse:?}, store lock {store_read:?}");
    assert!(recompute >= SLOW_PLAN);
    assert!(
        parse < SLOW_PLAN / 3,
        "parse_readings waited {parse:?} behind a {SLOW_PLAN:?} plugin"
    );
    assert!(
        store_read > SLOW_PLAN / 3,
        "the recompute should have held the store lock ({store_read:?})"
    );
}
