//! The todo fill through the `api` module: the plan, applying it, declining a
//! block and the block loads, all against the test clock (Sunday 2026-10-11,
//! 10:20:30 local, so 621 minutes after midnight).

mod common;

use common::*;
use diurna_app::api::dto::{AssignmentDto, AssignmentInputDto, NewItemDto, TaskFieldsDto};
use diurna_app::api::{self, ErrorCode};
use diurna_sdk::{FieldValue, Phase};
use diurna_store::Store;

/// A one-off `core/block`.
fn block_item(title: &str, date: &str, start_min: i32, dur_min: i32) -> NewItemDto {
    NewItemDto {
        type_id: "core/block".into(),
        ..event(title, date, start_min, dur_min)
    }
}

/// Creates a block and switches `open` on for its whole series.
fn open_block(s: &mut Store, item: NewItemDto) -> String {
    let id = api::create_item(s, item).unwrap();
    s.set_field(
        &id,
        None,
        "core",
        "open",
        Phase::Plan,
        &FieldValue::Flag(true),
    )
    .unwrap();
    id
}

/// A todo with an estimate in minutes.
fn todo(s: &mut Store, text: &str, estimate_min: u32) -> String {
    api::add_task(
        s,
        TaskFieldsDto {
            text: text.into(),
            due: None,
            priority: None,
            estimate_min: Some(estimate_min),
        },
        None,
        None,
    )
    .unwrap()
}

/// What `apply_fill` receives for the plan's assignments.
fn inputs(assignments: &[AssignmentDto]) -> Vec<AssignmentInputDto> {
    assignments
        .iter()
        .map(|a| AssignmentInputDto {
            todo_id: a.todo_id.clone(),
            item_id: a.item_id.clone(),
            date: a.date.to_string(),
            minutes: a.minutes,
            late: a.late,
        })
        .collect()
}

/// (todo, date) of each assignment.
fn placed(assignments: &[AssignmentDto]) -> Vec<(String, String)> {
    assignments
        .iter()
        .map(|a| (a.todo_id.clone(), a.date.to_string()))
        .collect()
}

#[test]
fn api_fill_plan_and_apply_one_undo_step() {
    let mut s = store();
    let b = open_block(&mut s, block_item("Deep work", "2026-10-12", 540, 90));
    let write = todo(&mut s, "Write", 30);
    let review = todo(&mut s, "Review", 45);
    let huge = todo(&mut s, "Huge", 200);

    let plan = api::fill_plan(&s, &clock()).unwrap();
    assert_eq!(
        placed(&plan.assignments),
        [
            (write.clone(), "2026-10-12".to_string()),
            (review.clone(), "2026-10-12".to_string())
        ]
    );
    assert!(plan.assignments.iter().all(|a| a.item_id == b && !a.late));
    assert_eq!(
        (plan.assignments[0].minutes, plan.assignments[1].minutes),
        (30, 45)
    );
    assert_eq!(plan.unplaced.len(), 1);
    assert_eq!(plan.unplaced[0].todo_id, huge);
    assert_eq!(
        serde_json::to_value(plan.unplaced[0].reason).unwrap(),
        "too_big"
    );
    assert_eq!(plan.blocks.len(), 1);
    assert_eq!(
        (plan.blocks[0].title.as_str(), plan.blocks[0].free_min),
        ("Deep work", 90)
    );
    // Reading the plan stored nothing.
    assert!(api::list_todos(&s)
        .unwrap()
        .iter()
        .all(|t| t.link.is_none()));

    // A stale assignment (the todo is not proposed there) is left alone.
    let mut asked = inputs(&plan.assignments);
    asked.push(AssignmentInputDto {
        todo_id: huge.clone(),
        item_id: b.clone(),
        date: "2026-10-12".into(),
        minutes: 200,
        late: false,
    });
    let applied = api::apply_fill(&mut s, &clock(), asked).unwrap();
    assert_eq!(applied.linked, plan.assignments);
    assert_eq!(applied.skipped.len(), 1);
    assert_eq!(applied.skipped[0].todo_id, huge);
    assert_eq!(
        api::todos_for_occurrence(&s, &b, "2026-10-12")
            .unwrap()
            .len(),
        2
    );

    // One step: a single undo takes both links back.
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Plan todos into blocks")
    );
    api::undo(&mut s).unwrap().unwrap();
    assert!(api::todos_for_occurrence(&s, &b, "2026-10-12")
        .unwrap()
        .is_empty());
    assert_eq!(api::fill_plan(&s, &clock()).unwrap(), plan);
}

#[test]
fn api_fill_apply_refuses_a_bad_date_and_links_nothing() {
    let mut s = store();
    let b = open_block(&mut s, block_item("Deep work", "2026-10-12", 540, 90));
    todo(&mut s, "Write", 30);
    let plan = api::fill_plan(&s, &clock()).unwrap();
    let mut asked = inputs(&plan.assignments);
    asked.push(AssignmentInputDto {
        date: "tomorrow".into(),
        ..asked[0].clone()
    });
    assert_code(api::apply_fill(&mut s, &clock(), asked), ErrorCode::Invalid);
    assert!(api::todos_for_occurrence(&s, &b, "2026-10-12")
        .unwrap()
        .is_empty());

    // Nothing to apply is not an error and records no step.
    let none = api::apply_fill(&mut s, &clock(), vec![]).unwrap();
    assert!(none.linked.is_empty() && none.skipped.is_empty());
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Add todo")
    );
}

