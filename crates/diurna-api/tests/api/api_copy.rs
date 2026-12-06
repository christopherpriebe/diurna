//! Copying a day or a week as one undo step (D96): `api::copy_days`.

use crate::common::*;
use diurna_api::Db;
use diurna_api::{self as api, ApiError, ErrorCode};
use diurna_core::{Date, Rule};
use diurna_sdk::{FieldValue, Phase};
use diurna_store::{NewItem, Store};

const NIGHT: &str = "core-sleep/night";

fn d(s: &str) -> Date {
    Date::parse(s).expect("test date")
}

/// Adds a one-off event and returns its id.
fn add(db: &Db, title: &str, date: &str, start: i32, dur: i32) -> String {
    api::create_item(&mut db.lock_store(), event(title, date, start, dur)).unwrap()
}

fn copy(db: &Db, from: &str, to: &str, days: u32) -> Result<api::dto::CopiedDto, ApiError> {
    api::copy_days(&mut db.lock_store(), db.host(), db.clock(), from, to, days)
}

/// `(title, start, duration)` of what starts on `day`, in order.
fn plan_of(db: &Db, day: &str) -> Vec<(String, i32, i32)> {
    on(&db.lock_store(), day)
        .into_iter()
        .map(|o| (o.title, o.planned.start, o.planned.end - o.planned.start))
        .collect()
}

