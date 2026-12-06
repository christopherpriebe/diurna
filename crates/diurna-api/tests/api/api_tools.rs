//! Search, undo and quick-add through the `api` module.

use crate::common::*;
use diurna_api::dto::SearchHitDto;
use diurna_api::Db;
use diurna_api::{self as api, Clock, ErrorCode};
use diurna_builtin::overhead;
use diurna_core::{Rule, Span};
use diurna_sdk::{Field, FieldValue, Segment};

#[test]
fn api_search_finds_items_notes_and_todos() {
    let mut s = store();
    let id = api::create_item(&mut s, event("Dentist", "2026-10-14", 840, 60)).unwrap();
    let series_id = api::create_item(
        &mut s,
        series("Dentist hygiene", "2026-10-05", Rule::Weekly, None),
    )
    .unwrap();
    api::set_note(&mut s, &id, None, "Ask about dental floss").unwrap();
    api::add_todo(&mut s, "Book dentist").unwrap();
    assert_ne!(series_id, id);

    let hits = api::search(&s, &clock(), "dent").unwrap();
    let items = hits
        .iter()
        .filter(|h| matches!(h, SearchHitDto::Item(_)))
        .count();
    let todos = hits
        .iter()
        .filter(|h| matches!(h, SearchHitDto::Todo(_)))
        .count();
    assert_eq!((items, todos), (2, 1));
    let json = serde_json::to_value(&hits).unwrap();
    assert!(json
        .as_array()
        .unwrap()
        .iter()
        .all(|h| h["type"] == "item" || h["type"] == "todo"));

    let note_hit = api::search(&s, &clock(), "floss").unwrap();
    match &note_hit[0] {
        SearchHitDto::Item(h) => {
            assert_eq!(h.item_id, id);
            assert!(h.note.as_ref().unwrap().text.contains("floss"));
        }
        other => panic!("expected an item hit, got {other:?}"),
    }
    assert!(api::search(&s, &clock(), "   ").unwrap().is_empty());
}

#[test]
fn api_search_marks_series_hits_upcoming_from_the_clock_today() {
    let mut s = store();
    api::create_item(&mut s, series("Standup", "2026-10-05", Rule::Weekly, None)).unwrap();
    let hits = api::search(&s, &clock(), "standup").unwrap();
    let json = serde_json::to_value(&hits).unwrap();
    // Series hits carry the rule and whether the shown date is upcoming.
    assert_eq!(json[0]["kind"]["type"], "series");
    assert_eq!(json[0]["kind"]["rule"], "weekly");
    assert_eq!(json[0]["kind"]["upcoming"], true);
    // 2026-10-05 is a Monday; the next one after Sunday the 11th is the 12th.
    assert_eq!(json[0]["date"], "2026-10-12");
}

#[test]
fn api_undo_end_to_end() {
    let mut s = store();
    assert_eq!(api::next_undo_label(&s).unwrap(), None);
    assert_eq!(api::undo(&mut s).unwrap(), None);

    let id = api::create_item(&mut s, event("Run", "2026-10-11", 420, 45)).unwrap();
    api::update_item(&mut s, &id, rename("Long run")).unwrap();
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Edit item")
    );

    let undone = api::undo(&mut s).unwrap().unwrap();
    assert_eq!(undone.label, "Edit item");
    assert_eq!(api::get_item(&s, &id).unwrap().unwrap().title, "Run");

    api::delete_item(&mut s, &id).unwrap();
    assert!(api::get_item(&s, &id).unwrap().is_none());
    assert_eq!(api::undo(&mut s).unwrap().unwrap().label, "Delete item");
    assert!(api::get_item(&s, &id).unwrap().is_some());
    assert_eq!(api::undo(&mut s).unwrap().unwrap().label, "Add item");
    assert!(api::get_item(&s, &id).unwrap().is_none());
}

/// The id of the newest undo step, as the store reports it.
fn newest_step(s: &diurna_store::Store) -> Option<i64> {
    s.next_undo().unwrap().map(|step| step.id)
}

#[test]
fn api_a_change_reports_the_undo_step_it_recorded() {
    let db = db();
    let mut s = db.lock_store();
    let added = api::add_task_line(&mut s, &clock(), "Buy milk", None, None).unwrap();
    assert_eq!(added.undo_step, newest_step(&s));
    assert!(added.undo_step.is_some());

    let id = api::create_item(&mut s, event("Lunch", "2026-10-11", 720, 60)).unwrap();
    let changed = api::set_item_type(
        &mut s,
        db.host(),
        db.clock(),
        &id,
        "2026-10-11",
        "this",
        "core/block",
    )
    .unwrap();
    assert_eq!(changed.undo_step, newest_step(&s));
    assert_ne!(changed.undo_step, added.undo_step);
    // The step it reports is the one that undoes it.
    let step = changed.undo_step.unwrap();
    api::undo_step(&mut s, step).unwrap();
    assert_eq!(
        api::get_item(&s, &id).unwrap().unwrap().type_id,
        "core/event"
    );
}

#[test]
fn api_recorded_edit_and_delete_report_the_step_that_undoes_them() {
    let mut s = store();
    let id = api::create_item(&mut s, event("Lunch", "2026-10-11", 720, 60)).unwrap();
    let edited = api::edit_occurrence(
        &mut s,
        &id,
        "2026-10-11",
        "this",
        rename("Late lunch"),
        None,
    )
    .unwrap();
    assert_eq!(edited.item_id, id);
    assert_eq!(edited.undo_step, newest_step(&s));
    api::undo_step(&mut s, edited.undo_step.unwrap()).unwrap();
    assert_eq!(api::get_item(&s, &id).unwrap().unwrap().title, "Lunch");

    let deleted = api::delete_item(&mut s, &id).unwrap();
    assert_eq!(deleted.undo_step, newest_step(&s));
    assert!(api::get_item(&s, &id).unwrap().is_none());
    api::undo_step(&mut s, deleted.undo_step.unwrap()).unwrap();
    assert!(api::get_item(&s, &id).unwrap().is_some());
}

