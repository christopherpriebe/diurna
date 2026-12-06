//! A line from standard input: `add -`, `task add -`, `edit ID [DATE] -` and
//! `task edit ID -`. One line only; nothing is read unless `-` is the line.

use crate::common::{
    diurna, diurna_open_stdin, diurna_stdin, diurna_stdin_held_open, error_of, fingerprint, folder,
    item_id, short, todo_id,
};

#[test]
fn add_dash_adds_the_line_from_stdin() {
    let dir = folder();

    let added = diurna_stdin(dir.path(), &["add", "-"], "Gym 2026-12-10 3pm 1h\n").ok();

    assert!(
        added.stdout.starts_with("Added Gym, Thu, Dec 10, 3–4pm"),
        "{}",
        added.stdout
    );
    let day = diurna(dir.path(), &["day", "2026-12-10"]).ok();
    assert!(day.stdout.contains("Gym"), "{}", day.stdout);
}

#[test]
fn add_dash_dry_run_reads_stdin_and_writes_nothing() {
    let dir = folder();

    let run = diurna_stdin(
        dir.path(),
        &["add", "--dry-run", "-"],
        "Gym 2026-12-10 3pm 1h\n",
    )
    .ok();

    assert!(run.stdout.starts_with("Would add Gym"), "{}", run.stdout);
}

#[test]
fn task_add_dash_adds_the_todo_from_stdin() {
    let dir = folder();

    let added = diurna_stdin(
        dir.path(),
        &["task", "add", "-", "--json"],
        "Write report due 2026-12-04 !high\n",
    )
    .ok();

    assert!(added.json()["undo_step"].as_i64().is_some());
    let listed = diurna(dir.path(), &["task", "list", "--json"]).ok().json();
    assert_eq!(listed["todos"][0]["text"], "Write report");
    assert_eq!(listed["todos"][0]["due"], "2026-12-04");
    assert_eq!(listed["todos"][0]["priority"], "high");
}

#[test]
fn edit_dash_edits_a_one_off_with_the_line_from_stdin() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));

    let edited = diurna_stdin(dir.path(), &["edit", &gym, "-"], "4pm\n").ok();

    assert_eq!(edited.stdout, "Edited Gym, Thu, Dec 10, 4–5pm\n");
}

#[test]
fn edit_date_dash_edits_one_day_of_a_series_with_the_line_from_stdin() {
    let dir = folder();
    diurna(dir.path(), &["add", "Standup 2026-12-10 9am 30m daily"]).ok();
    let standup = short(&item_id(dir.path(), "2026-12-10", "Standup"));

    let edited = diurna_stdin(
        dir.path(),
        &["edit", &standup, "2026-12-11", "-", "--json"],
        "10am\n",
    )
    .ok()
    .json();

    assert_eq!(edited["scope"], "occurrence");
    assert_eq!(edited["date"], "2026-12-11");
    assert_eq!(edited["start_min"], 600);
    assert_eq!(edited["dur_min"], 30);
}

#[test]
fn task_edit_dash_edits_the_todo_with_the_line_from_stdin() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    let report = short(&todo_id(dir.path(), "Write report"));

    let edited = diurna_stdin(
        dir.path(),
        &["task", "edit", &report, "-"],
        "Write the report !high\n",
    )
    .ok();

    assert_eq!(edited.stdout, "Edited: Write the report  !high\n");
}

#[test]
fn the_trailing_newline_crlf_and_blank_lines_around_the_line_are_trimmed() {
    let dir = folder();

    for (n, input) in [
        "Buy milk",
        "Buy milk\n",
        "Buy milk\r\n",
        "\n  Buy milk  \n\n",
    ]
    .into_iter()
    .enumerate()
    {
        diurna_stdin(dir.path(), &["task", "add", "-"], input).ok();
        let listed = diurna(dir.path(), &["task", "list", "--json"]).ok().json();
        let todos = listed["todos"].as_array().expect("todos");
        assert_eq!(todos.len(), n + 1, "{input:?}");
        assert!(todos.iter().all(|t| t["text"] == "Buy milk"), "{input:?}");
    }
}

