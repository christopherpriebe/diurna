//! Integration tests for typed item operations: CRUD, the occurrence query
//! and scoped edits. Actuals, notes, todos and the timer are seeded through
//! their typed APIs; plugin fields and exceptions have none yet, so the tests
//! seed and inspect them with small SQL helpers.

mod common;

use common::{add_field_as, d, fields, new_item, running_date, series};
use diurna_core::{Rule, Span};
use diurna_store::{EditScope, ItemEdit, NewItem, Store, StoreError, TypeChange};

fn count(s: &Store, sql: &str, p: impl rusqlite::Params) -> i64 {
    s.conn().query_row(sql, p, |r| r.get(0)).unwrap()
}

fn item_count(s: &Store) -> i64 {
    count(s, "SELECT COUNT(*) FROM items", [])
}

fn add_actual(s: &mut Store, id: &str, date: &str, start: i32, end: i32) {
    s.set_actual(id, d(date), Span::new(start, end)).unwrap();
}

fn actual_dates(s: &Store, id: &str) -> Vec<String> {
    let mut stmt = s
        .conn()
        .prepare("SELECT date FROM item_actuals WHERE item_id = ?1 ORDER BY date")
        .unwrap();
    let rows = stmt.query_map([id], |r| r.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

fn add_note(s: &mut Store, id: &str, date: Option<&str>, body: &str) {
    s.set_note(id, date.map(d), body).unwrap();
}

fn note(s: &Store, id: &str, date: Option<&str>) -> Option<String> {
    s.get_note(id, date.map(d)).unwrap()
}

fn note_dates(s: &Store, id: &str) -> Vec<String> {
    let mut stmt = s
        .conn()
        .prepare(
            "SELECT date FROM item_notes WHERE item_id = ?1 AND date IS NOT NULL ORDER BY date",
        )
        .unwrap();
    let rows = stmt.query_map([id], |r| r.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

/// Adds a todo whose text is `label`, linked to `block` (item id and date).
fn add_todo(s: &mut Store, label: &str, block: Option<(&str, &str)>) {
    match block {
        Some((id, date)) => s.add_todo_to_block(label, id, d(date)).unwrap(),
        None => s.add_todo(label).unwrap(),
    };
}

/// The block a todo (found by its text) is linked to: item id and date.
fn todo_link(s: &Store, label: &str) -> Option<(String, String)> {
    let todo = s
        .list_todos()
        .unwrap()
        .into_iter()
        .find(|t| t.text == label)
        .unwrap();
    todo.link.map(|l| (l.item_id, l.date.to_string()))
}

/// Starts a timer at a fixed instant; local midnight is epoch 0.
fn set_running(s: &mut Store, id: &str, date: &str) {
    s.start_timer(id, d(date), 1_700_000_000_000, |_| 0)
        .unwrap();
}

/// The `(plugin, key, phase)` that `add_field` stores fields under.
const DEFAULT_FIELD: (&str, &str, &str) = ("p", "k", "actual");

fn add_field(s: &Store, id: &str, date: Option<&str>, value: &str) {
    add_field_as(s, id, date, DEFAULT_FIELD, value);
}

fn field(date: Option<&str>, value: &str) -> (Option<String>, String) {
    (date.map(str::to_string), value.to_string())
}

fn exceptions(s: &Store, series: &str) -> Vec<(String, String, Option<String>)> {
    let mut stmt = s
        .conn()
        .prepare(
            "SELECT date, kind, detached_id FROM item_exceptions WHERE series_id = ?1 ORDER BY date",
        )
        .unwrap();
    let rows = stmt
        .query_map([series], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    rows.map(Result::unwrap).collect()
}

#[test]
fn items_crud_one_off() {
    let mut s = Store::open_in_memory().unwrap();
    let mut new = new_item("Dentist", "2026-10-11", 540, 45);
    new.source = Some("dentist/reminder".into());
    let id = s.create_item(&new).unwrap();

    let got = s.get_item(&id).unwrap().unwrap();
    assert_eq!(got.id, id);
    assert_eq!(got.type_id, "core/event");
    assert_eq!(got.title, "Dentist");
    assert_eq!(got.date, d("2026-10-11"));
    assert_eq!((got.start_min, got.dur_min), (540, 45));
    assert_eq!(got.recur, None);
    assert_eq!(got.until, None);
    assert_eq!(got.source.as_deref(), Some("dentist/reminder"));
    assert_eq!(got.running, None);
    assert!(!got.is_series());

    s.update_item(
        &id,
        &ItemEdit {
            title: Some("Dentist (moved)".into()),
            start_min: Some(600),
            dur_min: None,
        },
    )
    .unwrap();
    let got = s.get_item(&id).unwrap().unwrap();
    assert_eq!(got.title, "Dentist (moved)");
    assert_eq!(got.type_id, "core/event");
    assert_eq!((got.start_min, got.dur_min), (600, 45));

    s.delete_item(&id).unwrap();
    assert_eq!(s.get_item(&id).unwrap(), None);
}

#[test]
fn items_crud_series_roundtrip() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series(
            "Gym",
            "2026-10-05",
            Rule::Weekdays,
            Some("2026-12-31"),
        ))
        .unwrap();
    let got = s.get_item(&id).unwrap().unwrap();
    assert!(got.is_series());
    assert_eq!(got.recur, Some(Rule::Weekdays));
    assert_eq!(got.until, Some(d("2026-12-31")));
    assert_eq!(got.source, None);
}

#[test]
fn items_crud_errors() {
    let mut s = Store::open_in_memory().unwrap();
    assert_eq!(s.get_item("nope").unwrap(), None);
    assert!(matches!(
        s.update_item("nope", &ItemEdit::default()),
        Err(StoreError::ItemNotFound(id)) if id == "nope"
    ));
    assert!(matches!(
        s.delete_item("nope"),
        Err(StoreError::ItemNotFound(_))
    ));
    // Values the schema would refuse are refused first, with a typed error.
    assert!(matches!(
        s.create_item(&new_item("Bad", "2026-10-11", 540, -1)),
        Err(StoreError::InvalidInput {
            field: "dur_min",
            ..
        })
    ));
    let id = s
        .create_item(&new_item("Ok", "2026-10-11", 540, 30))
        .unwrap();
    let bad = ItemEdit {
        start_min: Some(-5),
        ..ItemEdit::default()
    };
    assert!(matches!(
        s.update_item(&id, &bad),
        Err(StoreError::InvalidInput {
            field: "start_min",
            ..
        })
    ));
    assert_eq!(s.get_item(&id).unwrap().unwrap().start_min, 540);
}

/// Asserts that `result` failed with `InvalidInput` on `field`.
fn invalid<T: std::fmt::Debug>(result: Result<T, StoreError>, field: &str) {
    match result {
        Err(StoreError::InvalidInput { field: got, reason }) => {
            assert_eq!(got, field);
            assert!(!reason.is_empty());
        }
        other => panic!("{field}: expected InvalidInput, got {other:?}"),
    }
}

#[test]
fn items_span_limits_refuse_values_the_calendar_cannot_show() {
    let mut s = Store::open_in_memory().unwrap();
    invalid(
        s.create_item(&new_item("Long", "2026-10-11", 540, 1441)),
        "dur_min",
    );
    invalid(
        s.create_item(&new_item("Late", "2026-10-11", 2880, 30)),
        "start_min",
    );
    invalid(
        s.create_item_with_plan(&new_item("Long", "2026-10-11", 540, 5000), "p", &[], None),
        "dur_min",
    );
    invalid(
        s.create_item(&new_item("Tail", "2026-10-11", 1500, 1440)),
        "dur_min",
    );
    s.create_item(&new_item("Fits", "2026-10-11", 1500, 1380))
        .unwrap();
    assert_eq!(item_count(&s), 1);

    // A whole day, a midnight-crossing item and a night filed past midnight
    // (00:30 is 1470 in the evening's frame) are all fine.
    let day = s
        .create_item(&new_item("All day", "2026-10-11", 0, 1440))
        .unwrap();
    s.create_item(&new_item("Late run", "2026-10-11", 1400, 1440))
        .unwrap();
    let night = s
        .create_item(&new_item("Night", "2026-10-11", 1470, 480))
        .unwrap();
    s.create_item(&new_item("Edge", "2026-10-11", 2879, 0))
        .unwrap();
    // The latest start is 2879, even for an item with no duration.
    invalid(
        s.create_item(&new_item("Past edge", "2026-10-11", 2880, 0)),
        "start_min",
    );

    // Edits are held to the same limits, and nothing changes on refusal.
    let long = ItemEdit {
        dur_min: Some(1441),
        ..ItemEdit::default()
    };
    invalid(s.update_item(&day, &long), "dur_min");
    let late = ItemEdit {
        start_min: Some(2880),
        ..ItemEdit::default()
    };
    invalid(s.update_item(&night, &late), "start_min");
    invalid(
        s.edit_occurrence(&day, d("2026-10-11"), EditScope::All, &long),
        "dur_min",
    );
    let item = s.get_item(&day).unwrap().unwrap();
    assert_eq!((item.start_min, item.dur_min), (0, 1440));
    // The span as a whole must end by the end of the next day (2880), or its
    // tail would not be drawn: 1500 + 1440 is refused, 1500 + 1380 is not.
    let full = ItemEdit {
        dur_min: Some(1440),
        start_min: Some(1500),
        ..ItemEdit::default()
    };
    invalid(s.update_item(&night, &full), "dur_min");
    invalid(
        s.edit_occurrence(&night, d("2026-10-11"), EditScope::All, &full),
        "dur_min",
    );
    let night_item = s.get_item(&night).unwrap().unwrap();
    assert_eq!((night_item.start_min, night_item.dur_min), (1470, 480));
    // An edit of one field is checked against the stored other one: the
    // night (1470, 480) cannot have its start moved to 2500.
    invalid(
        s.update_item(
            &night,
            &ItemEdit {
                start_min: Some(2500),
                ..ItemEdit::default()
            },
        ),
        "start_min",
    );
    s.update_item(
        &night,
        &ItemEdit {
            dur_min: Some(1380),
            start_min: Some(1500),
            ..ItemEdit::default()
        },
    )
    .unwrap();

    // A retype that places the item is checked too.
    let change = TypeChange {
        type_id: "core/block".into(),
        place: Some((d("2026-10-12"), 2880)),
    };
    invalid(
        s.set_item_type(&night, d("2026-10-11"), EditScope::All, &change),
        "start_min",
    );
}

#[test]
fn items_range_query_looks_back_over_midnight() {
    let mut s = Store::open_in_memory().unwrap();
    let sleep = s
        .create_item(&NewItem {
            type_id: "core/sleep".into(),
            ..series("Sleep", "2026-10-01", Rule::Daily, None)
        })
        .unwrap();
    // Re-plan the series as 23:30 to 07:00.
    s.update_item(
        &sleep,
        &ItemEdit {
            start_min: Some(1410),
            dur_min: Some(450),
            ..ItemEdit::default()
        },
    )
    .unwrap();

    let day = d("2026-10-11");
    let occ = s.occurrences(day, day).unwrap();
    let dates: Vec<_> = occ.iter().map(|o| o.date.to_string()).collect();
    assert_eq!(dates, ["2026-10-10", "2026-10-11"]);
    let last_night = &occ[0];
    assert_eq!(last_night.item_id, sleep);
    assert_eq!(last_night.title, "Sleep");
    assert_eq!(last_night.type_id, "core/sleep");
    assert_eq!(
        (last_night.planned.start, last_night.planned.end),
        (1410, 1860)
    );
    assert!(last_night.recurring);
}

#[test]
fn items_range_query_includes_a_series_on_its_last_day_through_the_lookback() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&NewItem {
            recur: Some(Rule::Daily),
            until: Some(d("2026-10-10")),
            ..new_item("Sleep", "2026-10-01", 1410, 450)
        })
        .unwrap();

    // The last night starts on the 10th and ends on the 11th, so a query for
    // the 11th alone sees its tail although the series ends the day before.
    let occ = s.occurrences(d("2026-10-11"), d("2026-10-11")).unwrap();
    assert_eq!(occ.len(), 1);
    assert_eq!(occ[0].item_id, id);
    assert_eq!(occ[0].date, d("2026-10-10"));
    assert_eq!(occ[0].planned, Span::new(1410, 1860));
    assert!(occ[0].recurring);
}

#[test]
fn items_range_query_orders_and_includes_one_offs() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series(
            "Gym",
            "2026-10-05",
            Rule::Daily,
            Some("2026-10-12"),
        ))
        .unwrap();
    let late = s
        .create_item(&new_item("Late", "2026-10-10", 1300, 30))
        .unwrap();
    let early = s
        .create_item(&new_item("Early", "2026-10-10", 60, 30))
        .unwrap();
    s.create_item(&new_item("Before", "2026-10-08", 60, 30))
        .unwrap();
    s.create_item(&new_item("After", "2026-10-13", 60, 30))
        .unwrap();

    let occ = s.occurrences(d("2026-10-10"), d("2026-10-12")).unwrap();
    let got: Vec<_> = occ
        .iter()
        .map(|o| {
            (
                o.date.to_string(),
                o.planned.start,
                o.item_id.clone(),
                o.recurring,
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("2026-10-09".to_string(), 1080, gym.clone(), true),
            ("2026-10-10".to_string(), 60, early, false),
            ("2026-10-10".to_string(), 1080, gym.clone(), true),
            ("2026-10-10".to_string(), 1300, late, false),
            ("2026-10-11".to_string(), 1080, gym.clone(), true),
            ("2026-10-12".to_string(), 1080, gym, true),
        ]
    );
    assert!(s
        .occurrences(d("2026-10-12"), d("2026-10-10"))
        .unwrap()
        .is_empty());
}