#[test]
fn api_a_change_that_records_no_step_reports_none_even_with_older_steps() {
    let db = db();
    let mut s = db.lock_store();
    let id = api::create_item(&mut s, event("Lunch", "2026-10-11", 720, 60)).unwrap();
    let older = newest_step(&s);
    assert!(
        older.is_some(),
        "an older step is there to be mistaken for the change's"
    );
    // The item has this type already: nothing is changed and no step is recorded.
    let same = api::set_item_type(
        &mut s,
        db.host(),
        db.clock(),
        &id,
        "2026-10-11",
        "this",
        "core/event",
    )
    .unwrap();
    assert_eq!(same.undo_step, None);
    assert_eq!(newest_step(&s), older);
    // Nothing fits: no todo is linked and no step recorded.
    let applied = api::apply_fill(&mut s, db.clock(), Vec::new()).unwrap();
    assert_eq!(applied.undo_step, None);
}

#[test]
fn api_undo_step_reverts_only_the_step_that_is_still_the_newest() {
    let mut s = store();
    let id = api::create_item(&mut s, event("Run", "2026-10-11", 420, 45)).unwrap();
    api::update_item(&mut s, &id, rename("Long run")).unwrap();
    let edited = s.next_undo().unwrap().unwrap();
    api::update_item(&mut s, &id, rename("Longer run")).unwrap();

    // A later change came first: refused, with its own code, and nothing changes.
    let err = assert_code(api::undo_step(&mut s, edited.id), ErrorCode::UndoSuperseded);
    assert!(err.message.contains("later change"), "{err:?}");
    assert_eq!(api::get_item(&s, &id).unwrap().unwrap().title, "Longer run");

    let newest = s.next_undo().unwrap().unwrap();
    let undone = api::undo_step(&mut s, newest.id).unwrap();
    assert_eq!((undone.id, undone.label.as_str()), (newest.id, "Edit item"));
    assert_eq!(api::get_item(&s, &id).unwrap().unwrap().title, "Long run");

    // With the history empty there is nothing for a step to be.
    api::undo(&mut s).unwrap().unwrap();
    api::undo(&mut s).unwrap().unwrap();
    assert_code(api::undo_step(&mut s, newest.id), ErrorCode::UndoSuperseded);
}

#[test]
fn api_undo_failure_is_reported_as_undo_failed() {
    let mut s = store();
    let todo = api::add_todo(&mut s, "gone").unwrap();
    api::delete_todo(&mut s, &todo).unwrap();
    s.conn()
        .execute(
            "INSERT INTO todos (id, text) VALUES (?1, 'squatter')",
            [&todo],
        )
        .unwrap();
    assert_code(api::undo(&mut s), ErrorCode::UndoFailed);
}

#[test]
fn api_parse_readings_use_the_clock_for_today_and_rounded_up_now() {
    let db = db();
    let s = db.lock_store();
    // Sunday 2026-10-11 10:20:30 local: now_min rounds up to 621, so with no
    // time in the line the item lands on the next full hour, 11:00.
    let readings = api::parse_readings(&s, db.host(), &clock(), "standup", "2026-10-11").unwrap();
    assert_eq!(readings[0].title, "Standup");
    assert_eq!(readings[0].date, "2026-10-11");
    assert_eq!(readings[0].start_min, 660);
    assert_eq!(readings[0].dur_min, 60);
    assert_eq!(readings[0].type_id, "core/event");
    assert_eq!(readings[0].preset, None);

    // A weekday name is relative to the clock's today (Sunday): Tuesday is the 13th.
    let tue = api::parse_readings(&s, db.host(), &clock(), "gym tue 6pm 1h", "2026-10-11").unwrap();
    assert_eq!(tue[0].date, "2026-10-13");
    assert_eq!((tue[0].start_min, tue[0].dur_min), (1080, 60));

    // Not today: the default start is 9:00 and the selected date is used.
    let other = api::parse_readings(&s, db.host(), &clock(), "review", "2026-10-20").unwrap();
    assert_eq!(
        (other[0].date.as_str(), other[0].start_min),
        ("2026-10-20", 540)
    );

    assert!(
        api::parse_readings(&s, db.host(), &clock(), "   ", "2026-10-11")
            .unwrap()
            .is_empty()
    );
    assert_eq!(clock().now_min().unwrap(), 621);
}

#[test]
fn api_quick_add_end_to_end() {
    let db = db();
    let mut s = db.lock_store();
    let readings = api::parse_readings(
        &s,
        db.host(),
        &clock(),
        "gym tue 6pm 1h daily",
        "2026-10-11",
    )
    .unwrap();
    let reading = readings[0].clone();
    assert_eq!(reading.recur.as_deref(), Some("daily"));

    let id = api::quick_add(&mut s, db.host(), &clock(), reading)
        .unwrap()
        .id;
    let item = api::get_item(&s, &id).unwrap().unwrap();
    assert_eq!(
        (item.title.as_str(), item.start_min, item.dur_min),
        ("Gym", 1080, 60)
    );
    assert!(api::plugin_fields(&s, &id, None).unwrap().is_empty());

    let day = on(&s, "2026-10-14");
    assert_eq!(day.len(), 1);
    assert_eq!(day[0].item_id, id);
    assert_eq!(day[0].planned, Span::new(1080, 1140));

    // And it is one undo step.
    assert_eq!(api::undo(&mut s).unwrap().unwrap().label, "Add item");
    assert!(api::get_item(&s, &id).unwrap().is_none());
}

