//! The `upgrade` command at registration (D56): a plugin's migration step runs
//! in rounds before the value `upgrade` hook, with a backup first, no undo
//! step, and the version recorded only when both finished. The plugin is a
//! native test plugin, "migr", whose `prepare` plays a script. Today is
//! Sunday 2026-10-11.

use std::sync::Mutex;

use crate::common::*;
use diurna_api::dto::{CommandTargetDto, NewItemDto};
use diurna_api::Db;
use diurna_api::{self as api, ErrorCode};
use diurna_host::{CallError, Health, NativeRuntime, PluginRuntime};
use diurna_sdk::prelude::*;
use diurna_store::Store;

const TAGS: &str = "migr/tags";

/// What `prepare` answers next, in order; an empty script declines.
static SCRIPT: Mutex<Vec<Result<Prepared, String>>> = Mutex::new(Vec::new());
/// The contexts `prepare` was called with.
static SEEN: Mutex<Vec<Context>> = Mutex::new(Vec::new());
/// Which hook ran when.
static ORDER: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
/// How long `prepare` and `upgrade` take, in milliseconds (a slow plugin).
static DELAY_MS: Mutex<u64> = Mutex::new(0);
/// Serialises the tests, which share the statics.
static LOCK: Mutex<()> = Mutex::new(());

fn locked<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sleeps [`DELAY_MS`].
fn dawdle() {
    let ms = *locked(&DELAY_MS);
    std::thread::sleep(std::time::Duration::from_millis(ms));
}

macro_rules! migr {
    ($name:ident, $version:literal) => {
        /// Owns `migr/tags` (unique labels), an item type with a plan field
        /// `legacy` (a number, stored as text before) and a `tag` ref, and
        /// an `upgrade` command that plays [`SCRIPT`].
        struct $name;

        impl Plugin for $name {
            const HOOKS: &'static [Hook] = &[Hook::Command, Hook::Upgrade];

            fn describe() -> Info {
                Info::new("migr", "Migr", $version)
                    .collection(
                        CollectionDef::new("tags", "Tags", "label")
                            .field("label", Kind::text())
                            .unique(["label"])
                            .max_entries(1000),
                    )
                    .item_type(
                        ItemType::new("thing", "Thing", "#1c7ed6")
                            .field("legacy", Kind::number(), Phase::Plan)
                            .field("tag", Kind::reference(TAGS), Phase::Plan),
                    )
                    .setting(FieldDef::setting("limit", Kind::number().range(0.0, 100.0)))
                    .history(["migr/thing"], 90, 14)
                    .command(CommandDef::new(UPGRADE_COMMAND, "Migrate"))
                    .command(CommandDef::new("other", "Other"))
            }

            fn prepare(inv: &Invocation) -> Result<Prepared, String> {
                dawdle();
                locked(&ORDER).push("command");
                locked(&SEEN).push(inv.ctx.clone());
                let mut script = locked(&SCRIPT);
                if script.is_empty() {
                    return Err("Nothing to migrate".into());
                }
                let next = script.remove(0);
                if next == Err("PANIC".into()) {
                    panic!("upgrade exploded");
                }
                next
            }

            fn upgrade(values: &[Stored]) -> Vec<Option<FieldValue>> {
                dawdle();
                locked(&ORDER).push("values");
                values
                    .iter()
                    .map(|s| match &s.value {
                        FieldValue::Text(t) => t.parse::<f64>().ok().map(FieldValue::Number),
                        _ => None,
                    })
                    .collect()
            }
        }
    };
}

migr!(MigrV1, "1.0.0");
migr!(MigrV2, "1.1.0");

fn put(key: Option<&str>, label: &str) -> Edit {
    Edit::PutEntry(EntryPut {
        collection: TAGS.into(),
        key: key.map(Into::into),
        fields: vec![Field::new("label", FieldValue::Text(label.into()))],
    })
}

/// A script entry that puts the tag `label`.
fn round(label: &str) -> Result<Prepared, String> {
    Ok(Prepared::new(format!("Add {label}")).edit(put(None, label)))
}

fn script(rounds: Vec<Result<Prepared, String>>) {
    *locked(&DELAY_MS) = 0;
    *locked(&SCRIPT) = rounds;
    locked(&SEEN).clear();
    locked(&ORDER).clear();
}

/// A db with `P` registered. Its upgrades get a wall-clock cap of ten minutes,
/// so a test that is not about the cap passes on a slow or loaded machine; the
/// cap is pinned by the tests that call [`upgrade_capped`].
fn migr_db<P: Plugin + 'static>(tmp: &tempfile::TempDir, store: Store) -> Db {
    let db = db_with_data_dir(tmp, store);
    db.host()
        .set_migration_wall_cap(std::time::Duration::from_secs(600));
    register_native::<P>(&db);
    db
}

