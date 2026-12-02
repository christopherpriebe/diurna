//! Integration tests for plugin data: item fields, settings and dismissed
//! proposals.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::{add_field_as, d, fields, new_item, series, undo_step_count};
use diurna_core::{Date, Rule, Span};
use diurna_sdk::{CellValue, Field, FieldValue, Phase, PluginData, Row, Segment};
use diurna_store::{EditScope, ItemEdit, Store, StoreError};
use rusqlite::types::ValueRef;

const PLAN: Phase = Phase::Plan;
const ACTUAL: Phase = Phase::Actual;

fn num(n: f64) -> FieldValue {
    FieldValue::Number(n)
}

fn field(key: &str, value: FieldValue) -> Field {
    Field::new(key, value)
}

fn data(plugin: &str, plan: Vec<Field>, actual: Vec<Field>) -> PluginData {
    PluginData {
        plugin: plugin.into(),
        plan,
        actual,
    }
}

/// A weekly series from Monday 2026-10-05.
fn weekly(s: &mut Store) -> String {
    s.create_item(&series("Run", "2026-10-05", Rule::Weekly, None))
        .unwrap()
}

fn mon(n: u32) -> Date {
    // Mondays of October 2026: 5, 12, 19, 26.
    d(&format!("2026-10-{:02}", 5 + 7 * n))
}

/// Every plugin data row, as sorted text, for exact before/after checks.
fn dump(s: &Store) -> Vec<String> {
    let mut out = Vec::new();
    for (table, cols) in [
        (
            "item_fields",
            "item_id, date, plugin, key, phase, value_json",
        ),
        ("plugin_settings", "plugin, key, value_json"),
        ("dismissed_proposals", "plugin, key, dismissed_at"),
    ] {
        let mut stmt = s
            .conn()
            .prepare(&format!("SELECT {cols} FROM {table} ORDER BY 1, 2, 3"))
            .unwrap();
        let n = stmt.column_count();
        let mut rows = stmt.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let cells: Vec<String> = (0..n)
                .map(|i| match row.get_ref(i).unwrap() {
                    ValueRef::Null => "NULL".into(),
                    ValueRef::Integer(v) => v.to_string(),
                    ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned(),
                    other => format!("{other:?}"),
                })
                .collect();
            out.push(format!("{table}: {}", cells.join(" | ")));
        }
    }
    out
}

fn raw_json(s: &Store, id: &str, date: Option<&str>, key: &str) -> String {
    s.conn()
        .query_row(
            "SELECT value_json FROM item_fields WHERE item_id = ?1 AND date IS ?2 AND key = ?3",
            rusqlite::params![id, date, key],
            |r| r.get(0),
        )
        .unwrap()
}

/// Stores an undated plan number of plugin `p` directly: the base a one-off
/// inherits when a series is detached, which the typed API cannot write.
fn add_base(s: &Store, id: &str, key: &str, n: f64) {
    add_field_as(
        s,
        id,
        None,
        ("p", key, "plan"),
        &format!(r#"{{"number":{n:?}}}"#),
    );
}

// --- item fields ---------------------------------------------------------

#[test]
fn fields_set_read_and_clear_series_and_day_values() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    assert_eq!(s.fields_for(&id, mon(1)).unwrap(), vec![]);

    s.set_field(&id, None, "running", "distance", PLAN, &num(8.0))
        .unwrap();
    s.set_field(
        &id,
        Some(mon(1)),
        "running",
        "felt",
        ACTUAL,
        &FieldValue::Choice("good".into()),
    )
    .unwrap();

    assert_eq!(
        s.fields_for(&id, mon(0)).unwrap(),
        vec![data("running", vec![field("distance", num(8.0))], vec![])]
    );
    assert_eq!(
        s.fields_for(&id, mon(1)).unwrap(),
        vec![data(
            "running",
            vec![field("distance", num(8.0))],
            vec![field("felt", FieldValue::Choice("good".into()))]
        )]
    );

    assert!(s
        .clear_field(&id, Some(mon(1)), "running", "felt", ACTUAL)
        .unwrap());
    assert!(s
        .clear_field(&id, None, "running", "distance", PLAN)
        .unwrap());
    assert_eq!(s.fields_for(&id, mon(1)).unwrap(), vec![]);
    assert!(dump(&s).is_empty());
}

#[test]
fn fields_set_replaces_the_value_of_the_same_slot() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
    s.set_field(&id, None, "p", "k", PLAN, &num(2.0)).unwrap();
    s.set_field(&id, Some(mon(1)), "p", "k", PLAN, &num(3.0))
        .unwrap();
    s.set_field(&id, Some(mon(1)), "p", "k", PLAN, &num(4.0))
        .unwrap();
    assert_eq!(dump(&s).len(), 2);
    assert_eq!(
        s.fields_for(&id, mon(0)).unwrap()[0].plan[0].value,
        num(2.0)
    );
    assert_eq!(
        s.fields_for(&id, mon(1)).unwrap()[0].plan[0].value,
        num(4.0)
    );
}

