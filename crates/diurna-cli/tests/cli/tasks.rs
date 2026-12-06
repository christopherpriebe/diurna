//! Todos from the command line.

use crate::common::{diurna, folder, short, todo_id, undo_step_of};

#[test]
fn task_add_then_task_list_shows_due_priority_and_estimate() {
    let dir = folder();

    let added = diurna(
        dir.path(),
        &[
            "task",
            "add",
            "Write report due 2026-12-04 !high 1h30",
            "--json",
        ],
    )
    .ok();
    assert!(added.json()["id"].is_string());
    assert!(undo_step_of(&added.json()) > 0);

    let listed = diurna(dir.path(), &["task", "list", "--json"]).ok().json();
    let todos = listed["todos"].as_array().expect("a todos array");
    assert_eq!(todos.len(), 1);
    assert_eq!(todos[0]["text"], "Write report");
    assert_eq!(todos[0]["due"], "2026-12-04");
    assert_eq!(todos[0]["priority"], "high");
    assert_eq!(todos[0]["estimate_min"], 90);

    let human = diurna(dir.path(), &["task", "list"]).ok();
    assert!(
        human.stdout.contains("[ ] Write report"),
        "{}",
        human.stdout
    );
    assert!(human.stdout.contains("due Fri, Dec 4"), "{}", human.stdout);
    assert!(human.stdout.contains("!high"), "{}", human.stdout);
    assert!(human.stdout.contains("1h 30m"), "{}", human.stdout);
}

#[test]
fn task_add_joins_unquoted_words_and_says_what_it_added() {
    let dir = folder();

    let added = diurna(dir.path(), &["task", "add", "Buy", "milk", "!low"]).ok();

    assert!(
        added.stdout.starts_with("Added todo: Buy milk"),
        "{}",
        added.stdout
    );
    let listed = diurna(dir.path(), &["task", "list"]).ok();
    assert!(listed.stdout.contains("[ ] Buy milk"), "{}", listed.stdout);
}

#[test]
fn task_list_with_no_todos_says_so() {
    let dir = folder();
    let added = diurna(dir.path(), &["task", "add", "Only one", "--json"]).ok();
    let step = undo_step_of(&added.json()).to_string();
    diurna(dir.path(), &["undo", &step]).ok();

    let listed = diurna(dir.path(), &["task", "list"]).ok();

    assert_eq!(listed.stdout.trim(), "No open todos.");
}

#[test]
fn task_list_hides_done_todos_until_all_and_nests_children() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();

    // A child and a done todo are made through the store: the command line
    // has no way to complete or nest yet.
    {
        let mut store =
            diurna_store::Store::open(dir.path().join("diurna.sqlite")).expect("the database");
        let parent = store.list_todos().expect("todos")[0].id.clone();
        store
            .add_task(&diurna_store::NewTask {
                fields: diurna_store::TaskFields::new("Outline"),
                parent_id: Some(parent),
                link: None,
            })
            .expect("a child");
        let milk = store.add_todo("Buy milk").expect("a todo");
        store.set_todo_done(&milk, true, 1_000).expect("done");
    }

    // Each line ends with the short id of its todo, in one column.
    let report = short(&todo_id(dir.path(), "Write report"));
    let outline = short(&todo_id(dir.path(), "Outline"));
    let open = diurna(dir.path(), &["task", "list"]).ok();
    assert_eq!(
        open.stdout.lines().collect::<Vec<_>>(),
        [
            format!("[ ] Write report  {report}"),
            format!("  [ ] Outline     {outline}")
        ],
        "{}",
        open.stdout
    );
    let all = diurna(dir.path(), &["task", "list", "--all"]).ok();
    assert!(all.stdout.contains("[x] Buy milk"), "{}", all.stdout);
}
