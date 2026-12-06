//! Plugin commands (`preview_command`, `run_command`): the edits a plugin
//! returns are checked against the store, applied as one undo step labelled
//! with the command, and the plugin is asked again when the data changed since
//! the preview. The plugin is a native test plugin, "tagger".

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use crate::common::*;
use diurna_api::dto::{CommandTargetDto, NewItemDto};
use diurna_api::Db;
use diurna_api::{self as api, ErrorCode};
use diurna_host::Health;
use diurna_sdk::prelude::*;

const TAGS: &str = "tagger/tags";

/// How many times `prepare` ran.
static PREPARES: AtomicUsize = AtomicUsize::new(0);
/// Serialises the tests, which share the counter.
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Owns `tagger/tags` (unique labels, at most three), a `note` type with a
/// plan field `count`, a night type, and a `limit` setting. Commands:
///
/// - `add` (no target): a tag named after the number of tags, the setting
///   `limit` and a note, all in one command;
/// - `bump` (item): sets `count` on the item and logs its actual;
/// - `night` (day): creates a night starting at 02:00;
/// - `bad` (no target): edits another plugin's setting;
/// - `dup` (no target): puts the same label twice;
/// - `link` (no target): puts a tag under a key and a note whose `tag`
///   field refers to it; `dangling` refers to a key nobody put;
/// - `decline` (no target): refuses with a message.
struct Tagger;

impl Plugin for Tagger {
    const HOOKS: &'static [Hook] = &[Hook::Command, Hook::Check, Hook::Validate];

    fn describe() -> Info {
        Info::new("tagger", "Tagger", "0.1.0")
            .collection(
                CollectionDef::new("tags", "Tags", "label")
                    .field("label", Kind::text())
                    .unique(["label"])
                    .max_entries(3),
            )
            .item_type(
                ItemType::new("note", "Note", "#1c7ed6")
                    .field("count", Kind::number().range(0.0, 10.0), Phase::Plan)
                    .field("tag", Kind::reference(TAGS), Phase::Plan),
            )
            .item_type(ItemType::new("rest", "Rest", "#5f3dc4").layer(Layer::Background))
            .setting(FieldDef::setting("limit", Kind::number().range(0.0, 100.0)))
            .command(CommandDef::new("add", "Add tag"))
            .command(CommandDef::new("bump", "Bump").target(CommandTarget::Item))
            .command(CommandDef::new("night", "Add night").target(CommandTarget::Day))
            .command(CommandDef::new("bad", "Bad"))
            .command(CommandDef::new("dup", "Duplicate"))
            .command(CommandDef::new("link", "Link"))
            .command(CommandDef::new("dangling", "Dangling"))
            .command(CommandDef::new("decline", "Decline"))
            .command(CommandDef::new("badentry", "Bad entry"))
            .command(CommandDef::new("badset", "Bad setting"))
            .command(CommandDef::new("badfield", "Bad field").target(CommandTarget::Item))
            .command(CommandDef::new("badcreate", "Bad create"))
            .command(CommandDef::new("unlink", "Unlink"))
            .command(CommandDef::new("resend", "Resend").target(CommandTarget::Item))
            .command(CommandDef::new("repoint", "Repoint").target(CommandTarget::Item))
    }

    /// Refuses text starting with "bad" and the numbers 9 and 99.
    fn validate(_: &Owner, field: &Field) -> Vec<Problem> {
        match &field.value {
            FieldValue::Text(t) if t.starts_with("bad") => vec![Problem::new("No bad words.")],
            FieldValue::Number(n) if *n == 9.0 || *n == 99.0 => vec![Problem::new("Not 9.")],
            _ => Vec::new(),
        }
    }

