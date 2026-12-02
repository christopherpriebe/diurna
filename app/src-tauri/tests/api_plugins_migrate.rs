//! Writes the plugin gets a say in, and the migration of old values: the
//! plugin's `validate` hook on field and setting writes, `clear_plugin_setting`
//! with declared defaults, and the `upgrade` runner (`api_plugins_upgrade_*`,
//! `api_plugins_validator_*`, `api_plugins_clear_setting_*`).
//!
//! The plugin is a native test plugin, "gym", registered next to the
//! built-ins. Today is Sunday 2026-10-11.

mod common;

use common::*;
use diurna_app::api::dto::FieldSlotDto;
use diurna_app::api::{self, ErrorCode, ProblemDto};
use diurna_app::commands::Db;
use diurna_sdk::prelude::*;
use diurna_store::Store;

/// A "gym" plugin: rows of routines, a setting with a default, a validator
/// that forbids one name and an upgrade that turns comma-separated text into
/// rows. One type per version, because a manifest's version is a constant.
macro_rules! gym {
    ($name:ident, $version:literal) => {
        struct $name;

        impl Plugin for $name {
            const HOOKS: &'static [Hook] = &[Hook::Validate, Hook::Upgrade];

            fn describe() -> Info {
                let routines = || {
                    Kind::rows()
                        .column(ColumnDef::new("name", CellKind::text()).required())
                        .column(ColumnDef::new("reps", Kind::number().range(1.0, 99.0)))
                };
                Info::new("gym", "Gym", $version)
                    .item_type(ItemType::new("workout", "Workout", "#2f9e44").field(
                        "routines",
                        routines(),
                        Phase::Plan,
                    ))
                    .setting(FieldDef::setting("routines", routines()))
                    .setting(
                        FieldDef::setting("limit", Kind::number().range(0.0, 10.0))
                            .default(FieldValue::Number(5.0)),
                    )
            }

            fn validate(_: &Owner, field: &Field) -> Vec<Problem> {
                diurna_sdk::log::info!("validate {}", field.key);
                let FieldValue::Rows(rows) = &field.value else {
                    return Vec::new();
                };
                if rows
                    .iter()
                    .any(|r| r.get("name") == Some(&CellValue::Text("panic".into())))
                {
                    panic!("validator exploded");
                }
                (0u32..)
                    .zip(rows)
                    .filter(|(_, row)| {
                        row.get("name") == Some(&CellValue::Text("forbidden".into()))
                    })
                    .map(|(i, _)| Problem::cell(i, "name", "that name is taken"))
                    .collect()
            }

            fn upgrade(values: &[Stored]) -> Vec<Option<FieldValue>> {
                values
                    .iter()
                    .map(|stored| match &stored.value {
                        FieldValue::Text(text) if text == "keep me" => None,
                        FieldValue::Text(text) if text == "boom" => panic!("upgrade exploded"),
                        // An answer of the wrong kind: the host keeps the old value.
                        FieldValue::Text(text) if text == "wrong kind" => {
                            Some(FieldValue::Flag(true))
                        }
                        FieldValue::Text(text) => Some(FieldValue::Rows(
                            text.split(',')
                                .map(|n| Row::new().cell("name", CellValue::Text(n.trim().into())))
                                .collect(),
                        )),
                        _ => None,
                    })
                    .collect()
            }
        }
    };
}

gym!(GymV1, "1.0.0");
gym!(GymV2, "1.1.0");

/// A db over an in-memory store with a data directory (so backups can be
/// made) and the gym plugin registered.
fn gym_db<P: Plugin + 'static>(tmp: &tempfile::TempDir, store: Store) -> Db {
    let db = db_with_data_dir(tmp, store);
    register_native::<P>(&db);
    db
}

