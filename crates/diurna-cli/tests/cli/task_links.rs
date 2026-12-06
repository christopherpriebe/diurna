//! `task move ID --under PARENT | --top`, `task link ID ITEM [DATE]` and
//! `task unlink ID`: where a todo sits in the tree and which block it is
//! linked to.

use std::path::Path;

use crate::common::{
    diurna, error_of, fingerprint, folder, item_id, release, short, todo_id, undo_step_of,
};
use crate::manage::two_todos_with_alike_ids;
use diurna_api::data_dir::lock_data_dir;

/// A folder with the todos "Write report" and "Outline" (both roots).
fn todos() -> tempfile::TempDir {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    diurna(dir.path(), &["task", "add", "Outline"]).ok();
    dir
}

/// The todo with this text, from `task list --all --json`.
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

// --- task move

#[test]
fn move_under_nests_the_todo_and_says_so() {
    let dir = todos();
    let (report, outline) = (
        todo_id(dir.path(), "Write report"),
        todo_id(dir.path(), "Outline"),
    );

    let moved = diurna(
        dir.path(),
        &["task", "move", &short(&outline), "--under", &short(&report)],
    )
    .ok();

    assert_eq!(moved.stdout, "Moved Outline under Write report\n");
    assert_eq!(todo(dir.path(), "Outline")["parent_id"], report);
    let listed = diurna(dir.path(), &["task", "list"]).ok();
    assert!(
        listed.stdout.contains("  [ ] Outline"),
        "nested: {}",
        listed.stdout
    );
}

#[test]
fn move_top_makes_a_part_a_root_again() {
    let dir = todos();
    let (report, outline) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&todo_id(dir.path(), "Outline")),
    );
    diurna(dir.path(), &["task", "move", &outline, "--under", &report]).ok();

    let moved = diurna(dir.path(), &["task", "move", &outline, "--top"]).ok();

    assert_eq!(moved.stdout, "Moved Outline to the top\n");
    assert!(todo(dir.path(), "Outline")["parent_id"].is_null());
}

#[test]
fn move_takes_the_parts_of_the_todo_with_it() {
    let dir = todos();
    diurna(dir.path(), &["task", "add", "Intro"]).ok();
    let (report, outline, intro) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&todo_id(dir.path(), "Outline")),
        short(&todo_id(dir.path(), "Intro")),
    );
    diurna(dir.path(), &["task", "move", &intro, "--under", &outline]).ok();

    diurna(dir.path(), &["task", "move", &outline, "--under", &report]).ok();

    let (report_id, outline_id) = (
        todo_id(dir.path(), "Write report"),
        todo_id(dir.path(), "Outline"),
    );
    assert_eq!(todo(dir.path(), "Outline")["parent_id"], report_id);
    assert_eq!(todo(dir.path(), "Intro")["parent_id"], outline_id);
}

#[test]
fn move_json_says_what_moved_and_the_undo_step() {
    let dir = todos();
    let (report, outline) = (
        todo_id(dir.path(), "Write report"),
        todo_id(dir.path(), "Outline"),
    );

    let moved = diurna(
        dir.path(),
        &["task", "move", &outline, "--under", &report, "--json"],
    )
    .ok()
    .json();

    assert_eq!(moved["id"], outline);
    assert_eq!(moved["text"], "Outline");
    assert_eq!(moved["parent_id"], report);
    assert_eq!(moved["parent_text"], "Write report");
    assert_eq!(moved["changed"], true);
    assert!(undo_step_of(&moved) > 0);

    let top = diurna(dir.path(), &["task", "move", &outline, "--top", "--json"])
        .ok()
        .json();
    assert!(top["parent_id"].is_null());
    assert!(top["parent_text"].is_null());
}

