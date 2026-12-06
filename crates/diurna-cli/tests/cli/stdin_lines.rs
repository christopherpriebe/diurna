//! Several lines from standard input as one undo step: `add --lines -` and
//! `task add --lines -` (D121).

use crate::common::{
    diurna, diurna_stdin, diurna_stdin_held_open, error_of, fingerprint, folder, release,
    undo_step_of,
};
use diurna_api::data_dir::lock_data_dir;

const THREE: &str = "Gym 2026-12-10 3pm 1h\nCall 2026-12-10 5pm 30m\nLunch 2026-12-11 noon\n";

fn day(dir: &std::path::Path, date: &str) -> serde_json::Value {
    diurna(dir, &["day", date, "--json"]).ok().json()["occurrences"].clone()
}

fn todos(dir: &std::path::Path) -> Vec<String> {
    diurna(dir, &["task", "list", "--json"]).ok().json()["todos"]
        .as_array()
        .expect("todos")
        .iter()
        .map(|t| t["text"].as_str().expect("text").to_owned())
        .collect()
}

#[test]
fn add_lines_adds_every_line_as_one_undo_step() {
    let dir = folder();

    let added = diurna_stdin(dir.path(), &["add", "--lines", "-", "--json"], THREE).ok();

    let json = added.json();
    let step = undo_step_of(&json);
    let entries = json["added"].as_array().expect("added");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[1]["line"], 2);
    assert_eq!(entries[1]["kind"], "item");
    assert_eq!(entries[1]["reading"]["title"], "Call");
    assert!(entries.iter().all(|e| e["id"].as_str().is_some()));
    assert_eq!(day(dir.path(), "2026-12-10").as_array().unwrap().len(), 2);
    assert_eq!(day(dir.path(), "2026-12-11").as_array().unwrap().len(), 1);

    diurna(dir.path(), &["undo", &step.to_string()]).ok();

    assert!(day(dir.path(), "2026-12-10").as_array().unwrap().is_empty());
    assert!(day(dir.path(), "2026-12-11").as_array().unwrap().is_empty());
}

#[test]
fn add_lines_text_says_one_line_per_input_line() {
    let dir = folder();

    let added = diurna_stdin(dir.path(), &["add", "--lines", "-"], THREE).ok();

    let lines: Vec<&str> = added.stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{}", added.stdout);
    assert!(
        lines[0].starts_with("Added Gym, Thu, Dec 10, 3–4pm"),
        "{lines:?}"
    );
    assert!(lines[1].starts_with("Added Call"), "{lines:?}");
}

#[test]
fn add_lines_with_a_bad_fifth_line_writes_nothing_and_names_line_5() {
    let dir = folder();
    // Physical lines: 1 Gym, 2 Call, 3 blank, 4 todo, 5 bad, 6 Lunch.
    let input = "Gym 2026-12-10 3pm 1h\r\nCall 2026-12-10 5pm 30m\r\n\r\n/todo Pack bag\n/run x\nLunch noon\n";

    let run = diurna_stdin(dir.path(), &["add", "--lines", "-"], input).expect_code(1);

    assert!(
        run.stderr.contains("line 5: /run is not a command"),
        "{}",
        run.stderr
    );
    assert!(run.stdout.is_empty());
    assert!(day(dir.path(), "2026-12-10").as_array().unwrap().is_empty());
    assert!(todos(dir.path()).is_empty());
    // No undo step was recorded.
    let undo = diurna(dir.path(), &["undo", "1", "--json"]).expect_code(1);
    assert_eq!(error_of(&undo)["code"], "undo_superseded");

    let json = diurna_stdin(dir.path(), &["add", "--lines", "-", "--json"], input).expect_code(1);
    let error = error_of(&json);
    assert_eq!(error["code"], "invalid");
    assert!(error["message"].as_str().unwrap().starts_with("line 5: "));
}

