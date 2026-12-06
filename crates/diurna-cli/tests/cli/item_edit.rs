//! `edit ID [DATE] LINE...` for calendar items: the line is read like
//! quick-add and the item takes only what the line states.

use std::path::Path;

use crate::common::{
    diurna, diurna_stdin, error_of, fingerprint, folder, item_id, release, rename_id, short,
    undo_step_of,
};
use diurna_api::data_dir::lock_data_dir;

/// The occurrence titled `title` on `date`, from `day --json`.
#[track_caller]
fn occurrence(dir: &Path, date: &str, title: &str) -> serde_json::Value {
    let day = diurna(dir, &["day", date, "--json"]).ok().json();
    day["occurrences"]
        .as_array()
        .and_then(|found| found.iter().find(|o| o["title"] == title))
        .cloned()
        .unwrap_or_else(|| panic!("no {title:?} on {date} in {day}"))
}

/// `(start, end)` of the planned span of an occurrence, in minutes.
fn span(occurrence: &serde_json::Value) -> (i64, i64) {
    (
        occurrence["planned"]["start"].as_i64().expect("start"),
        occurrence["planned"]["end"].as_i64().expect("end"),
    )
}

/// Whether `day` lists an item titled `title`.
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
fn a_line_with_only_title_words_keeps_the_start_and_the_length() {
    let (dir, id) = gym();

    let edited = diurna(dir.path(), &["edit", &short(&id), "Lifting"]).ok();

    assert_eq!(edited.stdout, "Edited Lifting, Thu, Dec 10, 3\u{2013}4pm\n");
    let after = occurrence(dir.path(), "2026-12-10", "Lifting");
    assert_eq!(span(&after), (900, 960));
    assert_eq!(after["item_id"], id.as_str());
    assert!(!has(dir.path(), "2026-12-10", "Gym"));
}

#[test]
fn a_line_with_only_a_time_keeps_the_title_and_the_length() {
    let (dir, id) = gym();

    diurna(dir.path(), &["edit", &short(&id), "4pm"]).ok();

    let after = occurrence(dir.path(), "2026-12-10", "Gym");
    assert_eq!(
        span(&after),
        (960, 1020),
        "moved an hour, still an hour long"
    );
}

#[test]
fn a_line_with_only_a_length_keeps_the_title_and_the_start() {
    let (dir, id) = gym();

    diurna(dir.path(), &["edit", &short(&id), "90m"]).ok();

    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-10", "Gym")),
        (900, 990)
    );
}

#[test]
fn a_range_sets_the_start_and_the_end() {
    let (dir, id) = gym();

    diurna(dir.path(), &["edit", &short(&id), "2pm-2:30pm"]).ok();

    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-10", "Gym")),
        (840, 870)
    );
}

#[test]
fn a_range_that_crosses_midnight_is_kept_as_one_item_of_that_length() {
    let (dir, id) = gym();

    diurna(dir.path(), &["edit", &short(&id), "11pm-1am"]).ok();

    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-10", "Gym")),
        (1380, 1500)
    );
}

#[test]
fn a_date_in_the_line_moves_a_one_off_and_keeps_the_rest() {
    let (dir, id) = gym();

    let edited = diurna(dir.path(), &["edit", &short(&id), "2026-12-11", "--json"])
        .ok()
        .json();

    assert_eq!(edited["item_id"], id.as_str(), "a one-off moves in place");
    assert_eq!(edited["date"], "2026-12-11");
    assert!(!has(dir.path(), "2026-12-10", "Gym"));
    let moved = occurrence(dir.path(), "2026-12-11", "Gym");
    assert_eq!(span(&moved), (900, 960));
}

#[test]
fn a_title_a_time_and_a_date_together_are_one_undo_step() {
    let (dir, id) = gym();

    let edited = diurna(
        dir.path(),
        &["edit", &short(&id), "Lifting 2026-12-12 6pm 45m", "--json"],
    )
    .ok()
    .json();

    let moved = occurrence(dir.path(), "2026-12-12", "Lifting");
    assert_eq!(span(&moved), (1080, 1125));
    diurna(dir.path(), &["undo", &undo_step_of(&edited).to_string()]).ok();
    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-10", "Gym")),
        (900, 960),
        "title, time, length and date all came back"
    );
    assert!(!has(dir.path(), "2026-12-12", "Lifting"));
}

