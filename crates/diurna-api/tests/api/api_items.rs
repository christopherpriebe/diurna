//! Items, occurrences, series edits, actuals, timers, notes and duplication
//! through the `api` module, without a window.

use crate::common::*;
use diurna_api::{self as api, ErrorCode};
use diurna_core::{Rule, Span};
use diurna_sdk::prelude::*;

/// A plugin with one item type whose parser always fails (it answers with a
/// type that is not its own), so three parses pause it.
struct Gizmo;

impl Plugin for Gizmo {
    const HOOKS: &'static [Hook] = &[Hook::Parse];

    fn describe() -> Info {
        Info::new("gizmo", "Gizmo works", "0.1.0")
            .item_type(ItemType::new("gizmo", "Gizmo", "#e8590c"))
    }

    fn parse(input: &ParseInput) -> Vec<Reading> {
        vec![Reading {
            score: 0.9,
            type_id: "core/event".into(),
            title: "Stolen".into(),
            date: input.core.date,
            planned: None,
            plan: vec![],
            summary: String::new(),
        }]
    }
}

#[test]
fn api_item_create_get_update_delete() {
    let mut s = store();
    let id = api::create_item(&mut s, event("Run", "2026-10-11", 420, 45)).unwrap();

    let item = api::get_item(&s, &id).unwrap().unwrap();
    assert_eq!(item.title, "Run");
    assert_eq!((item.start_min, item.dur_min), (420, 45));
    assert_eq!(item.date.to_string(), "2026-10-11");
    assert!(item.recur.is_none() && item.running.is_none());

    api::update_item(&mut s, &id, rename("Long run")).unwrap();
    assert_eq!(api::get_item(&s, &id).unwrap().unwrap().title, "Long run");

    api::delete_item(&mut s, &id).unwrap();
    assert!(api::get_item(&s, &id).unwrap().is_none());
}

#[test]
fn api_occurrences_carry_actuals_and_look_back_one_day() {
    let mut s = store();
    let night = api::create_item(&mut s, event("Sleep", "2026-10-10", 1410, 450)).unwrap();
    let run = api::create_item(&mut s, event("Run", "2026-10-11", 420, 45)).unwrap();
    api::set_actual(&mut s, &run, "2026-10-11", 425, 480).unwrap();

    let found = api::occurrences(&s, "2026-10-11", "2026-10-11").unwrap();
    let ids: Vec<&str> = found.iter().map(|o| o.item_id.as_str()).collect();
    assert_eq!(ids, [night.as_str(), run.as_str()]);
    assert_eq!(found[0].date.to_string(), "2026-10-10");
    assert_eq!(found[0].planned, Span::new(1410, 1860));
    assert_eq!(found[1].actual, Some(Span::new(425, 480)));
    assert!(!found[1].recurring);
}

#[test]
fn api_occurrences_serialise_with_string_dates() {
    let mut s = store();
    api::create_item(&mut s, event("Run", "2026-10-11", 420, 45)).unwrap();
    let found = api::occurrences(&s, "2026-10-11", "2026-10-11").unwrap();
    let json = serde_json::to_value(&found).unwrap();
    assert_eq!(json[0]["date"], "2026-10-11");
    assert_eq!(
        json[0]["planned"],
        serde_json::json!({"start": 420, "end": 465})
    );
    assert_eq!(json[0]["actual"], serde_json::Value::Null);
}

#[test]
fn api_edit_occurrence_with_each_scope() {
    let mut s = store();
    let gym = api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Daily, None)).unwrap();

    let all = edit_occ(&mut s, &gym, "2026-10-12", "all", rename("Gym A")).unwrap();
    assert_eq!(all, gym);

    let this = edit_occ(&mut s, &gym, "2026-10-12", "this", rename("Gym once")).unwrap();
    assert_ne!(this, gym);
    let day = on(&s, "2026-10-12");
    assert_eq!(day.len(), 1);
    assert_eq!(
        (day[0].item_id.as_str(), day[0].title.as_str()),
        (this.as_str(), "Gym once")
    );

    let future = edit_occ(&mut s, &gym, "2026-10-14", "future", rename("Gym B")).unwrap();
    assert_ne!(future, gym);
    let later = on(&s, "2026-10-15");
    assert_eq!(later[0].title, "Gym B");
    let before = on(&s, "2026-10-13");
    assert_eq!(before[0].title, "Gym A");
}

