//! Todos through the `api` module.

mod common;

use common::*;
use diurna_app::api::dto::{SearchHitDto, TaskFieldsDto, TaskLinkDto};
use diurna_app::api::{self, Clock, ErrorCode};

#[test]
fn api_todo_add_list_edit_toggle_delete() {
    let mut s = store();
    let a = api::add_todo(&mut s, "  Buy milk ").unwrap();
    let b = api::add_todo(&mut s, "Call mom").unwrap();

    let all = api::list_todos(&s).unwrap();
    assert_eq!(
        all.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(),
        ["Buy milk", "Call mom"]
    );
    assert!(all.iter().all(|t| !t.done && t.link.is_none()));

    api::set_todo_text(&mut s, &a, "Buy oat milk").unwrap();
    api::set_todo_done(&mut s, &clock(), &b, true).unwrap();
    assert!(!api::toggle_todo(&mut s, &clock(), &b).unwrap());
    assert!(api::toggle_todo(&mut s, &clock(), &b).unwrap());
    let all = api::list_todos(&s).unwrap();
    assert_eq!(all[0].text, "Buy oat milk");
    assert!(all[1].done);

    assert_eq!(api::clear_done_todos(&mut s).unwrap(), 1);
    api::delete_todo(&mut s, &a).unwrap();
    assert!(api::list_todos(&s).unwrap().is_empty());
}