#[test]
fn the_json_names_the_item_the_step_and_the_new_values() {
    let (dir, id) = gym();

    let edited = diurna(dir.path(), &["edit", &short(&id), "Lifting 4pm", "--json"])
        .ok()
        .json();

    assert_eq!(edited["item_id"], id.as_str());
    assert_eq!(edited["changed"], true);
    assert_eq!(edited["scope"], "item");
    assert_eq!(edited["title"], "Lifting");
    assert_eq!(edited["date"], "2026-12-10");
    assert_eq!(edited["start_min"], 960);
    assert_eq!(edited["dur_min"], 60);
    assert!(edited["undo_step"].is_i64(), "{edited}");
}

#[test]
fn a_day_of_a_series_with_a_date_becomes_its_own_item_and_the_others_stay() {
    let (dir, series) = standup();

    let edited = diurna(
        dir.path(),
        &["edit", &short(&series), "2026-12-10", "10am", "--json"],
    )
    .ok()
    .json();

    assert_ne!(edited["item_id"], series.as_str(), "a copy of that day");
    assert_eq!(edited["from_id"], series.as_str());
    assert_eq!(edited["scope"], "occurrence");
    let changed = occurrence(dir.path(), "2026-12-10", "Standup");
    assert_eq!(span(&changed), (600, 630), "the length is kept");
    assert_eq!(changed["item_id"], edited["item_id"]);
    assert_eq!(changed["recurring"], false);
    for date in ["2026-12-09", "2026-12-11"] {
        let other = occurrence(dir.path(), date, "Standup");
        assert_eq!(span(&other), (540, 570), "{date} is unchanged");
        assert_eq!(other["recurring"], true, "{date}");
    }
}

#[test]
fn a_day_of_a_series_can_be_edited_and_moved_to_another_day_in_one_step() {
    let (dir, series) = standup();

    let edited = diurna(
        dir.path(),
        &[
            "edit",
            &short(&series),
            "2026-12-10",
            "Retro 2026-12-14",
            "--json",
        ],
    )
    .ok()
    .json();

    assert_eq!(edited["date"], "2026-12-14");
    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-14", "Retro")),
        (540, 570)
    );
    assert!(
        !has(dir.path(), "2026-12-10", "Standup"),
        "the day it left has no standup"
    );
    diurna(dir.path(), &["undo", &undo_step_of(&edited).to_string()]).ok();
    assert!(has(dir.path(), "2026-12-10", "Standup"));
    assert!(!has(dir.path(), "2026-12-14", "Retro"));
}

#[test]
fn a_series_without_a_date_is_refused_and_changes_nothing() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let run = diurna(dir.path(), &["edit", &short(&series), "10am", "--json"]).expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    let message = error["message"].as_str().expect("message");
    assert!(
        message.contains("--series") && message.contains("DATE"),
        "{message}"
    );
    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-09", "Standup")),
        (540, 570)
    );
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn with_series_every_day_of_the_series_takes_the_edit() {
    let (dir, series) = standup();

    let edited = diurna(
        dir.path(),
        &["edit", "--series", &short(&series), "Sync 10am", "--json"],
    )
    .ok()
    .json();

    assert_eq!(edited["item_id"], series.as_str());
    assert_eq!(edited["scope"], "series");
    for date in ["2026-12-09", "2026-12-10", "2026-12-20"] {
        let day = occurrence(dir.path(), date, "Sync");
        assert_eq!(span(&day), (600, 630), "{date}");
        assert_eq!(day["recurring"], true, "{date}");
    }
    let human = diurna(
        dir.path(),
        &["edit", "--series", &short(&series), "Standup"],
    )
    .ok();
    assert_eq!(
        human.stdout,
        "Edited Standup, every day, 10\u{2013}10:30am\n"
    );
    diurna(dir.path(), &["undo", &undo_step_of(&edited).to_string()]).expect_code(1);
}

#[test]
fn with_series_one_undo_step_restores_every_day() {
    let (dir, series) = standup();
    let edited = diurna(
        dir.path(),
        &["edit", "--series", &short(&series), "Sync 10am", "--json"],
    )
    .ok()
    .json();

    diurna(dir.path(), &["undo", &undo_step_of(&edited).to_string()]).ok();

    for date in ["2026-12-09", "2026-12-15"] {
        assert_eq!(span(&occurrence(dir.path(), date, "Standup")), (540, 570));
    }
}

