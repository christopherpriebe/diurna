//! `diurna backup`: the copy the app's "Back up now" writes, made read-only,
//! so it works while the app runs (D119), to `backups/` or to a path (D122).

use std::path::{Path, PathBuf};

use crate::common::{diurna, diurna_in, error_of, fingerprint, folder, release};

/// A folder with a one-off "Gym" and a todo; returns the folder.
fn seeded() -> tempfile::TempDir {
    let dir = folder();
    diurna(dir.path(), &["add", "Gym 2026-12-10 3pm 1h"]).ok();
    diurna(dir.path(), &["task", "add", "Pack the gym bag"]).ok();
    dir
}

/// The files in `dir/backups`, sorted.
fn backups(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir.join("backups")) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.map(|e| e.expect("entry").path()).collect();
    paths.sort();
    paths
}

#[test]
fn backup_writes_a_database_with_the_same_items_and_prints_its_path() {
    let dir = seeded();

    let run = diurna(dir.path(), &["backup"]).ok();

    let files = backups(dir.path());
    assert_eq!(files.len(), 1, "{files:?}");
    let name = files[0].file_name().expect("a name").to_string_lossy();
    assert!(
        name.starts_with("diurna-") && name.ends_with(".sqlite"),
        "{name}"
    );
    assert_eq!(run.stdout.trim_end(), files[0].display().to_string());
    // Opened last: opening a database adds its `-wal` files.
    let copy = diurna_store::Store::open(&files[0]).expect("the copy is a Diurna database");
    let items = diurna_api::occurrences(&copy, "2026-12-10", "2026-12-10").expect("occurrences");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Gym");
    let todos = diurna_api::todo_groups(&copy, &diurna_api::SystemClock).expect("todos");
    assert!(
        format!("{todos:?}").contains("Pack the gym bag"),
        "{todos:?}"
    );
}

#[test]
fn backup_json_is_one_object_with_the_path() {
    let dir = seeded();

    let json = diurna(dir.path(), &["backup", "--json"]).ok().json();

    let files = backups(dir.path());
    assert_eq!(files.len(), 1);
    assert_eq!(
        json,
        serde_json::json!({"path": files[0].display().to_string()})
    );
}

#[test]
fn backup_works_while_the_app_holds_the_folder_and_does_not_touch_the_database() {
    let dir = seeded();
    let db = dir.path().join("diurna.sqlite");
    let before = (
        std::fs::read(&db).expect("the database"),
        std::fs::metadata(&db).expect("metadata").modified().ok(),
    );
    let held = diurna_api::data_dir::lock_data_dir(dir.path()).expect("the folder is free");

    let run = diurna(dir.path(), &["backup"]).ok();

    assert_eq!(backups(dir.path()).len(), 1);
    assert_eq!(
        run.stdout.trim_end(),
        backups(dir.path())[0].display().to_string()
    );
    drop(held);
    let after = (
        std::fs::read(&db).expect("the database"),
        std::fs::metadata(&db).expect("metadata").modified().ok(),
    );
    assert!(before == after, "the database file changed");
}

#[test]
fn two_backups_in_one_minute_get_two_names_and_overwrite_nothing() {
    let dir = seeded();

    let first = diurna(dir.path(), &["backup"]).ok().stdout;
    let second = diurna(dir.path(), &["backup"]).ok().stdout;

    assert_ne!(first, second);
    assert_eq!(backups(dir.path()).len(), 2);
}

#[test]
fn backup_without_a_database_is_no_database_and_creates_nothing() {
    let dir = folder();

    let run = diurna(dir.path(), &["backup", "--json"]).expect_code(1);

    assert_eq!(error_of(&run)["code"], "no_database");
    assert_eq!(std::fs::read_dir(dir.path()).expect("readable").count(), 0);
    let text = diurna(dir.path(), &["backup"]).expect_code(1);
    assert!(
        text.stderr.contains("no Diurna database"),
        "{}",
        text.stderr
    );
}

