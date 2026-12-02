//! Rewriting stored values for migrations (`rewrite_*`): finding every value a
//! plugin stored and replacing one without an undo step.

mod common;

use common::undo_step_count;
use diurna_core::Date;
use diurna_sdk::{CellValue, FieldValue, Phase, Row};
use diurna_store::{NewItem, Store, ValuePlace};

thread_local! {
    /// The SQL this thread's traced connection has run, in order.
    static SQL_LOG: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn log_statement(event: rusqlite::trace::TraceEvent<'_>) {
    if let rusqlite::trace::TraceEvent::Stmt(_, sql) = event {
        SQL_LOG.with(|log| log.borrow_mut().push(sql.to_owned()));
    }
}

/// The SQL `run` executes on `store`, in order.
fn sql_run_by(store: &mut Store, run: impl FnOnce(&mut Store)) -> Vec<String> {
    SQL_LOG.with(|log| log.borrow_mut().clear());
    store.conn().trace_v2(
        rusqlite::trace::TraceEventCodes::SQLITE_TRACE_STMT,
        Some(log_statement),
    );
    run(store);
    store
        .conn()
        .trace_v2(rusqlite::trace::TraceEventCodes::empty(), None);
    SQL_LOG.with(|log| log.borrow().clone())
}

fn day() -> Date {
    Date::parse("2026-10-13").unwrap()
}

#[test]
fn rewrite_plugin_values_lists_fields_and_settings_of_one_plugin() {
    let mut store = Store::open_in_memory().unwrap();
    let id = store
        .create_item(&NewItem::one_off("gym/workout", "Legs", day(), 540, 60))
        .unwrap();
    store
        .set_field(
            &id,
            None,
            "gym",
            "plan",
            Phase::Plan,
            &FieldValue::Text("a".into()),
        )
        .unwrap();
    store
        .set_field(
            &id,
            None,
            "other",
            "plan",
            Phase::Plan,
            &FieldValue::Text("x".into()),
        )
        .unwrap();
    store
        .set_setting("gym", "days", &FieldValue::Text("mon".into()))
        .unwrap();

    let values = store.plugin_values("gym").unwrap();
    assert_eq!(values.len(), 2);
    assert_eq!(values[0].item_type.as_deref(), Some("gym/workout"));
    assert!(matches!(
        &values[0].place,
        ValuePlace::Field { item_id, date: Some(d), phase: Phase::Plan } if *item_id == id && *d == day()
    ));
    assert_eq!(values[1].place, ValuePlace::Setting);
    assert_eq!(values[1].key, "days");
    assert!(store.plugin_values("nobody").unwrap().is_empty());
}

#[test]
fn rewrite_replace_value_is_not_an_undo_step() {
    let mut store = Store::open_in_memory().unwrap();
    let id = store
        .create_item(&NewItem::one_off("gym/workout", "Legs", day(), 540, 60))
        .unwrap();
    store
        .set_field(
            &id,
            None,
            "gym",
            "plan",
            Phase::Plan,
            &FieldValue::Text("old".into()),
        )
        .unwrap();
    store
        .set_setting("gym", "days", &FieldValue::Text("mon".into()))
        .unwrap();
    let label_before = store.next_undo_label().unwrap();

    let rows = FieldValue::Rows(vec![Row::new().cell("n", CellValue::Text("a".into()))]);
    for value in store.plugin_values("gym").unwrap() {
        store.replace_value("gym", &value, &rows).unwrap();
    }
    assert_eq!(label_before.as_deref(), Some("Change setting"));
    assert_eq!(
        store.next_undo_label().unwrap(),
        None,
        "no step was added, and the older ones are behind the barrier"
    );
    assert_eq!(undo_step_count(&store), 0);
    let after = store.plugin_values("gym").unwrap();
    assert!(after.iter().all(|v| v.value == rows));

    // A slot that is gone, and a number that cannot be stored.
    let gone = diurna_store::StoredValue {
        key: "missing".into(),
        ..after[0].clone()
    };
    assert!(store.replace_value("gym", &gone, &rows).is_err());
    assert!(store
        .replace_value("gym", &after[0], &FieldValue::Number(f64::NAN))
        .is_err());
}

#[test]
fn rewrite_replace_values_writes_a_batch_in_one_transaction() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .set_setting("gym", "a", &FieldValue::Text("a".into()))
        .unwrap();
    store
        .set_setting("gym", "b", &FieldValue::Text("b".into()))
        .unwrap();
    let values = store.plugin_values("gym").unwrap();
    let new = FieldValue::Number(1.0);

    // The second slot is gone: the first replacement must not stay.
    let gone = diurna_store::StoredValue {
        key: "missing".into(),
        ..values[1].clone()
    };
    let error = store
        .replace_values("gym", &[(&values[0], &new), (&gone, &new)])
        .unwrap_err();
    assert!(error.to_string().contains("gone"), "{error}");
    assert_eq!(
        store.plugin_values("gym").unwrap(),
        values,
        "the batch left no trace"
    );

    // A value that cannot be stored fails before anything is written.
    let nan = FieldValue::Number(f64::NAN);
    assert!(store
        .replace_values("gym", &[(&values[0], &new), (&values[1], &nan)])
        .is_err());
    assert_eq!(store.plugin_values("gym").unwrap(), values);

    // The failed batches did not touch the history.
    let label = store.next_undo_label().unwrap();
    assert_eq!(label.as_deref(), Some("Change setting"));

    // A good batch is written whole, without an undo step; it is a barrier.
    let steps = undo_step_count(&store);
    assert!(steps > 0);
    store
        .replace_values("gym", &[(&values[0], &new), (&values[1], &new)])
        .unwrap();
    assert!(store
        .plugin_values("gym")
        .unwrap()
        .iter()
        .all(|v| v.value == new));
    assert_eq!(store.next_undo_label().unwrap(), None, "the barrier");
    assert_eq!(undo_step_count(&store), 0);
}

#[test]
fn rewrite_replace_values_takes_the_write_lock_up_front() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .set_setting("gym", "a", &FieldValue::Text("a".into()))
        .unwrap();
    let values = store.plugin_values("gym").unwrap();
    let new = FieldValue::Number(1.0);
    let sql = sql_run_by(&mut store, |s| {
        s.replace_values("gym", &[(&values[0], &new)]).unwrap();
    });
    assert_eq!(sql.first().map(String::as_str), Some("BEGIN IMMEDIATE"));
}
