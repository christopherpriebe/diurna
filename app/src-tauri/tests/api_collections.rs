//! The collection commands (`api_collections_*`): put, delete, move, undo,
//! `unique`, the plugin validator, `ref` checks on writes, and that the data
//! outlives an uninstall. The plugin is a native test plugin, "gd".

mod common;

use common::*;
use diurna_app::api::dto::FieldSlotDto;
use diurna_app::api::{self, ErrorCode};
use diurna_app::commands::Db;
use diurna_sdk::prelude::*;
use diurna_sdk::{Entry, Stored};

const LEVELS: &str = "gd/levels";

/// Owns `gd/levels` (name, an optional unique level id, a difficulty, at most
/// three entries), keeps references to it in a setting, a rows setting and a
/// plan field, validates names, and plans a practice of the first level.
struct Gd;

impl Plugin for Gd {
    const HOOKS: &'static [Hook] = &[Hook::Plan, Hook::Check, Hook::Validate, Hook::Upgrade];

    fn describe() -> Info {
        let mut levels = CollectionDef::new("levels", "Levels", "name")
            .field("name", Kind::text())
            .field("level_id", Kind::number().min(1.0))
            .field("difficulty", Kind::choice(["easy", "hard"]))
            .field("similar", Kind::reference("gd/levels"))
            .unique(["level_id"]);
        levels.max_entries = 3;
        Info::new("gd", "Geometry Dash", "0.1.0")
            .collection(levels)
            .item_type(ItemType::new("practice", "Practice", "#c92a2a").field(
                "level",
                Kind::reference("gd/levels"),
                Phase::Plan,
            ))
            .setting(FieldDef::setting("current", Kind::reference("gd/levels")))
            .setting(FieldDef::setting(
                "runs",
                Kind::rows().column(ColumnDef::new("level", CellKind::reference("gd/levels"))),
            ))
    }

    fn validate(owner: &Owner, field: &Field) -> Vec<Problem> {
        match (owner, &field.value) {
            (Owner::Collection(_), FieldValue::Text(t))
                if field.key == "name" && t.starts_with("bad") =>
            {
                vec![Problem::new("Names can't start with bad.")]
            }
            _ => Vec::new(),
        }
    }

    /// The earlier version kept the current level as the entry's key in text.
    fn upgrade(values: &[Stored]) -> Vec<Option<FieldValue>> {
        values
            .iter()
            .map(|s| match (&s.value, s.key.as_str()) {
                (FieldValue::Text(key), "current") => Some(FieldValue::Ref(key.clone())),
                (FieldValue::Text(key), "runs") => Some(rows_of(&[key])),
                _ => None,
            })
            .collect()
    }

    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let first = ctx
            .collections
            .iter()
            .flat_map(|c| &c.entries)
            .map(|e| e.key.clone())
            .next();
        Ok(first
            .map(|key| {
                vec![Proposal::new(
                    "p1",
                    "gd/practice",
                    "Practice",
                    ctx.today,
                    Span::new(1080, 1140),
                    "go",
                )
                .field("level", FieldValue::Ref(key))]
            })
            .unwrap_or_default())
    }
}

fn gd_db() -> Db {
    let db = db();
    register_native::<Gd>(&db);
    db
}

fn text(key: &str, v: &str) -> Field {
    Field::new(key, FieldValue::Text(v.into()))
}

fn level(name: &str, id: Option<f64>) -> Vec<Field> {
    let mut fields = vec![text("name", name)];
    if let Some(id) = id {
        fields.push(Field::new("level_id", FieldValue::Number(id)));
    }
    fields
}

fn put(db: &Db, name: &str, id: Option<f64>) -> Entry {
    api::put_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        LEVELS,
        None,
        level(name, id),
    )
    .unwrap()
}