#[test]
fn backup_takes_no_more_than_one_word() {
    // D122: one word is the path, so D119's "backup takes no words" is two.
    let dir = seeded();

    let run = diurna(dir.path(), &["backup", "now", "please"]).expect_code(2);

    assert!(
        run.stderr.contains("backup takes one path at most"),
        "{}",
        run.stderr
    );
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn backup_is_in_the_usage_text() {
    let run = diurna(folder().path(), &["help"]).ok();
    assert!(
        run.stdout
            .lines()
            .any(|l| l.trim_start().starts_with("backup ")),
        "{}",
        run.stdout
    );
}

#[test]
fn backup_while_another_connection_has_the_database_open_holds_its_latest_commit() {
    let dir = seeded();
    // The app's connection: open, in WAL mode, with a commit not yet
    // checkpointed into the main file.
    let mut app = diurna_store::Store::open(dir.path().join("diurna.sqlite")).expect("open");
    app.add_todo("Written a moment ago").expect("a todo");

    let json = diurna(dir.path(), &["backup", "--json"]).ok().json();

    let copy = diurna_store::Store::open(json["path"].as_str().expect("a path")).expect("a copy");
    let texts: Vec<String> = copy
        .list_todos()
        .expect("todos")
        .into_iter()
        .map(|t| t.text)
        .collect();
    assert!(
        texts.contains(&"Written a moment ago".to_owned()),
        "{texts:?}"
    );
    assert!(app.add_todo("Still writable").is_ok());
}

/// The names of the entries in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("readable folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Panics unless `path` is a Diurna database holding the seeded "Gym".
#[track_caller]
fn assert_is_the_seeded_copy(path: &Path) {
    let copy = diurna_store::Store::open(path).expect("the copy is a Diurna database");
    let items = diurna_api::occurrences(&copy, "2026-12-10", "2026-12-10").expect("occurrences");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Gym");
}

#[test]
fn backup_into_an_existing_folder_uses_the_default_file_name() {
    let dir = seeded();
    let target = folder();

    let run = diurna(
        dir.path(),
        &["backup", target.path().to_str().expect("utf-8")],
    )
    .ok();

    let files = names(target.path());
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(
        files[0].starts_with("diurna-") && files[0].ends_with(".sqlite"),
        "{}",
        files[0]
    );
    let written = target.path().join(&files[0]);
    assert_eq!(run.stdout.trim_end(), written.display().to_string());
    assert!(
        backups(dir.path()).is_empty(),
        "nothing goes to backups/ then"
    );
    assert_is_the_seeded_copy(&written);
}

#[test]
fn two_backups_into_one_folder_get_two_names() {
    let dir = seeded();
    let target = folder();
    let arg = target.path().to_str().expect("utf-8");

    let first = diurna(dir.path(), &["backup", arg]).ok().stdout;
    let second = diurna(dir.path(), &["backup", arg]).ok().stdout;

    assert_ne!(first, second);
    assert_eq!(names(target.path()).len(), 2);
}

#[test]
fn backup_to_a_new_file_name_writes_exactly_that_file() {
    let dir = seeded();
    let target = folder();
    let file = target.path().join("my copy.db");

    let run = diurna(dir.path(), &["backup", file.to_str().expect("utf-8")]).ok();

    assert_eq!(names(target.path()), ["my copy.db"]);
    assert_eq!(run.stdout.trim_end(), file.display().to_string());
    assert!(backups(dir.path()).is_empty());
    assert_is_the_seeded_copy(&file);
}

#[test]
fn backup_refuses_an_existing_file_and_leaves_it_unchanged() {
    let dir = seeded();
    let target = folder();
    let file = target.path().join("mine.sqlite");
    std::fs::write(&file, b"precious").expect("write");

    let run = diurna(dir.path(), &["backup", file.to_str().expect("utf-8")]).expect_code(1);

    let shown = file.display().to_string();
    assert!(
        run.stderr.contains(&format!("{shown} already exists")),
        "{}",
        run.stderr
    );
    assert_eq!(std::fs::read(&file).expect("read"), b"precious");
    assert_eq!(names(target.path()), ["mine.sqlite"]);
    let json = diurna(
        dir.path(),
        &["backup", "--json", file.to_str().expect("utf-8")],
    )
    .expect_code(1);
    assert_eq!(error_of(&json)["code"], "invalid");
}

#[test]
fn backup_refuses_a_missing_parent_folder_and_creates_nothing() {
    let dir = seeded();
    let target = folder();
    let parent = target.path().join("not-there");
    let file = parent.join("x.sqlite");

    let run = diurna(dir.path(), &["backup", file.to_str().expect("utf-8")]).expect_code(1);

    assert!(
        run.stderr
            .contains(&format!("no folder {}", parent.display())),
        "{}",
        run.stderr
    );
    assert!(!parent.exists());
    assert!(names(target.path()).is_empty());
}

#[test]
fn backup_to_a_parent_that_is_a_file_is_refused() {
    let dir = seeded();
    let target = folder();
    let not_a_folder = target.path().join("plain");
    std::fs::write(&not_a_folder, b"x").expect("write");
    let file = not_a_folder.join("x.sqlite");

    let run = diurna(dir.path(), &["backup", file.to_str().expect("utf-8")]).expect_code(1);

    assert!(
        run.stderr
            .contains(&format!("no folder {}", not_a_folder.display())),
        "{}",
        run.stderr
    );
}

#[test]
fn backup_takes_a_relative_path_from_the_current_directory() {
    let dir = seeded();
    let cwd = folder();
    std::fs::create_dir(cwd.path().join("out")).expect("mkdir");

    let run = diurna_in(cwd.path(), dir.path(), &["backup", "out/copy.sqlite"]).ok();
    let into_dot = diurna_in(cwd.path(), dir.path(), &["backup", "out"]).ok();
    let in_cwd = diurna_in(cwd.path(), dir.path(), &["backup", "here.sqlite"]).ok();

    let written = cwd.path().join("out").join("copy.sqlite");
    assert!(written.is_file());
    assert_is_the_seeded_copy(&written);
    assert!(Path::new(run.stdout.trim_end()).is_absolute(), "{run:?}");
    assert!(Path::new(into_dot.stdout.trim_end()).is_absolute());
    assert!(cwd.path().join("here.sqlite").is_file());
    assert!(Path::new(in_cwd.stdout.trim_end()).is_absolute());
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn backup_with_a_path_json_has_the_absolute_path_written() {
    let dir = seeded();
    let cwd = folder();

    let json = diurna_in(cwd.path(), dir.path(), &["backup", "--json", "rel.sqlite"])
        .ok()
        .json();

    let path = json["path"].as_str().expect("a path");
    assert!(Path::new(path).is_absolute(), "{path}");
    assert!(Path::new(path).is_file(), "{path}");
    assert!(path.ends_with("rel.sqlite"), "{path}");
    assert_eq!(json.as_object().expect("an object").len(), 1);
}

#[test]
fn backup_dash_is_usage_because_it_writes_a_file() {
    let dir = seeded();
    let cwd = folder();

    let run = diurna_in(cwd.path(), dir.path(), &["backup", "-"]).expect_code(2);

    assert!(
        run.stderr
            .contains("backup writes a file, not standard output"),
        "{}",
        run.stderr
    );
    assert!(names(cwd.path()).is_empty());
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn backup_with_two_paths_is_usage() {
    let dir = seeded();
    let target = folder();
    let a = target.path().join("a.sqlite");
    let b = target.path().join("b.sqlite");

    let run = diurna(
        dir.path(),
        &[
            "backup",
            a.to_str().expect("utf-8"),
            b.to_str().expect("utf-8"),
        ],
    )
    .expect_code(2);

    assert!(
        run.stderr.contains("backup takes one path at most"),
        "{}",
        run.stderr
    );
    assert!(names(target.path()).is_empty());
}

#[test]
fn backup_with_an_empty_path_is_usage() {
    let dir = seeded();
    let run = diurna(dir.path(), &["backup", ""]).expect_code(2);
    assert!(run.stderr.contains("backup needs a path"), "{}", run.stderr);
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn backup_to_a_path_works_while_the_app_holds_the_folder_and_changes_nothing_there() {
    let dir = seeded();
    let target = folder();
    let file = target.path().join("while-running.sqlite");
    let before = fingerprint(dir.path());
    let held = diurna_api::data_dir::lock_data_dir(dir.path()).expect("the folder is free");

    let run = diurna(dir.path(), &["backup", file.to_str().expect("utf-8")]).ok();

    assert_eq!(run.stdout.trim_end(), file.display().to_string());
    // The folder's lock file is the one entry the holder made.
    release(held, dir.path());
    assert_eq!(fingerprint(dir.path()), before);
    assert_is_the_seeded_copy(&file);
}

#[test]
fn a_backup_to_a_path_without_a_database_is_no_database_and_creates_nothing() {
    let dir = folder();
    let target = folder();
    let file = target.path().join("x.sqlite");

    let run = diurna(
        dir.path(),
        &["backup", "--json", file.to_str().expect("utf-8")],
    )
    .expect_code(1);

    assert_eq!(error_of(&run)["code"], "no_database");
    assert!(names(target.path()).is_empty());
    assert!(names(dir.path()).is_empty());
}

#[test]
fn backup_to_a_missing_folder_with_a_trailing_separator_is_refused_and_creates_nothing() {
    // `~/Dropbx/` names a folder: it must not become a file called `Dropbx`.
    let dir = seeded();
    let target = folder();
    let missing = target.path().join("missing");
    let arg = format!("{}/", missing.display());

    let run = diurna(dir.path(), &["backup", &arg]).expect_code(1);

    assert!(
        run.stderr
            .contains(&format!("no folder {}", missing.display())),
        "{}",
        run.stderr
    );
    assert!(!missing.exists());
    assert!(names(target.path()).is_empty());
    assert!(backups(dir.path()).is_empty());
    // Relative, from the current directory, too.
    let cwd = folder();
    diurna_in(cwd.path(), dir.path(), &["backup", "Dropbx/"]).expect_code(1);
    assert!(names(cwd.path()).is_empty());
}

#[test]
fn backup_to_a_file_with_a_trailing_separator_is_refused() {
    let dir = seeded();
    let target = folder();
    let file = target.path().join("afile");
    std::fs::write(&file, b"precious").expect("write");
    let arg = format!("{}/", file.display());

    diurna(dir.path(), &["backup", &arg]).expect_code(1);

    assert_eq!(std::fs::read(&file).expect("read"), b"precious");
    assert_eq!(names(target.path()), ["afile"]);
}

#[test]
fn backup_into_an_existing_folder_with_a_trailing_separator_uses_the_default_name() {
    let dir = seeded();
    let target = folder();
    let arg = format!("{}/", target.path().display());

    let run = diurna(dir.path(), &["backup", &arg]).ok();

    let files = names(target.path());
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(
        run.stdout.trim_end(),
        target.path().join(&files[0]).display().to_string()
    );
}

#[cfg(unix)]
#[test]
fn backup_refuses_a_dangling_symlink_and_leaves_the_link_unchanged() {
    let dir = seeded();
    let target = folder();
    let outside = target.path().join("nowhere.sqlite");
    let link = target.path().join("link.sqlite");
    std::os::unix::fs::symlink(&outside, &link).expect("symlink");

    let run = diurna(dir.path(), &["backup", link.to_str().expect("utf-8")]).expect_code(1);

    assert!(
        run.stderr
            .contains(&format!("{} already exists", link.display())),
        "{}",
        run.stderr
    );
    assert_eq!(std::fs::read_link(&link).expect("still a link"), outside);
    assert!(!outside.exists(), "the link was followed");
    assert_eq!(names(target.path()), ["link.sqlite"]);
}

#[cfg(unix)]
#[test]
fn backup_to_a_symlink_to_a_folder_writes_the_default_name_inside_the_linked_folder() {
    let dir = seeded();
    let target = folder();
    let real = target.path().join("real");
    std::fs::create_dir(&real).expect("mkdir");
    let link = target.path().join("link");
    std::os::unix::fs::symlink(&real, &link).expect("symlink");

    let run = diurna(dir.path(), &["backup", link.to_str().expect("utf-8")]).ok();

    let files = names(&real);
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(
        files[0].starts_with("diurna-") && files[0].ends_with(".sqlite"),
        "{}",
        files[0]
    );
    assert_eq!(
        run.stdout.trim_end(),
        link.join(&files[0]).display().to_string()
    );
    assert_is_the_seeded_copy(&real.join(&files[0]));
    assert!(std::fs::symlink_metadata(&link).expect("meta").is_symlink());
}