#[test]
fn a_move_is_one_undo_step_that_puts_the_todo_back() {
    let dir = todos();
    let (report, outline) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&todo_id(dir.path(), "Outline")),
    );
    let moved = diurna(
        dir.path(),
        &["task", "move", &outline, "--under", &report, "--json"],
    )
    .ok()
    .json();

    let undone = diurna(dir.path(), &["undo", &undo_step_of(&moved).to_string()]).ok();

    assert_eq!(undone.stdout, "Undid: Move todo\n");
    assert!(todo(dir.path(), "Outline")["parent_id"].is_null());
}

#[test]
fn moving_a_todo_under_its_own_descendant_is_refused_and_changes_nothing() {
    let dir = todos();
    diurna(dir.path(), &["task", "add", "Intro"]).ok();
    let (report, outline, intro) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&todo_id(dir.path(), "Outline")),
        short(&todo_id(dir.path(), "Intro")),
    );
    diurna(dir.path(), &["task", "move", &outline, "--under", &report]).ok();
    diurna(dir.path(), &["task", "move", &intro, "--under", &outline]).ok();
    let before = diurna(dir.path(), &["task", "list", "--json"]).ok().stdout;

    // Under a part, and under a part of a part, and under itself.
    for (moved, parent) in [(&report, &outline), (&report, &intro), (&report, &report)] {
        let run = diurna(
            dir.path(),
            &["task", "move", moved, "--under", parent, "--json"],
        )
        .expect_code(1);
        let error = error_of(&run);
        assert_eq!(error["code"], "invalid", "{run:#?}");
        assert!(
            error["message"]
                .as_str()
                .expect("message")
                .contains("cycle"),
            "{run:#?}"
        );
    }

    assert_eq!(
        diurna(dir.path(), &["task", "list", "--json"]).ok().stdout,
        before
    );
    // Nothing was recorded: the newest step is still the last move.
}

#[test]
fn a_move_that_changes_nothing_is_not_written() {
    let dir = todos();
    let (report, outline) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&todo_id(dir.path(), "Outline")),
    );

    let top = diurna(dir.path(), &["task", "move", &outline, "--top", "--json"])
        .ok()
        .json();
    assert_eq!(top["changed"], false);
    assert!(top["undo_step"].is_null());
    let text = diurna(dir.path(), &["task", "move", &outline, "--top"]).ok();
    assert_eq!(text.stdout, "Already at the top: Outline\n");

    diurna(dir.path(), &["task", "move", &outline, "--under", &report]).ok();
    let again = diurna(
        dir.path(),
        &["task", "move", &outline, "--under", &report, "--json"],
    )
    .ok()
    .json();
    assert_eq!(again["changed"], false);
    assert!(again["undo_step"].is_null());
    let text = diurna(dir.path(), &["task", "move", &outline, "--under", &report]).ok();
    assert_eq!(text.stdout, "Already under Write report: Outline\n");
}

#[test]
fn move_follows_the_id_rules() {
    let dir = folder();
    let (report, _milk) = two_todos_with_alike_ids(dir.path());
    diurna(dir.path(), &["task", "add", "Outline"]).ok();
    let outline = short(&todo_id(dir.path(), "Outline"));

    // Too short: invalid, whichever of the two ids it is.
    let run = diurna(dir.path(), &["task", "move", "abc", "--top", "--json"]).expect_code(1);
    assert_eq!(error_of(&run)["code"], "invalid");
    let run = diurna(
        dir.path(),
        &["task", "move", &outline, "--under", "ab", "--json"],
    )
    .expect_code(1);
    assert_eq!(error_of(&run)["code"], "invalid");
    // Ambiguous parent: both are listed.
    let run = diurna(
        dir.path(),
        &["task", "move", &outline, "--under", "abcd", "--json"],
    )
    .expect_code(1);
    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    let message = error["message"].as_str().expect("message");
    assert!(
        message.contains("abcd1111") && message.contains("abcd2222"),
        "{message}"
    );
    // Unknown.
    let run = diurna(dir.path(), &["task", "move", "ffff", "--top", "--json"]).expect_code(1);
    assert_eq!(error_of(&run)["code"], "not_found");
    let run = diurna(
        dir.path(),
        &["task", "move", &outline, "--under", "ffff", "--json"],
    )
    .expect_code(1);
    assert_eq!(error_of(&run)["code"], "not_found");
    // A longer prefix of the parent works, with dashes and capitals as typed.
    let moved = diurna(
        dir.path(),
        &["task", "move", &outline, "--under", "ABCD-1111"],
    )
    .ok();
    assert_eq!(moved.stdout, "Moved Outline under Write report\n");
    assert_eq!(todo(dir.path(), "Outline")["parent_id"], report);
}

