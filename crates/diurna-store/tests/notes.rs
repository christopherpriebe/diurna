//! Integration tests for notes and duplication (`notes_*`, `duplicate_*`).

mod common;

use common::{add_field_as, d, fields, new_item};
use diurna_core::{Rule, Span};
use diurna_store::{EditScope, ItemEdit, NewItem, Store, StoreError};

/// A "Gym" item at 18:00 for an hour, one-off or recurring.
fn create(s: &mut Store, date: &str, recur: Option<Rule>) -> String {
    s.create_item(&NewItem {
        recur,
        ..new_item("Gym", date, 1080, 60)
    })
    .unwrap()
}

fn note_rows(s: &Store, id: &str) -> i64 {
    s.conn()
        .query_row(
            "SELECT COUNT(*) FROM item_notes WHERE item_id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap()
}

#[test]
fn notes_series_note_set_get_replace_and_clear() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    assert_eq!(s.get_note(&gym, None).unwrap(), None);

    s.set_note(&gym, None, "bring a towel").unwrap();
    assert_eq!(
        s.get_note(&gym, None).unwrap().as_deref(),
        Some("bring a towel")
    );
    s.set_note(&gym, None, "  bring two towels\n").unwrap();
    // Stored as typed, not trimmed, and there is still one row.
    assert_eq!(
        s.get_note(&gym, None).unwrap().as_deref(),
        Some("  bring two towels\n")
    );
    assert_eq!(note_rows(&s, &gym), 1);

    assert!(s.clear_note(&gym, None).unwrap());
    assert_eq!(s.get_note(&gym, None).unwrap(), None);
    assert!(!s.clear_note(&gym, None).unwrap());
}

#[test]
fn notes_day_note_is_separate_from_the_series_note() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    let (a, b) = (d("2026-10-12"), d("2026-10-19"));
    s.set_note(&gym, None, "series").unwrap();
    s.set_note(&gym, Some(a), "first").unwrap();
    s.set_note(&gym, Some(b), "second").unwrap();
    s.set_note(&gym, Some(a), "first, edited").unwrap();

    assert_eq!(s.get_note(&gym, None).unwrap().as_deref(), Some("series"));
    assert_eq!(
        s.get_note(&gym, Some(a)).unwrap().as_deref(),
        Some("first, edited")
    );
    assert_eq!(
        s.get_note(&gym, Some(b)).unwrap().as_deref(),
        Some("second")
    );
    assert_eq!(note_rows(&s, &gym), 3);

    assert!(s.clear_note(&gym, Some(a)).unwrap());
    assert_eq!(s.get_note(&gym, Some(a)).unwrap(), None);
    assert_eq!(
        s.get_note(&gym, Some(b)).unwrap().as_deref(),
        Some("second")
    );
    assert_eq!(s.get_note(&gym, None).unwrap().as_deref(), Some("series"));
}

#[test]
fn notes_blank_text_deletes_the_note() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    let day = d("2026-10-12");
    s.set_note(&gym, Some(day), "something").unwrap();
    s.set_note(&gym, Some(day), " \n\t ").unwrap();
    assert_eq!(s.get_note(&gym, Some(day)).unwrap(), None);
    assert_eq!(note_rows(&s, &gym), 0);

    s.set_note(&gym, None, "series").unwrap();
    s.set_note(&gym, None, "").unwrap();
    assert_eq!(s.get_note(&gym, None).unwrap(), None);
    // Blank text for a note that does not exist stores nothing.
    s.set_note(&gym, Some(day), "").unwrap();
    assert_eq!(note_rows(&s, &gym), 0);
}

#[test]
fn notes_effective_note_merges_series_and_day_note() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    let day = d("2026-10-12");
    assert_eq!(s.effective_note(&gym, day).unwrap(), "");

    s.set_note(&gym, Some(day), "day only").unwrap();
    assert_eq!(s.effective_note(&gym, day).unwrap(), "day only");

    s.set_note(&gym, None, "series").unwrap();
    assert_eq!(s.effective_note(&gym, day).unwrap(), "series\n\nday only");
    // A day without a note shows the series note alone.
    assert_eq!(s.effective_note(&gym, d("2026-10-19")).unwrap(), "series");

    s.clear_note(&gym, Some(day)).unwrap();
    assert_eq!(s.effective_note(&gym, day).unwrap(), "series");
}

