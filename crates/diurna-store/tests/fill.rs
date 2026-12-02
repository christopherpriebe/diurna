//! Integration tests for the store side of the todo fill: the plan, applying
//! it, declining a block and the load of each block.

mod common;

use common::{d, link_of, undo_step_count};
use diurna_core::{Date, Minutes, Rule};
use diurna_sdk::{FieldValue, Phase};
use diurna_store::{
    Applied, Assignment, EditScope, ItemEdit, NewItem, NewTask, Store, StoreError, TaskFields,
    Unplaced,
};

/// 2026-10-20, a Tuesday.
fn today() -> Date {
    d("2026-10-20")
}

/// 08:00, before every block the tests use unless they say otherwise.
const MORNING: Minutes = 480;

/// A one-off `core/block` on `date`.
fn block(s: &mut Store, title: &str, date: &str, start_min: Minutes, dur_min: Minutes) -> String {
    s.create_item(&NewItem::one_off(
        "core/block",
        title,
        d(date),
        start_min,
        dur_min,
    ))
    .unwrap()
}

/// A `core/block` series from `date`, daily, up to `until` if given.
fn daily_block(
    s: &mut Store,
    title: &str,
    date: &str,
    until: Option<&str>,
    dur: Minutes,
) -> String {
    s.create_item(&NewItem {
        recur: Some(Rule::Daily),
        until: until.map(d),
        ..NewItem::one_off("core/block", title, d(date), 540, dur)
    })
    .unwrap()
}

/// Sets `core`/`open` on `item` for the whole series (`date` `None`) or one day.
fn set_open(s: &mut Store, item: &str, date: Option<&str>, open: bool) {
    s.set_field(
        item,
        date.map(d),
        "core",
        "open",
        Phase::Plan,
        &FieldValue::Flag(open),
    )
    .unwrap();
}

/// An open one-off block.
fn open_block(
    s: &mut Store,
    title: &str,
    date: &str,
    start_min: Minutes,
    dur_min: Minutes,
) -> String {
    let id = block(s, title, date, start_min, dur_min);
    set_open(s, &id, None, true);
    id
}

/// Adds a root todo with an estimate in minutes.
fn todo(s: &mut Store, text: &str, estimate: Option<u32>) -> String {
    child(s, text, None, estimate)
}

/// Adds a todo under `parent` with an estimate in minutes.
fn child(s: &mut Store, text: &str, parent: Option<&str>, estimate: Option<u32>) -> String {
    s.add_task(&NewTask {
        fields: TaskFields {
            estimate_min: estimate,
            ..TaskFields::new(text)
        },
        parent_id: parent.map(str::to_string),
        link: None,
    })
    .unwrap()
}

/// Adds a todo with an estimate already linked to an occurrence.
fn linked(s: &mut Store, text: &str, estimate: Option<u32>, item: &str, date: &str) -> String {
    s.add_task(&NewTask {
        fields: TaskFields {
            estimate_min: estimate,
            ..TaskFields::new(text)
        },
        parent_id: None,
        link: Some((item.to_string(), d(date))),
    })
    .unwrap()
}

/// The plan's assignments as `(todo, item, date)`.
fn placed(s: &Store, now: Minutes) -> Vec<(String, String, String)> {
    s.fill_plan(today(), now)
        .unwrap()
        .assignments
        .into_iter()
        .map(|a| (a.todo_id, a.item_id, a.date.to_string()))
        .collect()
}

/// The dates of the blocks the plan considered.
fn plan_dates(s: &Store, now: Minutes) -> Vec<String> {
    s.fill_plan(today(), now)
        .unwrap()
        .blocks
        .iter()
        .map(|b| b.date.to_string())
        .collect()
}