#[test]
fn api_todo_link_unlink_and_per_occurrence_listing() {
    let mut s = store();
    let block = api::create_item(&mut s, event("Deep work", "2026-10-12", 540, 120)).unwrap();
    let inbox = api::add_todo(&mut s, "Write report").unwrap();
    let direct = api::add_todo_to_block(&mut s, "Outline", &block, "2026-10-12").unwrap();

    api::link_todo(&mut s, &inbox, &block, "2026-10-12").unwrap();
    let linked = api::todos_for_occurrence(&s, &block, "2026-10-12").unwrap();
    assert_eq!(linked.len(), 2);
    let link = linked
        .iter()
        .find(|t| t.id == direct)
        .unwrap()
        .link
        .clone()
        .unwrap();
    assert_eq!(
        (link.item_id.as_str(), link.date.to_string().as_str()),
        (block.as_str(), "2026-10-12")
    );

    api::unlink_todo(&mut s, &inbox).unwrap();
    assert_eq!(
        api::todos_for_occurrence(&s, &block, "2026-10-12")
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn api_todo_groups_use_the_clock_for_today() {
    let mut s = store();
    let past = api::create_item(&mut s, event("Yesterday block", "2026-10-10", 540, 60)).unwrap();
    let future = api::create_item(&mut s, event("Tomorrow block", "2026-10-12", 600, 60)).unwrap();
    api::add_todo(&mut s, "Inbox item").unwrap();
    api::add_todo_to_block(&mut s, "Carried", &past, "2026-10-10").unwrap();
    api::add_todo_to_block(&mut s, "Scheduled", &future, "2026-10-12").unwrap();
    let done = api::add_todo(&mut s, "Done one").unwrap();
    api::set_todo_done(&mut s, &clock(), &done, true).unwrap();

    // Today is 2026-10-11 on the test clock.
    let g = api::todo_groups(&s, &clock()).unwrap();
    let text = |trees: &[api::dto::TodoNodeDto]| {
        trees
            .iter()
            .map(|n| n.todo.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(text(&g.inbox_trees), ["Inbox item"]);
    assert_eq!(text(&g.carried_trees), ["Carried"]);
    let covering = g.carried_trees[0].covered_by.as_ref().unwrap();
    assert_eq!(covering.block_title, "Yesterday block");
    assert_eq!(covering.block_start_min, 540);
    assert_eq!(text(&g.scheduled_trees), ["Scheduled"]);
    assert_eq!((g.open_count, g.done_count), (3, 1));
    assert_eq!(text(&g.done_recent_trees), ["Done one"]);

    // A day later the scheduled todo is carried over.
    let later = api::todo_groups(&s, &clock_at("2026-10-13", 8, 0, 0)).unwrap();
    assert_eq!(later.carried_trees.len(), 2);
    assert!(later.scheduled_trees.is_empty());
}

#[test]
fn api_todo_groups_use_the_clock_time_for_blocks_that_ended_today() {
    let mut s = store();
    // The test clock reads 10:20 on 2026-10-11: the first block ended at
    // 10:00, the second is still running until 11:00.
    let ended = api::create_item(&mut s, event("Deep work", "2026-10-11", 540, 60)).unwrap();
    let running = api::create_item(&mut s, event("Admin", "2026-10-11", 600, 60)).unwrap();
    api::add_todo_to_block(&mut s, "Missed", &ended, "2026-10-11").unwrap();
    api::add_todo_to_block(&mut s, "Still on", &running, "2026-10-11").unwrap();

    let g = api::todo_groups(&s, &clock()).unwrap();
    let text = |trees: &[api::dto::TodoNodeDto]| {
        trees
            .iter()
            .map(|n| n.todo.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(text(&g.carried_trees), ["Missed"]);
    assert_eq!(text(&g.scheduled_trees), ["Still on"]);

    // Earlier the same morning nothing has been missed.
    let early = api::todo_groups(&s, &clock_at("2026-10-11", 8, 0, 0)).unwrap();
    assert!(early.carried_trees.is_empty());
    assert_eq!(early.scheduled_trees.len(), 2);
}

#[test]
fn api_todo_done_uses_clock_for_done_at() {
    let mut s = store();
    let id = api::add_todo(&mut s, "Buy milk").unwrap();
    let c = clock();
    let done_at = |s: &diurna_store::Store| s.get_todo(&id).unwrap().unwrap().done_at;

    api::set_todo_done(&mut s, &c, &id, true).unwrap();
    assert_eq!(done_at(&s), Some(c.now_ms()));
    api::set_todo_done(&mut s, &c, &id, false).unwrap();
    assert_eq!(done_at(&s), None);
    assert!(api::toggle_todo(&mut s, &c, &id).unwrap());
    assert_eq!(done_at(&s), Some(c.now_ms()));
}

fn fields(text: &str) -> TaskFieldsDto {
    TaskFieldsDto {
        text: text.into(),
        due: None,
        priority: None,
        estimate_min: None,
    }
}

#[test]
fn api_todo_add_task_with_fields_and_parent() {
    let mut s = store();
    let block = api::create_item(&mut s, event("Deep work", "2026-10-12", 540, 120)).unwrap();
    let parent = api::add_task(&mut s, fields("Write report"), None, None).unwrap();
    let child = api::add_task(
        &mut s,
        TaskFieldsDto {
            text: "  Draft ".into(),
            due: Some("2026-10-14".into()),
            priority: Some("high".into()),
            estimate_min: Some(45),
        },
        Some(&parent),
        Some(TaskLinkDto {
            item_id: block.clone(),
            date: "2026-10-12".into(),
        }),
    )
    .unwrap();

    let all = api::list_todos(&s).unwrap();
    let c = all.iter().find(|t| t.id == child).unwrap();
    assert_eq!(c.text, "Draft");
    assert_eq!(c.parent_id.as_deref(), Some(parent.as_str()));
    assert_eq!(c.due.map(|d| d.to_string()).as_deref(), Some("2026-10-14"));
    assert_eq!(c.priority.as_deref(), Some("high"));
    assert_eq!(c.estimate_min, Some(45));
    assert_eq!(c.done_at, None);
    assert_eq!(
        c.link.as_ref().map(|l| l.item_id.as_str()),
        Some(block.as_str())
    );

    // The groups carry the tree: the parent is scheduled by its child's link.
    let g = api::todo_groups(&s, &clock()).unwrap();
    let tree = &g.scheduled_trees[0];
    assert_eq!(tree.todo.id, parent);
    assert_eq!(tree.children[0].todo.id, child);
    assert_eq!(tree.children[0].effective_priority, "high");
    assert_eq!(tree.parts_min, Some(45));
    let covered = tree.children[0].covered_by.as_ref().unwrap();
    assert_eq!(
        (covered.block_title.as_str(), covered.block_start_min),
        ("Deep work", 540)
    );

    // Errors map as usual.
    assert_code(
        api::add_task(&mut s, fields("  "), None, None),
        ErrorCode::Invalid,
    );
    let mut bad = fields("x");
    bad.due = Some("tomorrow".into());
    assert_code(api::add_task(&mut s, bad, None, None), ErrorCode::Invalid);
    let mut bad = fields("x");
    bad.priority = Some("urgent".into());
    assert_code(api::add_task(&mut s, bad, None, None), ErrorCode::Invalid);
    let mut bad = fields("x");
    bad.estimate_min = Some(0);
    assert_code(api::add_task(&mut s, bad, None, None), ErrorCode::Invalid);
    assert_code(
        api::add_task(&mut s, fields("x"), Some("nope"), None),
        ErrorCode::NotFound,
    );
}

#[test]
fn api_todo_update_task_replaces_fields() {
    let mut s = store();
    let id = api::add_task(
        &mut s,
        TaskFieldsDto {
            text: "Old".into(),
            due: Some("2026-10-14".into()),
            priority: Some("low".into()),
            estimate_min: Some(30),
        },
        None,
        None,
    )
    .unwrap();

    api::update_task(&mut s, &id, fields("New")).unwrap();
    let t = &api::list_todos(&s).unwrap()[0];
    assert_eq!(t.text, "New");
    assert!(t.due.is_none() && t.priority.is_none() && t.estimate_min.is_none());

    let mut set = fields("New");
    set.priority = Some("normal".into());
    set.estimate_min = Some(15);
    api::update_task(&mut s, &id, set).unwrap();
    let t = &api::list_todos(&s).unwrap()[0];
    assert_eq!(
        (t.priority.as_deref(), t.estimate_min),
        (Some("normal"), Some(15))
    );

    assert_code(
        api::update_task(&mut s, "nope", fields("x")),
        ErrorCode::NotFound,
    );
    assert_code(
        api::update_task(&mut s, &id, fields(" ")),
        ErrorCode::Invalid,
    );
    let mut bad = fields("x");
    bad.priority = Some("urgent".into());
    assert_code(api::update_task(&mut s, &id, bad), ErrorCode::Invalid);
}

#[test]
fn api_todo_move_and_cycle_refused() {
    let mut s = store();
    let a = api::add_todo(&mut s, "a").unwrap();
    let b = api::add_todo(&mut s, "b").unwrap();
    let c = api::add_todo(&mut s, "c").unwrap();

    api::set_todo_parent(&mut s, &b, Some(&a)).unwrap();
    api::set_todo_parent(&mut s, &c, Some(&b)).unwrap();
    let parent_of = |s: &diurna_store::Store, id: &str| {
        api::list_todos(s)
            .unwrap()
            .into_iter()
            .find(|t| t.id == id)
            .unwrap()
            .parent_id
    };
    assert_eq!(parent_of(&s, &c).as_deref(), Some(b.as_str()));

    // A cycle is refused as invalid and changes nothing.
    assert_code(
        api::set_todo_parent(&mut s, &a, Some(&c)),
        ErrorCode::Invalid,
    );
    assert_code(
        api::set_todo_parent(&mut s, &a, Some(&a)),
        ErrorCode::Invalid,
    );
    assert_eq!(parent_of(&s, &a), None);

    // Outdent to the root, and unknown ids.
    api::set_todo_parent(&mut s, &c, None).unwrap();
    assert_eq!(parent_of(&s, &c), None);
    assert_code(
        api::set_todo_parent(&mut s, "nope", None),
        ErrorCode::NotFound,
    );
    assert_code(
        api::set_todo_parent(&mut s, &a, Some("nope")),
        ErrorCode::NotFound,
    );
}

#[test]
fn api_todo_search_hit_carries_path_and_covering_link() {
    let mut s = store();
    let block = api::create_item(&mut s, event("Deep work", "2026-10-12", 540, 120)).unwrap();
    let parent = api::add_task(&mut s, fields("Write report"), None, None).unwrap();
    api::link_todo(&mut s, &parent, &block, "2026-10-12").unwrap();
    let child = api::add_task(&mut s, fields("Outline chapters"), Some(&parent), None).unwrap();

    let hits = api::search(&s, &clock(), "chapters").unwrap();
    let [SearchHitDto::Todo(hit)] = hits.as_slice() else {
        panic!("expected one todo hit, got {hits:?}");
    };
    assert_eq!(hit.todo.id, child);
    assert_eq!(hit.path, ["Write report"]);
    let covered = hit.covered_by.as_ref().unwrap();
    assert_eq!(
        (covered.item_id.as_str(), covered.block_title.as_str()),
        (block.as_str(), "Deep work")
    );
}

#[test]
fn api_todo_split_threshold_setting() {
    let mut s = store();
    // Unset is the 90-minute default.
    assert_eq!(
        api::todo_settings(&s).unwrap().split_threshold_min,
        Some(90)
    );

    // The ends of the range are accepted.
    for minutes in [15, 120, 480] {
        api::set_todo_split_threshold(&mut s, Some(minutes)).unwrap();
        assert_eq!(
            api::todo_settings(&s).unwrap().split_threshold_min,
            Some(minutes)
        );
    }

    // Off is its own value, not the default.
    api::set_todo_split_threshold(&mut s, None).unwrap();
    assert_eq!(api::todo_settings(&s).unwrap().split_threshold_min, None);

    // Out of range is refused and keeps what was there.
    api::set_todo_split_threshold(&mut s, Some(60)).unwrap();
    for bad in [0, 14, 481, 10_000] {
        assert_code(
            api::set_todo_split_threshold(&mut s, Some(bad)),
            ErrorCode::Invalid,
        );
    }
    assert_eq!(
        api::todo_settings(&s).unwrap().split_threshold_min,
        Some(60)
    );

    // An app setting: no undo step.
    assert_eq!(api::next_undo_label(&s).unwrap(), None);

    // A stored value nobody wrote through the API counts as unset.
    s.set_app_setting("todo_split_threshold", "soon").unwrap();
    assert_eq!(
        api::todo_settings(&s).unwrap().split_threshold_min,
        Some(90)
    );
    s.set_app_setting("todo_split_threshold", "9999").unwrap();
    assert_eq!(
        api::todo_settings(&s).unwrap().split_threshold_min,
        Some(90)
    );
}

#[test]
fn api_todo_add_task_line() {
    let mut s = store();
    // The clock's today is Sunday 2026-10-11, so "fri" is the 16th.
    let added = api::add_task_line(
        &mut s,
        &clock(),
        "  Write report due fri !high 1h30  ",
        None,
        None,
    )
    .unwrap();
    assert!(added.warnings.is_empty());
    let all = api::list_todos(&s).unwrap();
    let t = all.iter().find(|t| t.id == added.id).unwrap();
    assert_eq!(t.text, "Write report");
    assert_eq!(t.due.map(|d| d.to_string()).as_deref(), Some("2026-10-16"));
    assert_eq!(t.priority.as_deref(), Some("high"));
    assert_eq!(t.estimate_min, Some(90));

    // Under a parent and linked to a block, in one undo step; unknown words stay.
    let block = api::create_item(&mut s, event("Deep work", "2026-10-12", 540, 120)).unwrap();
    let child = api::add_task_line(
        &mut s,
        &clock(),
        "Outline due tomorrow 20m",
        Some(&added.id),
        Some(TaskLinkDto {
            item_id: block.clone(),
            date: "2026-10-12".into(),
        }),
    )
    .unwrap();
    let all = api::list_todos(&s).unwrap();
    let c = all.iter().find(|t| t.id == child.id).unwrap();
    assert_eq!(c.text, "Outline");
    assert_eq!(c.due.map(|d| d.to_string()).as_deref(), Some("2026-10-12"));
    assert_eq!(c.parent_id.as_deref(), Some(added.id.as_str()));
    assert_eq!(
        c.link.as_ref().map(|l| l.item_id.as_str()),
        Some(block.as_str())
    );
    assert_eq!(
        api::next_undo_label(&s).unwrap().as_deref(),
        Some("Add todo")
    );
    // One undo takes the child and its link away and leaves the parent.
    assert_eq!(api::undo(&mut s).unwrap().unwrap().label, "Add todo");
    let all = api::list_todos(&s).unwrap();
    assert!(all.iter().all(|t| t.id != child.id));
    assert!(all.iter().any(|t| t.id == added.id));

    // Warnings come back, and the unusable words stay in the text.
    let warned = api::add_task_line(&mut s, &clock(), "Plan 0m", None, None).unwrap();
    assert_eq!(warned.warnings.len(), 1);
    let all = api::list_todos(&s).unwrap();
    assert_eq!(
        all.iter().find(|t| t.id == warned.id).unwrap().text,
        "Plan 0m"
    );

    // A line with only fields has no text; a missing parent or block is not found.
    assert_code(
        api::add_task_line(&mut s, &clock(), "due fri !high", None, None),
        ErrorCode::Invalid,
    );
    assert_code(
        api::add_task_line(&mut s, &clock(), "x", Some("nope"), None),
        ErrorCode::NotFound,
    );
}