#[test]
fn add_lines_mixes_todo_lines() {
    let dir = folder();

    let added = diurna_stdin(
        dir.path(),
        &["add", "--lines", "-", "--json"],
        "Gym 2026-12-10 3pm 1h\n/todo Pack bag !high\n",
    )
    .ok()
    .json();

    assert_eq!(added["added"][0]["kind"], "item");
    assert_eq!(added["added"][1]["kind"], "todo");
    assert_eq!(todos(dir.path()), ["Pack bag"]);
    assert_eq!(day(dir.path(), "2026-12-10").as_array().unwrap().len(), 1);
    let step = undo_step_of(&added);
    diurna(dir.path(), &["undo", &step.to_string()]).ok();
    assert!(todos(dir.path()).is_empty());
    assert!(day(dir.path(), "2026-12-10").as_array().unwrap().is_empty());
}

#[test]
fn add_lines_dry_run_writes_nothing() {
    let dir = folder();

    let run = diurna_stdin(dir.path(), &["add", "--dry-run", "--lines", "-"], THREE).ok();

    assert_eq!(run.stdout.lines().count(), 3, "{}", run.stdout);
    assert!(
        run.stdout.lines().all(|l| l.starts_with("Would add ")),
        "{}",
        run.stdout
    );
    assert!(fingerprint(dir.path()).is_empty(), "nothing was created");

    let json = diurna_stdin(
        dir.path(),
        &["add", "--dry-run", "--lines", "-", "--json"],
        THREE,
    )
    .ok()
    .json();
    assert!(json["undo_step"].is_null());
    assert!(json["added"][0]["id"].is_null());
    assert_eq!(json["added"].as_array().unwrap().len(), 3);

    let bad = diurna_stdin(
        dir.path(),
        &["add", "--dry-run", "--lines", "-"],
        "Gym 3pm\n/run x\n",
    )
    .expect_code(1);
    assert!(bad.stderr.contains("line 2: "), "{}", bad.stderr);
}

#[test]
fn task_add_lines_adds_each_todo_json_has_ids_and_one_step() {
    let dir = folder();

    let added = diurna_stdin(
        dir.path(),
        &["task", "add", "--lines", "-", "--json"],
        "Write report due 2026-12-04 !high\n\nBuy milk\n",
    )
    .ok()
    .json();

    let entries = added["added"].as_array().expect("added");
    assert_eq!(entries.len(), 2);
    assert_eq!(
        (entries[0]["line"].as_i64(), entries[1]["line"].as_i64()),
        (Some(1), Some(3))
    );
    assert!(entries.iter().all(|e| e["id"].as_str().is_some()));
    assert_eq!(todos(dir.path()), ["Write report", "Buy milk"]);

    diurna(dir.path(), &["undo", &undo_step_of(&added).to_string()]).ok();
    assert!(todos(dir.path()).is_empty());

    let text = diurna_stdin(
        dir.path(),
        &["task", "add", "--lines", "-"],
        "Buy milk\nCall mum\n",
    )
    .ok();
    assert_eq!(text.stdout.lines().count(), 2, "{}", text.stdout);
    assert!(
        text.stdout.starts_with("Added todo: Buy milk"),
        "{}",
        text.stdout
    );
}

#[test]
fn task_add_lines_blank_todo_on_line_3_is_invalid_and_names_it() {
    let dir = folder();

    let run = diurna_stdin(
        dir.path(),
        &["task", "add", "--lines", "-", "--json"],
        "Buy milk\nCall mum\n!high\n",
    )
    .expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    assert!(
        error["message"].as_str().unwrap().starts_with("line 3: "),
        "{error}"
    );
    // Nothing was written, not even the database (the lines are planned first).
    assert_eq!(std::fs::read_dir(dir.path()).expect("readable").count(), 0);
}

#[test]
fn lines_empty_stdin_creates_no_database() {
    let dir = folder();

    for args in [
        &["add", "--lines", "-"][..],
        &["task", "add", "--lines", "-"],
    ] {
        for input in ["", "\n \r\n"] {
            let run = diurna_stdin(dir.path(), args, input).expect_code(2);
            assert!(
                run.stderr.contains("standard input is empty"),
                "{}",
                run.stderr
            );
        }
    }

    assert_eq!(std::fs::read_dir(dir.path()).expect("readable").count(), 0);
}