#[test]
fn with_series_a_date_in_the_line_is_refused_and_changes_nothing() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let run = diurna(
        dir.path(),
        &[
            "edit",
            "--series",
            &short(&series),
            "10am 2026-12-12",
            "--json",
        ],
    )
    .expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    assert!(
        error["message"].as_str().expect("message").contains("move"),
        "{error}"
    );
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn with_series_and_a_leading_date_is_a_usage_mistake() {
    let (dir, series) = standup();

    let run = diurna(
        dir.path(),
        &["edit", "--series", &short(&series), "2026-12-10", "10am"],
    )
    .expect_code(2);

    assert!(run.stderr.contains("--series"), "{}", run.stderr);
    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-09", "Standup")),
        (540, 570)
    );
}

#[test]
fn with_series_on_a_one_off_edits_it_like_any_other() {
    let (dir, id) = gym();

    diurna(
        dir.path(),
        &["edit", "--series", &short(&id), "Lifting 2026-12-11"],
    )
    .ok();

    assert!(has(dir.path(), "2026-12-11", "Lifting"));
}

#[test]
fn a_day_the_series_does_not_have_is_not_an_occurrence() {
    let dir = folder();
    diurna(dir.path(), &["add", "Standup 2026-12-09 9am 30m weekly"]).ok();
    let series = item_id(dir.path(), "2026-12-09", "Standup");

    let run = diurna(
        dir.path(),
        &["edit", &short(&series), "2026-12-10", "10am", "--json"],
    )
    .expect_code(1);

    assert_eq!(error_of(&run)["code"], "not_an_occurrence");
}

#[test]
fn a_leading_date_on_a_one_off_is_part_of_the_line() {
    let (dir, id) = gym();

    // Its own date changes nothing but the time.
    diurna(dir.path(), &["edit", &short(&id), "2026-12-10", "4pm"]).ok();
    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-10", "Gym")),
        (960, 1020)
    );
    // Another date moves it, with the rest of the line.
    diurna(dir.path(), &["edit", &short(&id), "2026-12-11", "90m"]).ok();
    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-11", "Gym")),
        (960, 1050)
    );
    assert!(!has(dir.path(), "2026-12-10", "Gym"));
}

#[test]
fn a_slash_command_is_refused_because_it_would_change_the_type() {
    let (dir, id) = gym();
    let before = fingerprint(dir.path());

    for line in [
        "/block Deep work",
        "/sleep 11pm",
        "/todo Buy milk",
        "/run 6pm",
    ] {
        let run = diurna(dir.path(), &["edit", &short(&id), line, "--json"]).expect_code(1);
        let error = error_of(&run);
        assert_eq!(error["code"], "invalid", "{line}");
        assert!(
            error["message"]
                .as_str()
                .expect("message")
                .contains("use the app to change an item's type"),
            "{line}: {error}"
        );
    }

    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn a_repeat_in_the_line_is_refused_because_edit_cannot_change_it() {
    let (dir, id) = gym();

    let run = diurna(dir.path(), &["edit", &short(&id), "daily", "--json"]).expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    assert!(
        error["message"]
            .as_str()
            .expect("message")
            .contains("repeat"),
        "{error}"
    );
    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-10", "Gym")),
        (900, 960)
    );
}

#[test]
fn an_edit_that_changes_nothing_says_so_and_records_no_step() {
    let (dir, id) = gym();
    let newest = diurna(dir.path(), &["edit", &short(&id), "Lifting", "--json"])
        .ok()
        .json();

    let same = diurna(
        dir.path(),
        &["edit", &short(&id), "Lifting 2026-12-10 3pm 1h", "--json"],
    )
    .ok()
    .json();

    assert_eq!(same["changed"], false, "{same}");
    assert!(same["undo_step"].is_null(), "{same}");
    assert_eq!(same["item_id"], id.as_str());
    let human = diurna(dir.path(), &["edit", &short(&id), "3pm"]).ok();
    assert_eq!(
        human.stdout,
        "Unchanged: Lifting, Thu, Dec 10, 3\u{2013}4pm\n"
    );
    // The step of the first edit is still the newest, so it can be undone.
    diurna(dir.path(), &["undo", &undo_step_of(&newest).to_string()]).ok();
    assert!(has(dir.path(), "2026-12-10", "Gym"));
}

