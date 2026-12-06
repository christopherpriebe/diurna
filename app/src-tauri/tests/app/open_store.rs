//! Opening the database at start-up: a database from an older build is
//! refused with a message that tells the user what to do (D66). The data
//! folder of a debug build is its own, and a second process on one folder is
//! refused (D84). A refused older or newer database is copied aside first
//! (D85).

use diurna_app::{data_dir_for, lock_data_dir, open_store, setup_error, LOCK_FILE};
use std::path::Path;

#[test]
fn open_store_creates_a_new_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    let store = open_store(&path).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        diurna_store::latest_version()
    );
}

#[test]
fn open_store_tells_the_user_to_delete_a_database_from_an_older_build() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE items (id TEXT); PRAGMA user_version = 8;")
            .unwrap();
    }
    let err = open_store(&path).expect_err("an old database is refused");
    // What Tauri prints when `setup` fails is the boxed error's `Display`: the
    // whole chain must be in it, not just the outermost context.
    let shown = setup_error(err).to_string();
    assert!(shown.contains(path.to_str().unwrap()), "{shown}");
    assert!(
        shown.contains("made by an older build of Diurna; delete it to start fresh"),
        "{shown}"
    );
}

/// An old-build database at `path`, as the older-build test makes one.
fn make_old_database(path: &Path) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch("CREATE TABLE items (id TEXT); PRAGMA user_version = 8;")
        .unwrap();
}

/// The files in `dir/backups`, sorted by name.
fn backup_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir.join("backups")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The path after "a copy was saved as " in a start-up message.
fn copy_path(shown: &str) -> &Path {
    let (_, rest) = shown
        .split_once("a copy was saved as ")
        .unwrap_or_else(|| panic!("no copy named in {shown}"));
    Path::new(rest.split_once(')').expect("the note is closed").0)
}

#[test]
fn open_store_copies_an_older_database_aside_and_says_where() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    // A database in WAL mode whose changes are still in the `-wal` file, held
    // open by another connection so that the file stays (SQLite deletes it
    // when the last connection closes).
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 0;
         CREATE TABLE items (id TEXT); PRAGMA user_version = 8;
         INSERT INTO items VALUES ('only in the wal');",
    )
    .unwrap();
    let wal = |p: &Path| {
        let mut name = p.as_os_str().to_os_string();
        name.push("-wal");
        std::path::PathBuf::from(name)
    };
    assert!(std::fs::metadata(wal(&path)).unwrap().len() > 0);

    let shown = setup_error(open_store(&path).expect_err("refused")).to_string();
    assert!(
        shown.contains("made by an older build of Diurna; delete it to start fresh"),
        "{shown}"
    );
    let copy = copy_path(&shown);
    assert_eq!(copy.parent().unwrap(), dir.path().join("backups"));
    let name = copy.file_name().unwrap().to_str().unwrap();
    assert!(
        name.starts_with("refused-diurna-") && name.ends_with(".sqlite"),
        "{name}"
    );
    assert_eq!(std::fs::read(copy).unwrap(), std::fs::read(&path).unwrap());
    assert_eq!(
        std::fs::read(wal(copy)).unwrap(),
        std::fs::read(wal(&path)).unwrap()
    );
    assert!(wal(copy).metadata().unwrap().len() > 0);
    // Opened on its own, the copy has the row that was only in the log.
    let copied = rusqlite::Connection::open(copy).unwrap();
    let id: String = copied
        .query_row("SELECT id FROM items", [], |row| row.get(0))
        .unwrap();
    assert_eq!(id, "only in the wal");
    drop(conn);
}

#[test]
fn open_store_makes_a_second_differently_named_copy_when_the_file_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    make_old_database(&path);
    let first = setup_error(open_store(&path).unwrap_err()).to_string();
    // Another build (or the user) wrote to it since: it is not the copy's file any more.
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("INSERT INTO items VALUES ('later')")
        .unwrap();
    let second = setup_error(open_store(&path).unwrap_err()).to_string();
    let (first, second) = (copy_path(&first), copy_path(&second));
    assert_ne!(first, second);
    assert!(first.exists() && second.exists());
    assert_eq!(backup_names(dir.path()).len(), 2);
}

#[test]
fn open_store_does_not_copy_an_unchanged_refused_database_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    make_old_database(&path);
    let first = setup_error(open_store(&path).unwrap_err()).to_string();
    let first = copy_path(&first).to_owned();
    assert_eq!(
        std::fs::metadata(&first).unwrap().modified().unwrap(),
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        "the copy keeps the source's modification time"
    );
    let names = backup_names(dir.path());

    // Three more launches of a build that refuses the same file.
    for _ in 0..3 {
        let shown = setup_error(open_store(&path).unwrap_err()).to_string();
        assert_eq!(copy_path(&shown), first, "{shown}");
    }
    assert_eq!(backup_names(dir.path()), names, "no further copy");
    assert_eq!(names.len(), 1);
}