fn names(db: &Db) -> Vec<String> {
    api::list_collection_entries(&db.lock_store(), db.host(), LEVELS)
        .unwrap()
        .into_iter()
        .map(|e| match &e.fields[0].value {
            FieldValue::Text(t) => t.clone(),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn invalid_with<T: std::fmt::Debug>(r: Result<T, api::ApiError>) -> api::ApiError {
    assert_code(r, ErrorCode::Invalid)
}

#[test]
fn api_collections_put_edit_delete_move_list() {
    let db = gd_db();
    let a = put(&db, "Bloodbath", Some(10565740.0));
    let b = put(&db, "Sonic Wave", None);
    assert_ne!(a.key, b.key);
    assert_eq!(names(&db), ["Bloodbath", "Sonic Wave"]);

    // An edit by key keeps the place.
    let edited = api::put_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        LEVELS,
        Some(&a.key),
        level("Bloodbath II", Some(10565740.0)),
    )
    .unwrap();
    assert_eq!(edited.key, a.key);
    assert_eq!(names(&db), ["Bloodbath II", "Sonic Wave"]);

    api::move_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        LEVELS,
        &b.key,
        0,
    )
    .unwrap();
    assert_eq!(names(&db), ["Sonic Wave", "Bloodbath II"]);
    api::delete_collection_entry(&mut db.lock_store(), db.host(), db.clock(), LEVELS, &b.key)
        .unwrap();
    assert_eq!(names(&db), ["Bloodbath II"]);
    assert_code(
        api::delete_collection_entry(&mut db.lock_store(), db.host(), db.clock(), LEVELS, &b.key),
        ErrorCode::NotFound,
    );
    assert_code(
        api::list_collection_entries(&db.lock_store(), db.host(), "gd/nope"),
        ErrorCode::NotFound,
    );
    assert_code(
        api::move_collection_entry(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            LEVELS,
            "nope",
            0,
        ),
        ErrorCode::NotFound,
    );
}

#[test]
fn api_collections_each_change_is_one_undo_step() {
    let db = gd_db();
    let a = put(&db, "A", None);
    put(&db, "B", None);
    api::move_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        LEVELS,
        &a.key,
        1,
    )
    .unwrap();
    api::delete_collection_entry(&mut db.lock_store(), db.host(), db.clock(), LEVELS, &a.key)
        .unwrap();
    assert_eq!(names(&db), ["B"]);

    let undo = |db: &Db| api::undo(&mut db.lock_store()).unwrap().unwrap().label;
    assert_eq!(undo(&db), "Delete entry");
    assert_eq!(names(&db), ["B", "A"]);
    assert_eq!(undo(&db), "Move entry");
    assert_eq!(names(&db), ["A", "B"]);
    assert_eq!(undo(&db), "Add entry");
    assert_eq!(names(&db), ["A"]);
}

#[test]
fn api_collections_fields_are_checked_against_the_declaration() {
    let db = gd_db();
    let put_fields = |fields: Vec<Field>| {
        api::put_collection_entry(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            LEVELS,
            None,
            fields,
        )
    };
    // An undeclared field, a wrong kind and an option that is not declared.
    let err = invalid_with(put_fields(vec![text("name", "A"), text("colour", "red")]));
    assert_eq!(err.problems[0].field.as_deref(), Some("colour"));
    let err = invalid_with(put_fields(vec![
        text("name", "A"),
        Field::new("level_id", FieldValue::Text("x".into())),
    ]));
    assert_eq!(err.problems[0].field.as_deref(), Some("level_id"));
    let err = invalid_with(put_fields(vec![
        text("name", "A"),
        Field::new("difficulty", FieldValue::Choice("insane".into())),
    ]));
    assert_eq!(err.problems[0].field.as_deref(), Some("difficulty"));
    // The title is needed and not blank.
    let err = invalid_with(put_fields(vec![Field::new(
        "level_id",
        FieldValue::Number(1.0),
    )]));
    assert_eq!(err.problems[0].field.as_deref(), Some("name"));
    assert_eq!(err.problems[0].message, "Required.");
    invalid_with(put_fields(vec![text("name", "   ")]));
    assert!(names(&db).is_empty());
}