#[test]
fn fill_plan_targets_open_blocks_per_day() {
    let mut s = Store::open_in_memory().unwrap();
    // Open for the whole series, started yesterday and ending on the 24th.
    let series = daily_block(&mut s, "Deep work", "2026-10-19", Some("2026-10-24"), 90);
    set_open(&mut s, &series, None, true);
    // A one-off earlier today that has ended by 08:00, and one that has not.
    open_block(&mut s, "Early", "2026-10-20", 360, 60);
    // A block that is not open, an open event, and a block past the horizon.
    block(&mut s, "Closed", "2026-10-21", 840, 60);
    let event = s
        .create_item(&NewItem::one_off(
            "core/event",
            "Meeting",
            d("2026-10-21"),
            600,
            60,
        ))
        .unwrap();
    set_open(&mut s, &event, None, true);
    open_block(&mut s, "Far", "2026-11-04", 540, 60);
    open_block(&mut s, "Edge", "2026-11-03", 1000, 60);

    let plan = s.fill_plan(today(), MORNING).unwrap();
    let blocks: Vec<_> = plan
        .blocks
        .iter()
        .map(|b| (b.date.to_string(), b.title.as_str(), b.start_min))
        .collect();
    assert_eq!(
        blocks,
        [
            // Yesterday's occurrence is before today, the 06:00 one ended.
            ("2026-10-20".to_string(), "Deep work", 540),
            ("2026-10-21".to_string(), "Deep work", 540),
            ("2026-10-22".to_string(), "Deep work", 540),
            ("2026-10-23".to_string(), "Deep work", 540),
            ("2026-10-24".to_string(), "Deep work", 540),
            // The horizon is inclusive: today + 14 days.
            ("2026-11-03".to_string(), "Edge", 1000),
        ]
    );
    assert!(plan.blocks.iter().all(|b| b.open));
}

#[test]
fn fill_plan_open_is_the_core_plugins_plan_flag_only() {
    let mut s = Store::open_in_memory().unwrap();
    let day = "2026-10-21";
    // Earlier than the one open block, so a block wrongly read as open would
    // be offered first.
    let foreign = block(&mut s, "Other plugin", day, 540, 60);
    s.set_field(
        &foreign,
        None,
        "other",
        "open",
        Phase::Plan,
        &FieldValue::Flag(true),
    )
    .unwrap();
    let actual = block(&mut s, "Actual phase", day, 600, 60);
    s.set_field(
        &actual,
        None,
        "core",
        "open",
        Phase::Actual,
        &FieldValue::Flag(true),
    )
    .unwrap();
    let real = open_block(&mut s, "Open", day, 660, 60);
    let task = todo(&mut s, "Write", Some(30));

    let loads = s.block_loads(d(day), d(day), today(), MORNING).unwrap();
    let open: Vec<_> = loads.iter().map(|l| (l.title.as_str(), l.open)).collect();
    assert_eq!(
        open,
        [
            ("Other plugin", false),
            ("Actual phase", false),
            ("Open", true)
        ]
    );

    let plan = s.fill_plan(today(), MORNING).unwrap();
    assert_eq!(
        plan.blocks.iter().map(|b| &b.item_id).collect::<Vec<_>>(),
        [&real],
        "only the core plan flag opens a block"
    );
    assert_eq!(placed(&s, MORNING), [(task, real, day.to_string())]);
}

#[test]
fn fill_plan_series_override_closes_one_day() {
    let mut s = Store::open_in_memory().unwrap();
    let series = daily_block(&mut s, "Deep work", "2026-10-19", None, 60);
    set_open(&mut s, &series, None, true);
    set_open(&mut s, &series, Some("2026-10-21"), false);
    let first = todo(&mut s, "First", Some(60));
    let second = todo(&mut s, "Second", Some(60));

    let plan = placed(&s, MORNING);
    assert_eq!(
        plan,
        [
            (first, series.clone(), "2026-10-20".to_string()),
            // The 21st is closed for this day only.
            (second, series.clone(), "2026-10-22".to_string()),
        ]
    );
    assert!(!plan_dates(&s, MORNING).contains(&"2026-10-21".to_string()));

    // The reverse: closed for the series, opened for one day.
    let other = daily_block(&mut s, "Other", "2026-10-19", Some("2026-10-30"), 60);
    set_open(&mut s, &other, Some("2026-10-27"), true);
    let loads = s
        .block_loads(d("2026-10-26"), d("2026-10-28"), today(), MORNING)
        .unwrap();
    let open_days: Vec<_> = loads
        .iter()
        .filter(|l| l.item_id == other && l.open)
        .map(|l| l.date.to_string())
        .collect();
    assert_eq!(open_days, ["2026-10-27"]);
}

#[test]
fn fill_plan_units_are_uncovered_estimated_leaves() {
    let mut s = Store::open_in_memory().unwrap();
    let day = open_block(&mut s, "Work", "2026-10-21", 540, 600);
    let covered = linked(&mut s, "Linked ahead", Some(10), &day, "2026-10-21");
    let plain = todo(&mut s, "Plain", Some(20));
    let no_estimate = todo(&mut s, "No estimate", None);
    let parent = todo(&mut s, "Parent", Some(500));
    let part = child(&mut s, "Part", Some(&parent), Some(30));
    let part_without = child(&mut s, "Part without estimate", Some(&parent), None);
    let done = todo(&mut s, "Done", Some(15));
    s.set_todo_done(&done, true, 1).unwrap();

    let plan = s.fill_plan(today(), MORNING).unwrap();
    let ids: Vec<_> = plan.assignments.iter().map(|a| a.todo_id.clone()).collect();
    // Only open leaves with an estimate that no link covers: not the linked
    // one, not the parent (its parts are the units), not the done one.
    assert_eq!(ids, [plain, part]);
    for id in [&covered, &no_estimate, &parent, &part_without, &done] {
        assert!(!ids.contains(id));
        assert!(plan.unplaced.iter().all(|n| &n.todo_id != id));
    }
}