#[test]
fn items_range_query_honours_exceptions() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    s.skip(&gym, d("2026-10-11")).unwrap();
    let copy = s
        .edit_occurrence(
            &gym,
            d("2026-10-12"),
            EditScope::This,
            &ItemEdit {
                title: Some("Gym (long)".into()),
                ..ItemEdit::default()
            },
        )
        .unwrap();

    let occ = s.occurrences(d("2026-10-11"), d("2026-10-13")).unwrap();
    let got: Vec<_> = occ
        .iter()
        .map(|o| (o.date.to_string(), o.item_id.clone(), o.recurring))
        .collect();
    assert_eq!(
        got,
        [
            ("2026-10-10".to_string(), gym.clone(), true),
            ("2026-10-12".to_string(), copy, false),
            ("2026-10-13".to_string(), gym, true),
        ]
    );
}

#[test]
fn items_range_query_reports_malformed_rows() {
    // An impossible date passes the schema's shape check.
    let mut s = Store::open_in_memory().unwrap();
    s.conn()
        .execute(
            "INSERT INTO items (id, type_id, title, date, start_min, dur_min)
             VALUES ('bad', 'core/event', 'Bad', '2026-02-30', 60, 30)",
            [],
        )
        .unwrap();
    s.create_item(&new_item("Fine", "2026-02-11", 60, 30))
        .unwrap();
    match s.occurrences(d("2026-02-01"), d("2026-03-05")) {
        Err(StoreError::MalformedRow { table, key, .. }) => {
            assert_eq!((table, key.as_str()), ("items", "bad"));
        }
        other => panic!("expected MalformedRow, got {other:?}"),
    }
    assert!(matches!(
        s.get_item("bad"),
        Err(StoreError::MalformedRow { .. })
    ));
}

#[test]
fn items_range_query_reports_malformed_exceptions() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-01-01", Rule::Daily, None))
        .unwrap();
    s.conn()
        .execute(
            "INSERT INTO item_exceptions (series_id, date, kind) VALUES (?1, '2026-02-30', 'skip')",
            [&gym],
        )
        .unwrap();
    match s.occurrences(d("2026-02-01"), d("2026-03-05")) {
        Err(StoreError::MalformedRow { table, .. }) => assert_eq!(table, "item_exceptions"),
        other => panic!("expected MalformedRow, got {other:?}"),
    }
}

/// A daily series with a series note, plus data on the 5th and 6th.
fn busy_series(s: &mut Store) -> String {
    let id = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    add_note(s, &id, None, "series note");
    add_note(s, &id, Some("2026-10-05"), "day note");
    add_actual(s, &id, "2026-10-05", 1085, 1150);
    add_actual(s, &id, "2026-10-06", 1080, 1140);
    set_running(s, &id, "2026-10-05");
    add_todo(s, "t5", Some((&id, "2026-10-05")));
    add_todo(s, "t6", Some((&id, "2026-10-06")));
    add_field(s, &id, None, "100");
    add_field(s, &id, Some("2026-10-05"), "105");
    add_field(s, &id, Some("2026-10-06"), "106");
    id
}

#[test]
fn items_scope_this_detaches_one_occurrence() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    let edit = ItemEdit {
        title: Some("Gym (long)".into()),
        dur_min: Some(90),
        ..ItemEdit::default()
    };
    let copy = s
        .edit_occurrence(&gym, d("2026-10-05"), EditScope::This, &edit)
        .unwrap();
    assert_ne!(copy, gym);

    let item = s.get_item(&copy).unwrap().unwrap();
    assert!(!item.is_series());
    assert_eq!(item.date, d("2026-10-05"));
    assert_eq!(item.until, None);
    assert_eq!(item.title, "Gym (long)");
    assert_eq!((item.start_min, item.dur_min), (1080, 90));
    assert_eq!(item.type_id, "core/event");
    // The series is untouched apart from the exception.
    let series_row = s.get_item(&gym).unwrap().unwrap();
    assert_eq!((series_row.title.as_str(), series_row.dur_min), ("Gym", 60));
    assert_eq!(
        exceptions(&s, &gym),
        [("2026-10-05".into(), "detached".into(), Some(copy.clone()))]
    );

    // Per-day data moved to the copy; the 6th stays with the series.
    assert_eq!(actual_dates(&s, &copy), ["2026-10-05"]);
    assert_eq!(actual_dates(&s, &gym), ["2026-10-06"]);
    assert_eq!(
        note(&s, &copy, None).as_deref(),
        Some("series note\n\nday note")
    );
    assert_eq!(note(&s, &gym, Some("2026-10-05")), None);
    assert_eq!(note(&s, &gym, None).as_deref(), Some("series note"));
    assert_eq!(running_date(&s, &copy).as_deref(), Some("2026-10-05"));
    assert_eq!(running_date(&s, &gym), None);
    assert_eq!(
        todo_link(&s, "t5"),
        Some((copy.clone(), "2026-10-05".into()))
    );
    assert_eq!(
        todo_link(&s, "t6"),
        Some((gym.clone(), "2026-10-06".into()))
    );
    // Series-level fields are copied, the day's fields move.
    assert_eq!(
        fields(&s, &copy),
        [field(None, "100"), field(Some("2026-10-05"), "105")]
    );
    assert_eq!(
        fields(&s, &gym),
        [field(None, "100"), field(Some("2026-10-06"), "106")]
    );
}