#[test]
fn api_collections_unique_refused() {
    let db = gd_db();
    let a = put(&db, "A", Some(7.0));
    let err = invalid_with(api::put_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        LEVELS,
        None,
        level("Other", Some(7.0)),
    ));
    assert_eq!(err.problems.len(), 1);
    assert_eq!(err.problems[0].field.as_deref(), Some("level_id"));
    assert!(err.problems[0].message.contains("already has"), "{err:?}");
    // The entry itself may keep its id.
    api::put_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        LEVELS,
        Some(&a.key),
        level("A2", Some(7.0)),
    )
    .unwrap();
    assert_eq!(names(&db), ["A2"]);
}

#[test]
fn api_collections_max_entries_refused() {
    let db = gd_db();
    for n in ["A", "B", "C"] {
        put(&db, n, None);
    }
    let err = invalid_with(api::put_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        LEVELS,
        None,
        level("D", None),
    ));
    assert!(err.message.contains("full"), "{}", err.message);
}

#[test]
fn api_collections_validator_problems_are_structured() {
    let db = gd_db();
    let err = invalid_with(api::put_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        LEVELS,
        None,
        level("bad name", None),
    ));
    assert_eq!(
        err.problems,
        [diurna_app::api::ProblemDto {
            row: None,
            column: None,
            field: Some("name".into()),
            message: "Names can't start with bad.".into()
        }]
    );
    assert!(names(&db).is_empty(), "nothing was written");
}

#[test]
fn api_collections_change_marks_the_owner_for_recompute() {
    let db = gd_db();
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    settle(&db);
    assert_eq!(db.host().next_due_ms(), None);
    put(&db, "A", None);
    assert!(
        db.host().next_due_ms().is_some(),
        "gd plans and checks again"
    );
    settle(&db);
    // Planning saw the entry: its practice is on offer.
    assert!(proposals(&db).iter().any(|p| p.plugin == "gd"));
}

#[test]
fn api_collections_refs_must_name_an_existing_entry_on_writes() {
    let db = gd_db();
    let a = put(&db, "A", None);
    let set = |value: FieldValue| {
        api::set_plugin_setting(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            "gd",
            "current",
            value,
        )
    };
    invalid_with(set(FieldValue::Ref("gone".into())));
    set(FieldValue::Ref(a.key.clone())).unwrap();

    // A cell of a rows value is marked where it is.
    let runs =
        |key: &str| FieldValue::Rows(vec![Row::new().cell("level", CellValue::Ref(key.into()))]);
    let err = invalid_with(api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "gd",
        "runs",
        runs("gone"),
    ));
    assert_eq!(
        (err.problems[0].row, err.problems[0].column.as_deref()),
        (Some(0), Some("level"))
    );
    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "gd",
        "runs",
        runs(&a.key),
    )
    .unwrap();

    // An item field.
    let item = api::create_item(
        &mut db.lock_store(),
        diurna_app::api::dto::NewItemDto {
            type_id: "gd/practice".into(),
            ..event("Practice", "2026-10-12", 600, 30)
        },
    )
    .unwrap();
    let write = |key: &str| {
        api::set_plugin_field(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            &FieldSlotDto {
                item_id: item.to_owned(),
                date: None,
                plugin: "gd".into(),
                key: "level".into(),
                phase: "plan".into(),
            },
            FieldValue::Ref(key.into()),
        )
    };
    invalid_with(write("gone"));
    write(&a.key).unwrap();
}

#[test]
fn api_collections_shape_and_ref_problems_come_in_one_round() {
    let db = gd_db();
    let mut fields = level("A", None);
    fields.push(text("colour", "red"));
    fields.push(Field::new("similar", FieldValue::Ref("gone".into())));
    let err = invalid_with(api::put_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        LEVELS,
        None,
        fields,
    ));
    let marked: Vec<_> = err.problems.iter().map(|p| p.field.as_deref()).collect();
    assert_eq!(marked, [Some("colour"), Some("similar")]);
    assert!(names(&db).is_empty());
}

