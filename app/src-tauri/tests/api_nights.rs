//! Nights that start after midnight (M4-07, D52): quick-add, new items and the
//! timer file them under the night's date.

mod common;

use common::*;
use diurna_app::api::dto::{NewItemDto, QuickReadingDto};
use diurna_app::api::{self};
use diurna_app::commands::Db;
use diurna_core::Span;
use diurna_store::Store;

const NIGHT: &str = "core-sleep/night";

/// A database with the built-in plugins, the clock at 02:00 on Tuesday 13 Oct.
fn small_hours() -> (Db, diurna_app::api::FixedClock) {
    let clock = clock_at("2026-10-13", 2, 0, 0);
    let db = Db::new(Store::open_in_memory().unwrap(), Box::new(clock)).unwrap();
    (db, clock)
}

fn night(date: &str, start_min: i32, dur_min: i32) -> NewItemDto {
    NewItemDto {
        type_id: NIGHT.into(),
        title: "Sleep".into(),
        date: date.into(),
        start_min,
        dur_min,
        recur: None,
        until: None,
    }
}

#[test]
fn quick_add_sleep_after_midnight_files_previous_night() {
    let (db, clock) = small_hours();
    let readings = db.parse_readings("/sleep 2am 10am", "2026-10-13").unwrap();
    let first = &readings[0];
    assert_eq!(first.type_id, NIGHT);
    assert_eq!(
        (first.date.as_str(), first.start_min, first.dur_min),
        ("2026-10-12", 1560, 480)
    );

    let id = {
        let mut store = db.lock_store();
        api::quick_add(&mut store, db.host(), &clock, first.clone())
            .unwrap()
            .id
    };
    let store = db.lock_store();
    let item = api::get_item(&store, &id).unwrap().unwrap();
    assert_eq!(
        (item.date.to_string().as_str(), item.start_min),
        ("2026-10-12", 1560)
    );
    // It shows on both days, once under the 12th: the night of the 12th reaches into the 13th.
    let on_12 = api::occurrences(&store, "2026-10-12", "2026-10-12").unwrap();
    assert!(on_12.iter().any(|o| o.item_id == id));
    let on_13: Vec<_> = api::occurrences(&store, "2026-10-13", "2026-10-13")
        .unwrap()
        .into_iter()
        .filter(|o| o.item_id == id)
        .collect();
    assert_eq!(on_13.len(), 1);
    assert_eq!(on_13[0].date.to_string(), "2026-10-12");
}

#[test]
fn quick_add_files_a_reading_that_was_not_parsed_by_the_db() {
    let (db, clock) = small_hours();
    // A caller that built the reading itself: add files it as well. Here it is
    // the parsed reading with its filing undone.
    let mut reading = api::parse_readings(
        &db.lock_store(),
        db.host(),
        &clock,
        "/sleep 2am",
        "2026-10-13",
    )
    .unwrap()
    .remove(0);
    assert_eq!(
        (reading.date.as_str(), reading.start_min),
        ("2026-10-12", 1560),
        "parse_readings files the night"
    );
    (reading.date, reading.start_min) = ("2026-10-13".into(), 120);
    assert_eq!(
        (reading.date.as_str(), reading.start_min),
        ("2026-10-13", 120)
    );
    let mut store = db.lock_store();
    let id = api::quick_add(&mut store, db.host(), &clock, reading)
        .unwrap()
        .id;
    let item = api::get_item(&store, &id).unwrap().unwrap();
    assert_eq!(
        (item.date.to_string().as_str(), item.start_min),
        ("2026-10-12", 1560)
    );
}

#[test]
fn quick_add_leaves_evening_nights_and_other_kinds_alone() {
    let (db, _) = small_hours();
    let evening = &db.parse_readings("/sleep 11pm", "2026-10-13").unwrap()[0];
    assert_eq!(
        (evening.date.as_str(), evening.start_min),
        ("2026-10-13", 1380)
    );
    let early_event = &db.parse_readings("gym 6am", "2026-10-13").unwrap()[0];
    assert_eq!(early_event.type_id, "core/event");
    assert_eq!(
        (early_event.date.as_str(), early_event.start_min),
        ("2026-10-13", 360)
    );
}

#[test]
fn a_new_item_that_is_a_night_after_midnight_is_filed_under_the_previous_date() {
    // `Db::create_item` is what the `create_item` command runs.
    let (db, _) = small_hours();
    let stored = |id: &str| {
        let item = api::get_item(&db.lock_store(), id).unwrap().unwrap();
        (item.date.to_string(), item.start_min)
    };
    let early = db.create_item(night("2026-10-13", 90, 450)).unwrap();
    assert_eq!(stored(&early), ("2026-10-12".to_string(), 1530));
    let evening = db.create_item(night("2026-10-13", 1380, 480)).unwrap();
    assert_eq!(stored(&evening), ("2026-10-13".to_string(), 1380));
    let early_event = db
        .create_item(event("Early", "2026-10-13", 90, 30))
        .unwrap();
    assert_eq!(stored(&early_event), ("2026-10-13".to_string(), 90));
}