#[test]
fn items_scope_this_without_day_note_copies_series_note_only() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    let copy = s
        .edit_occurrence(&gym, d("2026-10-06"), EditScope::This, &ItemEdit::default())
        .unwrap();
    assert_eq!(note(&s, &copy, None).as_deref(), Some("series note"));
    // Detaching again, or skipping, a detached day is refused.
    assert!(matches!(
        s.edit_occurrence(&gym, d("2026-10-06"), EditScope::This, &ItemEdit::default()),
        Err(StoreError::NotAnOccurrence { .. })
    ));
}

#[test]
fn items_scope_on_one_off_edits_in_place() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Once", "2026-10-05", 60, 30))
        .unwrap();
    for scope in [EditScope::This, EditScope::Future, EditScope::All] {
        let edit = ItemEdit {
            title: Some(format!("{scope:?}")),
            ..ItemEdit::default()
        };
        let got = s
            .edit_occurrence(&id, d("2026-10-05"), scope, &edit)
            .unwrap();
        assert_eq!(got, id);
    }
    assert_eq!(item_count(&s), 1);
    assert_eq!(s.get_item(&id).unwrap().unwrap().title, "All");
}

#[test]
fn items_scope_future_splits_the_series() {
    let mut s = Store::open_in_memory().unwrap();
    let old = s
        .create_item(&series(
            "Gym",
            "2026-10-01",
            Rule::Daily,
            Some("2026-10-20"),
        ))
        .unwrap();
    add_note(&mut s, &old, None, "series note");
    add_note(&mut s, &old, Some("2026-10-02"), "early");
    add_note(&mut s, &old, Some("2026-10-06"), "late");
    add_actual(&mut s, &old, "2026-10-02", 1080, 1100);
    add_actual(&mut s, &old, "2026-10-06", 1080, 1140);
    set_running(&mut s, &old, "2026-10-07");
    add_todo(&mut s, "early", Some((&old, "2026-10-04")));
    add_todo(&mut s, "late", Some((&old, "2026-10-09")));
    s.skip(&old, d("2026-10-03")).unwrap();
    s.skip(&old, d("2026-10-08")).unwrap();
    let detached = s
        .edit_occurrence(&old, d("2026-10-12"), EditScope::This, &ItemEdit::default())
        .unwrap();

    let edit = ItemEdit {
        dur_min: Some(120),
        ..ItemEdit::default()
    };
    let new = s
        .edit_occurrence(&old, d("2026-10-05"), EditScope::Future, &edit)
        .unwrap();
    assert_ne!(new, old);

    let old_row = s.get_item(&old).unwrap().unwrap();
    assert_eq!(old_row.until, Some(d("2026-10-04")));
    assert_eq!(old_row.date, d("2026-10-01"));
    assert_eq!(old_row.dur_min, 60);

    let new_row = s.get_item(&new).unwrap().unwrap();
    assert_eq!(new_row.date, d("2026-10-05"));
    assert_eq!(new_row.until, Some(d("2026-10-20")));
    assert_eq!(new_row.recur, Some(Rule::Daily));
    assert_eq!(new_row.dur_min, 120);
    assert_eq!(new_row.title, "Gym");

    assert_eq!(actual_dates(&s, &old), ["2026-10-02"]);
    assert_eq!(actual_dates(&s, &new), ["2026-10-06"]);
    assert_eq!(note_dates(&s, &old), ["2026-10-02"]);
    assert_eq!(note_dates(&s, &new), ["2026-10-06"]);
    assert_eq!(note(&s, &new, None).as_deref(), Some("series note"));
    assert_eq!(note(&s, &old, None).as_deref(), Some("series note"));
    assert_eq!(
        exceptions(&s, &old),
        [("2026-10-03".into(), "skip".into(), None)]
    );
    assert_eq!(
        exceptions(&s, &new),
        [
            ("2026-10-08".into(), "skip".into(), None),
            ("2026-10-12".into(), "detached".into(), Some(detached)),
        ]
    );
    assert_eq!(running_date(&s, &old), None);
    assert_eq!(running_date(&s, &new).as_deref(), Some("2026-10-07"));
    assert_eq!(todo_link(&s, "early"), Some((old, "2026-10-04".into())));
    assert_eq!(todo_link(&s, "late"), Some((new, "2026-10-09".into())));
}

#[test]
fn items_scope_future_moves_the_timer_and_todo_of_the_cut_day() {
    let mut s = Store::open_in_memory().unwrap();
    let old = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    set_running(&mut s, &old, "2026-10-05");
    add_todo(&mut s, "on the cut", Some((&old, "2026-10-05")));
    add_todo(&mut s, "before the cut", Some((&old, "2026-10-04")));

    let edit = ItemEdit {
        dur_min: Some(120),
        ..ItemEdit::default()
    };
    let new = s
        .edit_occurrence(&old, d("2026-10-05"), EditScope::Future, &edit)
        .unwrap();
    assert_ne!(new, old);

    // The cut day itself belongs to the new series.
    assert_eq!(running_date(&s, &old), None);
    assert_eq!(running_date(&s, &new).as_deref(), Some("2026-10-05"));
    assert_eq!(
        todo_link(&s, "on the cut"),
        Some((new, "2026-10-05".into()))
    );
    assert_eq!(
        todo_link(&s, "before the cut"),
        Some((old, "2026-10-04".into()))
    );
}

#[test]
fn items_scope_future_on_series_start_edits_the_series() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    let edit = ItemEdit {
        title: Some("Gym v2".into()),
        ..ItemEdit::default()
    };
    let got = s
        .edit_occurrence(&id, d("2026-10-01"), EditScope::Future, &edit)
        .unwrap();
    assert_eq!(got, id);
    assert_eq!(item_count(&s), 1);
    let row = s.get_item(&id).unwrap().unwrap();
    assert_eq!(row.title, "Gym v2");
    assert_eq!(row.until, None);
}

#[test]
fn items_scope_all_edits_the_series() {
    let mut s = Store::open_in_memory().unwrap();
    let id = busy_series(&mut s);
    let edit = ItemEdit {
        start_min: Some(600),
        ..ItemEdit::default()
    };
    let got = s
        .edit_occurrence(&id, d("2026-10-06"), EditScope::All, &edit)
        .unwrap();
    assert_eq!(got, id);
    assert_eq!(item_count(&s), 1);
    let row = s.get_item(&id).unwrap().unwrap();
    assert_eq!((row.type_id.as_str(), row.start_min), ("core/event", 600));
    assert!(exceptions(&s, &id).is_empty());
}

#[test]
fn items_scope_rejects_dates_that_are_not_occurrences() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series(
            "Gym",
            "2026-10-05",
            Rule::Weekly,
            Some("2026-10-31"),
        ))
        .unwrap();
    for scope in [EditScope::This, EditScope::Future] {
        for date in ["2026-10-04", "2026-10-06", "2026-11-02"] {
            assert!(
                matches!(
                    s.edit_occurrence(&id, d(date), scope, &ItemEdit::default()),
                    Err(StoreError::NotAnOccurrence { .. })
                ),
                "{scope:?} {date}"
            );
        }
    }
    assert!(matches!(
        s.edit_occurrence(
            "nope",
            d("2026-10-05"),
            EditScope::All,
            &ItemEdit::default()
        ),
        Err(StoreError::ItemNotFound(_))
    ));
    assert_eq!(item_count(&s), 1);
}

