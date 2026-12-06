//! `repeat ID RULE [DATE]`: an item's repeat changes through the call behind
//! the detail panel's repeat picker (D112).

use std::path::Path;

use crate::common::{diurna, error_of, fingerprint, folder, item_id, release, short, undo_step_of};
use diurna_api::data_dir::lock_data_dir;

/// Whether `date` lists an item titled `title`.
fn has(dir: &Path, date: &str, title: &str) -> bool {
    diurna(dir, &["day", date]).ok().stdout.contains(title)
}

/// A folder with a one-off "Gym" on Thu 2026-12-10, 3pm for an hour, and its
/// full id.
fn gym() -> (tempfile::TempDir, String) {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let id = item_id(dir.path(), "2026-12-10", "Gym");
    (dir, id)
}

/// A folder with a daily "Standup" from Wed 2026-12-09, 9 to 9:30am, and its
/// full id.
fn standup() -> (tempfile::TempDir, String) {
    let dir = folder();
    diurna(dir.path(), &["add", "Standup 2026-12-09 9am 30m daily"]).ok();
    let id = item_id(dir.path(), "2026-12-09", "Standup");
    (dir, id)
}

#[test]
fn a_one_off_made_weekly_repeats_from_its_own_day() {
    let (dir, id) = gym();

    let run = diurna(dir.path(), &["repeat", &short(&id), "weekly"]).ok();

    assert_eq!(run.stdout, "Gym repeats weekly from Thu, Dec 10\n");
    assert!(has(dir.path(), "2026-12-10", "Gym"));
    assert!(has(dir.path(), "2026-12-17", "Gym"));
    assert!(!has(dir.path(), "2026-12-11", "Gym"));
    assert!(!has(dir.path(), "2026-12-09", "Gym"));
}

#[test]
fn a_series_takes_a_new_rule_in_one_undo_step() {
    let (dir, series) = standup();

    let changed = diurna(dir.path(), &["repeat", &short(&series), "weekly", "--json"])
        .ok()
        .json();

    assert_eq!(changed["changed"], true);
    assert!(has(dir.path(), "2026-12-09", "Standup"));
    assert!(has(dir.path(), "2026-12-16", "Standup"));
    assert!(!has(dir.path(), "2026-12-10", "Standup"));
    diurna(dir.path(), &["undo", &undo_step_of(&changed).to_string()]).ok();
    assert!(has(dir.path(), "2026-12-10", "Standup"));
}

#[test]
fn the_words_for_a_rule_work_in_any_case() {
    for (word, in_week, off_day) in [
        ("weekdays", "2026-12-11", "2026-12-12"),
        ("Weekday", "2026-12-11", "2026-12-12"),
        ("DAILY", "2026-12-12", "2026-12-08"),
        ("everyday", "2026-12-12", "2026-12-08"),
    ] {
        let (dir, id) = gym();

        diurna(dir.path(), &["repeat", &short(&id), word]).ok();

        assert!(has(dir.path(), in_week, "Gym"), "{word}");
        assert!(!has(dir.path(), off_day, "Gym"), "{word}");
    }
}

#[test]
fn never_on_a_series_needs_the_day_to_keep() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let run = diurna(dir.path(), &["repeat", &short(&series), "never", "--json"]).expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    assert_eq!(
        error["message"],
        "Standup repeats; give the DATE of the day to keep (every other day goes)"
    );
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn never_with_a_day_keeps_only_that_day() {
    let (dir, series) = standup();

    let run = diurna(
        dir.path(),
        &["repeat", &short(&series), "none", "2026-12-10"],
    )
    .ok();

    assert_eq!(run.stdout, "Standup no longer repeats: kept Thu, Dec 10\n");
    assert!(has(dir.path(), "2026-12-10", "Standup"));
    for date in ["2026-12-09", "2026-12-11", "2026-12-20"] {
        assert!(!has(dir.path(), date, "Standup"), "{date}");
    }
}

#[test]
fn never_can_be_undone() {
    let (dir, series) = standup();
    let changed = diurna(
        dir.path(),
        &["repeat", &short(&series), "never", "2026-12-10", "--json"],
    )
    .ok()
    .json();

    diurna(dir.path(), &["undo", &undo_step_of(&changed).to_string()]).ok();

    assert!(has(dir.path(), "2026-12-09", "Standup"));
    assert!(has(dir.path(), "2026-12-20", "Standup"));
}

