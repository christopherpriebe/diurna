//! Completing todos, deleting items, and the ids those commands take.

use crate::common::{
    diurna, error_of, folder, item_id, release, rename_id, short, todo_id, undo_step_of,
};
use diurna_api::data_dir::lock_data_dir;

/// A todo "Write report" and "Buy milk" with ids that start alike.
pub fn two_todos_with_alike_ids(dir: &std::path::Path) -> (String, String) {
    diurna(dir, &["task", "add", "Write report"]).ok();
    diurna(dir, &["task", "add", "Buy milk"]).ok();
    let (report, milk) = (todo_id(dir, "Write report"), todo_id(dir, "Buy milk"));
    let (report_new, milk_new) = (
        "abcd1111-0000-4000-8000-000000000000".to_owned(),
        "abcd2222-0000-4000-8000-000000000000".to_owned(),
    );
    rename_id(dir, "todos", &report, &report_new);
    rename_id(dir, "todos", &milk, &milk_new);
    (report_new, milk_new)
}

// --- ids in the listings

#[test]
fn task_list_ends_every_line_with_the_short_id_of_the_todo() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    diurna(dir.path(), &["task", "add", "Buy milk due 2026-12-04"]).ok();
    let report = short(&todo_id(dir.path(), "Write report"));
    let milk = short(&todo_id(dir.path(), "Buy milk"));
    assert_eq!(report.len(), 8);
    assert!(report.chars().all(|c| c.is_ascii_hexdigit()), "{report}");

    let listed = diurna(dir.path(), &["task", "list"]).ok();

    let lines: Vec<&str> = listed.stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{}", listed.stdout);
    assert!(lines[0].starts_with("[ ] Write report"), "{}", lines[0]);
    assert!(lines[0].ends_with(&report), "{}", lines[0]);
    assert!(
        lines[1].starts_with("[ ] Buy milk  due Fri, Dec 4"),
        "{}",
        lines[1]
    );
    assert!(lines[1].ends_with(&milk), "{}", lines[1]);
    // The ids stand in one column.
    assert_eq!(
        lines[0].len() - report.len(),
        lines[1].len() - milk.len(),
        "{}",
        listed.stdout
    );
}

#[test]
fn day_and_week_end_every_line_with_the_short_id_of_the_item() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["add", "Standup 2026-12-10 9am 30m daily"]).ok();
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));
    let standup = short(&item_id(dir.path(), "2026-12-10", "Standup"));

    for args in [&["day", "2026-12-10"][..], &["week", "2026-12-10"]] {
        let shown = diurna(dir.path(), args).ok();
        let line = |title: &str| {
            shown
                .stdout
                .lines()
                .find(|l| l.contains(title))
                .unwrap_or_else(|| panic!("{title} not in {}", shown.stdout))
                .to_owned()
        };
        assert!(line("Gym").ends_with(&gym), "{args:?}: {}", line("Gym"));
        assert!(
            line("Standup").ends_with(&standup),
            "{args:?}: {}",
            line("Standup")
        );
    }
    // JSON carries the full ids, unchanged.
    let json = diurna(dir.path(), &["day", "2026-12-10", "--json"])
        .ok()
        .json();
    assert!(
        json["occurrences"][0]["item_id"]
            .as_str()
            .expect("id")
            .len()
            > 8
    );
}

// --- id arguments

#[test]
fn a_todo_is_found_by_its_full_id_its_short_id_or_four_characters_of_it() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    let id = todo_id(dir.path(), "Write report");
    let bare = id.replace('-', "");

    for given in [
        id.clone(),
        bare.clone(),
        short(&id),
        bare[..4].to_uppercase(),
    ] {
        let run = diurna(dir.path(), &["task", "done", &given]).ok();
        assert_eq!(run.stdout, "Done: Write report\n", "{given}");
        diurna(dir.path(), &["task", "reopen", &given]).ok();
    }
}

#[test]
fn a_prefix_of_fewer_than_four_characters_is_invalid_and_changes_nothing() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    let id = todo_id(dir.path(), "Write report");

    for given in [&id[..3], "", "a-b"] {
        let run = diurna(dir.path(), &["task", "done", given, "--json"]).expect_code(1);
        let error = error_of(&run);
        assert_eq!(error["code"], "invalid", "{given:?}: {run:#?}");
        assert!(
            error["message"]
                .as_str()
                .expect("message")
                .contains("at least 4"),
            "{run:#?}"
        );
    }
    let listed = diurna(dir.path(), &["task", "list"]).ok();
    assert!(listed.stdout.contains("[ ] Write report"));
}