#[test]
fn api_move_skip_restore() {
    let mut s = store();
    let gym = api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Daily, None)).unwrap();

    api::skip(&mut s, &gym, "2026-10-12").unwrap();
    assert!(on(&s, "2026-10-12").is_empty());

    // Moving is `edit_occurrence` with a new date (D102, D104): the day is detached and moved, in one undo step.
    let done = api::edit_occurrence(
        &mut s,
        &gym,
        "2026-10-13",
        "this",
        diurna_api::dto::ItemEditDto::default(),
        Some("2026-10-20"),
    )
    .unwrap();
    let moved = done.item_id;
    assert_ne!(moved, gym);
    assert!(api::occurrences(&s, "2026-10-20", "2026-10-20")
        .unwrap()
        .iter()
        .any(|o| o.item_id == moved));

    let restored = api::restore(&mut s, &moved).unwrap();
    assert_eq!(restored.series_id, gym);
    assert_eq!(restored.date.to_string(), "2026-10-13");
    assert_eq!(on(&s, "2026-10-13")[0].item_id, gym);
}

#[test]
fn api_series_structure_until_start_recur() {
    let mut s = store();
    let id = api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Daily, None)).unwrap();

    api::set_until(&mut s, &id, Some("2026-10-07")).unwrap();
    assert!(on(&s, "2026-10-08").is_empty() && on(&s, "2026-10-09").is_empty());
    api::set_until(&mut s, &id, None).unwrap();
    assert_eq!(on(&s, "2026-10-08").len(), 1);

    api::set_series_start(&mut s, &id, "2026-10-09").unwrap();
    assert_eq!(on(&s, "2026-10-08").len(), 0);

    api::set_recur(&mut s, &id, "2026-10-09", Some("weekly")).unwrap();
    let item = api::get_item(&s, &id).unwrap().unwrap();
    assert_eq!(item.recur, Some(Rule::Weekly));
    for day in ["2026-10-10", "2026-10-12", "2026-10-15"] {
        assert!(on(&s, day).is_empty(), "{day}");
    }
    assert_eq!(on(&s, "2026-10-16").len(), 1);
}

#[test]
fn api_actual_set_get_clear() {
    let mut s = store();
    let id = api::create_item(&mut s, event("Run", "2026-10-11", 420, 45)).unwrap();
    assert_eq!(api::get_actual(&s, &id, "2026-10-11").unwrap(), None);
    api::set_actual(&mut s, &id, "2026-10-11", 430, 480).unwrap();
    assert_eq!(
        api::get_actual(&s, &id, "2026-10-11").unwrap(),
        Some(Span::new(430, 480))
    );
    assert!(api::clear_actual(&mut s, &id, "2026-10-11").unwrap());
    assert!(!api::clear_actual(&mut s, &id, "2026-10-11").unwrap());
}

#[test]
fn api_timer_start_stop_logs_an_actual_from_the_clock() {
    let mut s = store();
    let id = api::create_item(&mut s, event("Run", "2026-10-11", 420, 45)).unwrap();

    let start = clock_at("2026-10-11", 7, 10, 0);
    assert!(api::start_timer(&mut s, &start, &id, "2026-10-11")
        .unwrap()
        .is_none());
    let running = api::running_item(&s).unwrap().unwrap();
    assert_eq!(running.id, id);
    assert_eq!(
        running.running.unwrap().since_ms,
        local_ms("2026-10-11", 7, 10, 0)
    );

    let stop = clock_at("2026-10-11", 7, 58, 0);
    let stopped = api::stop_timer(&mut s, &stop, &id).unwrap().unwrap();
    assert_eq!(stopped.date.to_string(), "2026-10-11");
    assert_eq!(stopped.actual, Span::new(430, 478));
    assert!(api::running_item(&s).unwrap().is_none());
    assert_eq!(
        api::get_actual(&s, &id, "2026-10-11").unwrap(),
        Some(Span::new(430, 478))
    );
}

#[test]
fn api_timer_conversion_uses_local_midnight_not_utc() {
    let mut s = store();
    let id = api::create_item(&mut s, event("Night shift", "2026-10-11", 1320, 180)).unwrap();
    // Started 22:00 local (20:00 UTC) and stopped 01:00 local the next day.
    // With a UTC midnight the minutes would be off by the 2 hour offset.
    api::start_timer(&mut s, &clock_at("2026-10-11", 22, 0, 0), &id, "2026-10-11").unwrap();
    let stopped = api::stop_timer(&mut s, &clock_at("2026-10-12", 1, 0, 0), &id)
        .unwrap()
        .unwrap();
    assert_eq!(stopped.actual, Span::new(1320, 1500));
}