#[test]
fn move_in_a_folder_with_no_database_says_so() {
    let dir = folder();

    let run = diurna(dir.path(), &["task", "move", "abcd", "--top", "--json"]).expect_code(1);

    assert_eq!(error_of(&run)["code"], "no_database");
}

#[test]
fn move_usage_errors_are_exit_2() {
    let dir = todos();
    let outline = short(&todo_id(dir.path(), "Outline"));
    for (args, expect) in [
        (vec!["task", "move"], "task move needs the id of a todo"),
        (vec!["task", "move", &outline], "--under PARENT or --top"),
        (
            vec!["task", "move", &outline, "--under", "abcd", "--top"],
            "--under and --top",
        ),
        (vec!["task", "move", &outline, "--under"], "--under needs"),
        (
            vec!["task", "move", &outline, "a", "--top"],
            "task move takes one id",
        ),
        (
            vec!["task", "done", &outline, "--top"],
            "--top only applies to task move",
        ),
        (
            vec!["task", "done", &outline, "--under", "abcd"],
            "--under only applies to task move",
        ),
    ] {
        let run = diurna(dir.path(), &args).expect_code(2);
        assert!(run.stderr.contains(expect), "{args:?}: {}", run.stderr);
    }
}

// --- task link and task unlink

/// A folder with the todo "Write report", the one-off block "Deep work" on
/// Thu 2026-12-10 9-11am and the daily "Standup" from the same day.
fn blocks() -> tempfile::TempDir {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    diurna(dir.path(), &["add", "/block 2026-12-10 9am-11am Deep work"]).ok();
    diurna(dir.path(), &["add", "Standup 2026-12-10 9am 30m daily"]).ok();
    dir
}

#[test]
fn link_ties_a_todo_to_a_one_off_item_on_its_own_day() {
    let dir = blocks();
    let (report, deep) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&item_id(dir.path(), "2026-12-10", "Deep work")),
    );

    let linked = diurna(dir.path(), &["task", "link", &report, &deep]).ok();

    assert_eq!(
        linked.stdout,
        "Linked Write report to Deep work, Thu, Dec 10\n"
    );
    let link = &todo(dir.path(), "Write report")["link"];
    assert_eq!(
        link["item_id"],
        item_id(dir.path(), "2026-12-10", "Deep work")
    );
    assert_eq!(link["date"], "2026-12-10");
}

#[test]
fn link_with_a_date_ties_a_todo_to_one_day_of_a_series() {
    let dir = blocks();
    let (report, standup) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&item_id(dir.path(), "2026-12-10", "Standup")),
    );

    let linked = diurna(
        dir.path(),
        &["task", "link", &report, &standup, "2026-12-12", "--json"],
    )
    .ok()
    .json();

    assert_eq!(linked["text"], "Write report");
    assert_eq!(linked["title"], "Standup");
    assert_eq!(linked["date"], "2026-12-12");
    assert_eq!(
        linked["item_id"],
        item_id(dir.path(), "2026-12-10", "Standup")
    );
    assert_eq!(linked["changed"], true);
    assert!(undo_step_of(&linked) > 0);
    assert_eq!(
        todo(dir.path(), "Write report")["link"]["date"],
        "2026-12-12"
    );
    let text = diurna(
        dir.path(),
        &["task", "link", &report, &standup, "2026-12-13"],
    )
    .ok();
    assert_eq!(text.stdout, "Linked Write report to Standup, Sun, Dec 13\n");
}

