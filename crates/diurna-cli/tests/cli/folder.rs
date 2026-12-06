//! The data folder: where it is, who may use it, and what reading leaves behind.

use crate::common::{
    diurna, diurna_env, diurna_stdin, error_of, fingerprint, folder, item_id, release, short,
    undo_step_of,
};
use diurna_api::data_dir::lock_data_dir;

#[test]
fn a_read_of_an_empty_folder_says_there_is_no_database_and_creates_nothing() {
    let parent = folder();
    let dir = parent.path().join("empty");
    std::fs::create_dir(&dir).expect("folder");

    for args in [&["day"][..], &["week"], &["task", "list"], &["undo", "1"]] {
        let run = diurna(&dir, args).expect_code(1);
        assert!(
            run.stderr.contains("no Diurna database"),
            "{args:?}: {}",
            run.stderr
        );
        assert!(run.stdout.is_empty());
    }

    assert_eq!(
        std::fs::read_dir(&dir).expect("readable").count(),
        0,
        "nothing was created"
    );
}

#[test]
fn a_read_of_a_missing_folder_creates_no_folder() {
    let parent = folder();
    let dir = parent.path().join("missing");

    diurna(&dir, &["task", "list"]).expect_code(1);

    assert!(!dir.exists());
}

/// Whether the folder's lock is still held by someone else (the test's own
/// `held` guard), as a guest write must leave it.
fn lock_is_held(dir: &std::path::Path) -> bool {
    matches!(
        lock_data_dir(dir),
        Err(diurna_api::data_dir::LockError::Held { .. })
    )
}

/// Makes the database look like one a different build of the app has upgraded
/// the plugin `plugin` in (D127): a version this build's plugin never had.
fn upgraded_by_another_build(dir: &std::path::Path, plugin: &str) {
    let db = rusqlite::Connection::open(dir.join("diurna.sqlite")).expect("the database");
    db.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, '999.0.0')
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [format!("upgraded:{plugin}")],
    )
    .expect("recorded");
}

#[test]
fn with_the_app_holding_the_folder_writes_land_as_a_guest_and_reads_still_work() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Before"]).ok();
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    diurna(dir.path(), &["task", "add", "Guest todo"]).ok();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let json = diurna(dir.path(), &["task", "add", "Json todo", "--json"]).ok();
    let step = undo_step_of(&json.json());
    diurna(dir.path(), &["undo", &step.to_string()]).ok();

    let list = diurna(dir.path(), &["task", "list"]).ok();
    assert!(list.stdout.contains("Before") && list.stdout.contains("Guest todo"));
    assert!(
        !list.stdout.contains("Json todo"),
        "undone: {}",
        list.stdout
    );
    let day = diurna(dir.path(), &["day", "show", "2026-12-10"]).ok();
    assert!(day.stdout.contains("Gym"), "{}", day.stdout);
    assert!(lock_is_held(dir.path()), "the holder still holds the lock");
    release(held, dir.path());
    diurna(dir.path(), &["task", "add", "After"]).ok();
}

#[test]
fn a_guest_write_makes_no_copy_and_leaves_the_lock_with_its_holder() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Before"]).ok();
    let held = lock_data_dir(dir.path()).expect("the folder is free");
    let backups = dir.path().join("backups");
    let had_backups = backups.exists();

    diurna(dir.path(), &["task", "add", "Guest"]).ok();
    let added = diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h", "--json"]).ok();
    diurna(
        dir.path(),
        &["undo", &undo_step_of(&added.json()).to_string()],
    )
    .ok();

    assert_eq!(backups.exists(), had_backups, "no backups/ folder appeared");
    assert!(
        !dir.path().join("plugins").exists(),
        "no plugin backup either"
    );
    assert!(lock_is_held(dir.path()), "the lock is unchanged");
    release(held, dir.path());
}

#[test]
fn two_guest_writes_in_a_row_both_land() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Before"]).ok();
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    diurna(dir.path(), &["task", "add", "First"]).ok();
    diurna(dir.path(), &["task", "add", "Second"]).ok();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["add", "Call 2026-12-10 5pm 30m"]).ok();

    release(held, dir.path());
    let list = diurna(dir.path(), &["task", "list"]).ok();
    for text in ["Before", "First", "Second"] {
        assert!(list.stdout.contains(text), "{text}: {}", list.stdout);
    }
    let day = diurna(dir.path(), &["day", "show", "2026-12-10"]).ok();
    assert!(day.stdout.contains("Gym") && day.stdout.contains("Call"));
}

