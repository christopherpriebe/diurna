//! Integration tests for `Store::set_item_type`: scopes, todos, what is kept
//! and undo.

mod common;

use common::{add_field_as, d, link_of, new_item, running_date, series, snapshot, undo_step_count};
use diurna_core::{Rule, Span};
use diurna_store::{EditScope, Store, StoreError, TypeChange};

const BLOCK: &str = "core/block";
const EVENT: &str = "core/event";
const NIGHT: &str = "core-sleep/night";

fn to(type_id: &str) -> TypeChange {
    TypeChange {
        type_id: type_id.into(),
        place: None,
    }
}

fn type_of(s: &Store, id: &str) -> String {
    s.get_item(id).unwrap().unwrap().type_id
}

fn mondays_block(s: &mut Store) -> String {
    let mut new = series("Work", "2026-10-05", Rule::Weekly, None);
    new.type_id = BLOCK.into();
    s.create_item(&new).unwrap()
}

#[test]
fn store_set_item_type_scopes() {
    let mut s = Store::open_in_memory().unwrap();

    // A one-off: every scope edits it directly.
    let one = s
        .create_item(&new_item("Once", "2026-10-07", 540, 60))
        .unwrap();
    for scope in [EditScope::This, EditScope::Future, EditScope::All] {
        let id = s
            .set_item_type(&one, d("2026-10-07"), scope, &to(BLOCK))
            .unwrap()
            .item_id;
        assert_eq!(id, one);
        assert_eq!(type_of(&s, &one), BLOCK);
        s.set_item_type(&one, d("2026-10-07"), scope, &to(EVENT))
            .unwrap();
    }

    // This: the day is detached with the new type, the series keeps its type.
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    let copy = s
        .set_item_type(&gym, d("2026-10-12"), EditScope::This, &to(BLOCK))
        .unwrap()
        .item_id;
    assert_ne!(copy, gym);
    assert_eq!(type_of(&s, &copy), BLOCK);
    assert_eq!(type_of(&s, &gym), EVENT);
    assert!(!s.get_item(&copy).unwrap().unwrap().is_series());

    // Future: split at the day; the old series ends the day before.
    let later = s
        .set_item_type(&gym, d("2026-10-19"), EditScope::Future, &to(BLOCK))
        .unwrap()
        .item_id;
    assert_ne!(later, gym);
    assert_eq!(type_of(&s, &later), BLOCK);
    assert!(s.get_item(&later).unwrap().unwrap().is_series());
    assert_eq!(type_of(&s, &gym), EVENT);
    assert_eq!(
        s.get_item(&gym).unwrap().unwrap().until,
        Some(d("2026-10-18"))
    );

    // Future on the first day edits the series itself.
    let first = s
        .set_item_type(&gym, d("2026-10-05"), EditScope::Future, &to(NIGHT))
        .unwrap()
        .item_id;
    assert_eq!(first, gym);
    assert_eq!(type_of(&s, &gym), NIGHT);

    // All: the row itself.
    let all = s
        .set_item_type(&later, d("2026-10-26"), EditScope::All, &to(EVENT))
        .unwrap()
        .item_id;
    assert_eq!(all, later);
    assert_eq!(type_of(&s, &later), EVENT);

    // A day the series does not have is refused and changes nothing.
    let before = snapshot(&s);
    let err = s
        .set_item_type(&later, d("2026-10-27"), EditScope::This, &to(BLOCK))
        .unwrap_err();
    assert!(matches!(err, StoreError::NotAnOccurrence { .. }));
    assert_eq!(snapshot(&s), before);

    // An unknown item and an empty type are refused.
    assert!(matches!(
        s.set_item_type("nope", d("2026-10-07"), EditScope::All, &to(BLOCK)),
        Err(StoreError::ItemNotFound(_))
    ));
    assert!(s
        .set_item_type(&one, d("2026-10-07"), EditScope::All, &to(""))
        .is_err());
    assert_eq!(type_of(&s, &one), EVENT);
}

#[test]
fn store_set_item_type_same_type_changes_nothing() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    let before = snapshot(&s);
    let steps = undo_step_count(&s);
    let id = s
        .set_item_type(&gym, d("2026-10-12"), EditScope::This, &to(EVENT))
        .unwrap()
        .item_id;
    assert_eq!(id, gym);
    assert_eq!(snapshot(&s), before);
    assert_eq!(undo_step_count(&s), steps);
}

