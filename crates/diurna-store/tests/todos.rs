//! Integration tests for the typed todo API: CRUD, linking to occurrences,
//! the sidebar groups and the creation order.

mod common;

use common::{d, link_of, new_item, series, undo_step_count};
use diurna_core::Rule;
use diurna_store::{
    CoveringLink, EditScope, ItemEdit, NewItem, NewTask, Priority, Store, StoreError, TaskFields,
    TaskFilter, Todo, TodoLink, TodoNode,
};

fn block(title: &str, date: &str, start_min: i32) -> NewItem {
    NewItem {
        type_id: "core/block".into(),
        ..new_item(title, date, start_min, 120)
    }
}

fn texts(todos: &[Todo]) -> Vec<&str> {
    todos.iter().map(|t| t.text.as_str()).collect()
}

fn all_texts(s: &Store) -> Vec<String> {
    s.list_todos()
        .unwrap()
        .into_iter()
        .map(|t| t.text)
        .collect()
}

/// The todo `id`, which must exist.
fn todo(s: &Store, id: &str) -> Todo {
    s.get_todo(id).unwrap().expect("todo exists")
}

#[test]
fn todos_add_trims_and_rejects_empty() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s.add_todo("  Buy milk \n").unwrap();
    assert_eq!(
        s.get_todo(&id).unwrap(),
        Some(Todo {
            id: id.clone(),
            text: "Buy milk".into(),
            done: false,
            link: None,
            parent_id: None,
            due: None,
            priority: None,
            estimate_min: None,
            done_at: None,
        })
    );
    for blank in ["", "   ", "\t\n"] {
        assert!(matches!(s.add_todo(blank), Err(StoreError::EmptyTodo)));
    }
    assert_eq!(all_texts(&s), ["Buy milk"]);
    assert_eq!(s.get_todo("nope").unwrap(), None);
}

#[test]
fn todos_set_text_trims_and_validates() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s.add_todo("Old").unwrap();
    s.set_todo_text(&id, "  New text  ").unwrap();
    assert_eq!(todo(&s, &id).text, "New text");
    assert!(matches!(
        s.set_todo_text(&id, "  "),
        Err(StoreError::EmptyTodo)
    ));
    assert_eq!(todo(&s, &id).text, "New text");
    assert!(matches!(
        s.set_todo_text("nope", "x"),
        Err(StoreError::TodoNotFound(missing)) if missing == "nope"
    ));
}

#[test]
fn todos_done_toggle_and_set() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s.add_todo("Task").unwrap();
    assert!(s.toggle_todo(&id, 1_000).unwrap());
    assert!(todo(&s, &id).done);
    assert!(!s.toggle_todo(&id, 1_000).unwrap());
    s.set_todo_done(&id, true, 1_000).unwrap();
    s.set_todo_done(&id, true, 1_000).unwrap();
    assert!(todo(&s, &id).done);
    s.set_todo_done(&id, false, 1_000).unwrap();
    assert!(!todo(&s, &id).done);
    assert!(matches!(
        s.toggle_todo("nope", 1_000),
        Err(StoreError::TodoNotFound(_))
    ));
    assert!(matches!(
        s.set_todo_done("nope", true, 1_000),
        Err(StoreError::TodoNotFound(_))
    ));
}

#[test]
fn todos_delete() {
    let mut s = Store::open_in_memory().unwrap();
    let a = s.add_todo("a").unwrap();
    s.add_todo("b").unwrap();
    s.delete_todo(&a).unwrap();
    assert_eq!(all_texts(&s), ["b"]);
    assert!(matches!(
        s.delete_todo(&a),
        Err(StoreError::TodoNotFound(_))
    ));
}

#[test]
fn todos_clear_done_removes_only_done() {
    let mut s = Store::open_in_memory().unwrap();
    let day = s.create_item(&block("Focus", "2026-10-12", 540)).unwrap();
    let a = s.add_todo("a").unwrap();
    s.add_todo("b").unwrap();
    let c = s.add_todo_to_block("c", &day, d("2026-10-12")).unwrap();
    s.set_todo_done(&a, true, 1_000).unwrap();
    s.set_todo_done(&c, true, 1_000).unwrap();
    assert_eq!(s.clear_done_todos().unwrap(), 2);
    assert_eq!(all_texts(&s), ["b"]);
    assert_eq!(s.clear_done_todos().unwrap(), 0);
}

#[test]
fn todos_keep_creation_order() {
    let mut s = Store::open_in_memory().unwrap();
    let ids: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|t| s.add_todo(t).unwrap())
        .collect();
    // Editing, toggling and deleting the last one do not reorder anything.
    s.set_todo_text(&ids[0], "a2").unwrap();
    s.toggle_todo(&ids[1], 1_000).unwrap();
    s.delete_todo(&ids[3]).unwrap();
    s.add_todo("e").unwrap();
    s.add_todo("f").unwrap();
    assert_eq!(all_texts(&s), ["a2", "b", "c", "e", "f"]);
}

#[test]
fn todos_link_one_off_and_unlink() {
    let mut s = Store::open_in_memory().unwrap();
    let b = s.create_item(&block("Focus", "2026-10-12", 540)).unwrap();
    let t = s.add_todo("Write").unwrap();
    s.link_todo(&t, &b, d("2026-10-12")).unwrap();
    assert_eq!(link_of(&s, &t), Some((b.clone(), "2026-10-12".into())));
    assert_eq!(
        todo(&s, &t).link,
        Some(TodoLink {
            item_id: b.clone(),
            date: d("2026-10-12")
        })
    );
    s.unlink_todo(&t).unwrap();
    assert_eq!(link_of(&s, &t), None);
    // Unlinking an unlinked todo is fine; an unknown one is not.
    s.unlink_todo(&t).unwrap();
    assert!(matches!(
        s.unlink_todo("nope"),
        Err(StoreError::TodoNotFound(_))
    ));
}

#[test]
fn todos_link_rejects_what_is_not_an_occurrence() {
    let mut s = Store::open_in_memory().unwrap();
    let one_off = s.create_item(&block("Focus", "2026-10-12", 540)).unwrap();
    let weekly = s
        .create_item(&series(
            "Gym",
            "2026-10-05",
            Rule::Weekly,
            Some("2026-10-26"),
        ))
        .unwrap();
    let t = s.add_todo("Task").unwrap();

    // A one-off occurs only on its own date.
    assert!(matches!(
        s.link_todo(&t, &one_off, d("2026-10-13")),
        Err(StoreError::NotAnOccurrence { .. })
    ));
    // Series: wrong weekday, before the start, after `until`.
    for date in ["2026-10-06", "2026-09-28", "2026-11-02"] {
        assert!(
            matches!(
                s.link_todo(&t, &weekly, d(date)),
                Err(StoreError::NotAnOccurrence { .. })
            ),
            "{date}"
        );
    }
    // A skipped day is not an occurrence any more.
    s.skip(&weekly, d("2026-10-12")).unwrap();
    assert!(matches!(
        s.link_todo(&t, &weekly, d("2026-10-12")),
        Err(StoreError::NotAnOccurrence { .. })
    ));
    // A detached day belongs to its one-off copy, not to the series any more.
    s.edit_occurrence(
        &weekly,
        d("2026-10-19"),
        EditScope::This,
        &ItemEdit::default(),
    )
    .unwrap();
    assert!(matches!(
        s.link_todo(&t, &weekly, d("2026-10-19")),
        Err(StoreError::NotAnOccurrence { .. })
    ));
    // Unknown item and unknown todo.
    assert!(matches!(
        s.link_todo(&t, "nope", d("2026-10-12")),
        Err(StoreError::ItemNotFound(_))
    ));
    assert!(matches!(
        s.link_todo("nope", &one_off, d("2026-10-12")),
        Err(StoreError::TodoNotFound(_))
    ));
    assert_eq!(link_of(&s, &t), None, "failed links change nothing");

    // A real occurrence of the series works, and relinking moves the todo.
    s.link_todo(&t, &weekly, d("2026-10-26")).unwrap();
    assert_eq!(link_of(&s, &t), Some((weekly.clone(), "2026-10-26".into())));
    s.link_todo(&t, &one_off, d("2026-10-12")).unwrap();
    assert_eq!(link_of(&s, &t), Some((one_off, "2026-10-12".into())));
    // A failed relink keeps the earlier link.
    assert!(s.link_todo(&t, &weekly, d("2026-10-20")).is_err());
    assert_eq!(link_of(&s, &t).map(|l| l.1), Some("2026-10-12".into()));
}

#[test]
fn todos_any_item_type_can_hold_todos() {
    // The prototype only shows the todo section for blocks, but its data
    // layer does not check the type, so neither does the store.
    let mut s = Store::open_in_memory().unwrap();
    let ev = s
        .create_item(&new_item("Dentist", "2026-10-12", 600, 30))
        .unwrap();
    let t = s
        .add_todo_to_block("Bring card", &ev, d("2026-10-12"))
        .unwrap();
    assert_eq!(
        s.todos_for_occurrence(&ev, d("2026-10-12")).unwrap()[0].id,
        t
    );
}