/// A store with a `migr/thing` carrying the legacy text value `7`.
fn legacy_store() -> (Store, String) {
    let mut store = store();
    let id = api::create_item(
        &mut store,
        NewItemDto {
            type_id: "migr/thing".into(),
            ..event("Thing", "2026-10-12", 600, 60)
        },
    )
    .unwrap();
    store
        .set_field(
            &id,
            None,
            "migr",
            "legacy",
            Phase::Plan,
            &FieldValue::Text("7".into()),
        )
        .unwrap();
    (store, id)
}

fn labels(store: &Store) -> Vec<String> {
    store
        .list_collection_entries(TAGS)
        .unwrap()
        .into_iter()
        .map(|e| match &e.fields[0].value {
            FieldValue::Text(t) => t.clone(),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn upgrade(db: &Db) -> Result<api::Upgraded, api::ApiError> {
    api::upgrade_plugin(&mut db.lock_store(), db.host(), db.clock(), "migr")
}

fn marker(store: &Store) -> Option<String> {
    store.app_setting("upgraded:migr").unwrap()
}

fn log_has(db: &Db, text: &str) -> bool {
    db.host()
        .logs()
        .lines("migr")
        .iter()
        .any(|l| l.message.contains(text))
}

#[test]
fn upgrade_command_runs_before_value_upgrade() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let (store, id) = legacy_store();
    let db = migr_db::<MigrV1>(&tmp, store);
    script(vec![round("alpha")]);

    let done = upgrade(&db).unwrap();

    // The command asked twice (a round of edits, then a refusal), then the
    // values were converted.
    assert_eq!(*locked(&ORDER), ["command", "command", "values"]);
    assert!(done.ran && done.complete);
    assert_eq!((done.command_rounds, done.command_edits), (1, 1));
    assert_eq!((done.found, done.rewritten), (1, 1));
    let guard = db.lock_store();
    assert_eq!(labels(&guard), ["alpha"]);
    let fields = guard
        .fields_for(&id, "2026-10-12".parse().unwrap())
        .unwrap();
    assert_eq!(fields[0].plan[0].value, FieldValue::Number(7.0));
    assert_eq!(marker(&guard).as_deref(), Some("1.0.0"));
}

#[test]
fn upgrade_command_loops_until_refused() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let db = migr_db::<MigrV1>(&tmp, store());
    // An earlier edit, which the upgrade's writes cut off.
    db.lock_store().add_todo("Earlier").unwrap();
    assert!(db.lock_store().next_undo_label().unwrap().is_some());
    script(vec![round("a"), round("b"), round("c")]);

    let done = upgrade(&db).unwrap();

    assert_eq!((done.command_rounds, done.command_edits), (3, 3));
    assert!(done.complete);
    let guard = db.lock_store();
    let live = &*guard;
    assert_eq!(labels(live), ["a", "b", "c"]);
    // Every round saw what the rounds before it wrote.
    let seen = locked(&SEEN);
    assert_eq!(seen.len(), 4, "three rounds and the refusal");
    let tags_seen: Vec<usize> = seen
        .iter()
        .map(|c| c.collections.iter().map(|c| c.entries.len()).sum())
        .collect();
    assert_eq!(tags_seen, [0, 1, 2, 3]);
    // Nothing of it is an undo step, and it is an undo barrier: the earlier
    // edit can no longer be undone.
    assert_eq!(live.next_undo_label().unwrap(), None);
    assert_eq!(marker(live).as_deref(), Some("1.0.0"));
    drop(seen);
    drop(guard);

    // An answer with no edits ends the loop too.
    let tmp = tempfile::tempdir().unwrap();
    let db = migr_db::<MigrV1>(&tmp, store());
    script(vec![round("a"), Ok(Prepared::new("Done")), round("never")]);
    let done = upgrade(&db).unwrap();
    assert_eq!(done.command_rounds, 1);
    assert_eq!(labels(&db.lock_store()), ["a"]);
}

#[test]
fn upgrade_command_stops_without_progress() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let db = migr_db::<MigrV1>(&tmp, store());
    // The same edits again: the first round changed nothing.
    let same = || Ok(Prepared::new("Same").edit(put(Some("k"), "same")));
    script(vec![same(), same(), round("never")]);

    let done = upgrade(&db).unwrap();

    assert!(done.ran && !done.complete);
    assert_eq!(done.command_rounds, 1);
    let store = db.lock_store();
    assert_eq!(labels(&store), ["same"]);
    assert_eq!(marker(&store), None, "stopped, so tried again next time");
    assert_eq!(locked(&SCRIPT).len(), 1, "the third answer was not asked");
    drop(store);
    assert!(log_has(&db, "same edits twice"));
}

