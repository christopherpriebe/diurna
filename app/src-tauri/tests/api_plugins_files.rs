//! Plugins from files (`api_plugins_*`): loading the plugins folder at start,
//! installing, uninstalling and switching plugins off. Every test works in a
//! tempdir and an in-memory (or tempdir) store, never in the real app folder.
//! The component is `plugins/sample`, built for `wasm32-wasip2`.

mod common;

use std::fs;
use std::path::Path;

use diurna_app::api::dto::{PluginDto, UnloadedKind};
use diurna_app::api::{self, ErrorCode};
use diurna_app::commands::Db;
use diurna_sdk::FieldValue;
use diurna_store::Store;

use common::{assert_code, clock, db_with_plugins, settle};

/// The sample plugin's component.
fn sample() -> Option<&'static [u8]> {
    common::sample_component()
}

fn ids(db: &Db) -> Vec<String> {
    api::list_plugins(db.host())
        .into_iter()
        .map(|p| p.id)
        .collect()
}

fn plugin(db: &Db, id: &str) -> PluginDto {
    api::list_plugins(db.host())
        .into_iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| panic!("no plugin {id}"))
}

/// Shows today's week and runs the plugins until nothing is dirty.
fn run(db: &Db) {
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    settle(db);
}

/// The sample plugin's proposals on offer.
fn sample_proposals(db: &Db) -> usize {
    common::proposals(db)
        .iter()
        .filter(|p| p.plugin == "sample")
        .count()
}

/// Installs the file at `path` through the api.
fn install(
    db: &Db,
    path: &Path,
) -> Result<diurna_app::api::dto::InstalledPluginDto, api::ApiError> {
    api::install_plugin(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        path.to_str().unwrap(),
    )
}

#[test]
fn api_plugins_folder_is_loaded_at_start_next_to_the_builtins() {
    let Some((db, _tmp)) = common::db_with_sample() else {
        return;
    };

    assert_eq!(ids(&db), ["core", "core-sleep", "core-overhead", "sample"]);
    let sample = plugin(&db, "sample");
    assert!(!sample.builtin && sample.enabled);
    assert!(api::unloaded_plugins(db.host()).files.is_empty());
    run(&db);
    assert_eq!(
        sample_proposals(&db),
        1,
        "the WASM plugin plans like the others"
    );
}

#[test]
fn api_plugins_a_missing_folder_is_not_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let db = db_with_plugins(&tmp.path().join("not-created-yet"));
    assert_eq!(ids(&db), ["core", "core-sleep", "core-overhead"]);
    let unloaded = api::unloaded_plugins(db.host());
    assert!(unloaded.files.is_empty());
    assert_eq!(
        unloaded.folder.as_deref(),
        tmp.path().join("not-created-yet").to_str()
    );
}

#[test]
fn api_plugins_broken_files_and_duplicate_ids_are_reported_not_fatal() {
    let Some(wasm) = sample() else { return };
    let (db, _tmp) = common::db_with_plugin_files(&[
        ("sample.wasm", wasm),
        ("a-copy.wasm", wasm),
        ("junk.wasm", b"not a component"),
    ]);

    assert_eq!(ids(&db).iter().filter(|id| *id == "sample").count(), 1);
    let unloaded = api::unloaded_plugins(db.host()).files;
    let summary: Vec<_> = unloaded
        .iter()
        .map(|u| (u.file.as_str(), u.kind, u.id.as_deref()))
        .collect();
    assert_eq!(
        summary,
        [
            ("a-copy.wasm", UnloadedKind::Duplicate, Some("sample")),
            ("junk.wasm", UnloadedKind::Broken, None),
        ]
    );
    assert!(
        unloaded[0].reason.contains("sample.wasm"),
        "{}",
        unloaded[0].reason
    );
    assert!(
        unloaded[1].reason.contains("not a valid"),
        "{}",
        unloaded[1].reason
    );
}