#[test]
fn store_set_item_type_unlinks_open_todos_keeps_done() {
    let mut s = Store::open_in_memory().unwrap();
    let work = mondays_block(&mut s);
    let open_a = s
        .add_todo_to_block("open a", &work, d("2026-10-12"))
        .unwrap();
    let open_b = s
        .add_todo_to_block("open b", &work, d("2026-10-19"))
        .unwrap();
    let done = s.add_todo_to_block("done", &work, d("2026-10-12")).unwrap();
    s.set_todo_done(&done, true, 1_700_000_000_000).unwrap();

    // This: only the day's open todo goes back to the pool.
    let first = s
        .set_item_type(&work, d("2026-10-12"), EditScope::This, &to(EVENT))
        .unwrap();
    assert_eq!(first.unlinked_todos, 1);
    let copy = first.item_id;
    assert_eq!(link_of(&s, &open_a), None);
    assert_eq!(
        link_of(&s, &done),
        Some((copy.clone(), "2026-10-12".into()))
    );
    assert_eq!(
        link_of(&s, &open_b),
        Some((work.clone(), "2026-10-19".into()))
    );

    // Future: the todos of later days go, the earlier ones stay.
    let early = s
        .add_todo_to_block("early", &work, d("2026-10-05"))
        .unwrap();
    let future = s
        .set_item_type(&work, d("2026-10-19"), EditScope::Future, &to(EVENT))
        .unwrap();
    assert_eq!(future.unlinked_todos, 1);
    assert_eq!(link_of(&s, &open_b), None);
    assert_eq!(
        link_of(&s, &early),
        Some((work.clone(), "2026-10-05".into()))
    );

    // All: every open todo of the series.
    s.set_item_type(&work, d("2026-10-05"), EditScope::All, &to(EVENT))
        .unwrap();
    assert_eq!(link_of(&s, &early), None);

    // Converting to a block, or between non-blocks, never unlinks.
    let block = s
        .create_item(&{
            let mut n = new_item("B", "2026-10-07", 540, 60);
            n.type_id = BLOCK.into();
            n
        })
        .unwrap();
    let t = s.add_todo_to_block("t", &block, d("2026-10-07")).unwrap();
    s.set_item_type(&block, d("2026-10-07"), EditScope::All, &to(BLOCK))
        .unwrap();
    assert!(link_of(&s, &t).is_some());
    let ev = s
        .create_item(&new_item("E", "2026-10-08", 540, 60))
        .unwrap();
    s.set_item_type(&ev, d("2026-10-08"), EditScope::All, &to(NIGHT))
        .unwrap();
    assert_eq!(type_of(&s, &ev), NIGHT);
}

#[test]
fn store_set_item_type_keeps_fields_actuals_timer() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Run", "2026-10-07", 540, 60))
        .unwrap();
    add_field_as(
        &s,
        &id,
        Some("2026-10-07"),
        ("run", "route", "plan"),
        "\"a\"",
    );
    add_field_as(&s, &id, None, ("run", "shoes", "plan"), "\"b\"");
    s.set_actual(&id, d("2026-10-07"), Span::new(545, 600))
        .unwrap();
    s.set_note(&id, None, "felt good").unwrap();
    s.start_timer(&id, d("2026-10-07"), 1_700_000_000_000, |_| 0)
        .unwrap();

    let keep = |s: &Store| {
        let mut rest = snapshot(s);
        rest.remove("items");
        rest
    };
    let before = keep(&s);
    s.set_item_type(&id, d("2026-10-07"), EditScope::All, &to(NIGHT))
        .unwrap();
    assert_eq!(keep(&s), before);
    assert_eq!(running_date(&s, &id).as_deref(), Some("2026-10-07"));

    // A detached day takes its actual, fields, note and timer with it.
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    add_field_as(&s, &gym, Some("2026-10-12"), ("p", "k", "actual"), "2");
    s.set_actual(&gym, d("2026-10-12"), Span::new(1090, 1150))
        .unwrap();
    s.set_note(&gym, Some(d("2026-10-12")), "leg day").unwrap();
    let copy = s
        .set_item_type(&gym, d("2026-10-12"), EditScope::This, &to(BLOCK))
        .unwrap()
        .item_id;
    assert!(s.get_actual(&copy, d("2026-10-12")).unwrap().is_some());
    assert_eq!(s.get_note(&copy, None).unwrap().as_deref(), Some("leg day"));
}