    fn prepare(inv: &Invocation) -> Result<Prepared, String> {
        PREPARES.fetch_add(1, SeqCst);
        let tags = inv
            .ctx
            .collections
            .iter()
            .find(|c| c.id == TAGS)
            .map_or(0, |c| c.entries.len());
        let label = |text: &str| vec![Field::new("label", FieldValue::Text(text.into()))];
        let put = |key: Option<&str>, text: &str| {
            Edit::PutEntry(EntryPut {
                collection: TAGS.into(),
                key: key.map(Into::into),
                fields: label(text),
            })
        };
        let day = inv.ctx.today;
        match inv.command.as_str() {
            "add" => Ok(Prepared::new(format!("Add Tag {}", tags + 1))
                .detail("Also sets the limit and adds a note")
                .edit(put(None, &format!("Tag {}", tags + 1)))
                .edit(Edit::SetSetting(Field::new(
                    "limit",
                    FieldValue::Number((tags + 1) as f64),
                )))
                .edit(Edit::CreateItem(
                    Proposal::new("n", "tagger/note", "Note", day, Span::new(600, 630), "r")
                        .field("count", FieldValue::Number(1.0)),
                ))),
            "bump" => {
                let item = inv.item.as_ref().ok_or("Select an item first.")?;
                Ok(Prepared::new("Bump")
                    .edit(Edit::SetField(FieldEdit {
                        item_id: item.id.clone(),
                        phase: Phase::Plan,
                        field: Field::new("count", FieldValue::Number(7.0)),
                    }))
                    .edit(Edit::LogActual(ActualEdit {
                        item_id: item.id.clone(),
                        actual: Span::new(610, 650),
                    })))
            }
            "night" => Ok(
                Prepared::new("Add a night").edit(Edit::CreateItem(Proposal::new(
                    "night",
                    "tagger/rest",
                    "Night",
                    inv.day.unwrap_or(day),
                    Span::new(120, 480),
                    "r",
                ))),
            ),
            "bad" => Ok(Prepared::new("Bad").edit(Edit::SetSetting(Field::new(
                "bedtime",
                FieldValue::Time(60),
            )))),
            "dup" => Ok(Prepared::new("Dup")
                .edit(put(None, "same"))
                .edit(put(None, "same"))),
            "link" => {
                Ok(Prepared::new("Link")
                    .edit(put(Some("k1"), "linked"))
                    .edit(Edit::CreateItem(
                        Proposal::new("n", "tagger/note", "Note", day, Span::new(600, 630), "r")
                            .field("tag", FieldValue::Ref("k1".into())),
                    )))
            }
            "dangling" => Ok(Prepared::new("Dangling").edit(Edit::CreateItem(
                Proposal::new("n", "tagger/note", "Note", day, Span::new(600, 630), "r")
                    .field("tag", FieldValue::Ref("nope".into())),
            ))),
            "badentry" => Ok(Prepared::new("Bad entry")
                .edit(Edit::SetSetting(Field::new(
                    "limit",
                    FieldValue::Number(5.0),
                )))
                .edit(put(None, "bad one"))),
            "badset" => Ok(
                Prepared::new("Bad setting").edit(Edit::SetSetting(Field::new(
                    "limit",
                    FieldValue::Number(99.0),
                ))),
            ),
            "badfield" => {
                let item = inv.item.as_ref().ok_or("Select an item first.")?;
                Ok(Prepared::new("Bad field").edit(Edit::SetField(FieldEdit {
                    item_id: item.id.clone(),
                    phase: Phase::Plan,
                    field: Field::new("count", FieldValue::Number(9.0)),
                })))
            }
            "badcreate" => Ok(Prepared::new("Bad create").edit(Edit::CreateItem(
                Proposal::new("n", "tagger/note", "Note", day, Span::new(600, 630), "r")
                    .field("count", FieldValue::Number(9.0)),
            ))),
            "unlink" => Ok(Prepared::new("Unlink")
                .edit(Edit::DeleteEntry(EntryDelete {
                    collection: TAGS.into(),
                    key: "k1".into(),
                }))
                .edit(Edit::CreateItem(
                    Proposal::new("n", "tagger/note", "Note", day, Span::new(600, 630), "r")
                        .field("tag", FieldValue::Ref("k1".into())),
                ))),
            "resend" | "repoint" => {
                let item = inv.item.as_ref().ok_or("Select an item first.")?;
                let value = if inv.command == "repoint" {
                    FieldValue::Ref("zzz".into())
                } else {
                    item.data
                        .iter()
                        .flat_map(|d| &d.plan)
                        .find(|f| f.key == "tag")
                        .map(|f| f.value.clone())
                        .ok_or("The item has no tag.")?
                };
                Ok(Prepared::new("Retag").edit(Edit::SetField(FieldEdit {
                    item_id: item.id.clone(),
                    phase: Phase::Plan,
                    field: Field::new("tag", value),
                })))
            }
            _ => Err("Nothing to do.".into()),
        }
    }
}