#[test]
fn an_empty_stdin_is_a_usage_error_and_changes_nothing() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let report = short(&todo_id(dir.path(), "Write report"));
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));
    let before = fingerprint(dir.path());

    for args in [
        vec!["add", "-"],
        vec!["task", "add", "-"],
        vec!["edit", &gym, "-"],
        vec!["task", "edit", &report, "-"],
    ] {
        for input in ["", "\n", "  \r\n\n"] {
            let run = diurna_stdin(dir.path(), &args, input).expect_code(2);
            assert!(
                run.stderr.contains("standard input is empty"),
                "{args:?} {input:?}: {}",
                run.stderr
            );
            assert!(run.stdout.is_empty(), "{}", run.stdout);
        }
    }

    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn an_empty_stdin_for_add_creates_no_database() {
    let dir = folder();

    diurna_stdin(dir.path(), &["add", "-"], "").expect_code(2);
    diurna_stdin(dir.path(), &["task", "add", "-"], "").expect_code(2);

    assert_eq!(std::fs::read_dir(dir.path()).expect("readable").count(), 0);
}

#[test]
fn more_than_one_line_is_a_usage_error_for_every_form_and_changes_nothing() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let report = short(&todo_id(dir.path(), "Write report"));
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));
    let before = fingerprint(dir.path());

    for args in [
        vec!["add", "-"],
        vec!["task", "add", "-"],
        vec!["edit", &gym, "-"],
        vec!["task", "edit", &report, "-"],
    ] {
        let run = diurna_stdin(dir.path(), &args, "one\ntwo\n").expect_code(2);
        assert!(run.stderr.contains("one line"), "{args:?}: {}", run.stderr);
        assert!(run.stderr.contains("diurna help"), "{}", run.stderr);
    }

    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn a_stdin_usage_error_is_a_json_usage_error_with_json() {
    let dir = folder();

    let run = diurna_stdin(dir.path(), &["task", "add", "-", "--json"], "a\nb\n").expect_code(2);

    assert_eq!(error_of(&run)["code"], "usage");
    assert!(run.stdout.is_empty());
}

#[test]
fn stdin_is_read_only_for_a_lone_dash() {
    let dir = folder();

    // Words are words, even when something is waiting on stdin.
    diurna_stdin(dir.path(), &["task", "add", "Buy", "milk"], "ignored\n").ok();
    diurna_stdin(
        dir.path(),
        &["task", "add", "Buy", "-", "bread"],
        "ignored\n",
    )
    .ok();

    let texts: Vec<String> = diurna(dir.path(), &["task", "list", "--json"]).ok().json()["todos"]
        .as_array()
        .expect("todos")
        .iter()
        .map(|t| t["text"].as_str().expect("text").to_owned())
        .collect();
    assert_eq!(texts, ["Buy milk", "Buy - bread"]);
}

#[test]
fn a_dash_after_double_dash_is_the_text_not_stdin() {
    let dir = folder();

    diurna_stdin(dir.path(), &["task", "add", "--", "-"], "ignored\n").ok();

    let listed = diurna(dir.path(), &["task", "list", "--json"]).ok().json();
    assert_eq!(listed["todos"][0]["text"], "-");
}

#[test]
fn nothing_waits_for_an_open_stdin_unless_the_line_is_a_dash() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));
    let report = short(&todo_id(dir.path(), "Write report"));

    for args in [
        vec!["add", "Lunch 2026-12-11 noon"],
        vec!["add", "--dry-run", "Lunch 2026-12-11 noon"],
        vec!["task", "add", "Buy milk"],
        vec!["edit", &gym, "4pm"],
        vec!["edit", &gym, "2026-12-11", "4pm"],
        vec!["task", "edit", &report, "Write more"],
        vec!["task", "done", &report],
        vec!["search", "gym"],
        vec!["day", "2026-12-10"],
        vec!["task", "list"],
    ] {
        diurna_open_stdin(dir.path(), &args).ok();
    }
}

#[test]
fn a_second_line_fails_at_once_even_if_standard_input_never_ends() {
    let dir = folder();

    let run =
        diurna_stdin_held_open(dir.path(), &["add", "-"], "Gym 3pm\nLunch noon\n").expect_code(2);

    assert!(run.stderr.contains("more than one line"), "{}", run.stderr);
    assert!(fingerprint(dir.path()).is_empty(), "nothing was created");
}

#[test]
fn an_id_that_is_too_short_fails_at_once_without_waiting_for_standard_input() {
    let dir = folder();

    for args in [
        &["edit", "ab", "-"][..],
        &["edit", "ab", "fri", "-"][..],
        &["edit", "--following", "ab", "fri", "-"][..],
        &["task", "edit", "ab", "-"][..],
    ] {
        // Standard input stays open and silent: a read would wait for it.
        let run = diurna_open_stdin(dir.path(), args).expect_code(1);
        assert!(
            run.stderr.contains("at least 4"),
            "{args:?}: {}",
            run.stderr
        );
    }
    assert!(fingerprint(dir.path()).is_empty(), "nothing was created");
}