#[test]
fn a_one_off_accepts_its_own_date_and_refuses_another() {
    let dir = blocks();
    let (report, deep) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&item_id(dir.path(), "2026-12-10", "Deep work")),
    );

    let run = diurna(
        dir.path(),
        &["task", "link", &report, &deep, "2026-12-11", "--json"],
    )
    .expect_code(1);
    assert_eq!(error_of(&run)["code"], "not_an_occurrence");
    assert!(todo(dir.path(), "Write report")["link"].is_null());

    diurna(dir.path(), &["task", "link", &report, &deep, "2026-12-10"]).ok();
    assert_eq!(
        todo(dir.path(), "Write report")["link"]["date"],
        "2026-12-10"
    );
}

#[test]
fn a_series_needs_a_day_to_link_to() {
    let dir = blocks();
    let (report, standup) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&item_id(dir.path(), "2026-12-10", "Standup")),
    );

    let run = diurna(dir.path(), &["task", "link", &report, &standup, "--json"]).expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    assert!(
        error["message"].as_str().expect("message").contains("DATE"),
        "{run:#?}"
    );
    assert!(todo(dir.path(), "Write report")["link"].is_null());
}

#[test]
fn link_to_an_unknown_item_or_todo_is_not_found() {
    let dir = blocks();
    let report = short(&todo_id(dir.path(), "Write report"));
    let before = diurna(dir.path(), &["task", "list", "--json"]).ok().stdout;

    let run = diurna(dir.path(), &["task", "link", &report, "ffff", "--json"]).expect_code(1);
    assert_eq!(error_of(&run)["code"], "not_found");
    assert!(error_of(&run)["message"]
        .as_str()
        .expect("message")
        .contains("item"));
    let deep = short(&item_id(dir.path(), "2026-12-10", "Deep work"));
    let run = diurna(dir.path(), &["task", "link", "ffff", &deep, "--json"]).expect_code(1);
    assert_eq!(error_of(&run)["code"], "not_found");
    let run = diurna(dir.path(), &["task", "link", &report, "ab", "--json"]).expect_code(1);
    assert_eq!(error_of(&run)["code"], "invalid");

    assert_eq!(
        diurna(dir.path(), &["task", "list", "--json"]).ok().stdout,
        before
    );
}

#[test]
fn a_todo_with_open_parts_cannot_be_linked() {
    let dir = blocks();
    diurna(dir.path(), &["task", "add", "Outline"]).ok();
    let (report, outline, deep) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&todo_id(dir.path(), "Outline")),
        short(&item_id(dir.path(), "2026-12-10", "Deep work")),
    );
    diurna(dir.path(), &["task", "move", &outline, "--under", &report]).ok();

    let run = diurna(dir.path(), &["task", "link", &report, &deep, "--json"]).expect_code(1);

    assert_eq!(error_of(&run)["code"], "invalid");
}

#[test]
fn a_link_is_one_undo_step_and_so_is_an_unlink() {
    let dir = blocks();
    let (report, deep) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&item_id(dir.path(), "2026-12-10", "Deep work")),
    );
    let linked = diurna(dir.path(), &["task", "link", &report, &deep, "--json"])
        .ok()
        .json();

    let undone = diurna(dir.path(), &["undo", &undo_step_of(&linked).to_string()]).ok();
    assert_eq!(undone.stdout, "Undid: Link todo\n");
    assert!(todo(dir.path(), "Write report")["link"].is_null());

    diurna(dir.path(), &["task", "link", &report, &deep]).ok();
    let unlinked = diurna(dir.path(), &["task", "unlink", &report, "--json"])
        .ok()
        .json();
    assert_eq!(unlinked["text"], "Write report");
    assert_eq!(unlinked["changed"], true);
    assert!(todo(dir.path(), "Write report")["link"].is_null());
    let undone = diurna(dir.path(), &["undo", &undo_step_of(&unlinked).to_string()]).ok();
    assert_eq!(undone.stdout, "Undid: Unlink todo\n");
    assert_eq!(
        todo(dir.path(), "Write report")["link"]["date"],
        "2026-12-10"
    );
}