#[test]
fn todos_add_to_block_validates_before_inserting() {
    let mut s = Store::open_in_memory().unwrap();
    let b = s.create_item(&block("Focus", "2026-10-12", 540)).unwrap();
    assert!(matches!(
        s.add_todo_to_block("x", &b, d("2026-10-13")),
        Err(StoreError::NotAnOccurrence { .. })
    ));
    assert!(matches!(
        s.add_todo_to_block("x", "nope", d("2026-10-12")),
        Err(StoreError::ItemNotFound(_))
    ));
    assert!(matches!(
        s.add_todo_to_block(" ", &b, d("2026-10-12")),
        Err(StoreError::EmptyTodo)
    ));
    assert!(s.list_todos().unwrap().is_empty());
    let t = s.add_todo_to_block(" y ", &b, d("2026-10-12")).unwrap();
    assert_eq!(link_of(&s, &t), Some((b, "2026-10-12".into())));
    assert_eq!(todo(&s, &t).text, "y");
}

#[test]
fn todos_for_occurrence_lists_that_day_only() {
    let mut s = Store::open_in_memory().unwrap();
    let g = s
        .create_item(&series("Gym", "2026-10-05", Rule::Daily, None))
        .unwrap();
    let other = s.create_item(&block("Focus", "2026-10-05", 540)).unwrap();
    let a = s.add_todo_to_block("a", &g, d("2026-10-05")).unwrap();
    s.add_todo_to_block("b", &g, d("2026-10-06")).unwrap();
    s.add_todo_to_block("c", &other, d("2026-10-05")).unwrap();
    let e = s.add_todo_to_block("e", &g, d("2026-10-05")).unwrap();
    s.add_todo("inbox").unwrap();
    s.set_todo_done(&a, true, 1_000).unwrap();

    let list = s.todos_for_occurrence(&g, d("2026-10-05")).unwrap();
    assert_eq!(
        texts(&list),
        ["a", "e"],
        "done ones included, creation order"
    );
    assert_eq!(list[1].id, e);
    assert!(s
        .todos_for_occurrence(&g, d("2026-10-09"))
        .unwrap()
        .is_empty());
    assert!(s
        .todos_for_occurrence("nope", d("2026-10-05"))
        .unwrap()
        .is_empty());
}

#[test]
fn todos_groups_split_by_today_with_boundary() {
    let mut s = Store::open_in_memory().unwrap();
    let past = s.create_item(&block("Past", "2026-10-10", 480)).unwrap();
    let now = s.create_item(&block("Today", "2026-10-11", 540)).unwrap();
    let future = s.create_item(&block("Future", "2026-10-12", 600)).unwrap();

    s.add_todo("inbox").unwrap();
    s.add_todo_to_block("carried", &past, d("2026-10-10"))
        .unwrap();
    s.add_todo_to_block("on today", &now, d("2026-10-11"))
        .unwrap();
    s.add_todo_to_block("later", &future, d("2026-10-12"))
        .unwrap();

    let g = s.todo_groups(d("2026-10-11"), 0).unwrap();
    assert_eq!(node_texts(&g.inbox_trees), ["inbox"]);
    assert_eq!(node_texts(&g.carried_trees), ["carried"]);
    let carried = &g.carried_trees[0];
    assert_eq!(
        carried.todo.link,
        Some(TodoLink {
            item_id: past,
            date: d("2026-10-10")
        })
    );
    let covering = carried.covered_by.as_ref().expect("covered");
    assert_eq!(covering.block_title, "Past");
    assert_eq!(covering.block_start_min, 480);
    assert_eq!(covering.block_end_min, 600);
    // today == block_date is Scheduled, not Carried over.
    assert_eq!(node_texts(&g.scheduled_trees), ["on today", "later"]);
    let covering = g.scheduled_trees[0].covered_by.as_ref().expect("covered");
    assert_eq!(covering.block_title, "Today");
    assert_eq!(covering.block_start_min, 540);
    assert_eq!(covering.block_end_min, 660);
    assert_eq!(g.open_count, 4);
    assert_eq!(g.done_count, 0);
    assert!(g.done_recent_trees.is_empty());

    // A day later the same todo is carried over.
    let g = s.todo_groups(d("2026-10-12"), 0).unwrap();
    assert_eq!(node_texts(&g.carried_trees), ["carried", "on today"]);
    assert_eq!(node_texts(&g.inbox_trees), ["inbox"]);
    assert_eq!(g.scheduled_trees.len(), 1);
    // Far in the past nothing is carried.
    let g = s.todo_groups(d("2026-01-01"), 0).unwrap();
    assert!(g.carried_trees.is_empty());
    assert_eq!(g.scheduled_trees.len(), 3);
}

#[test]
fn todos_groups_block_ended_today_is_carried_over() {
    let mut s = Store::open_in_memory().unwrap();
    // 09:00 to 11:00 on the 11th, and 23:00 on the 11th to 01:00 on the 12th.
    let morning = s.create_item(&block("Morning", "2026-10-11", 540)).unwrap();
    let night = s.create_item(&block("Night", "2026-10-11", 1380)).unwrap();
    s.add_todo_to_block("morning", &morning, d("2026-10-11"))
        .unwrap();
    s.add_todo_to_block("night", &night, d("2026-10-11"))
        .unwrap();
    // The carried-over and the scheduled trees, each as one comma-joined line.
    let at = |day: &str, now| {
        let g = s.todo_groups(d(day), now).unwrap();
        (
            node_texts(&g.carried_trees).join(","),
            node_texts(&g.scheduled_trees).join(","),
        )
    };
    let lists = |carried: &str, scheduled: &str| (carried.to_string(), scheduled.to_string());
    // While the block runs, and up to its last minute, it still holds the todo.
    assert_eq!(at("2026-10-11", 600), lists("", "morning,night"));
    assert_eq!(at("2026-10-11", 659), lists("", "morning,night"));
    // At its end it has ended: the todo is carried over, in the same list as
    // one from an earlier day.
    assert_eq!(
        at("2026-10-11", 660),
        lists("morning", "night"),
        "a block that ended at 11:00 is missed from 11:00"
    );
    // A block that runs past midnight ends on the next day.
    assert_eq!(at("2026-10-12", 59), lists("morning", "night"));
    assert_eq!(at("2026-10-12", 60), lists("morning,night", ""));
    // The covering link still says which block it was.
    let g = s.todo_groups(d("2026-10-11"), 700).unwrap();
    let covering = g.carried_trees[0].covered_by.as_ref().expect("covered");
    assert_eq!(covering.block_title, "Morning");
    assert_eq!(covering.link.date, d("2026-10-11"));
    // Before the day the block is simply ahead.
    assert_eq!(at("2026-10-10", 1000), lists("", "morning,night"));
}

#[test]
fn todos_groups_scheduled_sorted_by_date_then_creation() {
    let mut s = Store::open_in_memory().unwrap();
    let g = s
        .create_item(&series("Gym", "2026-10-11", Rule::Daily, None))
        .unwrap();
    // Created out of date order.
    s.add_todo_to_block("d14", &g, d("2026-10-14")).unwrap();
    s.add_todo_to_block("d12 first", &g, d("2026-10-12"))
        .unwrap();
    s.add_todo_to_block("d13", &g, d("2026-10-13")).unwrap();
    s.add_todo_to_block("d12 second", &g, d("2026-10-12"))
        .unwrap();

    let groups = s.todo_groups(d("2026-10-11"), 0).unwrap();
    assert_eq!(
        node_texts(&groups.scheduled_trees),
        ["d12 first", "d12 second", "d13", "d14"]
    );
}

#[test]
fn todos_groups_scheduled_by_block_start() {
    let mut s = Store::open_in_memory().unwrap();
    let afternoon = s
        .create_item(&block("Afternoon", "2026-10-14", 840))
        .unwrap();
    let morning = s.create_item(&block("Morning", "2026-10-14", 540)).unwrap();
    let thursday = s.create_item(&block("Later", "2026-10-15", 480)).unwrap();
    // Created in the wrong order: the 2pm todo comes before the 9am one,
    // and the Thursday 8am one before both.
    s.add_todo_to_block("thu 8am", &thursday, d("2026-10-15"))
        .unwrap();
    s.add_todo_to_block("wed 2pm", &afternoon, d("2026-10-14"))
        .unwrap();
    s.add_todo_to_block("wed 9am", &morning, d("2026-10-14"))
        .unwrap();
    s.add_todo_to_block("wed 9am again", &morning, d("2026-10-14"))
        .unwrap();
    // A tree sorts by its earliest open leaf (9am), then by creation, so it
    // follows the other 9am todos and precedes the 2pm one.
    let root = node(&mut s, "tree", None);
    let early = node(&mut s, "early part", Some(&root));
    let late = node(&mut s, "late part", Some(&root));
    s.link_todo(&early, &morning, d("2026-10-14")).unwrap();
    s.link_todo(&late, &afternoon, d("2026-10-14")).unwrap();

    let groups = s.todo_groups(d("2026-10-11"), 0).unwrap();
    assert_eq!(
        node_texts(&groups.scheduled_trees),
        ["wed 9am", "wed 9am again", "tree", "wed 2pm", "thu 8am"]
    );
}

