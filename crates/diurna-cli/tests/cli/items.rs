//! Items from the quick-add line, and reading a day or a week.

use crate::common::{diurna, fingerprint, folder, undo_step_of};

#[test]
fn add_creates_an_item_that_day_show_lists_in_json_and_human() {
    let dir = folder();

    let added = diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    assert!(
        added.stdout.starts_with("Added Gym, Thu, Dec 10, 3–4pm"),
        "{}",
        added.stdout
    );

    let json = diurna(dir.path(), &["day", "show", "2026-12-10", "--json"])
        .ok()
        .json();
    assert_eq!(json["date"], "2026-12-10");
    let occurrences = json["occurrences"].as_array().expect("occurrences");
    assert_eq!(occurrences.len(), 1);
    assert_eq!(occurrences[0]["title"], "Gym");
    assert_eq!(occurrences[0]["planned"]["start"], 900);
    assert_eq!(occurrences[0]["planned"]["end"], 960);

    let human = diurna(dir.path(), &["day", "show", "2026-12-10"]).ok();
    assert!(
        human.stdout.starts_with("Thu, Dec 10, 2026\n"),
        "{}",
        human.stdout
    );
    assert!(human.stdout.contains("3–4pm  Gym"), "{}", human.stdout);
}

#[test]
fn day_of_an_empty_calendar_says_nothing_is_planned() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Anything"]).ok();

    let human = diurna(dir.path(), &["day", "2026-12-10"]).ok();

    assert_eq!(human.stdout, "Thu, Dec 10, 2026\n  Nothing planned.\n");
}

#[test]
fn a_sleep_command_files_the_night_and_lists_it_with_its_type() {
    let dir = folder();

    diurna(dir.path(), &["add", "/sleep 2026-12-10 11pm 8h"]).ok();

    // Filed under the date it starts on (D52): the night of Dec 10 to 11.
    let day = diurna(dir.path(), &["day", "2026-12-10"]).ok();
    assert!(day.stdout.contains("11pm–7am"), "{}", day.stdout);
    assert!(day.stdout.contains("night"), "{}", day.stdout);
    // The next morning shows its tail, from the previous day.
    let next = diurna(dir.path(), &["day", "2026-12-11"]).ok();
    assert!(next.stdout.contains("(from Thu)"), "{}", next.stdout);
    let json = diurna(dir.path(), &["day", "2026-12-10", "--json"])
        .ok()
        .json();
    assert_eq!(json["occurrences"][0]["type_id"], "core-sleep/night");
}

#[test]
fn add_of_a_command_the_built_ins_lack_is_refused_and_changes_nothing() {
    let dir = folder();
    let added = diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h", "--json"]).ok();
    let step = undo_step_of(&added.json());

    let refused = diurna(dir.path(), &["add", "/run 5k"]).expect_code(1);

    assert!(
        refused
            .stderr
            .contains("/run is not a command of the built-in plugins"),
        "{}",
        refused.stderr
    );
    assert!(refused.stdout.is_empty());
    let items = diurna(dir.path(), &["day", "2026-12-10", "--json"])
        .ok()
        .json();
    assert_eq!(items["occurrences"].as_array().expect("array").len(), 1);
    // The newest undo step is still the Gym item's.
    diurna(dir.path(), &["undo", &step.to_string()]).ok();
}

#[test]
fn add_of_a_reserved_command_is_refused_as_reserved() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let before = fingerprint(dir.path());

    for (line, name) in [
        ("/go fri", "/go"),
        ("/help", "/help"),
        ("/Note, x", "/note"),
    ] {
        let refused = diurna(dir.path(), &["add", line]).expect_code(1);

        assert!(
            refused.stderr.contains(&format!(
                "{name} is reserved for a later command and does nothing yet"
            )),
            "{}",
            refused.stderr
        );
        assert!(
            !refused.stderr.contains("plugins folder"),
            "{}",
            refused.stderr
        );
        assert!(refused.stdout.is_empty());
    }

    let after = fingerprint(dir.path());
    let data = |f: &[(String, u64, std::time::SystemTime)]| -> Vec<_> {
        f.iter()
            .filter(|(name, ..)| !name.ends_with("diurna.lock"))
            .cloned()
            .collect()
    };
    assert_eq!(data(&after), data(&before));
    let items = diurna(dir.path(), &["day", "2026-12-10", "--json"])
        .ok()
        .json();
    assert_eq!(items["occurrences"].as_array().expect("array").len(), 1);
}

#[test]
fn a_refused_line_leaves_every_file_as_it_was() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let before = fingerprint(dir.path());

    diurna(dir.path(), &["add", "/run 5k"]).expect_code(1);

    // Only the lock file may be touched by taking the lock.
    let after = fingerprint(dir.path());
    let data = |f: &[(String, u64, std::time::SystemTime)]| -> Vec<_> {
        f.iter()
            .filter(|(name, ..)| !name.ends_with("diurna.lock"))
            .cloned()
            .collect()
    };
    assert_eq!(data(&after), data(&before));
}

