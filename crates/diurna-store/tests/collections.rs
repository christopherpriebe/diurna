//! Integration tests for the entries of plugin collections: ordering, the
//! `unique` and `max_entries` rules, and that every change is one undo step.

mod common;

use common::{snapshot, undo_step_count};
use diurna_sdk::{Entry, Field, FieldValue};
use diurna_store::{CollectionRules, Store, StoreError};

const LEVELS: &str = "gd/levels";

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

fn rules() -> CollectionRules {
    CollectionRules::new(["level_id"], 100)
}

fn level(name: &str, id: Option<f64>) -> Vec<Field> {
    let mut fields = vec![Field::new("name", FieldValue::Text(name.into()))];
    if let Some(id) = id {
        fields.push(Field::new("level_id", FieldValue::Number(id)));
    }
    fields
}

fn put(s: &mut Store, name: &str, id: Option<f64>) -> Entry {
    s.put_collection_entry("gd", LEVELS, &rules(), None, &level(name, id))
        .unwrap()
}

fn names(s: &Store) -> Vec<String> {
    s.list_collection_entries(LEVELS)
        .unwrap()
        .iter()
        .map(|e| match &e.fields[0].value {
            FieldValue::Text(t) => t.clone(),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn the_schema_has_the_table_and_its_undo_triggers() {
    let s = Store::open_in_memory().unwrap();
    for event in ["insert", "update", "delete"] {
        let found: i64 = s
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'trigger' AND name = ?1",
                [format!("undo_collection_entries_{event}")],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "{event} trigger");
    }
}

#[test]
fn put_generates_stable_keys_and_keeps_order() {
    let mut s = Store::open_in_memory().unwrap();
    let a = put(&mut s, "Bloodbath", Some(10565740.0));
    let b = put(&mut s, "Sonic Wave", None);
    assert_ne!(a.key, b.key);
    assert!(!a.key.is_empty());
    assert_eq!(names(&s), ["Bloodbath", "Sonic Wave"]);

    // Replacing by key keeps the place and the key.
    let again = s
        .put_collection_entry(
            "gd",
            LEVELS,
            &rules(),
            Some(&a.key),
            &level("Bloodbath II", Some(10565740.0)),
        )
        .unwrap();
    assert_eq!(again.key, a.key);
    assert_eq!(names(&s), ["Bloodbath II", "Sonic Wave"]);
    assert_eq!(s.get_collection_entry(LEVELS, &b.key).unwrap(), Some(b));
    assert_eq!(s.get_collection_entry(LEVELS, "nope").unwrap(), None);
    assert!(s.collection_entry_exists(LEVELS, &a.key).unwrap());
}

#[test]
fn a_plugin_can_choose_the_key_of_a_new_entry() {
    let mut s = Store::open_in_memory().unwrap();
    let e = s
        .put_collection_entry("gd", LEVELS, &rules(), Some("lvl-1"), &level("A", None))
        .unwrap();
    assert_eq!(e.key, "lvl-1");
    assert!(s.collection_entry_exists(LEVELS, "lvl-1").unwrap());
}

#[test]
fn store_collection_entries_undo_redo() {
    let mut s = Store::open_in_memory().unwrap();
    let mut states = vec![snapshot(&s)];

    let a = put(&mut s, "A", Some(1.0));
    states.push(snapshot(&s));
    let b = put(&mut s, "B", Some(2.0));
    states.push(snapshot(&s));
    let c = put(&mut s, "C", None);
    states.push(snapshot(&s));
    s.put_collection_entry(
        "gd",
        LEVELS,
        &rules(),
        Some(&b.key),
        &level("B2", Some(2.0)),
    )
    .unwrap();
    states.push(snapshot(&s));
    s.move_collection_entry(LEVELS, &c.key, 0).unwrap();
    states.push(snapshot(&s));
    assert_eq!(names(&s), ["C", "A", "B2"]);
    assert!(s.delete_collection_entry(LEVELS, &a.key).unwrap());
    states.push(snapshot(&s));
    assert_eq!(names(&s), ["C", "B2"]);
    assert_eq!(undo_step_count(&s), 6, "one step per change");

    // Undo walks back through every state, one step each.
    let mut labels = Vec::new();
    for earlier in (0..6).rev() {
        labels.push(s.undo().unwrap().unwrap().label);
        assert_eq!(snapshot(&s), states[earlier], "state {earlier}");
    }
    assert_eq!(
        labels,
        [
            "Delete entry",
            "Move entry",
            "Edit entry",
            "Add entry",
            "Add entry",
            "Add entry"
        ]
    );
    assert_eq!(s.undo().unwrap(), None);

    // Doing it again works as the first time did (there is no redo stack:
    // the user repeats the edit).
    put(&mut s, "A", Some(1.0));
    assert_eq!(names(&s), ["A"]);
}

#[test]
fn store_collection_unique_refused() {
    let mut s = Store::open_in_memory().unwrap();
    let a = put(&mut s, "A", Some(7.0));
    let steps = undo_step_count(&s);

    // A second entry with the same id is refused, in a new entry and in an edit.
    let err = s
        .put_collection_entry("gd", LEVELS, &rules(), None, &level("Other", Some(7.0)))
        .unwrap_err();
    assert!(
        matches!(&err, StoreError::NotUnique { field, existing, .. } if field == "level_id" && *existing == a.key),
        "{err:?}"
    );
    let b = put(&mut s, "B", Some(8.0));
    let err = s
        .put_collection_entry("gd", LEVELS, &rules(), Some(&b.key), &level("B", Some(7.0)))
        .unwrap_err();
    assert!(matches!(err, StoreError::NotUnique { .. }), "{err:?}");
    assert_eq!(undo_step_count(&s), steps + 1, "refusals leave no step");
    assert_eq!(names(&s), ["A", "B"]);

    // Saving an entry with its own id again is fine; entries without the
    // field do not clash; the same value in another collection is fine.
    s.put_collection_entry(
        "gd",
        LEVELS,
        &rules(),
        Some(&a.key),
        &level("A2", Some(7.0)),
    )
    .unwrap();
    put(&mut s, "No id", None);
    put(&mut s, "No id either", None);
    s.put_collection_entry(
        "gd",
        "gd/other",
        &rules(),
        None,
        &level("Elsewhere", Some(7.0)),
    )
    .unwrap();
}

#[test]
fn max_entries_is_enforced_on_new_entries_only() {
    let mut s = Store::open_in_memory().unwrap();
    let two = CollectionRules::new(Vec::<String>::new(), 2);
    let add = |s: &mut Store, name: &str| {
        s.put_collection_entry("gd", LEVELS, &two, None, &level(name, None))
    };
    let a = add(&mut s, "A").unwrap();
    add(&mut s, "B").unwrap();
    let err = add(&mut s, "C").unwrap_err();
    assert!(
        matches!(err, StoreError::CollectionFull { max: 2, .. }),
        "{err:?}"
    );
    // Editing an existing entry is not adding one.
    s.put_collection_entry("gd", LEVELS, &two, Some(&a.key), &level("A2", None))
        .unwrap();
    assert_eq!(names(&s), ["A2", "B"]);
    // Deleting makes room.
    assert!(s.delete_collection_entry(LEVELS, &a.key).unwrap());
    add(&mut s, "C").unwrap();
    assert_eq!(names(&s), ["B", "C"]);
}

#[test]
fn move_repositions_and_clamps() {
    let mut s = Store::open_in_memory().unwrap();
    let keys: Vec<String> = ["A", "B", "C", "D"]
        .iter()
        .map(|n| put(&mut s, n, None).key)
        .collect();
    s.move_collection_entry(LEVELS, &keys[3], 1).unwrap();
    assert_eq!(names(&s), ["A", "D", "B", "C"]);
    s.move_collection_entry(LEVELS, &keys[0], 99).unwrap();
    assert_eq!(names(&s), ["D", "B", "C", "A"]);
    let steps = undo_step_count(&s);
    // Moving to where it is changes nothing and leaves no step.
    s.move_collection_entry(LEVELS, &keys[0], 3).unwrap();
    assert_eq!(undo_step_count(&s), steps);
    let err = s.move_collection_entry(LEVELS, "nope", 0).unwrap_err();
    assert!(matches!(err, StoreError::EntryNotFound { .. }), "{err:?}");
    // A new entry goes to the end, also after deletes and moves.
    s.delete_collection_entry(LEVELS, &keys[1]).unwrap();
    put(&mut s, "E", None);
    assert_eq!(names(&s), ["D", "C", "A", "E"]);
}

#[test]
fn deleting_a_missing_entry_is_a_no_op() {
    let mut s = Store::open_in_memory().unwrap();
    assert!(!s.delete_collection_entry(LEVELS, "nope").unwrap());
    assert_eq!(undo_step_count(&s), 0);
}

#[test]
fn snapshots_are_capped_and_say_so() {
    let mut s = Store::open_in_memory().unwrap();
    for i in 0..5 {
        put(&mut s, &format!("L{i}"), None);
    }
    let (entries, complete) = s.collection_snapshot(LEVELS, 3).unwrap();
    assert_eq!(entries.len(), 3);
    assert!(!complete);
    let (entries, complete) = s.collection_snapshot(LEVELS, 5).unwrap();
    assert_eq!((entries.len(), complete), (5, true));
    assert_eq!(s.collection_snapshot("gd/none", 5).unwrap(), (vec![], true));
}

#[test]
fn collections_are_separate_and_kept_with_their_plugin_name() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "A", None);
    s.put_collection_entry("climb", "climb/routes", &rules(), None, &level("R", None))
        .unwrap();
    assert_eq!(s.list_collection_entries("climb/routes").unwrap().len(), 1);
    assert_eq!(s.list_collection_entries(LEVELS).unwrap().len(), 1);
    let plugins: Vec<String> = s
        .conn()
        .prepare("SELECT plugin FROM collection_entries ORDER BY plugin")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(plugins, ["climb", "gd"]);
}

