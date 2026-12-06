//! Usage, help and error output.

use crate::common::{diurna, diurna_env, folder};

#[test]
fn a_json_error_is_one_object_on_stderr_and_nothing_on_stdout() {
    let dir = folder();

    let run = diurna(dir.path(), &["task", "list", "--json"]).expect_code(1);

    assert!(run.stdout.is_empty(), "{}", run.stdout);
    let error: serde_json::Value = serde_json::from_str(&run.stderr).expect("one JSON object");
    assert_eq!(error["error"]["code"], "no_database");
    assert!(error["error"]["message"]
        .as_str()
        .expect("message")
        .contains("no Diurna database"));
    assert_eq!(run.stderr.trim().lines().count(), 1);
}

#[test]
fn a_json_usage_error_has_the_usage_code() {
    let dir = folder();

    let run = diurna(dir.path(), &["frobnicate", "--json"]).expect_code(2);

    let error: serde_json::Value = serde_json::from_str(&run.stderr).expect("one JSON object");
    assert_eq!(error["error"]["code"], "usage");
    assert!(run.stdout.is_empty());
}

#[test]
fn an_unknown_command_is_exit_2_with_a_pointer_to_help_on_stderr() {
    let dir = folder();

    let run = diurna(dir.path(), &["frobnicate"]).expect_code(2);

    assert!(run.stdout.is_empty());
    assert!(run.stderr.starts_with("diurna: "), "{}", run.stderr);
    assert!(run.stderr.contains("frobnicate"), "{}", run.stderr);
    assert!(run.stderr.contains("diurna help"), "{}", run.stderr);
}

#[test]
fn no_command_prints_the_usage_on_stderr_and_exits_2() {
    let run = diurna_env(None, &[]).expect_code(2);

    assert!(run.stdout.is_empty());
    assert!(run.stderr.contains("Usage:"), "{}", run.stderr);
}

#[test]
fn help_goes_to_stdout_and_exits_0_in_every_spelling() {
    for args in [&["help"][..], &["--help"], &["-h"], &["day", "--help"]] {
        let run = diurna_env(None, args).ok();
        assert!(run.stdout.contains("Usage:"), "{args:?}: {}", run.stdout);
        assert!(run.stdout.contains("task add"), "{args:?}: {}", run.stdout);
        assert!(run.stderr.is_empty(), "{args:?}: {}", run.stderr);
    }
}

#[test]
fn version_prints_the_name_and_number() {
    for flag in ["--version", "-V"] {
        let run = diurna_env(None, &[flag]).ok();
        assert_eq!(
            run.stdout,
            format!("diurna {}\n", env!("CARGO_PKG_VERSION"))
        );
    }
}

#[test]
fn usage_mistakes_exit_2_and_touch_nothing() {
    let parent = folder();
    let dir = parent.path().join("untouched");
    for args in [
        &["task"][..],
        &["task", "frob"],
        &["task", "add"],
        &["add"],
        &["add", "--dry-run"],
        &["undo"],
        &["undo", "soon"],
        &["day", "today", "tomorrow"],
        &["day", "--bogus"],
        &["task", "list", "--dry-run"],
        &["--data-dir"],
    ] {
        let run = diurna(&dir, args).expect_code(2);
        assert!(
            run.stderr.starts_with("diurna: "),
            "{args:?}: {}",
            run.stderr
        );
        assert!(!dir.exists(), "{args:?} created the folder");
    }
}

#[test]
fn double_dash_ends_the_options_so_text_may_look_like_one() {
    let dir = folder();

    diurna(dir.path(), &["task", "add", "--", "--json", "is", "text"]).ok();

    let listed = diurna(dir.path(), &["task", "list"]).ok();
    assert!(
        listed.stdout.contains("--json is text"),
        "{}",
        listed.stdout
    );
}

#[test]
fn options_may_come_anywhere() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Seed"]).ok();

    let json = diurna(dir.path(), &["task", "--json", "list"]).ok().json();

    assert_eq!(json["todos"].as_array().expect("todos").len(), 1);
}

#[test]
fn a_mistyped_command_names_the_nearest_one_and_lists_the_commands() {
    let dir = folder();

    let run = diurna(dir.path(), &["tsk", "list"]).expect_code(2);

    assert!(run.stderr.contains("unknown command tsk"), "{}", run.stderr);
    assert!(run.stderr.contains("did you mean task?"), "{}", run.stderr);
    assert!(run.stderr.contains("day, week, task"), "{}", run.stderr);
}

#[test]
fn a_mistyped_task_command_names_the_nearest_one() {
    let dir = folder();

    let run = diurna(dir.path(), &["task", "lsit"]).expect_code(2);

    assert!(
        run.stderr.contains("unknown task command lsit"),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("did you mean list?"), "{}", run.stderr);
}

#[test]
fn a_word_with_a_dash_is_not_taken_for_text() {
    let parent = folder();
    let dir = parent.path().join("untouched");

    let run = diurna(&dir, &["task", "add", "Buy", "milk", "-urgent"]).expect_code(2);

    assert!(
        run.stderr
            .contains("unknown option -urgent (put -- before words that start with a dash)"),
        "{}",
        run.stderr
    );
    assert!(!dir.exists());
}

#[test]
fn a_help_flag_among_the_words_of_a_write_command_is_a_usage_error_that_writes_nothing() {
    let parent = folder();
    let dir = parent.path().join("untouched");
    for args in [
        &["add", "Fix", "the", "-h", "flag"][..],
        &["add", "Fix", "--help"],
        &["task", "add", "Fix", "the", "-h", "flag"],
        &["edit", "abcd1234", "Fix", "--help"],
        &["task", "edit", "abcd1234", "Fix", "-h"],
    ] {
        let run = diurna(&dir, args).expect_code(2);

        assert!(run.stdout.is_empty(), "{args:?}: {}", run.stdout);
        assert!(
            run.stderr
                .contains("put -- before words that start with a dash"),
            "{args:?}: {}",
            run.stderr
        );
        assert!(!dir.exists(), "{args:?} created the folder");
    }
}

#[test]
fn a_help_flag_alone_after_a_write_command_is_still_help() {
    for args in [
        &["add", "--help"][..],
        &["task", "add", "-h"],
        &["edit", "-h"],
    ] {
        let run = diurna_env(None, args).ok();

        assert!(run.stdout.contains("Usage:"), "{args:?}: {}", run.stdout);
    }
}

#[test]
fn a_help_flag_after_double_dash_is_text() {
    let dir = folder();

    diurna(
        dir.path(),
        &["task", "add", "--", "Fix", "the", "-h", "flag"],
    )
    .ok();

    let listed = diurna(dir.path(), &["task", "list"]).ok();
    assert!(
        listed.stdout.contains("Fix the -h flag"),
        "{}",
        listed.stdout
    );
}

#[test]
fn not_found_says_where_the_ids_are() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Pack bag"]).ok();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();

    let todo = diurna(dir.path(), &["task", "done", "ffff"]).expect_code(1);
    let item = diurna(dir.path(), &["delete", "ffff"]).expect_code(1);

    assert!(
        todo.stderr
            .contains("no todo has an id starting with `ffff` (task list shows the ids)"),
        "{}",
        todo.stderr
    );
    assert!(
        item.stderr
            .contains("no item has an id starting with `ffff` (day or week shows the ids)"),
        "{}",
        item.stderr
    );
}