#[test]
fn add_dry_run_writes_nothing_with_a_database() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Seed"]).ok();
    let before = fingerprint(dir.path());

    let dry = diurna(dir.path(), &["add", "--dry-run", "Gym 2026-12-10 3pm 1h"]).ok();

    assert!(
        dry.stdout.starts_with("Would add Gym, Thu, Dec 10, 3–4pm"),
        "{}",
        dry.stdout
    );
    assert_eq!(fingerprint(dir.path()), before);
    let day = diurna(dir.path(), &["day", "2026-12-10"]).ok();
    assert!(day.stdout.contains("Nothing planned."), "{}", day.stdout);
}

#[test]
fn add_dry_run_creates_nothing_without_a_database() {
    let parent = folder();
    let dir = parent.path().join("not-yet");

    let dry = diurna(
        &dir,
        &["add", "--dry-run", "--json", "Gym 2026-12-10 3pm 1h"],
    )
    .ok();

    let json = dry.json();
    assert_eq!(json["reading"]["title"], "Gym");
    assert_eq!(json["reading"]["start_min"], 900);
    assert!(json["added"].is_null());
    assert!(!dir.exists(), "a dry run creates no folder");
}

#[test]
fn undo_with_the_step_of_an_add_removes_the_item_and_a_second_is_superseded() {
    let dir = folder();
    let added = diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h", "--json"]).ok();
    let step = undo_step_of(&added.json()).to_string();

    let undone = diurna(dir.path(), &["undo", &step]).ok();
    assert!(undone.stdout.starts_with("Undid: "), "{}", undone.stdout);
    let day = diurna(dir.path(), &["day", "2026-12-10"]).ok();
    assert!(day.stdout.contains("Nothing planned."), "{}", day.stdout);

    let again = diurna(dir.path(), &["undo", &step, "--json"]).expect_code(1);
    let error: serde_json::Value = serde_json::from_str(&again.stderr).expect("JSON on stderr");
    assert_eq!(error["error"]["code"], "undo_superseded");
}

#[test]
fn undo_only_reverts_the_newest_step() {
    let dir = folder();
    let first = diurna(dir.path(), &["task", "add", "One", "--json"]).ok();
    let first = undo_step_of(&first.json()).to_string();
    diurna(dir.path(), &["task", "add", "Two"]).ok();

    diurna(dir.path(), &["undo", &first]).expect_code(1);

    let listed = diurna(dir.path(), &["task", "list"]).ok();
    assert!(listed.stdout.contains("One"), "{}", listed.stdout);
    assert!(listed.stdout.contains("Two"), "{}", listed.stdout);
}

#[test]
fn week_show_of_a_sunday_covers_monday_to_sunday_with_items_under_their_own_day() {
    let dir = folder();
    diurna(dir.path(), &["add", "Planning 2026-11-30 9am 1h"]).ok();
    diurna(dir.path(), &["add", "Review 2026-12-06 9am 1h"]).ok();
    diurna(dir.path(), &["add", "Retro 2026-12-07 9am 1h"]).ok();

    let json = diurna(dir.path(), &["week", "show", "2026-12-06", "--json"])
        .ok()
        .json();

    assert_eq!(json["from"], "2026-11-30");
    assert_eq!(json["to"], "2026-12-06");
    let titles: Vec<(&str, &str)> = json["occurrences"]
        .as_array()
        .expect("array")
        .iter()
        .map(|o| {
            (
                o["date"].as_str().expect("date"),
                o["title"].as_str().expect("title"),
            )
        })
        .collect();
    assert_eq!(
        titles,
        [("2026-11-30", "Planning"), ("2026-12-06", "Review")]
    );

    let human = diurna(dir.path(), &["week", "2026-12-06"]).ok();
    let headers: Vec<&str> = human
        .stdout
        .lines()
        .filter(|l| !l.starts_with(' ') && !l.is_empty())
        .collect();
    assert_eq!(
        headers,
        [
            "Mon, Nov 30, 2026",
            "Tue, Dec 1, 2026",
            "Wed, Dec 2, 2026",
            "Thu, Dec 3, 2026",
            "Fri, Dec 4, 2026",
            "Sat, Dec 5, 2026",
            "Sun, Dec 6, 2026",
        ]
    );
    assert!(
        human.stdout.contains("9–10am  Planning"),
        "{}",
        human.stdout
    );
}

#[test]
fn day_accepts_a_date_word_and_refuses_gibberish_as_a_usage_error() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Seed"]).ok();

    diurna(dir.path(), &["day", "tomorrow"]).ok();
    diurna(dir.path(), &["day", "yesterday"]).ok();
    diurna(dir.path(), &["day", "fri"]).ok();
    let bad = diurna(dir.path(), &["day", "someday"]).expect_code(2);
    assert!(bad.stderr.contains("someday"), "{}", bad.stderr);
}

#[test]
fn day_lists_the_previous_days_items_only_when_they_run_past_midnight() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["add", "/sleep 2026-12-10 11pm 8h"]).ok();

    let next = diurna(dir.path(), &["day", "2026-12-11", "--json"])
        .ok()
        .json();

    let titles: Vec<&str> = next["occurrences"]
        .as_array()
        .expect("array")
        .iter()
        .map(|o| o["title"].as_str().expect("title"))
        .collect();
    assert_eq!(
        titles,
        ["Sleep"],
        "the gym session ended the evening before"
    );
}