#[test]
fn api_quick_add_until_ends_the_series() {
    let db = db();
    let mut s = db.lock_store();
    let reading = api::parse_readings(
        &s,
        db.host(),
        &clock(),
        "standup weekdays 9am until 2026-10-21",
        "2026-10-12",
    )
    .unwrap()
    .remove(0);
    assert_eq!(reading.until.as_deref(), Some("2026-10-21"));
    assert_eq!(reading.title, "Standup");

    let id = api::quick_add(&mut s, db.host(), &clock(), reading)
        .unwrap()
        .id;
    let item = api::get_item(&s, &id).unwrap().unwrap();
    assert_eq!(
        item.date.to_string(),
        "2026-10-12",
        "the start is not moved"
    );
    assert_eq!(
        item.until.map(|u| u.to_string()).as_deref(),
        Some("2026-10-21")
    );
    // The last Wednesday shows it; the Thursday after does not.
    assert_eq!(on(&s, "2026-10-21").len(), 1);
    assert!(on(&s, "2026-10-22").is_empty());
}

#[test]
fn api_quick_add_one_off_shows_on_its_day() {
    let db = db();
    let mut s = db.lock_store();
    let reading = api::parse_readings(&s, db.host(), &clock(), "/sleep", "2026-10-11")
        .unwrap()
        .remove(0);
    let id = api::quick_add(&mut s, db.host(), &clock(), reading)
        .unwrap()
        .id;
    let day = api::occurrences(&s, "2026-10-11", "2026-10-11").unwrap();
    assert_eq!(day.len(), 1);
    assert_eq!(
        (day[0].item_id.as_str(), day[0].type_id.as_str()),
        (id.as_str(), "core-sleep/night")
    );
    assert_eq!(day[0].planned, Span::new(1380, 1860));
}

// --- overhead presets ------------------------------------------------------

/// The rows of the presets of these tests: `gym` and `commute`.
fn presets_value() -> FieldValue {
    let segment = |label: &str, minutes| Segment::new(label, minutes);
    FieldValue::Rows(overhead::presets_to_rows(&[
        overhead::Preset::new(
            "gym",
            vec![segment("Pack bag", 10)],
            vec![segment("Shower", 15), segment("Commute", 20)],
        ),
        overhead::Preset::new("commute", vec![segment("Commute", 25)], vec![]),
    ]))
}

/// A db whose `core-overhead/presets` setting holds [`presets_value`], settled so
/// that nothing is pending.
fn db_with_presets() -> Db {
    let (db, _) = ready();
    {
        let mut s = db.lock_store();
        api::set_plugin_setting(
            &mut s,
            db.host(),
            &clock(),
            OVERHEAD,
            "presets",
            presets_value(),
        )
        .unwrap();
    }
    settle(&db);
    db
}

fn plan_of(s: &diurna_store::Store, id: &str, day: Option<&str>) -> Vec<Field> {
    api::plugin_fields(s, id, day)
        .unwrap()
        .into_iter()
        .find(|d| d.plugin == OVERHEAD)
        .map(|d| d.plan)
        .unwrap_or_default()
}

#[test]
fn api_tools_parse_readings_reports_known_preset() {
    let db = db_with_presets();
    let s = db.lock_store();
    let preset = |line: &str| {
        api::parse_readings(&s, db.host(), &clock(), line, "2026-10-11").unwrap()[0]
            .preset
            .clone()
    };
    assert_eq!(preset("run +gym 6pm").as_deref(), Some("gym"));
    // Case-insensitive, spelled as stored.
    assert_eq!(preset("run +GYM 6pm").as_deref(), Some("gym"));
    assert_eq!(preset("commute 6pm").as_deref(), Some("commute"));
    // Unknown names are not presets (the token stays in the title).
    assert_eq!(preset("run +nope 6pm"), None);
    assert_eq!(preset("run 6pm"), None);
}

#[test]
fn api_tools_parse_readings_without_presets_or_with_a_broken_setting() {
    let db = db();
    let mut s = db.lock_store();
    assert_eq!(
        api::parse_readings(&s, db.host(), &clock(), "gym 6pm", "2026-10-11").unwrap()[0].preset,
        None
    );
    // A setting that is not rows reads as no presets.
    s.set_setting(OVERHEAD, "presets", &FieldValue::Text("not json".into()))
        .unwrap();
    assert_eq!(
        api::parse_readings(&s, db.host(), &clock(), "gym 6pm", "2026-10-11").unwrap()[0].preset,
        None
    );
    // Quick-adding a reading that names a preset that is gone just adds the item.
    let mut reading = api::parse_readings(&s, db.host(), &clock(), "gym 6pm", "2026-10-11")
        .unwrap()
        .remove(0);
    reading.preset = Some("gym".into());
    let id = api::quick_add(&mut s, db.host(), &clock(), reading)
        .unwrap()
        .id;
    assert!(plan_of(&s, &id, None).is_empty());
    // Nothing in the app rewrites presets from a reading: the unreadable text is still there.
    assert_eq!(
        s.settings(OVERHEAD).unwrap(),
        [Field::new("presets", FieldValue::Text("not json".into()))]
    );
}

#[test]
fn api_tools_quick_add_plus_token_applies_preset() {
    let db = db_with_presets();
    let mut s = db.lock_store();
    let reading = api::parse_readings(&s, db.host(), &clock(), "run +gym 6pm 1h", "2026-10-11")
        .unwrap()
        .remove(0);
    assert_eq!(reading.title, "Run");
    let id = api::quick_add(&mut s, db.host(), &clock(), reading)
        .unwrap()
        .id;

    let plan = plan_of(&s, &id, Some("2026-10-11"));
    assert!(plan.contains(&Field::new("before", segments(&[("Pack bag", 10)]))));
    assert!(plan.contains(&Field::new(
        "after",
        segments(&[("Shower", 15), ("Commute", 20)])
    )));
    assert_eq!(plan.len(), 2);
    drop(s);
    assert!(db.host().next_due_ms().is_some(), "the change was reported");
}