#[test]
fn notes_effective_note_matches_what_detaching_produces() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    let day = d("2026-10-12");
    s.set_note(&gym, None, "series").unwrap();
    s.set_note(&gym, Some(day), "day").unwrap();
    let merged = s.effective_note(&gym, day).unwrap();
    let copy = s
        .edit_occurrence(&gym, day, EditScope::This, &ItemEdit::default())
        .unwrap();
    assert_eq!(s.get_note(&copy, None).unwrap(), Some(merged));
}

#[test]
fn notes_need_an_item_and_a_real_day() {
    let mut s = Store::open_in_memory().unwrap();
    assert!(matches!(
        s.set_note("nope", None, "x"),
        Err(StoreError::ItemNotFound(_))
    ));

    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    // 2026-10-13 is a Tuesday: the weekly series does not occur.
    assert!(matches!(
        s.set_note(&gym, Some(d("2026-10-13")), "x"),
        Err(StoreError::NotAnOccurrence { .. })
    ));
    assert_eq!(note_rows(&s, &gym), 0);
}

#[test]
fn notes_day_notes_exist_only_on_series() {
    let mut s = Store::open_in_memory().unwrap();
    // A one-off has just its own note, even for its own date.
    let once = create(&mut s, "2026-10-06", None);
    for day in ["2026-10-06", "2026-10-07"] {
        assert!(matches!(
            s.set_note(&once, Some(d(day)), "x"),
            Err(StoreError::NotASeries(_))
        ));
    }
    assert_eq!(note_rows(&s, &once), 0);
    s.set_note(&once, None, "x").unwrap();
    assert_eq!(note_rows(&s, &once), 1);

    // The same goes for a detached copy.
    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    let copy = s
        .edit_occurrence(&gym, d("2026-10-12"), EditScope::This, &ItemEdit::default())
        .unwrap();
    assert!(matches!(
        s.set_note(&copy, Some(d("2026-10-12")), "x"),
        Err(StoreError::NotASeries(_))
    ));
}

#[test]
fn notes_are_deleted_with_their_item() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    s.set_note(&gym, None, "series").unwrap();
    s.set_note(&gym, Some(d("2026-10-12")), "day").unwrap();
    s.delete_item(&gym).unwrap();
    assert_eq!(note_rows(&s, &gym), 0);
}

const PLAN_FIELD: (&str, &str, &str) = ("core-overhead", "before", "plan");
const ACTUAL_FIELD: (&str, &str, &str) = ("core-overhead", "before", "actual");

#[test]
fn duplicate_copies_the_occurrence_to_another_day() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    add_field_as(
        &s,
        &gym,
        None,
        PLAN_FIELD,
        r#"[{"label":"Get ready","min":10}]"#,
    );
    // A plan-phase field of the source day overrides the series-level one.
    let source_day = Some("2026-10-12");
    // Actual-phase data belongs to what happened, not to the plan.
    add_field_as(
        &s,
        &gym,
        source_day,
        ACTUAL_FIELD,
        r#"[{"label":"Got ready","min":7}]"#,
    );
    add_field_as(
        &s,
        &gym,
        source_day,
        PLAN_FIELD,
        r#"[{"label":"Warm up","min":5}]"#,
    );
    s.set_note(&gym, None, "series").unwrap();
    s.set_note(&gym, Some(d("2026-10-12")), "day").unwrap();
    s.set_actual(&gym, d("2026-10-12"), Span::new(1085, 1150))
        .unwrap();

    let copy = s
        .duplicate_occurrence(&gym, d("2026-10-12"), d("2026-10-13"))
        .unwrap();
    let item = s.get_item(&copy).unwrap().unwrap();
    assert_ne!(copy, gym);
    assert_eq!(item.title, "Gym");
    assert_eq!(item.type_id, "core/event");
    assert_eq!(item.date, d("2026-10-13"));
    assert_eq!(item.start_min, 1080);
    assert_eq!(item.dur_min, 60);
    assert_eq!(item.recur, None);
    assert_eq!(item.until, None);
    assert_eq!(item.source, None);
    assert_eq!(item.running, None);

    // Merged note, as one item-level note.
    assert_eq!(
        s.get_note(&copy, None).unwrap().as_deref(),
        Some("series\n\nday")
    );
    assert_eq!(note_rows(&s, &copy), 1);
    // The merged plan field comes along (the source day's value wins over the
    // series-level one) on the copy's own date; the actual-phase field does not.
    assert_eq!(
        fields(&s, &copy),
        [(
            Some("2026-10-13".to_string()),
            r#"[{"label":"Warm up","min":5}]"#.to_string()
        )]
    );
    assert_eq!(s.get_actual(&copy, d("2026-10-13")).unwrap(), None);
}