#[test]
fn an_unknown_id_is_not_found() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();

    for args in [
        &["task", "done", "ffffffff", "--json"][..],
        &["task", "reopen", "not-an-id", "--json"],
        &["delete", "ffffffff", "--json"],
    ] {
        let run = diurna(dir.path(), args).expect_code(1);
        assert_eq!(error_of(&run)["code"], "not_found", "{args:?}: {run:#?}");
    }
}

#[test]
fn an_ambiguous_todo_prefix_is_invalid_and_lists_the_candidates() {
    let dir = folder();
    two_todos_with_alike_ids(dir.path());

    let run = diurna(dir.path(), &["task", "done", "abcd", "--json"]).expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    let message = error["message"].as_str().expect("message");
    for expected in ["abcd1111", "Write report", "abcd2222", "Buy milk"] {
        assert!(message.contains(expected), "{message}");
    }
    // A longer prefix settles it.
    diurna(dir.path(), &["task", "done", "abcd1"]).ok();
    let listed = diurna(dir.path(), &["task", "list"]).ok();
    assert!(!listed.stdout.contains("Write report"), "{}", listed.stdout);
    assert!(listed.stdout.contains("Buy milk"), "{}", listed.stdout);
}

#[test]
fn an_ambiguous_item_prefix_is_invalid_and_deletes_nothing() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["add", "Lunch 2026-12-10 12pm 1h"]).ok();
    rename_id(
        dir.path(),
        "items",
        &item_id(dir.path(), "2026-12-10", "Gym"),
        "abcd1111-0000-4000-8000-000000000000",
    );
    rename_id(
        dir.path(),
        "items",
        &item_id(dir.path(), "2026-12-10", "Lunch"),
        "abcd2222-0000-4000-8000-000000000000",
    );

    let run = diurna(dir.path(), &["delete", "abcd", "--json"]).expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    let message = error["message"].as_str().expect("message");
    for expected in ["abcd1111", "Gym", "abcd2222", "Lunch"] {
        assert!(message.contains(expected), "{message}");
    }
    let day = diurna(dir.path(), &["day", "2026-12-10"]).ok();
    assert!(day.stdout.contains("Gym") && day.stdout.contains("Lunch"));
}

// --- task done and task reopen

#[test]
fn task_done_and_reopen_round_trip_and_json_carries_the_step() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    let id = todo_id(dir.path(), "Write report");

    let done = diurna(dir.path(), &["task", "done", &short(&id)]).ok();
    assert_eq!(done.stdout, "Done: Write report\n");
    let open = diurna(dir.path(), &["task", "list"]).ok();
    assert_eq!(open.stdout.trim(), "No open todos.");
    let all = diurna(dir.path(), &["task", "list", "--all"]).ok();
    assert!(all.stdout.contains("[x] Write report"), "{}", all.stdout);

    let reopened = diurna(dir.path(), &["task", "reopen", &short(&id)]).ok();
    assert_eq!(reopened.stdout, "Reopened: Write report\n");
    let open = diurna(dir.path(), &["task", "list"]).ok();
    assert!(open.stdout.contains("[ ] Write report"), "{}", open.stdout);

    let json = diurna(dir.path(), &["task", "done", &short(&id), "--json"])
        .ok()
        .json();
    assert_eq!(json["id"], id.as_str());
    assert_eq!(json["text"], "Write report");
    assert_eq!(json["done"], true);
    assert_eq!(json["changed"], true);
    assert!(undo_step_of(&json) > 0);
    let json = diurna(dir.path(), &["task", "reopen", &short(&id), "--json"])
        .ok()
        .json();
    assert_eq!(json["done"], false);
    assert!(undo_step_of(&json) > 0);
}

#[test]
fn task_done_on_a_done_todo_succeeds_says_so_and_records_no_step() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    diurna(dir.path(), &["task", "add", "Buy milk"]).ok();
    let id = short(&todo_id(dir.path(), "Write report"));
    let first = diurna(dir.path(), &["task", "done", &id, "--json"])
        .ok()
        .json();
    let step = undo_step_of(&first);

    let again = diurna(dir.path(), &["task", "done", &id]).ok();
    assert_eq!(again.stdout, "Already done: Write report\n");
    let again = diurna(dir.path(), &["task", "done", &id, "--json"])
        .ok()
        .json();
    assert_eq!(again["changed"], false);
    assert_eq!(again["done"], true);
    assert!(again["undo_step"].is_null(), "{again}");
    // The first step is still the newest, so it can be undone.
    diurna(dir.path(), &["undo", &step.to_string()]).ok();

    let milk = short(&todo_id(dir.path(), "Buy milk"));
    let open = diurna(dir.path(), &["task", "reopen", &milk]).ok();
    assert_eq!(open.stdout, "Already open: Buy milk\n");
}