#[test]
fn todos_groups_done_count_and_last_five() {
    let mut s = Store::open_in_memory().unwrap();
    let b = s.create_item(&block("Focus", "2026-10-12", 540)).unwrap();
    let mut ids = Vec::new();
    for n in 1..=7 {
        let id = if n == 3 {
            s.add_todo_to_block(&format!("done {n}"), &b, d("2026-10-12"))
                .unwrap()
        } else {
            s.add_todo(&format!("done {n}")).unwrap()
        };
        ids.push(id);
    }
    s.add_todo("open").unwrap();
    // Finish in a different order than they were created.
    for i in [6, 2, 0, 4, 1, 5, 3] {
        s.set_todo_done(&ids[i], true, 1_000).unwrap();
    }
    let g = s.todo_groups(d("2026-10-11"), 0).unwrap();
    assert_eq!(g.done_count, 7);
    assert_eq!(
        node_texts(&g.done_recent_trees),
        ["done 3", "done 4", "done 5", "done 6", "done 7"],
        "the same time everywhere: the last five by creation order"
    );
    assert_eq!(g.open_count, 1);
    assert_eq!(node_texts(&g.inbox_trees), ["open"]);
    // Done todos never show in the open groups, even when linked.
    assert!(g.scheduled_trees.is_empty() && g.carried_trees.is_empty());
    assert!(g.done_recent_trees[0].todo.link.is_some());

    s.clear_done_todos().unwrap();
    let g = s.todo_groups(d("2026-10-11"), 0).unwrap();
    assert_eq!((g.done_count, g.done_recent_trees.len()), (0, 0));
}

#[test]
fn todos_groups_recent_done_picks_by_latest_done_at() {
    let mut s = Store::open_in_memory().unwrap();
    // Seven done roots created in order 0..7, finished at these times.
    let finished = [900, 100, 700, 300, 800, 200, 600];
    for (n, at) in finished.iter().enumerate() {
        let id = s.add_todo(&format!("t{n}")).unwrap();
        s.set_todo_done(&id, true, *at).unwrap();
    }
    let g = s.todo_groups(d("2026-10-11"), 0).unwrap();
    // The five latest times (900, 800, 700, 600, 300), in creation order.
    assert_eq!(
        node_texts(&g.done_recent_trees),
        ["t0", "t2", "t3", "t4", "t6"]
    );

    // A tree counts by the latest done_at of any todo in it: a root with no
    // done_at of its own ranks by its child's.
    let parent = s.add_todo("parent").unwrap();
    let kid = s
        .add_task(&NewTask {
            fields: TaskFields::new("kid"),
            parent_id: Some(parent.clone()),
            link: None,
        })
        .unwrap();
    s.set_todo_done(&kid, true, 1_500).unwrap();
    s.set_todo_done(&parent, true, 1_000).unwrap();
    s.conn()
        .execute("UPDATE todos SET done_at = NULL WHERE id = ?1", [&parent])
        .unwrap();
    let g = s.todo_groups(d("2026-10-11"), 0).unwrap();
    assert_eq!(
        node_texts(&g.done_recent_trees),
        ["t0", "t2", "t4", "t6", "parent"],
        "the tree of the null-timed root ranks by its child's 1500"
    );

    // Trees with no done_at at all come after every tree that has one, then
    // by position.
    s.conn()
        .execute("UPDATE todos SET done_at = NULL", [])
        .unwrap();
    s.conn()
        .execute("UPDATE todos SET done_at = 50 WHERE text = 't1'", [])
        .unwrap();
    let g = s.todo_groups(d("2026-10-11"), 0).unwrap();
    assert_eq!(
        node_texts(&g.done_recent_trees),
        ["t1", "t4", "t5", "t6", "parent"]
    );
}

#[test]
fn todos_groups_with_few_done_lists_all() {
    let mut s = Store::open_in_memory().unwrap();
    let a = s.add_todo("a").unwrap();
    let b = s.add_todo("b").unwrap();
    s.set_todo_done(&b, true, 1_000).unwrap();
    s.set_todo_done(&a, true, 1_000).unwrap();
    let g = s.todo_groups(d("2026-10-11"), 0).unwrap();
    assert_eq!(g.done_count, 2);
    assert_eq!(node_texts(&g.done_recent_trees), ["a", "b"]);
}

#[test]
fn todos_deleting_the_block_sends_todos_to_the_inbox() {
    // The prototype's orphan sweep is done by a schema trigger.
    let mut s = Store::open_in_memory().unwrap();
    let b = s.create_item(&block("Focus", "2026-10-12", 540)).unwrap();
    let t = s.add_todo_to_block("Write", &b, d("2026-10-12")).unwrap();
    let done = s.add_todo_to_block("Wrote", &b, d("2026-10-12")).unwrap();
    s.set_todo_done(&done, true, 1_000).unwrap();
    s.delete_item(&b).unwrap();
    assert_eq!(link_of(&s, &t), None);
    assert_eq!(link_of(&s, &done), None);
    let g = s.todo_groups(d("2026-10-11"), 0).unwrap();
    assert_eq!(node_texts(&g.inbox_trees), ["Write"]);
    assert!(g.carried_trees.is_empty() && g.scheduled_trees.is_empty());
    assert_eq!(g.done_count, 1);
}

#[test]
fn todos_skip_and_move_follow_the_occurrence() {
    let mut s = Store::open_in_memory().unwrap();
    let g = s
        .create_item(&series("Gym", "2026-10-05", Rule::Daily, None))
        .unwrap();
    let skipped = s.add_todo_to_block("skipped", &g, d("2026-10-06")).unwrap();
    s.skip(&g, d("2026-10-06")).unwrap();
    assert_eq!(link_of(&s, &skipped), None);

    let one_off = s.create_item(&block("Focus", "2026-10-12", 540)).unwrap();
    let moved = s
        .add_todo_to_block("moved", &one_off, d("2026-10-12"))
        .unwrap();
    s.move_single(&one_off, d("2026-10-15")).unwrap();
    assert_eq!(link_of(&s, &moved), Some((one_off, "2026-10-15".into())));
}

#[test]
fn raw_inserts_get_the_next_position() {
    // Even a row inserted without the typed API gets the next position.
    let mut s = Store::open_in_memory().unwrap();
    s.add_todo("a").unwrap();
    s.conn()
        .execute("INSERT INTO todos (id, text) VALUES ('raw', 'b')", [])
        .unwrap();
    s.add_todo("c").unwrap();
    assert_eq!(all_texts(&s), ["a", "b", "c"]);
}

/// A task with all four fields set, under `parent_id`.
fn task(text: &str, parent_id: Option<&str>) -> NewTask {
    NewTask {
        fields: TaskFields {
            text: text.into(),
            due: Some(d("2026-10-16")),
            priority: Some(Priority::High),
            estimate_min: Some(45),
        },
        parent_id: parent_id.map(String::from),
        link: None,
    }
}

#[test]
fn todos_task_fields_round_trip() {
    let mut s = Store::open_in_memory().unwrap();
    let parent = s.add_task(&task("  Write report ", None)).unwrap();
    let root = todo(&s, &parent);
    assert_eq!(root.text, "Write report");
    assert_eq!(root.due, Some(d("2026-10-16")));
    assert_eq!(root.priority, Some(Priority::High));
    assert_eq!(root.estimate_min, Some(45));
    assert_eq!(
        (root.parent_id, root.done_at, root.link),
        (None, None, None)
    );

    // Every priority survives, and the estimate bounds are inclusive.
    for (priority, estimate) in [
        (Some(Priority::Low), 1),
        (Some(Priority::Normal), 90),
        (None, 1440),
    ] {
        let mut new = task("piece", Some(&parent));
        new.fields.priority = priority;
        new.fields.estimate_min = Some(estimate);
        let id = s.add_task(&new).unwrap();
        let got = todo(&s, &id);
        assert_eq!(got.priority, priority);
        assert_eq!(got.estimate_min, Some(estimate));
        assert_eq!(got.parent_id.as_deref(), Some(parent.as_str()));
    }

    // A plain add leaves every task field unset.
    let plain = s.add_todo("plain").unwrap();
    let got = todo(&s, &plain);
    assert_eq!(
        (got.due, got.priority, got.estimate_min, got.parent_id),
        (None, None, None, None)
    );

    // Linking works through add_task like add_todo_to_block.
    let block = s.create_item(&block("Focus", "2026-10-12", 540)).unwrap();
    let mut linked = task("in block", None);
    linked.link = Some((block.clone(), d("2026-10-12")));
    let id = s.add_task(&linked).unwrap();
    assert_eq!(link_of(&s, &id), Some((block.clone(), "2026-10-12".into())));
    linked.link = Some((block, d("2026-10-13")));
    assert!(matches!(
        s.add_task(&linked),
        Err(StoreError::NotAnOccurrence { .. })
    ));
}