#[test]
fn fill_plan_capacity_counts_remaining_estimates() {
    let mut s = Store::open_in_memory().unwrap();
    let day = open_block(&mut s, "Work", "2026-10-21", 540, 120);
    let on = |s: &mut Store, text, est| linked(s, text, est, &day, "2026-10-21");

    // A linked leaf counts its own estimate.
    on(&mut s, "Leaf", Some(30));
    // A done todo and one without an estimate count nothing.
    let finished = on(&mut s, "Finished", Some(20));
    s.set_todo_done(&finished, true, 1).unwrap();
    on(&mut s, "Unknown", None);
    // A linked parent counts the parts it covers when some have estimates...
    let guessed = on(&mut s, "Guessed parent", Some(60));
    child(&mut s, "Part", Some(&guessed), Some(10));
    child(&mut s, "Part without estimate", Some(&guessed), None);
    // ...and its own guess when none has.
    let bare = on(&mut s, "Bare parent", Some(25));
    child(&mut s, "Open part", Some(&bare), None);
    // Parts that have a link of their own belong to that link, not this one.
    let split = on(&mut s, "Split parent", Some(40));
    let away = child(&mut s, "Away", Some(&split), Some(15));
    child(&mut s, "Here", Some(&split), Some(5));
    let other_day = open_block(&mut s, "Other", "2026-10-22", 540, 120);
    s.link_todo(&away, &other_day, d("2026-10-22")).unwrap();

    // 30 + 0 + 0 + 10 + 25 + 5 = 70 minutes of 120 are spoken for.
    let load = s
        .block_loads(d("2026-10-21"), d("2026-10-21"), today(), MORNING)
        .unwrap()
        .remove(0);
    assert_eq!(
        (load.planned_min, load.assigned_min, load.free_min),
        (120, 70, 50)
    );

    // Capacity is what the fill sees: 51 does not fit, 50 does.
    let over = todo(&mut s, "Over", Some(51));
    let fits = todo(&mut s, "Fits", Some(50));
    let plan = s.fill_plan(today(), MORNING).unwrap();
    let on_day: Vec<_> = plan
        .assignments
        .iter()
        .filter(|a| a.item_id == day)
        .map(|a| &a.todo_id)
        .collect();
    assert_eq!(on_day, [&fits]);
    // The other day has 120 - 15 = 105 free, so "Over" lands there.
    assert!(plan
        .assignments
        .iter()
        .any(|a| a.todo_id == over && a.item_id == other_day));
    assert!(plan.unplaced.iter().all(|n| n.todo_id != over));
}

#[test]
fn fill_plan_in_progress_block_uses_now() {
    let mut s = Store::open_in_memory().unwrap();
    // 09:00 to 10:30, today.
    let running = open_block(&mut s, "Running", "2026-10-20", 540, 90);
    let long = todo(&mut s, "Forty-five", Some(45));
    let short = todo(&mut s, "Thirty", Some(30));

    // Before the block starts it has all 90 minutes.
    let before = s.fill_plan(today(), MORNING).unwrap();
    assert_eq!(before.blocks[0].remaining_min, 90);
    assert_eq!(before.assignments.len(), 2);

    // At 10:00 half an hour is left: only the short one fits, and the long
    // one is bigger than the whole of what is left of the only block.
    let during = s.fill_plan(today(), 600).unwrap();
    assert_eq!(
        (during.blocks[0].remaining_min, during.blocks[0].free_min),
        (30, 30)
    );
    let ids: Vec<_> = during
        .assignments
        .iter()
        .map(|a| (a.todo_id.clone(), a.item_id.clone(), a.minutes))
        .collect();
    assert_eq!(ids, [(short.clone(), running.clone(), 30)]);
    assert_eq!(during.unplaced.len(), 1);
    assert_eq!(during.unplaced[0].todo_id, long);
    assert_eq!(during.unplaced[0].reason, Unplaced::TooBig);

    // Work already linked is taken off what is left.
    let linked_todo = linked(&mut s, "Linked", Some(10), &running, "2026-10-20");
    let during = s.fill_plan(today(), 600).unwrap();
    assert_eq!(during.blocks[0].free_min, 20);
    assert!(during.assignments.is_empty());

    // Once it has ended it is not a target at all.
    let after = s.fill_plan(today(), 630).unwrap();
    assert!(after.blocks.is_empty());
    // The two waiting todos and the linked one, whose block has ended and
    // which is therefore back in the pool.
    assert_eq!(after.unplaced.len(), 3);
    assert!(after.unplaced.iter().any(|u| u.todo_id == linked_todo));
}

