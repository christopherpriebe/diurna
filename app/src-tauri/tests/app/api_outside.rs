//! Noticing writes by another process (D106): the watcher thread pushes the
//! `data:changed` event, and the host follows what the outside write changed.

use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use crate::common::*;
use diurna_app::api::{self, DATA_EVENT};
use diurna_app::commands::Db;
use diurna_app::events::{push, push_data_changed};
use diurna_app::plugin_host::PLUGINS_EVENT;
use diurna_builtin::overhead;
use diurna_sdk::{FieldValue, Segment};
use diurna_store::Store;
use tauri::{Listener, Manager};

/// The poll interval of the tests (the app's is a second).
const TICK: Duration = Duration::from_millis(50);

/// A file database with two connections (the app's and "the command line's"),
/// a mock app that has the app's [`Db`] and receives the events.
struct Setup {
    _dir: tempfile::TempDir,
    app: tauri::App<tauri::test::MockRuntime>,
    db: Db,
    /// The connection of the other process.
    other: Store,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("diurna.sqlite");
    let store = Store::open(&path).expect("app store");
    // A clock that runs fast, so that the driver's quiet period passes.
    let db = Db::with_plugins_dir(
        store,
        Box::new(FastClock::new()),
        dir.path().join("plugins"),
    )
    .expect("built-ins load");
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    settle(&db);
    // Like the app's start: today's backup happens before the driver runs.
    db.backup_if_new_day(&db.lock_store());
    let app = tauri::test::mock_app();
    app.manage(db.clone());
    let other = Store::open(&path).expect("other store");
    Setup {
        _dir: dir,
        app,
        db,
        other,
    }
}

/// The payloads of `event` as the app's listener receives them.
fn listen(app: &tauri::App<tauri::test::MockRuntime>, event: &str) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    app.listen(event, move |e| {
        let _ = tx.send(e.payload().to_owned());
    });
    rx
}

#[test]
fn api_outside_event_name_is_data_changed() {
    assert_eq!(DATA_EVENT, "data:changed");
}

#[test]
fn api_outside_a_write_by_another_connection_pushes_the_event_and_a_recompute() {
    let mut s = setup();
    let data = listen(&s.app, DATA_EVENT);
    let plugins = listen(&s.app, PLUGINS_EVENT);
    let handle = s.app.handle().clone();
    let reporting = handle.clone();
    let _driver = s.db.start_driver(move |report| push(&reporting, report));
    let _watcher =
        s.db.start_watcher_every(TICK, move |change| push_data_changed(&handle, change))
            .expect("watcher");

    api::create_item(&mut s.other, event("From outside", "2026-10-12", 600, 30)).unwrap();
    let step = s.other.next_undo().unwrap().expect("a step").id;

    let payload = data
        .recv_timeout(Duration::from_secs(5))
        .expect("a data:changed event");
    let payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(payload, serde_json::json!({ "newest_step": step }));

    // Everything was marked dirty, so the plugins recompute and say so.
    plugins
        .recv_timeout(Duration::from_secs(5))
        .expect("a plugins:update after the change");
    assert!(
        data.recv_timeout(Duration::from_millis(300)).is_err(),
        "one change, one event"
    );
    // The app reads what the other process wrote.
    assert_eq!(on(&s.db.lock_store(), "2026-10-12").len(), 1);
}

#[test]
fn api_outside_the_apps_own_writes_push_no_event() {
    let s = setup();
    let data = listen(&s.app, DATA_EVENT);
    let handle = s.app.handle().clone();
    let _watcher =
        s.db.start_watcher_every(TICK, move |change| push_data_changed(&handle, change))
            .expect("watcher");

    s.db.create_item(event("Mine", "2026-10-12", 600, 30))
        .unwrap();
    api::add_todo(&mut s.db.lock_store(), "Mine too").unwrap();
    // A recompute writes through the app's connection as well. (The day's backup already ran in `setup`; a backup moving no `data_version` is pinned in the store's `data_version` tests.)
    let _ = s.db.recompute_pending(true);
    assert!(
        data.recv_timeout(Duration::from_millis(2500)).is_err(),
        "the app's own commits are not outside changes"
    );
}

#[test]
fn api_outside_presets_set_by_another_process_are_matched_after_the_event() {
    let mut s = setup();
    let data = listen(&s.app, DATA_EVENT);
    let handle = s.app.handle().clone();
    let _watcher =
        s.db.start_watcher_every(TICK, move |change| push_data_changed(&handle, change))
            .expect("watcher");
    let preset_of = |db: &Db| {
        db.parse_readings("gym fri", "2026-10-12").unwrap()[0]
            .preset
            .clone()
    };
    assert_eq!(
        preset_of(&s.db),
        None,
        "no preset yet (and the cache is warm)"
    );

    let other_host = api::builtin_host(&s.other, Arc::new(FastClock::new()), None).unwrap();
    let preset = overhead::Preset::new(
        "gym",
        vec![Segment::new("Pack bag", 10)],
        vec![Segment::new("Shower", 15)],
    );
    api::set_plugin_setting(
        &mut s.other,
        &other_host,
        &FastClock::new(),
        "core-overhead",
        "presets",
        FieldValue::Rows(overhead::presets_to_rows(&[preset])),
    )
    .unwrap();

    data.recv_timeout(Duration::from_secs(5))
        .expect("a data:changed event");
    assert_eq!(preset_of(&s.db).as_deref(), Some("gym"));
}