#[test]
fn api_starting_a_second_timer_stops_and_logs_the_first() {
    let mut s = store();
    let a = api::create_item(&mut s, event("A", "2026-10-11", 540, 60)).unwrap();
    let b = api::create_item(&mut s, event("B", "2026-10-11", 600, 60)).unwrap();
    api::start_timer(&mut s, &clock_at("2026-10-11", 9, 0, 0), &a, "2026-10-11").unwrap();
    let stopped = api::start_timer(&mut s, &clock_at("2026-10-11", 9, 45, 0), &b, "2026-10-11")
        .unwrap()
        .unwrap();
    assert_eq!(stopped.actual, Span::new(540, 585));
    assert_eq!(api::running_item(&s).unwrap().unwrap().id, b);
}

#[test]
fn api_notes_set_get_clear_effective() {
    let mut s = store();
    let id = api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Daily, None)).unwrap();
    api::set_note(&mut s, &id, None, "Bring towel").unwrap();
    api::set_note(&mut s, &id, Some("2026-10-12"), "Legs").unwrap();

    assert_eq!(
        api::get_note(&s, &id, None).unwrap().as_deref(),
        Some("Bring towel")
    );
    assert_eq!(
        api::get_note(&s, &id, Some("2026-10-12"))
            .unwrap()
            .as_deref(),
        Some("Legs")
    );
    assert_eq!(api::get_note(&s, &id, Some("2026-10-13")).unwrap(), None);
    let both = api::effective_note(&s, &id, "2026-10-12").unwrap();
    assert!(
        both.contains("Bring towel") && both.contains("Legs"),
        "{both}"
    );
    assert_eq!(
        api::effective_note(&s, &id, "2026-10-13").unwrap(),
        "Bring towel"
    );

    assert!(api::clear_note(&mut s, &id, Some("2026-10-12")).unwrap());
    assert!(!api::clear_note(&mut s, &id, Some("2026-10-12")).unwrap());
    assert_eq!(
        api::effective_note(&s, &id, "2026-10-12").unwrap(),
        "Bring towel"
    );
}

#[test]
fn api_duplicate_copies_an_occurrence_to_another_day() {
    let mut s = store();
    let id = api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Weekly, None)).unwrap();
    let copy = api::duplicate(&mut s, &id, "2026-10-12", "2026-10-14").unwrap();
    assert_ne!(copy, id);
    let day = on(&s, "2026-10-14");
    assert_eq!(day.len(), 1);
    assert_eq!(
        (day[0].item_id.as_str(), day[0].title.as_str()),
        (copy.as_str(), "Gym")
    );
    assert_eq!(day[0].planned, Span::new(1080, 1140));
}

#[test]
fn api_duplicate_keeps_the_overhead_steps_and_the_notes() {
    // The detail panel's hint says "Copies the time, overhead and notes as a
    // one-off" (step 48); the copy must do all three.
    let mut s = store();
    let id = api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Weekly, None)).unwrap();
    let before = segments(&[("Pack bag", 10), ("Commute", 20)]);
    let after = segments(&[("Shower", 15)]);
    // A series-level value, and a value dated on the day.
    s.set_field(&id, None, OVERHEAD, "before", Phase::Plan, &before)
        .unwrap();
    s.set_field(
        &id,
        Some("2026-10-12".parse().unwrap()),
        OVERHEAD,
        "after",
        Phase::Plan,
        &after,
    )
    .unwrap();
    api::set_note(&mut s, &id, Some("2026-10-12"), "Bring towel").unwrap();

    let copy = api::duplicate(&mut s, &id, "2026-10-12", "2026-10-14").unwrap();

    let data = api::plugin_fields(&s, &copy, Some("2026-10-14")).unwrap();
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].plugin, OVERHEAD);
    let mut plan = data[0].plan.clone();
    plan.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(
        plan,
        [Field::new("after", after), Field::new("before", before)]
    );
    assert_eq!(
        api::effective_note(&s, &copy, "2026-10-14").unwrap(),
        "Bring towel"
    );
    assert!(!on(&s, "2026-10-14")[0].recurring, "the copy is a one-off");
}

#[test]
fn api_series_operation_on_a_date_it_does_not_occur_is_not_an_occurrence() {
    let mut s = store();
    let id = api::create_item(&mut s, series("Weekly", "2026-10-05", Rule::Weekly, None)).unwrap();
    assert_code(
        api::skip(&mut s, &id, "2026-10-06"),
        ErrorCode::NotAnOccurrence,
    );
}