#[test]
fn upgrade_command_stops_after_50_rounds_and_continues() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let db = migr_db::<MigrV1>(&tmp, store());
    script((0..60).map(|n| round(&format!("tag {n}"))).collect());

    let first = upgrade(&db).unwrap();

    assert!(first.ran && !first.complete);
    assert_eq!(first.command_rounds, api::MAX_ROUNDS);
    assert_eq!(labels(&db.lock_store()).len(), 50);
    assert_eq!(marker(&db.lock_store()), None);
    assert!(log_has(&db, "stopped after 50 rounds"));

    // The next registration continues where it stopped, and finishes.
    let second = upgrade(&db).unwrap();
    assert_eq!(second.command_rounds, 10);
    assert!(second.complete);
    assert_eq!(labels(&db.lock_store()).len(), 60);
    assert_eq!(marker(&db.lock_store()).as_deref(), Some("1.0.0"));
}

#[test]
fn upgrade_command_failure_leaves_marker_unset() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let (store, id) = legacy_store();
    let db = migr_db::<MigrV1>(&tmp, store);
    let bad = Ok(Prepared::new("Bad").edit(Edit::SetSetting(Field::new(
        "limit",
        FieldValue::Number(500.0),
    ))));
    script(vec![round("kept"), bad]);

    // The second round's edit is refused (a value outside the setting's
    // range, found when the output is validated): the first round stays
    // written, and the values are not touched yet.
    let error = upgrade(&db).unwrap_err();
    assert_eq!(error.code, ErrorCode::Internal, "{}", error.message);
    assert!(error.message.contains("edit 1"), "{}", error.message);
    {
        let store = db.lock_store();
        assert_eq!(labels(&store), ["kept"]);
        assert_eq!(marker(&store), None);
        let fields = store
            .fields_for(&id, "2026-10-12".parse().unwrap())
            .unwrap();
        assert_eq!(fields[0].plan[0].value, FieldValue::Text("7".into()));
    }

    // A plugin that fails is no different: logged, nothing recorded.
    script(vec![Err("PANIC".into())]);
    let error = upgrade(&db).unwrap_err();
    assert_eq!(error.code, ErrorCode::Internal);
    assert!(error.message.contains("upgrade exploded"), "{error:?}");
    assert_eq!(marker(&db.lock_store()), None);

    // The next registration retries, and finishes.
    script(vec![round("later")]);
    let done = upgrade(&db).unwrap();
    assert!(done.complete);
    assert_eq!(labels(&db.lock_store()), ["kept", "later"]);
    assert_eq!(marker(&db.lock_store()).as_deref(), Some("1.0.0"));
}

#[test]
fn upgrade_command_once_per_version() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let db = migr_db::<MigrV1>(&tmp, store());
    script(vec![round("a")]);
    assert!(upgrade(&db).unwrap().ran);

    // The same version does not ask the plugin again.
    script(vec![round("b")]);
    let again = upgrade(&db).unwrap();
    assert!(!again.ran);
    assert!(locked(&SEEN).is_empty(), "prepare was not called");
    assert_eq!(labels(&db.lock_store()), ["a"]);

    // A new version of the plugin runs once more.
    replace_native::<MigrV2>(&db);
    let second = upgrade(&db).unwrap();
    assert!(second.ran && second.complete);
    assert_eq!(labels(&db.lock_store()), ["a", "b"]);
    assert_eq!(marker(&db.lock_store()).as_deref(), Some("1.1.0"));
}

#[test]
fn upgrade_command_skipped_while_the_plugin_is_off() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let db = migr_db::<MigrV1>(&tmp, store());
    script(vec![round("a")]);
    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "migr", false).unwrap();

    // Not asked, nothing recorded; switching it on runs the pending upgrade.
    let skipped = upgrade(&db).unwrap();
    assert!(!skipped.ran);
    assert_eq!(marker(&db.lock_store()), None);
    assert!(labels(&db.lock_store()).is_empty());
    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "migr", true).unwrap();
    assert_eq!(labels(&db.lock_store()), ["a"]);
    assert_eq!(marker(&db.lock_store()).as_deref(), Some("1.0.0"));
}