#[test]
fn fill_plan_offers_carried_leaves() {
    let mut s = Store::open_in_memory().unwrap();
    let yesterday = block(&mut s, "Yesterday", "2026-10-19", 540, 60);
    let carried = linked(&mut s, "Carried", Some(30), &yesterday, "2026-10-19");
    // Linked to a block that is still ahead: not offered.
    let ahead_block = open_block(&mut s, "Ahead", "2026-10-22", 540, 60);
    let ahead = linked(&mut s, "Ahead", Some(30), &ahead_block, "2026-10-22");
    let today_block = open_block(&mut s, "Today", "2026-10-21", 540, 120);
    // A parent linked to yesterday: its estimated part is carried with it.
    let parent = linked(&mut s, "Parent", Some(60), &yesterday, "2026-10-19");
    let part = child(&mut s, "Part", Some(&parent), Some(30));

    let plan = s.fill_plan(today(), MORNING).unwrap();
    assert_eq!(
        plan.assignments
            .iter()
            .map(|a| (&a.todo_id, &a.item_id))
            .collect::<Vec<_>>(),
        [(&carried, &today_block), (&part, &today_block)]
    );
    assert!(plan.assignments.iter().all(|a| a.todo_id != parent));
    assert!(plan.assignments.iter().all(|a| a.todo_id != ahead));
    // Applying it moves the link on: it was not "covered" by the past one.
    s.apply_fill(today(), MORNING, &plan.assignments).unwrap();
    assert_eq!(
        link_of(&s, &carried),
        Some((today_block, "2026-10-21".to_string()))
    );
}

#[test]
fn fill_plan_offers_leaf_whose_block_ended_today() {
    let mut s = Store::open_in_memory().unwrap();
    // 09:00 to 10:00 today, open and already linked to a todo.
    let morning = open_block(&mut s, "Morning", "2026-10-20", 540, 60);
    let missed = linked(&mut s, "Missed", Some(30), &morning, "2026-10-20");
    // The afternoon and tomorrow are open too.
    let afternoon = open_block(&mut s, "Afternoon", "2026-10-20", 840, 60);
    let tomorrow = open_block(&mut s, "Tomorrow", "2026-10-21", 840, 60);
    // A parent linked to the ended block: its part is missed with it, the
    // parent itself is not a leaf.
    let parent = linked(&mut s, "Parent", Some(60), &morning, "2026-10-20");
    let part = child(&mut s, "Part", Some(&parent), Some(30));

    // While the morning block runs, and at its last minute, the link holds.
    for now in [MORNING, 540, 599] {
        let plan = s.fill_plan(today(), now).unwrap();
        assert!(
            plan.assignments
                .iter()
                .all(|a| a.todo_id != missed && a.todo_id != part),
            "now = {now}"
        );
    }

    // Once it has ended the leaves are back in the pool, and the fill offers
    // them a later block today.
    let plan = s.fill_plan(today(), 600).unwrap();
    assert_eq!(
        plan.assignments
            .iter()
            .map(|a| (&a.todo_id, &a.item_id, a.date.to_string()))
            .collect::<Vec<_>>(),
        [
            (&missed, &afternoon, "2026-10-20".to_string()),
            (&part, &afternoon, "2026-10-20".to_string())
        ]
    );
    assert!(plan.assignments.iter().all(|a| a.todo_id != parent));
    // The ended block is not a target and holds nothing.
    assert!(plan.blocks.iter().all(|b| b.item_id != morning));

    // With the afternoon gone (it has ended), a later day gets the rest.
    let plan = s.fill_plan(today(), 900).unwrap();
    assert!(plan.assignments.iter().all(|a| a.item_id == tomorrow));
    assert_eq!(plan.assignments.len(), 2);

    // Applying it moves the link on, in one step.
    let plan = s.fill_plan(today(), 600).unwrap();
    s.apply_fill(today(), 600, &plan.assignments).unwrap();
    assert_eq!(
        link_of(&s, &missed),
        Some((afternoon, "2026-10-20".to_string()))
    );
}