#[test]
fn api_detached_copies_report_the_series_they_came_from() {
    let mut s = store();
    let gym = api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Daily, None)).unwrap();
    let copy = edit_occ(&mut s, &gym, "2026-10-07", "this", rename("Gym once")).unwrap();

    let item = api::get_item(&s, &copy).unwrap().unwrap();
    let from = item.detached_from.unwrap();
    assert_eq!(
        (from.series_id.as_str(), from.date.to_string().as_str()),
        (gym.as_str(), "2026-10-07")
    );
    assert!(api::get_item(&s, &gym)
        .unwrap()
        .unwrap()
        .detached_from
        .is_none());

    let day = on(&s, "2026-10-07");
    let hit = day.iter().find(|o| o.item_id == copy).unwrap();
    assert_eq!(hit.detached_from.as_ref().unwrap().series_id, gym);
    let json = serde_json::to_value(hit).unwrap();
    assert_eq!(
        json["detached_from"],
        serde_json::json!({"series_id": gym, "date": "2026-10-07"})
    );
    // Series occurrences and plain one-offs report nothing.
    assert!(on(&s, "2026-10-08")
        .iter()
        .all(|o| o.detached_from.is_none()));

    // After restoring, the day is the series' again.
    api::restore(&mut s, &copy).unwrap();
    assert!(on(&s, "2026-10-07")
        .iter()
        .all(|o| o.detached_from.is_none()));
}

#[test]
fn api_scope_and_recur_strings_are_validated_as_invalid() {
    let mut s = store();
    let gym = api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Daily, None)).unwrap();
    assert_code(
        edit_occ(&mut s, &gym, "2026-10-07", "sometimes", rename("x")),
        ErrorCode::Invalid,
    );
    assert_code(
        api::set_recur(&mut s, &gym, "2026-10-07", Some("hourly")),
        ErrorCode::Invalid,
    );
    let mut bad = series("Bad", "2026-10-05", Rule::Daily, None);
    bad.recur = Some("monthly".into());
    assert_code(api::create_item(&mut s, bad), ErrorCode::Invalid);
    // Nothing was changed by the failed calls.
    assert_eq!(api::get_item(&s, &gym).unwrap().unwrap().title, "Gym");
}

/// The type of an item, by id.
fn type_of(s: &diurna_store::Store, id: &str) -> String {
    api::get_item(s, id).unwrap().unwrap().type_id
}

#[test]
fn api_items_set_item_type_validates_type_and_plugin() {
    let db = db();
    let mut s = db.lock_store();
    let id = api::create_item(&mut s, event("Lunch", "2026-10-11", 720, 60)).unwrap();
    let set = |s: &mut diurna_store::Store, type_id: &str| {
        api::set_item_type(s, db.host(), db.clock(), &id, "2026-10-11", "all", type_id)
    };

    // An unknown type is refused and nothing changes.
    assert_code(set(&mut s, "nobody/nothing"), ErrorCode::Invalid);
    assert_eq!(type_of(&s, &id), "core/event");
    // Bad dates, scopes and ids are reported like elsewhere.
    assert_code(
        api::set_item_type(
            &mut s,
            db.host(),
            db.clock(),
            &id,
            "soon",
            "all",
            "core/block",
        ),
        ErrorCode::Invalid,
    );
    assert_code(
        api::set_item_type(
            &mut s,
            db.host(),
            db.clock(),
            &id,
            "2026-10-11",
            "sometimes",
            "core/block",
        ),
        ErrorCode::Invalid,
    );
    assert_code(
        api::set_item_type(
            &mut s,
            db.host(),
            db.clock(),
            "missing",
            "2026-10-11",
            "all",
            "core/block",
        ),
        ErrorCode::NotFound,
    );

    // A type of a plugin that is off is refused; on again it works.
    api::set_plugin_enabled(&mut s, db.host(), db.clock(), "core-sleep", false).unwrap();
    assert_code(set(&mut s, "core-sleep/night"), ErrorCode::Invalid);
    api::set_plugin_enabled(&mut s, db.host(), db.clock(), "core-sleep", true).unwrap();
    let done = set(&mut s, "core-sleep/night").unwrap();
    assert_eq!(done.item_id, id);
    assert_eq!(type_of(&s, &id), "core-sleep/night");

    // A plugin that is paused (three failures in a row; the epoch does not change) is refused too.
    register_native::<Gizmo>(&db);
    let other = api::create_item(&mut s, event("Other", "2026-10-11", 900, 60)).unwrap();
    api::set_item_type(
        &mut s,
        db.host(),
        db.clock(),
        &other,
        "2026-10-11",
        "all",
        "gizmo/gizmo",
    )
    .unwrap();
    assert_eq!(type_of(&s, &other), "gizmo/gizmo");
    drop(s);
    for _ in 0..3 {
        db.parse_readings("/gizmo x", "2026-10-11").unwrap();
    }
    let mut s = db.lock_store();
    assert_code(set(&mut s, "gizmo/gizmo"), ErrorCode::Invalid);
    assert_eq!(type_of(&s, &id), "core-sleep/night");
    db.host().re_enable("gizmo", 0).unwrap();
    set(&mut s, "gizmo/gizmo").unwrap();
    assert_eq!(type_of(&s, &id), "gizmo/gizmo");
    set(&mut s, "core-sleep/night").unwrap();

    // Core always counts, even with its plugin off.
    api::set_plugin_enabled(&mut s, db.host(), db.clock(), "core", false).unwrap();
    set(&mut s, "core/block").unwrap();
    assert_eq!(type_of(&s, &id), "core/block");
}