#[test]
fn upgrade_command_edits_checked_like_run_command() {
    let _g = locked(&LOCK);
    // Each case is refused the same way by the registration step and by
    // `run_command` of the same command, naming the edit, and writes nothing.
    let dangling = |item: &str| {
        Ok(Prepared::new("Dangling").edit(Edit::SetField(FieldEdit {
            item_id: item.into(),
            phase: Phase::Plan,
            field: Field::new("tag", FieldValue::Ref("nope".into())),
        })))
    };
    let duplicate = || {
        Ok(Prepared::new("Duplicate")
            .edit(put(None, "same"))
            .edit(put(None, "same")))
    };
    let outside = || {
        Ok(Prepared::new("Outside").edit(Edit::SetSetting(Field::new(
            "not_declared",
            FieldValue::Number(1.0),
        ))))
    };
    type Case = Box<dyn Fn(&str) -> Result<Prepared, String>>;
    let cases: Vec<(&str, Case)> = vec![
        ("a ref to an entry that does not exist", Box::new(dangling)),
        ("a repeated unique value", Box::new(move |_| duplicate())),
        (
            "a setting the plugin does not declare",
            Box::new(move |_| outside()),
        ),
    ];
    for (what, case) in cases {
        let tmp = tempfile::tempdir().unwrap();
        let (store, id) = legacy_store();
        let db = migr_db::<MigrV1>(&tmp, store);
        let item = id.clone();

        script(vec![case(&item)]);
        let upgrade_error = upgrade(&db).unwrap_err();
        assert_eq!(marker(&db.lock_store()), None, "{what}");
        assert!(
            labels(&db.lock_store()).is_empty(),
            "{what}: nothing written"
        );

        script(vec![case(&item)]);
        let run_error = api::run_command(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            "migr",
            UPGRADE_COMMAND,
            None,
            "stale",
        )
        .unwrap_err();
        assert_eq!(upgrade_error.code, run_error.code, "{what}");
        assert_eq!(upgrade_error.message, run_error.message, "{what}");
        assert!(upgrade_error.message.contains("edit "), "{what}");
    }
}

#[test]
fn upgrade_backup_before_command_writes() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let (store, _) = legacy_store();
    let db = migr_db::<MigrV1>(&tmp, store);

    // A command with nothing to do makes no backup (the values step has
    // something, so it makes the one backup).
    script(vec![]);
    let nothing = {
        let tmp = tempfile::tempdir().unwrap();
        let db = migr_db::<MigrV1>(&tmp, store_without_values());
        let done = upgrade(&db).unwrap();
        (done, tmp.path().join("backups").exists())
    };
    assert!(nothing.0.complete);
    assert_eq!(nothing.0.backup, None);
    assert!(!nothing.1, "nothing to change, nothing to back up");

    script(vec![round("alpha")]);
    let done = upgrade(&db).unwrap();

    let path = tmp
        .path()
        .join("backups")
        .join("diurna-pre-upgrade-migr-1.0.0.sqlite");
    assert_eq!(done.backup.as_deref(), Some(path.as_path()));
    // It holds the state before the command's first write.
    let old = Store::open(&path).unwrap();
    assert!(labels(&old).is_empty());
    assert_eq!(labels(&db.lock_store()), ["alpha"]);
    // The value step (which wrote after) did not replace it.
    let legacy = old.plugin_values("migr").unwrap();
    assert_eq!(legacy[0].value, FieldValue::Text("7".into()));
}

fn store_without_values() -> Store {
    store()
}

#[test]
fn upgrade_command_context_reaches_oldest_item_through_the_app() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let mut store = store();
    for (title, date) in [("old", "2025-09-06"), ("new", "2026-10-05")] {
        api::create_item(
            &mut store,
            NewItemDto {
                type_id: "migr/thing".into(),
                ..event(title, date, 600, 60)
            },
        )
        .unwrap();
    }
    let db = migr_db::<MigrV1>(&tmp, store);
    script(vec![]);

    upgrade(&db).unwrap();

    // 400 days old, outside the plugin's 90 day request, and still seen.
    let seen = locked(&SEEN);
    let mut titles: Vec<&str> = seen[0].items.iter().map(|i| i.title.as_str()).collect();
    titles.sort_unstable();
    assert_eq!(titles, ["new", "old"]);
    drop(seen);

    // The palette's run of the `upgrade` command reaches the old sessions too.
    script(vec![]);
    let _ = api::preview_command(
        &db.lock_store(),
        db.host(),
        db.clock(),
        "migr",
        UPGRADE_COMMAND,
        None::<CommandTargetDto>,
    );
    let seen = locked(&SEEN);
    let mut titles: Vec<&str> = seen[0].items.iter().map(|i| i.title.as_str()).collect();
    titles.sort_unstable();
    assert_eq!(titles, ["new", "old"]);
    drop(seen);

    // An ordinary command sees only the request.
    script(vec![]);
    let _ = api::preview_command(
        &db.lock_store(),
        db.host(),
        db.clock(),
        "migr",
        "other",
        None::<CommandTargetDto>,
    );
    let seen = locked(&SEEN);
    let titles: Vec<&str> = seen[0].items.iter().map(|i| i.title.as_str()).collect();
    assert_eq!(titles, ["new"]);
}