#[test]
fn api_plugins_a_0_1_component_is_left_unloaded_with_the_contract_in_the_reason() {
    // The smallest component that tells its contract: only a 0.1 manifest
    // export (the host refuses to load 0.1, D66). Same stub as
    // `wasm_rejects_a_0_1_component` in the host's `wasm_runtime` tests.
    let component = wat::parse_str(
        r#"(component
            (instance $manifest)
            (export "diurna:plugin/manifest@0.1.0" (instance $manifest)))"#,
    )
    .unwrap();
    let (db, _tmp) = common::db_with_plugin_files(&[("old.wasm", &component)]);

    let unloaded = api::unloaded_plugins(db.host()).files;
    assert_eq!(unloaded.len(), 1);
    assert_eq!(unloaded[0].file, "old.wasm");
    assert_eq!(unloaded[0].kind, UnloadedKind::Broken);
    assert_eq!(
        unloaded[0].reason,
        "contract 0.1.0 unsupported; this host loads 0.2"
    );
}

#[test]
fn api_plugins_a_file_whose_plugin_is_already_registered_is_rejected_with_the_reason() {
    let Some((db, _tmp)) = common::db_with_sample() else {
        return;
    };
    // Scanning again finds the id taken (by the first load; for a built-in's
    // id it is the same refusal).
    db.host().load_folder(0);
    let unloaded = api::unloaded_plugins(db.host()).files;
    assert_eq!(unloaded.len(), 1);
    assert_eq!(unloaded[0].kind, UnloadedKind::Broken);
    assert_eq!(
        unloaded[0].id.as_deref(),
        Some("sample"),
        "a refused file keeps its id"
    );
    assert!(
        unloaded[0].reason.contains("already registered"),
        "{}",
        unloaded[0].reason
    );
    assert_eq!(ids(&db).iter().filter(|id| *id == "sample").count(), 1);
}

#[test]
fn api_plugins_install_copies_validates_and_runs_the_plugin() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    let db = db_with_plugins(&plugins);
    run(&db);
    assert_eq!(sample_proposals(&db), 0);

    let source = tmp.path().join("download.wasm");
    fs::write(&source, wasm).unwrap();
    let installed = install(&db, &source).unwrap();
    assert_eq!(
        (installed.plugin.id.as_str(), installed.replaced),
        ("sample", None)
    );
    assert_eq!(fs::read(plugins.join("sample.wasm")).unwrap(), wasm);
    assert_eq!(
        fs::read_dir(&plugins).unwrap().count(),
        1,
        "no temporary file"
    );

    // Running at once: the install marked everything dirty.
    settle(&db);
    assert_eq!(sample_proposals(&db), 1);
}

#[test]
fn api_plugins_installing_again_replaces_the_running_plugin() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let db = db_with_plugins(&tmp.path().join("plugins"));
    let source = tmp.path().join("sample.wasm");
    fs::write(&source, wasm).unwrap();
    install(&db, &source).unwrap();
    run(&db);

    // The old instance had failed: the replacement starts healthy.
    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "sample",
        "fail",
        FieldValue::Flag(true),
    )
    .unwrap();
    settle(&db);
    assert!(plugin(&db, "sample").health.consecutive_failures >= 1);

    let again = install(&db, &source).unwrap();
    assert_eq!(again.replaced.as_deref(), Some("0.1.0"));
    assert_eq!(ids(&db).iter().filter(|id| *id == "sample").count(), 1);
    assert_eq!(plugin(&db, "sample").health.consecutive_failures, 0);
    assert_eq!(
        ids(&db).last().map(String::as_str),
        Some("sample"),
        "it keeps its place"
    );
}

#[test]
fn api_plugins_install_refuses_what_is_not_a_plugin_and_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    let db = db_with_plugins(&plugins);
    let junk = tmp.path().join("junk.wasm");
    fs::write(&junk, b"not a component").unwrap();

    let err = assert_code(install(&db, &junk), ErrorCode::Invalid);
    assert!(
        err.message.contains("not a valid plugin"),
        "{}",
        err.message
    );
    assert_code(
        install(&db, &tmp.path().join("missing.wasm")),
        ErrorCode::Invalid,
    );
    assert_code(
        api::install_plugin(&mut db.lock_store(), db.host(), db.clock(), "relative.wasm"),
        ErrorCode::Invalid,
    );
    assert!(!plugins.exists(), "nothing was written");
    assert_eq!(ids(&db).len(), 3);
}

