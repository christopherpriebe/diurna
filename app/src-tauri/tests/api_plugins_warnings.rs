//! Warnings about days and plugins, and about a field and row of an item, reach
//! the UI in the `plugins:update` payload and in `plugin_state`
//! (`api_plugins_warnings_*`). The plugin is a native test plugin, "noter".

mod common;

use common::*;
use diurna_app::api::{self, dto::PluginsUpdateDto};

fn noter_db() -> (diurna_app::commands::Db, String) {
    let db = db();
    register_noter(&db);
    let id = add_note(&mut db.lock_store(), "n1", "Idea", "2026-10-12");
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    (db, id)
}

fn json(update: &PluginsUpdateDto) -> serde_json::Value {
    serde_json::to_value(update).unwrap()
}

#[test]
fn api_plugins_warnings_event_carries_day_plugin_and_field_warnings() {
    let (db, id) = noter_db();
    let update = json(&flush(&db));

    assert_eq!(
        update["day_warnings"],
        serde_json::json!([{
            "plugin": "noter", "day": "2026-10-11", "severity": "conflict",
            "message": "Too many notes today", "stale": false
        }])
    );
    assert_eq!(
        update["plugin_warnings"],
        serde_json::json!([{
            "plugin": "noter", "severity": "info",
            "message": "Noter has nothing to do", "stale": false
        }])
    );
    let item_warnings: Vec<&serde_json::Value> = update["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["plugin"] == "noter")
        .collect();
    assert_eq!(item_warnings.len(), 3);
    let field_of = |message: &str| {
        item_warnings
            .iter()
            .find(|w| w["message"] == message)
            .map(|w| w["field"].clone())
    };
    assert_eq!(
        field_of("Second tag is odd"),
        Some(serde_json::json!({ "key": "tags", "row": 1 }))
    );
    assert_eq!(
        field_of("Tall"),
        Some(serde_json::json!({ "key": "height", "row": null }))
    );
    assert_eq!(field_of("A note"), Some(serde_json::Value::Null));
    assert!(item_warnings.iter().all(|w| w["item_id"] == id));
}

#[test]
fn api_plugins_warnings_plugin_state_has_the_same_warnings() {
    let (db, _) = noter_db();
    let event = json(&flush(&db));
    settle(&db);
    let state = json(&api::plugin_state(db.host()));
    assert_eq!(state["day_warnings"], event["day_warnings"]);
    assert_eq!(state["plugin_warnings"], event["plugin_warnings"]);
}

#[test]
fn api_plugins_warnings_every_item_warning_has_a_field_key() {
    // Built-in warnings point at no field: `field` is present and null.
    let db = db();
    api::create_item(
        &mut db.lock_store(),
        event("Late meeting", "2026-10-11", 1400, 60),
    )
    .unwrap();
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    flush(&db);
    settle(&db);
    let state = json(&api::plugin_state(db.host()));
    let warnings = state["warnings"].as_array().unwrap();
    assert!(!warnings.is_empty(), "the late meeting cuts into sleep");
    for warning in warnings {
        assert!(warning["field"].is_null(), "{warning}");
    }
}

#[test]
fn api_plugins_list_carries_the_declared_hooks() {
    let (db, _) = noter_db();
    let plugins = api::list_plugins(db.host());
    let noter = plugins.iter().find(|p| p.id == "noter").unwrap();
    assert_eq!(
        serde_json::to_value(&noter.hooks).unwrap(),
        serde_json::json!(["check"])
    );
    let sleep = plugins.iter().find(|p| p.id == SLEEP).unwrap();
    assert!(!sleep.hooks.is_empty());
}