fn day(d: &str) -> diurna_core::Date {
    d.parse().unwrap()
}

/// A weekly `migr/thing` from Monday 5 Oct with a series-level legacy value
/// `7`; the 19th has an override of its own (`8`).
fn weekly_store() -> (Store, String) {
    let mut st = store();
    let id = api::create_item(
        &mut st,
        NewItemDto {
            type_id: "migr/thing".into(),
            ..series("Weekly", "2026-10-05", diurna_core::Rule::Weekly, None)
        },
    )
    .unwrap();
    for (at, text) in [(None, "7"), (Some(day("2026-10-19")), "8")] {
        st.set_field(
            &id,
            at,
            "migr",
            "legacy",
            Phase::Plan,
            &FieldValue::Text(text.into()),
        )
        .unwrap();
    }
    (st, id)
}

/// The edit that sets `legacy` of the occurrence of `id` on `date`.
fn set_legacy(id: &str, date: &str, n: f64) -> Edit {
    Edit::SetField(FieldEdit {
        item_id: format!("{id}@{date}"),
        phase: Phase::Plan,
        field: Field::new("legacy", FieldValue::Number(n)),
    })
}

#[test]
fn upgrade_command_rewrites_the_series_value_not_one_override_per_occurrence() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let (st, id) = weekly_store();
    let db = migr_db::<MigrV1>(&tmp, st);
    script(vec![Ok(Prepared::new("Link")
        .edit(set_legacy(&id, "2026-10-05", 7.0))
        .edit(set_legacy(&id, "2026-10-12", 7.0))
        .edit(set_legacy(&id, "2026-10-19", 8.0)))]);

    let done = upgrade(&db).unwrap();

    let store = db.lock_store();
    // The inherited value is rewritten once, on the series; the override is
    // rewritten on its day; no day got an override it did not have.
    assert_eq!(done.command_edits, 2, "the two inherited edits are one");
    let series_value = |store: &Store| store.series_fields(&id).unwrap()[0].plan[0].value.clone();
    assert_eq!(series_value(&store), FieldValue::Number(7.0));
    let at = |d: &str| {
        store.fields_for(&id, day(d)).unwrap()[0].plan[0]
            .value
            .clone()
    };
    assert_eq!(at("2026-10-12"), FieldValue::Number(7.0));
    assert_eq!(at("2026-10-19"), FieldValue::Number(8.0));
    // An occurrence far beyond the window is linked too.
    assert_eq!(at("2027-03-01"), FieldValue::Number(7.0));
    let overrides: i64 = store
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM item_fields WHERE item_id = ?1 AND date IS NOT NULL",
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(overrides, 1, "only the 19th's own override");
}

#[test]
fn upgrade_command_errors_name_the_edit_the_plugin_returned() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let (st, id) = weekly_store();
    let db = migr_db::<MigrV1>(&tmp, st);
    // The first two edits inherit one series value and are planned as one
    // store edit; the fourth repeats a unique label, which the store refuses.
    // The error is about the plugin's fourth edit, not the store's third.
    script(vec![Ok(Prepared::new("Link")
        .edit(set_legacy(&id, "2026-10-05", 7.0))
        .edit(set_legacy(&id, "2026-10-12", 7.0))
        .edit(put(None, "same"))
        .edit(put(None, "same")))]);

    let error = upgrade(&db).unwrap_err();

    assert!(error.message.starts_with("edit 4: "), "{}", error.message);
    assert!(labels(&db.lock_store()).is_empty(), "nothing written");
}