#[test]
fn bad_input_is_refused() {
    let mut s = Store::open_in_memory().unwrap();
    let err = s
        .put_collection_entry("", LEVELS, &rules(), None, &level("A", None))
        .unwrap_err();
    assert!(matches!(err, StoreError::InvalidPluginData(_)), "{err:?}");
    let nan = [Field::new("level_id", FieldValue::Number(f64::NAN))];
    let err = s
        .put_collection_entry("gd", LEVELS, &rules(), None, &nan)
        .unwrap_err();
    assert!(matches!(err, StoreError::InvalidPluginData(_)), "{err:?}");
    let err = s
        .put_collection_entry("gd", LEVELS, &rules(), Some(""), &level("A", None))
        .unwrap_err();
    assert!(matches!(err, StoreError::InvalidPluginData(_)), "{err:?}");
}

#[test]
fn collections_move_reads_the_order_inside_its_transaction() {
    let mut s = Store::open_in_memory().unwrap();
    let keys: Vec<String> = ["A", "B", "C"]
        .iter()
        .map(|n| put(&mut s, n, None).key)
        .collect();
    let sql = sql_run_by(&mut s, |s| {
        s.move_collection_entry(LEVELS, &keys[2], 0).unwrap();
    });
    let begin = sql
        .iter()
        .position(|q| q.starts_with("BEGIN"))
        .expect("a transaction");
    let read = sql
        .iter()
        .position(|q| q.contains("FROM collection_entries"))
        .expect("the order is read");
    assert!(sql[begin].contains("IMMEDIATE"), "{sql:?}");
    assert!(begin < read, "the order is read after BEGIN: {sql:?}");
    assert_eq!(names(&s), ["C", "A", "B"]);

    // A refused or empty move still leaves no step and no trace.
    let steps = undo_step_count(&s);
    assert!(s.move_collection_entry(LEVELS, "nope", 0).is_err());
    s.move_collection_entry(LEVELS, &keys[2], 0).unwrap();
    assert_eq!(undo_step_count(&s), steps);
}