#[test]
fn api_tools_quick_add_title_matching_preset_applies_it() {
    let db = db_with_presets();
    let mut s = db.lock_store();
    // A preset with only a `before` writes only that field. A repeating item
    // gets series-level values.
    let reading = api::parse_readings(&s, db.host(), &clock(), "commute 6pm daily", "2026-10-11")
        .unwrap()
        .remove(0);
    assert_eq!(reading.preset.as_deref(), Some("commute"));
    let id = api::quick_add(&mut s, db.host(), &clock(), reading)
        .unwrap()
        .id;
    assert_eq!(
        plan_of(&s, &id, None),
        [Field::new("before", segments(&[("Commute", 25)]))]
    );
}

#[test]
fn api_tools_quick_add_preset_is_one_undo_step() {
    let db = db_with_presets();
    let mut s = db.lock_store();
    let before = api::next_undo_label(&s).unwrap();
    let reading = api::parse_readings(&s, db.host(), &clock(), "run +gym 6pm", "2026-10-11")
        .unwrap()
        .remove(0);
    let id = api::quick_add(&mut s, db.host(), &clock(), reading)
        .unwrap()
        .id;
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Add item")
    );

    assert_eq!(plan_of(&s, &id, Some("2026-10-11")).len(), 2);

    assert_eq!(api::undo(&mut s).unwrap().unwrap().label, "Add item");
    assert!(api::get_item(&s, &id).unwrap().is_none());
    assert!(api::plugin_fields(&s, &id, Some("2026-10-11"))
        .unwrap()
        .is_empty());
    assert_eq!(api::next_undo_label(&s).unwrap(), before);
}

#[test]
fn api_tools_cached_preset_names_follow_settings_and_undo() {
    let db = db();
    let preset = |line: &str| {
        db.parse_readings(line, "2026-10-11").unwrap()[0]
            .preset
            .clone()
    };
    let set_presets = |value: FieldValue| {
        db.changing(|s, c, _| {
            api::set_plugin_setting(s, db.host(), c, OVERHEAD, "presets", value.clone())
        })
        .unwrap();
    };
    // Warm from the store at start (empty), then follow a settings write.
    assert_eq!(preset("gym 6pm"), None);
    set_presets(presets_value());
    assert_eq!(preset("gym 6pm").as_deref(), Some("gym"));

    // Undo reverts the setting (if settings are undoable) and reports
    // "anything may have changed", like the `undo` command: the cache must
    // agree with the store afterwards, whichever way that went.
    let undone = db
        .changing(|s, _, touch| {
            let undone = api::undo(s)?;
            touch.everything();
            Ok(undone)
        })
        .unwrap();
    let stored = {
        let s = db.lock_store();
        api::parse_readings(&s, db.host(), &clock(), "gym 6pm", "2026-10-11").unwrap()
    };
    assert!(undone.is_some(), "the settings write is an undo step");
    assert_eq!(
        stored[0].preset, None,
        "the store has the old presets again"
    );
    assert_eq!(
        preset("gym 6pm"),
        None,
        "the cache was refreshed by the undo report"
    );

    // A write that bypasses the setting command, then the "everything" report.
    db.changing(|s, _, touch| {
        s.set_setting(OVERHEAD, "presets", &presets_value())
            .unwrap();
        touch.everything();
        Ok(())
    })
    .unwrap();
    assert_eq!(preset("gym 6pm").as_deref(), Some("gym"));

    // A cold cache (a settings change that could not refresh it) is filled
    // from the store on the next parse.
    db.host().forget_preset_names();
    assert!(db.host().preset_names().is_none());
    assert_eq!(preset("gym 6pm").as_deref(), Some("gym"));
    assert!(db.host().preset_names().is_some());
}

/// The `core` plan fields of an item for `day`.
fn core_plan(s: &diurna_store::Store, id: &str, day: Option<&str>) -> Vec<Field> {
    api::plugin_fields(s, id, day)
        .unwrap()
        .into_iter()
        .find(|d| d.plugin == "core")
        .map(|d| d.plan)
        .unwrap_or_default()
}

#[test]
fn api_tools_quick_add_plus_todos_opens_block() {
    let db = db_with_presets();
    let mut s = db.lock_store();
    let before = api::next_undo_label(&s).unwrap();
    let reading = api::parse_readings(
        &s,
        db.host(),
        &clock(),
        "/block Work fri +todos +gym",
        "2026-10-11",
    )
    .unwrap()
    .remove(0);
    assert!(reading.open);
    assert_eq!(reading.title, "Work");
    let id = api::quick_add(&mut s, db.host(), &clock(), reading)
        .unwrap()
        .id;

    // Open for the one-off, together with the preset's overhead.
    assert_eq!(
        core_plan(&s, &id, Some("2026-10-16")),
        [Field::new("open", FieldValue::Flag(true))]
    );
    assert_eq!(plan_of(&s, &id, Some("2026-10-16")).len(), 2);

    // One undo step removes the block with all its values.
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Add item")
    );
    assert_eq!(api::undo(&mut s).unwrap().unwrap().label, "Add item");
    assert!(api::get_item(&s, &id).unwrap().is_none());
    assert!(api::plugin_fields(&s, &id, Some("2026-10-16"))
        .unwrap()
        .is_empty());
    assert_eq!(api::next_undo_label(&s).unwrap(), before);
    drop(s);

    // A repeating block is open for the whole series.
    let mut s = db.lock_store();
    let reading = api::parse_readings(
        &s,
        db.host(),
        &clock(),
        "/block Work mon weekly +todos",
        "2026-10-11",
    )
    .unwrap()
    .remove(0);
    let id = api::quick_add(&mut s, db.host(), &clock(), reading)
        .unwrap()
        .id;
    assert_eq!(
        core_plan(&s, &id, None),
        [Field::new("open", FieldValue::Flag(true))]
    );
}