#[test]
fn api_collections_a_deleted_entry_leaves_its_refs_in_place() {
    let db = gd_db();
    let a = put(&db, "A", None);
    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "gd",
        "current",
        FieldValue::Ref(a.key.clone()),
    )
    .unwrap();
    api::delete_collection_entry(&mut db.lock_store(), db.host(), db.clock(), LEVELS, &a.key)
        .unwrap();
    // Kept: the UI shows it as missing, and undo brings the entry back.
    let settings = api::plugin_settings(&db.lock_store(), db.host(), "gd").unwrap();
    assert_eq!(settings[0].value, FieldValue::Ref(a.key.clone()));
    api::undo(&mut db.lock_store()).unwrap().unwrap();
    assert_eq!(names(&db), ["A"]);
    // Once the entry is gone again, the value that holds the reference may
    // be written back as it is, but pointing it at another missing entry is refused.
    api::delete_collection_entry(&mut db.lock_store(), db.host(), db.clock(), LEVELS, &a.key)
        .unwrap();
    let set = |key: String| {
        api::set_plugin_setting(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            "gd",
            "current",
            FieldValue::Ref(key),
        )
    };
    set(a.key).unwrap();
    invalid_with(set("elsewhere".into()));
}

#[test]
fn api_collections_accepting_a_proposal_checks_its_refs() {
    let db = gd_db();
    put(&db, "A", None);
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    settle(&db);
    let offered = proposals(&db)
        .into_iter()
        .find(|p| p.plugin == "gd")
        .unwrap();
    // The entry goes away before the proposal is accepted.
    let key = api::list_collection_entries(&db.lock_store(), db.host(), LEVELS).unwrap()[0]
        .key
        .clone();
    api::delete_collection_entry(&mut db.lock_store(), db.host(), db.clock(), LEVELS, &key)
        .unwrap();
    invalid_with(api::accept_proposal(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "gd",
        &offered.key,
        None,
    ));
}

#[test]
fn api_collections_survive_an_uninstall() {
    // The 0.2 sample built from the tree owns `sample/tags`.
    let Some(wasm) = diurna_wasm_build::build_plugin("sample", "diurna_sample_plugin.wasm") else {
        return;
    };
    let (db, _dir) = db_with_plugin_files(&[("sample.wasm", &wasm)]);
    let fields = vec![text("label", "alpha")];
    api::put_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "sample/tags",
        None,
        fields,
    )
    .unwrap();
    let plugin = api::list_plugins(db.host())
        .into_iter()
        .find(|p| p.id == "sample")
        .unwrap();
    assert_eq!(plugin.provides.collections[0].id, "sample/tags");

    api::uninstall_plugin(&mut db.lock_store(), db.host(), db.clock(), "sample").unwrap();
    // With the plugin gone its collection can't be listed or edited ...
    assert_code(
        api::list_collection_entries(&db.lock_store(), db.host(), "sample/tags"),
        ErrorCode::NotFound,
    );
    // ... but the rows are still in the store.
    let kept = db
        .lock_store()
        .list_collection_entries("sample/tags")
        .unwrap();
    assert_eq!(kept.len(), 1);
}

/// Reads `gd/levels` and keeps a reference to it in a setting.
struct Watcher;

impl Plugin for Watcher {
    const HOOKS: &'static [Hook] = &[Hook::Check];

    fn describe() -> Info {
        Info::new("watcher", "Watcher", "0.1.0")
            .reads("gd/levels")
            .setting(FieldDef::setting("pick", Kind::reference("gd/levels")))
    }
}

fn rows_of(keys: &[&str]) -> FieldValue {
    FieldValue::Rows(
        keys.iter()
            .map(|k| Row::new().cell("level", CellValue::Ref((*k).into())))
            .collect(),
    )
}

fn set_runs(db: &Db, value: FieldValue) -> Result<(), api::ApiError> {
    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "gd",
        "runs",
        value,
    )
}