/// A store with a workout and legacy text values of the gym plugin.
fn legacy_store() -> (Store, String) {
    let mut store = store();
    let id = api::create_item(
        &mut store,
        diurna_app::api::dto::NewItemDto {
            type_id: "gym/workout".into(),
            ..event("Legs", "2026-10-12", 600, 60)
        },
    )
    .unwrap();
    store
        .set_field(
            &id,
            None,
            "gym",
            "routines",
            Phase::Plan,
            &FieldValue::Text("squat, lunge".into()),
        )
        .unwrap();
    store
        .set_setting(
            "gym",
            "routines",
            &FieldValue::Text("row, curl, press".into()),
        )
        .unwrap();
    (store, id)
}

fn rows_of(names: &[&str]) -> FieldValue {
    FieldValue::Rows(
        names
            .iter()
            .map(|n| Row::new().cell("name", CellValue::Text((*n).into())))
            .collect(),
    )
}

#[test]
fn api_plugins_upgrade_runs_once_per_version_with_backup() {
    let tmp = tempfile::tempdir().unwrap();
    let (store, id) = legacy_store();
    let db = gym_db::<GymV1>(&tmp, store);
    let mut store = db.lock_store();
    assert_eq!(
        store.next_undo_label().unwrap().as_deref(),
        Some("Change setting"),
        "the seeding left undo steps"
    );

    let done = api::upgrade_plugin(&mut store, db.host(), db.clock(), "gym").unwrap();
    assert!(done.ran);
    assert_eq!((done.found, done.rewritten), (2, 2));

    // The values are rows now, the marker says which version did it, and the
    // rewrite is an undo barrier: no step of its own, and none behind it.
    assert_eq!(
        store.settings("gym").unwrap(),
        [Field::new("routines", rows_of(&["row", "curl", "press"]))]
    );
    let field = store
        .fields_for(&id, "2026-10-12".parse().unwrap())
        .unwrap();
    assert_eq!(field[0].plan[0].value, rows_of(&["squat", "lunge"]));
    assert_eq!(
        store.app_setting("upgraded:gym").unwrap().as_deref(),
        Some("1.0.0")
    );
    assert_eq!(store.next_undo_label().unwrap(), None);
    assert_eq!(store.undo().unwrap(), None);

    // The backup was made before the first write and holds the old values.
    let backup = done.backup.expect("a backup");
    assert_eq!(
        backup,
        tmp.path()
            .join("backups")
            .join("diurna-pre-upgrade-gym-1.0.0.sqlite")
    );
    let old = Store::open(&backup).unwrap();
    assert_eq!(
        old.settings("gym").unwrap(),
        [Field::new(
            "routines",
            FieldValue::Text("row, curl, press".into())
        )]
    );

    // The same version does not run again, whatever is stored now.
    store
        .set_setting("gym", "routines", &FieldValue::Text("again".into()))
        .unwrap();
    let again = api::upgrade_plugin(&mut store, db.host(), db.clock(), "gym").unwrap();
    assert!(!again.ran && again.rewritten == 0);
    assert_eq!(
        store.settings("gym").unwrap()[0].value,
        FieldValue::Text("again".into())
    );

    // A new version of the plugin runs once more, with its own backup.
    replace_native::<GymV2>(&db);
    let second = api::upgrade_plugin(&mut store, db.host(), db.clock(), "gym").unwrap();
    assert!(second.ran);
    assert_eq!(second.rewritten, 1);
    assert_eq!(store.settings("gym").unwrap()[0].value, rows_of(&["again"]));
    assert!(tmp
        .path()
        .join("backups/diurna-pre-upgrade-gym-1.1.0.sqlite")
        .exists());
    assert_eq!(
        store.app_setting("upgraded:gym").unwrap().as_deref(),
        Some("1.1.0")
    );
}