#[test]
fn an_edit_of_a_series_day_that_changes_nothing_does_not_make_a_copy() {
    let (dir, series) = standup();

    let same = diurna(
        dir.path(),
        &["edit", &short(&series), "2026-12-10", "9am", "--json"],
    )
    .ok()
    .json();

    assert_eq!(same["changed"], false, "{same}");
    assert_eq!(same["item_id"], series.as_str());
    assert_eq!(
        occurrence(dir.path(), "2026-12-10", "Standup")["recurring"],
        true
    );
}

#[test]
fn undo_of_the_step_restores_the_item_as_it_was() {
    let (dir, id) = gym();
    let edited = diurna(
        dir.path(),
        &["edit", &short(&id), "Lifting 5pm 2h", "--json"],
    )
    .ok()
    .json();

    let undone = diurna(dir.path(), &["undo", &undo_step_of(&edited).to_string()]).ok();

    assert!(undone.stdout.starts_with("Undid: "), "{}", undone.stdout);
    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-10", "Gym")),
        (900, 960)
    );
}

#[test]
fn with_the_app_holding_the_folder_edit_works_as_a_guest() {
    let (dir, id) = gym();
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    diurna(dir.path(), &["edit", &short(&id), "Lifting"]).ok();

    assert_eq!(
        occurrence(dir.path(), "2026-12-10", "Lifting")["title"],
        "Lifting"
    );
    release(held, dir.path());
    diurna(dir.path(), &["edit", &short(&id), "Gym"]).ok();
}

#[test]
fn edit_in_an_empty_folder_says_there_is_no_database_and_creates_nothing() {
    let parent = folder();
    let dir = parent.path().join("empty");
    std::fs::create_dir(&dir).expect("folder");

    let run = diurna(&dir, &["edit", "abcd", "Lifting"]).expect_code(1);

    assert!(run.stderr.contains("no Diurna database"), "{}", run.stderr);
    assert_eq!(std::fs::read_dir(&dir).expect("readable").count(), 0);
}

#[test]
fn edit_finds_an_item_by_its_full_id_its_short_id_or_four_characters() {
    let (dir, id) = gym();
    let (short_id, four) = (short(&id), short(&id)[..4].to_owned());

    for given in [id.as_str(), &short_id, &four] {
        diurna(dir.path(), &["edit", given, "4pm"]).ok();
        diurna(dir.path(), &["edit", given, "3pm"]).ok();
    }

    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-10", "Gym")),
        (900, 960)
    );
}

#[test]
fn edit_with_too_short_unknown_or_ambiguous_ids_changes_nothing() {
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

    for (given, code, expect) in [
        ("abc", "invalid", "too short"),
        ("ffff", "not_found", "no item has an id starting with"),
        ("abcd", "invalid", "abcd1111"),
    ] {
        let run = diurna(dir.path(), &["edit", given, "Else", "--json"]).expect_code(1);
        let error = error_of(&run);
        assert_eq!(error["code"], code, "{given}");
        assert!(
            error["message"].as_str().expect("message").contains(expect),
            "{given}: {error}"
        );
    }
    assert!(has(dir.path(), "2026-12-10", "Gym") && has(dir.path(), "2026-12-10", "Lunch"));
}

#[test]
fn edit_usage_mistakes_exit_2_and_change_nothing() {
    let (dir, id) = gym();
    let before = fingerprint(dir.path());

    for (args, expect) in [
        (&["edit"][..], "edit needs the id of an item"),
        (&["edit", &id][..], "edit needs a line"),
        (&["add", "x", "--series"][..], "--series only applies to"),
    ] {
        let run = diurna(dir.path(), args).expect_code(2);
        assert!(run.stderr.contains(expect), "{args:?}: {}", run.stderr);
    }
    assert_eq!(fingerprint(dir.path()), before);
}

// --- edit --series ID DATE (D112): move a series' first day