#[test]
fn undo_of_a_done_step_makes_the_todo_open_again() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    let id = short(&todo_id(dir.path(), "Write report"));
    let done = diurna(dir.path(), &["task", "done", &id, "--json"])
        .ok()
        .json();

    diurna(dir.path(), &["undo", &undo_step_of(&done).to_string()]).ok();

    let open = diurna(dir.path(), &["task", "list"]).ok();
    assert!(open.stdout.contains("[ ] Write report"), "{}", open.stdout);
}

#[test]
fn completing_a_parent_completes_its_open_parts() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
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
    }

    diurna(
        dir.path(),
        &["task", "done", &short(&todo_id(dir.path(), "Write report"))],
    )
    .ok();

    let open = diurna(dir.path(), &["task", "list"]).ok();
    assert_eq!(open.stdout.trim(), "No open todos.");
}

// --- delete

#[test]
fn delete_removes_a_one_off_and_undo_brings_it_back() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["add", "Lunch 2026-12-10 12pm 1h"]).ok();
    let gym = item_id(dir.path(), "2026-12-10", "Gym");

    let gone = diurna(dir.path(), &["delete", &short(&gym), "--json"])
        .ok()
        .json();

    assert_eq!(gone["id"], gym.as_str());
    assert_eq!(gone["title"], "Gym");
    assert!(gone["date"].is_null(), "{gone}");
    let day = diurna(dir.path(), &["day", "2026-12-10"]).ok();
    assert!(
        !day.stdout.contains("Gym") && day.stdout.contains("Lunch"),
        "{}",
        day.stdout
    );

    diurna(dir.path(), &["undo", &undo_step_of(&gone).to_string()]).ok();
    let day = diurna(dir.path(), &["day", "2026-12-10"]).ok();
    assert!(day.stdout.contains("Gym"), "{}", day.stdout);

    let human = diurna(dir.path(), &["delete", &short(&gym)]).ok();
    assert_eq!(human.stdout, "Deleted Gym\n");
}

#[test]
fn delete_with_a_date_removes_one_day_of_a_series_and_leaves_the_others() {
    let dir = folder();
    diurna(dir.path(), &["add", "Standup 2026-12-07 9am 30m daily"]).ok();
    let standup = item_id(dir.path(), "2026-12-07", "Standup");

    let gone = diurna(
        dir.path(),
        &["delete", &short(&standup), "2026-12-08", "--json"],
    )
    .ok()
    .json();

    assert_eq!(gone["date"], "2026-12-08");
    assert_eq!(gone["title"], "Standup");
    for (date, has) in [
        ("2026-12-07", true),
        ("2026-12-08", false),
        ("2026-12-09", true),
    ] {
        let day = diurna(dir.path(), &["day", date]).ok();
        assert_eq!(
            day.stdout.contains("Standup"),
            has,
            "{date}: {}",
            day.stdout
        );
    }
    // Undo puts the day back.
    diurna(dir.path(), &["undo", &undo_step_of(&gone).to_string()]).ok();
    let day = diurna(dir.path(), &["day", "2026-12-08"]).ok();
    assert!(day.stdout.contains("Standup"), "{}", day.stdout);

    let human = diurna(dir.path(), &["delete", &short(&standup), "2026-12-09"]).ok();
    assert_eq!(human.stdout, "Deleted Standup, Wed, Dec 9\n");
}

#[test]
fn delete_of_a_day_the_series_does_not_have_is_not_an_occurrence() {
    let dir = folder();
    diurna(dir.path(), &["add", "Standup 2026-12-07 9am 30m weekly"]).ok();
    let standup = item_id(dir.path(), "2026-12-07", "Standup");

    let run = diurna(dir.path(), &["delete", &standup, "2026-12-08", "--json"]).expect_code(1);

    assert_eq!(error_of(&run)["code"], "not_an_occurrence");
    let day = diurna(dir.path(), &["day", "2026-12-14"]).ok();
    assert!(day.stdout.contains("Standup"), "{}", day.stdout);
}

#[test]
fn delete_of_a_series_without_a_date_is_refused_and_changes_nothing() {
    let dir = folder();
    diurna(dir.path(), &["add", "Standup 2026-12-07 9am 30m daily"]).ok();
    let standup = item_id(dir.path(), "2026-12-07", "Standup");
    let week = diurna(dir.path(), &["week", "2026-12-07"]).ok().stdout;

    let run = diurna(dir.path(), &["delete", &short(&standup), "--json"]).expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    assert_eq!(
        error["message"],
        "Deleting a series removes every day of it; pass --series to confirm, or a DATE to delete one day"
    );
    assert!(run.stdout.is_empty());
    assert_eq!(
        diurna(dir.path(), &["week", "2026-12-07"]).ok().stdout,
        week
    );
}