#[test]
fn filing_twice_changes_nothing() {
    let (db, _) = small_hours();
    let filed = api::file_new_item(db.host(), night("2026-10-13", 90, 450)).unwrap();
    assert_eq!((filed.date.as_str(), filed.start_min), ("2026-10-12", 1530));
    assert_eq!(api::file_new_item(db.host(), filed.clone()).unwrap(), filed);
}

#[test]
fn a_weekdays_night_is_not_filed_but_daily_and_weekly_ones_are() {
    // Shifting a Weekdays rule one day back would move its moments from Mon-Fri to Tue-Sat.
    let (db, _) = small_hours();
    let with = |rule: &str| NewItemDto {
        recur: Some(rule.into()),
        ..night("2026-10-13", 120, 480)
    };
    let weekdays = api::file_new_item(db.host(), with("weekdays")).unwrap();
    assert_eq!(
        (weekdays.date.as_str(), weekdays.start_min),
        ("2026-10-13", 120)
    );
    for rule in ["daily", "weekly"] {
        let filed = api::file_new_item(db.host(), with(rule)).unwrap();
        assert_eq!(
            (filed.date.as_str(), filed.start_min),
            ("2026-10-12", 1560),
            "{rule}"
        );
    }
    let reading = |rule: &str| QuickReadingDto {
        type_id: NIGHT.into(),
        title: "Sleep".into(),
        date: "2026-10-13".into(),
        start_min: 120,
        dur_min: 480,
        recur: Some(rule.into()),
        until: None,
        preset: None,
        plugin: None,
        plan: vec![],
        summary: None,
        open: false,
        warnings: vec![],
        todo: None,
    };
    let kept = api::file_reading(db.host(), reading("weekdays")).unwrap();
    assert_eq!((kept.date.as_str(), kept.start_min), ("2026-10-13", 120));
    let filed = api::file_reading(db.host(), reading("daily")).unwrap();
    assert_eq!((filed.date.as_str(), filed.start_min), ("2026-10-12", 1560));
}

#[test]
fn filing_a_night_moves_its_until_back_a_day_with_its_date() {
    // `/sleep 1am daily until fri` on a Tuesday: the last night is the one of Thursday
    // (01:00 Friday), filed under Thursday. Without moving `until` there is one night too many.
    let (db, _) = small_hours();
    let item = NewItemDto {
        recur: Some("daily".into()),
        until: Some("2026-10-16".into()),
        ..night("2026-10-13", 60, 420)
    };
    let filed = api::file_new_item(db.host(), item).unwrap();
    assert_eq!(
        (filed.date.as_str(), filed.start_min, filed.until.as_deref()),
        ("2026-10-12", 1500, Some("2026-10-15"))
    );
    // A night that is not moved keeps its until.
    let evening = NewItemDto {
        recur: Some("daily".into()),
        until: Some("2026-10-16".into()),
        ..night("2026-10-13", 1380, 420)
    };
    let kept = api::file_new_item(db.host(), evening).unwrap();
    assert_eq!(kept.until.as_deref(), Some("2026-10-16"));

    let readings = db
        .parse_readings("/sleep 1am daily until fri", "2026-10-13")
        .unwrap();
    assert_eq!(
        (
            readings[0].date.as_str(),
            readings[0].start_min,
            readings[0].until.as_deref()
        ),
        ("2026-10-12", 1500, Some("2026-10-15"))
    );
}

// This one pins behaviour that already held: timers count from midnight of the
// night's own date, so the UI only has to start the timer on the right night.
#[test]
fn timer_started_after_midnight_on_last_night() {
    let (db, _) = small_hours();
    let mut store = db.lock_store();
    let id = api::create_item(&mut store, night("2026-10-12", 1380, 480)).unwrap();
    let start = clock_at("2026-10-13", 2, 0, 0);
    api::start_timer(&mut store, &start, &id, "2026-10-12").unwrap();
    let stop = clock_at("2026-10-13", 6, 30, 0);
    let stopped = api::stop_timer(&mut store, &stop, &id).unwrap().unwrap();
    assert_eq!(stopped.date.to_string(), "2026-10-12");
    // Counted from midnight of the night's own date: 02:00 on the 13th is 1560.
    assert_eq!(stopped.actual, Span::new(1560, 1830));
    assert_eq!(
        api::get_actual(&store, &id, "2026-10-12").unwrap(),
        Some(Span::new(1560, 1830))
    );
}

