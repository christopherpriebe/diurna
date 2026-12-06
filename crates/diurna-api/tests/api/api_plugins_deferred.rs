//! The plugins folder loads after the window is open (D97, `api_deferred_*`):
//! `Db::with_plugins_dir` has the built-ins only, and `Db::load_plugins_folder`
//! registers, upgrades and announces the WASM plugins. The component is
//! `plugins/sample`, built for `wasm32-wasip2`; every test works in a tempdir.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use diurna_api::dto::UnloadedKind;
use diurna_api::Db;
use diurna_api::{self as api, ErrorCode};
use diurna_sdk::FieldValue;
use diurna_store::Store;

use crate::common::{assert_code, clock, event, flush, sample_component, settle, store};

/// The built-in plugins, which every host starts with.
const BUILTINS: [&str; 3] = ["core", "core-sleep", "core-overhead"];

fn ids(db: &Db) -> Vec<String> {
    api::list_plugins(db.host())
        .into_iter()
        .map(|p| p.id)
        .collect()
}

/// A plugins folder holding `files` in a fresh data directory, and the
/// `Db` over `store` that points at it, not yet loaded.
fn unloaded_db(store: Store, files: &[(&str, &[u8])]) -> (Db, tempfile::TempDir) {
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    std::fs::create_dir_all(&plugins).unwrap();
    for (name, bytes) in files {
        std::fs::write(plugins.join(name), bytes).unwrap();
    }
    let db = Db::with_plugins_dir(store, Box::new(clock()), plugins).unwrap();
    (db, tmp)
}

/// The lines of the sample plugin's log that say it planned.
fn planned_lines(db: &Db) -> usize {
    db.host()
        .logs()
        .lines("sample")
        .iter()
        .filter(|l| l.message.contains("planning from"))
        .count()
}

#[test]
fn api_deferred_opening_does_not_register_or_list_what_the_folder_holds() {
    let Some(wasm) = sample_component() else {
        return;
    };
    let (db, _tmp) = unloaded_db(
        store(),
        &[("sample.wasm", wasm), ("junk.wasm", b"not a component")],
    );
    assert_eq!(ids(&db), BUILTINS);
    assert!(api::unloaded_plugins(db.host()).files.is_empty());
    // Commands work with the built-ins, and a plugin that is not loaded yet is not found.
    api::create_item(&mut db.lock_store(), event("Lunch", "2026-10-12", 720, 30)).unwrap();
    assert_code(api::plugin_logs(db.host(), "sample"), ErrorCode::NotFound);
    assert_code(
        api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "sample", false),
        ErrorCode::NotFound,
    );

    db.load_plugins_folder();
    assert_eq!(ids(&db), [BUILTINS.as_slice(), &["sample"]].concat());
    let unloaded = api::unloaded_plugins(db.host()).files;
    assert_eq!(unloaded.len(), 1);
    assert_eq!(unloaded[0].file, "junk.wasm");
    assert_eq!(unloaded[0].kind, UnloadedKind::Broken);
    assert!(api::plugin_logs(db.host(), "sample").is_ok());
}

#[test]
fn api_deferred_loading_upgrades_the_new_plugins_and_reports_them_in_the_next_update() {
    let Some(wasm) = sample_component() else {
        return;
    };
    // `max_minutes` stored as a duration is what the sample's upgrade converts.
    let mut seeded = store();
    seeded
        .set_setting("sample", "max_minutes", &FieldValue::Duration(1800))
        .unwrap();
    let (db, _tmp) = unloaded_db(seeded, &[("sample.wasm", wasm)]);
    assert_eq!(
        db.lock_store().settings("sample").unwrap()[0].value,
        FieldValue::Duration(1800),
        "opening does not upgrade a plugin it has not loaded"
    );
    // The first recompute has run, so nothing is due before the folder loads.
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    settle(&db);
    assert!(db.recompute_pending(true).unwrap().is_none());

    db.load_plugins_folder();

    let store = db.lock_store();
    assert_eq!(
        store.settings("sample").unwrap()[0].value,
        FieldValue::Number(30.0),
        "the pending upgrade ran"
    );
    assert_eq!(
        store.app_setting("upgraded:sample").unwrap().as_deref(),
        Some("0.1.0")
    );
    drop(store);
    // The load made the driver recompute: the update lists the new plugin and
    // says it ran.
    let update = flush(&db);
    assert!(update.plugins.iter().any(|p| p.id == "sample"));
    assert!(update.planned.iter().any(|p| p == "sample"), "{update:?}");
    assert_eq!(planned_lines(&db), 1);
}