#[test]
fn duplicate_leaves_the_source_alone() {
    let mut s = Store::open_in_memory().unwrap();
    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    s.set_note(&gym, Some(d("2026-10-12")), "day").unwrap();
    s.set_actual(&gym, d("2026-10-12"), Span::new(1085, 1150))
        .unwrap();
    s.start_timer(&gym, d("2026-10-12"), 1_000, |_| 0).unwrap();
    s.duplicate_occurrence(&gym, d("2026-10-12"), d("2026-10-13"))
        .unwrap();

    assert_eq!(
        s.get_note(&gym, Some(d("2026-10-12"))).unwrap().as_deref(),
        Some("day")
    );
    assert_eq!(
        s.get_actual(&gym, d("2026-10-12")).unwrap(),
        Some(Span::new(1085, 1150))
    );
    let source = s.get_item(&gym).unwrap().unwrap();
    assert_eq!(source.recur, Some(Rule::Weekly));
    assert_eq!(source.running.map(|t| t.date), Some(d("2026-10-12")));
    // The series itself still has exactly its own occurrences.
    let dates: Vec<_> = s
        .occurrences(d("2026-10-12"), d("2026-10-13"))
        .unwrap()
        .iter()
        .map(|o| (o.recurring, o.date.to_string()))
        .collect();
    assert_eq!(
        dates,
        [
            (true, "2026-10-12".to_string()),
            (false, "2026-10-13".to_string())
        ]
    );
}

#[test]
fn duplicate_a_one_off_with_and_without_notes() {
    let mut s = Store::open_in_memory().unwrap();
    let once = create(&mut s, "2026-10-06", None);
    let plain = s
        .duplicate_occurrence(&once, d("2026-10-06"), d("2026-10-06"))
        .unwrap();
    // No note anywhere: the copy has no note row. Same-day copies are allowed.
    assert_eq!(note_rows(&s, &plain), 0);
    assert_eq!(s.get_item(&plain).unwrap().unwrap().date, d("2026-10-06"));

    s.set_note(&once, None, "bring cash").unwrap();
    let noted = s
        .duplicate_occurrence(&once, d("2026-10-06"), d("2026-11-01"))
        .unwrap();
    assert_eq!(
        s.get_note(&noted, None).unwrap().as_deref(),
        Some("bring cash")
    );
}

#[test]
fn duplicate_does_not_copy_the_proposal_source() {
    let mut s = Store::open_in_memory().unwrap();
    let proposed = s
        .create_item(&NewItem {
            type_id: "core/event".into(),
            title: "Plan".into(),
            date: d("2026-10-06"),
            start_min: 600,
            dur_min: 30,
            recur: None,
            until: None,
            source: Some("core-sleep/2026-10-06".into()),
        })
        .unwrap();
    let copy = s
        .duplicate_occurrence(&proposed, d("2026-10-06"), d("2026-10-07"))
        .unwrap();
    assert_eq!(s.get_item(&copy).unwrap().unwrap().source, None);
}

#[test]
fn duplicate_needs_an_item_and_an_occurrence() {
    let mut s = Store::open_in_memory().unwrap();
    assert!(matches!(
        s.duplicate_occurrence("nope", d("2026-10-06"), d("2026-10-07")),
        Err(StoreError::ItemNotFound(_))
    ));
    let gym = create(&mut s, "2026-10-05", Some(Rule::Weekly));
    s.skip(&gym, d("2026-10-12")).unwrap();
    for day in ["2026-10-12", "2026-10-13", "2026-10-04"] {
        assert!(matches!(
            s.duplicate_occurrence(&gym, d(day), d("2026-10-20")),
            Err(StoreError::NotAnOccurrence { .. })
        ));
    }
    let items: i64 = s
        .conn()
        .query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(items, 1);
}