#[test]
fn api_tools_quick_add_plus_todos_off_a_block() {
    let db = db_with_presets();
    let mut s = db.lock_store();
    // Ignored with a warning when the line is not a block.
    let readings =
        api::parse_readings(&s, db.host(), &clock(), "gym fri +todos", "2026-10-11").unwrap();
    assert!(!readings[0].open);
    assert_eq!(readings[0].warnings.len(), 1);
    let id = api::quick_add(&mut s, db.host(), &clock(), readings[0].clone())
        .unwrap()
        .id;
    assert!(core_plan(&s, &id, Some("2026-10-16")).is_empty());

    // A reading that asks for it on another type is refused, and nothing is
    // created: the last undo step is still the earlier add.
    let label = api::next_undo_label(&s).unwrap();
    let mut forged = readings[0].clone();
    forged.open = true;
    let err = api::quick_add(&mut s, db.host(), &clock(), forged).unwrap_err();
    assert_eq!(err.code, ErrorCode::Invalid);
    assert_eq!(api::next_undo_label(&s).unwrap(), label);
}

// --- slash commands --------------------------------------------------------

#[test]
fn api_tools_slash_sleep_reads_and_files_a_night() {
    let db = db();
    // Wednesday the 14th, 2 a.m.: the night that began on the evening of the 13th.
    let readings = db.parse_readings("/sleep 2am 10am", "2026-10-14").unwrap();
    let night = &readings[0];
    assert_eq!(night.type_id, "core-sleep/night");
    assert_eq!(night.plugin, None, "a typed time is the core's reading");
    assert_eq!(night.title, "Sleep");
    assert_eq!(
        (night.date.as_str(), night.start_min, night.dur_min),
        ("2026-10-13", 1560, 480),
        "filed under the night before, past midnight"
    );

    let mut s = db.lock_store();
    let id = api::quick_add(&mut s, db.host(), &clock(), night.clone())
        .unwrap()
        .id;
    let item = api::get_item(&s, &id).unwrap().unwrap();
    assert_eq!(item.type_id, "core-sleep/night");
    assert_eq!(
        (item.date.to_string().as_str(), item.start_min),
        ("2026-10-13", 1560)
    );
    let day = on(&s, "2026-10-13");
    assert_eq!(day[0].planned, Span::new(1560, 2040));
}

#[test]
fn api_tools_slash_sleep_without_time_starts_at_bedtime() {
    let db = db();
    // The defaults: 23:00 for 8 h, from the plugin.
    let readings = db.parse_readings("/sleep", "2026-10-11").unwrap();
    assert_eq!(readings[0].plugin.as_deref(), Some("core-sleep"));
    assert_eq!((readings[0].start_min, readings[0].dur_min), (1380, 480));
    // The core's own reading follows it.
    assert_eq!(readings[1].plugin, None);

    // The user's bedtime and target.
    {
        let mut s = db.lock_store();
        let set = |s: &mut diurna_store::Store, key: &str, value: FieldValue| {
            api::set_plugin_setting(s, db.host(), &clock(), SLEEP, key, value).unwrap();
        };
        set(&mut s, "bedtime", FieldValue::Time(22 * 60 + 30));
        set(&mut s, "target", FieldValue::Duration(7 * 3600));
    }
    let readings = db.parse_readings("/sleep", "2026-10-11").unwrap();
    assert_eq!((readings[0].start_min, readings[0].dur_min), (1350, 420));
    assert_eq!(
        readings[0].summary.as_deref(),
        Some("Bedtime 10:30pm, 7h target")
    );

    // Adding it makes a night at the bedtime (the plugin owns the reading).
    let mut s = db.lock_store();
    let id = api::quick_add(&mut s, db.host(), &clock(), readings[0].clone())
        .unwrap()
        .id;
    let day = on(&s, "2026-10-11");
    assert_eq!(
        (day[0].item_id.as_str(), day[0].planned),
        (id.as_str(), Span::new(1350, 1770))
    );
    drop(s);

    // A typed time is the core's reading, and the plugin adds nothing.
    let typed = db.parse_readings("/sleep 1am", "2026-10-11").unwrap();
    assert!(typed.iter().all(|r| r.plugin.is_none()), "{typed:?}");
    assert_eq!(
        (typed[0].date.as_str(), typed[0].start_min),
        ("2026-10-10", 1500)
    );
}

#[test]
fn api_tools_plain_sleep_line_is_an_event() {
    let db = db();
    for line in ["sleep 11pm 7am", "Sleep", "Sleep 11pm"] {
        let readings = db.parse_readings(line, "2026-10-11").unwrap();
        assert!(readings.iter().all(|r| r.plugin.is_none()), "{line}");
        assert_eq!(readings[0].type_id, "core/event", "{line}");
        assert_eq!(readings[0].title, "Sleep", "{line}");
    }
    let readings = db
        .parse_readings("sleep 11:30pm 7am", "2026-10-11")
        .unwrap();
    assert_eq!((readings[0].start_min, readings[0].dur_min), (1410, 450));
    // The words of the other kinds are plain text too.
    for line in ["block Work", "task Work", "event Work"] {
        let readings = db.parse_readings(line, "2026-10-11").unwrap();
        assert_eq!(readings[0].type_id, "core/event", "{line}");
        assert!(!readings[0].open, "{line}");
    }
    assert_eq!(
        db.parse_readings("block Work", "2026-10-11").unwrap()[0].title,
        "Block Work"
    );
}