#[test]
fn open_store_copies_again_when_only_the_log_of_a_refused_database_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA wal_autocheckpoint = 0;
         CREATE TABLE items (id TEXT); PRAGMA user_version = 8;",
    )
    .unwrap();
    let first = setup_error(open_store(&path).unwrap_err()).to_string();
    let first = copy_path(&first).to_owned();
    // The main file stays as it is; the change is only in the `-wal` file.
    conn.execute_batch("INSERT INTO items VALUES ('later, in the wal')")
        .unwrap();
    let second = setup_error(open_store(&path).unwrap_err()).to_string();
    assert_ne!(copy_path(&second), first, "{second}");
    drop(conn);
}

#[test]
fn open_store_copies_a_database_from_a_newer_build_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    drop(open_store(&path).unwrap());
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA user_version = 9999;").unwrap();
    }
    let shown = setup_error(open_store(&path).expect_err("refused")).to_string();
    assert!(shown.contains("is newer than"), "{shown}");
    assert!(copy_path(&shown).exists(), "{shown}");
}

#[test]
fn open_store_says_when_the_copy_of_a_refused_database_could_not_be_made() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    make_old_database(&path);
    // A file where the backups folder should be.
    std::fs::write(dir.path().join("backups"), b"in the way").unwrap();
    let shown = setup_error(open_store(&path).expect_err("refused")).to_string();
    assert!(shown.contains("a copy could not be saved"), "{shown}");
    assert!(
        shown.contains("made by an older build of Diurna; delete it to start fresh"),
        "{shown}"
    );
}

#[test]
fn open_store_refuses_a_database_that_is_not_diurnas_without_saying_older_build() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE notes (id TEXT); PRAGMA application_id = 305419896;")
            .unwrap();
    }
    let shown =
        setup_error(open_store(&path).expect_err("a foreign database is refused")).to_string();
    assert!(shown.contains("not one made by Diurna"), "{shown}");
    assert!(!shown.contains("older build"), "{shown}");
    // Someone else's file is not copied.
    assert!(!dir.path().join("backups").exists());
    assert!(!shown.contains("a copy"), "{shown}");
}

#[test]
fn setup_error_keeps_every_context_of_the_chain() {
    let err = anyhow::anyhow!("the reason").context("the outer step");
    // Plain `Display` of an anyhow error shows only the outermost context.
    assert_eq!(err.to_string(), "the outer step");
    assert_eq!(setup_error(err).to_string(), "the outer step: the reason");
}

#[test]
fn data_dir_for_keeps_the_folder_in_a_release_build() {
    let base = Path::new("/data/app.diurna");
    assert_eq!(data_dir_for(base, false), base);
}

#[test]
fn data_dir_for_uses_the_dev_sibling_in_a_debug_build() {
    let base = Path::new("/data/app.diurna");
    assert_eq!(data_dir_for(base, true), Path::new("/data/app.diurna-dev"));
}

#[test]
fn a_second_lock_on_the_same_folder_is_refused_until_the_first_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let first = lock_data_dir(dir.path()).unwrap();
    let err = lock_data_dir(dir.path()).expect_err("the folder is already locked");
    let shown = setup_error(err).to_string();
    assert!(shown.contains("already running"), "{shown}");
    assert!(shown.contains(dir.path().to_str().unwrap()), "{shown}");
    drop(first);
    lock_data_dir(dir.path()).expect("the lock is free again once the first is dropped");
}

#[test]
fn locks_on_different_folders_do_not_conflict() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let _first = lock_data_dir(a.path()).unwrap();
    lock_data_dir(b.path()).expect("another folder is free");
}

#[test]
fn locking_a_folder_that_does_not_exist_names_the_lock_file() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let lock_path = missing.join(LOCK_FILE);
    let err = lock_data_dir(&missing).expect_err("the folder is not there");
    let shown = setup_error(err).to_string();
    assert!(shown.contains(lock_path.to_str().unwrap()), "{shown}");
}

#[test]
fn a_refused_database_and_a_locked_folder_leave_their_error_in_the_app_log() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    make_old_database(&path);
    let log = diurna_app::app_log::AppLog::new(dir.path());

    let refused = open_store(&path).expect_err("an old database is refused");
    log.start_failed(&refused);
    let _first = lock_data_dir(dir.path()).unwrap();
    let locked = lock_data_dir(dir.path()).expect_err("the folder is already locked");
    log.start_failed(&locked);

    let text = std::fs::read_to_string(dir.path().join("logs").join("diurna.log")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0].contains(" ERROR "), "{}", lines[0]);
    assert!(
        lines[0].contains("made by an older build of Diurna; delete it to start fresh"),
        "{}",
        lines[0]
    );
    assert!(lines[0].contains("a copy was saved as"), "{}", lines[0]);
    assert!(lines[1].contains("already running"), "{}", lines[1]);
}
