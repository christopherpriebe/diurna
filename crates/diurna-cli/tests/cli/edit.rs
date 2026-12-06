//! `task edit` and `task delete` (D108).

use std::path::Path;

use crate::common::{
    diurna, error_of, fingerprint, folder, release, rename_id, short, todo_id, undo_step_of,
};
use crate::manage::two_todos_with_alike_ids;
use diurna_api::data_dir::lock_data_dir;

/// The todo with this text, as `task list --all --json` shows it.
#[track_caller]
fn todo(dir: &Path, text: &str) -> serde_json::Value {
    let listed = diurna(dir, &["task", "list", "--all", "--json"])
        .ok()
        .json();
    listed["todos"]
        .as_array()
        .and_then(|todos| todos.iter().find(|t| t["text"] == text))
        .cloned()
        .unwrap_or_else(|| panic!("no todo {text:?} in {listed}"))
}

/// A folder with "Write report due 2026-12-04 !high 1h30" in it, and the
/// short id of that todo.
fn folder_with_a_full_todo() -> (tempfile::TempDir, String) {
    let dir = folder();
    diurna(
        dir.path(),
        &["task", "add", "Write report due 2026-12-04 !high 1h30"],
    )
    .ok();
    let id = short(&todo_id(dir.path(), "Write report"));
    (dir, id)
}

/// Adds a part under the todo `parent` (a full id) through the store.
fn add_part(dir: &Path, parent: &str, text: &str) {
    let mut store = diurna_store::Store::open(dir.join("diurna.sqlite")).expect("the database");
    store
        .add_task(&diurna_store::NewTask {
            fields: diurna_store::TaskFields::new(text),
            parent_id: Some(parent.to_owned()),
            link: None,
        })
        .expect("a part");
}

// --- task edit

#[test]
fn edit_with_only_text_keeps_the_due_date_priority_and_estimate() {
    let (dir, id) = folder_with_a_full_todo();

    diurna(dir.path(), &["task", "edit", &id, "Write the", "report"]).ok();

    let edited = todo(dir.path(), "Write the report");
    assert_eq!(edited["due"], "2026-12-04", "{edited}");
    assert_eq!(edited["priority"], "high", "{edited}");
    assert_eq!(edited["estimate_min"], 90, "{edited}");
}

#[test]
fn edit_states_only_the_fields_the_line_names() {
    for (line, due, priority, estimate) in [
        ("Write report due 2026-12-11", "2026-12-11", "high", 90),
        ("Write report !low", "2026-12-04", "low", 90),
        ("Write report 2h", "2026-12-04", "high", 120),
    ] {
        let (dir, id) = folder_with_a_full_todo();

        diurna(dir.path(), &["task", "edit", &id, line]).ok();

        let edited = todo(dir.path(), "Write report");
        assert_eq!(edited["due"], due, "{line}: {edited}");
        assert_eq!(edited["priority"], priority, "{line}: {edited}");
        assert_eq!(edited["estimate_min"], estimate, "{line}: {edited}");
    }
}

#[test]
fn edit_prints_the_todo_as_task_list_does_and_json_carries_the_todo_and_step() {
    let (dir, id) = folder_with_a_full_todo();

    let human = diurna(
        dir.path(),
        &["task", "edit", &id, "Write the report due 2026-12-11"],
    )
    .ok();
    assert_eq!(
        human.stdout,
        "Edited: Write the report  due Fri, Dec 11  !high  1h 30m\n"
    );

    let json = diurna(
        dir.path(),
        &["task", "edit", &id, "Write it !low", "--json"],
    )
    .ok()
    .json();
    assert_eq!(json["todo"]["text"], "Write it");
    assert_eq!(json["todo"]["due"], "2026-12-11");
    assert_eq!(json["todo"]["priority"], "low");
    assert_eq!(json["todo"]["id"], todo(dir.path(), "Write it")["id"]);
    assert_eq!(json["changed"], true);
    assert!(json["undo_step"].is_i64(), "{json}");
}