fn tagger_db() -> Db {
    let db = db();
    register_native::<Tagger>(&db);
    db
}

fn tags(db: &Db) -> Vec<String> {
    api::list_collection_entries(&db.lock_store(), db.host(), TAGS)
        .unwrap()
        .into_iter()
        .map(|e| match &e.fields[0].value {
            FieldValue::Text(t) => t.clone(),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn preview(db: &Db, command: &str) -> Result<api::dto::CommandPreviewDto, api::ApiError> {
    api::preview_command(
        &db.lock_store(),
        db.host(),
        db.clock(),
        "tagger",
        command,
        None,
    )
}

fn run(db: &Db, command: &str, token: &str) -> Result<api::dto::CommandRunDto, api::ApiError> {
    api::run_command(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "tagger",
        command,
        None,
        token,
    )
}

fn notes(db: &Db, day: &str) -> usize {
    on(&db.lock_store(), day)
        .iter()
        .filter(|o| o.type_id == "tagger/note")
        .count()
}

#[test]
fn api_commands_preview_and_run() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();
    let commands = api::list_plugins(db.host())
        .into_iter()
        .find(|p| p.id == "tagger")
        .unwrap()
        .provides
        .commands;
    assert_eq!(commands[0].label, "Add tag");

    // A preview writes nothing and says what would happen.
    let seen = preview(&db, "add").unwrap();
    assert_eq!(seen.summary, "Add Tag 1");
    assert_eq!(seen.details, ["Also sets the limit and adds a note"]);
    assert_eq!(seen.edits, 3);
    assert!(tags(&db).is_empty());
    assert_eq!(notes(&db, "2026-10-11"), 0);

    // Run applies all of it.
    let done = run(&db, "add", &seen.token).unwrap();
    assert_eq!(
        (done.summary.as_str(), done.edits, done.rerun),
        ("Add Tag 1", 3, false)
    );
    assert_eq!(tags(&db), ["Tag 1"]);
    assert_eq!(notes(&db, "2026-10-11"), 1);
    let limit = api::plugin_settings(&db.lock_store(), db.host(), "tagger").unwrap();
    assert_eq!(limit, [Field::new("limit", FieldValue::Number(1.0))]);
    // The owner and the item types are recomputed.
    assert!(db.host().next_due_ms().is_some());

    // An item target: the plugin sets a field and logs an actual.
    let id = api::create_item(
        &mut db.lock_store(),
        NewItemDto {
            type_id: "tagger/note".into(),
            ..event("N", "2026-10-11", 600, 30)
        },
    )
    .unwrap();
    let target = || {
        Some(CommandTargetDto {
            item_id: Some(id.clone()),
            date: Some("2026-10-11".into()),
        })
    };
    let seen = api::preview_command(
        &db.lock_store(),
        db.host(),
        db.clock(),
        "tagger",
        "bump",
        target(),
    )
    .unwrap();
    api::run_command(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "tagger",
        "bump",
        target(),
        &seen.token,
    )
    .unwrap();
    let fields = api::plugin_fields(&db.lock_store(), &id, Some("2026-10-11")).unwrap();
    assert_eq!(fields[0].plan[0].value, FieldValue::Number(7.0));
    let actual = api::get_actual(&db.lock_store(), &id, "2026-10-11").unwrap();
    assert_eq!(actual.map(|a| (a.start, a.end)), Some((610, 650)));

    // Errors: unknown things, a target that does not fit, the plugin declining.
    let none = |command: &str| {
        api::preview_command(
            &db.lock_store(),
            db.host(),
            db.clock(),
            "tagger",
            command,
            None,
        )
    };
    assert_code(none("nope"), ErrorCode::NotFound);
    assert_code(none("bump"), ErrorCode::Invalid);
    assert_code(none("night"), ErrorCode::Invalid);
    let gone = Some(CommandTargetDto {
        item_id: Some("gone".into()),
        date: Some("2026-10-11".into()),
    });
    assert_code(
        api::preview_command(
            &db.lock_store(),
            db.host(),
            db.clock(),
            "tagger",
            "bump",
            gone,
        ),
        ErrorCode::NotFound,
    );
    assert_code(
        api::preview_command(
            &db.lock_store(),
            db.host(),
            db.clock(),
            "ghost",
            "add",
            None,
        ),
        ErrorCode::NotFound,
    );
    let declined = assert_code(none("decline"), ErrorCode::Invalid);
    assert_eq!(declined.message, "Nothing to do.");
    assert_eq!(
        api::list_plugins(db.host())
            .iter()
            .find(|p| p.id == "tagger")
            .unwrap()
            .health,
        api::dto::HealthDto::from(Health::Healthy),
        "declining is not a failure"
    );
}

#[test]
fn commands_apply_is_one_undo_step() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();
    let seen = preview(&db, "add").unwrap();
    run(&db, "add", &seen.token).unwrap();
    assert_eq!(tags(&db), ["Tag 1"]);
    assert_eq!(
        api::next_undo_label(&db.lock_store()).unwrap().as_deref(),
        Some("Add tag"),
        "the step is labelled with the command"
    );

    // One undo takes back the entry, the setting and the item.
    api::undo(&mut db.lock_store()).unwrap().unwrap();
    assert!(tags(&db).is_empty());
    assert_eq!(notes(&db, "2026-10-11"), 0);
    assert!(api::plugin_settings(&db.lock_store(), db.host(), "tagger")
        .unwrap()
        .is_empty());
    assert_eq!(api::next_undo_label(&db.lock_store()).unwrap(), None);
}

#[test]
fn commands_rerun_prepare_when_data_changed() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();
    PREPARES.store(0, SeqCst);

    // Unchanged data: the preview is applied without asking the plugin again.
    let seen = preview(&db, "add").unwrap();
    assert_eq!(PREPARES.load(SeqCst), 1);
    let done = run(&db, "add", &seen.token).unwrap();
    assert!(!done.rerun);
    assert_eq!(PREPARES.load(SeqCst), 1, "no second prepare");
    assert_eq!(tags(&db), ["Tag 1"]);

    // Changed data: another entry arrives after the preview.
    let seen = preview(&db, "add").unwrap();
    assert_eq!(seen.summary, "Add Tag 2");
    assert_eq!(PREPARES.load(SeqCst), 2);
    api::put_collection_entry(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        TAGS,
        None,
        vec![Field::new("label", FieldValue::Text("mine".into()))],
    )
    .unwrap();
    let done = run(&db, "add", &seen.token).unwrap();
    assert!(done.rerun, "the data changed since the preview");
    assert_eq!(PREPARES.load(SeqCst), 3, "prepare ran again");
    assert_eq!(
        done.summary, "Add Tag 3",
        "what was applied is the new answer"
    );
    assert_eq!(tags(&db), ["Tag 1", "mine", "Tag 3"]);

    // A token from nowhere also prepares again.
    assert!(run(&db, "dup", "garbage").is_err());
    let before = PREPARES.load(SeqCst);
    let _ = run(&db, "decline", "garbage");
    assert_eq!(PREPARES.load(SeqCst), before + 1);
}