#[test]
fn with_series_a_date_alone_moves_the_start_in_one_undo_step() {
    let (dir, series) = standup();

    let moved = diurna(
        dir.path(),
        &["edit", "--series", &short(&series), "2026-12-14", "--json"],
    )
    .ok()
    .json();

    assert_eq!(moved["scope"], "series");
    assert_eq!(moved["item_id"], series.as_str());
    assert_eq!(moved["changed"], true);
    assert_eq!(moved["starts"], "2026-12-14");
    assert!(moved["date"].is_null());
    assert!(!has(dir.path(), "2026-12-09", "Standup"));
    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-14", "Standup")),
        (540, 570)
    );

    diurna(dir.path(), &["undo", &undo_step_of(&moved).to_string()]).ok();

    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-09", "Standup")),
        (540, 570)
    );
}

#[test]
fn moving_a_series_says_where_it_starts_now() {
    let (dir, series) = standup();

    let moved = diurna(
        dir.path(),
        &["edit", "--series", &short(&series), "2026-12-14"],
    )
    .ok();

    assert_eq!(
        moved.stdout,
        "Moved Standup to start on Mon, Dec 14 (9\u{2013}9:30am, repeats daily)\n"
    );
}

#[test]
fn a_weekly_series_follows_the_new_weekday() {
    let dir = folder();
    diurna(dir.path(), &["add", "Review 2026-12-09 9am 30m weekly"]).ok();
    let series = item_id(dir.path(), "2026-12-09", "Review");

    diurna(
        dir.path(),
        &["edit", "--series", &short(&series), "2026-12-14"],
    )
    .ok();

    assert!(has(dir.path(), "2026-12-14", "Review"));
    assert!(has(dir.path(), "2026-12-21", "Review"));
    assert!(!has(dir.path(), "2026-12-16", "Review"));
}

#[test]
fn a_date_equal_to_the_start_is_unchanged_and_records_no_step() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let human = diurna(
        dir.path(),
        &["edit", "--series", &short(&series), "2026-12-09"],
    )
    .ok();
    let json = diurna(
        dir.path(),
        &["edit", "--series", &short(&series), "2026-12-09", "--json"],
    )
    .ok()
    .json();

    assert_eq!(human.stdout, "Unchanged: Standup starts on Wed, Dec 9\n");
    assert_eq!(json["changed"], false);
    assert!(json["undo_step"].is_null());
    assert_eq!(json["starts"], "2026-12-09");
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn a_date_with_a_time_equal_to_the_series_own_only_moves() {
    let (dir, series) = standup();

    let moved = diurna(
        dir.path(),
        &[
            "edit",
            "--series",
            &short(&series),
            "9am 2026-12-14",
            "--json",
        ],
    )
    .ok()
    .json();

    assert_eq!(moved["starts"], "2026-12-14");
    assert_eq!(
        span(&occurrence(dir.path(), "2026-12-14", "Standup")),
        (540, 570)
    );
}

#[test]
fn a_date_with_another_change_is_refused_and_asks_for_two_steps() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let run = diurna(
        dir.path(),
        &[
            "edit",
            "--series",
            &short(&series),
            "10am 2026-12-14",
            "--json",
        ],
    )
    .expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    assert!(
        error["message"]
            .as_str()
            .expect("message")
            .contains("in a step of its own"),
        "{error}"
    );
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn every_series_result_names_where_the_series_starts() {
    let (dir, series) = standup();

    let edited = diurna(
        dir.path(),
        &["edit", "--series", &short(&series), "Sync 10am", "--json"],
    )
    .ok()
    .json();

    assert_eq!(edited["starts"], "2026-12-09");
}

#[test]
fn the_refusals_point_to_type_and_repeat() {
    let (dir, id) = gym();

    let slash = diurna(dir.path(), &["edit", &short(&id), "/block Deep", "--json"]).expect_code(1);
    let repeat = diurna(dir.path(), &["edit", &short(&id), "daily", "--json"]).expect_code(1);

    assert!(
        error_of(&slash)["message"]
            .as_str()
            .expect("message")
            .contains("`diurna type ID TYPE`"),
        "{slash:#?}"
    );
    assert!(
        error_of(&repeat)["message"]
            .as_str()
            .expect("message")
            .contains("`diurna repeat ID RULE`"),
        "{repeat:#?}"
    );
}

// --- edit --following ID DATE LINE (D113): that day and the ones after