#[test]
fn api_plugins_upgrade_without_stale_values_makes_no_backup() {
    let tmp = tempfile::tempdir().unwrap();
    let db = gym_db::<GymV1>(&tmp, store());
    let mut store = db.lock_store();
    store
        .set_setting("gym", "routines", &rows_of(&["already rows"]))
        .unwrap();
    let done = api::upgrade_plugin(&mut store, db.host(), db.clock(), "gym").unwrap();
    assert!(done.ran);
    assert_eq!((done.found, done.rewritten, done.backup), (0, 0, None));
    assert!(!tmp.path().join("backups").exists());
    // The version is recorded all the same.
    assert_eq!(
        store.app_setting("upgraded:gym").unwrap().as_deref(),
        Some("1.0.0")
    );
}

#[test]
fn api_plugins_upgrade_none_keeps_the_value_and_a_failure_is_retried() {
    let tmp = tempfile::tempdir().unwrap();
    let db = gym_db::<GymV1>(&tmp, store());
    let mut store = db.lock_store();
    store
        .set_setting("gym", "routines", &FieldValue::Text("keep me".into()))
        .unwrap();
    let done = api::upgrade_plugin(&mut store, db.host(), db.clock(), "gym").unwrap();
    assert_eq!((done.found, done.rewritten), (1, 0));
    assert_eq!(
        store.settings("gym").unwrap()[0].value,
        FieldValue::Text("keep me".into()),
        "a value the plugin does not convert stays"
    );
    assert_eq!(
        done.backup, None,
        "nothing changed, so there is nothing to back up"
    );
    assert!(!tmp.path().join("backups").exists());

    // A plugin that fails leaves the version unrecorded, so it is tried again.
    let tmp = tempfile::tempdir().unwrap();
    let db = gym_db::<GymV1>(&tmp, store_with_text("boom"));
    let mut store = db.lock_store();
    let error = api::upgrade_plugin(&mut store, db.host(), db.clock(), "gym").unwrap_err();
    assert_eq!(error.code, ErrorCode::Internal);
    assert!(
        error.message.contains("upgrade exploded"),
        "{}",
        error.message
    );
    assert_eq!(store.app_setting("upgraded:gym").unwrap(), None);
    assert_eq!(
        store.settings("gym").unwrap()[0].value,
        FieldValue::Text("boom".into())
    );
}

fn store_with_text(text: &str) -> Store {
    let mut store = store();
    store
        .set_setting("gym", "routines", &FieldValue::Text(text.into()))
        .unwrap();
    store
}

#[test]
fn api_plugins_validator_refuses_a_bad_row_and_names_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (store, id) = legacy_store();
    let db = gym_db::<GymV1>(&tmp, store);
    let mut store = db.lock_store();
    let bad = rows_of(&["fine", "forbidden"]);

    let error = assert_code(
        api::set_plugin_setting(
            &mut store,
            db.host(),
            db.clock(),
            "gym",
            "routines",
            bad.clone(),
        ),
        ErrorCode::Invalid,
    );
    assert!(
        error.message.contains("row 2, name: that name is taken"),
        "{}",
        error.message
    );
    // The same problem as data, for the row editor: zero-based row, column, message.
    assert_eq!(
        error.problems,
        [ProblemDto {
            row: Some(1),
            column: Some("name".into()),
            field: None,
            message: "that name is taken".into()
        }]
    );
    // Nothing was written.
    assert_eq!(
        store.settings("gym").unwrap()[0].value,
        FieldValue::Text("row, curl, press".into())
    );

    let error = assert_code(
        api::set_plugin_field(
            &mut store,
            db.host(),
            db.clock(),
            &FieldSlotDto {
                item_id: id.to_owned(),
                date: Some("2026-10-12".into()),
                plugin: "gym".into(),
                key: "routines".into(),
                phase: "plan".into(),
            },
            bad,
        ),
        ErrorCode::Invalid,
    );
    assert!(error.message.contains("row 2"), "{}", error.message);

    // A good value passes and is stored.
    api::set_plugin_setting(
        &mut store,
        db.host(),
        db.clock(),
        "gym",
        "routines",
        rows_of(&["fine"]),
    )
    .unwrap();
    assert_eq!(store.settings("gym").unwrap()[0].value, rows_of(&["fine"]));
}

