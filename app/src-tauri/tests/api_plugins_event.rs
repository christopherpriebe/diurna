//! The `plugins:update` event (`api_plugins_event_*`): a recompute's result
//! reaches a listener as the documented payload.

mod common;

use std::sync::mpsc;
use std::time::Duration;

use common::*;
use diurna_app::api::{self, ApiError};
use diurna_app::commands::Db;
use diurna_app::events::push;
use diurna_app::plugin_host::PLUGINS_EVENT;
use tauri::{Listener, Manager};

fn app_with_db(db: &Db) -> tauri::App<tauri::test::MockRuntime> {
    let app = tauri::test::mock_app();
    app.manage(db.clone());
    app
}

#[test]
fn api_plugins_event_name_is_plugins_update() {
    assert_eq!(PLUGINS_EVENT, "plugins:update");
}

#[test]
fn api_plugins_event_carries_proposals_warnings_stats_and_occupancy() {
    let db = db();
    // An event that runs into tonight's planned sleep.
    api::create_item(
        &mut db.lock_store(),
        event("Late meeting", "2026-10-11", 1400, 60),
    )
    .unwrap();
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let result = db.recompute_pending(true).unwrap().unwrap();
    let revision = result.revision;

    let app = app_with_db(&db);
    let (tx, rx) = mpsc::channel();
    app.listen(PLUGINS_EVENT, move |event| {
        let _ = tx.send(event.payload().to_owned());
    });
    push(app.handle(), Ok(result));

    let payload = rx.recv_timeout(Duration::from_secs(2)).expect("an event");
    let update: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(update["revision"], revision);
    assert!(update["proposals"]["added"].as_array().unwrap().len() > 1);
    assert_eq!(update["proposals"]["added"][0]["plugin"], "core-sleep");
    assert_eq!(update["proposals"]["added"][0]["mode"], "standing");
    assert!(update["checked"]
        .as_array()
        .unwrap()
        .contains(&"core-sleep".into()));
    assert!(update["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w["plugin"] == "core-sleep" && w["severity"] == "conflict"));
    // Only plugins that declare `Summarize` have stats (the events and blocks
    // plugin has none).
    assert_eq!(update["stats"][0]["plugin"], "core-sleep");
    assert_eq!(update["occupancy"]["from"], "2026-10-11");
    assert!(!update["occupancy"]["items"].as_array().unwrap().is_empty());
    assert_eq!(update["plugins"].as_array().unwrap().len(), 3);
}

#[test]
fn api_plugins_event_is_not_sent_for_a_failed_recompute() {
    let db = db();
    let app = app_with_db(&db);
    let (tx, rx) = mpsc::channel();
    app.listen(PLUGINS_EVENT, move |event| {
        let _ = tx.send(event.payload().to_owned());
    });
    push(
        app.handle(),
        Err(ApiError::internal("recompute failed: boom")),
    );
    assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
}

/// Plans a ghost run for tomorrow and times it with an extension on its own
/// type that reads the warm-up and cool-down fields the proposal sets, as the
/// running plugin will (D39).
struct Runner;

impl diurna_sdk::Plugin for Runner {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> diurna_sdk::Info {
        use diurna_sdk::{ExtensionDef, FieldDef, Info, ItemType, Kind, Phase};
        Info::new("runner", "Runner", "0.1.0")
            .item_type(
                ItemType::new("run", "Run", "#e8590c")
                    .field_def(FieldDef::new("warmup", Kind::duration(), Phase::Plan))
                    .field_def(FieldDef::new("cooldown", Kind::duration(), Phase::Plan)),
            )
            .extension(ExtensionDef::new("prep").applies_to(["runner/run"]))
    }

    fn plan(ctx: &diurna_sdk::Context) -> Result<Vec<diurna_sdk::Proposal>, String> {
        use diurna_sdk::{FieldValue, Proposal, Span};
        let day = ctx.today.add_days(1).map_err(|e| e.to_string())?;
        Ok(vec![Proposal::new(
            "easy",
            "runner/run",
            "Easy run",
            day,
            Span::new(1080, 1140),
            "base",
        )
        .field("warmup", FieldValue::Duration(15 * 60))
        .field("cooldown", FieldValue::Duration(10 * 60))])
    }

    fn timing(
        _: &str,
        item: &diurna_sdk::Item,
        _: &[diurna_sdk::Field],
    ) -> Vec<diurna_sdk::Attachment> {
        use diurna_sdk::{Attachment, FieldValue, Span};
        let minutes = |key: &str| {
            item.data
                .iter()
                .filter(|d| d.plugin == "runner")
                .flat_map(|d| &d.plan)
                .find_map(|f| match (&f.value, f.key == key) {
                    (FieldValue::Duration(s), true) => i32::try_from(s / 60).ok(),
                    _ => None,
                })
                .unwrap_or(0)
        };
        vec![
            Attachment::new(
                "Warm-up",
                Span::new(item.planned.start - minutes("warmup"), item.planned.start),
            ),
            Attachment::new(
                "Cool-down",
                Span::new(item.planned.end, item.planned.end + minutes("cooldown")),
            ),
        ]
    }
}

#[test]
fn api_plugins_event_occupancy_includes_ghosts() {
    let db = db();
    let runtime =
        diurna_host::NativeRuntime::<Runner>::with_log_buffer(&diurna_host::LogBuffer::default())
            .expect("the runner loads");
    db.host()
        .register(runtime, db.clock().now_ms() as u64)
        .expect("register");
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let result = db.recompute_pending(true).unwrap().unwrap();

    let app = app_with_db(&db);
    let (tx, rx) = mpsc::channel();
    app.listen(PLUGINS_EVENT, move |event| {
        let _ = tx.send(event.payload().to_owned());
    });
    push(app.handle(), Ok(result));

    let payload = rx.recv_timeout(Duration::from_secs(2)).expect("an event");
    let update: serde_json::Value = serde_json::from_str(&payload).unwrap();
    let ghost = update["proposals"]["added"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["plugin"] == "runner")
        .expect("the ghost is on offer");
    assert_eq!(ghost["mode"], "ghost");

    let entry = update["occupancy"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["context_id"] == "proposal:runner:easy")
        .expect("the ghost has an occupancy entry");
    assert_eq!(entry["item_id"], serde_json::Value::Null);
    assert_eq!(entry["proposal"]["plugin"], "runner");
    assert_eq!(entry["proposal"]["key"], "easy");
    assert_eq!(entry["date"], "2026-10-12");
    assert_eq!(
        entry["planned"],
        serde_json::json!({"start": 1080, "end": 1140})
    );
    assert_eq!(
        entry["occupied"],
        serde_json::json!({"start": 1065, "end": 1150})
    );
    let labels: Vec<&str> = entry["attachments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["Warm-up", "Cool-down"]);
}