#[test]
fn following_changes_that_day_and_the_later_ones_and_leaves_the_earlier() {
    let (dir, series) = standup();

    let edited = diurna(
        dir.path(),
        &[
            "edit",
            "--following",
            &short(&series),
            "2026-12-11",
            "10am",
            "--json",
        ],
    )
    .ok()
    .json();

    assert_eq!(edited["scope"], "following");
    assert_eq!(edited["from_id"], series.as_str());
    assert_ne!(edited["item_id"], series.as_str(), "a series split off");
    assert_eq!(edited["date"], "2026-12-11");
    assert_eq!(edited["start_min"], 600);
    assert_eq!(edited["dur_min"], 30, "the length is kept");
    for date in ["2026-12-09", "2026-12-10"] {
        let before = occurrence(dir.path(), date, "Standup");
        assert_eq!(span(&before), (540, 570), "{date} is left alone");
        assert_eq!(before["item_id"], series.as_str(), "{date}");
    }
    for date in ["2026-12-11", "2026-12-12", "2026-12-20"] {
        let after = occurrence(dir.path(), date, "Standup");
        assert_eq!(span(&after), (600, 630), "{date}");
        assert_eq!(after["item_id"], edited["item_id"], "{date}");
        assert_eq!(after["recurring"], true, "{date}");
    }
}

#[test]
fn following_is_one_undo_step() {
    let (dir, series) = standup();
    let edited = diurna(
        dir.path(),
        &[
            "edit",
            "--following",
            &short(&series),
            "2026-12-11",
            "Sync 10am",
            "--json",
        ],
    )
    .ok()
    .json();

    diurna(dir.path(), &["undo", &undo_step_of(&edited).to_string()]).ok();

    for date in ["2026-12-09", "2026-12-11", "2026-12-20"] {
        let back = occurrence(dir.path(), date, "Standup");
        assert_eq!(span(&back), (540, 570), "{date}");
        assert_eq!(back["item_id"], series.as_str(), "{date}");
    }
    assert!(!has(dir.path(), "2026-12-11", "Sync"));
}

#[test]
fn following_from_the_first_day_edits_the_series_itself() {
    let (dir, series) = standup();

    let edited = diurna(
        dir.path(),
        &[
            "edit",
            "--following",
            &short(&series),
            "2026-12-09",
            "Sync",
            "--json",
        ],
    )
    .ok()
    .json();

    assert_eq!(edited["item_id"], series.as_str());
    assert_eq!(edited["scope"], "following");
    assert!(has(dir.path(), "2026-12-09", "Sync"));
    assert!(has(dir.path(), "2026-12-20", "Sync"));
}

#[test]
fn following_says_which_days_it_changed() {
    let (dir, series) = standup();

    let run = diurna(
        dir.path(),
        &["edit", "--following", &short(&series), "2026-12-11", "10am"],
    )
    .ok();

    assert_eq!(
        run.stdout,
        "Edited Standup, from Fri, Dec 11 on, 10\u{2013}10:30am\n"
    );
}

#[test]
fn following_with_nothing_to_change_is_unchanged_and_splits_nothing() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let human = diurna(
        dir.path(),
        &["edit", "--following", &short(&series), "2026-12-11", "9am"],
    )
    .ok();
    let json = diurna(
        dir.path(),
        &[
            "edit",
            "--following",
            &short(&series),
            "2026-12-11",
            "9am",
            "--json",
        ],
    )
    .ok()
    .json();

    assert_eq!(
        human.stdout,
        "Unchanged: Standup, from Fri, Dec 11 on, 9\u{2013}9:30am\n"
    );
    assert_eq!(json["changed"], false);
    assert!(json["undo_step"].is_null());
    assert_eq!(json["item_id"], series.as_str());
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn a_date_in_the_line_is_refused_with_following_and_changes_nothing() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let run = diurna(
        dir.path(),
        &[
            "edit",
            "--following",
            &short(&series),
            "2026-12-11",
            "Retro 2026-12-14",
            "--json",
        ],
    )
    .expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    assert!(
        error["message"]
            .as_str()
            .expect("message")
            .starts_with("--following changes that day and the ones after in place"),
        "{error}"
    );
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn the_line_may_name_the_day_it_already_has() {
    let (dir, series) = standup();

    let run = diurna(
        dir.path(),
        &[
            "edit",
            "--following",
            &short(&series),
            "2026-12-11",
            "Sync 2026-12-11",
        ],
    )
    .ok();

    assert!(
        run.stdout.starts_with("Edited Sync, from Fri, Dec 11 on"),
        "{}",
        run.stdout
    );
}