#[test]
fn api_plugins_host_check_problems_name_the_cell() {
    let tmp = tempfile::tempdir().unwrap();
    let db = gym_db::<GymV1>(&tmp, store());
    let mut store = db.lock_store();
    // The second row has no name (required) and the first has too many reps.
    let bad = FieldValue::Rows(vec![
        Row::new()
            .cell("name", CellValue::Text("squat".into()))
            .cell("reps", CellValue::Number(120.0)),
        Row::new().cell("reps", CellValue::Number(5.0)),
    ]);
    let error = assert_code(
        api::set_plugin_setting(&mut store, db.host(), db.clock(), "gym", "routines", bad),
        ErrorCode::Invalid,
    );
    // The first problem the SDK check finds is reported, with its place.
    assert_eq!(error.problems.len(), 1, "{error:?}");
    assert_eq!(error.problems[0].row, Some(0));
    assert_eq!(error.problems[0].column.as_deref(), Some("reps"));
    assert!(store.settings("gym").unwrap().is_empty());
}

#[test]
fn api_plugins_validator_runs_after_the_host_check_and_skips_plugins_without_it() {
    let tmp = tempfile::tempdir().unwrap();
    let db = gym_db::<GymV1>(&tmp, store());
    let mut store = db.lock_store();
    let asked = || db.host().logs().lines("gym").len();
    assert_eq!(asked(), 0);

    // Fails the host's own check (a required cell is missing): the plugin is
    // not asked.
    let incomplete = FieldValue::Rows(vec![Row::new().cell("reps", CellValue::Number(5.0))]);
    assert_code(
        api::set_plugin_setting(
            &mut store,
            db.host(),
            db.clock(),
            "gym",
            "routines",
            incomplete,
        ),
        ErrorCode::Invalid,
    );
    assert_eq!(
        asked(),
        0,
        "the plugin is not asked about a value that fails the check"
    );

    // A built-in without the hook is never asked, and its writes go through.
    api::set_plugin_setting(
        &mut store,
        db.host(),
        db.clock(),
        SLEEP,
        "bedtime",
        FieldValue::Time(22 * 60),
    )
    .unwrap();

    // A value that passes the check is asked about, once.
    api::set_plugin_setting(
        &mut store,
        db.host(),
        db.clock(),
        "gym",
        "routines",
        rows_of(&["ok"]),
    )
    .unwrap();
    assert_eq!(asked(), 1);
}

#[test]
fn api_plugins_clear_setting_resets_to_the_declared_default() {
    let tmp = tempfile::tempdir().unwrap();
    let db = gym_db::<GymV1>(&tmp, store());
    let mut store = db.lock_store();
    api::set_plugin_setting(
        &mut store,
        db.host(),
        db.clock(),
        "gym",
        "limit",
        FieldValue::Number(9.0),
    )
    .unwrap();
    let info = db.host().registry().info("gym").unwrap();
    let seen =
        |store: &Store| diurna_host::effective_settings(&info, store.settings("gym").unwrap());
    assert_eq!(seen(&store), [Field::new("limit", FieldValue::Number(9.0))]);

    api::clear_plugin_setting(&mut store, db.host(), db.clock(), "gym", "limit").unwrap();
    assert!(api::plugin_settings(&store, db.host(), "gym")
        .unwrap()
        .is_empty());
    assert_eq!(
        seen(&store),
        [Field::new("limit", FieldValue::Number(5.0))],
        "the declared default applies again"
    );
}