#[test]
fn never_on_a_day_the_series_lacks_is_not_an_occurrence() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let run = diurna(
        dir.path(),
        &["repeat", &short(&series), "never", "2026-12-08", "--json"],
    )
    .expect_code(1);

    assert_eq!(error_of(&run)["code"], "not_an_occurrence");
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn the_same_rule_is_unchanged_and_records_no_step() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let human = diurna(dir.path(), &["repeat", &short(&series), "daily"]).ok();
    let alias = diurna(
        dir.path(),
        &["repeat", &short(&series), "everyday", "--json"],
    )
    .ok()
    .json();

    assert_eq!(human.stdout, "Unchanged: Standup already repeats daily\n");
    assert_eq!(alias["changed"], false);
    assert!(alias["undo_step"].is_null());
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn never_on_a_one_off_is_unchanged() {
    let (dir, id) = gym();
    let before = fingerprint(dir.path());

    let human = diurna(dir.path(), &["repeat", &short(&id), "never"]).ok();
    let json = diurna(dir.path(), &["repeat", &short(&id), "never", "--json"])
        .ok()
        .json();

    assert_eq!(human.stdout, "Unchanged: Gym does not repeat\n");
    assert_eq!(json["changed"], false);
    assert!(json["recur"].is_null());
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn never_with_another_day_on_a_one_off_is_not_an_occurrence() {
    let (dir, id) = gym();

    let run = diurna(
        dir.path(),
        &["repeat", &short(&id), "never", "2026-12-11", "--json"],
    )
    .expect_code(1);

    assert_eq!(error_of(&run)["code"], "not_an_occurrence");
}

#[test]
fn the_json_names_the_item_the_rule_the_day_and_the_step() {
    let (dir, id) = gym();

    let set = diurna(dir.path(), &["repeat", &short(&id), "weekly", "--json"])
        .ok()
        .json();
    let ended = diurna(
        dir.path(),
        &["repeat", &short(&id), "never", "2026-12-17", "--json"],
    )
    .ok()
    .json();

    assert_eq!(set["id"], id.as_str());
    assert_eq!(set["title"], "Gym");
    assert_eq!(set["recur"], "weekly");
    assert_eq!(set["date"], "2026-12-10");
    assert_eq!(set["changed"], true);
    assert!(set["undo_step"].as_i64().is_some());
    assert_eq!(ended["id"], id.as_str());
    assert!(ended["recur"].is_null());
    assert_eq!(ended["date"], "2026-12-17");
    assert_eq!(ended["changed"], true);
    assert!(ended["undo_step"].as_i64().is_some());
}

#[test]
fn with_the_app_holding_the_folder_repeat_works_as_a_guest() {
    let (dir, id) = gym();
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    let set = diurna(dir.path(), &["repeat", &short(&id), "weekly", "--json"]).ok();
    assert_eq!(set.json()["changed"], true);

    release(held, dir.path());
    let again = diurna(dir.path(), &["repeat", &short(&id), "weekly", "--json"]).ok();
    assert_eq!(again.json()["changed"], false, "the guest's write is there");
}

#[test]
fn repeat_in_an_empty_folder_says_there_is_no_database_and_creates_nothing() {
    let dir = folder();

    let run = diurna(dir.path(), &["repeat", "abcd1234", "weekly", "--json"]).expect_code(1);

    assert_eq!(error_of(&run)["code"], "no_database");
    assert!(fingerprint(dir.path()).is_empty());
}

#[test]
fn repeat_usage_mistakes_exit_2_and_create_nothing() {
    let dir = folder();

    for (args, expect) in [
        (&["repeat"][..], "repeat needs the id of an item"),
        (&["repeat", "abcd1234"][..], "repeat needs the rule"),
        (
            &["repeat", "abcd1234", "weekly", "fri"][..],
            "a DATE only goes with never",
        ),
        (
            &["repeat", "abcd1234", "monthly"][..],
            "cannot read monthly as a repeat",
        ),
        (
            &["repeat", "abcd1234", "never", "fri", "x"][..],
            "at most one date",
        ),
    ] {
        let run = diurna(dir.path(), args).expect_code(2);
        assert!(run.stderr.contains(expect), "{args:?}: {}", run.stderr);
    }
    assert!(fingerprint(dir.path()).is_empty());
}

#[test]
fn an_id_that_is_too_short_is_refused_before_anything_is_opened() {
    let dir = folder();

    let run = diurna(dir.path(), &["repeat", "ab", "weekly"]).expect_code(1);

    assert!(run.stderr.contains("at least 4"), "{}", run.stderr);
    assert!(fingerprint(dir.path()).is_empty());
}

// --- repeat ID until DATE | never (D113): a series' last day

#[test]
fn until_sets_the_last_day_in_one_undo_step() {
    let (dir, series) = standup();

    let human = diurna(
        dir.path(),
        &["repeat", &short(&series), "until", "2026-12-31"],
    )
    .ok();

    assert_eq!(human.stdout, "Standup repeats daily until Thu, Dec 31\n");
    assert!(
        has(dir.path(), "2026-12-31", "Standup"),
        "the last day stays"
    );
    assert!(!has(dir.path(), "2027-01-01", "Standup"));
    assert!(has(dir.path(), "2026-12-09", "Standup"));
}

#[test]
fn until_can_be_undone() {
    let (dir, series) = standup();
    let set = diurna(
        dir.path(),
        &["repeat", &short(&series), "until", "2026-12-31", "--json"],
    )
    .ok()
    .json();

    diurna(dir.path(), &["undo", &undo_step_of(&set).to_string()]).ok();

    assert!(has(dir.path(), "2027-01-01", "Standup"));
}

#[test]
fn until_never_and_none_clear_the_end() {
    for word in ["never", "none", "NEVER"] {
        let (dir, series) = standup();
        let id = short(&series);
        diurna(dir.path(), &["repeat", &id, "until", "2026-12-31"]).ok();
        assert!(!has(dir.path(), "2027-01-01", "Standup"), "{word}");

        let cleared = diurna(dir.path(), &["repeat", &id, "until", word, "--json"])
            .ok()
            .json();
        assert_eq!(cleared["changed"], true, "{word}");
        assert!(cleared["until"].is_null(), "{word}");
        assert!(has(dir.path(), "2027-01-01", "Standup"), "{word}");

        diurna(dir.path(), &["undo", &undo_step_of(&cleared).to_string()]).ok();
        assert!(!has(dir.path(), "2027-01-01", "Standup"), "{word}");
    }
}

#[test]
fn clearing_says_there_is_no_end_date() {
    let (dir, series) = standup();
    let id = short(&series);
    diurna(dir.path(), &["repeat", &id, "until", "2026-12-31"]).ok();

    let run = diurna(dir.path(), &["repeat", &id, "until", "never"]).ok();

    assert_eq!(run.stdout, "Standup repeats daily with no end date\n");
}

#[test]
fn the_end_follows_the_rule_in_the_message() {
    let (dir, series) = standup();
    let id = short(&series);
    diurna(dir.path(), &["repeat", &id, "weekly"]).ok();

    let run = diurna(dir.path(), &["repeat", &id, "until", "2026-12-31"]).ok();

    assert_eq!(run.stdout, "Standup repeats weekly until Thu, Dec 31\n");
}

#[test]
fn until_the_first_day_leaves_only_that_day() {
    let (dir, series) = standup();

    diurna(
        dir.path(),
        &["repeat", &short(&series), "until", "2026-12-09"],
    )
    .ok();

    assert!(has(dir.path(), "2026-12-09", "Standup"));
    assert!(!has(dir.path(), "2026-12-10", "Standup"));
}

#[test]
fn until_on_a_one_off_is_refused_and_changes_nothing() {
    let (dir, id) = gym();
    let before = fingerprint(dir.path());

    for word in ["2026-12-31", "never"] {
        let run = diurna(
            dir.path(),
            &["repeat", &short(&id), "until", word, "--json"],
        )
        .expect_code(1);

        let error = error_of(&run);
        assert_eq!(error["code"], "invalid", "{word}");
        assert_eq!(
            error["message"],
            "Gym does not repeat; give it a repeat first (diurna repeat ID weekly)",
            "{word}"
        );
    }
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn an_end_before_the_first_day_is_the_apis_error_and_changes_nothing() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let run = diurna(
        dir.path(),
        &["repeat", &short(&series), "until", "2026-12-08", "--json"],
    )
    .expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    assert!(
        error["message"]
            .as_str()
            .expect("message")
            .contains("before its start"),
        "{error}"
    );
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn the_same_end_is_unchanged_and_records_no_step() {
    let (dir, series) = standup();
    let id = short(&series);
    diurna(dir.path(), &["repeat", &id, "until", "2026-12-31"]).ok();
    let before = fingerprint(dir.path());

    let human = diurna(dir.path(), &["repeat", &id, "until", "2026-12-31"]).ok();
    let json = diurna(
        dir.path(),
        &["repeat", &id, "until", "2026-12-31", "--json"],
    )
    .ok()
    .json();

    assert_eq!(
        human.stdout,
        "Unchanged: Standup already ends on Thu, Dec 31\n"
    );
    assert_eq!(json["changed"], false);
    assert!(json["undo_step"].is_null());
    assert_eq!(json["until"], "2026-12-31");
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn clearing_a_series_with_no_end_is_unchanged() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let human = diurna(dir.path(), &["repeat", &short(&series), "until", "none"]).ok();
    let json = diurna(
        dir.path(),
        &["repeat", &short(&series), "until", "never", "--json"],
    )
    .ok()
    .json();

    assert_eq!(human.stdout, "Unchanged: Standup has no end date\n");
    assert_eq!(json["changed"], false);
    assert!(json["undo_step"].is_null());
    assert!(json["until"].is_null());
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn the_until_json_names_the_item_the_rule_the_end_and_the_step() {
    let (dir, series) = standup();

    let set = diurna(
        dir.path(),
        &["repeat", &short(&series), "until", "2026-12-31", "--json"],
    )
    .ok()
    .json();

    assert_eq!(set["id"], series.as_str());
    assert_eq!(set["title"], "Standup");
    assert_eq!(set["recur"], "daily");
    assert_eq!(set["until"], "2026-12-31");
    assert_eq!(set["changed"], true);
    assert!(set["undo_step"].as_i64().is_some());
}

#[test]
fn with_the_app_holding_the_folder_until_works_as_a_guest() {
    let (dir, series) = standup();
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    let set = diurna(
        dir.path(),
        &["repeat", &short(&series), "until", "2026-12-31", "--json"],
    )
    .ok();
    assert_eq!(set.json()["changed"], true);

    release(held, dir.path());
    diurna(
        dir.path(),
        &["repeat", &short(&series), "until", "2026-12-31"],
    )
    .ok();
}

#[test]
fn until_in_an_empty_folder_says_there_is_no_database_and_creates_nothing() {
    let dir = folder();

    let run = diurna(
        dir.path(),
        &["repeat", "abcd1234", "until", "2026-12-31", "--json"],
    )
    .expect_code(1);

    assert_eq!(error_of(&run)["code"], "no_database");
    assert!(fingerprint(dir.path()).is_empty());
}

#[test]
fn until_usage_mistakes_exit_2_and_create_nothing() {
    let dir = folder();

    for (args, expect) in [
        (
            &["repeat", "abcd1234", "until"][..],
            "repeat ID until needs a DATE",
        ),
        (
            &["repeat", "abcd1234", "until", "fri", "sat"][..],
            "repeat ID until takes one DATE",
        ),
        (
            &["repeat", "abcd1234", "until", "someday"][..],
            "cannot read someday as a date",
        ),
        (
            &["repeat", "abcd1234", "until", "fri", "--series"][..],
            "--series only applies to",
        ),
        (
            &["repeat", "abcd1234", "until", "fri", "--following"][..],
            "--following only applies to type and edit",
        ),
    ] {
        let run = diurna(dir.path(), args).expect_code(2);
        assert!(run.stderr.contains(expect), "{args:?}: {}", run.stderr);
    }
    assert!(fingerprint(dir.path()).is_empty());
}