#[test]
fn fields_day_value_wins_per_plugin_key_and_phase() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    // Series level: three slots.
    s.set_field(&id, None, "p", "a", PLAN, &num(1.0)).unwrap();
    s.set_field(&id, None, "p", "b", PLAN, &num(3.0)).unwrap();
    s.set_field(&id, None, "q", "a", PLAN, &num(4.0)).unwrap();
    // The day overrides only (p, a, plan) and adds (p, c, plan).
    s.set_field(&id, Some(mon(2)), "p", "a", PLAN, &num(10.0))
        .unwrap();
    s.set_field(&id, Some(mon(2)), "p", "c", PLAN, &num(30.0))
        .unwrap();
    // The day's actual is on a key it does not override in the plan: the
    // phases merge apart, so the series plan value of `b` still shows.
    s.set_field(&id, Some(mon(2)), "p", "b", ACTUAL, &num(5.0))
        .unwrap();

    assert_eq!(
        s.fields_for(&id, mon(2)).unwrap(),
        vec![
            data(
                "p",
                vec![
                    field("a", num(10.0)),
                    field("b", num(3.0)),
                    field("c", num(30.0))
                ],
                vec![field("b", num(5.0))]
            ),
            data("q", vec![field("a", num(4.0))], vec![]),
        ]
    );
    // Another day sees the series values only.
    assert_eq!(
        s.fields_for(&id, mon(1)).unwrap()[0].plan,
        vec![field("a", num(1.0)), field("b", num(3.0))]
    );
    // Clearing the day's value lets the series value show again.
    s.clear_field(&id, Some(mon(2)), "p", "a", PLAN).unwrap();
    assert_eq!(
        s.fields_for(&id, mon(2)).unwrap()[0].plan[0],
        field("a", num(1.0))
    );
}

#[test]
fn store_set_field_rejects_series_level_actual() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    let before = dump(&s);
    let steps = undo_step_count(&s);

    let err = s
        .set_field(&id, None, "p", "felt", ACTUAL, &num(1.0))
        .unwrap_err();
    assert!(matches!(err, StoreError::InvalidPluginData(_)), "{err:?}");
    assert_eq!(dump(&s), before);
    assert_eq!(undo_step_count(&s), steps);

    // A plan value may still be series-level, an actual belongs to a day.
    s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
    s.set_field(&id, Some(mon(1)), "p", "felt", ACTUAL, &num(1.0))
        .unwrap();
    // A one-off keeps its own-date slot for either form.
    let one = s
        .create_item(&new_item("Dentist", "2026-10-07", 600, 30))
        .unwrap();
    s.set_field(&one, None, "p", "felt", ACTUAL, &num(2.0))
        .unwrap();
    assert_eq!(
        s.fields_for(&one, d("2026-10-07")).unwrap()[0].actual,
        vec![field("felt", num(2.0))]
    );
}

#[test]
fn fields_every_value_kind_round_trips_in_a_stable_shape() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Run", "2026-10-07", 420, 45))
        .unwrap();
    let cases = [
        ("number", num(8.5), r#"{"number":8.5}"#),
        (
            "text",
            FieldValue::Text("hi \"there\"".into()),
            r#"{"text":"hi \"there\""}"#,
        ),
        ("duration", FieldValue::Duration(90), r#"{"duration":90}"#),
        (
            "choice",
            FieldValue::Choice("a".into()),
            r#"{"choice":"a"}"#,
        ),
        ("flag", FieldValue::Flag(true), r#"{"flag":true}"#),
        (
            "day",
            FieldValue::Day(d("2026-10-12")),
            r#"{"day":"2026-10-12"}"#,
        ),
        (
            "segments",
            FieldValue::Segments(vec![Segment::new("shower", 10)]),
            r#"{"segments":[{"label":"shower","minutes":10}]}"#,
        ),
    ];
    for (key, value, json) in &cases {
        s.set_field(&id, None, "p", key, PLAN, value).unwrap();
        assert_eq!(&raw_json(&s, &id, Some("2026-10-07"), key), json);
    }
    let read = &s.fields_for(&id, d("2026-10-07")).unwrap()[0].plan;
    assert_eq!(read.len(), cases.len());
    for (key, value, _) in &cases {
        assert!(read.contains(&field(key, value.clone())), "{key}");
    }
    // Odd numbers survive exactly.
    for n in [
        0.1 + 0.2,
        -0.0,
        1e300,
        f64::MIN_POSITIVE,
        123_456_789.123_456_79,
    ] {
        s.set_field(&id, None, "p", "n", PLAN, &num(n)).unwrap();
        let back = &s.fields_for(&id, d("2026-10-07")).unwrap()[0].plan;
        let got = back.iter().find(|f| f.key == "n").unwrap();
        assert_eq!(got.value, num(n));
    }
}

#[test]
fn fields_unknown_keys_are_kept_and_returned() {
    // The store does not know manifests: a key that no plugin declares any
    // more is stored, kept through edits of the item and read like any other.
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    s.set_field(
        &id,
        None,
        "gone",
        "legacy",
        PLAN,
        &FieldValue::Text("old".into()),
    )
    .unwrap();
    s.update_item(
        &id,
        &ItemEdit {
            title: Some("Renamed".into()),
            ..ItemEdit::default()
        },
    )
    .unwrap();
    assert_eq!(
        s.fields_for(&id, mon(3)).unwrap(),
        vec![data(
            "gone",
            vec![field("legacy", FieldValue::Text("old".into()))],
            vec![]
        )]
    );
}

#[test]
fn fields_non_finite_numbers_are_rejected() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for date in [None, Some(mon(1))] {
            let err = s
                .set_field(&id, date, "p", "k", PLAN, &num(bad))
                .unwrap_err();
            assert!(matches!(err, StoreError::InvalidPluginData(_)), "{err:?}");
        }
        let err = s.set_setting("p", "k", &num(bad)).unwrap_err();
        assert!(matches!(err, StoreError::InvalidPluginData(_)), "{err:?}");
    }
    assert!(dump(&s).is_empty());
    assert_eq!(undo_step_count(&s), 1, "only creating the item is a step");
}