#[test]
fn api_fill_skip_offers_next_block() {
    let mut s = store();
    let first = open_block(&mut s, block_item("Morning", "2026-10-12", 540, 60));
    let second = open_block(&mut s, block_item("Afternoon", "2026-10-12", 840, 60));
    let write = todo(&mut s, "Write", 30);

    let plan = api::fill_plan(&s, &clock()).unwrap();
    assert_eq!(plan.assignments[0].item_id, first);

    api::skip_fill(&mut s, &write, &first, "2026-10-12").unwrap();
    let plan = api::fill_plan(&s, &clock()).unwrap();
    assert_eq!(plan.assignments.len(), 1);
    assert_eq!(plan.assignments[0].item_id, second);
    // Both blocks are still looked at; the skip only steers this todo.
    assert_eq!(plan.blocks.len(), 2);

    // Skipping twice is harmless; errors map as usual.
    api::skip_fill(&mut s, &write, &first, "2026-10-12").unwrap();
    assert_code(
        api::skip_fill(&mut s, &write, &first, "someday"),
        ErrorCode::Invalid,
    );
    assert_code(
        api::skip_fill(&mut s, "nope", &first, "2026-10-12"),
        ErrorCode::NotFound,
    );
    assert_code(
        api::skip_fill(&mut s, &write, "nope", "2026-10-12"),
        ErrorCode::NotFound,
    );
}

/// "After skip, the day re-offers": a skip is for one occurrence, so the same
/// series is offered again on another day, and undoing the skip offers the
/// skipped day again.
#[test]
fn api_fill_after_skip_day_reoffers() {
    let mut s = store();
    let daily = open_block(
        &mut s,
        NewItemDto {
            recur: Some("daily".into()),
            ..block_item("Deep work", "2026-10-12", 540, 60)
        },
    );
    let write = todo(&mut s, "Write", 30);

    let first = api::fill_plan(&s, &clock()).unwrap();
    assert_eq!(
        placed(&first.assignments),
        [(write.clone(), "2026-10-12".into())]
    );

    api::skip_fill(&mut s, &write, &daily, "2026-10-12").unwrap();
    let after = api::fill_plan(&s, &clock()).unwrap();
    assert_eq!(
        placed(&after.assignments),
        [(write.clone(), "2026-10-13".into())]
    );
    assert_eq!(after.assignments[0].item_id, daily);

    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Not in this block")
    );
    api::undo(&mut s).unwrap().unwrap();
    assert_eq!(api::fill_plan(&s, &clock()).unwrap(), first);
}

#[test]
fn api_block_loads_range() {
    let mut s = store();
    // In progress at 10:20 (starts 10:00), open and not open, tomorrow, later.
    let now_block = open_block(&mut s, block_item("Now", "2026-10-11", 600, 120));
    let closed = api::create_item(&mut s, block_item("Closed", "2026-10-12", 540, 60)).unwrap();
    let tomorrow = open_block(&mut s, block_item("Tomorrow", "2026-10-12", 600, 90));
    open_block(&mut s, block_item("Later", "2026-10-20", 540, 60));
    api::create_item(&mut s, event("Not a block", "2026-10-12", 540, 60)).unwrap();
    let a = todo(&mut s, "Write", 40);
    api::link_todo(&mut s, &a, &tomorrow, "2026-10-12").unwrap();

    let loads = api::block_loads(&s, &clock(), "2026-10-11", "2026-10-13").unwrap();
    let titles: Vec<&str> = loads.iter().map(|l| l.title.as_str()).collect();
    assert_eq!(titles, ["Now", "Closed", "Tomorrow"]);

    let now = &loads[0];
    assert_eq!(now.item_id, now_block);
    assert_eq!(
        (now.open, now.planned_min, now.remaining_min, now.free_min),
        (true, 120, 99, 99)
    );
    assert_eq!(loads[1].item_id, closed);
    assert!(!loads[1].open);
    let tom = &loads[2];
    assert_eq!(
        (
            tom.date.to_string().as_str(),
            tom.start_min,
            tom.end_min,
            tom.linked_open,
            tom.linked_done,
            tom.assigned_min,
            tom.free_min
        ),
        ("2026-10-12", 600, 690, 1, 0, 40, 50)
    );

    // The range is inclusive; an empty or reversed one has no blocks.
    assert_eq!(
        api::block_loads(&s, &clock(), "2026-10-20", "2026-10-20")
            .unwrap()
            .len(),
        1
    );
    assert!(api::block_loads(&s, &clock(), "2026-10-13", "2026-10-11")
        .unwrap()
        .is_empty());
    assert_code(
        api::block_loads(&s, &clock(), "2026-10-11", "soon"),
        ErrorCode::Invalid,
    );

    // The clock decides what is left: a day later, today's block is over.
    let later = api::block_loads(
        &s,
        &clock_at("2026-10-12", 9, 30, 0),
        "2026-10-11",
        "2026-10-12",
    )
    .unwrap();
    assert_eq!(later[0].remaining_min, 0);
    let tomorrow_load = later.iter().find(|l| l.title == "Tomorrow").unwrap();
    assert_eq!(tomorrow_load.remaining_min, 90);
}