#[test]
fn api_plugins_clear_setting_is_one_undo_step_and_reports_the_change() {
    // Core-sleep schedules on its settings; drain the scheduler first so that
    // what is dirty afterwards is the clear's doing.
    let (db, _) = ready();
    {
        let mut store = db.lock_store();
        api::set_plugin_setting(
            &mut store,
            db.host(),
            db.clock(),
            SLEEP,
            "bedtime",
            FieldValue::Time(23 * 60),
        )
        .unwrap();
    }
    settle(&db);
    assert_eq!(db.host().next_due_ms(), None, "nothing is pending");

    let mut store = db.lock_store();
    api::clear_plugin_setting(&mut store, db.host(), db.clock(), SLEEP, "bedtime").unwrap();
    assert!(db.host().next_due_ms().is_some(), "plugins are told");
    assert!(api::plugin_settings(&store, db.host(), SLEEP)
        .unwrap()
        .is_empty());
    assert_eq!(
        store.next_undo_label().unwrap().as_deref(),
        Some("Reset setting")
    );
    store.undo().unwrap();
    assert_eq!(
        store.settings(SLEEP).unwrap(),
        [Field::new("bedtime", FieldValue::Time(23 * 60))]
    );
}

#[test]
fn api_plugins_clear_setting_of_an_unset_setting_changes_nothing() {
    let (db, _) = ready();
    let mut store = db.lock_store();
    assert_eq!(db.host().next_due_ms(), None);
    api::clear_plugin_setting(&mut store, db.host(), db.clock(), SLEEP, "bedtime").unwrap();
    assert_eq!(
        db.host().next_due_ms(),
        None,
        "nothing was stored, nothing changed"
    );
    assert_eq!(store.next_undo_label().unwrap(), None);
}

#[test]
fn api_plugins_clear_setting_unknown_key_or_plugin_is_refused() {
    let (db, _) = ready();
    let mut store = db.lock_store();
    assert_code(
        api::clear_plugin_setting(&mut store, db.host(), db.clock(), SLEEP, "nope"),
        ErrorCode::Invalid,
    );
    assert_code(
        api::clear_plugin_setting(&mut store, db.host(), db.clock(), "nope", "bedtime"),
        ErrorCode::NotFound,
    );
}

/// Attaches `pad` minutes (a setting, default 5) before every event.
struct Padder;

impl Plugin for Padder {
    const HOOKS: &'static [Hook] = &[Hook::Timing];

    fn describe() -> Info {
        Info::new("padder", "Padder", "1.0.0")
            .setting(
                FieldDef::setting("pad", Kind::number().range(0.0, 60.0))
                    .default(FieldValue::Number(5.0)),
            )
            .extension(ExtensionDef::new("pad").applies_to(["core/event"]))
    }

    fn timing(_: &str, item: &Item, settings: &[Field]) -> Vec<Attachment> {
        let minutes = settings
            .iter()
            .find_map(|f| match (&*f.key, &f.value) {
                ("pad", FieldValue::Number(n)) => Some(*n as i32),
                _ => None,
            })
            .unwrap_or(0);
        vec![Attachment::new(
            "pad",
            Span::new(item.planned.start - minutes, item.planned.start),
        )]
    }
}

#[test]
fn api_plugins_settings_change_of_an_extension_plugin_retimes_items() {
    let db = db();
    let lunch =
        api::create_item(&mut db.lock_store(), event("Lunch", "2026-10-12", 720, 60)).unwrap();
    register_native::<Padder>(&db);
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let occupied_start = |update: &diurna_app::api::dto::PluginsUpdateDto| {
        update
            .occupancy
            .as_ref()
            .and_then(|o| o.items.iter().find(|i| i.item.context_id == lunch))
            .map(|i| i.occupied.start)
    };
    let first = flush(&db);
    settle(&db);
    assert_eq!(
        occupied_start(&first),
        Some(715),
        "the declared default applies"
    );

    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "padder",
        "pad",
        FieldValue::Number(20.0),
    )
    .unwrap();
    // The setting is an input of the extension's timing: everything that
    // depends on occupied time is recomputed, and the occupancy follows.
    let second = flush(&db);
    assert_eq!(occupied_start(&second), Some(700));

    api::clear_plugin_setting(&mut db.lock_store(), db.host(), db.clock(), "padder", "pad")
        .unwrap();
    assert_eq!(
        occupied_start(&flush(&db)),
        Some(715),
        "back to the default"
    );
}