/// A write by another process (the command line) after a preview makes the
/// run ask the plugin again (D106): the store connection's own change counter
/// does not see it, SQLite's `data_version` does.
#[test]
fn commands_rerun_prepare_when_another_process_wrote_since_the_preview() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    let db = Db::new(diurna_store::Store::open(&path).unwrap(), Box::new(clock())).unwrap();
    register_native::<Tagger>(&db);
    PREPARES.store(0, SeqCst);

    let seen = preview(&db, "add").unwrap();
    assert_eq!(PREPARES.load(SeqCst), 1);
    diurna_store::Store::open(&path)
        .unwrap()
        .add_todo("From the command line")
        .unwrap();

    let done = run(&db, "add", &seen.token).unwrap();
    assert!(done.rerun, "another process wrote since the preview");
    assert_eq!(PREPARES.load(SeqCst), 2, "prepare ran again");
    assert_eq!(tags(&db), ["Tag 1"]);

    // With nothing written in between, the preview is applied as it was.
    let seen = preview(&db, "add").unwrap();
    let done = run(&db, "add", &seen.token).unwrap();
    assert!(!done.rerun);
}

#[test]
fn commands_an_undo_changes_the_token() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();
    let first = preview(&db, "add").unwrap();
    run(&db, "add", &first.token).unwrap();
    let after = preview(&db, "add").unwrap();
    api::undo(&mut db.lock_store()).unwrap();
    let undone = preview(&db, "add").unwrap();
    assert_ne!(after.token, undone.token);
}