#[test]
fn api_tools_slash_todo_adds_a_task_line() {
    let db = db();
    // Sunday the 11th: "fri" is the 16th.
    let readings = db
        .parse_readings("/todo Draft report due fri !high 45m", "2026-10-11")
        .unwrap();
    assert_eq!(readings.len(), 1);
    let reading = &readings[0];
    assert_eq!(reading.type_id, "");
    assert_eq!(reading.plugin, None);
    let todo = reading.todo.clone().expect("a todo reading");
    assert_eq!(todo.text, "Draft report");
    assert_eq!(todo.due.as_deref(), Some("2026-10-16"));
    assert_eq!(todo.priority.as_deref(), Some("high"));
    assert_eq!(todo.estimate_min, Some(45));
    assert!(reading.warnings.is_empty());

    let mut s = db.lock_store();
    let before = api::list_todos(&s).unwrap().len();
    let id = api::quick_add(&mut s, db.host(), &clock(), reading.clone())
        .unwrap()
        .id;
    let todos = api::list_todos(&s).unwrap();
    assert_eq!(todos.len(), before + 1);
    let added = todos.iter().find(|t| t.id == id).expect("the new todo");
    assert_eq!(added.text, "Draft report");
    assert_eq!(
        added.due.map(|d| d.to_string()).as_deref(),
        Some("2026-10-16")
    );
    assert_eq!(
        (added.priority.as_deref(), added.estimate_min),
        (Some("high"), Some(45))
    );
    assert!(added.link.is_none() && added.parent_id.is_none());
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Add todo")
    );
    drop(s);
    assert!(
        on(&db.lock_store(), "2026-10-11").is_empty(),
        "no item was made"
    );

    // The words a task line cannot use come back as warnings, at the preview and the add.
    let readings = db
        .parse_readings("/todo Pay rent due 13/45 !high !low", "2026-10-11")
        .unwrap();
    assert_eq!(readings[0].warnings.len(), 2, "{:?}", readings[0].warnings);
    let mut s = db.lock_store();
    let added = api::quick_add(&mut s, db.host(), &clock(), readings[0].clone()).unwrap();
    assert_eq!(added.warnings, readings[0].warnings);

    // Nothing to add until there are words; the todo needs a text.
    drop(s);
    assert!(db.parse_readings("/todo", "2026-10-11").unwrap().is_empty());
    assert!(db
        .parse_readings("/todo due fri", "2026-10-11")
        .unwrap()
        .is_empty());
}

#[test]
fn api_tools_unknown_slash_adds_event_with_warning() {
    let db = db();
    let readings = db.parse_readings("/slep 11pm 7am", "2026-10-11").unwrap();
    assert_eq!(readings[0].type_id, "core/event");
    assert_eq!(readings[0].title, "/slep");
    assert_eq!(
        readings[0].warnings,
        ["No command /slep; added as an event"]
    );
    assert!(readings
        .iter()
        .all(|r| r.plugin.is_none() && !r.warnings.is_empty()));
    let mut s = db.lock_store();
    let id = api::quick_add(&mut s, db.host(), &clock(), readings[0].clone())
        .unwrap()
        .id;
    assert_eq!(api::get_item(&s, &id).unwrap().unwrap().title, "/slep");

    // Reserved for later, so unknown for now.
    drop(s);
    let readings = db.parse_readings("/go tomorrow", "2026-10-11").unwrap();
    assert_eq!(readings[0].warnings, ["No command /go; added as an event"]);

    // A command later in the line is a title word, with a hint.
    let readings = db.parse_readings("call /sleep 6pm", "2026-10-11").unwrap();
    assert_eq!(readings[0].type_id, "core/event");
    assert_eq!(readings[0].title, "Call /sleep");
    assert_eq!(readings[0].warnings, ["Put /sleep first to use it"]);
}

#[test]
fn api_tools_plus_todos_after_slash_block() {
    let db = db_with_presets();
    let readings = db
        .parse_readings("/block Work fri +todos +gym", "2026-10-11")
        .unwrap();
    let block = &readings[0];
    assert_eq!(block.type_id, "core/block");
    assert!(block.open && block.warnings.is_empty());
    assert_eq!(block.title, "Work");
    assert_eq!(block.preset.as_deref(), Some("gym"));
    assert_eq!(
        (block.start_min, block.dur_min),
        (540, 90),
        "the block's defaults"
    );
    // /task is /block.
    let task = db
        .parse_readings("/task Work fri +todos", "2026-10-11")
        .unwrap();
    assert!(task[0].open);

    let mut s = db.lock_store();
    let id = api::quick_add(&mut s, db.host(), &clock(), block.clone())
        .unwrap()
        .id;
    assert_eq!(
        core_plan(&s, &id, Some("2026-10-16")),
        [Field::new("open", FieldValue::Flag(true))]
    );
    drop(s);

    // On another type it is ignored, with the warning.
    let event = db
        .parse_readings("/event Work fri +todos", "2026-10-11")
        .unwrap();
    assert_eq!(event[0].type_id, "core/event");
    assert!(!event[0].open);
    assert_eq!(event[0].warnings.len(), 1);
}

#[test]
fn api_tools_slash_sleep_typed_length_is_kept() {
    let db = db();
    // The bedtime from the plugin, the length from the line.
    let readings = db.parse_readings("/sleep 6h", "2026-10-11").unwrap();
    assert_eq!(readings[0].plugin.as_deref(), Some("core-sleep"));
    assert_eq!((readings[0].start_min, readings[0].dur_min), (1380, 360));
    let readings = db
        .parse_readings("/sleep 1h30m rough", "2026-10-11")
        .unwrap();
    assert_eq!((readings[0].start_min, readings[0].dur_min), (1380, 90));
    assert_eq!(readings[0].title, "Rough");
    // A typed time is the core's reading, length included.
    let readings = db
        .parse_readings("/sleep 6h 11:30pm", "2026-10-11")
        .unwrap();
    assert!(readings.iter().all(|r| r.plugin.is_none()));
    assert_eq!((readings[0].start_min, readings[0].dur_min), (1410, 360));
}