#[test]
fn apply_fill_links_in_one_step_and_skips_stale() {
    let mut s = Store::open_in_memory().unwrap();
    let first = open_block(&mut s, "First", "2026-10-21", 540, 60);
    let second = open_block(&mut s, "Second", "2026-10-22", 540, 60);
    let third = open_block(&mut s, "Third", "2026-10-23", 540, 60);
    let a = todo(&mut s, "A", Some(60));
    let b = todo(&mut s, "B", Some(60));
    let c = todo(&mut s, "C", Some(60));
    let d_no_estimate = todo(&mut s, "D", None);
    let plan = s.fill_plan(today(), MORNING).unwrap();
    let items: Vec<_> = plan.assignments.iter().map(|a| &a.item_id).collect();
    assert_eq!(items, [&first, &second, &third]);

    // Another change lands first: C is declined for the third block, so the
    // plan no longer proposes C anywhere.
    s.skip_fill(&c, &third, d("2026-10-23")).unwrap();
    let never = Assignment {
        todo_id: d_no_estimate.clone(),
        item_id: first.clone(),
        date: d("2026-10-21"),
        minutes: 60,
        late: false,
    };
    // The caller's copy of A's assignment has a wrong length; the plan's wins.
    let wrong_minutes = Assignment {
        minutes: 1,
        ..plan.assignments[0].clone()
    };
    let given = vec![
        wrong_minutes,
        plan.assignments[1].clone(),
        plan.assignments[2].clone(),
        never.clone(),
        plan.assignments[0].clone(),
    ];
    let before = undo_step_count(&s);
    let Applied { linked, skipped } = s.apply_fill(today(), MORNING, &given).unwrap();

    // A's and B's still stand and are linked together. C's is stale, D was
    // never proposed, and A given a second time is left alone.
    assert_eq!(linked, plan.assignments[..2]);
    assert_eq!(
        skipped,
        [
            plan.assignments[2].clone(),
            never,
            plan.assignments[0].clone()
        ]
    );
    assert_eq!(link_of(&s, &a), Some((first.clone(), "2026-10-21".into())));
    assert_eq!(link_of(&s, &b), Some((second.clone(), "2026-10-22".into())));
    assert_eq!(link_of(&s, &c), None);
    assert_eq!(link_of(&s, &d_no_estimate), None);
    assert_eq!(undo_step_count(&s), before + 1);
    assert_eq!(
        s.next_undo_label().unwrap().as_deref(),
        Some("Plan todos into blocks")
    );

    // With nothing left to link, no step is recorded.
    let before = undo_step_count(&s);
    let applied = s.apply_fill(today(), MORNING, &given).unwrap();
    assert!(applied.linked.is_empty());
    assert_eq!(applied.skipped.len(), given.len());
    assert_eq!(undo_step_count(&s), before);

    // One undo reverts the whole batch: both links go.
    s.undo().unwrap();
    assert_eq!(link_of(&s, &a), None);
    assert_eq!(link_of(&s, &b), None);
}

#[test]
fn skip_fill_moves_todo_on_and_undo_restores() {
    let mut s = Store::open_in_memory().unwrap();
    let first = open_block(&mut s, "First", "2026-10-21", 540, 60);
    let second = open_block(&mut s, "Second", "2026-10-22", 540, 60);
    let a = todo(&mut s, "A", Some(30));
    let on = |s: &Store| placed(s, MORNING);
    assert_eq!(on(&s), [(a.clone(), first.clone(), "2026-10-21".into())]);

    s.skip_fill(&a, &first, d("2026-10-21")).unwrap();
    assert_eq!(
        s.next_undo_label().unwrap().as_deref(),
        Some("Not in this block")
    );
    assert_eq!(on(&s), [(a.clone(), second.clone(), "2026-10-22".into())]);

    // Again: nothing changes and no step is recorded.
    let steps = undo_step_count(&s);
    s.skip_fill(&a, &first, d("2026-10-21")).unwrap();
    assert_eq!(undo_step_count(&s), steps);

    // Declining the only other block leaves it unplaced.
    s.skip_fill(&a, &second, d("2026-10-22")).unwrap();
    let plan = s.fill_plan(today(), MORNING).unwrap();
    assert!(plan.assignments.is_empty());
    assert_eq!(plan.unplaced[0].todo_id, a);

    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(on(&s), [(a.clone(), first.clone(), "2026-10-21".into())]);

    // Unknown ids are refused and leave nothing behind.
    assert!(matches!(
        s.skip_fill("nope", &first, d("2026-10-21")),
        Err(StoreError::TodoNotFound(_))
    ));
    assert!(matches!(
        s.skip_fill(&a, "nope", d("2026-10-21")),
        Err(StoreError::ItemNotFound(_))
    ));
    assert_eq!(undo_step_count(&s), steps - 1);

    // A skip belongs to its todo: deleting the todo removes it.
    s.skip_fill(&a, &first, d("2026-10-21")).unwrap();
    s.delete_todo(&a).unwrap();
    let skips: i64 = s
        .conn()
        .query_row("SELECT COUNT(*) FROM todo_fill_skips", [], |r| r.get(0))
        .unwrap();
    assert_eq!(skips, 0);
}

