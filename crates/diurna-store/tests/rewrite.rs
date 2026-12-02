//! Rewriting stored values for migrations (`rewrite_*`): finding every value a
//! plugin stored and replacing one without an undo step.

mod common;

use common::{d, series, undo_step_count};
use diurna_core::{Date, Rule};
use diurna_sdk::{CellValue, FieldValue, Phase, Row};
use diurna_store::{NewItem, Store, StoreError, StoredValue, ValuePlace};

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

/// The message of an `InvalidPluginData`, panicking on any other result.
fn invalid_plugin_data<T: std::fmt::Debug>(result: Result<T, StoreError>) -> String {
    match result {
        Err(StoreError::InvalidPluginData(message)) => message,
        other => panic!("expected InvalidPluginData, got {other:?}"),
    }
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

    // A step recorded after the barrier, which a failed rewrite must not cut.
    store
        .set_setting("gym", "later", &FieldValue::Text("x".into()))
        .unwrap();
    let after = store.plugin_values("gym").unwrap();
    let label = store.next_undo_label().unwrap();
    assert_eq!(label.as_deref(), Some("Change setting"));
    let steps = undo_step_count(&store);

    // A slot that is gone, and a number that cannot be stored.
    let gone = diurna_store::StoredValue {
        key: "missing".into(),
        ..after[0].clone()
    };
    let message = invalid_plugin_data(store.replace_value("gym", &gone, &rows));
    assert!(message.contains("gone"), "{message}");
    assert_eq!(store.plugin_values("gym").unwrap(), after);
    assert_eq!(store.next_undo_label().unwrap(), label);
    assert_eq!(undo_step_count(&store), steps);

    invalid_plugin_data(store.replace_value("gym", &after[0], &FieldValue::Number(f64::NAN)));
    assert_eq!(store.plugin_values("gym").unwrap(), after);
    assert_eq!(store.next_undo_label().unwrap(), label);
    assert_eq!(undo_step_count(&store), steps);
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
    invalid_plugin_data(store.replace_values("gym", &[(&values[0], &new), (&values[1], &nan)]));
    assert_eq!(store.plugin_values("gym").unwrap(), values);
    assert_eq!(
        store.next_undo_label().unwrap().as_deref(),
        Some("Change setting"),
        "the history was not cut"
    );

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

#[test]
fn rewrite_replace_value_writes_the_series_level_slot_and_leaves_overrides() {
    let mut store = Store::open_in_memory().unwrap();
    let id = store
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    let monday = d("2026-10-12");
    let text = |t: &str| FieldValue::Text(t.into());
    store
        .set_field(&id, None, "gym", "plan", Phase::Plan, &text("old"))
        .unwrap();
    store
        .set_field(&id, Some(monday), "gym", "plan", Phase::Plan, &text("day"))
        .unwrap();

    // The series-level slot (no date) comes first, then the override.
    let values = store.plugin_values("gym").unwrap();
    assert_eq!(values.len(), 2);
    assert!(matches!(
        &values[0].place,
        ValuePlace::Field {
            date: None,
            phase: Phase::Plan,
            ..
        }
    ));
    assert!(matches!(
        &values[1].place,
        ValuePlace::Field { date: Some(on), .. } if *on == monday
    ));

    store
        .replace_value("gym", &values[0], &FieldValue::Number(1.0))
        .unwrap();

    let after = store.plugin_values("gym").unwrap();
    assert_eq!(after[0].place, values[0].place);
    assert_eq!(after[0].value, FieldValue::Number(1.0));
    assert_eq!(after[1], values[1], "the override is untouched");
    assert_eq!(after[1].value, text("day"));
}

/// One item with `gym.plan` and `other.plan` in the same slot, a `gym.days`
/// and an `other.days` setting, and a key each plugin has alone.
fn two_plugins() -> Store {
    let mut store = Store::open_in_memory().unwrap();
    let id = store
        .create_item(&NewItem::one_off("gym/workout", "Legs", day(), 540, 60))
        .unwrap();
    let text = |t: &str| FieldValue::Text(t.into());
    for (plugin, key, value) in [
        ("gym", "plan", "a"),
        ("other", "plan", "x"),
        ("other", "only_other", "o"),
    ] {
        store
            .set_field(&id, None, plugin, key, Phase::Plan, &text(value))
            .unwrap();
    }
    for (plugin, key, value) in [
        ("gym", "days", "mon"),
        ("other", "days", "tue"),
        ("other", "only_other", "o"),
    ] {
        store.set_setting(plugin, key, &text(value)).unwrap();
    }
    store
}

/// The stored value of `plugin` called `key`, a setting if `setting`.
fn stored(store: &Store, plugin: &str, key: &str, setting: bool) -> StoredValue {
    store
        .plugin_values(plugin)
        .unwrap()
        .into_iter()
        .find(|v| v.key == key && (v.place == ValuePlace::Setting) == setting)
        .unwrap_or_else(|| panic!("{plugin}.{key} is not stored"))
}

#[test]
fn rewrite_replace_value_touches_only_the_named_plugin() {
    let mut store = two_plugins();
    let text = |t: &str| FieldValue::Text(t.into());
    let other_before = store.plugin_values("other").unwrap();

    // The same slot and key in two plugins: only the named one is written.
    let gym_plan = stored(&store, "gym", "plan", false);
    store.replace_value("gym", &gym_plan, &text("new")).unwrap();
    assert_eq!(stored(&store, "gym", "plan", false).value, text("new"));
    assert_eq!(stored(&store, "other", "plan", false).value, text("x"));

    // The same for a setting key.
    let gym_days = stored(&store, "gym", "days", true);
    store.replace_value("gym", &gym_days, &text("fri")).unwrap();
    assert_eq!(stored(&store, "gym", "days", true).value, text("fri"));
    assert_eq!(stored(&store, "other", "days", true).value, text("tue"));
    assert_eq!(store.plugin_values("other").unwrap(), other_before);

    // A slot only the other plugin has is gone for this one.
    let steps = undo_step_count(&store);
    let label = store.next_undo_label().unwrap();
    let gym_before = store.plugin_values("gym").unwrap();
    for setting in [false, true] {
        let theirs = stored(&store, "other", "only_other", setting);
        let message = invalid_plugin_data(store.replace_value("gym", &theirs, &text("stolen")));
        assert!(message.contains("gone"), "{message}");
        assert_eq!(store.plugin_values("other").unwrap(), other_before);
        assert_eq!(store.plugin_values("gym").unwrap(), gym_before);
    }
    // A failed rewrite changes no history.
    assert_eq!(undo_step_count(&store), steps);
    assert_eq!(store.next_undo_label().unwrap(), label);
}

#[test]
fn rewrite_plugin_values_come_in_the_documented_order() {
    let mut store = Store::open_in_memory().unwrap();
    let id = store
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    let monday = d("2026-10-12");
    let one = FieldValue::Number(1.0);
    // Written in an order that is none of the documented one.
    for (date, key, phase) in [
        (None, "b", Phase::Plan),
        (Some(monday), "a", Phase::Plan),
        (Some(monday), "a", Phase::Actual),
        (None, "a", Phase::Plan),
    ] {
        store.set_field(&id, date, "gym", key, phase, &one).unwrap();
    }
    store.set_setting("gym", "z", &one).unwrap();
    store.set_setting("gym", "a", &one).unwrap();

    // Fields by item, day (the series-level slot first), phase (as stored:
    // `actual` before `plan`) and key; then settings by key.
    let order: Vec<(Option<Date>, Option<Phase>, String)> = store
        .plugin_values("gym")
        .unwrap()
        .into_iter()
        .map(|v| match v.place {
            ValuePlace::Field { date, phase, .. } => (date, Some(phase), v.key),
            ValuePlace::Setting => (None, None, v.key),
        })
        .collect();
    assert_eq!(
        order,
        vec![
            (None, Some(Phase::Plan), "a".to_string()),
            (None, Some(Phase::Plan), "b".to_string()),
            (Some(monday), Some(Phase::Actual), "a".to_string()),
            (Some(monday), Some(Phase::Plan), "a".to_string()),
            (None, None, "a".to_string()),
            (None, None, "z".to_string()),
        ]
    );
}