#[test]
fn delete_with_series_removes_every_day_and_undo_restores_them() {
    let dir = folder();
    diurna(dir.path(), &["add", "Standup 2026-12-07 9am 30m daily"]).ok();
    let standup = item_id(dir.path(), "2026-12-07", "Standup");

    let gone = diurna(
        dir.path(),
        &["delete", &short(&standup), "--series", "--json"],
    )
    .ok()
    .json();

    assert_eq!(gone["title"], "Standup");
    assert!(gone["date"].is_null());
    for date in ["2026-12-07", "2026-12-20"] {
        let day = diurna(dir.path(), &["day", date]).ok();
        assert!(
            day.stdout.contains("Nothing planned."),
            "{date}: {}",
            day.stdout
        );
    }
    diurna(dir.path(), &["undo", &undo_step_of(&gone).to_string()]).ok();
    let day = diurna(dir.path(), &["day", "2026-12-20"]).ok();
    assert!(day.stdout.contains("Standup"), "{}", day.stdout);
}

#[test]
fn delete_with_a_date_on_a_one_off_needs_its_own_date() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));

    let wrong = diurna(dir.path(), &["delete", &gym, "2026-12-11", "--json"]).expect_code(1);
    assert_eq!(error_of(&wrong)["code"], "not_an_occurrence");
    assert!(diurna(dir.path(), &["day", "2026-12-10"])
        .ok()
        .stdout
        .contains("Gym"));

    let right = diurna(dir.path(), &["delete", &gym, "2026-12-10"]).ok();
    assert_eq!(right.stdout, "Deleted Gym, Thu, Dec 10\n");
    assert!(diurna(dir.path(), &["day", "2026-12-10"])
        .ok()
        .stdout
        .contains("Nothing planned."));
}

#[test]
fn delete_usage_mistakes_exit_2_and_change_nothing() {
    let dir = folder();
    diurna(dir.path(), &["add", "Standup 2026-12-07 9am 30m daily"]).ok();
    let standup = short(&item_id(dir.path(), "2026-12-07", "Standup"));
    let week = diurna(dir.path(), &["week", "2026-12-07"]).ok().stdout;

    for (args, expect) in [
        (&["delete"][..], "delete needs"),
        (&["delete", &standup, "2026-12-08", "--series"], "--series"),
        (
            &["delete", &standup, "2026-12-08", "2026-12-09"],
            "one date",
        ),
        (
            &["delete", &standup, "gibberish"],
            "cannot read gibberish as a date",
        ),
        (&["task", "done"], "task done needs"),
        (&["task", "done", "a", "b"], "task done takes one id"),
        (
            &["task", "list", "--series"],
            "--series only applies to delete",
        ),
    ] {
        let run = diurna(dir.path(), args).expect_code(2);
        assert!(run.stderr.contains(expect), "{args:?}: {}", run.stderr);
    }
    assert_eq!(
        diurna(dir.path(), &["week", "2026-12-07"]).ok().stdout,
        week
    );
}

// --- the lock

#[test]
fn with_the_app_holding_the_folder_done_reopen_and_delete_work_as_a_guest() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let todo = short(&todo_id(dir.path(), "Write report"));
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    diurna(dir.path(), &["task", "done", &todo]).ok();
    let open = diurna(dir.path(), &["task", "list"]).ok();
    assert!(!open.stdout.contains("Write report"), "{}", open.stdout);
    diurna(dir.path(), &["task", "reopen", &todo]).ok();
    let open = diurna(dir.path(), &["task", "list"]).ok();
    assert!(open.stdout.contains("Write report"), "{}", open.stdout);
    diurna(dir.path(), &["delete", &gym]).ok();
    let day = diurna(dir.path(), &["day", "show", "2026-12-10"]).ok();
    assert!(!day.stdout.contains("Gym"), "{}", day.stdout);

    release(held, dir.path());
    diurna(dir.path(), &["task", "done", &todo]).ok();
}

#[test]
fn done_and_delete_in_an_empty_folder_say_there_is_no_database_and_create_nothing() {
    let parent = folder();
    let dir = parent.path().join("empty");
    std::fs::create_dir(&dir).expect("folder");

    for args in [
        &["task", "done", "abcd"][..],
        &["task", "reopen", "abcd"],
        &["delete", "abcd"],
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
