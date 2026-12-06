//! The `--json` results of the write commands agree on their keys (D126):
//! the id of what changed is `item_id` (items) or `id` (todos), `undo_step`
//! says what `undo` takes, `changed` says whether anything was written. The
//! older keys stay.

use crate::common::{diurna, folder, item_id, short, todo_id};

#[test]
fn delete_has_item_id_changed_and_undo_step_and_keeps_id() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let gym = item_id(dir.path(), "2026-12-10", "Gym");

    let gone = diurna(dir.path(), &["delete", &short(&gym), "--json"])
        .ok()
        .json();

    assert_eq!(gone["item_id"], gym.as_str());
    assert_eq!(gone["id"], gym.as_str());
    assert_eq!(gone["changed"], true);
    assert!(gone["undo_step"].as_i64().is_some(), "{gone}");
}

#[test]
fn deleting_a_day_of_a_series_has_the_same_keys() {
    let dir = folder();
    diurna(dir.path(), &["add", "Standup 2026-12-07 9am 30m daily"]).ok();
    let standup = item_id(dir.path(), "2026-12-07", "Standup");

    let gone = diurna(
        dir.path(),
        &["delete", &short(&standup), "2026-12-08", "--json"],
    )
    .ok()
    .json();

    assert_eq!(gone["item_id"], standup.as_str());
    assert_eq!(gone["id"], standup.as_str());
    assert_eq!(gone["changed"], true);
}

#[test]
fn task_delete_says_changed() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Pack bag"]).ok();
    let id = todo_id(dir.path(), "Pack bag");

    let gone = diurna(dir.path(), &["task", "delete", &short(&id), "--json"])
        .ok()
        .json();

    assert_eq!(gone["id"], id.as_str());
    assert_eq!(gone["changed"], true);
    assert!(gone["undo_step"].as_i64().is_some(), "{gone}");
}

#[test]
fn repeat_has_item_id_and_keeps_id() {
    let dir = folder();
    diurna(dir.path(), &["add", "Standup 2026-12-07 9am 30m daily"]).ok();
    let standup = item_id(dir.path(), "2026-12-07", "Standup");

    let changed = diurna(
        dir.path(),
        &["repeat", &short(&standup), "weekly", "--json"],
    )
    .ok()
    .json();
    let ended = diurna(
        dir.path(),
        &["repeat", &short(&standup), "until", "2027-01-31", "--json"],
    )
    .ok()
    .json();

    for json in [&changed, &ended] {
        assert_eq!(json["item_id"], standup.as_str(), "{json}");
        assert_eq!(json["id"], standup.as_str(), "{json}");
    }
}

#[test]
fn add_has_top_level_id_undo_step_and_warnings_and_keeps_added_and_reading() {
    let dir = folder();

    let added = diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h", "--json"])
        .ok()
        .json();

    let id = item_id(dir.path(), "2026-12-10", "Gym");
    assert_eq!(added["id"], id.as_str(), "{added}");
    assert_eq!(added["added"]["id"], id.as_str());
    assert_eq!(added["undo_step"], added["added"]["undo_step"]);
    assert!(added["undo_step"].as_i64().is_some(), "{added}");
    assert!(added["warnings"].is_array(), "{added}");
    assert_eq!(added["reading"]["title"], "Gym");
}

#[test]
fn an_add_dry_run_has_the_keys_with_nothing_in_them() {
    let dir = folder();

    let said = diurna(
        dir.path(),
        &["add", "--dry-run", "Gym 2026-12-10 3pm 1h", "--json"],
    )
    .ok()
    .json();

    assert!(said["added"].is_null());
    assert!(said["id"].is_null(), "{said}");
    assert!(said["undo_step"].is_null(), "{said}");
    assert!(said["warnings"].is_array(), "{said}");
}

#[test]
fn a_todo_added_with_add_has_the_top_level_keys_too() {
    let dir = folder();

    let added = diurna(dir.path(), &["add", "/todo Pack bag", "--json"])
        .ok()
        .json();

    assert_eq!(added["id"], todo_id(dir.path(), "Pack bag").as_str());
    assert!(added["undo_step"].as_i64().is_some(), "{added}");
}

#[test]
fn undo_says_undo_step_and_keeps_id() {
    let dir = folder();
    let added = diurna(dir.path(), &["task", "add", "Pack bag", "--json"])
        .ok()
        .json();
    let step = added["undo_step"].as_i64().expect("a step");

    let undone = diurna(dir.path(), &["undo", &step.to_string(), "--json"])
        .ok()
        .json();

    assert_eq!(undone["id"], step);
    assert_eq!(undone["undo_step"], step);
    assert!(undone["label"].is_string());
}

#[test]
fn json_version_is_an_object() {
    let run = diurna(folder().path(), &["--json", "--version"]).ok();

    assert_eq!(run.json()["version"], env!("CARGO_PKG_VERSION"));
}