#[test]
fn upgrade_command_may_only_put_entries_and_write_fields_and_settings() {
    let _g = locked(&LOCK);
    let (store, id) = legacy_store();
    let tmp = tempfile::tempdir().unwrap();
    let db = migr_db::<MigrV1>(&tmp, store);
    let item = id.clone();
    let cases: Vec<(&str, Edit)> = vec![
        (
            "create",
            Edit::CreateItem(Proposal::new(
                "k",
                "migr/thing",
                "Made",
                "2026-10-13".parse().unwrap(),
                Span::new(600, 630),
                "r",
            )),
        ),
        (
            "log",
            Edit::LogActual(ActualEdit {
                item_id: item,
                actual: Span::new(600, 630),
            }),
        ),
        (
            "delete",
            Edit::DeleteEntry(EntryDelete {
                collection: TAGS.into(),
                key: "gone".into(),
            }),
        ),
    ];
    for (what, edit) in cases {
        script(vec![Ok(Prepared::new("Bad").edit(edit))]);
        let error = upgrade(&db).unwrap_err();
        assert_eq!(error.code, ErrorCode::Invalid, "{what}: {}", error.message);
        assert!(
            error.message.starts_with("edit 1:") && error.message.contains("upgrade command"),
            "{what}: {}",
            error.message
        );
        assert_eq!(marker(&db.lock_store()), None, "{what}");
        assert!(labels(&db.lock_store()).is_empty(), "{what}");
    }
    // Put, set and clear are what it is for.
    script(vec![Ok(Prepared::new("Fine")
        .edit(put(Some("a"), "alpha"))
        .edit(Edit::SetSetting(Field::new(
            "limit",
            FieldValue::Number(3.0),
        )))
        .edit(Edit::ClearSetting("limit".into())))]);
    assert!(upgrade(&db).unwrap().complete);
}

#[test]
fn upgrade_command_runs_when_a_paused_plugin_is_retried() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let db = migr_db::<MigrV1>(&tmp, store());
    // Failures of the migration itself are not health events (D38), so it
    // is three failures of an ordinary command that pause the plugin; a
    // paused plugin is not asked.
    for _ in 0..3 {
        script(vec![Err("PANIC".into())]);
        assert!(upgrade(&db).is_err());
    }
    assert_eq!(
        db.host().registry().health("migr").unwrap(),
        Health::Healthy
    );
    for _ in 0..3 {
        script(vec![Err("PANIC".into())]);
        assert!(api::run_command(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            "migr",
            "other",
            None,
            "stale",
        )
        .is_err());
    }
    assert!(db.host().registry().health("migr").unwrap().is_paused());
    script(vec![round("late")]);
    assert!(!upgrade(&db).unwrap().ran, "paused: not asked");
    assert_eq!(marker(&db.lock_store()), None);

    // "Retry now" lets it run and runs the pending migration.
    api::re_enable_plugin(&mut db.lock_store(), db.host(), db.clock(), "migr").unwrap();
    assert_eq!(labels(&db.lock_store()), ["late"]);
    assert_eq!(marker(&db.lock_store()).as_deref(), Some("1.0.0"));
}

// ---- The migration budget (M4-09, D38, D56) ----

/// Which entry point of the runtime `prepare` was reached through.
static BUDGETS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// `migr` that remembers whether a command went through `prepare` (an
/// ordinary call) or `prepare_migration` (the migration budget); the value
/// `upgrade` hook is a migration call by its nature and needs no marking.
struct Budgeted(NativeRuntime<MigrV1>);

impl PluginRuntime for Budgeted {
    fn info(&self) -> &Info {
        self.0.info()
    }
    fn timing(
        &self,
        extension_id: &str,
        items: &[Item],
        settings: &[Field],
    ) -> Result<Vec<Vec<Attachment>>, CallError> {
        self.0.timing(extension_id, items, settings)
    }
    fn plan(&self, ctx: &Context) -> Result<Vec<Proposal>, CallError> {
        self.0.plan(ctx)
    }
    fn check(
        &self,
        ctx: &Context,
        window: Option<(Date, Date)>,
    ) -> Result<Vec<Warning>, CallError> {
        self.0.check(ctx, window)
    }
    fn summarize(&self, ctx: &Context, view: &View) -> Result<Vec<Stat>, CallError> {
        self.0.summarize(ctx, view)
    }
    fn validate(&self, owner: &Owner, field: &Field) -> Result<Vec<Problem>, CallError> {
        self.0.validate(owner, field)
    }
    fn upgrade(&self, values: &[Stored]) -> Result<Vec<Option<FieldValue>>, CallError> {
        self.0.upgrade(values)
    }
    fn parse(&self, input: &ParseInput) -> Result<Vec<Reading>, CallError> {
        self.0.parse(input)
    }
    fn prepare(&self, inv: &Invocation) -> Result<Result<Prepared, String>, CallError> {
        locked(&BUDGETS).push("call");
        self.0.prepare(inv)
    }
    fn prepare_migration(&self, inv: &Invocation) -> Result<Result<Prepared, String>, CallError> {
        locked(&BUDGETS).push("migration");
        self.0.prepare(inv)
    }
}