#[test]
fn todos_task_fields_rejected_out_of_range() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s.add_task(&task("keep", None)).unwrap();
    let before = s.list_todos().unwrap();
    let steps = undo_step_count(&s);

    for bad in [0, 1441, u32::MAX] {
        let mut new = task("bad", None);
        new.fields.estimate_min = Some(bad);
        assert!(matches!(
            s.add_task(&new),
            Err(StoreError::InvalidEstimate(n)) if n == bad
        ));
        assert!(matches!(
            s.update_task(&id, &new.fields),
            Err(StoreError::InvalidEstimate(n)) if n == bad
        ));
    }
    assert!(matches!(
        s.add_task(&task("  ", None)),
        Err(StoreError::EmptyTodo)
    ));
    assert!(matches!(
        s.update_task(&id, &TaskFields::new("\n")),
        Err(StoreError::EmptyTodo)
    ));
    assert!(matches!(
        s.update_task("nope", &TaskFields::new("x")),
        Err(StoreError::TodoNotFound(_))
    ));
    assert!(matches!(
        s.add_task(&task("orphan", Some("nope"))),
        Err(StoreError::TodoNotFound(missing)) if missing == "nope"
    ));
    let mut unlinkable = task("ghost block", None);
    unlinkable.link = Some(("nope".into(), d("2026-10-12")));
    assert!(matches!(
        s.add_task(&unlinkable),
        Err(StoreError::ItemNotFound(_))
    ));
    // Nothing was written, not even an undo step.
    assert_eq!(s.list_todos().unwrap(), before);
    assert_eq!(undo_step_count(&s), steps);

    // The schema refuses what slips past the store.
    for sql in [
        "UPDATE todos SET estimate_min = 0",
        "UPDATE todos SET estimate_min = 1441",
        "UPDATE todos SET priority = 3",
        "UPDATE todos SET due = 'soon'",
    ] {
        assert!(s.conn().execute(sql, []).is_err(), "{sql}");
    }
}

#[test]
fn todos_update_task_is_one_undo_step() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s.add_task(&task("Write report", None)).unwrap();
    let before = todo(&s, &id);

    s.update_task(
        &id,
        &TaskFields {
            text: "  Write the report ".into(),
            due: None,
            priority: Some(Priority::Low),
            estimate_min: Some(120),
        },
    )
    .unwrap();
    let after = todo(&s, &id);
    assert_eq!(after.text, "Write the report");
    assert_eq!(
        (after.due, after.priority, after.estimate_min),
        (None, Some(Priority::Low), Some(120))
    );
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Edit todo"));

    let undone = s.undo().unwrap().unwrap();
    assert_eq!(undone.label, "Edit todo");
    assert_eq!(todo(&s, &id), before);
    // One step, not one per field: the next undo is the add.
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Add todo"));

    // Saving unchanged fields records nothing.
    s.update_task(&id, &task("Write report", None).fields)
        .unwrap();
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Add todo"));

    // Clearing every optional field at once is one edit too.
    s.update_task(&id, &TaskFields::new("Write report"))
        .unwrap();
    let cleared = todo(&s, &id);
    assert_eq!(
        (cleared.due, cleared.priority, cleared.estimate_min),
        (None, None, None)
    );
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Edit todo"));
    s.undo().unwrap().unwrap();
    assert_eq!(todo(&s, &id), before);
}

#[test]
fn todos_add_child_reopens_done_ancestors_in_one_undo_step() {
    let mut s = Store::open_in_memory().unwrap();
    let root = s.add_todo("root").unwrap();
    let mid = s.add_task(&task("mid", Some(&root))).unwrap();
    let sibling = s.add_task(&task("sibling", Some(&root))).unwrap();
    for id in [&root, &mid, &sibling] {
        s.set_todo_done(id, true, 5_000).unwrap();
    }
    let before = s.list_todos().unwrap();
    let steps = undo_step_count(&s);

    let leaf = s.add_task(&task("leaf", Some(&mid))).unwrap();
    for id in [&root, &mid] {
        let reopened = todo(&s, id);
        assert!(!reopened.done, "{id} reopens");
        assert_eq!(reopened.done_at, None);
    }
    // Other done todos are untouched.
    assert_eq!(todo(&s, &sibling).done_at, Some(5_000));
    assert!(!todo(&s, &leaf).done);
    assert_eq!(undo_step_count(&s), steps + 1);

    let undone = s.undo().unwrap().unwrap();
    assert_eq!(undone.label, "Add todo");
    assert_eq!(s.list_todos().unwrap(), before);
}

#[test]
fn todos_done_at_set_and_cleared() {
    let mut s = Store::open_in_memory().unwrap();
    let a = s.add_todo("a").unwrap();
    let done_at = |s: &Store, id: &str| todo(s, id).done_at;

    s.set_todo_done(&a, true, 1_000).unwrap();
    assert_eq!(done_at(&s, &a), Some(1_000));
    // Completing again keeps the first time.
    s.set_todo_done(&a, true, 2_000).unwrap();
    assert_eq!(done_at(&s, &a), Some(1_000));
    s.set_todo_done(&a, false, 3_000).unwrap();
    assert_eq!(done_at(&s, &a), None);

    assert!(s.toggle_todo(&a, 4_000).unwrap());
    assert_eq!(done_at(&s, &a), Some(4_000));
    assert!(!s.toggle_todo(&a, 5_000).unwrap());
    assert_eq!(done_at(&s, &a), None);

    // Undo restores the time with the flag.
    s.toggle_todo(&a, 6_000).unwrap();
    s.toggle_todo(&a, 7_000).unwrap();
    s.undo().unwrap().unwrap();
    assert_eq!(done_at(&s, &a), Some(6_000));
    assert!(todo(&s, &a).done);

    // The schema allows a done row without a time and an open row without
    // one, and refuses an open row with one.
    let conn = s.conn();
    conn.execute(
        "INSERT INTO todos (id, text, done) VALUES ('legacy', 'l', 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO todos (id, text, done, done_at) VALUES ('fresh', 'f', 1, 9)",
        [],
    )
    .unwrap();
    assert!(conn
        .execute(
            "INSERT INTO todos (id, text, done, done_at) VALUES ('bad', 'b', 0, 9)",
            []
        )
        .is_err());
    assert!(conn
        .execute("UPDATE todos SET done = 0 WHERE id = 'fresh'", [])
        .is_err());
    assert!(matches!(
        s.set_todo_done("nope", true, 1),
        Err(StoreError::TodoNotFound(_))
    ));
}

/// The schema's own guard is flat (old SQLite versions cannot parse a deep
/// one): it refuses a todo being its own parent and two todos being each
/// other's parent, and leaves longer cycles and the depth cap to the store.
#[test]
fn todos_trigger_refuses_mutual_parents_without_store() {
    let s = Store::open_in_memory().unwrap();
    let conn = s.conn();
    let refused = |sql: &str| {
        let err = conn.execute(sql, []).unwrap_err().to_string();
        assert!(
            err.contains("todo tree cycle") || err.contains("CHECK constraint"),
            "{sql}: {err}"
        );
    };
    conn.execute_batch(
        "INSERT INTO todos (id, text) VALUES ('a', 'a');
         INSERT INTO todos (id, text, parent_id) VALUES ('b', 'b', 'a');
         INSERT INTO todos (id, text, parent_id) VALUES ('c', 'c', 'b');",
    )
    .unwrap();

    // a -> b -> a is refused by the trigger, a todo as its own parent by the
    // CHECK on `parent_id`.
    let err = conn
        .execute("UPDATE todos SET parent_id = 'b' WHERE id = 'a'", [])
        .unwrap_err()
        .to_string();
    assert!(err.contains("todo tree cycle"), "{err}");
    refused("UPDATE todos SET parent_id = 'a' WHERE id = 'a'");
    refused("INSERT INTO todos (id, text, parent_id) VALUES ('self', 's', 'self')");
    // A legitimate move still works, and the refused ones changed nothing.
    conn.execute("UPDATE todos SET parent_id = 'a' WHERE id = 'c'", [])
        .unwrap();
    conn.execute("UPDATE todos SET parent_id = NULL WHERE id = 'c'", [])
        .unwrap();
    let parents: Vec<Option<String>> = conn
        .prepare("SELECT parent_id FROM todos ORDER BY position")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(parents, [None, Some("a".into()), None]);

    // The old triggers are gone, replaced by the flat ones.
    let triggers: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'trigger' AND name LIKE 'todos_%' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(
        !triggers.iter().any(|t| t.starts_with("todos_acyclic")),
        "{triggers:?}"
    );
    assert!(triggers.contains(&"todos_no_mutual_parents_insert".to_string()));
    assert!(triggers.contains(&"todos_no_mutual_parents_update".to_string()));

    // A longer cycle written around the store is not the trigger's business
    // (the store refuses it, see the cycle tests below): put c back under b,
    // so that c -> b -> a holds, then make a's parent c. The trigger accepts
    // the cycle a -> c -> b -> a.
    conn.execute("UPDATE todos SET parent_id = 'b' WHERE id = 'c'", [])
        .unwrap();
    conn.execute("UPDATE todos SET parent_id = 'c' WHERE id = 'a'", [])
        .unwrap();
    let parent_of = |id: &str| -> Option<String> {
        conn.query_row("SELECT parent_id FROM todos WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
    };
    assert_eq!(parent_of("a").as_deref(), Some("c"));
    assert_eq!(parent_of("b").as_deref(), Some("a"));
    assert_eq!(parent_of("c").as_deref(), Some("b"));
    conn.execute("UPDATE todos SET parent_id = NULL WHERE id = 'a'", [])
        .unwrap();
}

/// A cycle of three or more written outside the store (the schema's triggers
/// only refuse two-todo cycles) must not hang or exhaust memory: every read
/// and write returns, with a sane result or an error.
#[test]
fn todos_cycle_written_around_the_store_does_not_hang() {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        cycle_body();
        let _ = sender.send(());
    });
    receiver
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("an operation on a cyclic todo tree did not return");
}