#[test]
fn items_scope_edit_rolls_back_on_error() {
    let mut s = Store::open_in_memory().unwrap();
    let id = busy_series(&mut s);
    let bad = ItemEdit {
        dur_min: Some(-1),
        ..ItemEdit::default()
    };
    for (scope, date) in [
        (EditScope::This, "2026-10-05"),
        (EditScope::Future, "2026-10-05"),
        (EditScope::All, "2026-10-05"),
    ] {
        let result = s.edit_occurrence(&id, d(date), scope, &bad);
        assert!(
            matches!(
                result,
                Err(StoreError::InvalidInput {
                    field: "dur_min",
                    ..
                })
            ),
            "{scope:?}"
        );
        // Nothing moved, nothing created.
        assert_eq!(item_count(&s), 1, "{scope:?}");
        assert!(exceptions(&s, &id).is_empty(), "{scope:?}");
        assert_eq!(s.get_item(&id).unwrap().unwrap().until, None);
        assert_eq!(actual_dates(&s, &id), ["2026-10-05", "2026-10-06"]);
        assert_eq!(running_date(&s, &id).as_deref(), Some("2026-10-05"));
        assert_eq!(todo_link(&s, "t5"), Some((id.clone(), "2026-10-05".into())));
        assert_eq!(
            note(&s, &id, Some("2026-10-05")).as_deref(),
            Some("day note")
        );
    }
}

#[test]
fn items_move_single_moves_actual_timer_and_todos() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Once", "2026-10-05", 60, 30))
        .unwrap();
    add_actual(&mut s, &id, "2026-10-05", 65, 100);
    set_running(&mut s, &id, "2026-10-05");
    add_todo(&mut s, "t", Some((&id, "2026-10-05")));
    add_todo(&mut s, "free", None);

    s.move_single(&id, d("2026-10-09")).unwrap();

    assert_eq!(s.get_item(&id).unwrap().unwrap().date, d("2026-10-09"));
    assert_eq!(actual_dates(&s, &id), ["2026-10-09"]);
    assert_eq!(running_date(&s, &id).as_deref(), Some("2026-10-09"));
    assert_eq!(todo_link(&s, "t"), Some((id.clone(), "2026-10-09".into())));
    assert_eq!(todo_link(&s, "free"), None);
}

#[test]
fn items_move_single_refuses_series_and_unknown_ids() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    assert!(matches!(
        s.move_single(&gym, d("2026-10-09")),
        Err(StoreError::IsASeries(_))
    ));
    assert!(matches!(
        s.move_single("nope", d("2026-10-09")),
        Err(StoreError::ItemNotFound(_))
    ));
}

#[test]
fn items_move_single_moves_a_detached_occurrence() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    let copy = s
        .edit_occurrence(&gym, d("2026-10-05"), EditScope::This, &ItemEdit::default())
        .unwrap();
    s.move_single(&copy, d("2026-10-07")).unwrap();
    let occ = s.occurrences(d("2026-10-05"), d("2026-10-07")).unwrap();
    let moved: Vec<_> = occ
        .iter()
        .filter(|o| o.item_id == copy)
        .map(|o| o.date.to_string())
        .collect();
    assert_eq!(moved, ["2026-10-07"]);
    assert_eq!(
        todo_link(&s, "t5"),
        Some((copy.clone(), "2026-10-07".into()))
    );
    assert_eq!(
        fields(&s, &copy),
        [field(None, "100"), field(Some("2026-10-07"), "105")]
    );
}

#[test]
fn items_skip_removes_the_occurrence_and_its_data() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    s.skip(&gym, d("2026-10-05")).unwrap();

    assert_eq!(
        exceptions(&s, &gym),
        [("2026-10-05".into(), "skip".into(), None)]
    );
    assert_eq!(actual_dates(&s, &gym), ["2026-10-06"]);
    assert_eq!(note(&s, &gym, Some("2026-10-05")), None);
    assert_eq!(note(&s, &gym, None).as_deref(), Some("series note"));
    assert_eq!(
        fields(&s, &gym),
        [field(None, "100"), field(Some("2026-10-06"), "106")]
    );
    assert_eq!(running_date(&s, &gym), None);
    assert_eq!(todo_link(&s, "t5"), None);
    assert_eq!(
        todo_link(&s, "t6"),
        Some((gym.clone(), "2026-10-06".into()))
    );
    // The todo itself survives.
    assert_eq!(count(&s, "SELECT COUNT(*) FROM todos", []), 2);
    let dates: Vec<_> = s
        .occurrences(d("2026-10-05"), d("2026-10-06"))
        .unwrap()
        .iter()
        .map(|o| o.date.to_string())
        .collect();
    assert_eq!(dates, ["2026-10-04", "2026-10-06"]);

    assert!(matches!(
        s.skip(&gym, d("2026-10-05")),
        Err(StoreError::NotAnOccurrence { .. })
    ));
}

#[test]
fn items_skip_needs_a_series() {
    let mut s = Store::open_in_memory().unwrap();
    let once = s
        .create_item(&new_item("Once", "2026-10-05", 60, 30))
        .unwrap();
    assert!(matches!(
        s.skip(&once, d("2026-10-05")),
        Err(StoreError::NotASeries(_))
    ));
    assert!(matches!(
        s.skip("nope", d("2026-10-05")),
        Err(StoreError::ItemNotFound(_))
    ));
}

#[test]
fn items_restore_undoes_a_detach() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    let copy = s
        .edit_occurrence(
            &gym,
            d("2026-10-05"),
            EditScope::This,
            &ItemEdit {
                title: Some("Changed".into()),
                ..ItemEdit::default()
            },
        )
        .unwrap();
    // The copy was moved to another day in the meantime; the actual follows.
    s.move_single(&copy, d("2026-10-08")).unwrap();

    let restored = s.restore(&copy).unwrap();
    assert_eq!(restored.series_id, gym);
    assert_eq!(restored.date, d("2026-10-05"));

    assert_eq!(s.get_item(&copy).unwrap(), None);
    assert!(exceptions(&s, &gym).is_empty());
    assert_eq!(actual_dates(&s, &gym), ["2026-10-05", "2026-10-06"]);
    assert_eq!(
        todo_link(&s, "t5"),
        Some((gym.clone(), "2026-10-05".into()))
    );
    // Dated fields and the timer come back too; the copy's merged note
    // becomes the day note again, without repeating the series note.
    assert_eq!(
        fields(&s, &gym),
        [
            field(None, "100"),
            field(Some("2026-10-05"), "105"),
            field(Some("2026-10-06"), "106")
        ]
    );
    assert_eq!(running_date(&s, &gym).as_deref(), Some("2026-10-05"));
    assert_eq!(
        note(&s, &gym, Some("2026-10-05")).as_deref(),
        Some("day note")
    );
    assert_eq!(note(&s, &gym, None).as_deref(), Some("series note"));
    let dates: Vec<_> = s
        .occurrences(d("2026-10-05"), d("2026-10-05"))
        .unwrap()
        .iter()
        .map(|o| (o.date.to_string(), o.item_id.clone()))
        .collect();
    assert_eq!(
        dates,
        [
            ("2026-10-04".to_string(), gym.clone()),
            ("2026-10-05".to_string(), gym)
        ]
    );
}

#[test]
fn items_restore_requires_a_detached_copy() {
    let mut s = Store::open_in_memory().unwrap();
    let once = s
        .create_item(&new_item("Once", "2026-10-05", 60, 30))
        .unwrap();
    assert!(matches!(s.restore(&once), Err(StoreError::NotDetached(_))));
    assert!(matches!(s.restore("nope"), Err(StoreError::NotDetached(_))));
}

#[test]
fn items_restore_after_the_series_was_split() {
    let mut s = Store::open_in_memory().unwrap();
    let old = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    let copy = s
        .edit_occurrence(&old, d("2026-10-10"), EditScope::This, &ItemEdit::default())
        .unwrap();
    let new = s
        .edit_occurrence(
            &old,
            d("2026-10-07"),
            EditScope::Future,
            &ItemEdit::default(),
        )
        .unwrap();
    let restored = s.restore(&copy).unwrap();
    assert_eq!(restored.series_id, new);
    assert!(exceptions(&s, &new).is_empty());
}

#[test]
fn items_delete_series_removes_detached_copies() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    let copy = s
        .edit_occurrence(&gym, d("2026-10-05"), EditScope::This, &ItemEdit::default())
        .unwrap();
    let other = s
        .create_item(&new_item("Other", "2026-10-05", 60, 30))
        .unwrap();
    let other_series = s
        .create_item(&series("Run", "2026-10-01", Rule::Daily, None))
        .unwrap();
    s.skip(&other_series, d("2026-10-02")).unwrap();

    s.delete_item(&gym).unwrap();

    assert_eq!(s.get_item(&gym).unwrap(), None);
    assert_eq!(s.get_item(&copy).unwrap(), None);
    assert!(s.get_item(&other).unwrap().is_some());
    assert_eq!(item_count(&s), 2);
    assert_eq!(count(&s, "SELECT COUNT(*) FROM item_exceptions", []), 1);
    assert_eq!(count(&s, "SELECT COUNT(*) FROM item_actuals", []), 0);
    assert_eq!(count(&s, "SELECT COUNT(*) FROM item_notes", []), 0);
    // Todos survive but are unlinked.
    assert_eq!(count(&s, "SELECT COUNT(*) FROM todos", []), 2);
    assert_eq!(todo_link(&s, "t5"), None);
    assert_eq!(todo_link(&s, "t6"), None);
}