#[test]
fn api_tools_slash_sleep_keeps_the_preset_on_enter() {
    let db = db_with_presets();
    let readings = db.parse_readings("/sleep +gym", "2026-10-11").unwrap();
    let night = &readings[0];
    assert_eq!(night.plugin.as_deref(), Some("core-sleep"));
    assert_eq!(night.preset.as_deref(), Some("gym"));
    let mut s = db.lock_store();
    let id = api::quick_add(&mut s, db.host(), &clock(), night.clone())
        .unwrap()
        .id;
    // Both plans are written, in one step: the night's own (none) and the preset's.
    assert_eq!(plan_of(&s, &id, Some("2026-10-11")).len(), 2);
    assert_eq!(
        api::get_item(&s, &id).unwrap().unwrap().type_id,
        "core-sleep/night"
    );
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Add item")
    );
}

#[test]
fn api_tools_plugin_reading_keeps_the_core_warnings() {
    let db = db();
    let readings = db
        .parse_readings("/sleep call /block", "2026-10-11")
        .unwrap();
    assert_eq!(readings[0].plugin.as_deref(), Some("core-sleep"));
    assert_eq!(readings[0].warnings, ["Put /block first to use it"]);
    assert_eq!(readings[1].warnings, readings[0].warnings);
    // And the flag that only a block can use.
    let readings = db.parse_readings("/sleep +todos", "2026-10-11").unwrap();
    assert_eq!(readings[0].plugin.as_deref(), Some("core-sleep"));
    assert_eq!(readings[0].warnings.len(), 1);
}

#[test]
fn api_tools_slash_todo_warns_about_item_modifiers_and_commands() {
    let db = db_with_presets();
    let readings = db
        .parse_readings("/todo Pack +todos +gym then /sleep", "2026-10-11")
        .unwrap();
    let todo = readings[0].todo.clone().unwrap();
    assert_eq!(todo.text, "Pack +todos +gym then /sleep", "the words stay");
    assert_eq!(readings[0].warnings.len(), 3, "{:?}", readings[0].warnings);
    assert!(readings[0].warnings.iter().any(|w| w.contains("+gym")));
    assert!(readings[0]
        .warnings
        .contains(&"Put /sleep first to use it".to_owned()));
    // A plain todo has none.
    let clean = db.parse_readings("/todo Pack +nope", "2026-10-11").unwrap();
    assert!(clean[0].warnings.is_empty());
}

#[test]
fn api_tools_quick_add_refuses_a_type_switched_off_after_the_preview() {
    let db = db();
    let readings = db.parse_readings("/sleep 11pm 7am", "2026-10-11").unwrap();
    assert_eq!(readings[0].type_id, "core-sleep/night");

    let mut s = db.lock_store();
    api::set_plugin_enabled(&mut s, db.host(), db.clock(), "core-sleep", false).unwrap();
    let err = api::quick_add(&mut s, db.host(), &clock(), readings[0].clone()).unwrap_err();
    assert_eq!(err.code, ErrorCode::Invalid);
    assert!(err.message.contains("core-sleep/night"), "{}", err.message);
    assert!(on(&s, "2026-10-11").is_empty(), "nothing was created");
}

/// The first reading of `line`. Parse before taking the store lock:
/// `Db::parse_readings` locks the store itself.
fn reading_of(db: &Db, line: &str) -> diurna_api::dto::QuickReadingDto {
    db.parse_readings(line, "2026-10-11").unwrap().remove(0)
}

#[test]
fn add_planned_adds_every_reading_in_one_step_labelled_add_items() {
    let db = db();
    let readings = [
        reading_of(&db, "gym tue 6pm 1h"),
        reading_of(&db, "call mon 9am"),
    ];
    let mut s = db.lock_store();
    let planned: Vec<_> = readings
        .into_iter()
        .map(|r| api::plan_quick_add(&s, db.host(), &clock(), r).unwrap())
        .collect();
    assert!(planned.iter().all(|p| !p.is_todo()));
    let before = newest_step(&s);

    let added = api::add_planned(&mut s, Some(db.host()), &clock(), planned).unwrap();

    assert_eq!(added.ids.len(), 2);
    assert_eq!(added.undo_step, newest_step(&s));
    assert_ne!(added.undo_step, before);
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Add items")
    );
    assert_eq!(on(&s, "2026-10-13").len(), 1);
    assert_eq!(on(&s, "2026-10-12").len(), 1);

    api::undo_step(&mut s, added.undo_step.unwrap()).unwrap();
    assert!(on(&s, "2026-10-13").is_empty());
    assert!(on(&s, "2026-10-12").is_empty());
}

#[test]
fn add_planned_mixes_a_todo_reading_and_an_item() {
    let db = db();
    let readings = [
        reading_of(&db, "gym tue 6pm 1h"),
        reading_of(&db, "/todo Pack bag !high"),
    ];
    let mut s = db.lock_store();
    let planned: Vec<_> = readings
        .into_iter()
        .map(|r| api::plan_quick_add(&s, db.host(), &clock(), r).unwrap())
        .collect();
    assert!(!planned[0].is_todo() && planned[1].is_todo());

    let added = api::add_planned(&mut s, Some(db.host()), &clock(), planned).unwrap();

    assert_eq!(added.ids.len(), 2);
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Add items and todos")
    );
    assert_eq!(on(&s, "2026-10-13").len(), 1);
    let todos = api::list_todos(&s).unwrap();
    assert_eq!(todos.len(), 1);
    assert_eq!(todos[0].id, added.ids[1]);
    assert_eq!(todos[0].text, "Pack bag");

    api::undo_step(&mut s, added.undo_step.unwrap()).unwrap();
    assert!(api::list_todos(&s).unwrap().is_empty());
    assert!(on(&s, "2026-10-13").is_empty());
}