fn cycle_body() {
    let mut s = Store::open_in_memory().unwrap();
    let outside = node(&mut s, "outside cyc", None);
    let a = node(&mut s, "cyc a", None);
    let b = node(&mut s, "cyc b", Some(&a));
    let c = node(&mut s, "cyc c", Some(&b));
    let tail = node(&mut s, "cyc tail", Some(&c));
    // c -> b -> a holds; make a's parent c: a -> c -> b -> a.
    s.conn()
        .execute("UPDATE todos SET parent_id = ?1 WHERE id = ?2", [&c, &a])
        .unwrap();

    // Reads: every todo is still listed, none twice.
    let groups = s.todo_groups(d("2026-10-16"), 600).unwrap();
    assert_eq!(groups.open_count, 5);
    let listed = s.tasks(TaskFilter::All).unwrap();
    assert_eq!(listed.len(), 5);
    let tree = s.todo_tree(&a).unwrap().unwrap();
    assert!(!tree.children.is_empty() || tree.todo.id == a);
    // Search walks the parents for the path of each hit.
    let hits = s.search("cyc", d("2026-10-16")).unwrap();
    assert_eq!(hits.len(), 5);
    for hit in &hits {
        if let diurna_store::SearchHit::Todo(hit) = hit {
            assert!(hit.path.len() <= 5, "{:?}", hit.path);
        }
    }

    // Writes: completing and reopening a node in the cycle, moving one, and
    // adding a child below one all return.
    s.set_todo_done(&b, true, 5_000).unwrap();
    assert!(todo(&s, &a).done && todo(&s, &c).done && todo(&s, &tail).done);
    assert!(!todo(&s, &outside).done);
    s.set_todo_done(&b, false, 6_000).unwrap();
    assert!(!todo(&s, &b).done);
    assert!(s.set_todo_parent(&outside, Some(&tail)).is_ok());
    // Moving a node onto one of its descendants in the cycle is a cycle.
    assert!(matches!(
        s.set_todo_parent(&b, Some(&tail)),
        Err(StoreError::TodoCycle(_) | StoreError::TodoTooDeep(_))
    ));
    s.add_task(&task("under the cycle", Some(&tail))).unwrap();
    s.add_task(&task("under b", Some(&b))).unwrap();
    assert_eq!(s.todo_groups(d("2026-10-16"), 600).unwrap().open_count, 7);
    s.undo().unwrap();
}