#[test]
fn items_detached_types_lists_the_types_of_the_copies() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    assert_eq!(s.detached_types(&gym).unwrap(), Vec::<String>::new());

    let first = s
        .edit_occurrence(&gym, d("2026-10-05"), EditScope::This, &ItemEdit::default())
        .unwrap();
    let second = s
        .edit_occurrence(&gym, d("2026-10-06"), EditScope::This, &ItemEdit::default())
        .unwrap();
    let third = s
        .edit_occurrence(&gym, d("2026-10-07"), EditScope::This, &ItemEdit::default())
        .unwrap();
    let to_block = TypeChange {
        type_id: "core/block".into(),
        place: None,
    };
    s.set_item_type(&first, d("2026-10-05"), EditScope::All, &to_block)
        .unwrap();
    s.set_item_type(&second, d("2026-10-06"), EditScope::All, &to_block)
        .unwrap();
    let to_other = TypeChange {
        type_id: "run/long".into(),
        place: None,
    };
    s.set_item_type(&third, d("2026-10-07"), EditScope::All, &to_other)
        .unwrap();

    // Distinct, sorted, and the series' own type is not among them.
    assert_eq!(
        s.detached_types(&gym).unwrap(),
        ["core/block".to_string(), "run/long".to_string()]
    );
    assert_eq!(s.detached_types("nope").unwrap(), Vec::<String>::new());
    // A copy has none of its own.
    assert_eq!(s.detached_types(&first).unwrap(), Vec::<String>::new());
}

#[test]
fn items_delete_detached_copy_keeps_the_occurrence_gone() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    let copy = s
        .edit_occurrence(&gym, d("2026-10-05"), EditScope::This, &ItemEdit::default())
        .unwrap();
    s.delete_item(&copy).unwrap();
    let dates: Vec<_> = s
        .occurrences(d("2026-10-05"), d("2026-10-05"))
        .unwrap()
        .iter()
        .map(|o| o.date.to_string())
        .collect();
    assert_eq!(dates, ["2026-10-04"]);
}

#[test]
fn items_range_query_includes_one_off_crossing_midnight_from_the_day_before() {
    let mut s = Store::open_in_memory().unwrap();
    // 23:00 to 01:00 on the 10th: its tail is visible on the 11th.
    let night = s
        .create_item(&new_item("Night", "2026-10-10", 1380, 120))
        .unwrap();
    s.create_item(&new_item("Too early", "2026-10-09", 1380, 120))
        .unwrap();

    let occ = s.occurrences(d("2026-10-11"), d("2026-10-11")).unwrap();
    assert_eq!(occ.len(), 1);
    assert_eq!(occ[0].item_id, night);
    assert_eq!(occ[0].date, d("2026-10-10"));
    assert_eq!((occ[0].planned.start, occ[0].planned.end), (1380, 1500));
    assert!(!occ[0].recurring);
}

#[test]
fn items_scope_future_moves_dated_fields_with_the_split() {
    let mut s = Store::open_in_memory().unwrap();
    let old = busy_series(&mut s);
    let new = s
        .edit_occurrence(
            &old,
            d("2026-10-06"),
            EditScope::Future,
            &ItemEdit::default(),
        )
        .unwrap();
    assert_eq!(
        fields(&s, &old),
        [field(None, "100"), field(Some("2026-10-05"), "105")]
    );
    assert_eq!(
        fields(&s, &new),
        [field(None, "100"), field(Some("2026-10-06"), "106")]
    );
}

#[test]
fn items_scope_future_without_earlier_occurrence_edits_in_place() {
    let mut s = Store::open_in_memory().unwrap();
    // 2026-10-03 is a Saturday, so the series' first rule day is Monday the
    // 5th: nothing precedes it, and splitting there would leave an empty stub.
    let work = s
        .create_item(&series("Work", "2026-10-03", Rule::Weekdays, None))
        .unwrap();
    let edit = ItemEdit {
        title: Some("Work v2".into()),
        ..ItemEdit::default()
    };
    let got = s
        .edit_occurrence(&work, d("2026-10-05"), EditScope::Future, &edit)
        .unwrap();
    assert_eq!(got, work);
    assert_eq!(item_count(&s), 1);
    let row = s.get_item(&work).unwrap().unwrap();
    assert_eq!((row.title.as_str(), row.until), ("Work v2", None));
    assert_eq!(row.date, d("2026-10-03"));

    // The next day does have an earlier occurrence, so it splits.
    let new = s
        .edit_occurrence(&work, d("2026-10-06"), EditScope::Future, &edit)
        .unwrap();
    assert_ne!(new, work);
}

#[test]
fn items_move_occurrence_detaches_and_moves_in_one_step() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    let moved = s
        .move_occurrence(&gym, d("2026-10-05"), d("2026-10-08"))
        .unwrap();
    assert_ne!(moved, gym);
    let row = s.get_item(&moved).unwrap().unwrap();
    assert_eq!((row.date, row.recur), (d("2026-10-08"), None));
    assert_eq!(actual_dates(&s, &moved), ["2026-10-08"]);
    assert_eq!(running_date(&s, &moved).as_deref(), Some("2026-10-08"));
    assert_eq!(
        todo_link(&s, "t5"),
        Some((moved.clone(), "2026-10-08".into()))
    );
    assert_eq!(
        exceptions(&s, &gym),
        [("2026-10-05".into(), "detached".into(), Some(moved))]
    );
    // The 5th no longer shows the series.
    let on_5th: Vec<_> = s
        .occurrences(d("2026-10-05"), d("2026-10-05"))
        .unwrap()
        .iter()
        .map(|o| o.date.to_string())
        .collect();
    assert_eq!(on_5th, ["2026-10-04"]);
    assert!(matches!(
        s.move_occurrence(&gym, d("2026-10-05"), d("2026-10-09")),
        Err(StoreError::NotAnOccurrence { .. })
    ));
}

#[test]
fn items_move_occurrence_on_a_one_off_moves_it() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Once", "2026-10-05", 60, 30))
        .unwrap();
    add_actual(&mut s, &id, "2026-10-05", 65, 100);
    let got = s
        .move_occurrence(&id, d("2026-10-05"), d("2026-10-09"))
        .unwrap();
    assert_eq!(got, id);
    assert_eq!(s.get_item(&id).unwrap().unwrap().date, d("2026-10-09"));
    assert_eq!(actual_dates(&s, &id), ["2026-10-09"]);
    assert_eq!(item_count(&s), 1);
}

#[test]
fn items_move_occurrence_rolls_back_when_the_move_fails() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    // Make any date change fail after the detach has already happened.
    s.conn()
        .execute_batch(
            "CREATE TRIGGER no_moves BEFORE UPDATE OF date ON items
             BEGIN SELECT RAISE(ABORT, 'no moves'); END;",
        )
        .unwrap();
    let result = s.move_occurrence(&gym, d("2026-10-05"), d("2026-10-08"));
    assert!(matches!(result, Err(StoreError::Sqlite(_))));
    assert_eq!(item_count(&s), 1);
    assert!(exceptions(&s, &gym).is_empty());
    assert_eq!(actual_dates(&s, &gym), ["2026-10-05", "2026-10-06"]);
    assert_eq!(todo_link(&s, "t5"), Some((gym, "2026-10-05".into())));
}

#[test]
fn items_move_and_edit_occurrence_is_the_two_calls_in_one_step() {
    let edit = ItemEdit {
        start_min: Some(570),
        ..ItemEdit::default()
    };
    // The two calls it replaces, on one store...
    let mut two = Store::open_in_memory().unwrap();
    let gym2 = busy_series(&mut two);
    let moved2 = two
        .move_occurrence(&gym2, d("2026-10-05"), d("2026-10-08"))
        .unwrap();
    two.edit_occurrence(&moved2, d("2026-10-08"), EditScope::This, &edit)
        .unwrap();

    // ... and the one call, on another that starts the same.
    let mut one = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut one);
    let before = common::snapshot(&one);
    let steps = common::undo_step_count(&one);
    let moved = one
        .move_and_edit_occurrence(&gym, d("2026-10-05"), d("2026-10-08"), &edit)
        .unwrap();
    assert_ne!(moved, gym);
    assert_eq!(common::undo_step_count(&one), steps + 1);
    assert_eq!(one.next_undo_label().unwrap().as_deref(), Some("Move item"));

    let row = one.get_item(&moved).unwrap().unwrap();
    assert_eq!(
        (row.date, row.recur, row.start_min),
        (d("2026-10-08"), None, 570)
    );
    let row2 = two.get_item(&moved2).unwrap().unwrap();
    assert_eq!(
        (row.date, row.start_min, row.dur_min),
        (row2.date, row2.start_min, row2.dur_min)
    );
    assert_eq!(actual_dates(&one, &moved), actual_dates(&two, &moved2));
    assert_eq!(running_date(&one, &moved), running_date(&two, &moved2));
    assert_eq!(
        exceptions(&one, &gym),
        [("2026-10-05".into(), "detached".into(), Some(moved.clone()))]
    );
    assert_eq!(todo_link(&one, "t5"), Some((moved, "2026-10-08".into())));

    // One undo puts the series back exactly.
    one.undo().unwrap().unwrap();
    assert_eq!(common::snapshot(&one), before);
}