#[test]
fn following_a_day_the_series_does_not_have_is_not_an_occurrence() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let run = diurna(
        dir.path(),
        &[
            "edit",
            "--following",
            &short(&series),
            "2026-12-08",
            "10am",
            "--json",
        ],
    )
    .expect_code(1);

    assert_eq!(error_of(&run)["code"], "not_an_occurrence");
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn following_on_a_one_off_is_ignored() {
    let (dir, id) = gym();

    let edited = diurna(
        dir.path(),
        &[
            "edit",
            "--following",
            &short(&id),
            "2026-12-10",
            "90m",
            "--json",
        ],
    )
    .ok()
    .json();

    assert_eq!(edited["scope"], "item");
    assert_eq!(edited["item_id"], id.as_str());
    assert_eq!(edited["date"], "2026-12-10");
    assert_eq!(edited["dur_min"], 90);
}

#[test]
fn following_on_a_one_off_with_another_day_is_not_an_occurrence_and_changes_nothing() {
    let (dir, id) = gym();
    let before = fingerprint(dir.path());

    let run = diurna(
        dir.path(),
        &["edit", "--following", &short(&id), "fri", "10am", "--json"],
    )
    .expect_code(1);

    assert_eq!(error_of(&run)["code"], "not_an_occurrence", "{run:#?}");
    assert_eq!(fingerprint(dir.path()), before);
    assert!(has(dir.path(), "2026-12-10", "Gym"));
}

#[test]
fn the_json_carries_the_warnings_the_text_prints_on_stderr() {
    let (dir, id) = gym();

    let text = diurna(dir.path(), &["edit", &short(&id), "Plan", "/sleep"]).ok();
    let json = diurna(
        dir.path(),
        &["edit", &short(&id), "Plan", "/sleep", "now", "--json"],
    )
    .ok();

    assert!(
        text.stderr.contains("warning: Put /sleep first to use it"),
        "{text:#?}"
    );
    assert!(json.stderr.is_empty(), "{json:#?}");
    assert_eq!(
        json.json()["warnings"],
        serde_json::json!(["Put /sleep first to use it"])
    );
    let clean = diurna(dir.path(), &["edit", &short(&id), "Lifting", "--json"])
        .ok()
        .json();
    assert_eq!(clean["warnings"], serde_json::json!([]));
}

#[test]
fn following_reads_the_line_from_stdin() {
    let (dir, series) = standup();

    diurna_stdin(
        dir.path(),
        &["edit", "--following", &short(&series), "2026-12-11", "-"],
        "Sync 10am\n",
    )
    .ok();

    assert!(has(dir.path(), "2026-12-11", "Sync"));
    assert!(has(dir.path(), "2026-12-10", "Standup"));
}

#[test]
fn with_the_app_holding_the_folder_following_works_as_a_guest() {
    let (dir, series) = standup();
    let held = lock_data_dir(dir.path()).expect("the folder is free");
    let before = fingerprint(dir.path());

    diurna(
        dir.path(),
        &["edit", "--following", &short(&series), "2026-12-11", "10am"],
    )
    .ok();

    assert_ne!(fingerprint(dir.path()), before, "the guest's write landed");
    release(held, dir.path());
}

#[test]
fn following_usage_mistakes_exit_2_and_create_nothing() {
    let dir = folder();

    for (args, expect) in [
        (
            &["edit", "--following", "abcd1234", "10am"][..],
            "--following needs the DATE of the first day to change",
        ),
        (
            &["edit", "--following", "abcd1234", "fri"][..],
            "--following needs the DATE of the first day to change",
        ),
        (
            &["edit", "--following", "abcd1234", "Sync", "10am"][..],
            "--following needs the DATE of the first day to change",
        ),
        (
            &["edit", "--following", "--series", "abcd1234", "fri", "10am"][..],
            "--series and --following contradict each other",
        ),
        (
            &["edit", "--following", "abcd1234"][..],
            "edit needs a line",
        ),
    ] {
        let run = diurna(dir.path(), args).expect_code(2);
        assert!(run.stderr.contains(expect), "{args:?}: {}", run.stderr);
    }
    assert!(fingerprint(dir.path()).is_empty());
}