/// Runs `set_item_type` on `db` for the `this`/`all` scope the test names.
fn retype(
    db: &Db,
    id: &str,
    date: &str,
    scope: &str,
    type_id: &str,
) -> diurna_app::api::dto::TypeChangedDto {
    api::set_item_type(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        id,
        date,
        scope,
        type_id,
    )
    .unwrap()
}

/// Where an item is stored: date and start.
fn stored_at(db: &Db, id: &str) -> (String, i32) {
    let item = api::get_item(&db.lock_store(), id).unwrap().unwrap();
    (item.date.to_string(), item.start_min)
}

#[test]
fn api_nights_set_item_type_files_and_unfiles() {
    let (db, _) = small_hours();
    let one_off = |date: &str, start: i32| db.create_item(event("Rest", date, start, 480)).unwrap();

    // To a night in the small hours: filed under the day before, past midnight.
    let early = one_off("2026-10-13", 120);
    let done = retype(&db, &early, "2026-10-13", "all", NIGHT);
    assert_eq!(done.item_id, early);
    assert_eq!(
        (
            done.date.to_string().as_str(),
            done.filed_date.map(|d| d.to_string())
        ),
        ("2026-10-12", Some("2026-10-12".to_owned()))
    );
    assert_eq!(stored_at(&db, &early), ("2026-10-12".to_owned(), 1560));

    // Back to an event: unfiled to the next day.
    let back = retype(&db, &early, "2026-10-12", "all", "core/event");
    assert_eq!(
        back.filed_date.map(|d| d.to_string()).as_deref(),
        Some("2026-10-13")
    );
    assert_eq!(stored_at(&db, &early), ("2026-10-13".to_owned(), 120));

    // An evening start is a night as it is; and an evening night stays put.
    let evening = one_off("2026-10-12", 1380);
    let done = retype(&db, &evening, "2026-10-12", "all", NIGHT);
    assert_eq!(done.filed_date, None);
    assert_eq!(stored_at(&db, &evening), ("2026-10-12".to_owned(), 1380));
    assert_eq!(
        retype(&db, &evening, "2026-10-12", "all", "core/block").filed_date,
        None
    );
    assert_eq!(stored_at(&db, &evening), ("2026-10-12".to_owned(), 1380));

    // An actual that day keeps the item where it is, both ways.
    let logged = one_off("2026-10-13", 120);
    api::set_actual(&mut db.lock_store(), &logged, "2026-10-13", 130, 400).unwrap();
    assert_eq!(
        retype(&db, &logged, "2026-10-13", "all", NIGHT).filed_date,
        None
    );
    assert_eq!(stored_at(&db, &logged), ("2026-10-13".to_owned(), 120));
    let night = db.create_item(night("2026-10-12", 1500, 400)).unwrap();
    api::set_actual(&mut db.lock_store(), &night, "2026-10-12", 1510, 1800).unwrap();
    assert_eq!(
        retype(&db, &night, "2026-10-12", "all", "core/event").filed_date,
        None
    );
    assert_eq!(stored_at(&db, &night), ("2026-10-12".to_owned(), 1500));

    // The copy a `this` scope detaches is filed; the series is not touched.
    let daily = db
        .create_item(NewItemDto {
            recur: Some("daily".into()),
            ..event("Nap", "2026-10-05", 60, 120)
        })
        .unwrap();
    let done = retype(&db, &daily, "2026-10-14", "this", NIGHT);
    assert_ne!(done.item_id, daily);
    assert_eq!(
        done.filed_date.map(|d| d.to_string()).as_deref(),
        Some("2026-10-13")
    );
    assert_eq!(
        stored_at(&db, &done.item_id),
        ("2026-10-13".to_owned(), 1500)
    );
    assert_eq!(stored_at(&db, &daily), ("2026-10-05".to_owned(), 60));

    // And the unfiling of that copy goes the other way.
    let again = retype(&db, &done.item_id, "2026-10-13", "this", "core/event");
    assert_eq!(
        again.filed_date.map(|d| d.to_string()).as_deref(),
        Some("2026-10-14")
    );
    assert_eq!(
        stored_at(&db, &again.item_id),
        ("2026-10-14".to_owned(), 60)
    );
}