#[test]
fn items_move_and_edit_occurrence_on_a_one_off_edits_and_moves_it() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Once", "2026-10-05", 60, 30))
        .unwrap();
    let before = common::snapshot(&s);
    let edit = ItemEdit {
        start_min: Some(600),
        ..ItemEdit::default()
    };
    let got = s
        .move_and_edit_occurrence(&id, d("2026-10-05"), d("2026-10-09"), &edit)
        .unwrap();
    assert_eq!(got, id);
    let row = s.get_item(&id).unwrap().unwrap();
    assert_eq!((row.date, row.start_min), (d("2026-10-09"), 600));
    assert_eq!(item_count(&s), 1);
    s.undo().unwrap().unwrap();
    assert_eq!(common::snapshot(&s), before);
}

#[test]
fn items_move_and_edit_occurrence_rolls_back_when_the_edit_is_refused() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    let before = common::snapshot(&s);
    let steps = common::undo_step_count(&s);
    let bad = ItemEdit {
        start_min: Some(-5),
        ..ItemEdit::default()
    };
    let result = s.move_and_edit_occurrence(&gym, d("2026-10-05"), d("2026-10-08"), &bad);
    assert!(matches!(result, Err(StoreError::InvalidInput { .. })));
    // An end past the limit is refused after the detach and the move were made.
    let long = ItemEdit {
        dur_min: Some(1000),
        start_min: Some(2000),
        ..ItemEdit::default()
    };
    let result = s.move_and_edit_occurrence(&gym, d("2026-10-05"), d("2026-10-08"), &long);
    assert!(result.is_err());
    assert_eq!(common::snapshot(&s), before);
    assert_eq!(common::undo_step_count(&s), steps);
}

#[test]
fn items_move_and_edit_occurrence_needs_a_real_occurrence() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    s.skip(&gym, d("2026-10-07")).unwrap();
    let edit = ItemEdit {
        start_min: Some(600),
        ..ItemEdit::default()
    };
    assert!(matches!(
        s.move_and_edit_occurrence(&gym, d("2026-10-07"), d("2026-10-09"), &edit),
        Err(StoreError::NotAnOccurrence { .. })
    ));
}

#[test]
fn items_set_recur_none_keeps_a_timer_on_the_kept_day_and_undoes_in_one_step() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s); // a timer runs on the 5th
    let before = common::snapshot(&s);
    let steps = common::undo_step_count(&s);
    s.set_recur(&gym, d("2026-10-05"), None).unwrap();
    assert_eq!(running_date(&s, &gym).as_deref(), Some("2026-10-05"));
    s.undo().unwrap().unwrap();

    s.set_recur(&gym, d("2026-10-06"), None).unwrap();
    assert_eq!(running_date(&s, &gym), None);
    assert_eq!(common::undo_step_count(&s), steps + 1);
    s.undo().unwrap().unwrap();
    assert_eq!(common::snapshot(&s), before);
    assert_eq!(running_date(&s, &gym).as_deref(), Some("2026-10-05"));
}

#[test]
fn items_set_until_stops_a_timer_running_after_the_new_end() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s); // a timer runs on the 5th
                                   // The end day itself still exists: the timer stays.
    s.set_until(&gym, Some(d("2026-10-05"))).unwrap();
    assert_eq!(running_date(&s, &gym).as_deref(), Some("2026-10-05"));
    // Ending before it stops the timer without recording an actual for it.
    let actuals = actual_dates(&s, &gym);
    s.set_until(&gym, Some(d("2026-10-04"))).unwrap();
    assert_eq!(running_date(&s, &gym), None);
    assert_eq!(actual_dates(&s, &gym), actuals);
}

#[test]
fn items_set_until_stopping_a_timer_undoes_in_one_step() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    let steps = common::undo_step_count(&s);
    s.set_until(&gym, Some(d("2026-10-04"))).unwrap();
    assert_eq!(common::undo_step_count(&s), steps + 1);
    s.undo().unwrap().unwrap();
    assert_eq!(running_date(&s, &gym).as_deref(), Some("2026-10-05"));
    assert_eq!(s.get_item(&gym).unwrap().unwrap().until, None);
}

#[test]
fn items_set_until_ends_or_reopens_a_series() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Daily, None))
        .unwrap();
    s.set_until(&gym, Some(d("2026-10-10"))).unwrap();
    assert_eq!(
        s.get_item(&gym).unwrap().unwrap().until,
        Some(d("2026-10-10"))
    );
    let occ = s.occurrences(d("2026-10-10"), d("2026-10-12")).unwrap();
    assert_eq!(occ.len(), 2); // the 9th and 10th
    s.set_until(&gym, None).unwrap();
    assert_eq!(s.get_item(&gym).unwrap().unwrap().until, None);

    // An end before the start is refused, as is ending a one-off.
    assert!(matches!(
        s.set_until(&gym, Some(d("2026-10-04"))),
        Err(StoreError::InvalidUntil { .. })
    ));
    let once = s
        .create_item(&new_item("Once", "2026-10-05", 60, 30))
        .unwrap();
    assert!(matches!(
        s.set_until(&once, Some(d("2026-10-09"))),
        Err(StoreError::NotASeries(_))
    ));
    assert!(matches!(
        s.set_until("nope", None),
        Err(StoreError::ItemNotFound(_))
    ));
}

#[test]
fn items_set_series_start_clears_an_until_before_the_new_start() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series(
            "Gym",
            "2026-10-05",
            Rule::Daily,
            Some("2026-10-20"),
        ))
        .unwrap();
    s.set_series_start(&gym, d("2026-10-10")).unwrap();
    let row = s.get_item(&gym).unwrap().unwrap();
    assert_eq!(
        (row.date, row.until),
        (d("2026-10-10"), Some(d("2026-10-20")))
    );

    s.set_series_start(&gym, d("2026-10-25")).unwrap();
    let row = s.get_item(&gym).unwrap().unwrap();
    assert_eq!((row.date, row.until), (d("2026-10-25"), None));

    let once = s
        .create_item(&new_item("Once", "2026-10-05", 60, 30))
        .unwrap();
    assert!(matches!(
        s.set_series_start(&once, d("2026-10-06")),
        Err(StoreError::NotASeries(_))
    ));
}

#[test]
fn items_set_recur_none_turns_a_series_into_a_one_off_on_that_day() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    s.set_until(&gym, Some(d("2026-10-30"))).unwrap();
    add_note(&mut s, &gym, Some("2026-10-06"), "six");
    let copy = s
        .edit_occurrence(&gym, d("2026-10-07"), EditScope::This, &ItemEdit::default())
        .unwrap();

    s.set_recur(&gym, d("2026-10-06"), None).unwrap();

    let row = s.get_item(&gym).unwrap().unwrap();
    assert_eq!(
        (row.date, row.recur, row.until),
        (d("2026-10-06"), None, None)
    );
    // Other days' history stays in place (never shown, as in the prototype);
    // only the exceptions go, and the detached copy lives on alone.
    assert_eq!(actual_dates(&s, &gym), ["2026-10-05", "2026-10-06"]);
    assert_eq!(
        fields(&s, &gym),
        [
            field(None, "100"),
            field(Some("2026-10-05"), "105"),
            field(Some("2026-10-06"), "106")
        ]
    );
    assert_eq!(note_dates(&s, &gym), ["2026-10-05"]);
    // The chosen day's note is merged into the item's own note.
    assert_eq!(note(&s, &gym, None).as_deref(), Some("series note\n\nsix"));
    // A timer on another day is stopped (its day is gone) and records nothing.
    assert_eq!(running_date(&s, &gym), None);
    assert_eq!(actual_dates(&s, &gym), ["2026-10-05", "2026-10-06"]);
    // Todos of other days are unlinked.
    assert_eq!(todo_link(&s, "t5"), None);
    assert_eq!(
        todo_link(&s, "t6"),
        Some((gym.clone(), "2026-10-06".into()))
    );
    assert!(exceptions(&s, &gym).is_empty());
    assert!(s.get_item(&copy).unwrap().is_some());
    let occ = s.occurrences(d("2026-10-06"), d("2026-10-06")).unwrap();
    let mine: Vec<_> = occ.iter().filter(|o| o.item_id == gym).collect();
    assert_eq!(mine.len(), 1);
    assert!(!mine[0].recurring);

    // Moving the one-off afterwards leaves its note attached.
    s.move_single(&gym, d("2026-10-09")).unwrap();
    assert_eq!(note(&s, &gym, None).as_deref(), Some("series note\n\nsix"));
    assert_eq!(note(&s, &gym, Some("2026-10-06")), None);

    // Not a real occurrence: refused, nothing changes.
    let weekly = s
        .create_item(&series("Run", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    assert!(matches!(
        s.set_recur(&weekly, d("2026-10-06"), None),
        Err(StoreError::NotAnOccurrence { .. })
    ));
    assert!(s.get_item(&weekly).unwrap().unwrap().is_series());
}

#[test]
fn items_set_recur_makes_a_one_off_a_series_or_changes_the_rule() {
    let mut s = Store::open_in_memory().unwrap();
    let once = s
        .create_item(&new_item("Once", "2026-10-05", 60, 30))
        .unwrap();
    s.set_recur(&once, d("2026-10-05"), Some(Rule::Daily))
        .unwrap();
    let row = s.get_item(&once).unwrap().unwrap();
    assert_eq!(
        (row.recur, row.date, row.until),
        (Some(Rule::Daily), d("2026-10-05"), None)
    );
    assert_eq!(
        s.occurrences(d("2026-10-05"), d("2026-10-07"))
            .unwrap()
            .len(),
        3
    );

    s.set_recur(&once, d("2026-10-05"), Some(Rule::Weekly))
        .unwrap();
    let row = s.get_item(&once).unwrap().unwrap();
    assert_eq!((row.recur, row.date), (Some(Rule::Weekly), d("2026-10-05")));

    assert!(matches!(
        s.set_recur("nope", d("2026-10-05"), None),
        Err(StoreError::ItemNotFound(_))
    ));
}

#[test]
fn items_restore_keeps_a_distinct_copy_note_as_the_day_note() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = busy_series(&mut s);
    let copy = s
        .edit_occurrence(&gym, d("2026-10-05"), EditScope::This, &ItemEdit::default())
        .unwrap();
    s.conn()
        .execute(
            "UPDATE item_notes SET body = 'rewritten' WHERE item_id = ?1",
            [&copy],
        )
        .unwrap();
    s.restore(&copy).unwrap();
    assert_eq!(
        note(&s, &gym, Some("2026-10-05")).as_deref(),
        Some("rewritten")
    );

    // An untouched copy of a series with no day note adds no day note.
    let other = s
        .edit_occurrence(&gym, d("2026-10-07"), EditScope::This, &ItemEdit::default())
        .unwrap();
    s.restore(&other).unwrap();
    assert_eq!(note(&s, &gym, Some("2026-10-07")), None);
}