#[test]
fn api_items_set_item_type_same_type_is_a_no_op() {
    let db = db();
    let mut s = db.lock_store();
    let gym = api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Daily, None)).unwrap();
    let steps = api::next_undo_label(&s).unwrap();
    let done = api::set_item_type(
        &mut s,
        db.host(),
        db.clock(),
        &gym,
        "2026-10-12",
        "this",
        "core/event",
    )
    .unwrap();
    assert_eq!(
        (done.item_id.as_str(), done.date.to_string().as_str()),
        (gym.as_str(), "2026-10-12")
    );
    assert_eq!((done.unlinked_todos, done.filed_date), (0, None));
    // Not detached, and no undo step was recorded.
    assert!(on(&s, "2026-10-12")[0].detached_from.is_none());
    assert_eq!(api::next_undo_label(&s).unwrap(), steps);
}

#[test]
fn api_items_set_item_type_counts_the_todos_sent_back() {
    let db = db();
    let mut s = db.lock_store();
    let mut work = series("Work", "2026-10-05", Rule::Weekly, None);
    work.type_id = "core/block".into();
    let work = api::create_item(&mut s, work).unwrap();
    let a = api::add_todo_to_block(&mut s, "a", &work, "2026-10-12").unwrap();
    api::add_todo_to_block(&mut s, "b", &work, "2026-10-19").unwrap();
    let done = api::add_todo_to_block(&mut s, "done", &work, "2026-10-12").unwrap();
    api::set_todo_done(&mut s, db.clock(), &done, true).unwrap();

    let changed = api::set_item_type(
        &mut s,
        db.host(),
        db.clock(),
        &work,
        "2026-10-12",
        "this",
        "core/event",
    )
    .unwrap();
    assert_ne!(changed.item_id, work);
    assert_eq!(changed.unlinked_todos, 1);
    let todo = |id: &str| {
        api::list_todos(&s)
            .unwrap()
            .into_iter()
            .find(|t| t.id == id)
            .unwrap()
    };
    assert!(todo(&a).link.is_none());
    assert!(todo(&done).link.is_some());
}

#[test]
fn api_items_negative_edit_is_invalid_and_changes_nothing() {
    let mut s = store();
    let gym = api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Daily, None)).unwrap();
    let count = api::occurrences(&s, "2026-10-01", "2026-10-31")
        .unwrap()
        .len();
    let bad = diurna_api::dto::ItemEditDto {
        dur_min: Some(-1),
        ..rename("Renamed")
    };
    for scope in ["this", "future", "all"] {
        assert_code(
            edit_occ(&mut s, &gym, "2026-10-12", scope, bad.clone()),
            ErrorCode::Invalid,
        );
    }
    assert_code(api::update_item(&mut s, &gym, bad), ErrorCode::Invalid);
    let item = api::get_item(&s, &gym).unwrap().unwrap();
    assert_eq!(item.title, "Gym");
    assert_eq!(
        item.until, None,
        "the future attempt did not cut the series"
    );
    assert_eq!(
        api::occurrences(&s, "2026-10-01", "2026-10-31")
            .unwrap()
            .len(),
        count,
        "no copy was made"
    );
}

#[test]
fn api_items_edit_dto_has_no_type_id() {
    let parsed = serde_json::from_value::<diurna_api::dto::ItemEditDto>(
        serde_json::json!({"title": "T", "type_id": "core/block"}),
    );
    assert!(parsed.is_err(), "type_id is not part of an item edit");
}
