//! `Store::apply_edits`: a batch of plugin-data changes (what a command
//! returns) is one transaction and one undo step, and fails as a whole.

mod common;

use common::{d, new_item, snapshot, undo_step_count};
use diurna_core::Span;
use diurna_sdk::{Field, FieldValue, Phase};
use diurna_store::{CollectionRules, Store, StoreEdit, StoreError};

const TAGS: &str = "sample/tags";

fn label(text: &str) -> Vec<Field> {
    vec![Field::new("label", FieldValue::Text(text.into()))]
}

fn rules() -> CollectionRules {
    CollectionRules::new(["label"], 2)
}

fn put(key: Option<&str>, text: &str) -> StoreEdit {
    StoreEdit::PutEntry {
        plugin: "sample".into(),
        collection: TAGS.into(),
        rules: rules(),
        key: key.map(Into::into),
        fields: label(text),
    }
}

fn a_batch(item: &str) -> Vec<StoreEdit> {
    vec![
        StoreEdit::SetField {
            item_id: item.into(),
            date: None,
            plugin: "sample".into(),
            key: "effort".into(),
            phase: Phase::Plan,
            value: FieldValue::Number(4.0),
        },
        StoreEdit::SetSetting {
            plugin: "sample".into(),
            key: "max_minutes".into(),
            value: FieldValue::Number(90.0),
        },
        put(Some("a"), "alpha"),
        put(None, "beta"),
        StoreEdit::CreateItem {
            item: new_item("Made", "2026-10-13", 600, 30),
            plugin: "sample".into(),
            plan: vec![Field::new("effort", FieldValue::Number(2.0))],
        },
        StoreEdit::SetActual {
            item_id: item.into(),
            date: d("2026-10-12"),
            span: Span::new(540, 600),
        },
    ]
}

/// The item `CreateItem` of [`a_batch`] made: the batch reported its id, the
/// stored item is the one it described and its `effort` plan field holds 2.
fn assert_made(s: &Store, applied: &diurna_store::EditsApplied) {
    assert_eq!(applied.created.len(), 1, "the new item's id is reported");
    let made = s
        .get_item(&applied.created[0])
        .unwrap()
        .expect("the reported id is the stored item");
    assert_eq!(made.id, applied.created[0]);
    assert_eq!(made.title, "Made");
    assert_eq!(made.date, d("2026-10-13"));
    let data = s.fields_for(&made.id, d("2026-10-13")).unwrap();
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].plugin, "sample");
    assert_eq!(
        data[0].plan,
        [Field::new("effort", FieldValue::Number(2.0))]
    );
}

#[test]
fn store_apply_edits_is_one_undo_step() {
    let mut s = Store::open_in_memory().unwrap();
    let item = s
        .create_item(&new_item("Task", "2026-10-12", 540, 60))
        .unwrap();
    let before = snapshot(&s);
    let steps = undo_step_count(&s);

    let applied = s.apply_edits("Go", &a_batch(&item)).unwrap();

    assert_made(&s, &applied);
    assert_eq!(undo_step_count(&s), steps + 1, "one step for six edits");
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Go"));
    assert_eq!(s.list_collection_entries(TAGS).unwrap().len(), 2);
    assert_eq!(
        s.get_actual(&item, d("2026-10-12")).unwrap(),
        Some(Span::new(540, 600))
    );
    assert_eq!(
        s.settings("sample").unwrap(),
        [Field::new("max_minutes", FieldValue::Number(90.0))]
    );
    assert_ne!(snapshot(&s), before);

    // One undo reverts all of it, and nothing else.
    let undone = s.undo().unwrap().expect("a step to undo");
    assert_eq!(undone.label, "Go");
    assert_eq!(snapshot(&s), before);
    assert_eq!(undo_step_count(&s), steps);
}

#[test]
fn store_apply_edits_later_edits_see_earlier_ones() {
    let mut s = Store::open_in_memory().unwrap();
    // The second put sees the first one's entry: it is a duplicate label
    // (`unique`) and the collection is also at its limit of two.
    let err = s
        .apply_edits("Go", &[put(Some("a"), "alpha"), put(None, "alpha")])
        .unwrap_err();
    assert!(matches!(err.error, StoreError::NotUnique { .. }), "{err:?}");
    assert_eq!(err.index, Some(1), "the second put failed");
    // A delete after a put removes what the put added.
    s.apply_edits(
        "Go",
        &[
            put(Some("a"), "alpha"),
            StoreEdit::DeleteEntry {
                collection: TAGS.into(),
                key: "a".into(),
            },
        ],
    )
    .unwrap();
    assert!(s.list_collection_entries(TAGS).unwrap().is_empty());
}

#[test]
fn store_apply_edits_one_failure_rolls_everything_back() {
    let mut s = Store::open_in_memory().unwrap();
    let item = s
        .create_item(&new_item("Task", "2026-10-12", 540, 60))
        .unwrap();
    s.apply_edits("Seed", &[put(Some("seed"), "one"), put(Some("two"), "two")])
        .unwrap();
    let before = snapshot(&s);
    let steps = undo_step_count(&s);

    // The third put finds the collection full; the earlier edits were
    // written inside the transaction and must go.
    let mut batch = a_batch(&item);
    batch.insert(
        2,
        StoreEdit::ClearSetting {
            plugin: "sample".into(),
            key: "max_minutes".into(),
        },
    );
    let err = s.apply_edits("Go", &batch).unwrap_err();
    assert!(
        matches!(err.error, StoreError::CollectionFull { .. }),
        "{err:?}"
    );
    assert_eq!(err.index, Some(3), "the put after the three that fit");

    assert_eq!(snapshot(&s), before, "nothing of the batch stayed");
    assert_eq!(undo_step_count(&s), steps, "no step was recorded");
}