#[test]
fn fields_non_finite_numbers_in_rows_cells_are_rejected() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let rows = FieldValue::Rows(vec![
            Row::new().cell("ok", CellValue::Number(1.0)),
            Row::new().cell("unknown", CellValue::Number(bad)),
        ]);
        let err = s.set_field(&id, None, "p", "k", PLAN, &rows).unwrap_err();
        assert!(matches!(&err, StoreError::InvalidPluginData(m) if m.contains("not finite")));
        let err = s.set_setting("p", "k", &rows).unwrap_err();
        assert!(matches!(&err, StoreError::InvalidPluginData(m) if m.contains("not finite")));
    }
    assert!(dump(&s).is_empty());
    let fine = FieldValue::Rows(vec![Row::new().cell("n", CellValue::Number(2.5))]);
    s.set_field(&id, None, "p", "k", PLAN, &fine).unwrap();
}

#[test]
fn fields_empty_names_and_the_both_phase_are_rejected() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    let v = num(1.0);
    for (plugin, key, phase) in [("", "k", PLAN), ("p", "", PLAN), ("p", "k", Phase::Both)] {
        let err = s.set_field(&id, None, plugin, key, phase, &v).unwrap_err();
        assert!(matches!(err, StoreError::InvalidPluginData(_)), "{err:?}");
    }
    assert!(matches!(
        s.clear_field(&id, None, "p", "k", Phase::Both),
        Err(StoreError::InvalidPluginData(_))
    ));
    assert!(matches!(
        s.set_setting("", "k", &v),
        Err(StoreError::InvalidPluginData(_))
    ));
    assert!(matches!(
        s.dismiss_proposal("p", "", 1),
        Err(StoreError::InvalidPluginData(_))
    ));
    assert!(dump(&s).is_empty());
}

#[test]
fn fields_series_days_must_be_occurrences() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    s.skip(&id, mon(2)).unwrap();
    let copy = s
        .edit_occurrence(&id, mon(3), EditScope::This, &ItemEdit::default())
        .unwrap();
    for day in [
        d("2026-10-06"), // not a Monday
        d("2026-09-28"), // before the series starts
        mon(2),          // skipped
        mon(3),          // detached
    ] {
        let err = s
            .set_field(&id, Some(day), "p", "k", PLAN, &num(1.0))
            .unwrap_err();
        assert!(
            matches!(err, StoreError::NotAnOccurrence { .. }),
            "{day}: {err:?}"
        );
    }
    assert!(matches!(
        s.set_field("nope", None, "p", "k", PLAN, &num(1.0)),
        Err(StoreError::ItemNotFound(_))
    ));
    assert!(dump(&s).is_empty());
    // The detached copy is a one-off on its own day.
    s.set_field(&copy, Some(mon(3)), "p", "k", PLAN, &num(1.0))
        .unwrap();
}

/// A one-off on 2026-10-07 and its own date.
fn one_off(s: &mut Store) -> (String, Date) {
    let id = s
        .create_item(&new_item("Dentist", "2026-10-07", 600, 30))
        .unwrap();
    (id, d("2026-10-07"))
}

#[test]
fn fields_one_offs_take_no_date_or_their_own() {
    let mut s = Store::open_in_memory().unwrap();
    let (id, own) = one_off(&mut s);
    let err = s
        .set_field(&id, Some(d("2026-10-08")), "p", "k", PLAN, &num(3.0))
        .unwrap_err();
    assert!(matches!(err, StoreError::NotAnOccurrence { .. }), "{err:?}");
    s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
    s.set_field(&id, Some(own), "p", "k", PLAN, &num(2.0))
        .unwrap();
    // Both forms are the same slot, so the second replaced the first.
    assert_eq!(dump(&s).len(), 1);
    assert_eq!(
        s.fields_for(&id, own).unwrap()[0].plan,
        vec![field("k", num(2.0))]
    );
}

#[test]
fn fields_one_off_canonical_slot_is_the_own_date() {
    let mut s = Store::open_in_memory().unwrap();
    let (id, own) = one_off(&mut s);
    s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
    assert_eq!(
        raw_json(&s, &id, Some("2026-10-07"), "k"),
        r#"{"number":1.0}"#
    );
    assert!(fields(&s, &id).iter().all(|(date, _)| date.is_some()));
    assert_eq!(
        s.fields_for(&id, own).unwrap()[0].plan,
        vec![field("k", num(1.0))]
    );
}

#[test]
fn fields_one_off_clear_removes_either_form_whichever_was_set() {
    let mut s = Store::open_in_memory().unwrap();
    let (id, own) = one_off(&mut s);
    // Set one form, clear with the other, both ways round.
    s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
    assert!(s.clear_field(&id, Some(own), "p", "k", PLAN).unwrap());
    s.set_field(&id, Some(own), "p", "k", PLAN, &num(1.0))
        .unwrap();
    assert!(s.clear_field(&id, None, "p", "k", PLAN).unwrap());
    assert!(dump(&s).is_empty());

    // An undated base row (what a detach leaves) is removed with the dated one.
    for date in [None, Some(own)] {
        s.conn()
            .execute(
                "INSERT INTO item_fields (item_id, date, plugin, key, phase, value_json)
                 VALUES (?1, NULL, 'p', 'k', 'plan', '{\"number\":5.0}')",
                [&id],
            )
            .unwrap();
        s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
        assert_eq!(dump(&s).len(), 2);
        assert!(s.clear_field(&id, date, "p", "k", PLAN).unwrap());
        assert!(dump(&s).is_empty());
    }
}

