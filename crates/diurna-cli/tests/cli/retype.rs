//! `type [--series | --following] ID TYPE [DATE]`: an item's type changes
//! through the call behind the detail panel's type picker (D112).

use std::path::Path;

use crate::common::{
    diurna, error_of, fingerprint, folder, item_id, release, short, todo_id, undo_step_of,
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

/// The type id of the occurrence titled `title` on `date`.
#[track_caller]
fn type_on(dir: &Path, date: &str, title: &str) -> String {
    occurrence(dir, date, title)["type_id"]
        .as_str()
        .expect("a type id")
        .to_owned()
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
fn a_one_off_changes_in_place_in_one_undo_step() {
    let (dir, id) = gym();

    let changed = diurna(dir.path(), &["type", &short(&id), "block", "--json"])
        .ok()
        .json();

    assert_eq!(
        changed["item_id"],
        id.as_str(),
        "a one-off changes in place"
    );
    assert_eq!(changed["from_id"], id.as_str());
    assert_eq!(changed["title"], "Gym");
    assert_eq!(changed["type_id"], "core/block");
    assert_eq!(changed["scope"], "item");
    assert_eq!(changed["date"], "2026-12-10");
    assert_eq!(changed["changed"], true);
    assert_eq!(changed["unlinked_todos"], 0);
    assert!(changed["filed_date"].is_null());
    assert_eq!(type_on(dir.path(), "2026-12-10", "Gym"), "core/block");

    diurna(dir.path(), &["undo", &undo_step_of(&changed).to_string()]).ok();

    assert_eq!(type_on(dir.path(), "2026-12-10", "Gym"), "core/event");
}

#[test]
fn the_text_says_what_changed_and_where() {
    let (dir, id) = gym();

    let changed = diurna(dir.path(), &["type", &short(&id), "block"]).ok();

    assert_eq!(changed.stdout, "Changed Gym to block, Thu, Dec 10\n");
}

#[test]
fn a_slash_name_an_alias_and_a_full_type_id_all_work_in_any_case() {
    for word in ["block", "/block", "BLOCK", "task", "/Task", "core/block"] {
        let (dir, id) = gym();

        diurna(dir.path(), &["type", &short(&id), word]).ok();

        assert_eq!(
            type_on(dir.path(), "2026-12-10", "Gym"),
            "core/block",
            "{word}"
        );
    }
    let (dir, id) = gym();
    diurna(dir.path(), &["type", &short(&id), "block"]).ok();
    diurna(dir.path(), &["type", &short(&id), "/event"]).ok();
    assert_eq!(type_on(dir.path(), "2026-12-10", "Gym"), "core/event");
}

#[test]
fn a_plugin_type_of_the_built_ins_works_and_names_itself_by_its_command() {
    let (dir, id) = gym();

    let changed = diurna(dir.path(), &["type", &short(&id), "/sleep"]).ok();

    assert_eq!(changed.stdout, "Changed Gym to sleep, Thu, Dec 10\n");
    assert_eq!(type_on(dir.path(), "2026-12-10", "Gym"), "core-sleep/night");
}

#[test]
fn an_unknown_type_or_todo_is_invalid_and_changes_nothing() {
    let (dir, id) = gym();
    let before = fingerprint(dir.path());

    for word in ["todo", "/todo", "nonsense", "core/nope", "run"] {
        let run = diurna(dir.path(), &["type", &short(&id), word, "--json"]).expect_code(1);
        let error = error_of(&run);
        assert_eq!(error["code"], "invalid", "{word}");
        let message = error["message"].as_str().expect("message");
        assert!(
            message.contains(&format!(
                "`{word}` is not an item type of the built-in plugins"
            )),
            "{word}: {message}"
        );
        assert!(
            message.contains("event, block, sleep"),
            "{word}: lists the types: {message}"
        );
        assert!(
            message.contains("does not load the plugins folder"),
            "{word}: {message}"
        );
    }

    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn a_series_without_a_date_or_a_flag_is_refused_and_changes_nothing() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let run = diurna(dir.path(), &["type", &short(&series), "block", "--json"]).expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid");
    let message = error["message"].as_str().expect("message");
    for part in ["--series", "DATE", "--following"] {
        assert!(message.contains(part), "{part}: {message}");
    }
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn one_day_of_a_series_becomes_an_item_of_its_own() {
    let (dir, series) = standup();

    let changed = diurna(
        dir.path(),
        &["type", &short(&series), "block", "2026-12-10", "--json"],
    )
    .ok()
    .json();

    assert_eq!(changed["scope"], "occurrence");
    assert_eq!(changed["date"], "2026-12-10");
    assert_eq!(changed["from_id"], series.as_str());
    assert_ne!(changed["item_id"], series.as_str(), "a new item");
    assert_eq!(type_on(dir.path(), "2026-12-10", "Standup"), "core/block");
    assert_eq!(
        occurrence(dir.path(), "2026-12-10", "Standup")["item_id"],
        changed["item_id"]
    );
    for date in ["2026-12-09", "2026-12-11", "2026-12-20"] {
        assert_eq!(type_on(dir.path(), date, "Standup"), "core/event", "{date}");
    }
    let human = diurna(dir.path(), &["type", &short(&series), "task", "2026-12-11"]).ok();
    assert_eq!(human.stdout, "Changed Standup to block, Fri, Dec 11\n");
}

#[test]
fn following_changes_that_day_and_the_later_ones_only() {
    let (dir, series) = standup();

    let changed = diurna(
        dir.path(),
        &[
            "type",
            "--following",
            &short(&series),
            "block",
            "2026-12-11",
            "--json",
        ],
    )
    .ok()
    .json();

    assert_eq!(changed["scope"], "following");
    assert_eq!(changed["date"], "2026-12-11");
    for date in ["2026-12-09", "2026-12-10"] {
        assert_eq!(type_on(dir.path(), date, "Standup"), "core/event", "{date}");
    }
    for date in ["2026-12-11", "2026-12-12", "2026-12-20"] {
        assert_eq!(type_on(dir.path(), date, "Standup"), "core/block", "{date}");
    }
    let human = diurna(
        dir.path(),
        &[
            "type",
            "--following",
            &short(&series),
            "block",
            "2026-12-09",
        ],
    )
    .ok();
    assert_eq!(
        human.stdout,
        "Changed Standup to block, from Wed, Dec 9 on\n"
    );
}

#[test]
fn with_series_every_day_changes() {
    let (dir, series) = standup();

    let changed = diurna(
        dir.path(),
        &["type", "--series", &short(&series), "block", "--json"],
    )
    .ok()
    .json();

    assert_eq!(changed["scope"], "series");
    assert!(changed["date"].is_null());
    assert_eq!(changed["item_id"], series.as_str());
    for date in ["2026-12-09", "2026-12-10", "2026-12-20"] {
        assert_eq!(type_on(dir.path(), date, "Standup"), "core/block", "{date}");
    }
    diurna(dir.path(), &["undo", &undo_step_of(&changed).to_string()]).ok();
    assert_eq!(type_on(dir.path(), "2026-12-20", "Standup"), "core/event");
    let human = diurna(dir.path(), &["type", "--series", &short(&series), "block"]).ok();
    assert_eq!(human.stdout, "Changed Standup to block, every day\n");
}

#[test]
fn with_series_on_a_one_off_changes_it_like_any_other() {
    let (dir, id) = gym();

    diurna(dir.path(), &["type", "--series", &short(&id), "block"]).ok();

    assert_eq!(type_on(dir.path(), "2026-12-10", "Gym"), "core/block");
}

#[test]
fn leaving_block_sends_its_todos_back_to_the_pool() {
    let dir = folder();
    diurna(dir.path(), &["add", "/block 2026-12-10 9am-11am Deep work"]).ok();
    let block = item_id(dir.path(), "2026-12-10", "Deep work");
    for text in ["Pack", "Outline"] {
        diurna(dir.path(), &["task", "add", text]).ok();
        diurna(
            dir.path(),
            &[
                "task",
                "link",
                &short(&todo_id(dir.path(), text)),
                &short(&block),
            ],
        )
        .ok();
    }

    let changed = diurna(dir.path(), &["type", &short(&block), "event", "--json"])
        .ok()
        .json();

    assert_eq!(changed["unlinked_todos"], 2);
    let listed = diurna(dir.path(), &["task", "list", "--json"]).ok().json();
    for todo in listed["todos"].as_array().expect("todos") {
        assert!(todo["link"].is_null(), "{todo}");
    }
    let human = diurna(dir.path(), &["type", &short(&block), "block"]).ok();
    assert_eq!(human.stdout, "Changed Deep work to block, Thu, Dec 10\n");
}

#[test]
fn the_text_counts_the_todos_back_in_the_pool() {
    for (todos, expect) in [
        (
            1,
            "Changed Deep work to event, Thu, Dec 10; 1 todo back in the pool\n",
        ),
        (
            2,
            "Changed Deep work to event, Thu, Dec 10; 2 todos back in the pool\n",
        ),
    ] {
        let dir = folder();
        diurna(dir.path(), &["add", "/block 2026-12-10 9am-11am Deep work"]).ok();
        let block = item_id(dir.path(), "2026-12-10", "Deep work");
        for n in 0..todos {
            let text = format!("Todo {n}");
            diurna(dir.path(), &["task", "add", &text]).ok();
            diurna(
                dir.path(),
                &[
                    "task",
                    "link",
                    &short(&todo_id(dir.path(), &text)),
                    &short(&block),
                ],
            )
            .ok();
        }

        let changed = diurna(dir.path(), &["type", &short(&block), "event"]).ok();

        assert_eq!(changed.stdout, expect);
    }
}

#[test]
fn a_morning_one_off_made_sleep_is_filed_under_the_day_before() {
    let dir = folder();
    diurna(dir.path(), &["add", "Nap 2026-12-10 1am 7h"]).ok();
    let nap = item_id(dir.path(), "2026-12-10", "Nap");

    let changed = diurna(dir.path(), &["type", &short(&nap), "sleep", "--json"])
        .ok()
        .json();

    assert_eq!(changed["filed_date"], "2026-12-09");
    assert_eq!(changed["item_id"], nap.as_str());
    let filed = occurrence(dir.path(), "2026-12-09", "Nap");
    assert_eq!(filed["type_id"], "core-sleep/night");
    assert_eq!(filed["planned"]["start"], 1500);
    assert!(
        diurna(dir.path(), &["day", "2026-12-10"])
            .ok()
            .stdout
            .contains("(from Wed)"),
        "the night's tail shows on the morning"
    );
}

#[test]
fn the_text_says_where_a_night_was_filed_and_where_it_moved_to() {
    let dir = folder();
    diurna(dir.path(), &["add", "Nap 2026-12-10 1am 7h"]).ok();
    let nap = short(&item_id(dir.path(), "2026-12-10", "Nap"));

    let into = diurna(dir.path(), &["type", &nap, "sleep"]).ok();
    let out = diurna(dir.path(), &["type", &nap, "event"]).ok();

    assert_eq!(
        into.stdout,
        "Changed Nap to sleep, Thu, Dec 10, filed under Wed, Dec 9\n"
    );
    assert_eq!(
        out.stdout,
        "Changed Nap to event, Wed, Dec 9, moved to Thu, Dec 10\n"
    );
}

#[test]
fn the_same_type_is_unchanged_and_records_no_step() {
    let (dir, id) = gym();
    let before = fingerprint(dir.path());

    let human = diurna(dir.path(), &["type", &short(&id), "event"]).ok();
    let json = diurna(dir.path(), &["type", &short(&id), "/event", "--json"])
        .ok()
        .json();

    assert_eq!(human.stdout, "Unchanged: Gym is already of type event\n");
    assert_eq!(json["changed"], false);
    assert!(json["undo_step"].is_null());
    assert_eq!(json["item_id"], id.as_str());
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn an_alias_is_named_by_the_table_entry_in_the_unchanged_line() {
    let (dir, id) = gym();
    diurna(dir.path(), &["type", &short(&id), "block"]).ok();

    let run = diurna(dir.path(), &["type", &short(&id), "task"]).ok();

    assert_eq!(run.stdout, "Unchanged: Gym is already of type block\n");
}

#[test]
fn the_same_type_on_a_series_writes_no_copy() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let run = diurna(
        dir.path(),
        &["type", &short(&series), "event", "2026-12-10", "--json"],
    )
    .ok()
    .json();

    assert_eq!(run["changed"], false);
    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn another_date_on_a_one_off_is_not_an_occurrence() {
    let (dir, id) = gym();
    let before = fingerprint(dir.path());

    let run = diurna(
        dir.path(),
        &["type", &short(&id), "block", "2026-12-11", "--json"],
    )
    .expect_code(1);

    assert_eq!(error_of(&run)["code"], "not_an_occurrence");
    assert_eq!(fingerprint(dir.path()), before);
    diurna(dir.path(), &["type", &short(&id), "block", "2026-12-10"]).ok();
}

#[test]
fn a_day_the_series_does_not_have_is_not_an_occurrence() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let id = short(&series);
    for flag in [&[][..], &["--following"][..]] {
        let mut args = vec!["type"];
        args.extend(flag);
        args.extend([id.as_str(), "block", "2026-12-08", "--json"]);
        let run = diurna(dir.path(), &args).expect_code(1);
        assert_eq!(error_of(&run)["code"], "not_an_occurrence", "{flag:?}");
    }

    assert_eq!(fingerprint(dir.path()), before);
}

#[test]
fn with_the_app_holding_the_folder_type_works_as_a_guest() {
    let (dir, id) = gym();
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    let run = diurna(dir.path(), &["type", &short(&id), "block", "--json"]).ok();
    assert_eq!(run.json()["changed"], true);

    release(held, dir.path());
    let again = diurna(dir.path(), &["type", &short(&id), "block", "--json"]).ok();
    assert_eq!(again.json()["changed"], false, "the guest's write is there");
}

#[test]
fn type_in_an_empty_folder_says_there_is_no_database_and_creates_nothing() {
    let dir = folder();

    let run = diurna(dir.path(), &["type", "abcd1234", "block", "--json"]).expect_code(1);

    assert_eq!(error_of(&run)["code"], "no_database");
    assert!(fingerprint(dir.path()).is_empty());
}

#[test]
fn type_usage_mistakes_exit_2_and_create_nothing() {
    let dir = folder();

    for (args, expect) in [
        (&["type"][..], "type needs the id of an item"),
        (&["type", "abcd1234"][..], "type needs the new type"),
        (
            &["type", "abcd1234", "block", "fri", "sat"][..],
            "at most one date",
        ),
        (
            &["type", "--series", "abcd1234", "block", "fri"][..],
            "--series changes every day",
        ),
        (
            &["type", "--following", "abcd1234", "block"][..],
            "--following needs the DATE",
        ),
        (
            &["type", "--series", "--following", "abcd1234", "block"][..],
            "contradict",
        ),
        (
            &["day", "--following"][..],
            "--following only applies to type and edit",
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

    let run = diurna(dir.path(), &["type", "ab", "block"]).expect_code(1);

    assert!(run.stderr.contains("at least 4"), "{}", run.stderr);
    assert!(fingerprint(dir.path()).is_empty());
}

#[test]
fn a_day_the_series_does_not_have_is_not_an_occurrence_even_when_the_type_is_the_same() {
    let (dir, series) = standup();
    let before = fingerprint(dir.path());

    let id = short(&series);
    for flag in [&[][..], &["--following"][..]] {
        let mut args = vec!["type"];
        args.extend(flag);
        // Standup is an event and starts on Dec 9: Dec 1 is not one of its days.
        args.extend([id.as_str(), "event", "2026-12-01", "--json"]);
        let run = diurna(dir.path(), &args).expect_code(1);
        assert_eq!(error_of(&run)["code"], "not_an_occurrence", "{flag:?}");
    }

    assert_eq!(fingerprint(dir.path()), before);
}

/// Switches core-sleep off the way the app records it: the `plugins_off`
/// setting.
fn switch_off_sleep(dir: &Path) {
    let db = rusqlite::Connection::open(dir.join("diurna.sqlite")).expect("the database");
    db.execute(
        "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('plugins_off', ?1)",
        [r#"["core-sleep"]"#],
    )
    .expect("setting saved");
}

#[test]
fn a_type_of_a_plugin_that_is_switched_off_is_invalid_and_changes_nothing() {
    let (dir, id) = gym();
    switch_off_sleep(dir.path());
    let before = fingerprint(dir.path());

    let run = diurna(dir.path(), &["type", &short(&id), "sleep", "--json"]).expect_code(1);

    assert_eq!(error_of(&run)["code"], "invalid", "{run:#?}");
    assert_eq!(fingerprint(dir.path()), before);
    assert_eq!(type_on(dir.path(), "2026-12-10", "Gym"), "core/event");
}

#[test]
fn one_day_of_a_series_made_sleep_is_filed_under_the_day_before() {
    let dir = folder();
    diurna(dir.path(), &["add", "Nap 2026-12-09 9am 1h daily"]).ok();
    let series = short(&item_id(dir.path(), "2026-12-09", "Nap"));

    let human = diurna(dir.path(), &["type", &series, "sleep", "2026-12-11"]).ok();
    let json = diurna(
        dir.path(),
        &["type", &series, "sleep", "2026-12-12", "--json"],
    )
    .ok()
    .json();

    assert_eq!(
        human.stdout,
        "Changed Nap to sleep, Fri, Dec 11, filed under Thu, Dec 10\n"
    );
    assert_eq!(json["scope"], "occurrence");
    assert_eq!(json["date"], "2026-12-12");
    assert_eq!(json["filed_date"], "2026-12-11");
}

#[test]
fn every_day_of_a_series_made_sleep_is_never_filed() {
    let dir = folder();
    diurna(dir.path(), &["add", "Nap 2026-12-09 9am 1h daily"]).ok();
    let series = short(&item_id(dir.path(), "2026-12-09", "Nap"));

    let json = diurna(
        dir.path(),
        &["type", "--series", &series, "sleep", "--json"],
    )
    .ok()
    .json();

    assert!(json["filed_date"].is_null(), "{json}");
    assert_eq!(type_on(dir.path(), "2026-12-09", "Nap"), "core-sleep/night");
    let human = diurna(dir.path(), &["type", "--series", &series, "event"]).ok();
    assert_eq!(human.stdout, "Changed Nap to event, every day\n");
}

/// Gives the item `id` a type no built-in plugin has, as one from the plugins
/// folder would be.
fn make_foreign(dir: &Path, id: &str) {
    let db = rusqlite::Connection::open(dir.join("diurna.sqlite")).expect("the database");
    let changed = db
        .execute("UPDATE items SET type_id = 'acme/run' WHERE id = ?1", [id])
        .expect("retyped");
    assert_eq!(changed, 1);
}

#[test]
fn an_item_of_a_type_from_the_plugins_folder_is_refused_and_changes_nothing() {
    let (dir, id) = gym();
    make_foreign(dir.path(), &id);
    let before = fingerprint(dir.path());

    let run = diurna(dir.path(), &["type", &short(&id), "block", "--json"]).expect_code(1);

    let error = error_of(&run);
    assert_eq!(error["code"], "invalid", "{run:#?}");
    let message = error["message"].as_str().expect("message");
    assert!(
        message.contains("Gym is of type acme/run from the plugins folder"),
        "{message}"
    );
    assert!(message.contains("change its type in the app"), "{message}");
    assert_eq!(fingerprint(dir.path()), before);
}