#[test]
fn block_loads_counts_done_and_free() {
    let mut s = Store::open_in_memory().unwrap();
    let open = open_block(&mut s, "Deep work", "2026-10-21", 540, 90);
    let closed = block(&mut s, "Closed", "2026-10-21", 840, 60);
    let past = block(&mut s, "Past", "2026-10-19", 540, 60);
    block(&mut s, "Later", "2026-10-30", 540, 60);
    // An event is not a block.
    s.create_item(&NewItem::one_off(
        "core/event",
        "Meeting",
        d("2026-10-21"),
        600,
        30,
    ))
    .unwrap();

    let done = linked(&mut s, "Done", Some(20), &open, "2026-10-21");
    s.set_todo_done(&done, true, 1).unwrap();
    linked(&mut s, "Open", Some(25), &open, "2026-10-21");
    // A linked parent with five leaves, two of them done, counts its leaves
    // and not itself.
    let parent = linked(&mut s, "Report", Some(40), &open, "2026-10-21");
    for n in 0..5 {
        let part = child(&mut s, &format!("Part {n}"), Some(&parent), Some(10));
        if n < 2 {
            s.set_todo_done(&part, true, 1).unwrap();
        }
    }
    linked(&mut s, "Elsewhere", Some(15), &closed, "2026-10-21");

    let loads = s
        .block_loads(d("2026-10-19"), d("2026-10-21"), today(), MORNING)
        .unwrap();
    let key: Vec<_> = loads
        .iter()
        .map(|l| (l.date.to_string(), l.title.clone(), l.open))
        .collect();
    assert_eq!(
        key,
        [
            ("2026-10-19".to_string(), "Past".to_string(), false),
            ("2026-10-21".to_string(), "Deep work".to_string(), true),
            ("2026-10-21".to_string(), "Closed".to_string(), false),
        ]
    );

    let deep = &loads[1];
    assert_eq!(deep.item_id, open);
    assert_eq!((deep.start_min, deep.end_min), (540, 630));
    // Open: the leaf and the report's three open parts. Done: the done leaf
    // and the report's two done parts. The report itself is not counted.
    assert_eq!((deep.linked_open, deep.linked_done), (4, 3));
    // 25 for the open leaf, and the report's three open parts (30).
    assert_eq!(
        (
            deep.planned_min,
            deep.remaining_min,
            deep.assigned_min,
            deep.free_min
        ),
        (90, 90, 55, 35)
    );

    // Closed blocks are measured too; a past block has nothing left.
    let other = &loads[2];
    assert_eq!(other.item_id, closed);
    assert_eq!(
        (other.linked_open, other.assigned_min, other.free_min),
        (1, 15, 45)
    );
    let old = &loads[0];
    assert_eq!(old.item_id, past);
    assert_eq!(
        (old.planned_min, old.remaining_min, old.free_min),
        (60, 0, 0)
    );

    // More assigned than the block holds never goes below zero.
    linked(&mut s, "Huge", Some(600), &open, "2026-10-21");
    let load = s
        .block_loads(d("2026-10-21"), d("2026-10-21"), today(), MORNING)
        .unwrap()
        .remove(0);
    assert_eq!((load.assigned_min, load.free_min), (655, 0));

    // An empty range is empty.
    assert!(s
        .block_loads(d("2026-10-22"), d("2026-10-21"), today(), MORNING)
        .unwrap()
        .is_empty());
}