#[test]
fn edit_is_one_undo_step_that_restores_every_field() {
    let (dir, id) = folder_with_a_full_todo();
    let before = todo(dir.path(), "Write report");

    let edited = diurna(
        dir.path(),
        &[
            "task",
            "edit",
            &id,
            "Write the report due 2026-12-11 !low 2h",
            "--json",
        ],
    )
    .ok()
    .json();
    let changed = todo(dir.path(), "Write the report");
    assert_eq!(changed["due"], "2026-12-11");
    assert_eq!(changed["priority"], "low");
    assert_eq!(changed["estimate_min"], 120);

    let undone = diurna(dir.path(), &["undo", &undo_step_of(&edited).to_string()]).ok();

    assert_eq!(undone.stdout, "Undid: Edit todo\n");
    assert_eq!(todo(dir.path(), "Write report"), before);
}

#[test]
fn edit_flags_clear_a_field() {
    for (flag, field) in [
        ("--no-due", "due"),
        ("--no-priority", "priority"),
        ("--no-estimate", "estimate_min"),
    ] {
        let (dir, id) = folder_with_a_full_todo();
        let before = todo(dir.path(), "Write report");

        diurna(dir.path(), &["task", "edit", &id, "Write report", flag]).ok();

        let edited = todo(dir.path(), "Write report");
        for key in ["due", "priority", "estimate_min"] {
            if key == field {
                assert!(edited[key].is_null(), "{flag}: {edited}");
            } else {
                assert_eq!(edited[key], before[key], "{flag}: {key}");
            }
        }
    }
}

#[test]
fn edit_flag_against_a_field_in_the_line_is_a_usage_mistake_and_changes_nothing() {
    let (dir, id) = folder_with_a_full_todo();
    let before = fingerprint(dir.path());

    for (args, expect) in [
        (
            &[
                "task",
                "edit",
                &id,
                "Write report due 2026-12-11",
                "--no-due",
            ][..],
            "--no-due",
        ),
        (
            &["task", "edit", &id, "Write report !low", "--no-priority"],
            "--no-priority",
        ),
        (
            &["task", "edit", &id, "Write report 2h", "--no-estimate"],
            "--no-estimate",
        ),
    ] {
        let run = diurna(dir.path(), args).expect_code(2);
        assert!(
            run.stderr.contains(expect) && run.stderr.contains("contradicts"),
            "{args:?}: {}",
            run.stderr
        );
    }
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn edit_that_changes_nothing_says_so_and_records_no_step() {
    let (dir, id) = folder_with_a_full_todo();

    let same = diurna(
        dir.path(),
        &["task", "edit", &id, "Write report !high", "--json"],
    )
    .ok()
    .json();

    assert_eq!(same["changed"], false, "{same}");
    assert!(same["undo_step"].is_null(), "{same}");
    let human = diurna(dir.path(), &["task", "edit", &id, "Write report"]).ok();
    assert_eq!(
        human.stdout,
        "Unchanged: Write report  due Fri, Dec 4  !high  1h 30m\n"
    );
}

#[test]
fn edit_with_no_text_left_is_invalid_and_changes_nothing() {
    let (dir, id) = folder_with_a_full_todo();
    let before = todo(dir.path(), "Write report");

    let run = diurna(
        dir.path(),
        &["task", "edit", &id, "due 2026-12-11", "--json"],
    )
    .expect_code(1);

    assert_eq!(error_of(&run)["code"], "invalid", "{run:#?}");
    assert_eq!(todo(dir.path(), "Write report"), before);
}

#[test]
fn edit_warns_about_words_it_could_not_use() {
    let (dir, id) = folder_with_a_full_todo();

    let run = diurna(dir.path(), &["task", "edit", &id, "Write report due 13/45"]).ok();

    assert!(run.stderr.contains("warning: "), "{run:#?}");
    assert!(run.stdout.starts_with("Edited: Write report due 13/45"));
}

#[test]
fn edit_json_carries_the_warnings() {
    let (dir, id) = folder_with_a_full_todo();

    let run = diurna(
        dir.path(),
        &["task", "edit", &id, "Write report due 13/45", "--json"],
    )
    .ok();

    assert!(run.stderr.is_empty(), "{run:#?}");
    let json = run.json();
    assert_eq!(json["warnings"].as_array().map(Vec::len), Some(1), "{json}");
    let clean = diurna(dir.path(), &["task", "edit", &id, "Write more", "--json"])
        .ok()
        .json();
    assert_eq!(clean["warnings"], serde_json::json!([]));
}

#[test]
fn edit_ids_follow_the_prefix_rules() {
    let dir = folder();
    let (report, _) = two_todos_with_alike_ids(dir.path());

    let ambiguous = diurna(dir.path(), &["task", "edit", "abcd", "Else", "--json"]).expect_code(1);
    let error = error_of(&ambiguous);
    assert_eq!(error["code"], "invalid");
    let message = error["message"].as_str().expect("message");
    for expected in ["abcd1111", "Write report", "abcd2222", "Buy milk"] {
        assert!(message.contains(expected), "{message}");
    }
    let unknown =
        diurna(dir.path(), &["task", "edit", "ffffffff", "Else", "--json"]).expect_code(1);
    assert_eq!(error_of(&unknown)["code"], "not_found");
    let short = diurna(dir.path(), &["task", "edit", "abc", "Else", "--json"]).expect_code(1);
    assert_eq!(error_of(&short)["code"], "invalid");
    assert!(error_of(&short)["message"]
        .as_str()
        .expect("message")
        .contains("at least 4"));

    // Nothing changed, and a longer prefix settles it.
    let listed = diurna(dir.path(), &["task", "list"]).ok();
    assert!(!listed.stdout.contains("Else"), "{}", listed.stdout);
    diurna(dir.path(), &["task", "edit", "abcd1", "Write the report"]).ok();
    assert_eq!(todo(dir.path(), "Write the report")["id"], report.as_str());
}

// --- task delete

#[test]
fn delete_a_todo_with_its_parts_says_how_many_and_undo_restores_them() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    diurna(dir.path(), &["task", "add", "Buy milk"]).ok();
    let report = todo_id(dir.path(), "Write report");
    add_part(dir.path(), &report, "Outline");
    add_part(dir.path(), &report, "Draft");
    add_part(dir.path(), &todo_id(dir.path(), "Outline"), "Headings");
    let before = diurna(dir.path(), &["task", "list", "--all"]).ok().stdout;

    let gone = diurna(dir.path(), &["task", "delete", &short(&report), "--json"])
        .ok()
        .json();

    assert_eq!(gone["id"], report.as_str());
    assert_eq!(gone["text"], "Write report");
    assert_eq!(gone["parts"], 3);
    let left = diurna(dir.path(), &["task", "list", "--all"]).ok();
    assert!(left.stdout.starts_with("[ ] Buy milk"), "{}", left.stdout);
    assert_eq!(left.stdout.lines().count(), 1, "{}", left.stdout);

    diurna(dir.path(), &["undo", &undo_step_of(&gone).to_string()]).ok();
    assert_eq!(
        diurna(dir.path(), &["task", "list", "--all"]).ok().stdout,
        before
    );
}