#[test]
fn store_set_item_type_place_moves_a_one_off() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .create_item(&new_item("Sleep", "2026-10-13", 120, 360))
        .unwrap();
    s.set_actual(&id, d("2026-10-13"), Span::new(130, 400))
        .unwrap();
    let change = TypeChange {
        type_id: NIGHT.into(),
        place: Some((d("2026-10-12"), 1560)),
    };
    let moved = s
        .set_item_type(&id, d("2026-10-13"), EditScope::All, &change)
        .unwrap()
        .item_id;
    let item = s.get_item(&moved).unwrap().unwrap();
    assert_eq!(
        (item.type_id.as_str(), item.date, item.start_min),
        (NIGHT, d("2026-10-12"), 1560)
    );
    assert!(s.get_actual(&id, d("2026-10-12")).unwrap().is_some());

    // The detached copy of a series day can be placed; a series cannot.
    let gym = s
        .create_item(&series("Gym", "2026-10-05", Rule::Weekly, None))
        .unwrap();
    let copy = s
        .set_item_type(
            &gym,
            d("2026-10-19"),
            EditScope::This,
            &TypeChange {
                type_id: NIGHT.into(),
                place: Some((d("2026-10-18"), 1500)),
            },
        )
        .unwrap()
        .item_id;
    assert_eq!(s.get_item(&copy).unwrap().unwrap().date, d("2026-10-18"));
    let before = snapshot(&s);
    let err = s
        .set_item_type(
            &gym,
            d("2026-10-26"),
            EditScope::All,
            &TypeChange {
                type_id: BLOCK.into(),
                place: Some((d("2026-10-25"), 1500)),
            },
        )
        .unwrap_err();
    assert!(matches!(err, StoreError::IsASeries(_)));
    assert_eq!(snapshot(&s), before);
}

#[test]
fn store_set_item_type_is_one_undo_step() {
    let mut s = Store::open_in_memory().unwrap();
    let work = mondays_block(&mut s);
    s.add_todo_to_block("open", &work, d("2026-10-12")).unwrap();
    s.set_actual(&work, d("2026-10-12"), Span::new(600, 660))
        .unwrap();
    let before = snapshot(&s);
    let steps = undo_step_count(&s);

    let change = TypeChange {
        type_id: NIGHT.into(),
        place: None,
    };
    s.set_item_type(&work, d("2026-10-12"), EditScope::This, &change)
        .unwrap();
    assert_ne!(snapshot(&s), before);
    assert_eq!(undo_step_count(&s), steps + 1);
    let undone = s.undo().unwrap().expect("a step to undo");
    assert_eq!(undone.label, "Change type");
    assert_eq!(snapshot(&s), before);

    // A one-off with a place is a single step too.
    let one = s
        .create_item(&new_item("Sleep", "2026-10-13", 120, 360))
        .unwrap();
    let before = snapshot(&s);
    let placed = TypeChange {
        type_id: NIGHT.into(),
        place: Some((d("2026-10-12"), 1560)),
    };
    s.set_item_type(&one, d("2026-10-13"), EditScope::All, &placed)
        .unwrap();
    s.undo().unwrap();
    assert_eq!(snapshot(&s), before);
}

#[test]
fn store_set_item_type_future_and_all_undo_round_trip() {
    for (scope, day, unlinked) in [
        (EditScope::Future, "2026-10-19", 2),
        (EditScope::All, "2026-10-12", 4),
    ] {
        let mut s = Store::open_in_memory().unwrap();
        let work = mondays_block(&mut s);
        // Open todos on both sides of the split, and a done one on each.
        for (text, day) in [
            ("early a", "2026-10-05"),
            ("early b", "2026-10-12"),
            ("late a", "2026-10-19"),
            ("late b", "2026-10-26"),
        ] {
            s.add_todo_to_block(text, &work, d(day)).unwrap();
        }
        let done = s
            .add_todo_to_block("early done", &work, d("2026-10-05"))
            .unwrap();
        s.set_todo_done(&done, true, 1_700_000_000_000).unwrap();
        let late_done = s
            .add_todo_to_block("late done", &work, d("2026-10-26"))
            .unwrap();
        s.set_todo_done(&late_done, true, 1_700_000_000_000)
            .unwrap();
        s.set_actual(&work, d("2026-10-26"), Span::new(600, 660))
            .unwrap();
        let before = snapshot(&s);
        let steps = undo_step_count(&s);

        let done = s.set_item_type(&work, d(day), scope, &to(EVENT)).unwrap();
        assert_eq!(done.unlinked_todos, unlinked, "{scope:?}");
        assert_ne!(snapshot(&s), before);
        assert_eq!(undo_step_count(&s), steps + 1);
        assert_eq!(s.undo().unwrap().expect("a step").label, "Change type");
        assert_eq!(snapshot(&s), before, "{scope:?}");
    }
}