#[test]
fn block_loads_linked_parent_estimate_rules() {
    let mut s = Store::open_in_memory().unwrap();
    let here = open_block(&mut s, "Here", "2026-10-21", 540, 300);
    let there = open_block(&mut s, "There", "2026-10-22", 540, 300);
    let load = |s: &Store, item: &str, day: &str| {
        s.block_loads(d(day), d(day), today(), MORNING)
            .unwrap()
            .into_iter()
            .find(|l| l.item_id == item)
            .unwrap()
    };

    // A parent whose covered leaves have no estimate counts its guess.
    let guessed = linked(&mut s, "Guessed", Some(40), &here, "2026-10-21");
    child(&mut s, "No estimate", Some(&guessed), None);
    assert_eq!(load(&s, &here, "2026-10-21").assigned_min, 40);

    // A parent whose only leaf is linked elsewhere covers no open leaves and
    // counts nothing; the leaf counts at its own block.
    let moved = linked(&mut s, "Moved parent", Some(50), &here, "2026-10-21");
    let leaf = child(&mut s, "Moved leaf", Some(&moved), Some(20));
    s.link_todo(&leaf, &there, d("2026-10-22")).unwrap();
    assert_eq!(load(&s, &here, "2026-10-21").assigned_min, 40);
    assert_eq!(load(&s, &there, "2026-10-22").assigned_min, 20);

    // Estimated leaves win over the guess, even a smaller sum.
    let sum = linked(&mut s, "Summed", Some(100), &here, "2026-10-21");
    child(&mut s, "Small", Some(&sum), Some(5));
    child(&mut s, "Unestimated", Some(&sum), None);
    assert_eq!(load(&s, &here, "2026-10-21").assigned_min, 45);
}

#[test]
fn fill_plan_ignores_block_spilling_in_from_yesterday() {
    let mut s = Store::open_in_memory().unwrap();
    // Yesterday 23:00 to 01:00 today, open, and still running at 00:30.
    open_block(&mut s, "Late", "2026-10-19", 1380, 120);
    let todo = todo(&mut s, "Task", Some(10));

    let plan = s.fill_plan(today(), 30).unwrap();
    assert!(plan.blocks.is_empty());
    assert!(plan.assignments.is_empty());
    assert_eq!(plan.unplaced[0].todo_id, todo);
    let loads = s.block_loads(today(), today(), today(), 30).unwrap();
    assert!(loads.is_empty());
}

#[test]
fn fill_plan_targets_follow_skipped_and_detached_days() {
    let mut s = Store::open_in_memory().unwrap();
    let series = daily_block(&mut s, "Deep work", "2026-10-19", Some("2026-10-24"), 90);
    set_open(&mut s, &series, None, true);
    s.skip(&series, d("2026-10-21")).unwrap();
    let copy = s
        .edit_occurrence(
            &series,
            d("2026-10-22"),
            EditScope::This,
            &ItemEdit::default(),
        )
        .unwrap();
    assert_ne!(copy, series);

    let plan = s.fill_plan(today(), MORNING).unwrap();
    let blocks: Vec<_> = plan
        .blocks
        .iter()
        .map(|b| (b.date.to_string(), b.item_id.clone()))
        .collect();
    // The skipped 21st is gone. The detached 22nd is its own item, still
    // open through the series-level value it inherited.
    assert_eq!(
        blocks,
        [
            ("2026-10-20".to_string(), series.clone()),
            ("2026-10-22".to_string(), copy),
            ("2026-10-23".to_string(), series.clone()),
            ("2026-10-24".to_string(), series),
        ]
    );
    assert!(plan.blocks.iter().all(|b| b.open));
}