#[test]
fn fields_one_off_undated_rows_are_a_base_under_the_dated_value() {
    let mut s = Store::open_in_memory().unwrap();
    let (id, own) = one_off(&mut s);
    add_base(&s, &id, "base", 1.0);
    add_base(&s, &id, "k", 2.0);
    assert_eq!(s.fields_for(&id, own).unwrap()[0].plan.len(), 2);
    s.set_field(&id, None, "p", "k", PLAN, &num(9.0)).unwrap();
    assert_eq!(
        s.fields_for(&id, own).unwrap()[0].plan,
        vec![field("base", num(1.0)), field("k", num(9.0))]
    );
}

#[test]
fn fields_same_value_is_a_no_op_without_an_undo_step() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
    let (before, rows) = (undo_step_count(&s), dump(&s));
    s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
    assert!(!s.clear_field(&id, None, "p", "other", PLAN).unwrap());
    assert!(!s.clear_field(&id, Some(mon(1)), "p", "k", PLAN).unwrap());
    assert_eq!((undo_step_count(&s), dump(&s)), (before, rows));
}

#[test]
fn fields_unreadable_stored_values_are_reported() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    s.conn()
        .execute(
            "INSERT INTO item_fields (item_id, date, plugin, key, phase, value_json)
             VALUES (?1, NULL, 'p', 'k', 'plan', '\"not a field value\"')",
            [&id],
        )
        .unwrap();
    assert!(matches!(
        s.fields_for(&id, mon(0)),
        Err(StoreError::MalformedValue {
            table: "item_fields",
            ..
        })
    ));
    s.conn()
        .execute(
            "INSERT INTO plugin_settings (plugin, key, value_json) VALUES ('p', 'k', '7')",
            [],
        )
        .unwrap();
    assert!(matches!(
        s.settings("p"),
        Err(StoreError::MalformedValue {
            table: "plugin_settings",
            ..
        })
    ));
}

#[test]
fn fields_are_deleted_with_their_item() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
    s.set_field(&id, Some(mon(1)), "p", "k", PLAN, &num(2.0))
        .unwrap();
    s.delete_item(&id).unwrap();
    assert!(dump(&s).is_empty());
    assert_eq!(s.fields_for(&id, mon(1)).unwrap(), vec![]);
}

// --- fields follow scoped edits -------------------------------------------

/// A weekly series with a series-level value and values on the 2nd and 3rd
/// Monday.
fn series_with_fields(s: &mut Store) -> String {
    let id = weekly(s);
    s.set_field(&id, None, "p", "base", PLAN, &num(1.0))
        .unwrap();
    s.set_field(&id, Some(mon(1)), "p", "day", PLAN, &num(2.0))
        .unwrap();
    s.set_field(&id, Some(mon(2)), "p", "day", PLAN, &num(3.0))
        .unwrap();
    id
}

fn keys(s: &Store, id: &str, day: Date) -> Vec<(String, FieldValue)> {
    s.fields_for(id, day)
        .unwrap()
        .into_iter()
        .flat_map(|p| p.plan)
        .map(|f| (f.key, f.value))
        .collect()
}

#[test]
fn fields_follow_a_detached_occurrence_and_restore() {
    let mut s = Store::open_in_memory().unwrap();
    let id = series_with_fields(&mut s);
    let copy = s
        .edit_occurrence(&id, mon(1), EditScope::This, &ItemEdit::default())
        .unwrap();
    // The copy shows the series value and takes the day's value along.
    assert_eq!(
        keys(&s, &copy, mon(1)),
        vec![("base".into(), num(1.0)), ("day".into(), num(2.0))]
    );
    // The series keeps its own, minus that day's value.
    assert_eq!(keys(&s, &id, mon(2)).len(), 2);
    assert_eq!(keys(&s, &id, mon(1)), vec![("base".into(), num(1.0))]);

    // Writes to the copy, in either form, are its own-date values and go back
    // to the series' day on restore.
    s.set_field(&copy, None, "p", "new", PLAN, &num(7.0))
        .unwrap();
    s.set_field(&copy, Some(mon(1)), "p", "day", PLAN, &num(8.0))
        .unwrap();
    s.restore(&copy).unwrap();
    assert_eq!(
        keys(&s, &id, mon(1)),
        vec![
            ("base".into(), num(1.0)),
            ("day".into(), num(8.0)),
            ("new".into(), num(7.0))
        ]
    );
    assert_eq!(keys(&s, &id, mon(0)), vec![("base".into(), num(1.0))]);
}