#[test]
fn api_collections_a_dangling_ref_does_not_freeze_a_table() {
    let db = gd_db();
    let (a, b) = (put(&db, "A", None), put(&db, "B", None));
    set_runs(&db, rows_of(&[&a.key, &b.key])).unwrap();
    api::delete_collection_entry(&mut db.lock_store(), db.host(), db.clock(), LEVELS, &a.key)
        .unwrap();

    // Another row can be added and the others edited while row 0 dangles.
    set_runs(&db, rows_of(&[&a.key, &b.key, &b.key])).unwrap();
    // Changing the dangling cell to another missing key is refused, with its cell.
    let err = invalid_with(set_runs(&db, rows_of(&["elsewhere", &b.key])));
    assert_eq!(
        (err.problems[0].row, err.problems[0].column.as_deref()),
        (Some(0), Some("level"))
    );
    // So is a dangling ref in a table that had none.
    invalid_with(set_runs(&db, rows_of(&[&b.key, "elsewhere"])));
}

#[test]
fn api_collections_a_dangling_ref_does_not_freeze_an_entry() {
    let db = gd_db();
    let (a, b) = (put(&db, "A", None), put(&db, "B", None));
    let with_similar = |name: &str, similar: &str| {
        let mut fields = level(name, None);
        fields.push(Field::new("similar", FieldValue::Ref(similar.into())));
        fields
    };
    let edit = |fields: Vec<Field>| {
        api::put_collection_entry(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            LEVELS,
            Some(&b.key),
            fields,
        )
    };
    edit(with_similar("B", &a.key)).unwrap();
    api::delete_collection_entry(&mut db.lock_store(), db.host(), db.clock(), LEVELS, &a.key)
        .unwrap();
    // Another field of the entry can be edited while `similar` dangles.
    edit(with_similar("B renamed", &a.key)).unwrap();
    assert_eq!(names(&db), ["B renamed"]);
    // Pointing it at another missing entry is refused, under the field.
    let err = invalid_with(edit(with_similar("B renamed", "elsewhere")));
    assert_eq!(err.problems[0].field.as_deref(), Some("similar"));
}

#[test]
fn api_collections_put_with_an_unknown_key_is_not_found() {
    let db = gd_db();
    assert_code(
        api::put_collection_entry(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            LEVELS,
            Some("never-existed"),
            level("A", None),
        ),
        ErrorCode::NotFound,
    );
    assert!(names(&db).is_empty());
}

#[test]
fn api_collections_refs_into_an_uninstalled_owner_are_refused() {
    let db = gd_db();
    register_native::<Watcher>(&db);
    let (a, b) = (put(&db, "A", None), put(&db, "B", None));
    let set = |db: &Db, key: &str| {
        api::set_plugin_setting(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            "watcher",
            "pick",
            FieldValue::Ref(key.into()),
        )
    };
    set(&db, &b.key).unwrap();
    // The owner goes away; its entries stay in the store but can't be referred to.
    db.host().registry().unregister("gd").unwrap();
    assert_eq!(
        db.lock_store()
            .list_collection_entries(LEVELS)
            .unwrap()
            .len(),
        2
    );
    let err = invalid_with(set(&db, &a.key));
    assert!(err.message.contains("not available"), "{}", err.message);
}

#[test]
fn api_collections_upgrade_checks_refs_and_keeps_a_value_it_cannot_vouch_for() {
    let db = gd_db();
    let a = put(&db, "A", None);
    // Two old-format values (text), as an earlier version stored them.
    {
        let mut store = db.lock_store();
        store
            .set_setting("gd", "current", &FieldValue::Text(a.key.clone()))
            .unwrap();
        store
            .set_setting("gd", "runs", &FieldValue::Text("no-such-entry".into()))
            .unwrap();
    }
    let done = api::upgrade_plugin(&mut db.lock_store(), db.host(), db.clock(), "gd").unwrap();
    assert_eq!((done.found, done.rewritten), (2, 1));
    let settings = api::plugin_settings(&db.lock_store(), db.host(), "gd").unwrap();
    let value = |key: &str| {
        settings
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.clone())
    };
    assert_eq!(value("current"), Some(FieldValue::Ref(a.key)));
    // The answer with a missing entry was not written; the old value stays.
    assert_eq!(
        value("runs"),
        Some(FieldValue::Text("no-such-entry".into()))
    );
    let log = db.host().logs().lines("gd");
    assert!(
        log.iter()
            .any(|l| l.message.contains("no-such-entry") || l.message.contains("runs")),
        "{log:?}"
    );
}
