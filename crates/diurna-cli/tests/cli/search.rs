//! `diurna search TEXT...`: the app's search from a terminal, read-only.

use crate::common::{diurna, fingerprint, folder, item_id, short, todo_id};

/// A folder with a one-off "Gym" (Thu 2026-12-10, 3–4pm) that has a note, a
/// todo "Gym bag" and an unrelated todo; returns the folder.
fn seeded() -> tempfile::TempDir {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["task", "add", "Pack the gym bag"]).ok();
    diurna(dir.path(), &["task", "add", "Write report"]).ok();
    let gym = item_id(dir.path(), "2026-12-10", "Gym");
    // There is no command line way to write a note yet.
    let mut store =
        diurna_store::Store::open(dir.path().join("diurna.sqlite")).expect("the database");
    store
        .set_note(&gym, None, "Bring a towel and water")
        .expect("a note");
    dir
}

#[test]
fn an_item_hit_is_its_date_range_title_and_short_id() {
    let dir = seeded();
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));

    let found = diurna(dir.path(), &["search", "gym"]).ok();

    let line = found
        .stdout
        .lines()
        .find(|l| l.contains("3–4pm"))
        .unwrap_or_else(|| panic!("no item line in {}", found.stdout));
    assert_eq!(line, format!("Thu, Dec 10, 2026  3–4pm  Gym  {gym}"));
}

#[test]
fn a_todo_hit_is_a_checkbox_its_text_and_short_id() {
    let dir = seeded();
    let bag = short(&todo_id(dir.path(), "Pack the gym bag"));

    let found = diurna(dir.path(), &["search", "gym"]).ok();

    assert!(
        found
            .stdout
            .lines()
            .any(|l| l == format!("[ ] Pack the gym bag  {bag}")),
        "{}",
        found.stdout
    );
}

#[test]
fn a_note_hit_shows_its_snippet_before_the_id() {
    let dir = seeded();
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));

    let found = diurna(dir.path(), &["search", "towel"]).ok();

    assert_eq!(found.stdout.lines().count(), 1, "{}", found.stdout);
    let line = found.stdout.lines().next().expect("a line");
    assert!(
        line.starts_with("Thu, Dec 10, 2026  3–4pm  Gym  note: ") && line.contains("towel"),
        "{line}"
    );
    assert!(line.ends_with(&gym), "{line}");
}

#[test]
fn a_done_todo_is_checked() {
    let dir = seeded();
    let bag = short(&todo_id(dir.path(), "Pack the gym bag"));
    diurna(dir.path(), &["task", "done", &bag]).ok();

    let found = diurna(dir.path(), &["search", "gym bag"]).ok();

    assert_eq!(
        found.stdout.trim_end(),
        format!("[x] Pack the gym bag  {bag}")
    );
}

#[test]
fn unquoted_words_are_one_query() {
    let dir = seeded();

    let found = diurna(dir.path(), &["search", "write", "report"]).ok();

    assert!(
        found.stdout.starts_with("[ ] Write report  "),
        "{}",
        found.stdout
    );
    assert_eq!(found.stdout.lines().count(), 1, "{}", found.stdout);
}

#[test]
fn no_hits_says_no_matches_and_exits_0() {
    let dir = seeded();

    let found = diurna(dir.path(), &["search", "zebra"]).ok();

    assert_eq!(found.stdout, "No matches.\n");
    assert!(found.stderr.is_empty(), "{}", found.stderr);
}

#[test]
fn json_is_the_hits_as_the_ui_receives_them() {
    let dir = seeded();
    let gym_id = item_id(dir.path(), "2026-12-10", "Gym");
    let bag_id = todo_id(dir.path(), "Pack the gym bag");

    let found = diurna(dir.path(), &["search", "gym", "--json"]).ok().json();

    assert_eq!(found["query"], "gym");
    let hits = found["hits"].as_array().expect("a hits array");
    assert_eq!(hits.len(), 2, "{found}");
    let item = hits.iter().find(|h| h["type"] == "item").expect("an item");
    assert_eq!(item["item_id"], gym_id);
    assert_eq!(item["title"], "Gym");
    assert_eq!(item["date"], "2026-12-10");
    assert_eq!(item["start_min"], 900);
    assert_eq!(item["dur_min"], 60);
    assert_eq!(item["kind"]["type"], "one_off");
    assert_eq!(item["title_match"]["start"], 0);
    let todo = hits.iter().find(|h| h["type"] == "todo").expect("a todo");
    assert_eq!(todo["todo"]["id"], bag_id);
    assert_eq!(todo["text_match"]["start"], 9);

    let none = diurna(dir.path(), &["search", "zebra", "--json"])
        .ok()
        .json();
    assert_eq!(none["hits"], serde_json::json!([]));
}

#[test]
fn search_changes_nothing_and_works_while_the_app_holds_the_folder() {
    let dir = seeded();
    let held = diurna_api::data_dir::lock_data_dir(dir.path()).expect("the folder is free");
    let before = fingerprint(dir.path());

    let found = diurna(dir.path(), &["search", "gym"]).ok();

    assert!(found.stdout.contains("Gym"), "{}", found.stdout);
    assert_eq!(fingerprint(dir.path()), before);
    drop(held);
}

#[test]
fn search_without_text_is_a_usage_error() {
    let dir = seeded();

    for args in [&["search"][..], &["search", ""], &["search", "  "]] {
        let run = diurna(dir.path(), args).expect_code(2);
        assert!(
            run.stderr.contains("search needs"),
            "{args:?}: {}",
            run.stderr
        );
    }
}

#[test]
fn search_in_a_folder_with_no_database_says_so() {
    let dir = folder();

    let run = diurna(dir.path(), &["search", "gym"]).expect_code(1);

    assert!(run.stderr.contains("no Diurna database"), "{}", run.stderr);
}
