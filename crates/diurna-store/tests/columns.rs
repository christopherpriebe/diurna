//! How stored text columns become typed values: a stored date that is not a
//! real day, and the phase column.

mod common;

use common::{d, new_item};
use diurna_sdk::{FieldValue, Phase};
use diurna_store::{Store, StoreError, StoredValue, ValuePlace};

/// The table named by a `MalformedRow`, panicking on any other result.
fn malformed_table<T: std::fmt::Debug>(result: Result<T, StoreError>) -> &'static str {
    match result {
        Err(StoreError::MalformedRow { table, .. }) => table,
        other => panic!("expected MalformedRow, got {other:?}"),
    }
}

/// `2026-02-30` passes the schema's `YYYY-MM-DD` shape check but is no day.
const BAD: &str = "2026-02-30";

/// A store with one item `it` and a todo `t`, and `sql` run against it.
fn store_with(sql: &str) -> Store {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Anchor", "2026-02-10", 60, 30))
        .unwrap();
    let conn = s.conn();
    conn.execute("UPDATE items SET id = 'it' WHERE id = ?1", [&id])
        .unwrap();
    conn.execute("INSERT INTO todos (id, text) VALUES ('t', 'Todo')", [])
        .unwrap();
    conn.execute_batch(sql).unwrap();
    s
}

#[test]
fn malformed_stored_date_is_malformed_row() {
    // An item's own date.
    let s = store_with(&format!("UPDATE items SET date = '{BAD}' WHERE id = 'it'"));
    assert_eq!(malformed_table(s.get_item("it")), "items");

    // A todo's due date and the day of its link.
    let s = store_with(&format!("UPDATE todos SET due = '{BAD}' WHERE id = 't'"));
    assert_eq!(malformed_table(s.get_todo("t")), "todos");
    let s = store_with(&format!(
        "UPDATE todos SET block_id = 'it', block_date = '{BAD}' WHERE id = 't'"
    ));
    assert_eq!(malformed_table(s.list_todos()), "todos");

    // A logged actual, read with the occurrences around it.
    let s = store_with(&format!(
        "INSERT INTO item_actuals (item_id, date, start_min, end_min)
         VALUES ('it', '{BAD}', 60, 90)"
    ));
    assert_eq!(
        malformed_table(s.occurrences(d("2026-02-01"), d("2026-03-05"))),
        "item_actuals"
    );

    // A day of a plugin field, through both ways of reading fields.
    let s = store_with(&format!(
        "INSERT INTO item_fields (item_id, date, plugin, key, phase, value_json)
         VALUES ('it', '{BAD}', 'p', 'k', 'plan', '{{\"flag\":true}}')"
    ));
    assert_eq!(
        malformed_table(
            s.fields_for_occurrences(&[("it", d("2026-02-01")), ("it", d("2026-03-05"))])
        ),
        "item_fields"
    );
    assert_eq!(malformed_table(s.plugin_values("p")), "item_fields");

    // A fill skip.
    let s = store_with(&format!(
        "INSERT INTO todo_fill_skips (todo_id, item_id, date) VALUES ('t', 'it', '{BAD}')"
    ));
    assert_eq!(
        malformed_table(s.fill_plan(d("2026-02-01"), 480)),
        "todo_fill_skips"
    );

    // The date of the earliest item.
    let s = store_with(&format!("UPDATE items SET date = '{BAD}' WHERE id = 'it'"));
    assert_eq!(
        malformed_table(s.earliest_item_date(&["core/event".to_string()])),
        "items"
    );
}

#[test]
fn rewrite_refuses_a_value_in_the_phase_both() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Anchor", "2026-02-10", 60, 30))
        .unwrap();
    s.set_field(&id, None, "p", "k", Phase::Plan, &FieldValue::Flag(true))
        .unwrap();
    // The real stored slot (a one-off keeps its value under its own date),
    // with only the phase changed: the refusal must come from the phase, not
    // from a slot that is gone.
    let stored = s.plugin_values("p").unwrap()[0].clone();
    let ValuePlace::Field { item_id, date, .. } = stored.place.clone() else {
        panic!("expected a field, got {stored:?}");
    };
    assert_eq!(date, Some(d("2026-02-10")), "the slot has its real date");
    let both = StoredValue {
        place: ValuePlace::Field {
            item_id,
            date,
            phase: Phase::Both,
        },
        ..stored.clone()
    };
    let label = s.next_undo_label().unwrap();
    assert!(label.is_some());
    let result = s.replace_value("p", &both, &FieldValue::Flag(false));
    match result {
        Err(StoreError::InvalidPluginData(message)) => {
            assert!(!message.contains("gone"), "{message}");
        }
        other => panic!("expected InvalidPluginData, got {other:?}"),
    }
    // Nothing was rewritten, and the history was not cut.
    assert_eq!(s.next_undo_label().unwrap(), label);
    assert_eq!(s.plugin_values("p").unwrap(), vec![stored]);
    assert_eq!(
        s.plugin_values("p").unwrap()[0].value,
        FieldValue::Flag(true)
    );
}