/// Undo replays inverse statements against the guard: restoring children
/// before their parent (a deleted subtree) and restoring an old parent after a
/// move both pass it.
#[test]
fn todos_guard_lets_undo_restore_trees() {
    let mut s = Store::open_in_memory().unwrap();
    let root = node(&mut s, "root", None);
    let mid = node(&mut s, "mid", Some(&root));
    node(&mut s, "leaf", Some(&mid));
    let other = node(&mut s, "other", None);
    let parents = |s: &Store| -> Vec<(String, Option<String>)> {
        s.conn()
            .prepare("SELECT text, (SELECT p.text FROM todos p WHERE p.id = t.parent_id) FROM todos t ORDER BY position")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let before = parents(&s);

    s.set_todo_parent(&mid, Some(&other)).unwrap();
    s.undo().unwrap().unwrap();
    assert_eq!(parents(&s), before);

    s.delete_todo(&root).unwrap();
    assert_eq!(parents(&s).len(), 1);
    s.undo().unwrap().unwrap();
    assert_eq!(parents(&s), before);

    // Children restored before their parent (deferred foreign keys): the
    // missing parent reads as NULL and passes the guard.
    let conn = s.conn();
    conn.execute_batch("PRAGMA defer_foreign_keys = ON; BEGIN;")
        .unwrap();
    conn.execute(
        "INSERT INTO todos (id, text, parent_id) VALUES ('kid', 'k', 'late')",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO todos (id, text, parent_id) VALUES ('late', 'l', NULL)",
        [],
    )
    .unwrap();
    conn.execute_batch("COMMIT;").unwrap();
    assert_eq!(parents(&s).len(), 6);
}

/// A plain todo (no due date, priority or estimate) under `parent`.
fn node(s: &mut Store, text: &str, parent: Option<&str>) -> String {
    s.add_task(&NewTask {
        fields: TaskFields::new(text),
        parent_id: parent.map(String::from),
        link: None,
    })
    .unwrap()
}

/// A todo with the given due date, priority and estimate under `parent`.
fn node_with(
    s: &mut Store,
    text: &str,
    parent: Option<&str>,
    (due, priority, estimate_min): (Option<&str>, Option<Priority>, Option<u32>),
) -> String {
    s.add_task(&NewTask {
        fields: TaskFields {
            text: text.into(),
            due: due.map(d),
            priority,
            estimate_min,
        },
        parent_id: parent.map(String::from),
        link: None,
    })
    .unwrap()
}

/// The tree node of `id`, which must exist.
fn tree(s: &Store, id: &str) -> TodoNode {
    s.todo_tree(id).unwrap().expect("todo exists")
}

/// A covering link to `item` on `date`, labelled with its block's title and
/// start; the blocks of these tests last two hours.
fn link(item: &str, date: &str, title: &str, start_min: i32) -> CoveringLink {
    CoveringLink {
        link: TodoLink {
            item_id: item.into(),
            date: d(date),
        },
        block_title: title.into(),
        block_start_min: start_min,
        block_end_min: start_min + 120,
    }
}

fn node_texts(nodes: &[TodoNode]) -> Vec<&str> {
    nodes.iter().map(|n| n.todo.text.as_str()).collect()
}

#[test]
fn todos_tree_any_depth_up_to_cap() {
    let mut s = Store::open_in_memory().unwrap();
    let mut ids = vec![node(&mut s, "level 1", None)];
    for level in 2..=32 {
        let parent = ids.last().cloned();
        ids.push(node(&mut s, &format!("level {level}"), parent.as_deref()));
    }
    // The tree reads back 32 levels deep.
    let mut at = tree(&s, &ids[0]);
    for level in 2..=32 {
        assert_eq!(at.children.len(), 1);
        at = at.children.remove(0);
        assert_eq!(at.todo.text, format!("level {level}"));
    }
    assert!(at.children.is_empty());

    // A 33rd level is refused by the store, before the trigger, and adds
    // nothing, not even an undo step.
    let steps = undo_step_count(&s);
    let err = s
        .add_task(&NewTask {
            fields: TaskFields::new("level 33"),
            parent_id: Some(ids[31].clone()),
            link: None,
        })
        .unwrap_err();
    assert!(matches!(err, StoreError::TodoTooDeep(_)), "{err:?}");
    assert_eq!(s.list_todos().unwrap().len(), 32);
    assert_eq!(undo_step_count(&s), steps);
    // Shallower parents still work, and the whole tree undoes step by step.
    node(&mut s, "sibling of 32", Some(&ids[30]));
    s.undo().unwrap().unwrap();
    assert_eq!(s.list_todos().unwrap().len(), 32);
}

#[test]
fn todos_move_refuses_cycle_and_too_deep() {
    let mut s = Store::open_in_memory().unwrap();
    let a = node(&mut s, "a", None);
    let b = node(&mut s, "b", Some(&a));
    let c = node(&mut s, "c", Some(&b));
    let before = s.list_todos().unwrap();
    let steps = undo_step_count(&s);

    // Under itself, a child or a grandchild.
    for parent in [&a, &b, &c] {
        let err = s.set_todo_parent(&a, Some(parent)).unwrap_err();
        assert!(matches!(err, StoreError::TodoCycle(_)), "{parent}: {err:?}");
    }
    assert!(matches!(
        s.set_todo_parent(&b, Some(&c)),
        Err(StoreError::TodoCycle(_))
    ));
    assert!(matches!(
        s.set_todo_parent("nope", Some(&a)),
        Err(StoreError::TodoNotFound(_))
    ));
    assert!(matches!(
        s.set_todo_parent(&a, Some("nope")),
        Err(StoreError::TodoNotFound(_))
    ));
    assert_eq!(s.list_todos().unwrap(), before);
    assert_eq!(undo_step_count(&s), steps);

    // Depth: a chain of 31 and a loose pair x > y (height 2).
    let mut chain = vec![node(&mut s, "n1", None)];
    for level in 2..=31 {
        let parent = chain.last().cloned();
        chain.push(node(&mut s, &format!("n{level}"), parent.as_deref()));
    }
    let x = node(&mut s, "x", None);
    let y = node(&mut s, "y", Some(&x));
    let steps = undo_step_count(&s);
    // x under n31 would put y on level 33.
    let err = s.set_todo_parent(&x, Some(&chain[30])).unwrap_err();
    assert!(matches!(err, StoreError::TodoTooDeep(_)), "{err:?}");
    assert_eq!(todo(&s, &x).parent_id, None);
    assert_eq!(undo_step_count(&s), steps);
    // x under n30 fits exactly (y on level 32), and so does y under n31.
    s.set_todo_parent(&x, Some(&chain[29])).unwrap();
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Move todo"));
    s.set_todo_parent(&y, Some(&chain[30])).unwrap();
    assert_eq!(tree(&s, &chain[0]).children.len(), 1);
    // The moved subtree keeps its children.
    s.set_todo_parent(&b, None).unwrap();
    assert_eq!(todo(&s, &b).parent_id, None);
    assert_eq!(tree(&s, &b).children[0].todo.id, c);
    // Moving where it already is does nothing, not even a step.
    let steps = undo_step_count(&s);
    s.set_todo_parent(&b, None).unwrap();
    assert_eq!(undo_step_count(&s), steps);

    // One step each: undo puts b back under a.
    s.undo().unwrap().unwrap();
    assert_eq!(todo(&s, &b).parent_id, Some(a.clone()));
}

#[test]
fn todos_move_open_todo_under_done_parent_reopens_it() {
    let mut s = Store::open_in_memory().unwrap();
    let done_root = node(&mut s, "done root", None);
    let done_child = node(&mut s, "done child", Some(&done_root));
    let open = node(&mut s, "open", None);
    s.set_todo_done(&done_root, true, 5_000).unwrap();
    let before = s.list_todos().unwrap();

    s.set_todo_parent(&open, Some(&done_child)).unwrap();
    assert!(!todo(&s, &done_child).done && !todo(&s, &done_root).done);
    assert_eq!(todo(&s, &done_root).done_at, None);
    s.undo().unwrap().unwrap();
    assert_eq!(s.list_todos().unwrap(), before);
    // A done todo can move under a done parent without reopening anything.
    s.set_todo_done(&open, true, 6_000).unwrap();
    s.set_todo_parent(&open, Some(&done_child)).unwrap();
    assert!(todo(&s, &done_root).done && todo(&s, &done_child).done);
}

#[test]
fn todos_complete_cascades_down_reopen_cascades_up() {
    let mut s = Store::open_in_memory().unwrap();
    let root = node(&mut s, "root", None);
    let a = node(&mut s, "a", Some(&root));
    let a1 = node(&mut s, "a1", Some(&a));
    let a2 = node(&mut s, "a2", Some(&a));
    let b = node(&mut s, "b", Some(&root));
    let state = |s: &Store, id: &str| {
        let t = todo(s, id);
        (t.done, t.done_at)
    };

    // Reopening a todo that is open changes nothing and leaves no step.
    let steps = undo_step_count(&s);
    s.set_todo_done(&a, false, 500).unwrap();
    assert_eq!(undo_step_count(&s), steps);
    assert!(matches!(
        s.set_todo_done("nope", false, 500),
        Err(StoreError::TodoNotFound(_))
    ));

    s.set_todo_done(&a1, true, 1_000).unwrap();
    let steps = undo_step_count(&s);
    // Completing a also completes a2, with the same time; a1 keeps its own.
    s.set_todo_done(&a, true, 2_000).unwrap();
    assert_eq!(undo_step_count(&s), steps + 1);
    assert_eq!(
        s.next_undo_label().unwrap().as_deref(),
        Some("Complete todo")
    );
    assert_eq!(state(&s, &a), (true, Some(2_000)));
    assert_eq!(state(&s, &a2), (true, Some(2_000)));
    assert_eq!(state(&s, &a1), (true, Some(1_000)));
    assert_eq!(state(&s, &root), (false, None));
    assert_eq!(state(&s, &b), (false, None));

    // Completing the last open child does not complete the parent.
    s.set_todo_done(&b, true, 3_000).unwrap();
    assert_eq!(state(&s, &root), (false, None));
    // Completing the root completes nothing that is already done.
    s.set_todo_done(&root, true, 4_000).unwrap();
    assert_eq!(state(&s, &root), (true, Some(4_000)));
    assert_eq!(state(&s, &b), (true, Some(3_000)));
    assert_eq!(state(&s, &a2), (true, Some(2_000)));

    // Reopening a2 reopens a and root (and clears their times) in one step;
    // siblings and their children stay done.
    let steps = undo_step_count(&s);
    s.set_todo_done(&a2, false, 5_000).unwrap();
    assert_eq!(undo_step_count(&s), steps + 1);
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Reopen todo"));
    for id in [&a2, &a, &root] {
        assert_eq!(state(&s, id), (false, None), "{id}");
    }
    assert_eq!(state(&s, &a1), (true, Some(1_000)));
    assert_eq!(state(&s, &b), (true, Some(3_000)));
    s.undo().unwrap().unwrap();
    assert_eq!(state(&s, &root), (true, Some(4_000)));
    assert_eq!(state(&s, &a2), (true, Some(2_000)));

    // toggle_todo follows the same rules.
    let steps = undo_step_count(&s);
    assert!(!s.toggle_todo(&a1, 6_000).unwrap());
    assert_eq!(state(&s, &root), (false, None));
    assert_eq!(state(&s, &a), (false, None));
    assert_eq!(state(&s, &a2), (true, Some(2_000)));
    assert!(s.toggle_todo(&root, 7_000).unwrap());
    assert_eq!(state(&s, &a1), (true, Some(7_000)));
    assert_eq!(state(&s, &a), (true, Some(7_000)));
    assert_eq!(state(&s, &a2), (true, Some(2_000)));
    assert_eq!(undo_step_count(&s), steps + 2);
    assert_eq!(
        s.next_undo_label().unwrap().as_deref(),
        Some("Complete todo")
    );
    s.undo().unwrap().unwrap();
    assert_eq!(state(&s, &a1), (false, None));
    assert!(matches!(
        s.toggle_todo("nope", 1),
        Err(StoreError::TodoNotFound(_))
    ));
}

#[test]
fn todos_delete_subtree_and_undo_restores() {
    let mut s = Store::open_in_memory().unwrap();
    let block = s.create_item(&block("Focus", "2026-10-12", 540)).unwrap();
    let keep = node(&mut s, "keep", None);
    let root = node_with(&mut s, "root", None, (Some("2026-10-20"), None, Some(120)));
    let a = node_with(
        &mut s,
        "a",
        Some(&root),
        (None, Some(Priority::High), Some(30)),
    );
    let a1 = node(&mut s, "a1", Some(&a));
    let b = s
        .add_task(&NewTask {
            fields: TaskFields::new("b"),
            parent_id: Some(root.clone()),
            link: Some((block.clone(), d("2026-10-12"))),
        })
        .unwrap();
    s.set_todo_done(&a1, true, 9_000).unwrap();
    let before = s.list_todos().unwrap();
    assert_eq!(before.len(), 5);
    let steps = undo_step_count(&s);

    // Deleting a middle node removes just its subtree.
    s.delete_todo(&a).unwrap();
    assert_eq!(all_texts(&s), ["keep", "root", "b"]);
    s.undo().unwrap().unwrap();
    assert_eq!(s.list_todos().unwrap(), before);

    s.delete_todo(&root).unwrap();
    assert_eq!(all_texts(&s), ["keep"]);
    assert_eq!(undo_step_count(&s), steps + 1);
    assert_eq!(s.next_undo_label().unwrap().as_deref(), Some("Delete todo"));
    for id in [&a, &a1, &b] {
        assert_eq!(s.get_todo(id).unwrap(), None);
    }
    s.undo().unwrap().unwrap();
    // The whole subtree is back with its fields, links, done state and order.
    assert_eq!(s.list_todos().unwrap(), before);
    assert_eq!(todo(&s, &a1).done_at, Some(9_000));
    assert_eq!(todo(&s, &b).parent_id, Some(root));
    assert!(todo(&s, &keep).parent_id.is_none());
}

#[test]
fn todos_effective_due_and_priority() {
    let mut s = Store::open_in_memory().unwrap();
    let root = node_with(
        &mut s,
        "root",
        None,
        (Some("2026-10-20"), Some(Priority::High), None),
    );
    let later = node_with(
        &mut s,
        "later",
        Some(&root),
        (Some("2026-10-25"), None, None),
    );
    let sooner = node_with(
        &mut s,
        "sooner",
        Some(&root),
        (Some("2026-10-18"), Some(Priority::Low), None),
    );
    let grandchild = node(&mut s, "grandchild", Some(&sooner));
    let great = node_with(
        &mut s,
        "great",
        Some(&grandchild),
        (None, Some(Priority::Normal), None),
    );
    let plain = node(&mut s, "plain", None);

    let t = tree(&s, &root);
    assert_eq!(t.effective_due, Some(d("2026-10-20")));
    assert_eq!(t.effective_priority, Priority::High);
    // A later own due date does not loosen the parent's; priority inherits.
    let n = &t.children[0];
    assert_eq!(n.todo.id, later);
    assert_eq!(n.effective_due, Some(d("2026-10-20")));
    assert_eq!(n.effective_priority, Priority::High);
    // An earlier one tightens it, and its own priority wins.
    let n = &t.children[1];
    assert_eq!(n.todo.id, sooner);
    assert_eq!(n.effective_due, Some(d("2026-10-18")));
    assert_eq!(n.effective_priority, Priority::Low);
    // Both flow down; an explicit normal is not "inherit".
    let g = &n.children[0];
    assert_eq!(g.todo.id, grandchild);
    assert_eq!(g.effective_due, Some(d("2026-10-18")));
    assert_eq!(g.effective_priority, Priority::Low);
    assert_eq!(g.children[0].todo.id, great);
    assert_eq!(g.children[0].effective_priority, Priority::Normal);
    // A root with nothing is due never and normal.
    let p = tree(&s, &plain);
    assert_eq!(
        (p.effective_due, p.effective_priority),
        (None, Priority::Normal)
    );
    // A subtree read on its own still sees what it inherits.
    assert_eq!(tree(&s, &grandchild).effective_due, Some(d("2026-10-18")));
    assert_eq!(tree(&s, &grandchild).effective_priority, Priority::Low);
    // The flat view has the same values.
    let flat = s.tasks(TaskFilter::All).unwrap();
    let flat_great = flat.iter().find(|n| n.todo.id == great).unwrap();
    assert_eq!(flat_great.effective_due, Some(d("2026-10-18")));
}

#[test]
fn todos_parts_sum_and_unestimated() {
    let mut s = Store::open_in_memory().unwrap();
    let est = |m: u32| (None, None, Some(m));
    let root = node_with(&mut s, "root", None, est(180));
    let a = node_with(&mut s, "a", Some(&root), est(30));
    let b = node(&mut s, "b", Some(&root));
    let c = node_with(&mut s, "c", Some(&root), est(999));
    let c1 = node_with(&mut s, "c1", Some(&c), est(45));
    node_with(&mut s, "c2", Some(&c), est(60));
    let c3 = node_with(&mut s, "c3", Some(&c), est(100));
    let d1 = node(&mut s, "d", Some(&root));
    node(&mut s, "d1", Some(&d1));
    s.set_todo_done(&c3, true, 1).unwrap();

    let t = tree(&s, &root);
    // Open leaves: a 30, c1 45, c2 60 (c3 is done); b and d1 have no estimate.
    assert_eq!(t.parts_min, Some(135));
    assert_eq!(t.unestimated_parts, 2);
    // The stored guess is untouched.
    assert_eq!(t.todo.estimate_min, Some(180));
    let c_node = &t.children[2];
    assert_eq!(c_node.todo.id, c);
    assert_eq!((c_node.parts_min, c_node.unestimated_parts), (Some(105), 0));
    // A leaf has no parts.
    let a_node = &t.children[0];
    assert_eq!(a_node.todo.id, a);
    assert_eq!((a_node.parts_min, a_node.unestimated_parts), (None, 0));
    let b_node = &t.children[1];
    assert_eq!(b_node.todo.id, b);
    assert_eq!((b_node.parts_min, b_node.unestimated_parts), (None, 0));
    // A parent whose parts have no estimate: no sum, but they are counted.
    let d_node = &t.children[3];
    assert_eq!((d_node.parts_min, d_node.unestimated_parts), (None, 1));

    // Finishing parts changes the sum; a parent with only done children is a
    // leaf again.
    s.set_todo_done(&c1, true, 2).unwrap();
    assert_eq!(tree(&s, &root).parts_min, Some(90));
    s.set_todo_done(&c, true, 3).unwrap();
    let t = tree(&s, &root);
    assert_eq!((t.parts_min, t.unestimated_parts), (Some(30), 2));
    assert_eq!(t.children[2].parts_min, None);
}

#[test]
fn todos_link_refuses_node_with_open_children() {
    let mut s = Store::open_in_memory().unwrap();
    let day = d("2026-10-12");
    let b = s.create_item(&block("Focus", "2026-10-12", 540)).unwrap();
    let parent = node(&mut s, "parent", None);
    let child = node(&mut s, "child", Some(&parent));
    let steps = undo_step_count(&s);

    let err = s.link_todo(&parent, &b, day).unwrap_err();
    assert!(matches!(err, StoreError::HasOpenChildren(_)), "{err:?}");
    assert_eq!(link_of(&s, &parent), None);
    assert_eq!(undo_step_count(&s), steps);
    // Its child, a leaf, can be linked.
    s.link_todo(&child, &b, day).unwrap();
    assert_eq!(link_of(&s, &child), Some((b.clone(), "2026-10-12".into())));
    // With the child done the parent has no open child any more.
    s.set_todo_done(&child, true, 1).unwrap();
    s.link_todo(&parent, &b, day).unwrap();

    // An existing link stays when open children come later, and links of
    // other nodes can still change.
    let linked = node(&mut s, "linked", None);
    s.link_todo(&linked, &b, day).unwrap();
    let sub = node(&mut s, "sub", Some(&linked));
    assert_eq!(link_of(&s, &linked), Some((b.clone(), "2026-10-12".into())));
    s.link_todo(&sub, &b, day).unwrap();
    assert!(matches!(
        s.link_todo(&linked, &b, day),
        Err(StoreError::HasOpenChildren(_))
    ));
    // Unlinking is always allowed.
    s.unlink_todo(&linked).unwrap();

    // A new todo can be created linked, under a parent too.
    let new = s
        .add_task(&NewTask {
            fields: TaskFields::new("new"),
            parent_id: Some(linked.clone()),
            link: Some((b.clone(), day)),
        })
        .unwrap();
    assert!(todo(&s, &new).link.is_some());
    // Unknown todo is still "not found".
    assert!(matches!(
        s.link_todo("nope", &b, day),
        Err(StoreError::TodoNotFound(_))
    ));
}

#[test]
fn todos_link_covers_subtree() {
    let mut s = Store::open_in_memory().unwrap();
    let x = s.create_item(&block("X", "2026-10-12", 540)).unwrap();
    let y = s.create_item(&block("Y", "2026-10-13", 540)).unwrap();
    let root = node(&mut s, "root", None);
    let a = node(&mut s, "a", Some(&root));
    let a1 = node(&mut s, "a1", Some(&a));
    let b = node(&mut s, "b", Some(&root));
    let b1 = node(&mut s, "b1", Some(&b));
    let other = node(&mut s, "other", None);
    // Only leaves can be linked once they have children, so `root` stays
    // unlinked and two of its leaves are linked.
    s.link_todo(&a1, &y, d("2026-10-13")).unwrap();
    s.link_todo(&b1, &y, d("2026-10-13")).unwrap();
    // A linked root covers the todos added below it.
    let solo = s.add_todo_to_block("solo", &x, d("2026-10-12")).unwrap();
    let under = node(&mut s, "under", Some(&solo));

    let t = tree(&s, &solo);
    assert_eq!(t.covered_by, Some(link(&x, "2026-10-12", "X", 540)));
    assert_eq!(t.children[0].todo.id, under);
    assert_eq!(
        t.children[0].covered_by,
        Some(link(&x, "2026-10-12", "X", 540))
    );
    assert_eq!(tree(&s, &other).covered_by, None);
    assert_eq!(tree(&s, &root).covered_by, None);
    assert_eq!(tree(&s, &a).covered_by, None);
    assert_eq!(
        tree(&s, &a1).covered_by,
        Some(link(&y, "2026-10-13", "Y", 540))
    );

    // Links of covered nodes: a grandchild with its own link wins for itself,
    // its sibling stays covered by the top.
    let deep = node(&mut s, "deep", Some(&under));
    let deep_sibling = node(&mut s, "deep sibling", Some(&under));
    s.link_todo(&deep, &y, d("2026-10-13")).unwrap();
    let t = tree(&s, &solo);
    let under_node = &t.children[0];
    assert_eq!(
        under_node.covered_by,
        Some(link(&x, "2026-10-12", "X", 540))
    );
    assert_eq!(under_node.children[0].todo.id, deep);
    assert_eq!(
        under_node.children[0].covered_by,
        Some(link(&y, "2026-10-13", "Y", 540))
    );
    assert_eq!(under_node.children[1].todo.id, deep_sibling);
    assert_eq!(
        under_node.children[1].covered_by,
        Some(link(&x, "2026-10-12", "X", 540))
    );
    // The flat view reports the same, and b1's own link beats b's nothing.
    let flat = s.tasks(TaskFilter::All).unwrap();
    let covered = |id: &str| {
        flat.iter()
            .find(|n| n.todo.id == id)
            .unwrap()
            .covered_by
            .clone()
    };
    assert_eq!(
        covered(&deep_sibling),
        Some(link(&x, "2026-10-12", "X", 540))
    );
    assert_eq!(covered(&b1), Some(link(&y, "2026-10-13", "Y", 540)));
    assert_eq!(covered(&b), None);
}

#[test]
fn todos_groups_place_trees() {
    let mut s = Store::open_in_memory().unwrap();
    let past = s.create_item(&block("Past", "2026-10-10", 480)).unwrap();
    let today = s.create_item(&block("Today", "2026-10-11", 540)).unwrap();
    let future = s.create_item(&block("Future", "2026-10-12", 600)).unwrap();
    let link_to =
        |s: &mut Store, id: &str, item: &str, date: &str| s.link_todo(id, item, d(date)).unwrap();

    // Carried over: a child linked to a past day.
    let c1 = node(&mut s, "carried by child", None);
    let c1k = node(&mut s, "c1 kid", Some(&c1));
    link_to(&mut s, &c1k, &past, "2026-10-10");
    // Not carried over: its own link is past, but its only part is linked
    // ahead, so it is scheduled by that part's day.
    let c2 = s
        .add_todo_to_block("refilled parent", &past, d("2026-10-10"))
        .unwrap();
    let c2k = node(&mut s, "c2 kid", Some(&c2));
    link_to(&mut s, &c2k, &future, "2026-10-12");
    // Scheduled, earlier link first although created later: a covering link
    // on today's block ...
    let sch_future = s
        .add_todo_to_block("sched future", &future, d("2026-10-12"))
        .unwrap();
    node(&mut s, "sf kid", Some(&sch_future));
    let sch_today = s
        .add_todo_to_block("sched today", &today, d("2026-10-11"))
        .unwrap();
    node(&mut s, "st kid", Some(&sch_today));
    // ... and a tree whose leaves are all linked ahead one by one.
    let sch_leaves = node(&mut s, "sched leaves", None);
    let sl1 = node(&mut s, "sl1", Some(&sch_leaves));
    let sl2 = node(&mut s, "sl2", Some(&sch_leaves));
    link_to(&mut s, &sl1, &future, "2026-10-12");
    link_to(&mut s, &sl2, &future, "2026-10-12");
    // A done leaf next to a scheduled one does not matter.
    let sl3 = node(&mut s, "sl3", Some(&sch_leaves));
    s.set_todo_done(&sl3, true, 1).unwrap();
    // A tree with one linked and one free leaf is still inbox.
    let mixed = node(&mut s, "mixed", None);
    let m1 = node(&mut s, "m1", Some(&mixed));
    node(&mut s, "m2", Some(&mixed));
    link_to(&mut s, &m1, &future, "2026-10-12");

    // Inbox trees in fill order.
    node(&mut s, "i plain", None);
    node_with(&mut s, "i due 20th", None, (Some("2026-10-20"), None, None));
    node_with(
        &mut s,
        "i due 15th low",
        None,
        (Some("2026-10-15"), Some(Priority::Low), None),
    );
    node_with(
        &mut s,
        "i overdue normal",
        None,
        (Some("2026-10-01"), None, None),
    );
    node_with(
        &mut s,
        "i overdue high",
        None,
        (Some("2026-10-05"), Some(Priority::High), None),
    );
    let multi = node(&mut s, "i multi", None);
    node(&mut s, "slow", Some(&multi));
    node_with(
        &mut s,
        "urgent",
        Some(&multi),
        (Some("2026-10-13"), None, None),
    );
    node_with(&mut s, "i high", None, (None, Some(Priority::High), None));
    let high_parent = node_with(
        &mut s,
        "i high parent",
        None,
        (None, Some(Priority::High), None),
    );
    node(&mut s, "inherits high", Some(&high_parent));
    // Done root: neither open group.
    let done_root = node(&mut s, "done tree", None);
    node(&mut s, "done kid", Some(&done_root));
    s.set_todo_done(&done_root, true, 5).unwrap();

    let g = s.todo_groups(d("2026-10-11"), 0).unwrap();
    assert_eq!(node_texts(&g.carried_trees), ["carried by child"]);
    assert_eq!(
        node_texts(&g.inbox_trees),
        [
            "i overdue high",
            "i overdue normal",
            "i multi",
            "i due 15th low",
            "i due 20th",
            "i high",
            "i high parent",
            "mixed",
            "i plain",
        ]
    );
    assert_eq!(
        node_texts(&g.scheduled_trees),
        [
            "sched today",
            "refilled parent",
            "sched future",
            "sched leaves"
        ]
    );
    assert_eq!(g.carried_trees[0].children[0].todo.id, c1k);
    // Done roots count with their subtree and are not in the open trees.
    assert_eq!(g.done_count, 2);
    assert_eq!(node_texts(&g.done_recent_trees), ["done tree"]);
    assert_eq!(g.done_recent_trees[0].children.len(), 1);
    // The open count covers every open todo at any depth.
    let open = s.tasks(TaskFilter::Open).unwrap().len();
    assert_eq!(g.open_count, open);

    // Tomorrow, today's block is past: its tree is carried over now.
    let g = s.todo_groups(d("2026-10-12"), 0).unwrap();
    assert!(node_texts(&g.carried_trees).contains(&"sched today"));
    assert!(!node_texts(&g.scheduled_trees).contains(&"sched today"));
    // Long before, nothing is carried.
    let g = s.todo_groups(d("2026-01-01"), 0).unwrap();
    assert!(g.carried_trees.is_empty());
}

#[test]
fn todos_tasks_filter_unscheduled_and_leaves() {
    let mut s = Store::open_in_memory().unwrap();
    let past = s.create_item(&block("Past", "2026-10-10", 480)).unwrap();
    let future = s.create_item(&block("Future", "2026-10-12", 600)).unwrap();
    let today = d("2026-10-11");

    node(&mut s, "free", None);
    let carried = s
        .add_todo_to_block("carried", &past, d("2026-10-10"))
        .unwrap();
    let linked = s
        .add_todo_to_block("linked", &future, d("2026-10-12"))
        .unwrap();
    node(&mut s, "covered", Some(&linked));
    let parent = node(&mut s, "parent", None);
    node(&mut s, "open kid", Some(&parent));
    let done_kid = node(&mut s, "done kid", Some(&parent));
    s.set_todo_done(&done_kid, true, 1).unwrap();
    let done = node(&mut s, "done", None);
    s.set_todo_done(&done, true, 1).unwrap();

    let names = |filter| {
        s.tasks(filter)
            .unwrap()
            .into_iter()
            .map(|n| n.todo.text)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(TaskFilter::All).len(), 8);
    assert_eq!(
        names(TaskFilter::Open),
        ["free", "carried", "linked", "covered", "parent", "open kid"]
    );
    // Not covered by a link to today or later: parents count, linked and
    // covered nodes do not, a carried one does.
    assert_eq!(
        names(TaskFilter::Unscheduled { today, now: 0 }),
        ["free", "carried", "parent", "open kid"]
    );
    // Before its day the past block is still ahead.
    assert!(!names(TaskFilter::Unscheduled {
        today: d("2026-10-10"),
        now: 0
    })
    .contains(&"carried".to_string()));
    // A block that ended earlier today no longer covers either: "carried"
    // is linked to a block on the 10th that ends at 10:00.
    let on_the_10th = |now| {
        names(TaskFilter::Unscheduled {
            today: d("2026-10-10"),
            now,
        })
        .contains(&"carried".to_string())
    };
    assert!(!on_the_10th(599));
    assert!(on_the_10th(600));
    // Open nodes without open children.
    assert_eq!(
        names(TaskFilter::Leaves),
        ["free", "carried", "covered", "open kid"]
    );
    // Flat nodes carry the derived values but no children.
    let flat = s.tasks(TaskFilter::Leaves).unwrap();
    assert!(flat.iter().all(|n| n.children.is_empty()));
    let covered = flat.iter().find(|n| n.todo.text == "covered").unwrap();
    assert_eq!(
        covered.covered_by,
        Some(link(&future, "2026-10-12", "Future", 600))
    );
    assert!(flat.iter().any(|n| n.todo.id == carried));
}

#[test]
fn todos_clear_done_removes_done_root_trees_only() {
    let mut s = Store::open_in_memory().unwrap();
    let r1 = node(&mut s, "done tree", None);
    node(&mut s, "d1", Some(&r1));
    let r1b = node(&mut s, "d2", Some(&r1));
    node(&mut s, "d3", Some(&r1b));
    let r2 = node(&mut s, "open root", None);
    let r2a = node(&mut s, "done under open", Some(&r2));
    node(&mut s, "still open", Some(&r2));
    let r3 = node(&mut s, "done leaf", None);
    s.set_todo_done(&r1, true, 1_000).unwrap();
    s.set_todo_done(&r2a, true, 1_000).unwrap();
    s.set_todo_done(&r3, true, 1_000).unwrap();
    let before = s.list_todos().unwrap();

    let g = s.todo_groups(d("2026-10-11"), 0).unwrap();
    // The Done list counts what Clear removes: both done root trees.
    assert_eq!(g.done_count, 5);
    let steps = undo_step_count(&s);
    // Two done roots, with four and one rows; the count includes cascaded rows.
    assert_eq!(s.clear_done_todos().unwrap(), 5);
    assert_eq!(undo_step_count(&s), steps + 1);
    assert_eq!(
        all_texts(&s),
        ["open root", "done under open", "still open"]
    );
    assert!(todo(&s, &r2a).done);
    assert_eq!(s.clear_done_todos().unwrap(), 0);
    s.undo().unwrap().unwrap();
    assert_eq!(s.list_todos().unwrap(), before);

    // Once the whole tree is done it goes too.
    s.clear_done_todos().unwrap();
    s.set_todo_done(&r2, true, 2_000).unwrap();
    assert_eq!(s.clear_done_todos().unwrap(), 3);
    assert!(s.list_todos().unwrap().is_empty());
}