#[test]
fn api_deferred_an_empty_folder_still_makes_the_driver_report_the_plugin_list() {
    let (db, _tmp) = unloaded_db(store(), &[("junk.wasm", b"not a component")]);
    settle(&db);
    assert!(db.recompute_pending(true).unwrap().is_none());
    assert!(api::unloaded_plugins(db.host()).files.is_empty());
    db.load_plugins_folder();
    let update = flush(&db);
    assert_eq!(update.plugins.len(), 3);
    assert_eq!(api::unloaded_plugins(db.host()).files.len(), 1);
}

#[test]
fn api_deferred_a_plugin_saved_as_switched_off_is_never_called() {
    let Some(wasm) = sample_component() else {
        return;
    };
    let mut off = store();
    off.set_app_setting("plugins_off", r#"["sample"]"#).unwrap();
    let (db, _tmp) = unloaded_db(off, &[("sample.wasm", wasm)]);
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();

    // A recompute racing the load, as the driver's would. It takes the store
    // lock, which the load holds from registering to the end of the upgrades,
    // so it cannot see the plugin on: this checks the whole load, with that
    // lock. That a plugin registered off is never called without any lock is
    // `Registry::register_off`'s own test (`runtime_switch.rs`).
    let loaded = Arc::new(AtomicBool::new(false));
    let racing = {
        let (db, loaded) = (db.clone(), Arc::clone(&loaded));
        std::thread::spawn(move || {
            while !loaded.load(Ordering::SeqCst) {
                db.recompute_pending(true).unwrap();
                std::thread::yield_now();
            }
            db.recompute_pending(true).unwrap();
        })
    };
    db.load_plugins_folder();
    loaded.store(true, Ordering::SeqCst);
    racing.join().unwrap();
    settle(&db);

    let sample = api::list_plugins(db.host())
        .into_iter()
        .find(|p| p.id == "sample")
        .expect("registered");
    assert!(!sample.enabled, "shown as off");
    assert_eq!(planned_lines(&db), 0, "no hook ran, not even once");
    assert!(crate::common::proposals(&db)
        .iter()
        .all(|p| p.plugin != "sample"));

    // The same folder with the plugin on does run it, so the check above can fail.
    let (on, _tmp_on) = unloaded_db(store(), &[("sample.wasm", wasm)]);
    on.load_plugins_folder();
    api::set_visible_window(on.host(), on.clock(), "2026-10-11", "2026-10-17").unwrap();
    settle(&on);
    assert!(planned_lines(&on) >= 1);
}

#[test]
fn api_deferred_the_start_makes_todays_backup_before_a_plugin_migration_runs() {
    let Some(wasm) = sample_component() else {
        return;
    };
    let mut seeded = store();
    seeded
        .set_setting("sample", "max_minutes", &FieldValue::Duration(1800))
        .unwrap();
    let (db, tmp) = unloaded_db(seeded, &[("sample.wasm", wasm)]);
    let backups = tmp.path().join("backups");
    assert!(!backups.exists(), "opening makes no backup (D97, D85)");

    db.load_plugins_at_start();

    // The live data was migrated, the daily backup holds it as it was.
    assert_eq!(
        db.lock_store().settings("sample").unwrap()[0].value,
        FieldValue::Number(30.0)
    );
    let copy = Store::open(backups.join("daily-2026-10-11.sqlite")).unwrap();
    assert_eq!(
        copy.settings("sample").unwrap()[0].value,
        FieldValue::Duration(1800),
        "the backup was made before the migration"
    );
}

#[test]
fn api_deferred_an_install_between_scan_and_register_is_not_listed_as_unloaded() {
    let Some(wasm) = sample_component() else {
        return;
    };
    let (db, tmp) = unloaded_db(store(), &[("sample.wasm", wasm)]);
    // The load has compiled the folder (and found `sample.wasm`) ...
    let scan = db.host().scan_folder();
    // ... when the user installs the same plugin: its file is `sample.wasm` too.
    let store = db.lock_store();
    db.host().install(&store, wasm, 0).unwrap();
    assert!(tmp.path().join("plugins/sample.wasm").is_file());

    // The scan's copy of it is refused as already registered, but its file is
    // the running plugin's own, so it is not a file that failed to load.
    db.host().register_folder(&store, scan, &[], 0);
    drop(store);
    assert!(
        api::unloaded_plugins(db.host()).files.is_empty(),
        "{:?}",
        api::unloaded_plugins(db.host()).files
    );
    assert!(ids(&db).contains(&"sample".to_owned()));
}
