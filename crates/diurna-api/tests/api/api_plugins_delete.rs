//! Deleting a series reports the types of its detached copies as well as its
//! own (`api_plugins_delete_*`): the copies go with the series, and a "this
//! day" type change may have given one a type some plugin reads.

use crate::common::*;
use diurna_api as api;
use diurna_store::{EditScope, ItemEdit, TypeChange};

const CHORE: &str = "chorer/chore";

/// A db with the chorer plugin (it plans from `chorer/chore` items) and a
/// daily event series whose 12th was detached and then retyped to a chore.
/// Returns the db and the series id; the plugins have caught up.
fn series_with_a_retyped_copy() -> (diurna_api::Db, String) {
    let db = db();
    register_chorer(&db);
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let id = api::create_item(
        &mut db.lock_store(),
        series("Gym", "2026-10-05", diurna_core::Rule::Daily, None),
    )
    .unwrap();
    {
        let mut store = db.lock_store();
        let day = diurna_core::Date::parse("2026-10-12").unwrap();
        let copy = store
            .edit_occurrence(&id, day, EditScope::This, &ItemEdit::default())
            .unwrap();
        let change = TypeChange {
            type_id: CHORE.into(),
            place: None,
        };
        store
            .set_item_type(&copy, day, EditScope::All, &change)
            .unwrap();
        assert_eq!(store.detached_types(&id).unwrap(), [CHORE.to_string()]);
    }
    settle(&db);
    assert_eq!(db.host().next_due_ms(), None, "the plugins have caught up");
    (db, id)
}

/// Deletes an item the way the `delete_item` command does: the item's type and
/// those of its detached copies are reported as changed.
fn delete(db: &diurna_api::Db, id: &str) {
    db.changing(|store, _, touch| {
        touch.item_and_copies(store, id);
        api::delete_item(store, id)
    })
    .unwrap();
}

#[test]
fn api_plugins_delete_series_recomputes_plugins_that_read_a_retyped_copy() {
    let (db, id) = series_with_a_retyped_copy();

    delete(&db, &id);

    assert!(
        db.host().next_due_ms().is_some(),
        "the deleted copy was a chore, so the chorer is dirty"
    );
    let result = db.recompute_pending(true).unwrap().unwrap();
    assert!(
        result.result.planned.contains(&"chorer".to_owned()),
        "the chorer planned again: {:?}",
        result.result.planned
    );
}

#[test]
fn api_plugins_delete_series_without_copies_leaves_other_types_alone() {
    let db = db();
    register_chorer(&db);
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    let id = api::create_item(
        &mut db.lock_store(),
        series("Gym", "2026-10-05", diurna_core::Rule::Daily, None),
    )
    .unwrap();
    settle(&db);

    delete(&db, &id);

    // The series is a core/event: the chorer does not read it.
    let planned = db
        .recompute_pending(true)
        .unwrap()
        .map(|r| r.result.planned)
        .unwrap_or_default();
    assert!(!planned.contains(&"chorer".to_owned()), "{planned:?}");
}