#[test]
fn lines_usage_mistakes_exit_2_and_create_nothing() {
    let dir = folder();

    for (args, expect) in [
        (
            &["add", "--lines", "Gym"][..],
            "--lines reads the lines from standard input",
        ),
        (
            &["add", "--lines", "--", "-"][..],
            "--lines reads the lines from standard input",
        ),
        (
            &["day", "--lines"][..],
            "--lines only applies to add and task add",
        ),
    ] {
        let run = diurna_stdin(dir.path(), args, "Gym\n").expect_code(2);
        assert!(run.stderr.contains(expect), "{args:?}: {}", run.stderr);
    }
    // Too many lines is a usage error before the folder is touched.
    let many = "Buy milk\n".repeat(1001);
    let run = diurna_stdin(dir.path(), &["task", "add", "--lines", "-"], &many).expect_code(2);
    assert!(
        run.stderr.contains("more than 1000 lines; split the input"),
        "{}",
        run.stderr
    );
    assert_eq!(std::fs::read_dir(dir.path()).expect("readable").count(), 0);
}

#[test]
fn lines_stop_at_the_1001st_even_if_standard_input_never_ends() {
    let dir = folder();
    let many = "Buy milk\n".repeat(1001);

    let run =
        diurna_stdin_held_open(dir.path(), &["task", "add", "--lines", "-"], &many).expect_code(2);

    assert!(
        run.stderr.contains("more than 1000 lines"),
        "{}",
        run.stderr
    );
}

#[test]
fn lines_with_the_app_holding_the_folder_are_added_as_a_guest() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Before"]).ok();
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    for args in [
        &["add", "--lines", "-"][..],
        &["task", "add", "--lines", "-"],
    ] {
        diurna_stdin(dir.path(), args, "Gym 2026-12-10 3pm\nCall noon\n").ok();
    }

    release(held, dir.path());
    // `add --lines` made the two items (Gym on the 10th, Call today),
    // `task add --lines` two todos beside the one that was there.
    assert_eq!(day(dir.path(), "2026-12-10").as_array().unwrap().len(), 1);
    assert_eq!(todos(dir.path()).len(), 3, "{:?}", todos(dir.path()));
    assert!(todos(dir.path()).contains(&"Before".to_owned()));
}

#[test]
fn without_lines_two_lines_are_still_a_usage_error() {
    let dir = folder();

    for args in [&["add", "-"][..], &["task", "add", "-"]] {
        let run = diurna_stdin(dir.path(), args, "one\ntwo\n").expect_code(2);
        assert!(run.stderr.contains("more than one line"), "{}", run.stderr);
    }
    assert_eq!(std::fs::read_dir(dir.path()).expect("readable").count(), 0);
}

#[test]
fn task_add_lines_bad_line_creates_no_database() {
    let dir = folder();

    let run = diurna_stdin(
        dir.path(),
        &["task", "add", "--lines", "-"],
        "Buy milk\n!high\n",
    )
    .expect_code(1);

    assert!(run.stderr.contains("line 2: "), "{}", run.stderr);
    assert_eq!(std::fs::read_dir(dir.path()).expect("readable").count(), 0);
}

#[test]
fn task_add_lines_bad_line_is_reported_while_the_app_holds_the_folder() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Before"]).ok();
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    let bad = diurna_stdin(
        dir.path(),
        &["task", "add", "--lines", "-"],
        "Buy milk\n!high\n",
    )
    .expect_code(1);
    assert!(bad.stderr.contains("line 2: "), "{}", bad.stderr);
    assert_eq!(todos(dir.path()), ["Before"], "the bad line wrote nothing");
    // Good lines are added as a guest.
    diurna_stdin(dir.path(), &["task", "add", "--lines", "-"], "Buy milk\n").ok();

    release(held, dir.path());
    let mut found = todos(dir.path());
    found.sort();
    assert_eq!(found, ["Before", "Buy milk"]);
}