#[test]
fn api_nights_set_item_type_never_places_a_series() {
    let (db, _) = small_hours();
    let series = |type_id: &str, start: i32| {
        db.create_item(NewItemDto {
            type_id: type_id.into(),
            recur: Some("daily".into()),
            ..event("Series", "2026-10-05", start, 480)
        })
        .unwrap()
    };
    // A morning event series becomes a night series in the morning frame (D62).
    let morning = series("core/event", 120);
    for scope in ["all", "future"] {
        let done = retype(&db, &morning, "2026-10-12", scope, NIGHT);
        assert_eq!(done.filed_date, None, "{scope}");
    }
    assert_eq!(stored_at(&db, &morning), ("2026-10-05".to_owned(), 120));
    // A night series in the evening frame past midnight keeps its start as an event.
    let late = series(NIGHT, 1500);
    let done = retype(&db, &late, "2026-10-12", "all", "core/event");
    assert_eq!(done.filed_date, None);
    assert_eq!(stored_at(&db, &late), ("2026-10-05".to_owned(), 1500));
}

#[test]
fn api_nights_set_item_type_unfiles_the_copy_of_a_night_series_day() {
    let (db, _) = small_hours();
    // A Daily night series stored in the evening frame past midnight.
    let series = db
        .create_item(NewItemDto {
            recur: Some("daily".into()),
            ..night("2026-10-05", 1500, 400)
        })
        .unwrap();
    assert_eq!(stored_at(&db, &series), ("2026-10-05".to_owned(), 1500));
    let done = retype(&db, &series, "2026-10-12", "this", "core/event");
    assert_ne!(done.item_id, series);
    assert_eq!(done.date.to_string(), "2026-10-13");
    assert_eq!(
        done.filed_date.map(|d| d.to_string()).as_deref(),
        Some("2026-10-13")
    );
    assert_eq!(stored_at(&db, &done.item_id), ("2026-10-13".to_owned(), 60));
    // The series itself is untouched, and the 12th is not drawn twice: the
    // series gives up that day and the copy starts on the 13th. (A day's
    // window also shows the night that began the evening before, so count by
    // start date.)
    assert_eq!(stored_at(&db, &series), ("2026-10-05".to_owned(), 1500));
    let starting_on = |day: &str, id: &str| {
        let found = api::occurrences(&db.lock_store(), "2026-10-11", "2026-10-14").unwrap();
        found
            .iter()
            .filter(|o| o.item_id == id && o.date.to_string() == day)
            .count()
    };
    assert_eq!(starting_on("2026-10-12", &series), 0);
    assert_eq!(starting_on("2026-10-12", &done.item_id), 0);
    assert_eq!(starting_on("2026-10-13", &done.item_id), 1);
    assert_eq!(starting_on("2026-10-13", &series), 1);
}

#[test]
fn api_nights_set_item_type_does_not_move_an_item_with_a_running_timer() {
    let (db, clock) = small_hours();
    let start = |id: &str, date: &str| {
        api::start_timer(&mut db.lock_store(), &clock, id, date).unwrap();
    };
    // To a night: a timer counts as logged.
    let early = db
        .create_item(event("Rest", "2026-10-13", 120, 480))
        .unwrap();
    start(&early, "2026-10-13");
    assert_eq!(
        retype(&db, &early, "2026-10-13", "all", NIGHT).filed_date,
        None
    );
    assert_eq!(stored_at(&db, &early), ("2026-10-13".to_owned(), 120));
    // From a night.
    let late = db.create_item(night("2026-10-12", 1500, 400)).unwrap();
    start(&late, "2026-10-12");
    assert_eq!(
        retype(&db, &late, "2026-10-12", "all", "core/event").filed_date,
        None
    );
    assert_eq!(stored_at(&db, &late), ("2026-10-12".to_owned(), 1500));
}

#[test]
fn api_nights_set_item_type_marks_the_planner_of_the_old_type_dirty() {
    let (db, _) = small_hours();
    // A night, and the plugins settled on it.
    let id = db.create_item(night("2026-10-12", 1380, 480)).unwrap();
    settle(&db);
    assert_eq!(db.host().next_due_ms(), None);

    // `core/event` is read by no sleep planner, so only the old type can make core-sleep run.
    retype(&db, &id, "2026-10-12", "all", "core/event");
    let ran = db
        .recompute_pending(true)
        .unwrap()
        .expect("something is due");
    assert!(
        ran.result.planned.iter().any(|p| p == "core-sleep"),
        "planned: {:?}",
        ran.result.planned
    );
    settle(&db);

    // And back: the new type's plugin runs, too. A no-op reports nothing.
    retype(&db, &id, "2026-10-12", "all", NIGHT);
    let ran = db
        .recompute_pending(true)
        .unwrap()
        .expect("something is due");
    assert!(ran.result.planned.iter().any(|p| p == "core-sleep"));
    settle(&db);
    retype(&db, &id, "2026-10-12", "all", NIGHT);
    assert_eq!(db.host().next_due_ms(), None);
}