#[test]
fn upgrade_command_uses_the_migration_budget_at_registration_and_in_the_palette() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let db = db_with_data_dir(&tmp, store());
    let runtime = NativeRuntime::<MigrV1>::with_log_buffer(db.host().logs()).unwrap();
    db.host().register(Budgeted(runtime), 0).unwrap();
    script(vec![]);
    locked(&BUDGETS).clear();

    // At registration (the loop's one round, which declines).
    upgrade(&db).unwrap();
    assert_eq!(*locked(&BUDGETS), ["migration"]);

    // The palette: the preview and the run (no preview held, so it asks
    // again) of the `upgrade` command ...
    for what in ["preview", "run"] {
        locked(&BUDGETS).clear();
        script(vec![]);
        let error = if what == "preview" {
            api::preview_command(
                &db.lock_store(),
                db.host(),
                db.clock(),
                "migr",
                UPGRADE_COMMAND,
                None::<CommandTargetDto>,
            )
            .unwrap_err()
        } else {
            api::run_command(
                &mut db.lock_store(),
                db.host(),
                db.clock(),
                "migr",
                UPGRADE_COMMAND,
                None,
                "stale",
            )
            .unwrap_err()
        };
        assert_eq!(error.code, ErrorCode::Invalid, "{what}");
        assert_eq!(*locked(&BUDGETS), ["migration"], "{what}");
    }

    // ... but an ordinary command keeps the ordinary budget.
    locked(&BUDGETS).clear();
    script(vec![]);
    let _ = api::preview_command(
        &db.lock_store(),
        db.host(),
        db.clock(),
        "migr",
        "other",
        None::<CommandTargetDto>,
    );
    assert_eq!(*locked(&BUDGETS), ["call"]);
}

// ---- The wall-clock cap of an upgrade (M4-09, D38) ----

/// [`upgrade`] with the cap of `ms` milliseconds.
fn upgrade_capped(db: &Db, ms: u64) -> Result<api::Upgraded, api::ApiError> {
    api::upgrade_plugin_capped(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "migr",
        std::time::Duration::from_millis(ms),
    )
}

#[test]
fn upgrade_command_stops_at_the_wall_clock_cap_and_continues() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let db = migr_db::<MigrV1>(&tmp, store());
    script((0..10).map(|n| round(&format!("tag {n}"))).collect());
    *locked(&DELAY_MS) = 60;

    // Each round takes 60 ms, the cap is 100: the first round always runs,
    // and the loop stops before the third.
    let first = upgrade_capped(&db, 100).unwrap();

    assert!(first.ran && !first.complete, "{first:?}");
    assert!(
        (1..=2).contains(&first.command_rounds),
        "{}",
        first.command_rounds
    );
    assert_eq!(labels(&db.lock_store()).len(), first.command_rounds);
    assert_eq!(marker(&db.lock_store()), None);
    assert!(
        log_has(&db, "time limit"),
        "{:?}",
        db.host().logs().lines("migr")
    );

    // The next registration continues where it stopped, and finishes.
    *locked(&DELAY_MS) = 0;
    let second = upgrade(&db).unwrap();
    assert!(second.complete, "{second:?}");
    assert_eq!(first.command_rounds + second.command_rounds, 10);
    assert_eq!(labels(&db.lock_store()).len(), 10);
    assert_eq!(marker(&db.lock_store()).as_deref(), Some("1.0.0"));
}

#[test]
fn upgrade_plugin_uses_the_hosts_wall_clock_cap() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    let db = migr_db::<MigrV1>(&tmp, store());
    script((0..3).map(|n| round(&format!("tag {n}"))).collect());
    // A cap that is over at once: the first round always runs, no second.
    db.host().set_migration_wall_cap(std::time::Duration::ZERO);

    let first = upgrade(&db).unwrap();

    assert!(first.ran && !first.complete, "{first:?}");
    assert_eq!(first.command_rounds, 1);
    assert!(log_has(&db, "time limit"));
}

