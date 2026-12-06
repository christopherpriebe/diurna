//! `Store::open_read_only`: reading a database without changing anything and
//! without taking the writer's place (D105).

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{d, new_item, undo_step_count};
use diurna_store::{latest_version, Store, StoreError};
use rusqlite::Connection;

fn temp_db() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    (dir, path)
}

/// A database made by `Store::open` with one item and one todo; the store is
/// closed again.
fn seeded(path: &Path) {
    let mut s = Store::open(path).unwrap();
    s.create_item(&new_item("Standup", "2026-12-03", 450, 50))
        .unwrap();
    s.add_todo("Write report").unwrap();
}

/// The names of the files in the folder of `path`, sorted.
fn files_beside(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn reads_a_database_made_by_open() {
    let (_dir, path) = temp_db();
    seeded(&path);

    let s = Store::open_read_only(&path).unwrap();

    let day = d("2026-12-03");
    let occurrences = s.occurrences(day, day).unwrap();
    assert_eq!(occurrences.len(), 1);
    assert_eq!(occurrences[0].title, "Standup");
    assert_eq!(s.list_todos().unwrap().len(), 1);
    assert_eq!(s.schema_version().unwrap(), latest_version());
    assert!(s.next_undo().unwrap().is_some(), "the history is readable");
}

#[test]
fn a_write_through_it_fails_and_changes_nothing() {
    let (_dir, path) = temp_db();
    seeded(&path);
    let mut s = Store::open_read_only(&path).unwrap();

    let err = s.add_todo("Nope").unwrap_err();
    assert!(matches!(err, StoreError::Sqlite(_)), "{err:?}");
    let err = s
        .create_item(&new_item("Nope", "2026-12-03", 600, 30))
        .unwrap_err();
    assert!(matches!(err, StoreError::Sqlite(_)), "{err:?}");
    assert!(s.undo().is_err(), "undo is a write");
    drop(s);

    let s = Store::open(&path).unwrap();
    assert_eq!(s.list_todos().unwrap().len(), 1);
}

#[test]
fn foreign_keys_and_query_only_are_on() {
    let (_dir, path) = temp_db();
    seeded(&path);
    let s = Store::open_read_only(&path).unwrap();
    let pragma = |name: &str| -> i64 {
        s.conn()
            .query_row(&format!("PRAGMA {name}"), [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(pragma("foreign_keys"), 1);
    assert_eq!(pragma("query_only"), 1);
}

#[test]
fn a_missing_file_is_an_error_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");

    let err = Store::open_read_only(&path).unwrap_err();

    assert!(matches!(err, StoreError::Sqlite(_)), "{err:?}");
    assert!(files_beside(&path).is_empty(), "{:?}", files_beside(&path));
}

#[test]
fn an_older_database_is_refused_and_left_byte_for_byte() {
    let (_dir, path) = temp_db();
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE items (id TEXT PRIMARY KEY NOT NULL);")
            .unwrap();
        conn.pragma_update(None, "user_version", 5).unwrap();
    }
    let before = fs::read(&path).unwrap();
    let files = files_beside(&path);

    let err = Store::open_read_only(&path).unwrap_err();

    assert!(matches!(err, StoreError::DatabaseTooOld), "{err:?}");
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(files_beside(&path), files);
}

#[test]
fn a_newer_database_is_refused() {
    let (_dir, path) = temp_db();
    seeded(&path);
    Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", latest_version() + 1)
        .unwrap();

    let err = Store::open_read_only(&path).unwrap_err();

    assert!(matches!(err, StoreError::SchemaTooNew { .. }), "{err:?}");
}

#[test]
fn an_empty_file_is_not_a_diurna_database_and_is_not_initialised() {
    let (_dir, path) = temp_db();
    fs::write(&path, b"").unwrap();

    let err = Store::open_read_only(&path).unwrap_err();

    assert!(matches!(err, StoreError::NotADiurnaDatabase), "{err:?}");
    assert_eq!(fs::metadata(&path).unwrap().len(), 0);
    assert_eq!(files_beside(&path), ["diurna.sqlite"]);
}

#[test]
fn someone_elses_database_is_refused() {
    let (_dir, path) = temp_db();
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE notes (x)")
        .unwrap();

    let err = Store::open_read_only(&path).unwrap_err();

    assert!(matches!(err, StoreError::NotADiurnaDatabase), "{err:?}");
}

#[test]
fn reads_while_another_connection_holds_a_write_transaction() {
    let (_dir, path) = temp_db();
    seeded(&path);
    let writer = Connection::open(&path).unwrap();
    writer.execute_batch("BEGIN IMMEDIATE").unwrap();
    writer
        .execute("UPDATE todos SET text = 'Uncommitted'", [])
        .unwrap();

    let s = Store::open_read_only(&path).unwrap();

    let todos = s.list_todos().unwrap();
    assert_eq!(todos[0].text, "Write report", "only committed data is seen");
    let day = d("2026-12-03");
    assert_eq!(s.occurrences(day, day).unwrap().len(), 1);
    writer.execute_batch("ROLLBACK").unwrap();
}

#[test]
fn reads_a_wal_database_whose_writer_closed() {
    let (_dir, path) = temp_db();
    seeded(&path);
    // The writer closed: SQLite checkpointed and removed the side files.
    assert_eq!(files_beside(&path), ["diurna.sqlite"]);

    let s = Store::open_read_only(&path).unwrap();
    assert_eq!(s.list_todos().unwrap().len(), 1);
    let mode: String = s
        .conn()
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal", "the journal mode is not switched");
    drop(s);

    // Whatever the read left beside it, the database still opens for writing.
    let mut s = Store::open(&path).unwrap();
    s.add_todo("Another").unwrap();
}

#[test]
fn a_pre_d77_database_opens_unrepaired() {
    let (_dir, path) = temp_db();
    seeded(&path);
    {
        let conn = Connection::open(&path).unwrap();
        let triggers: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'trigger' AND name LIKE 'search\\_%' ESCAPE '\\'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for name in triggers {
            conn.execute_batch(&format!("DROP TRIGGER \"{name}\""))
                .unwrap();
        }
        conn.execute_batch("DROP TABLE search_fts_rows").unwrap();
    }
    let before = fs::read(&path).unwrap();
    let steps = undo_step_count(&Store::open_read_only(&path).unwrap());

    let s = Store::open_read_only(&path).unwrap();

    let has_map: bool = s
        .conn()
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE name = 'search_fts_rows')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!has_map, "the D99 repair is a write and did not run");
    assert_eq!(s.list_todos().unwrap().len(), 1, "it still reads");
    assert_eq!(undo_step_count(&s), steps);
    drop(s);
    assert_eq!(fs::read(&path).unwrap(), before);
}