#[test]
fn api_plugins_install_needs_a_plugins_folder() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let db = common::db();
    let source = tmp.path().join("sample.wasm");
    fs::write(&source, wasm).unwrap();
    assert_code(install(&db, &source), ErrorCode::Invalid);
}

#[test]
fn api_plugins_uninstall_removes_the_file_the_plugin_and_what_it_proposed() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    fs::create_dir_all(&plugins).unwrap();
    fs::write(plugins.join("sample.wasm"), wasm).unwrap();
    // A second file that claims the id would bring it back at the next start.
    fs::write(plugins.join("a-copy.wasm"), wasm).unwrap();
    let db = db_with_plugins(&plugins);
    run(&db);
    assert_eq!(sample_proposals(&db), 1);
    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "sample",
        "max_minutes",
        FieldValue::Number(30.0),
    )
    .unwrap();
    settle(&db);
    assert!(!db.host().logs().lines("sample").is_empty());

    api::uninstall_plugin(&mut db.lock_store(), db.host(), db.clock(), "sample").unwrap();
    assert_eq!(ids(&db), ["core", "core-sleep", "core-overhead"]);
    assert_eq!(fs::read_dir(&plugins).unwrap().count(), 0);
    assert!(api::unloaded_plugins(db.host()).files.is_empty());
    assert_eq!(sample_proposals(&db), 0, "its proposals are gone at once");
    let state = api::plugin_state(db.host());
    assert!(state.plugins.iter().all(|p| p.id != "sample"));
    assert!(state.stats.iter().all(|s| s.plugin != "sample"));
    assert!(state.warnings.iter().all(|w| w.plugin != "sample"));
    assert_code(api::plugin_logs(db.host(), "sample"), ErrorCode::NotFound);
    assert!(db.host().logs().lines("sample").is_empty());
    settle(&db);

    // What it stored stays.
    let kept = db.lock_store().settings("sample").unwrap();
    assert_eq!(kept.len(), 1);
}

#[test]
fn api_plugins_uninstall_refuses_builtins_and_unknown_plugins() {
    let db = common::db();
    let result = api::uninstall_plugin(&mut db.lock_store(), db.host(), db.clock(), "core-sleep");
    assert_code(result, ErrorCode::Invalid);
    let result = api::uninstall_plugin(&mut db.lock_store(), db.host(), db.clock(), "nope");
    assert_code(result, ErrorCode::NotFound);
    assert!(ids(&db).contains(&"core-sleep".to_owned()));
}

#[test]
fn api_plugins_a_switched_off_plugin_is_not_called_and_shows_off() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    fs::create_dir_all(&plugins).unwrap();
    fs::write(plugins.join("sample.wasm"), wasm).unwrap();
    let db = db_with_plugins(&plugins);
    run(&db);
    assert_eq!(sample_proposals(&db), 1);
    let planned = |db: &Db| {
        db.host()
            .logs()
            .lines("sample")
            .iter()
            .filter(|l| l.message.starts_with("planning from"))
            .count()
    };
    let calls = planned(&db);
    assert!(calls >= 1);

    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "sample", false).unwrap();
    assert!(!plugin(&db, "sample").enabled);
    settle(&db);
    assert_eq!(planned(&db), calls, "no plan call while it is off");
    assert_eq!(sample_proposals(&db), 0, "its proposals go when it is off");
    // Its settings still work, and a change does not call it either.
    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "sample",
        "max_minutes",
        FieldValue::Number(30.0),
    )
    .unwrap();
    settle(&db);
    assert_eq!(planned(&db), calls);

    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "sample", true).unwrap();
    assert!(plugin(&db, "sample").enabled);
    settle(&db);
    assert!(planned(&db) > calls, "it runs again");
    assert_eq!(sample_proposals(&db), 1);

    assert_code(
        api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "nope", false),
        ErrorCode::NotFound,
    );
}

