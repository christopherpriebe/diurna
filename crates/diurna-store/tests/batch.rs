//! Integration tests for creating several items as one undo step.

mod common;

use common::{d, new_item, undo_step_count};
use diurna_sdk::{Field, FieldValue};
use diurna_store::{NewEntry, NewTask, PlannedItem, Store, StoreError, TaskFields};

fn planned(title: &str, date: &str, start: i32) -> PlannedItem {
    PlannedItem {
        item: new_item(title, date, start, 30),
        plans: Vec::new(),
    }
}

fn titles(s: &Store, date: &str) -> Vec<String> {
    s.occurrences(d(date), d(date))
        .unwrap()
        .into_iter()
        .filter(|o| o.date == d(date))
        .map(|o| o.title)
        .collect()
}

#[test]
fn a_batch_is_one_undo_step_and_undo_removes_every_item() {
    let mut s = Store::open_in_memory().unwrap();
    let before = undo_step_count(&s);

    let ids = s
        .create_items_with_plans(
            &[
                planned("A", "2026-10-14", 540),
                planned("B", "2026-10-15", 600),
                planned("C", "2026-10-15", 660),
            ],
            "Copy week",
        )
        .unwrap();

    assert_eq!(ids.len(), 3);
    assert_eq!(undo_step_count(&s), before + 1);
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Copy week"));
    assert_eq!(titles(&s, "2026-10-15"), ["B", "C"]);

    let undone = s.undo().unwrap().expect("a step");
    assert_eq!(undone.label, "Copy week");
    assert!(titles(&s, "2026-10-14").is_empty());
    assert!(titles(&s, "2026-10-15").is_empty());
    assert!(s.get_item(&ids[0]).unwrap().is_none());
    assert_eq!(undo_step_count(&s), before);
}

#[test]
fn a_batch_writes_each_items_plan_values() {
    let mut s = Store::open_in_memory().unwrap();
    let mut item = planned("Run", "2026-10-14", 540);
    item.plans = vec![(
        "running".into(),
        vec![Field::new("distance", FieldValue::Number(8.0))],
    )];

    let ids = s.create_items_with_plans(&[item], "Copy day").unwrap();

    let data = s.fields_for(&ids[0], d("2026-10-14")).unwrap();
    assert_eq!(data[0].plugin, "running");
    assert_eq!(data[0].plan[0].value, FieldValue::Number(8.0));
}

#[test]
fn a_refused_item_creates_nothing_and_records_no_step() {
    let mut s = Store::open_in_memory().unwrap();
    let before = undo_step_count(&s);
    let mut bad = planned("Bad", "2026-10-15", 540);
    bad.item.dur_min = -5;

    let err = s
        .create_items_with_plans(&[planned("A", "2026-10-14", 540), bad], "Copy day")
        .unwrap_err();

    assert!(matches!(err, StoreError::InvalidInput { .. }), "{err:?}");
    assert!(titles(&s, "2026-10-14").is_empty());
    assert_eq!(undo_step_count(&s), before);
}

#[test]
fn an_empty_batch_records_no_step() {
    let mut s = Store::open_in_memory().unwrap();
    let before = undo_step_count(&s);

    let ids = s.create_items_with_plans(&[], "Copy day").unwrap();

    assert!(ids.is_empty());
    assert_eq!(undo_step_count(&s), before);
}

fn task(text: &str) -> NewEntry {
    NewEntry::Task(NewTask {
        fields: TaskFields {
            text: text.into(),
            due: None,
            priority: None,
            estimate_min: None,
        },
        parent_id: None,
        link: None,
    })
}

fn item_entry(title: &str, date: &str, start: i32) -> NewEntry {
    NewEntry::Item(planned(title, date, start))
}

#[test]
fn create_entries_writes_items_and_todos_as_one_step_and_one_undo_removes_all() {
    let mut s = Store::open_in_memory().unwrap();
    let before = undo_step_count(&s);

    let ids = s
        .create_entries(
            &[
                item_entry("Gym", "2026-10-14", 540),
                task("Pack bag"),
                item_entry("Call", "2026-10-14", 600),
            ],
            "Add items and todos",
        )
        .unwrap();

    assert_eq!(ids.len(), 3);
    assert_eq!(undo_step_count(&s), before + 1);
    assert_eq!(
        s.next_undo_label().unwrap().as_deref(),
        Some("Add items and todos")
    );
    assert_eq!(titles(&s, "2026-10-14"), ["Gym", "Call"]);
    assert_eq!(s.get_todo(&ids[1]).unwrap().unwrap().text, "Pack bag");

    let undone = s.undo().unwrap().expect("a step");
    assert_eq!(undone.label, "Add items and todos");
    assert!(titles(&s, "2026-10-14").is_empty());
    assert!(s.get_todo(&ids[1]).unwrap().is_none());
    assert_eq!(undo_step_count(&s), before);
}

#[test]
fn create_entries_with_an_empty_todo_writes_nothing_and_records_no_step() {
    let mut s = Store::open_in_memory().unwrap();
    let before = undo_step_count(&s);

    let err = s
        .create_entries(
            &[item_entry("Gym", "2026-10-14", 540), task("   ")],
            "Add items and todos",
        )
        .unwrap_err();

    assert!(matches!(err, StoreError::EmptyTodo), "{err:?}");
    assert!(titles(&s, "2026-10-14").is_empty());
    assert_eq!(undo_step_count(&s), before);

    assert!(s.create_entries(&[], "Add items").unwrap().is_empty());
    assert_eq!(undo_step_count(&s), before);
}

#[test]
fn create_entries_keeps_the_input_order_of_ids() {
    let mut s = Store::open_in_memory().unwrap();

    let ids = s
        .create_entries(
            &[
                task("One"),
                item_entry("Two", "2026-10-14", 540),
                task("Three"),
            ],
            "Add items and todos",
        )
        .unwrap();

    assert_eq!(s.get_todo(&ids[0]).unwrap().unwrap().text, "One");
    assert_eq!(s.get_item(&ids[1]).unwrap().unwrap().title, "Two");
    assert_eq!(s.get_todo(&ids[2]).unwrap().unwrap().text, "Three");
}

#[test]
fn new_entry_check_refuses_a_blank_todo_and_a_bad_estimate() {
    assert!(task("Fine").check().is_ok());
    assert!(matches!(task(" ").check(), Err(StoreError::EmptyTodo)));
    let NewEntry::Task(mut bad) = task("Long") else {
        unreachable!()
    };
    bad.fields.estimate_min = Some(2000);
    assert!(matches!(
        NewEntry::Task(bad).check(),
        Err(StoreError::InvalidEstimate(2000))
    ));
    let mut item = planned("Bad", "2026-10-15", 540);
    item.item.dur_min = -5;
    assert!(matches!(
        NewEntry::Item(item).check(),
        Err(StoreError::InvalidInput { .. })
    ));
}