#[test]
fn fields_duplicate_copies_the_merged_plan_values_to_the_copys_own_date() {
    let mut s = Store::open_in_memory().unwrap();
    let id = series_with_fields(&mut s);
    s.set_field(&id, None, "p", "k", PLAN, &num(5.0)).unwrap();
    s.set_field(&id, Some(mon(1)), "p", "k", PLAN, &num(6.0))
        .unwrap();
    s.set_field(&id, Some(mon(1)), "p", "felt", ACTUAL, &num(1.0))
        .unwrap();
    let target = d("2026-10-14");

    let copy = s.duplicate_occurrence(&id, mon(1), target).unwrap();
    // Day values over series values, plan only, all on the copy's own date.
    assert_eq!(
        keys(&s, &copy, target),
        vec![
            ("base".into(), num(1.0)),
            ("day".into(), num(2.0)),
            ("k".into(), num(6.0))
        ]
    );
    assert!(s.fields_for(&copy, target).unwrap()[0].actual.is_empty());
    assert!(fields(&s, &copy)
        .iter()
        .all(|(date, _)| date.as_deref() == Some("2026-10-14")));
    // A different day gets the series value for k.
    let other = s.duplicate_occurrence(&id, mon(2), target).unwrap();
    assert!(keys(&s, &other, target).contains(&("k".into(), num(5.0))));

    // A one-off source: its own-date values over undated ones.
    // Undated rows (an inherited base) lose to the dated value; a base-only
    // key is copied too.
    let (one, own) = one_off(&mut s);
    s.set_field(&one, None, "p", "k", PLAN, &num(1.0)).unwrap();
    add_base(&s, &one, "k", 50.0);
    add_base(&s, &one, "base_only", 60.0);
    let dup = s.duplicate_occurrence(&one, own, target).unwrap();
    assert_eq!(
        keys(&s, &dup, target),
        vec![("base_only".into(), num(60.0)), ("k".into(), num(1.0))]
    );
    // The copy moves with its date.
    s.move_single(&dup, d("2026-10-20")).unwrap();
    assert_eq!(
        keys(&s, &dup, d("2026-10-20")),
        vec![("base_only".into(), num(60.0)), ("k".into(), num(1.0))]
    );
}

#[test]
fn fields_follow_a_split_series() {
    let mut s = Store::open_in_memory().unwrap();
    let id = series_with_fields(&mut s);
    let new_id = s
        .edit_occurrence(&id, mon(2), EditScope::Future, &ItemEdit::default())
        .unwrap();
    assert_ne!(new_id, id);
    // Before the cut: the old series, its own day value.
    assert_eq!(
        keys(&s, &id, mon(1)),
        vec![("base".into(), num(1.0)), ("day".into(), num(2.0))]
    );
    // From the cut: the new series has the copied series value and the moved
    // day value; the old series has lost that day's value.
    assert_eq!(
        keys(&s, &new_id, mon(2)),
        vec![("base".into(), num(1.0)), ("day".into(), num(3.0))]
    );
    assert_eq!(keys(&s, &id, mon(2)), vec![("base".into(), num(1.0))]);
}

#[test]
fn fields_follow_a_moved_one_off() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Dentist", "2026-10-07", 600, 30))
        .unwrap();
    s.set_field(&id, None, "p", "base", PLAN, &num(1.0))
        .unwrap();
    s.set_field(&id, Some(d("2026-10-07")), "p", "day", PLAN, &num(2.0))
        .unwrap();
    s.move_single(&id, d("2026-10-09")).unwrap();
    assert_eq!(
        keys(&s, &id, d("2026-10-09")),
        vec![("base".into(), num(1.0)), ("day".into(), num(2.0))]
    );
    // Both were stored on the own date, so nothing stays behind.
    assert_eq!(keys(&s, &id, d("2026-10-07")), vec![]);
    // The day value can be written to the new date.
    s.set_field(&id, Some(d("2026-10-09")), "p", "day", PLAN, &num(5.0))
        .unwrap();
}

#[test]
fn fields_skip_drops_the_days_values() {
    let mut s = Store::open_in_memory().unwrap();
    let id = series_with_fields(&mut s);
    s.skip(&id, mon(1)).unwrap();
    assert_eq!(keys(&s, &id, mon(1)), vec![("base".into(), num(1.0))]);
    // The day value is gone for good: restoring the day is not possible
    // without undo, and the row is deleted (not just hidden).
    assert_eq!(dump(&s).iter().filter(|r| r.contains("| day |")).count(), 1);
    s.undo().unwrap();
    assert_eq!(
        keys(&s, &id, mon(1)),
        vec![("base".into(), num(1.0)), ("day".into(), num(2.0))]
    );
}