#[test]
fn api_plugins_upgrade_skipped_makes_no_backup_and_enabling_runs_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (store, _) = legacy_store();
    let db = gym_db::<GymV1>(&tmp, store);
    let mut store = db.lock_store();
    api::set_plugin_enabled(&mut store, db.host(), db.clock(), "gym", false).unwrap();

    // A plugin that is off is not asked: nothing runs, no backup is made, the
    // version is not recorded.
    let skipped = api::upgrade_plugin(&mut store, db.host(), db.clock(), "gym").unwrap();
    assert!(!skipped.ran && skipped.backup.is_none());
    assert!(!tmp.path().join("backups").exists());
    assert_eq!(store.app_setting("upgraded:gym").unwrap(), None);
    assert_eq!(
        store.settings("gym").unwrap()[0].value,
        FieldValue::Text("row, curl, press".into())
    );

    // Switching it on runs the pending upgrade, with a backup taken then.
    api::set_plugin_enabled(&mut store, db.host(), db.clock(), "gym", true).unwrap();
    assert_eq!(
        store.settings("gym").unwrap()[0].value,
        rows_of(&["row", "curl", "press"])
    );
    assert_eq!(
        store.app_setting("upgraded:gym").unwrap().as_deref(),
        Some("1.0.0")
    );
    let backup = tmp
        .path()
        .join("backups/diurna-pre-upgrade-gym-1.0.0.sqlite");
    let old = Store::open(&backup).unwrap();
    assert_eq!(
        old.settings("gym").unwrap()[0].value,
        FieldValue::Text("row, curl, press".into()),
        "the backup holds the state before the first write"
    );
}

#[test]
fn api_plugins_upgrade_drops_an_answer_of_the_wrong_kind_and_keeps_the_rest() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut store, id) = legacy_store();
    store
        .set_setting("gym", "routines", &FieldValue::Text("wrong kind".into()))
        .unwrap();
    let db = gym_db::<GymV1>(&tmp, store);
    let mut store = db.lock_store();
    let done = api::upgrade_plugin(&mut store, db.host(), db.clock(), "gym").unwrap();
    assert_eq!((done.found, done.rewritten), (2, 1));
    assert_eq!(
        store.settings("gym").unwrap()[0].value,
        FieldValue::Text("wrong kind".into()),
        "the old value is kept"
    );
    let fields = store
        .fields_for(&id, "2026-10-12".parse().unwrap())
        .unwrap();
    assert_eq!(fields[0].plan[0].value, rows_of(&["squat", "lunge"]));
    let lines = db.host().logs().lines("gym");
    assert!(
        lines.iter().any(|l| l.message.contains("not applied")),
        "{lines:?}"
    );
    // The version is recorded: the plugin answered.
    assert_eq!(
        store.app_setting("upgraded:gym").unwrap().as_deref(),
        Some("1.0.0")
    );
}

#[test]
fn api_plugins_validator_that_fails_refuses_the_write_and_counts_in_health() {
    let tmp = tempfile::tempdir().unwrap();
    let db = gym_db::<GymV1>(&tmp, store());
    let mut store = db.lock_store();
    let error = assert_code(
        api::set_plugin_setting(
            &mut store,
            db.host(),
            db.clock(),
            "gym",
            "routines",
            rows_of(&["panic"]),
        ),
        ErrorCode::Internal,
    );
    assert!(
        error.message.contains("could not check"),
        "{}",
        error.message
    );
    assert!(
        error.message.contains("validator exploded"),
        "{}",
        error.message
    );
    assert!(
        store.settings("gym").unwrap().is_empty(),
        "nothing was stored"
    );
    let health = db.host().registry().health("gym").unwrap();
    assert_eq!(health.consecutive_failures(), 1, "{health:?}");
}