#[test]
fn delete_prints_the_text_and_the_count_of_parts() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    diurna(dir.path(), &["task", "add", "Buy milk"]).ok();
    diurna(dir.path(), &["task", "add", "Call Ann"]).ok();
    let report = todo_id(dir.path(), "Write report");
    add_part(dir.path(), &report, "Outline");
    add_part(dir.path(), &report, "Draft");
    let milk = todo_id(dir.path(), "Buy milk");
    add_part(dir.path(), &milk, "Oat");

    let two = diurna(dir.path(), &["task", "delete", &short(&report)]).ok();
    let one = diurna(dir.path(), &["task", "delete", &short(&milk)]).ok();
    let none = diurna(
        dir.path(),
        &["task", "delete", &short(&todo_id(dir.path(), "Call Ann"))],
    )
    .ok();

    assert_eq!(two.stdout, "Deleted todo: Write report (and 2 parts)\n");
    assert_eq!(one.stdout, "Deleted todo: Buy milk (and 1 part)\n");
    assert_eq!(none.stdout, "Deleted todo: Call Ann\n");
}

#[test]
fn delete_of_a_part_leaves_its_parent() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    add_part(dir.path(), &todo_id(dir.path(), "Write report"), "Outline");
    let outline = todo_id(dir.path(), "Outline");

    let gone = diurna(dir.path(), &["task", "delete", &short(&outline), "--json"])
        .ok()
        .json();

    assert_eq!(gone["parts"], 0);
    let left = diurna(dir.path(), &["task", "list", "--all"]).ok();
    assert!(left.stdout.contains("Write report"), "{}", left.stdout);
    assert!(!left.stdout.contains("Outline"), "{}", left.stdout);
    diurna(dir.path(), &["undo", &undo_step_of(&gone).to_string()]).ok();
    assert!(diurna(dir.path(), &["task", "list"])
        .ok()
        .stdout
        .contains("Outline"));
}