#[test]
fn api_plugins_a_switched_off_plugin_stays_off_after_a_restart_and_a_reinstall() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    let db_file = tmp.path().join("diurna.sqlite");
    let open = || {
        Db::with_plugins_dir(
            Store::open(&db_file).unwrap(),
            Box::new(clock()),
            plugins.clone(),
        )
        .unwrap()
    };
    {
        let db = open();
        let source = tmp.path().join("sample.wasm");
        fs::write(&source, wasm).unwrap();
        install(&db, &source).unwrap();
        api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "sample", false)
            .unwrap();
        api::set_plugin_enabled(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            "core-sleep",
            false,
        )
        .unwrap();
    }
    let db = open();
    assert!(!plugin(&db, "sample").enabled, "off after a restart");
    assert!(!plugin(&db, "core-sleep").enabled, "built-ins too");
    assert!(plugin(&db, "core-overhead").enabled);

    // A new version of a plugin the user switched off stays off.
    let source = tmp.path().join("sample.wasm");
    install(&db, &source).unwrap();
    assert!(!plugin(&db, "sample").enabled);

    // Uninstalling forgets the choice.
    api::uninstall_plugin(&mut db.lock_store(), db.host(), db.clock(), "sample").unwrap();
    install(&db, &source).unwrap();
    assert!(plugin(&db, "sample").enabled);
}

#[test]
fn api_plugins_uninstall_reports_the_purged_proposals_in_the_next_update() {
    let Some((db, _tmp)) = common::db_with_sample() else {
        return;
    };
    run(&db);
    assert_eq!(sample_proposals(&db), 1);

    api::uninstall_plugin(&mut db.lock_store(), db.host(), db.clock(), "sample").unwrap();
    let update = common::flush(&db);
    assert!(
        update
            .proposals
            .removed
            .iter()
            .any(|r| r.plugin == "sample"),
        "{:?}",
        update.proposals
    );
}

#[test]
fn api_plugins_uninstall_leaves_a_file_that_no_longer_holds_the_plugin() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("sample.wasm");
    fs::write(&file, wasm).unwrap();
    let db = db_with_plugins(tmp.path());
    // Someone put something else there after the plugin was loaded.
    fs::write(&file, b"someone else's file").unwrap();

    api::uninstall_plugin(&mut db.lock_store(), db.host(), db.clock(), "sample").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"someone else's file");
    assert_eq!(ids(&db), ["core", "core-sleep", "core-overhead"]);
}

#[test]
fn api_plugins_install_refuses_a_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let db = db_with_plugins(&tmp.path().join("plugins"));
    let err = assert_code(install(&db, tmp.path()), ErrorCode::Invalid);
    assert!(err.message.contains("not a file"), "{}", err.message);
}

#[test]
fn api_plugins_a_reinstalled_plugin_is_not_removed_and_added_in_one_update() {
    let Some(wasm) = sample() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let plugins = tmp.path().join("plugins");
    fs::create_dir_all(&plugins).unwrap();
    fs::write(plugins.join("sample.wasm"), wasm).unwrap();
    let db = db_with_plugins(&plugins);
    run(&db);
    let before = common::proposals(&db);
    assert!(before.iter().any(|p| p.plugin == "sample"));

    // Gone and back before the next recompute: the same keys come again.
    api::uninstall_plugin(&mut db.lock_store(), db.host(), db.clock(), "sample").unwrap();
    let source = tmp.path().join("again.wasm");
    fs::write(&source, wasm).unwrap();
    install(&db, &source).unwrap();
    let update = common::flush(&db);

    assert!(
        update
            .proposals
            .removed
            .iter()
            .all(|r| r.plugin != "sample"),
        "{:?}",
        update.proposals.removed
    );
    assert!(update.proposals.added.iter().any(|p| p.plugin == "sample"));
    // The state a view holds after applying it: the sample's proposals are there.
    assert_eq!(sample_proposals(&db), 1);
}

/// A plugin that proposes `a` and `b`, or only `a` once `ONLY_A` is set.
static ONLY_A: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Fake;

impl diurna_sdk::Plugin for Fake {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> diurna_sdk::Info {
        diurna_sdk::Info::new("fake", "Fake", "0.1.0")
            .item_type(diurna_sdk::ItemType::new("thing", "Thing", "#2f9e44"))
    }
    fn plan(ctx: &diurna_sdk::Context) -> Result<Vec<diurna_sdk::Proposal>, String> {
        let keys: &[&str] = if ONLY_A.load(std::sync::atomic::Ordering::SeqCst) {
            &["a"]
        } else {
            &["a", "b"]
        };
        Ok(keys
            .iter()
            .map(|key| {
                diurna_sdk::Proposal::new(
                    *key,
                    "fake/thing",
                    "Thing",
                    ctx.today,
                    diurna_sdk::Span::new(540, 600),
                    "because",
                )
            })
            .collect())
    }
}