#[test]
fn plan_quick_add_refuses_a_paused_type_without_writing() {
    let db = db();
    let reading = reading_of(&db, "/sleep 11pm");
    let mut s = db.lock_store();
    api::set_plugin_enabled(&mut s, db.host(), &clock(), "core-sleep", false).unwrap();
    let before = newest_step(&s);

    assert_code(
        api::plan_quick_add(&s, db.host(), &clock(), reading).map(|_| ()),
        ErrorCode::Invalid,
    );
    assert_eq!(newest_step(&s), before);
}

#[test]
fn plan_quick_add_refuses_an_empty_todo() {
    let db = db();
    let mut reading = reading_of(&db, "/todo Pack bag");
    reading.title = "  !high ".into();
    let s = db.lock_store();

    assert_code(
        api::plan_quick_add(&s, db.host(), &clock(), reading).map(|_| ()),
        ErrorCode::Invalid,
    );
    assert!(api::list_todos(&s).unwrap().is_empty());
}

#[test]
fn plan_quick_add_refuses_what_the_store_refuses_for_an_item() {
    let db = db();
    let mut too_long = reading_of(&db, "gym tue 6pm 1h");
    too_long.dur_min = 1500;
    let mut ends_before = reading_of(&db, "gym tue 6pm 1h");
    ends_before.recur = Some("weekly".into());
    ends_before.until = Some("2026-10-01".into());
    let s = db.lock_store();

    for reading in [too_long, ends_before] {
        assert_code(
            api::plan_quick_add(&s, db.host(), &clock(), reading).map(|_| ()),
            ErrorCode::Invalid,
        );
    }
}

#[test]
fn add_planned_labels_a_batch_of_only_todos_add_todos_and_tells_the_host_nothing() {
    let db = db();
    let readings = [
        reading_of(&db, "/todo Pack bag"),
        reading_of(&db, "/todo Call home"),
    ];
    settle(&db);
    let mut s = db.lock_store();
    let planned: Vec<_> = readings
        .into_iter()
        .map(|r| api::plan_quick_add(&s, db.host(), &clock(), r).unwrap())
        .collect();
    assert!(planned.iter().all(|p| p.is_todo()));

    let added = api::add_planned(&mut s, Some(db.host()), &clock(), planned).unwrap();

    assert_eq!(added.ids.len(), 2);
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Add todos")
    );
    drop(s);
    assert_eq!(db.host().next_due_ms(), None, "no item changed");
}

#[test]
fn add_planned_tells_the_host_when_a_batch_has_items() {
    let db = db_with_presets();
    let readings = [
        reading_of(&db, "run +gym 6pm 1h"),
        reading_of(&db, "/todo Pack bag"),
    ];
    settle(&db);
    assert_eq!(db.host().next_due_ms(), None);
    let mut s = db.lock_store();
    let planned: Vec<_> = readings
        .into_iter()
        .map(|r| api::plan_quick_add(&s, db.host(), &clock(), r).unwrap())
        .collect();

    api::add_planned(&mut s, Some(db.host()), &clock(), planned).unwrap();

    drop(s);
    assert!(db.host().next_due_ms().is_some(), "the change was reported");
}

#[test]
fn quick_add_still_records_add_item() {
    let db = db();
    let reading = reading_of(&db, "gym tue 6pm 1h");
    let mut s = db.lock_store();

    let added = api::quick_add(&mut s, db.host(), &clock(), reading).unwrap();

    assert_eq!(added.undo_step, newest_step(&s));
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Add item")
    );
}

#[test]
fn api_search_limit_is_200() {
    assert_eq!(api::SEARCH_LIMIT, 200);
}

#[test]
fn api_search_page_caps_the_hits_and_reports_the_total() {
    let mut s = store();
    for i in 0..230 {
        let date = format!("2026-11-{:02}", 1 + i % 28);
        api::create_item(&mut s, event(&format!("Cap {i}"), &date, 540, 30)).unwrap();
    }
    for i in 0..10 {
        api::add_todo(&mut s, &format!("Cap todo {i}")).unwrap();
    }
    let all = api::search(&s, &clock(), "cap").unwrap();
    assert_eq!(all.len(), 240);

    let page = api::search_page(&s, &clock(), "cap", api::SEARCH_LIMIT).unwrap();
    assert_eq!(page.total, 240);
    assert_eq!(page.hits.len(), 200);
    assert_eq!(page.hits[..], all[..200]);

    // The shape the app sends: `{ hits, total }`, hits tagged as before.
    let json = serde_json::to_value(&page).unwrap();
    assert_eq!(json["total"], 240);
    assert_eq!(json["hits"].as_array().unwrap().len(), 200);
    assert_eq!(json["hits"][0]["type"], "item");
}

#[test]
fn api_search_page_without_a_cut_has_every_hit_and_a_blank_query_none() {
    let mut s = store();
    api::add_todo(&mut s, "Book dentist").unwrap();
    let page = api::search_page(&s, &clock(), "dent", api::SEARCH_LIMIT).unwrap();
    assert_eq!((page.hits.len(), page.total), (1, 1));
    let blank = api::search_page(&s, &clock(), "   ", api::SEARCH_LIMIT).unwrap();
    assert!(blank.hits.is_empty());
    assert_eq!(blank.total, 0);
}