#[test]
fn items_restore_works_after_the_copy_was_deleted() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    let copy = s
        .edit_occurrence(&gym, d("2026-10-05"), EditScope::This, &ItemEdit::default())
        .unwrap();
    s.delete_item(&copy).unwrap();
    let restored = s.restore(&copy).unwrap();
    assert_eq!(restored.series_id, gym);
    assert_eq!(restored.date, d("2026-10-05"));
    assert!(exceptions(&s, &gym).is_empty());
    let dates: Vec<_> = s
        .occurrences(d("2026-10-05"), d("2026-10-05"))
        .unwrap()
        .iter()
        .map(|o| o.date.to_string())
        .collect();
    assert_eq!(dates, ["2026-10-04", "2026-10-05"]);
}

#[test]
fn items_create_validates_until() {
    let mut s = Store::open_in_memory().unwrap();
    // `until` before the first day is refused.
    assert!(matches!(
        s.create_item(&series(
            "Gym",
            "2026-10-05",
            Rule::Daily,
            Some("2026-10-04")
        )),
        Err(StoreError::InvalidUntil { .. })
    ));
    assert_eq!(item_count(&s), 0);
    // A one-off has nothing to end: `until` is dropped.
    let once = s
        .create_item(&NewItem {
            until: Some(d("2026-10-09")),
            ..new_item("Once", "2026-10-05", 60, 30)
        })
        .unwrap();
    assert_eq!(s.get_item(&once).unwrap().unwrap().until, None);
    // The last day itself is fine.
    s.create_item(&series(
        "Gym",
        "2026-10-05",
        Rule::Daily,
        Some("2026-10-05"),
    ))
    .unwrap();
}

#[test]
fn items_restore_refuses_a_day_the_series_no_longer_has() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    let copy = s
        .edit_occurrence(&gym, d("2026-10-10"), EditScope::This, &ItemEdit::default())
        .unwrap();
    s.set_until(&gym, Some(d("2026-10-05"))).unwrap();

    assert!(matches!(
        s.restore(&copy),
        Err(StoreError::NotAnOccurrence { .. })
    ));
    // Nothing changed: the copy and its exception are still there.
    assert!(s.get_item(&copy).unwrap().is_some());
    assert_eq!(exceptions(&s, &gym).len(), 1);

    // Once the series reaches that day again, restoring works.
    s.set_until(&gym, None).unwrap();
    s.restore(&copy).unwrap();
    assert_eq!(s.get_item(&copy).unwrap(), None);
}

#[test]
fn items_set_recur_on_a_detached_copy_cuts_it_loose_from_its_series() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    let copy = s
        .edit_occurrence(&gym, d("2026-10-05"), EditScope::This, &ItemEdit::default())
        .unwrap();
    s.set_recur(&copy, d("2026-10-05"), Some(Rule::Weekly))
        .unwrap();

    // The parent now just skips that day.
    assert_eq!(
        exceptions(&s, &gym),
        [("2026-10-05".into(), "skip".into(), None)]
    );
    assert!(matches!(s.restore(&copy), Err(StoreError::NotDetached(_))));
    s.delete_item(&gym).unwrap();
    let row = s.get_item(&copy).unwrap().unwrap();
    assert_eq!(row.recur, Some(Rule::Weekly));
}

fn actual_span(s: &Store, id: &str, date: &str) -> Option<(i32, i32)> {
    s.get_actual(id, d(date)).unwrap().map(|a| (a.start, a.end))
}

#[test]
fn items_move_single_onto_a_day_with_leftover_data_overwrites_it() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    add_actual(&mut s, &id, "2026-10-05", 1000, 1100);
    add_actual(&mut s, &id, "2026-10-06", 1080, 1140);
    add_field(&s, &id, Some("2026-10-05"), "105");
    add_field(&s, &id, Some("2026-10-06"), "106");
    // Leftovers on the 5th that the 6th has no counterpart for: each differs
    // from the 6th's field in one of plugin, key or phase, so they must stay.
    add_field_as(&s, &id, Some("2026-10-05"), ("q", "k", "actual"), "205");
    add_field_as(&s, &id, Some("2026-10-05"), ("p", "other", "actual"), "305");
    add_field_as(&s, &id, Some("2026-10-05"), ("p", "k", "plan"), "405");
    // Ending the series keeps the 5th's rows, which the move now meets.
    s.set_recur(&id, d("2026-10-06"), None).unwrap();

    s.move_single(&id, d("2026-10-05")).unwrap();

    assert_eq!(s.get_item(&id).unwrap().unwrap().date, d("2026-10-05"));
    // The moved day's values replace the leftovers, as in the prototype.
    assert_eq!(actual_dates(&s, &id), ["2026-10-05"]);
    assert_eq!(actual_span(&s, &id, "2026-10-05"), Some((1080, 1140)));
    // Fields are matched per plugin, key and phase: only the identical one is
    // replaced, the 105 is gone and the others sit next to the moved 106.
    let mut moved = fields(&s, &id);
    moved.sort();
    assert_eq!(
        moved,
        [
            field(Some("2026-10-05"), "106"),
            field(Some("2026-10-05"), "205"),
            field(Some("2026-10-05"), "305"),
            field(Some("2026-10-05"), "405"),
        ]
    );
}

#[test]
fn items_move_single_keeps_leftover_data_the_moved_day_does_not_replace() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&series("Gym", "2026-10-01", Rule::Daily, None))
        .unwrap();
    add_actual(&mut s, &id, "2026-10-05", 1000, 1100);
    add_field(&s, &id, Some("2026-10-05"), "105");
    s.set_recur(&id, d("2026-10-06"), None).unwrap();

    // The 6th has no actual or field, so the 5th's leftovers survive.
    s.move_single(&id, d("2026-10-05")).unwrap();
    assert_eq!(actual_span(&s, &id, "2026-10-05"), Some((1000, 1100)));
    assert_eq!(fields(&s, &id), [field(Some("2026-10-05"), "105")]);
}

// --- detached_from -----------------------------------------------------------

#[test]
fn items_detached_copy_reports_the_series_and_day_it_replaced() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Daily, None))
        .unwrap();
    let copy = s
        .edit_occurrence(&gym, d("2026-10-07"), EditScope::This, &ItemEdit::default())
        .unwrap();

    let from = s.get_item(&copy).unwrap().unwrap().detached_from.unwrap();
    assert_eq!(
        (from.series_id.as_str(), from.date),
        (gym.as_str(), d("2026-10-07"))
    );
    assert!(s.get_item(&gym).unwrap().unwrap().detached_from.is_none());

    let day = s.occurrences(d("2026-10-07"), d("2026-10-07")).unwrap();
    let hit = day.iter().find(|o| o.item_id == copy).unwrap();
    assert_eq!(hit.detached_from.as_ref().unwrap().series_id, gym);
    assert!(day
        .iter()
        .filter(|o| o.item_id == gym)
        .all(|o| o.detached_from.is_none()));
}