#[test]
fn commands_edits_the_store_or_the_checks_refuse_leave_nothing_behind() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();

    // Outside the namespace: the plugin's fault, counted in its health.
    let err = assert_code(preview(&db, "bad"), ErrorCode::Internal);
    assert!(err.message.contains("bedtime"), "{}", err.message);
    let health = api::list_plugins(db.host())
        .into_iter()
        .find(|p| p.id == "tagger")
        .unwrap()
        .health;
    assert_ne!(health, api::dto::HealthDto::from(Health::Healthy));

    // The same label twice: the store refuses inside the transaction.
    let db = tagger_db();
    let err = assert_code(run(&db, "dup", "x"), ErrorCode::Invalid);
    assert!(
        err.message.starts_with("edit 2:"),
        "the edit is named: {}",
        err.message
    );
    assert!(
        err.message.contains("label") || err.message.contains("Label"),
        "{}",
        err.message
    );
    assert!(tags(&db).is_empty(), "the first put was rolled back");
    assert_eq!(api::next_undo_label(&db.lock_store()).unwrap(), None);

    // A ref to an entry an earlier edit of the same command puts is fine; one
    // to an entry nobody has is refused, naming the edit.
    run(&db, "link", "x").unwrap();
    assert_eq!(tags(&db), ["linked"]);
    let err = assert_code(run(&db, "dangling", "x"), ErrorCode::Invalid);
    assert!(err.message.starts_with("edit 1:"), "{}", err.message);
    assert_eq!(notes(&db, "2026-10-11"), 1, "only the linked note exists");
}

#[test]
fn commands_a_created_night_is_filed_under_the_night_before() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();
    let day = || {
        Some(CommandTargetDto {
            item_id: None,
            date: Some("2026-10-13".into()),
        })
    };
    let seen = api::preview_command(
        &db.lock_store(),
        db.host(),
        db.clock(),
        "tagger",
        "night",
        day(),
    )
    .unwrap();
    api::run_command(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "tagger",
        "night",
        day(),
        &seen.token,
    )
    .unwrap();
    // 02:00 on the 13th belongs to the night of the 12th (D52).
    let night: Vec<_> = on(&db.lock_store(), "2026-10-12")
        .into_iter()
        .filter(|o| o.type_id == "tagger/rest")
        .collect();
    assert_eq!(night.len(), 1);
    assert_eq!(night[0].planned.start, 120 + 1440);
}

/// The settings stored by the plugin.
fn stored_settings(db: &Db) -> Vec<Field> {
    api::plugin_settings(&db.lock_store(), db.host(), "tagger").unwrap()
}