#[test]
fn store_apply_edits_missing_targets_fail_the_batch() {
    let mut s = Store::open_in_memory().unwrap();
    let missing_item = StoreEdit::SetField {
        item_id: "nope".into(),
        date: None,
        plugin: "sample".into(),
        key: "effort".into(),
        phase: Phase::Plan,
        value: FieldValue::Number(1.0),
    };
    let err = s.apply_edits("Go", &[missing_item]).unwrap_err();
    assert!(matches!(err.error, StoreError::ItemNotFound(_)), "{err:?}");
    assert_eq!(err.index, Some(0));
    let missing_entry = StoreEdit::DeleteEntry {
        collection: TAGS.into(),
        key: "nope".into(),
    };
    let err = s.apply_edits("Go", &[missing_entry]).unwrap_err();
    assert!(
        matches!(err.error, StoreError::EntryNotFound { .. }),
        "{err:?}"
    );
    let empty_actual = StoreEdit::SetActual {
        item_id: "x".into(),
        date: d("2026-10-12"),
        span: Span::new(10, 10),
    };
    // Found before the step opens, and still named by its place.
    let err = s
        .apply_edits("Go", &[put(None, "x"), empty_actual])
        .unwrap_err();
    assert!(
        matches!(err.error, StoreError::InvalidActual { .. }),
        "{err:?}"
    );
    assert_eq!(err.index, Some(1));
}

#[test]
fn store_apply_edits_clearing_what_is_not_there_and_no_edits_leave_no_step() {
    let mut s = Store::open_in_memory().unwrap();
    let item = s
        .create_item(&new_item("Task", "2026-10-12", 540, 60))
        .unwrap();
    let steps = undo_step_count(&s);
    s.apply_edits(
        "Go",
        &[
            StoreEdit::ClearSetting {
                plugin: "sample".into(),
                key: "k".into(),
            },
            StoreEdit::ClearField {
                item_id: item,
                date: None,
                plugin: "sample".into(),
                key: "effort".into(),
                phase: Phase::Plan,
            },
        ],
    )
    .unwrap();
    s.apply_edits("Go", &[]).unwrap();
    assert_eq!(undo_step_count(&s), steps);
}

#[test]
fn store_apply_edits_unlogged_records_no_step_and_cuts_history() {
    let mut s = Store::open_in_memory().unwrap();
    let item = s
        .create_item(&new_item("Task", "2026-10-12", 540, 60))
        .unwrap();
    let log_rows = |s: &Store| -> i64 {
        s.conn()
            .query_row("SELECT COUNT(*) FROM undo_log", [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(undo_step_count(&s), 1);
    assert!(s.next_undo_label().unwrap().is_some());
    let logged = log_rows(&s);

    // A batch that fails as a whole leaves nothing, the history included.
    let failing = [
        put(Some("a"), "alpha"),
        StoreEdit::DeleteEntry {
            collection: TAGS.into(),
            key: "nope".into(),
        },
    ];
    let before = snapshot(&s);
    let err = s.apply_edits_unlogged(&failing).unwrap_err();
    assert_eq!(err.index, Some(1));
    assert!(matches!(err.error, StoreError::EntryNotFound { .. }));
    assert_eq!(snapshot(&s), before);
    assert_eq!(undo_step_count(&s), 1, "a failed batch keeps the history");
    assert_eq!(log_rows(&s), logged);

    // An empty batch writes nothing, so it cuts nothing.
    s.apply_edits_unlogged(&[]).unwrap();
    assert_eq!(undo_step_count(&s), 1);

    // A good batch makes the same changes as `apply_edits`, records no step
    // and is an undo barrier: the step recorded before it is gone.
    let applied = s.apply_edits_unlogged(&a_batch(&item)).unwrap();
    assert_made(&s, &applied);
    assert_ne!(snapshot(&s), before);
    assert_eq!(s.list_collection_entries(TAGS).unwrap().len(), 2);
    assert_eq!(undo_step_count(&s), 0);
    assert_eq!(s.next_undo_label().unwrap(), None);
    assert_eq!(log_rows(&s), 0, "no statement was logged either");
    let after = snapshot(&s);
    assert_eq!(s.undo().unwrap(), None);
    assert_eq!(snapshot(&s), after);

    // Steps recorded afterwards undo as usual, back to the barrier.
    s.apply_edits("Go", &[put(Some("c"), "gamma")]).unwrap_err();
    assert_eq!(undo_step_count(&s), 0, "the full collection refuses");
    s.apply_edits(
        "Go",
        &[StoreEdit::DeleteEntry {
            collection: TAGS.into(),
            key: "a".into(),
        }],
    )
    .unwrap();
    assert_eq!(undo_step_count(&s), 1);
    s.undo().unwrap();
    assert_eq!(snapshot(&s), after);
    assert_eq!(s.undo().unwrap(), None);
}