#[test]
fn a_guest_add_refuses_a_database_another_build_has_upgraded_with_exit_3() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Before"]).ok();
    upgraded_by_another_build(dir.path(), "core");
    let held = lock_data_dir(dir.path()).expect("the folder is free");
    let before = fingerprint(dir.path());

    for args in [
        &["add", "Gym 2026-12-10 3pm 1h"][..],
        &["add", "--lines", "-"],
    ] {
        let run = diurna_stdin(dir.path(), args, "Gym 2026-12-10 3pm 1h\n").expect_code(3);
        assert!(
            run.stderr.contains("different build")
                && run.stderr.contains("built-in plugins: core")
                && run.stderr.contains("close it to add from the command line"),
            "{args:?}: {}",
            run.stderr
        );
        assert!(
            run.stderr.contains(&dir.path().display().to_string()),
            "{}",
            run.stderr
        );
    }
    let json = diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h", "--json"]).expect_code(3);
    assert_eq!(error_of(&json)["code"], "other_build");

    assert_eq!(fingerprint(dir.path()), before, "nothing changed");
    // A dry run only reads, and the writes that need no plugin still work.
    diurna(dir.path(), &["add", "--dry-run", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["task", "add", "Still works"]).ok();
    let list = diurna(dir.path(), &["task", "list"]).ok();
    assert!(list.stdout.contains("Still works"), "{}", list.stdout);
    release(held, dir.path());
}

#[test]
fn a_guest_edit_and_type_refuse_a_database_another_build_has_upgraded_with_exit_3() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["add", "Standup 2026-12-09 9am 30m daily"]).ok();
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));
    let standup = short(&item_id(dir.path(), "2026-12-09", "Standup"));
    upgraded_by_another_build(dir.path(), "core");
    let held = lock_data_dir(dir.path()).expect("the folder is free");
    let before = fingerprint(dir.path());

    for (args, action) in [
        (vec!["edit", &gym, "Gym 4pm"], "edit"),
        (
            vec!["edit", "--following", &standup, "2026-12-11", "10am"],
            "edit",
        ),
        (vec!["edit", "--series", &standup, "10am"], "edit"),
        (vec!["type", &gym, "block"], "change an item's type"),
    ] {
        let run = diurna(dir.path(), &args).expect_code(3);
        assert!(
            run.stderr.contains("different build")
                && run.stderr.contains("built-in plugins: core")
                && run
                    .stderr
                    .contains(&format!("close it to {action} from the command line")),
            "{args:?}: {}",
            run.stderr
        );
    }
    let mut json_args = vec!["edit", &gym[..], "Gym 4pm", "--json"];
    let json = diurna(dir.path(), &json_args).expect_code(3);
    assert_eq!(error_of(&json)["code"], "other_build");
    json_args = vec!["type", &gym[..], "block", "--json"];
    let json = diurna(dir.path(), &json_args).expect_code(3);
    assert_eq!(error_of(&json)["code"], "other_build");

    assert_eq!(fingerprint(dir.path()), before, "nothing changed");
    // The writes that read no plugin data still work.
    diurna(dir.path(), &["task", "add", "Still works"]).ok();
    release(held, dir.path());
}

#[test]
fn edit_and_type_work_with_another_build_marker_when_the_folder_is_free() {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    let gym = short(&item_id(dir.path(), "2026-12-10", "Gym"));
    upgraded_by_another_build(dir.path(), "core");

    diurna(dir.path(), &["edit", &gym, "Gym 4pm"]).ok();
    diurna(dir.path(), &["type", &gym, "block"]).ok();
}

#[test]
fn another_build_marker_does_not_matter_when_the_folder_is_free() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Before"]).ok();
    upgraded_by_another_build(dir.path(), "core");

    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
}

#[test]
fn an_older_database_with_the_lock_held_is_refused_and_no_copy_is_made() {
    let dir = folder();
    let db = dir.path().join("diurna.sqlite");
    {
        let conn = rusqlite::Connection::open(&db).expect("open");
        conn.execute_batch("CREATE TABLE items (id TEXT PRIMARY KEY NOT NULL);")
            .expect("table");
        conn.pragma_update(None, "user_version", 5)
            .expect("version");
    }
    let before = std::fs::read(&db).expect("bytes");
    let held = lock_data_dir(dir.path()).expect("the folder is free");

    let run = diurna(dir.path(), &["task", "add", "Nope", "--json"]).expect_code(1);

    assert_eq!(error_of(&run)["code"], "database_refused");
    let message = error_of(&run)["message"]
        .as_str()
        .expect("message")
        .to_owned();
    assert!(
        message.contains("cannot use the database the running Diurna has open")
            && message.contains("older build"),
        "{message}"
    );
    assert!(!dir.path().join("backups").exists(), "no refused copy");
    assert_eq!(std::fs::read(&db).expect("bytes"), before, "never modified");
    release(held, dir.path());
}