#[test]
fn commands_the_plugins_validator_refuses_the_whole_command() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();

    // An entry (the setting before it must not stay), a setting, a field and a new item.
    let err = assert_code(run(&db, "badentry", "x"), ErrorCode::Invalid);
    assert!(err.message.starts_with("edit 2:"), "{}", err.message);
    assert!(tags(&db).is_empty());
    assert!(
        stored_settings(&db).is_empty(),
        "the first edit was not written"
    );
    assert_code(preview(&db, "badentry"), ErrorCode::Invalid);
    assert_code(run(&db, "badset", "x"), ErrorCode::Invalid);
    assert!(stored_settings(&db).is_empty());
    assert_code(run(&db, "badcreate", "x"), ErrorCode::Invalid);
    assert_eq!(notes(&db, "2026-10-11"), 0);

    let id = api::create_item(
        &mut db.lock_store(),
        NewItemDto {
            type_id: "tagger/note".into(),
            ..event("N", "2026-10-11", 600, 30)
        },
    )
    .unwrap();
    let target = Some(CommandTargetDto {
        item_id: Some(id.clone()),
        date: Some("2026-10-11".into()),
    });
    let result = api::run_command(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "tagger",
        "badfield",
        target,
        "x",
    );
    assert_code(result, ErrorCode::Invalid);
    assert!(
        api::plugin_fields(&db.lock_store(), &id, Some("2026-10-11"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn commands_references_follow_the_entries_of_the_same_command_and_d54() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();
    run(&db, "link", "x").unwrap();
    let note = on(&db.lock_store(), "2026-10-11")
        .into_iter()
        .find(|o| o.type_id == "tagger/note")
        .unwrap()
        .item_id;
    let target = || {
        Some(CommandTargetDto {
            item_id: Some(note.clone()),
            date: Some("2026-10-11".into()),
        })
    };
    let run_on = |db: &Db, command: &str| {
        api::run_command(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            "tagger",
            command,
            target(),
            "x",
        )
    };

    // Deleting an entry and then referring to it, in one command, is refused.
    let err = assert_code(run(&db, "unlink", "x"), ErrorCode::Invalid);
    assert!(err.message.starts_with("edit 2:"), "{}", err.message);
    assert_eq!(tags(&db), ["linked"], "the delete was rolled back with it");

    // D54: once the entry is gone, re-sending the unchanged reference is accepted; a new one is not.
    api::delete_collection_entry(&mut db.lock_store(), db.host(), db.clock(), TAGS, "k1").unwrap();
    run_on(&db, "resend").unwrap();
    assert_code(run_on(&db, "repoint"), ErrorCode::Invalid);
}

#[test]
fn commands_token_changes_when_a_plugin_is_switched_off() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();
    let seen = preview(&db, "add").unwrap();
    api::set_plugin_enabled(&mut db.lock_store(), db.host(), db.clock(), "tagger", false).unwrap();
    // The kept preview is of a plugin that is off now: it must not be applied.
    assert_code(run(&db, "add", &seen.token), ErrorCode::Invalid);
    assert!(tags(&db).is_empty());
}

#[test]
fn commands_token_changes_when_a_plugin_is_re_enabled_without_any_store_write() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();
    PREPARES.store(0, SeqCst);
    let seen = preview(&db, "add").unwrap();
    // Nothing is written to the store, but the set of running plugins changed.
    api::re_enable_plugin(&mut db.lock_store(), db.host(), db.clock(), "tagger").unwrap();
    let done = run(&db, "add", &seen.token).unwrap();
    assert!(done.rerun, "the plugin set changed since the preview");
    assert_eq!(PREPARES.load(SeqCst), 2);
}

#[test]
fn commands_token_changes_when_the_plugins_recompute() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();
    PREPARES.store(0, SeqCst);
    let seen = preview(&db, "add").unwrap();
    db.host().mark_all(0);
    db.recompute_pending(true)
        .unwrap()
        .expect("a recompute ran");
    let done = run(&db, "add", &seen.token).unwrap();
    assert!(done.rerun, "plugin output changed since the preview");
    assert_eq!(PREPARES.load(SeqCst), 2);
}

#[test]
fn commands_only_the_last_eight_previews_are_kept() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let db = tagger_db();
    let day = |n: u32| {
        Some(CommandTargetDto {
            item_id: None,
            date: Some(format!("2026-10-{n:02}")),
        })
    };
    let preview_on = |n: u32| {
        api::preview_command(
            &db.lock_store(),
            db.host(),
            db.clock(),
            "tagger",
            "night",
            day(n),
        )
        .unwrap()
    };
    let run_on = |n: u32, token: &str| {
        api::run_command(
            &mut db.lock_store(),
            db.host(),
            db.clock(),
            "tagger",
            "night",
            day(n),
            token,
        )
        .unwrap()
    };
    let tokens: Vec<_> = (1..=9).map(|n| preview_on(n).token).collect();
    PREPARES.store(0, SeqCst);
    // The newest is still held: applied as previewed, no second prepare.
    assert!(!run_on(9, &tokens[8]).rerun);
    assert_eq!(PREPARES.load(SeqCst), 0);
    // That run changed the data; preview nine again and run the first.
    let tokens: Vec<_> = (1..=9).map(|n| preview_on(n).token).collect();
    PREPARES.store(0, SeqCst);
    let evicted = run_on(1, &tokens[0]);
    assert!(
        evicted.rerun,
        "the first preview was dropped, the plugin is asked again"
    );
    assert_eq!(PREPARES.load(SeqCst), 1);
}