#[test]
fn unlink_says_so_and_a_todo_that_is_not_linked_is_left_alone() {
    let dir = blocks();
    let (report, deep) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&item_id(dir.path(), "2026-12-10", "Deep work")),
    );

    let none = diurna(dir.path(), &["task", "unlink", &report, "--json"])
        .ok()
        .json();
    assert_eq!(none["changed"], false);
    assert!(none["undo_step"].is_null());
    let text = diurna(dir.path(), &["task", "unlink", &report]).ok();
    assert_eq!(text.stdout, "Not linked: Write report\n");

    diurna(dir.path(), &["task", "link", &report, &deep]).ok();
    let text = diurna(dir.path(), &["task", "unlink", &report]).ok();
    assert_eq!(
        text.stdout,
        "Unlinked Write report from Deep work, Thu, Dec 10\n"
    );
}

#[test]
fn linking_again_to_the_same_occurrence_is_not_written() {
    let dir = blocks();
    let (report, deep) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&item_id(dir.path(), "2026-12-10", "Deep work")),
    );
    diurna(dir.path(), &["task", "link", &report, &deep]).ok();

    let again = diurna(dir.path(), &["task", "link", &report, &deep, "--json"])
        .ok()
        .json();

    assert_eq!(again["changed"], false);
    assert!(again["undo_step"].is_null());
    let text = diurna(dir.path(), &["task", "link", &report, &deep]).ok();
    assert_eq!(
        text.stdout,
        "Already linked: Write report to Deep work, Thu, Dec 10\n"
    );
}

#[test]
fn link_and_unlink_in_a_folder_with_no_database_say_so() {
    let dir = folder();

    for args in [
        vec!["task", "link", "abcd", "efgh", "--json"],
        vec!["task", "unlink", "abcd", "--json"],
    ] {
        let run = diurna(dir.path(), &args).expect_code(1);
        assert_eq!(error_of(&run)["code"], "no_database", "{args:?}");
    }
}

#[test]
fn link_usage_errors_are_exit_2() {
    let dir = blocks();
    for (args, expect) in [
        (vec!["task", "link"], "task link needs the id of a todo"),
        (
            vec!["task", "link", "abcd"],
            "task link needs the id of an item",
        ),
        (
            vec!["task", "link", "a", "b", "c", "d"],
            "task link takes a todo, an item and at most one date",
        ),
        (
            vec!["task", "link", "abcd", "efgh", "someday"],
            "cannot read someday as a date",
        ),
        (vec!["task", "unlink"], "task unlink needs the id of a todo"),
        (vec!["task", "unlink", "a", "b"], "task unlink takes one id"),
    ] {
        let run = diurna(dir.path(), &args).expect_code(2);
        assert!(run.stderr.contains(expect), "{args:?}: {}", run.stderr);
    }
}

// --- the lock

#[test]
fn with_the_app_holding_the_folder_move_link_and_unlink_work_as_a_guest() {
    let dir = blocks();
    let (report, deep) = (
        short(&todo_id(dir.path(), "Write report")),
        short(&item_id(dir.path(), "2026-12-10", "Deep work")),
    );
    diurna(dir.path(), &["task", "add", "Outline"]).ok();
    let outline = short(&todo_id(dir.path(), "Outline"));
    let held = lock_data_dir(dir.path()).expect("the folder is free");
    let before = fingerprint(dir.path());

    for args in [
        vec!["task", "move", &outline, "--under", &report],
        vec!["task", "move", &outline, "--top"],
        vec!["task", "link", &report, &deep],
        vec!["task", "unlink", &report],
    ] {
        diurna(dir.path(), &args).ok();
    }

    assert_ne!(fingerprint(dir.path()), before, "the guest's writes landed");
    release(held, dir.path());
    diurna(dir.path(), &["task", "link", &report, &deep]).ok();
}