#[test]
fn upgrade_values_stop_at_the_wall_clock_cap_and_continue() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    // 250 values of the old form: three chunks of the hook.
    let db = migr_db::<MigrV1>(&tmp, cursor_store(0, 250));
    script(vec![]);
    *locked(&DELAY_MS) = 60;

    // The command declines at once (60 ms); the cap of 100 ms then lets the
    // first chunk through and stops before the third.
    let first = upgrade_capped(&db, 100).unwrap();

    assert!(first.ran && !first.complete, "{first:?}");
    assert_eq!(first.found, 250);
    assert!(
        first.rewritten == 100 || first.rewritten == 200,
        "{}",
        first.rewritten
    );
    assert_eq!(marker(&db.lock_store()), None);
    assert!(
        log_has(&db, "time limit"),
        "{:?}",
        db.host().logs().lines("migr")
    );

    // The rest is found at the next registration.
    *locked(&DELAY_MS) = 0;
    let second = upgrade(&db).unwrap();
    assert!(second.complete, "{second:?}");
    assert_eq!(first.rewritten + second.rewritten, 250);
    assert_eq!(marker(&db.lock_store()).as_deref(), Some("1.0.0"));
}

// ---- The resume cursor of the value step (M4-09, D38) ----

/// A store with `kept + converted` stale `legacy` values: the first `kept`
/// in the order the value step visits them are text the hook never converts
/// ("keep"), the others convert ("7").
fn cursor_store(kept: usize, converted: usize) -> Store {
    let mut st = store();
    for n in 0..kept + converted {
        let id = api::create_item(
            &mut st,
            NewItemDto {
                type_id: "migr/thing".into(),
                ..event(&format!("Thing {n}"), "2026-10-12", 600, 5)
            },
        )
        .unwrap();
        st.set_field(
            &id,
            None,
            "migr",
            "legacy",
            Phase::Plan,
            &FieldValue::Text("7".into()),
        )
        .unwrap();
    }
    let order = st.plugin_values("migr").unwrap();
    assert_eq!(order.len(), kept + converted);
    for at in order.iter().take(kept) {
        let diurna_store::ValuePlace::Field {
            item_id,
            date,
            phase,
        } = &at.place
        else {
            panic!("{at:?}");
        };
        st.set_field(
            item_id,
            *date,
            "migr",
            "legacy",
            *phase,
            &FieldValue::Text("keep".into()),
        )
        .unwrap();
    }
    st
}

/// The resume cursor stored for `migr`, if there is one.
fn cursor(db: &Db) -> Option<String> {
    db.lock_store()
        .app_setting("upgrading:migr")
        .unwrap()
        .filter(|c| !c.is_empty())
}

#[test]
fn upgrade_values_resume_after_the_values_the_hook_keeps() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    // The 200 values visited first are never converted; 50 follow.
    let db = migr_db::<MigrV1>(&tmp, cursor_store(200, 50));
    script(vec![]);
    *locked(&DELAY_MS) = 60;

    // Each start handles one chunk of 100 (the command's 60 ms and the
    // chunk's 60 ms use up the 100 ms cap). Without a cursor the first chunk
    // of kept values would come first at every start.
    let mut rewritten = 0;
    let mut starts = 0;
    let done = loop {
        starts += 1;
        assert!(starts <= 5, "the upgrade does not finish");
        let run = upgrade_capped(&db, 100).unwrap();
        rewritten += run.rewritten;
        if run.complete {
            break run;
        }
        assert!(cursor(&db).is_some(), "start {starts}: {run:?}");
        assert_eq!(marker(&db.lock_store()), None);
    };

    assert_eq!(starts, 3);
    assert_eq!(rewritten, 50, "{done:?}");
    assert_eq!(marker(&db.lock_store()).as_deref(), Some("1.0.0"));
    assert_eq!(
        cursor(&db),
        None,
        "the cursor goes with the recorded version"
    );
}

#[test]
fn upgrade_values_cursor_is_dropped_when_the_plugin_version_changes() {
    let _g = locked(&LOCK);
    let tmp = tempfile::tempdir().unwrap();
    // 100 kept values first, then 150 that convert.
    let db = migr_db::<MigrV1>(&tmp, cursor_store(100, 150));
    script(vec![]);
    *locked(&DELAY_MS) = 60;

    let first = upgrade_capped(&db, 100).unwrap();
    assert_eq!((first.rewritten, first.complete), (0, false), "{first:?}");
    assert!(cursor(&db).is_some());

    // A new version of the plugin: the position belongs to the old one, so
    // the first chunk (the kept values) is visited again.
    replace_native::<MigrV2>(&db);
    script(vec![]);
    *locked(&DELAY_MS) = 60;
    let second = upgrade_capped(&db, 100).unwrap();
    assert_eq!(
        (second.rewritten, second.complete),
        (0, false),
        "the cursor of 1.0.0 must not skip anything: {second:?}"
    );

    // Its own cursor works as before.
    script(vec![]);
    *locked(&DELAY_MS) = 60;
    let third = upgrade_capped(&db, 100).unwrap();
    assert_eq!(third.rewritten, 100, "{third:?}");
}