#[test]
fn api_plugins_a_reinstalled_version_that_proposes_less_reports_the_dropped_keys_as_removed() {
    use diurna_host::NativeRuntime;

    let tmp = tempfile::tempdir().unwrap();
    let db = db_with_plugins(tmp.path());
    let host = db.host();
    host.register(
        NativeRuntime::<Fake>::with_log_buffer(host.logs()).unwrap(),
        0,
    )
    .unwrap();
    run(&db);
    let fake_keys = |db: &Db| -> Vec<String> {
        let mut keys: Vec<String> = common::proposals(db)
            .into_iter()
            .filter(|p| p.plugin == "fake")
            .map(|p| p.key)
            .collect();
        keys.sort();
        keys
    };
    assert_eq!(fake_keys(&db), ["a", "b"]);

    // Gone, and back as a version that no longer proposes `b`.
    api::uninstall_plugin(&mut db.lock_store(), host, db.clock(), "fake").unwrap();
    ONLY_A.store(true, std::sync::atomic::Ordering::SeqCst);
    let newer = NativeRuntime::<Fake>::with_log_buffer(host.logs()).unwrap();
    host.install_runtime(&db.lock_store(), newer, b"component", 0)
        .unwrap();
    let update = common::flush(&db);

    let removed: Vec<_> = update
        .proposals
        .removed
        .iter()
        .filter(|r| r.plugin == "fake")
        .map(|r| r.key.as_str())
        .collect();
    assert_eq!(removed, ["b"], "{:?}", update.proposals);
    assert_eq!(fake_keys(&db), ["a"]);
}

#[test]
fn api_plugins_uninstall_succeeds_when_the_off_list_cannot_be_cleaned() {
    use diurna_host::NativeRuntime;

    let tmp = tempfile::tempdir().unwrap();
    let db = db_with_plugins(tmp.path());
    let host = db.host();
    host.register(
        NativeRuntime::<Fake>::with_log_buffer(host.logs()).unwrap(),
        0,
    )
    .unwrap();
    api::set_plugin_enabled(&mut db.lock_store(), host, db.clock(), "fake", false).unwrap();
    assert_eq!(
        api::switched_off_plugins(&db.lock_store()).unwrap(),
        ["fake"]
    );
    // From here on the settings cannot be written.
    db.lock_store()
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_settings_writes BEFORE UPDATE ON app_settings
             BEGIN SELECT RAISE(ABORT, 'read-only'); END;",
        )
        .unwrap();

    // The plugin is removed, so the call has succeeded; the stale entry only
    // stays in the list (and is logged).
    api::uninstall_plugin(&mut db.lock_store(), host, db.clock(), "fake").unwrap();
    assert!(!ids(&db).contains(&"fake".to_owned()));
    assert_eq!(
        api::switched_off_plugins(&db.lock_store()).unwrap(),
        ["fake"]
    );
}

/// The revision `plugin_state` reports.
fn state_revision(db: &Db) -> u64 {
    api::plugin_state(db.host()).revision
}

/// The entries of the occupancy `plugin_state` reports.
fn occupancy_items(db: &Db) -> Vec<diurna_app::api::dto::ItemOccupancyDto> {
    api::plugin_state(db.host())
        .occupancy
        .map(|o| o.items)
        .unwrap_or_default()
}