#[test]
fn fields_making_a_one_off_recurring_promotes_its_plan_values() {
    let mut s = Store::open_in_memory().unwrap();
    let (id, own) = one_off(&mut s);
    // An undated base row that the own-date value overrides, and one it does not.
    add_base(&s, &id, "k", 50.0);
    add_base(&s, &id, "base_only", 60.0);
    s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
    s.set_field(&id, None, "p", "felt", ACTUAL, &num(2.0))
        .unwrap();
    let before = dump(&s);

    s.set_recur(&id, own, Some(Rule::Daily)).unwrap();
    let next = d("2026-10-08");
    let plan = |day| keys(&s, &id, day);
    // The plan value is series-level now: it shows on every occurrence.
    assert_eq!(
        plan(next),
        vec![("base_only".into(), num(60.0)), ("k".into(), num(1.0))]
    );
    assert_eq!(plan(own), plan(next));
    // The actual value stays on the first day only.
    let actual = |day| s.fields_for(&id, day).unwrap()[0].actual.clone();
    assert_eq!(actual(own), vec![field("felt", num(2.0))]);
    assert!(actual(next).is_empty());
    assert!(fields(&s, &id).contains(&(Some("2026-10-07".into()), r#"{"number":2.0}"#.into())));

    s.undo().unwrap();
    assert_eq!(dump(&s), before);
}

// --- batch reads -----------------------------------------------------------

#[test]
fn fields_batch_matches_single_reads_in_request_order() {
    let mut s = Store::open_in_memory().unwrap();
    let a = series_with_fields(&mut s);
    let b = s
        .create_item(&new_item("Dentist", "2026-10-07", 600, 30))
        .unwrap();
    s.set_field(&b, Some(d("2026-10-07")), "q", "x", ACTUAL, &num(7.0))
        .unwrap();
    let nothing = s
        .create_item(&new_item("Empty", "2026-10-08", 600, 30))
        .unwrap();

    let requests = [
        (b.as_str(), d("2026-10-07")),
        (a.as_str(), mon(2)),
        (a.as_str(), mon(0)),
        (nothing.as_str(), d("2026-10-08")),
        (a.as_str(), mon(2)), // repeated
        ("missing", mon(0)),
    ];
    let batch = s.fields_for_occurrences(&requests).unwrap();
    assert_eq!(batch.len(), requests.len());
    for ((id, day), got) in requests.iter().zip(&batch) {
        assert_eq!(got, &s.fields_for(id, *day).unwrap(), "{id} {day}");
    }
    assert_eq!(batch[1], batch[4]);
    assert_ne!(batch[1], batch[2]);
    assert!(batch[3].is_empty() && batch[5].is_empty());
    assert!(s.fields_for_occurrences(&[]).unwrap().is_empty());
}

static STATEMENTS: AtomicUsize = AtomicUsize::new(0);

fn count_statement(event: rusqlite::trace::TraceEvent<'_>) {
    if let rusqlite::trace::TraceEvent::Stmt(..) = event {
        STATEMENTS.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn fields_batch_read_runs_one_statement_however_many_occurrences() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    s.set_field(&id, None, "p", "k", PLAN, &num(1.0)).unwrap();
    let mut requests = Vec::new();
    for n in 0..30 {
        let item = s
            .create_item(&new_item("One", "2026-10-07", 600, 30 + n))
            .unwrap();
        s.set_field(
            &item,
            Some(d("2026-10-07")),
            "p",
            "k",
            PLAN,
            &num(f64::from(n)),
        )
        .unwrap();
        requests.push(item);
    }
    let mut occurrences: Vec<(&str, Date)> = requests
        .iter()
        .map(|i| (i.as_str(), d("2026-10-07")))
        .collect();
    occurrences.extend((0..4).map(|n| (id.as_str(), mon(n))));

    s.conn().trace_v2(
        rusqlite::trace::TraceEventCodes::SQLITE_TRACE_STMT,
        Some(count_statement),
    );
    let before = STATEMENTS.load(Ordering::SeqCst);
    let batch = s.fields_for_occurrences(&occurrences).unwrap();
    let ran = STATEMENTS.load(Ordering::SeqCst) - before;
    s.conn()
        .trace_v2(rusqlite::trace::TraceEventCodes::empty(), None);

    assert_eq!(batch.len(), 34);
    assert_eq!(batch[5][0].plan[0].value, num(5.0));
    assert_eq!(ran, 1, "one query for the whole batch");
}

// --- settings --------------------------------------------------------------

#[test]
fn fields_settings_set_read_and_clear() {
    let mut s = Store::open_in_memory().unwrap();
    assert_eq!(s.settings("running").unwrap(), vec![]);
    s.set_setting("running", "weekly_km", &num(40.0)).unwrap();
    s.set_setting(
        "running",
        "days",
        &FieldValue::Segments(vec![Segment::new("a", 1)]),
    )
    .unwrap();
    s.set_setting("other", "weekly_km", &num(1.0)).unwrap();
    // Replacing keeps one row.
    s.set_setting("running", "weekly_km", &num(45.0)).unwrap();

    assert_eq!(
        s.settings("running").unwrap(),
        vec![
            field("days", FieldValue::Segments(vec![Segment::new("a", 1)])),
            field("weekly_km", num(45.0)),
        ]
    );
    assert_eq!(
        s.settings("other").unwrap(),
        vec![field("weekly_km", num(1.0))]
    );

    assert!(s.clear_setting("running", "weekly_km").unwrap());
    assert!(!s.clear_setting("running", "weekly_km").unwrap());
    assert_eq!(s.settings("running").unwrap().len(), 1);
    assert_eq!(s.settings("other").unwrap().len(), 1);
}

#[test]
fn fields_setting_no_ops_leave_no_undo_step() {
    let mut s = Store::open_in_memory().unwrap();
    s.set_setting("p", "k", &num(1.0)).unwrap();
    let before = undo_step_count(&s);
    s.set_setting("p", "k", &num(1.0)).unwrap();
    assert!(!s.clear_setting("p", "missing").unwrap());
    assert!(!s.undismiss("p", "missing").unwrap());
    s.dismiss_proposal("p", "x", 1).unwrap();
    let after_dismiss = undo_step_count(&s);
    s.dismiss_proposal("p", "x", 2).unwrap();
    assert_eq!(after_dismiss, before + 1, "the first dismissal is a step");
    assert_eq!(
        undo_step_count(&s),
        after_dismiss,
        "dismissing again is not"
    );
}

// --- dismissed proposals ---------------------------------------------------

#[test]
fn fields_dismissals_dismiss_undismiss_and_list_per_plugin() {
    let mut s = Store::open_in_memory().unwrap();
    assert!(s.dismissed("p").unwrap().is_empty());
    s.dismiss_proposal("p", "mon-run", 100).unwrap();
    s.dismiss_proposal("p", "wed-run", 200).unwrap();
    s.dismiss_proposal("q", "mon-run", 300).unwrap();
    // Dismissing again keeps the first time.
    s.dismiss_proposal("p", "mon-run", 999).unwrap();

    let keys: std::collections::HashSet<String> = ["mon-run", "wed-run"]
        .into_iter()
        .map(String::from)
        .collect();
    assert_eq!(s.dismissed("p").unwrap(), keys);
    assert_eq!(s.dismissed("q").unwrap().len(), 1);
    let at: i64 = s
        .conn()
        .query_row(
            "SELECT dismissed_at FROM dismissed_proposals WHERE plugin = 'p' AND key = 'mon-run'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(at, 100);

    assert!(s.undismiss("p", "mon-run").unwrap());
    assert!(!s.undismiss("p", "mon-run").unwrap());
    assert_eq!(s.dismissed("p").unwrap().len(), 1);
    assert!(s.dismissed("q").unwrap().contains("mon-run"));
}

#[test]
fn fields_dismissed_since_is_newest_first_bounded_and_per_plugin() {
    let mut s = Store::open_in_memory().unwrap();
    for (plugin, key, at) in [
        ("p", "a", 100),
        ("p", "b", 200),
        ("p", "c", 200),
        ("p", "d", 50),
        ("q", "e", 300),
    ] {
        s.dismiss_proposal(plugin, key, at).unwrap();
    }
    let since = |plugin: &str, ms: i64, limit: usize| s.dismissed_since(plugin, ms, limit).unwrap();

    // Newest first; the same millisecond comes in reverse key order; `since`
    // itself is included; older ones and other plugins' are left out.
    assert_eq!(since("p", 100, 10), ["c", "b", "a"]);
    assert_eq!(since("p", 200, 10), ["c", "b"]);
    assert_eq!(since("q", 0, 10), ["e"]);
    assert_eq!(since("p", 0, 10), ["c", "b", "a", "d"]);
    // At most `limit`, of the newest.
    assert_eq!(since("p", 100, 2), ["c", "b"]);
    assert_eq!(since("p", 100, 1), ["c"]);
    assert!(since("p", 201, 10).is_empty());
    assert!(since("p", 100, 0).is_empty());
    assert!(since("nobody", 0, 10).is_empty());
}

// --- create_item_with_plan -----------------------------------------------

#[test]
fn fields_create_item_with_plan_stores_the_item_and_its_plan_values() {
    let mut s = Store::open_in_memory().unwrap();
    let mut item = new_item("Night", "2026-10-12", 1380, 480);
    item.source = Some("sleep:2026-10-12".into());
    // Fields come back alphabetically.
    let plan = [
        field("note", FieldValue::Text("x".into())),
        field("target", num(8.0)),
    ];

    let id = s
        .create_item_with_plan(&item, "core-sleep", &plan, None)
        .unwrap();

    let stored = s.get_item(&id).unwrap().unwrap();
    assert_eq!(stored.source.as_deref(), Some("sleep:2026-10-12"));
    assert_eq!(
        s.fields_for(&id, d("2026-10-12")).unwrap(),
        vec![data("core-sleep", plan.to_vec(), vec![])]
    );
}

#[test]
fn fields_create_item_with_plan_is_one_undo_step() {
    let mut s = Store::open_in_memory().unwrap();
    let before = undo_step_count(&s);
    let id = s
        .create_item_with_plan(
            &new_item("Night", "2026-10-12", 1380, 480),
            "core-sleep",
            &[field("a", num(1.0)), field("b", num(2.0))],
            Some(Span::new(1380, 1860)),
        )
        .unwrap();
    assert_eq!(undo_step_count(&s), before + 1);

    assert_eq!(
        s.get_actual(&id, d("2026-10-12")).unwrap(),
        Some(Span::new(1380, 1860))
    );

    s.undo().unwrap().expect("a step to undo");
    assert_eq!(s.get_item(&id).unwrap(), None);
    assert_eq!(s.fields_for(&id, d("2026-10-12")).unwrap(), vec![]);
    assert_eq!(s.get_actual(&id, d("2026-10-12")).unwrap(), None);
}

#[test]
fn fields_create_item_with_plan_series_values_are_series_level() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item_with_plan(
            &series("Run", "2026-10-05", Rule::Weekly, None),
            "running",
            &[field("distance", num(8.0))],
            None,
        )
        .unwrap();
    // Every occurrence shows the value.
    assert_eq!(
        s.fields_for(&id, mon(2)).unwrap(),
        vec![data("running", vec![field("distance", num(8.0))], vec![])]
    );
}

#[test]
fn fields_create_item_with_plans_writes_several_plugins_in_one_step() {
    let mut s = Store::open_in_memory().unwrap();
    let before = undo_step_count(&s);
    let id = s
        .create_item_with_plans(
            &new_item("Work", "2026-10-12", 540, 90),
            &[
                ("core-overhead", &[field("before", num(1.0))]),
                ("core", &[field("open", FieldValue::Flag(true))]),
                ("empty", &[]),
            ],
            None,
        )
        .unwrap();
    assert_eq!(undo_step_count(&s), before + 1);
    assert_eq!(
        s.fields_for(&id, d("2026-10-12")).unwrap(),
        vec![
            data("core", vec![field("open", FieldValue::Flag(true))], vec![]),
            data("core-overhead", vec![field("before", num(1.0))], vec![]),
        ]
    );

    s.undo().unwrap().expect("a step to undo");
    assert_eq!(s.get_item(&id).unwrap(), None);
    assert_eq!(s.fields_for(&id, d("2026-10-12")).unwrap(), vec![]);

    // A bad value anywhere stores nothing.
    let bad = s.create_item_with_plans(
        &new_item("Work", "2026-10-12", 540, 90),
        &[
            ("core", &[field("open", FieldValue::Flag(true))]),
            ("p", &[field("n", num(f64::NAN))]),
        ],
        None,
    );
    assert!(bad.is_err());
    assert_eq!(undo_step_count(&s), before);
}

#[test]
fn fields_create_item_with_plan_failure_leaves_nothing_behind() {
    let mut s = Store::open_in_memory().unwrap();
    let rows = |s: &Store| -> i64 {
        s.conn()
            .query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0))
            .unwrap()
    };
    let err = s
        .create_item_with_plan(
            &new_item("Night", "2026-10-12", 1380, 480),
            "core-sleep",
            &[field("bad", num(f64::NAN))],
            None,
        )
        .unwrap_err();
    assert!(matches!(err, StoreError::InvalidPluginData(_)), "{err:?}");
    assert_eq!(rows(&s), 0);
    assert_eq!(undo_step_count(&s), 0);

    // An empty actual is refused before anything is written.
    let err = s
        .create_item_with_plan(
            &new_item("Night", "2026-10-12", 1380, 480),
            "core-sleep",
            &[],
            Some(Span::new(600, 600)),
        )
        .unwrap_err();
    assert!(matches!(err, StoreError::InvalidActual { .. }), "{err:?}");
    assert_eq!(rows(&s), 0);
}

/// The `runs` rows of a Geometry Dash session: a level named and identified,
/// a run, a time, and a second row with cells left out.
fn gd_rows() -> FieldValue {
    FieldValue::Rows(vec![
        Row::new()
            .cell("level", CellValue::Text("Bloodbath".into()))
            .cell("level_id", CellValue::Number(10_565_740.0))
            .cell("start", CellValue::Number(0.0))
            .cell("end", CellValue::Number(52.5))
            .cell("played", CellValue::Duration(40 * 60)),
        Row::new()
            .cell("level", CellValue::Text("Sonic Wave".into()))
            .cell("start", CellValue::Number(34.0))
            .cell("end", CellValue::Number(100.0)),
    ])
}

#[test]
fn fields_rows_round_trip() {
    let mut s = Store::open_in_memory().unwrap();
    let id = weekly(&mut s);
    let day = mon(1);
    let rows = gd_rows();

    // As an item field of one day of a series: stored as a JSON object per row
    // keyed by column, the cells in the order given (the column order) and
    // empty cells left out. The raw text proves the order.
    s.set_field(&id, Some(day), "geometry-dash", "runs", ACTUAL, &rows)
        .unwrap();
    let stored = fields(&s, &id);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].0.as_deref(), Some("2026-10-12"));
    assert_eq!(
        stored[0].1,
        concat!(
            r#"{"rows":[{"level":{"text":"Bloodbath"},"level_id":{"number":10565740.0},"#,
            r#""start":{"number":0.0},"end":{"number":52.5},"played":{"duration":2400}},"#,
            r#"{"level":{"text":"Sonic Wave"},"start":{"number":34.0},"end":{"number":100.0}}]}"#
        )
    );
    let read = s.fields_for(&id, day).unwrap();
    assert_eq!(read[0].actual, vec![field("runs", rows.clone())]);

    // The series-level value and a day's own override are separate rows; the
    // override replaces the whole list on its day and the series value stays.
    let series_level =
        FieldValue::Rows(vec![Row::new().cell("level", CellValue::Text("X".into()))]);
    s.set_field(&id, None, "geometry-dash", "runs", PLAN, &series_level)
        .unwrap();
    let override_rows = FieldValue::Rows(vec![
        Row::new().cell("level", CellValue::Text("Y".into())),
        Row::new().cell("level", CellValue::Text("Z".into())),
    ]);
    s.set_field(
        &id,
        Some(day),
        "geometry-dash",
        "runs",
        PLAN,
        &override_rows,
    )
    .unwrap();
    assert_eq!(
        s.fields_for(&id, day).unwrap()[0].plan,
        vec![field("runs", override_rows.clone())]
    );
    assert_eq!(
        s.fields_for(&id, mon(2)).unwrap()[0].plan,
        vec![field("runs", series_level.clone())]
    );
    // Clearing the override brings the series value back.
    s.clear_field(&id, Some(day), "geometry-dash", "runs", PLAN)
        .unwrap();
    assert_eq!(
        s.fields_for(&id, day).unwrap()[0].plan,
        vec![field("runs", series_level)]
    );

    // As a setting.
    s.set_setting("geometry-dash", "levels", &rows).unwrap();
    assert_eq!(
        s.settings("geometry-dash").unwrap(),
        vec![field("levels", rows.clone())]
    );

    // Replaced whole, an empty list included, and undone as one step.
    let empty = FieldValue::Rows(vec![]);
    s.set_field(&id, Some(day), "geometry-dash", "runs", ACTUAL, &empty)
        .unwrap();
    assert_eq!(
        s.fields_for(&id, day).unwrap()[0].actual,
        vec![field("runs", empty)]
    );
    s.undo().unwrap().expect("a step");
    assert_eq!(
        s.fields_for(&id, day).unwrap()[0].actual,
        vec![field("runs", rows)]
    );
}