fn steps(store: &Store) -> i64 {
    store
        .conn()
        .query_row("SELECT COUNT(*) FROM undo_steps", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn copy_day_copies_one_off_items_with_their_plan_values() {
    let db = db();
    let run = add(&db, "Run", "2026-10-12", 420, 45);
    add(&db, "Standup", "2026-10-12", 540, 15);
    let chain = segments(&[("Drive", 15)]);
    db.lock_store()
        .set_field(
            &run,
            Some(d("2026-10-12")),
            OVERHEAD,
            "before",
            Phase::Plan,
            &chain,
        )
        .unwrap();

    let done = copy(&db, "2026-10-12", "2026-10-14", 1).unwrap();

    assert_eq!(done.copied, 2);
    assert_eq!(
        plan_of(&db, "2026-10-14"),
        [("Run".into(), 420, 45), ("Standup".into(), 540, 15)]
    );
    let store = db.lock_store();
    let copied = on(&store, "2026-10-14").remove(0);
    assert!(!copied.recurring);
    assert_ne!(copied.item_id, run);
    let data = store.fields_for(&copied.item_id, d("2026-10-14")).unwrap();
    assert_eq!(data[0].plan[0].value, chain);
    // The source day is untouched.
    assert_eq!(on(&store, "2026-10-12").len(), 2);
}

#[test]
fn copy_day_leaves_out_series_nights_actuals_timers_notes_and_todo_links() {
    let db = db();
    let clock = clock();
    let source = add(&db, "Essay", "2026-10-12", 600, 60);
    {
        let mut store = db.lock_store();
        api::create_item(&mut store, series("Gym", "2026-10-05", Rule::Weekly, None)).unwrap();
        let mut night = event("Sleep", "2026-10-12", 1380, 420);
        night.type_id = NIGHT.into();
        api::create_item(&mut store, night).unwrap();
        api::set_actual(&mut store, &source, "2026-10-12", 610, 700).unwrap();
        api::set_note(&mut store, &source, None, "Chapter two").unwrap();
        let todo = store.add_todo("Outline").unwrap();
        store.link_todo(&todo, &source, d("2026-10-12")).unwrap();
        api::start_timer(&mut store, &clock, &source, "2026-10-12").unwrap();
    }

    let done = copy(&db, "2026-10-12", "2026-10-13", 1).unwrap();

    assert_eq!(done.copied, 1);
    assert_eq!(plan_of(&db, "2026-10-13"), [("Essay".into(), 600, 60)]);
    let store = db.lock_store();
    let copied = on(&store, "2026-10-13").remove(0);
    assert!(copied.actual.is_none());
    assert_eq!(api::get_note(&store, &copied.item_id, None).unwrap(), None);
    let item = api::get_item(&store, &copied.item_id).unwrap().unwrap();
    assert!(item.running.is_none());
    let linked: i64 = store
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM todos WHERE block_id = ?1",
            [&copied.item_id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(linked, 0);
}

#[test]
fn copy_day_copies_a_detached_occurrence_but_not_the_series() {
    let db = db();
    let gym = api::create_item(
        &mut db.lock_store(),
        series("Gym", "2026-10-05", Rule::Weekly, None),
    )
    .unwrap();
    edit_occ(
        &mut db.lock_store(),
        &gym,
        "2026-10-12",
        "this",
        rename("Gym (light)"),
    )
    .unwrap();

    let done = copy(&db, "2026-10-12", "2026-10-14", 1).unwrap();

    assert_eq!(done.copied, 1);
    assert_eq!(
        plan_of(&db, "2026-10-14"),
        [("Gym (light)".into(), 1080, 60)]
    );
    // It is a plain one-off, not another detached copy of the series.
    let copied = on(&db.lock_store(), "2026-10-14").remove(0);
    assert!(copied.detached_from.is_none());
}

#[test]
fn copy_day_skips_items_of_a_type_no_plugin_provides() {
    let db = db();
    add(&db, "Run", "2026-10-12", 420, 45);
    db.lock_store()
        .create_item(&NewItem::one_off(
            "ghost/thing",
            "Ghost",
            d("2026-10-12"),
            480,
            30,
        ))
        .unwrap();

    let done = copy(&db, "2026-10-12", "2026-10-13", 1).unwrap();

    assert_eq!(done.copied, 1);
    assert_eq!(plan_of(&db, "2026-10-13"), [("Run".into(), 420, 45)]);
}

#[test]
fn copy_day_refuses_until_the_plugins_folder_has_loaded() {
    // Items of a WASM plugin's type and plan values of its fields would be
    // dropped by a copy made before the plugin is registered (D97), so the
    // copy waits instead of returning a smaller count.
    let tmp = tempfile::tempdir().unwrap();
    let db = Db::with_plugins_dir(store(), Box::new(clock()), tmp.path().join("plugins")).unwrap();
    add(&db, "Run", "2026-10-12", 420, 45);

    let err = assert_code(copy(&db, "2026-10-12", "2026-10-13", 1), ErrorCode::Invalid);
    assert!(err.message.contains("still loading"), "{}", err.message);
    assert!(plan_of(&db, "2026-10-13").is_empty());
    assert_eq!(steps(&db.lock_store()), 1, "only the item's creation");

    db.load_plugins_folder();
    assert_eq!(copy(&db, "2026-10-12", "2026-10-13", 1).unwrap().copied, 1);
}

#[test]
fn copy_day_works_at_once_without_a_plugins_folder() {
    let db = db();
    add(&db, "Run", "2026-10-12", 420, 45);
    assert_eq!(copy(&db, "2026-10-12", "2026-10-13", 1).unwrap().copied, 1);
}

#[test]
fn copy_day_moves_an_early_morning_item_with_its_filed_day() {
    let db = db();
    // 1:30am on the 13th, filed under the 12th (D52).
    add(&db, "Night shift handover", "2026-10-12", 1530, 30);

    let done = copy(&db, "2026-10-12", "2026-10-19", 1).unwrap();

    assert_eq!(done.copied, 1);
    assert_eq!(
        plan_of(&db, "2026-10-19"),
        [("Night shift handover".into(), 1530, 30)]
    );
    assert!(plan_of(&db, "2026-10-20").is_empty());
}

#[test]
fn copy_day_does_not_take_last_nights_tail_as_the_days_own_item() {
    let db = db();
    // Starts the 11th at 11pm and runs into the 12th: it belongs to the 11th.
    add(&db, "Late call", "2026-10-11", 1380, 120);

    let done = copy(&db, "2026-10-12", "2026-10-13", 1).unwrap();

    assert_eq!(done.copied, 0);
    assert!(plan_of(&db, "2026-10-13").is_empty());
}

#[test]
fn copy_week_keeps_each_items_weekday_in_the_target_week() {
    let db = db();
    add(&db, "Mon", "2026-10-12", 540, 30);
    add(&db, "Wed", "2026-10-14", 600, 30);
    add(&db, "Sun", "2026-10-18", 660, 30);
    add(&db, "Next Monday", "2026-10-19", 480, 30);

    // Any day of each week names it: Wednesday to Friday of the week after.
    let done = copy(&db, "2026-10-14", "2026-10-23", 7).unwrap();

    assert_eq!(done.copied, 3);
    assert_eq!(plan_of(&db, "2026-10-19").len(), 2); // its own item and the copy of Monday
    assert_eq!(plan_of(&db, "2026-10-21"), [("Wed".into(), 600, 30)]);
    assert_eq!(plan_of(&db, "2026-10-25"), [("Sun".into(), 660, 30)]);
    assert_eq!(
        api::next_undo_label(&db.lock_store()).unwrap().as_deref(),
        Some("Copy week")
    );
}

#[test]
fn a_copy_is_one_undo_step_that_the_result_names() {
    let db = db();
    add(&db, "A", "2026-10-12", 540, 30);
    add(&db, "B", "2026-10-13", 540, 30);
    add(&db, "C", "2026-10-15", 540, 30);
    let before = steps(&db.lock_store());

    let done = copy(&db, "2026-10-12", "2026-10-19", 7).unwrap();

    assert_eq!(done.copied, 3);
    let mut store = db.lock_store();
    assert_eq!(steps(&store), before + 1);
    assert_eq!(store.next_undo().unwrap().map(|s| s.id), done.undo_step);
    api::undo_step(&mut store, done.undo_step.expect("a step")).unwrap();
    for day in ["2026-10-19", "2026-10-20", "2026-10-22"] {
        assert!(on(&store, day).is_empty(), "{day}");
    }
    assert_eq!(on(&store, "2026-10-12").len(), 1);
}

#[test]
fn copying_nothing_changes_nothing_and_records_no_step() {
    let db = db();
    add(&db, "Elsewhere", "2026-10-15", 540, 30);
    let before = steps(&db.lock_store());

    let done = copy(&db, "2026-10-12", "2026-10-14", 1).unwrap();

    assert_eq!((done.copied, done.undo_step), (0, None));
    assert_eq!(steps(&db.lock_store()), before);
}

#[test]
fn a_refused_item_copies_nothing_and_the_error_names_it() {
    let db = db();
    add(&db, "Fine", "2026-10-12", 480, 30);
    let bad = add(&db, "Odd one", "2026-10-12", 540, 30);
    // A value the plugin does not declare, written around the host's checks.
    db.lock_store()
        .set_field(
            &bad,
            Some(d("2026-10-12")),
            OVERHEAD,
            "unknown_key",
            Phase::Plan,
            &FieldValue::Number(1.0),
        )
        .unwrap();
    let before = steps(&db.lock_store());

    let err = assert_code(copy(&db, "2026-10-12", "2026-10-13", 1), ErrorCode::Invalid);

    assert!(err.message.contains("Odd one"), "{}", err.message);
    assert!(plan_of(&db, "2026-10-13").is_empty());
    assert_eq!(steps(&db.lock_store()), before);
}

#[test]
fn a_copy_onto_itself_or_of_another_length_is_invalid() {
    let db = db();
    add(&db, "A", "2026-10-12", 540, 30);

    assert_code(copy(&db, "2026-10-12", "2026-10-12", 1), ErrorCode::Invalid);
    // The same week, whichever day names it.
    assert_code(copy(&db, "2026-10-12", "2026-10-18", 7), ErrorCode::Invalid);
    assert_code(copy(&db, "2026-10-12", "2026-10-19", 3), ErrorCode::Invalid);
    assert_code(copy(&db, "nope", "2026-10-19", 1), ErrorCode::Invalid);
    assert_eq!(on(&db.lock_store(), "2026-10-19").len(), 0);
}

fn copy_range(
    db: &Db,
    from: &str,
    through: &str,
    to: &str,
) -> Result<api::dto::CopiedDto, ApiError> {
    api::copy_range(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        from,
        through,
        to,
    )
}

#[test]
fn copy_range_copies_each_day_by_the_same_offset() {
    let db = db();
    add(&db, "Mon", "2026-10-12", 540, 30);
    add(&db, "Tue", "2026-10-13", 600, 45);
    add(&db, "Wed", "2026-10-14", 660, 60);
    add(&db, "Thu", "2026-10-15", 480, 30);

    // Monday to Wednesday onto Thursday: each lands three days later, so its
    // weekday changes and its start and duration are kept.
    let done = copy_range(&db, "2026-10-12", "2026-10-14", "2026-10-15").unwrap();

    assert_eq!(done.copied, 3);
    assert_eq!(
        plan_of(&db, "2026-10-15"),
        [("Thu".into(), 480, 30), ("Mon".into(), 540, 30)]
    );
    assert_eq!(plan_of(&db, "2026-10-16"), [("Tue".into(), 600, 45)]);
    assert_eq!(plan_of(&db, "2026-10-17"), [("Wed".into(), 660, 60)]);
    // The source days are untouched.
    assert_eq!(plan_of(&db, "2026-10-12"), [("Mon".into(), 540, 30)]);
}

#[test]
fn copy_range_is_one_copy_days_step() {
    let db = db();
    add(&db, "A", "2026-10-12", 540, 30);
    add(&db, "B", "2026-10-13", 540, 30);
    add(&db, "C", "2026-10-14", 540, 30);
    let before = steps(&db.lock_store());

    let done = copy_range(&db, "2026-10-12", "2026-10-14", "2026-10-19").unwrap();

    assert_eq!(done.copied, 3);
    let mut store = db.lock_store();
    assert_eq!(steps(&store), before + 1);
    assert_eq!(
        api::next_undo_label(&store).unwrap().as_deref(),
        Some("Copy days")
    );
    assert_eq!(store.next_undo().unwrap().map(|s| s.id), done.undo_step);
    api::undo_step(&mut store, done.undo_step.expect("a step")).unwrap();
    for day in ["2026-10-19", "2026-10-20", "2026-10-21"] {
        assert!(on(&store, day).is_empty(), "{day}");
    }
    assert_eq!(on(&store, "2026-10-12").len(), 1);
}

#[test]
fn copy_range_refuses_overlap_reversed_too_long_and_itself() {
    let db = db();
    add(&db, "A", "2026-10-12", 540, 30);
    let before = steps(&db.lock_store());

    // Onto itself.
    assert_code(
        copy_range(&db, "2026-10-12", "2026-10-14", "2026-10-12"),
        ErrorCode::Invalid,
    );
    // Onto days the range covers, forwards and backwards.
    for to in ["2026-10-13", "2026-10-14", "2026-10-11", "2026-10-10"] {
        let err = assert_code(
            copy_range(&db, "2026-10-12", "2026-10-14", to),
            ErrorCode::Invalid,
        );
        assert!(err.message.contains("covers"), "{to}: {}", err.message);
    }
    // Reversed.
    let err = assert_code(
        copy_range(&db, "2026-10-14", "2026-10-12", "2026-10-19"),
        ErrorCode::Invalid,
    );
    assert!(err.message.contains("ends before"), "{}", err.message);
    // 32 days.
    let err = assert_code(
        copy_range(&db, "2026-10-01", "2026-11-01", "2026-12-01"),
        ErrorCode::Invalid,
    );
    assert!(err.message.contains("at most 31"), "{}", err.message);
    // Malformed.
    assert_code(
        copy_range(&db, "nope", "2026-10-14", "2026-10-19"),
        ErrorCode::Invalid,
    );
    assert_code(
        copy_range(&db, "2026-10-12", "2026-10-14", "nope"),
        ErrorCode::Invalid,
    );
    assert_eq!(steps(&db.lock_store()), before);
    assert!(plan_of(&db, "2026-10-19").is_empty());
}

#[test]
fn copy_range_takes_one_day_or_31_days_and_lands_right_next_to_itself() {
    let db = db();
    add(&db, "A", "2026-10-12", 540, 30);

    // One day is fine for the API, as is a range right after itself.
    assert_eq!(
        copy_range(&db, "2026-10-12", "2026-10-12", "2026-10-13")
            .unwrap()
            .copied,
        1
    );
    assert_eq!(
        copy_range(&db, "2026-10-12", "2026-10-13", "2026-10-14")
            .unwrap()
            .copied,
        2
    );
    // The 12th and the copy that landed on the 13th, onto the 14th and 15th.
    assert_eq!(plan_of(&db, "2026-10-14"), [("A".into(), 540, 30)]);
    assert_eq!(plan_of(&db, "2026-10-15"), [("A".into(), 540, 30)]);
    // 31 days exactly.
    assert!(copy_range(&db, "2026-10-01", "2026-10-31", "2026-12-01").is_ok());
}

#[test]
fn copy_range_moves_an_evening_filed_item_and_leaves_last_nights_tail() {
    let db = db();
    // 1:30am on the 13th, filed under the 12th (first day of the range).
    add(&db, "Handover", "2026-10-12", 1530, 30);
    // Starts the 11th at 11pm and runs into the 12th: not the range's.
    add(&db, "Late call", "2026-10-11", 1380, 120);

    let done = copy_range(&db, "2026-10-12", "2026-10-13", "2026-10-19").unwrap();

    assert_eq!(done.copied, 1);
    assert_eq!(plan_of(&db, "2026-10-19"), [("Handover".into(), 1530, 30)]);
    assert!(plan_of(&db, "2026-10-18").is_empty());
}

#[test]
fn copy_range_copies_an_evening_filed_item_on_its_last_day_to_the_last_day_plus_the_offset() {
    let db = db();
    // 1:30am on the 14th, filed under the 13th: the last day of the range.
    add(&db, "Handover", "2026-10-13", 1530, 30);

    let done = copy_range(&db, "2026-10-12", "2026-10-13", "2026-10-19").unwrap();

    assert_eq!(done.copied, 1);
    // 13th + 7 days is the 20th.
    assert_eq!(plan_of(&db, "2026-10-20"), [("Handover".into(), 1530, 30)]);
    assert!(plan_of(&db, "2026-10-19").is_empty());
    assert!(plan_of(&db, "2026-10-21").is_empty());
}

#[test]
fn copy_range_copies_an_item_that_runs_past_midnight_on_the_last_day_once() {
    let db = db();
    // Starts the 13th (the last day) at 11pm and runs into the 14th.
    add(&db, "Late call", "2026-10-13", 1380, 120);

    let done = copy_range(&db, "2026-10-12", "2026-10-13", "2026-10-19").unwrap();

    assert_eq!(done.copied, 1);
    assert_eq!(
        plan_of(&db, "2026-10-20"),
        [("Late call".into(), 1380, 120)]
    );
    assert!(plan_of(&db, "2026-10-19").is_empty());
    assert!(plan_of(&db, "2026-10-21").is_empty());
}

#[test]
fn copy_range_refuses_until_the_plugins_folder_has_loaded() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Db::with_plugins_dir(store(), Box::new(clock()), tmp.path().join("plugins")).unwrap();
    add(&db, "Run", "2026-10-12", 420, 45);

    let err = assert_code(
        copy_range(&db, "2026-10-12", "2026-10-13", "2026-10-19"),
        ErrorCode::Invalid,
    );
    assert!(err.message.contains("still loading"), "{}", err.message);
}