#[test]
fn api_plugins_switching_off_removes_the_proposals_at_once_and_they_stay_away() {
    let Some((db, _tmp)) = common::db_with_sample() else {
        return;
    };
    run(&db);
    assert_eq!(sample_proposals(&db), 1);
    let before = state_revision(&db);
    let items = occupancy_items(&db);
    assert!(
        items.iter().any(|i| i.occupied != i.planned),
        "the sample plugin's buffer widens some entry"
    );
    assert!(items.iter().any(|i| i
        .item
        .proposal
        .as_ref()
        .is_some_and(|p| p.plugin == "sample")));

    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "sample", false).unwrap();
    // No recompute has run yet: the plugin's output is gone all the same.
    assert_eq!(sample_proposals(&db), 0, "gone before the next recompute");
    let state = api::plugin_state(db.host());
    assert!(state.proposals.added.iter().all(|p| p.plugin != "sample"));
    assert!(state.revision > before, "a reader can tell the state moved");
    assert!(state.stats.iter().all(|s| s.plugin != "sample"));
    assert!(state.warnings.iter().all(|w| w.plugin != "sample"));
    assert!(state
        .occupancy
        .iter()
        .flat_map(|o| &o.items)
        .flat_map(|i| &i.attachments)
        .all(|a| a.plugin != "sample"));
    // What it attached no longer widens the entries, and its standing
    // proposals have no entry left.
    let items = occupancy_items(&db);
    assert!(!items.is_empty());
    for item in &items {
        assert_eq!(item.occupied, item.planned, "{item:?}");
        assert!(item
            .item
            .proposal
            .as_ref()
            .is_none_or(|p| p.plugin != "sample"));
    }

    // The recompute that follows tells the UI, and brings nothing back.
    let update = common::flush(&db);
    assert!(
        update
            .proposals
            .removed
            .iter()
            .any(|r| r.plugin == "sample"),
        "{:?}",
        update.proposals
    );
    assert!(update.proposals.added.iter().all(|p| p.plugin != "sample"));
    assert!(update.revision > state.revision);
    settle(&db);
    run(&db);
    api::set_visible_window(db.host(), db.clock(), "2026-10-18", "2026-10-24").unwrap();
    settle(&db);
    assert_eq!(sample_proposals(&db), 0, "a recompute keeps it away");

    // Switching on brings it back.
    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "sample", true).unwrap();
    settle(&db);
    assert_eq!(sample_proposals(&db), 1);
}

#[test]
fn api_plugins_switching_off_a_builtin_removes_its_proposals_at_once() {
    let (db, _) = common::ready();
    assert!(common::proposals(&db)
        .iter()
        .any(|p| p.plugin == "core-sleep"));
    api::set_plugin_enabled(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "core-sleep",
        false,
    )
    .unwrap();
    assert!(common::proposals(&db)
        .iter()
        .all(|p| p.plugin != "core-sleep"));
    let update = common::flush(&db);
    assert!(update
        .proposals
        .removed
        .iter()
        .any(|r| r.plugin == "core-sleep"));
    settle(&db);
    assert!(common::proposals(&db)
        .iter()
        .all(|p| p.plugin != "core-sleep"));
    api::set_plugin_enabled(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "core-sleep",
        true,
    )
    .unwrap();
    settle(&db);
    assert!(common::proposals(&db)
        .iter()
        .any(|p| p.plugin == "core-sleep"));
}

#[test]
fn api_plugins_dismissing_what_a_switched_off_plugin_left_on_screen_works() {
    let Some((db, _tmp)) = common::db_with_sample() else {
        return;
    };
    run(&db);
    let key = common::proposals(&db)
        .into_iter()
        .find(|p| p.plugin == "sample")
        .expect("a sample proposal")
        .key;
    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "sample", false).unwrap();

    // A screen that has not heard yet still shows it: dismissing is not an
    // error, tells the screen to drop it, and leaves no dismissal behind.
    let dismissed =
        api::dismiss_proposal(&mut db.lock_store(), db.host(), db.clock(), "sample", &key).unwrap();
    assert_eq!(dismissed.diff.removed.len(), 1);
    assert_eq!(dismissed.diff.removed[0].key, key);
    assert!(db.lock_store().dismissed("sample").unwrap().is_empty());

    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "sample", true).unwrap();
    settle(&db);
    assert_eq!(sample_proposals(&db), 1, "it was not dismissed for good");

    // A plugin that is on still answers not_found for what is not on offer.
    assert_code(
        api::dismiss_proposal(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            "sample",
            "nope",
        ),
        ErrorCode::NotFound,
    );
    assert_code(
        api::dismiss_proposal(&mut db.lock_store(), db.host(), db.clock(), "nope", &key),
        ErrorCode::NotFound,
    );
}