#[test]
fn reads_succeed_while_another_connection_holds_a_write_transaction() {
    let dir = folder();
    diurna(dir.path(), &["task", "add", "Committed"]).ok();
    let writer = rusqlite::Connection::open(dir.path().join("diurna.sqlite")).expect("open");
    writer.execute_batch("BEGIN IMMEDIATE").expect("begin");
    writer
        .execute("UPDATE todos SET text = 'Uncommitted'", [])
        .expect("update");

    let list = diurna(dir.path(), &["task", "list"]).ok();
    assert!(list.stdout.contains("Committed"), "{}", list.stdout);
    diurna(dir.path(), &["day", "show", "2026-12-10"]).ok();
    diurna(dir.path(), &["week"]).ok();
    diurna(dir.path(), &["add", "--dry-run", "Gym 2026-12-10 3pm 1h"]).ok();

    writer.execute_batch("ROLLBACK").expect("rollback");
}

#[test]
fn reads_never_write() {
    let dir = folder();
    let added = diurna(dir.path(), &["task", "add", "Seed", "--json"]).ok();
    let step = undo_step_of(&added.json());
    let before = fingerprint(dir.path());

    diurna(dir.path(), &["day"]).ok();
    diurna(dir.path(), &["week", "show", "2026-12-06"]).ok();
    diurna(dir.path(), &["task", "list", "--all"]).ok();
    diurna(dir.path(), &["add", "--dry-run", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["data-dir"]).ok();

    assert_eq!(fingerprint(dir.path()), before, "files, sizes and mtimes");
    // The newest undo step is still the one the add recorded.
    diurna(dir.path(), &["undo", &step.to_string()]).ok();
}

#[test]
fn an_older_database_is_refused_on_a_read_and_copied_aside_on_a_write() {
    let dir = folder();
    let db = dir.path().join("diurna.sqlite");
    {
        let conn = rusqlite::Connection::open(&db).expect("open");
        conn.execute_batch("CREATE TABLE items (id TEXT PRIMARY KEY NOT NULL);")
            .expect("table");
        conn.pragma_update(None, "user_version", 5)
            .expect("version");
    }
    let before = std::fs::read(&db).expect("bytes");

    let read = diurna(dir.path(), &["task", "list"]).expect_code(1);
    assert!(read.stderr.contains("older build"), "{}", read.stderr);
    assert!(
        !dir.path().join("backups").exists(),
        "a read copies nothing"
    );
    assert_eq!(std::fs::read(&db).expect("bytes"), before);

    let write = diurna(dir.path(), &["task", "add", "Nope"]).expect_code(1);
    assert!(write.stderr.contains("older build"), "{}", write.stderr);
    let copies: Vec<String> = std::fs::read_dir(dir.path().join("backups"))
        .expect("backups folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        copies
            .iter()
            .any(|name| name.starts_with("refused-diurna-") && name.ends_with(".sqlite")),
        "{copies:?}"
    );
    assert_eq!(std::fs::read(&db).expect("bytes"), before, "never modified");
}

#[test]
fn the_flag_beats_the_environment_variable_and_the_variable_works_alone() {
    let flagged = folder();
    let from_env = folder();

    let by_variable = diurna_env(Some(from_env.path()), &["data-dir"]).ok();
    assert_eq!(
        by_variable.stdout.trim(),
        from_env.path().display().to_string()
    );

    let mut command_args = vec!["--data-dir"];
    let flagged_path = flagged.path().display().to_string();
    command_args.push(&flagged_path);
    command_args.push("data-dir");
    let both = diurna_env(Some(from_env.path()), &command_args).ok();
    assert_eq!(both.stdout.trim(), flagged_path);
}

#[test]
fn an_empty_environment_variable_is_not_a_folder() {
    // Not the real default folder: `data-dir` only prints, and an empty
    // variable falls through to the platform default, which is not touched.
    let run = diurna_env(Some(std::path::Path::new("")), &["data-dir", "--json"]).ok();
    let json = run.json();
    assert_ne!(json["data_dir"], "");
}

#[test]
fn data_dir_prints_the_folder_and_json_says_whether_the_database_exists() {
    let dir = folder();

    let before = diurna(dir.path(), &["data-dir", "--json"]).ok().json();
    assert_eq!(before["data_dir"], dir.path().display().to_string());
    assert_eq!(
        before["database"],
        dir.path().join("diurna.sqlite").display().to_string()
    );
    assert_eq!(before["exists"], false);

    diurna(dir.path(), &["task", "add", "Seed"]).ok();
    let after = diurna(dir.path(), &["data-dir", "--json"]).ok().json();
    assert_eq!(after["exists"], true);
}