/// The `todo_fill_skips` rows as `(todo, item, date)`, sorted by date.
fn skip_rows(s: &Store) -> Vec<(String, String, String)> {
    let mut stmt = s
        .conn()
        .prepare("SELECT todo_id, item_id, date FROM todo_fill_skips ORDER BY date")
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn fill_skips_follow_detach_and_split() {
    let mut s = Store::open_in_memory().unwrap();
    let series = daily_block(&mut s, "Deep work", "2026-10-20", None, 60);
    set_open(&mut s, &series, None, true);
    let a = todo(&mut s, "A", Some(30));
    let row = |item: &str, date: &str| (a.clone(), item.to_string(), date.to_string());
    for day in ["2026-10-21", "2026-10-23", "2026-10-25"] {
        s.skip_fill(&a, &series, d(day)).unwrap();
    }

    // Detaching 10-23 hands that day's skip to the one-off that replaces it,
    // so the todo is still not offered the same block.
    let edit = ItemEdit {
        title: Some("Deep work (late)".into()),
        ..ItemEdit::default()
    };
    let copy = s
        .edit_occurrence(&series, d("2026-10-23"), EditScope::This, &edit)
        .unwrap();
    assert_ne!(copy, series);
    assert_eq!(
        skip_rows(&s),
        [
            row(&series, "2026-10-21"),
            row(&copy, "2026-10-23"),
            row(&series, "2026-10-25"),
        ]
    );

    // Splitting at 10-24 hands the later skip to the new series; the earlier
    // one stays with the old.
    let later = s
        .edit_occurrence(&series, d("2026-10-24"), EditScope::Future, &edit)
        .unwrap();
    assert_ne!(later, series);
    assert_eq!(
        skip_rows(&s),
        [
            row(&series, "2026-10-21"),
            row(&copy, "2026-10-23"),
            row(&later, "2026-10-25"),
        ]
    );

    // Restoring the detached day gives its skip back to the series.
    s.restore(&copy).unwrap();
    assert_eq!(
        skip_rows(&s),
        [
            row(&series, "2026-10-21"),
            row(&series, "2026-10-23"),
            row(&later, "2026-10-25"),
        ]
    );

    // Moving one occurrence takes its skip along; skipping one removes it.
    let moved = s
        .move_occurrence(&series, d("2026-10-23"), d("2026-10-22"))
        .unwrap();
    assert_eq!(
        skip_rows(&s),
        [
            row(&series, "2026-10-21"),
            row(&moved, "2026-10-22"),
            row(&later, "2026-10-25"),
        ]
    );
    s.skip(&series, d("2026-10-21")).unwrap();
    assert_eq!(
        skip_rows(&s),
        [row(&moved, "2026-10-22"), row(&later, "2026-10-25")]
    );
}

#[test]
fn fill_skip_follows_a_detached_block_in_the_plan() {
    let mut s = Store::open_in_memory().unwrap();
    let series = daily_block(&mut s, "Deep work", "2026-10-21", Some("2026-10-22"), 60);
    set_open(&mut s, &series, None, true);
    let a = todo(&mut s, "A", Some(30));
    s.skip_fill(&a, &series, d("2026-10-21")).unwrap();
    assert_eq!(
        placed(&s, MORNING),
        [(a.clone(), series.clone(), "2026-10-22".into())]
    );

    // Detaching the declined day must not offer that block again.
    let edit = ItemEdit {
        title: Some("Moved focus".into()),
        ..ItemEdit::default()
    };
    let copy = s
        .edit_occurrence(&series, d("2026-10-21"), EditScope::This, &edit)
        .unwrap();
    assert_eq!(
        placed(&s, MORNING),
        [(a, series, "2026-10-22".into())],
        "the declined day is now the one-off {copy}, still declined"
    );
}

#[test]
fn restore_keeps_the_series_own_skip_on_the_detached_day() {
    let mut s = Store::open_in_memory().unwrap();
    let series = daily_block(&mut s, "Deep work", "2026-10-20", None, 60);
    set_open(&mut s, &series, None, true);
    let a = todo(&mut s, "A", Some(30));
    let b = todo(&mut s, "B", Some(30));
    s.skip_fill(&a, &series, d("2026-10-23")).unwrap();
    let edit = ItemEdit {
        title: Some("Deep work (late)".into()),
        ..ItemEdit::default()
    };
    let copy = s
        .edit_occurrence(&series, d("2026-10-23"), EditScope::This, &edit)
        .unwrap();

    // The series holds a skip of its own for the detached day (the date is not
    // checked against its occurrences) next to the one the copy took along.
    s.skip_fill(&b, &series, d("2026-10-23")).unwrap();

    // A restore adds the copy's skip to the series' instead of replacing it.
    s.restore(&copy).unwrap();
    let mut rows = skip_rows(&s);
    rows.sort();
    let mut expected = vec![
        (a, series.clone(), "2026-10-23".to_string()),
        (b, series, "2026-10-23".to_string()),
    ];
    expected.sort();
    assert_eq!(rows, expected);
}

#[test]
fn moving_onto_a_day_with_a_leftover_skip_for_the_same_todo_keeps_one_row() {
    let mut s = Store::open_in_memory().unwrap();
    let series = daily_block(&mut s, "Deep work", "2026-10-20", None, 60);
    let a = todo(&mut s, "A", Some(30));
    s.skip_fill(&a, &series, d("2026-10-21")).unwrap();
    s.skip_fill(&a, &series, d("2026-10-23")).unwrap();

    // Ending the series on 10-21 makes it a one-off and leaves the skip on
    // 10-23 behind, keyed by a date it no longer occurs on.
    s.set_recur(&series, d("2026-10-21"), None).unwrap();
    assert_eq!(skip_rows(&s).len(), 2);

    // Moving it onto that day finds a skip for the same todo already there:
    // no error, and the moving one replaces it.
    s.move_single(&series, d("2026-10-23")).unwrap();
    assert_eq!(skip_rows(&s), [(a, series, "2026-10-23".to_string())],);
}