#[test]
fn items_moved_copy_still_reports_the_original_day() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Daily, None))
        .unwrap();
    let copy = s
        .move_occurrence(&gym, d("2026-10-07"), d("2026-10-20"))
        .unwrap();
    let day = s.occurrences(d("2026-10-20"), d("2026-10-20")).unwrap();
    let hit = day.iter().find(|o| o.item_id == copy).unwrap();
    assert_eq!(hit.detached_from.as_ref().unwrap().date, d("2026-10-07"));
}

#[test]
fn items_one_offs_have_no_detached_from() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Run", "2026-10-07", 420, 45))
        .unwrap();
    assert!(s.get_item(&id).unwrap().unwrap().detached_from.is_none());
    assert!(s.occurrences(d("2026-10-07"), d("2026-10-07")).unwrap()[0]
        .detached_from
        .is_none());
}

#[test]
fn items_detached_from_is_gone_after_restore_or_becoming_a_series() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Daily, None))
        .unwrap();

    let restored = s
        .edit_occurrence(&gym, d("2026-10-07"), EditScope::This, &ItemEdit::default())
        .unwrap();
    s.restore(&restored).unwrap();
    // The copy is deleted by restore; no stale link is reported anywhere.
    assert!(s.get_item(&restored).unwrap().is_none());
    assert!(s
        .occurrences(d("2026-10-07"), d("2026-10-07"))
        .unwrap()
        .iter()
        .all(|o| o.detached_from.is_none()));

    let copy = s
        .edit_occurrence(&gym, d("2026-10-08"), EditScope::This, &ItemEdit::default())
        .unwrap();
    s.set_recur(&copy, d("2026-10-08"), Some(Rule::Weekly))
        .unwrap();
    assert!(s.get_item(&copy).unwrap().unwrap().detached_from.is_none());
}

#[test]
fn items_occurrences_carry_the_source_key() {
    let mut s = Store::open_in_memory().unwrap();
    let mut one_off = new_item("Night", "2026-10-11", 1380, 420);
    one_off.source = Some("sleep:2026-10-11".into());
    let one_off = s.create_item(&one_off).unwrap();
    let mut daily = series("Gym", "2026-10-10", Rule::Daily, None);
    daily.source = Some("gym:plan".into());
    let daily = s.create_item(&daily).unwrap();
    let plain = s
        .create_item(&new_item("Dentist", "2026-10-11", 540, 45))
        .unwrap();

    let found = s.occurrences(d("2026-10-11"), d("2026-10-11")).unwrap();
    let source_of = |id: &str| {
        found
            .iter()
            .find(|o| o.item_id == id)
            .map(|o| o.source.clone())
    };
    assert_eq!(source_of(&one_off), Some(Some("sleep:2026-10-11".into())));
    assert_eq!(source_of(&daily), Some(Some("gym:plan".into())));
    assert_eq!(source_of(&plain), Some(None));
}

#[test]
fn items_accepted_sources_lists_type_and_source_pairs() {
    let mut s = Store::open_in_memory().unwrap();
    let mut night = new_item("Night", "2026-10-11", 1380, 420);
    night.type_id = "core-sleep/night".into();
    night.source = Some("sleep:2026-10-11".into());
    s.create_item(&night).unwrap();
    // Far outside any window, and a series: still found.
    let mut daily = series("Gym", "2020-01-01", Rule::Daily, None);
    daily.source = Some("gym:plan".into());
    s.create_item(&daily).unwrap();
    s.create_item(&new_item("Dentist", "2026-10-11", 540, 45))
        .unwrap();

    let found = s
        .accepted_sources(&["sleep:2026-10-11", "gym:plan", "other", "gym:plan"])
        .unwrap();
    let expected = [
        (
            "core-sleep/night".to_string(),
            "sleep:2026-10-11".to_string(),
        ),
        ("core/event".to_string(), "gym:plan".to_string()),
    ];
    assert_eq!(found, expected.into_iter().collect());
    assert!(s.accepted_sources(&[]).unwrap().is_empty());
}

#[test]
fn items_earliest_item_date_of_types() {
    let mut s = Store::open_in_memory().unwrap();
    let of = |s: &Store, types: &[&str]| {
        let types: Vec<String> = types.iter().map(|t| (*t).to_owned()).collect();
        s.earliest_item_date(&types).unwrap()
    };
    assert_eq!(of(&s, &["core/event"]), None);
    s.create_item(&new_item("Recent", "2026-10-11", 540, 45))
        .unwrap();
    let mut old = new_item("Old", "2025-09-01", 540, 45);
    old.type_id = "gd/practice".into();
    s.create_item(&old).unwrap();
    let mut daily = series("Gym", "2024-01-01", Rule::Daily, None);
    daily.type_id = "gd/other".into();
    s.create_item(&daily).unwrap();

    assert_eq!(of(&s, &["core/event"]), Some(d("2026-10-11")));
    assert_eq!(of(&s, &["gd/practice"]), Some(d("2025-09-01")));
    assert_eq!(
        of(&s, &["core/event", "gd/practice", "gd/other"]),
        Some(d("2024-01-01")),
        "a series counts from its first date"
    );
    assert_eq!(of(&s, &["nope/none"]), None);
    assert_eq!(of(&s, &[]), None);
}

#[test]
fn items_accepted_sources_handles_many_keys() {
    let mut s = Store::open_in_memory().unwrap();
    let mut item = new_item("Night", "2026-10-11", 1380, 420);
    item.source = Some("k1234".into());
    s.create_item(&item).unwrap();
    let keys: Vec<String> = (0..1500).map(|i| format!("k{i}")).collect();
    let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
    assert_eq!(s.accepted_sources(&refs).unwrap().len(), 1);
}

#[test]
fn store_rejects_invalid_new_item_with_typed_error() {
    let mut s = Store::open_in_memory().unwrap();
    let ok = new_item("Ok", "2026-10-11", 540, 30);
    let broken = [
        (
            "type_id",
            NewItem {
                type_id: String::new(),
                ..ok.clone()
            },
        ),
        (
            "start_min",
            NewItem {
                start_min: -1,
                ..ok.clone()
            },
        ),
        (
            "dur_min",
            NewItem {
                dur_min: -1,
                ..ok.clone()
            },
        ),
        (
            "source",
            NewItem {
                source: Some(String::new()),
                ..ok.clone()
            },
        ),
    ];
    for (field, item) in broken {
        match s.create_item(&item) {
            Err(StoreError::InvalidInput { field: got, reason }) => {
                assert_eq!(got, field);
                assert!(!reason.is_empty());
            }
            other => panic!("{field}: expected InvalidInput, got {other:?}"),
        }
    }
    // The plan-carrying create checks the same way, and a zero duration is fine.
    let bad = NewItem {
        dur_min: -5,
        ..ok.clone()
    };
    assert!(matches!(
        s.create_item_with_plan(&bad, "p", &[], None),
        Err(StoreError::InvalidInput {
            field: "dur_min",
            ..
        })
    ));
    s.create_item(&NewItem { dur_min: 0, ..ok }).unwrap();
    assert_eq!(item_count(&s), 1);

    // Retyping to an empty id is refused too, and changes nothing.
    let id = s
        .create_item(&new_item("Again", "2026-10-12", 540, 30))
        .unwrap();
    let change = TypeChange {
        type_id: String::new(),
        place: None,
    };
    assert!(matches!(
        s.set_item_type(&id, d("2026-10-11"), EditScope::All, &change),
        Err(StoreError::InvalidInput {
            field: "type_id",
            ..
        })
    ));
    assert_eq!(s.get_item(&id).unwrap().unwrap().type_id, "core/event");
}

#[test]
fn items_with_id_prefix_finds_by_the_start_of_the_id_without_dashes() {
    let mut s = Store::open_in_memory().unwrap();
    let a = s.create_item(&new_item("A", "2026-12-03", 60, 30)).unwrap();
    let b = s.create_item(&new_item("B", "2026-12-04", 60, 30)).unwrap();
    let bare = |id: &str| id.replace('-', "");

    // The whole id and its first five characters, dashes or not.
    let whole = s.items_with_id_prefix(&bare(&a)).unwrap();
    assert_eq!(whole.iter().map(|i| &i.id).collect::<Vec<_>>(), [&a]);
    let five = s.items_with_id_prefix(&bare(&a)[..5]).unwrap();
    assert!(five.iter().any(|i| i.id == a));
    // A prefix that crosses the first dash still matches the id without dashes.
    let across = s.items_with_id_prefix(&bare(&b)[..12]).unwrap();
    assert_eq!(across.iter().map(|i| &i.id).collect::<Vec<_>>(), [&b]);
    // Nothing starts with a string no id starts with, and `%` is not a wildcard.
    assert!(s.items_with_id_prefix("zzzz").unwrap().is_empty());
    assert!(s.items_with_id_prefix("%").unwrap().is_empty());
    // An empty prefix is every item, in date order.
    let every = s.items_with_id_prefix("").unwrap();
    assert_eq!(every.iter().map(|i| &i.id).collect::<Vec<_>>(), [&a, &b]);
}