#[test]
fn delete_ids_follow_the_prefix_rules_and_change_nothing_when_refused() {
    let dir = folder();
    two_todos_with_alike_ids(dir.path());
    let before = fingerprint(dir.path());

    let ambiguous = diurna(dir.path(), &["task", "delete", "abcd", "--json"]).expect_code(1);
    assert_eq!(error_of(&ambiguous)["code"], "invalid");
    let message = error_of(&ambiguous)["message"]
        .as_str()
        .expect("m")
        .to_owned();
    assert!(
        message.contains("abcd1111") && message.contains("abcd2222"),
        "{message}"
    );
    let unknown = diurna(dir.path(), &["task", "delete", "ffffffff", "--json"]).expect_code(1);
    assert_eq!(error_of(&unknown)["code"], "not_found");
    let short_id = diurna(dir.path(), &["task", "delete", "abc", "--json"]).expect_code(1);
    assert_eq!(error_of(&short_id)["code"], "invalid");

    assert_eq!(fingerprint(dir.path()), before);
    diurna(dir.path(), &["task", "delete", "abcd2"]).ok();
    assert!(!diurna(dir.path(), &["task", "list"])
        .ok()
        .stdout
        .contains("Buy milk"));
}

#[test]
fn edit_and_delete_find_a_todo_whose_id_was_rewritten() {
    // The ids the commands match are the stored ones, whatever their form.
    let (dir, id) = folder_with_a_full_todo();
    let full = todo_id(dir.path(), "Write report");
    rename_id(
        dir.path(),
        "todos",
        &full,
        "9f9f9f9f-0000-4000-8000-000000000000",
    );
    assert_ne!(id, "9f9f9f9f");

    diurna(dir.path(), &["task", "edit", "9F9F-9f9f", "Renamed"]).ok();
    let run = diurna(dir.path(), &["task", "delete", "9f9f9f9f"]).ok();

    assert_eq!(run.stdout, "Deleted todo: Renamed\n");
}

// --- usage, the lock and an empty folder

#[test]
fn task_edit_and_delete_usage_mistakes_exit_2_and_change_nothing() {
    let (dir, id) = folder_with_a_full_todo();
    let before = fingerprint(dir.path());

    for (args, expect) in [
        (&["task", "edit"][..], "task edit needs the id"),
        (&["task", "edit", &id][..], "task edit needs the new text"),
        (&["task", "delete"][..], "task delete needs the id"),
        (
            &["task", "delete", &id, "x"][..],
            "task delete takes one id",
        ),
        (
            &["task", "add", "x", "--no-due"][..],
            "--no-due only applies to task edit",
        ),
    ] {
        let run = diurna(dir.path(), args).expect_code(2);
        assert!(run.stderr.contains(expect), "{args:?}: {}", run.stderr);
    }
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn with_the_app_holding_the_folder_edit_and_delete_work_as_a_guest() {
    let (dir, id) = folder_with_a_full_todo();
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    diurna(dir.path(), &["task", "edit", &id, "Else due 2026-12-11"]).ok();
    let list = diurna(dir.path(), &["task", "list"]).ok();
    assert!(list.stdout.contains("Else"), "edited: {}", list.stdout);
    diurna(dir.path(), &["task", "delete", &id]).ok();
    let list = diurna(dir.path(), &["task", "list", "--all"]).ok();
    assert!(!list.stdout.contains("Else"), "deleted: {}", list.stdout);

    release(held, dir.path());
    diurna(dir.path(), &["task", "delete", &id]).expect_code(1);
}

#[test]
fn edit_and_delete_in_an_empty_folder_say_there_is_no_database_and_create_nothing() {
    let parent = folder();
    let dir = parent.path().join("empty");
    std::fs::create_dir(&dir).expect("folder");

    for args in [
        &["task", "edit", "abcd", "Else"][..],
        &["task", "delete", "abcd"],
    ] {
        let run = diurna(&dir, args).expect_code(1);
        assert!(
            run.stderr.contains("no Diurna database"),
            "{args:?}: {}",
            run.stderr
        );
    }
    assert_eq!(std::fs::read_dir(&dir).expect("readable").count(), 0);
}
