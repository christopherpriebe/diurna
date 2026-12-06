//! A database made before D77 (no `search_fts_rows`, search triggers that scan
//! the index) is brought to the current shape when the store opens it.

mod common;

use std::path::{Path, PathBuf};

use common::{
    assert_search_row_map, d, new_item, search_index_map, series, snapshot, undo_step_count,
};
use diurna_core::Rule;
use diurna_store::{ItemEdit, Store, StoreError};
use rusqlite::Connection;

const TODAY: &str = "2026-10-11";

/// The search triggers as they were before D77: they find their row by
/// scanning `search_fts` on its `UNINDEXED` columns. Kept here only, to build
/// the old shape (`git show d43213b^:crates/diurna-store/src/baseline.sql`).
const OLD_SEARCH_TRIGGERS: &str = "
CREATE TRIGGER search_items_insert AFTER INSERT ON items
BEGIN
    INSERT INTO search_fts (text, kind, ref_id, day) VALUES (NEW.title, 'title', NEW.id, NULL);
END;
CREATE TRIGGER search_items_update AFTER UPDATE OF title ON items
BEGIN
    UPDATE search_fts SET text = NEW.title WHERE kind = 'title' AND ref_id = OLD.id;
END;
CREATE TRIGGER search_items_delete AFTER DELETE ON items
BEGIN
    DELETE FROM search_fts WHERE kind = 'title' AND ref_id = OLD.id;
END;
CREATE TRIGGER search_notes_insert AFTER INSERT ON item_notes
BEGIN
    INSERT INTO search_fts (text, kind, ref_id, day) VALUES (NEW.body, 'note', NEW.item_id, NEW.date);
END;
CREATE TRIGGER search_notes_update AFTER UPDATE ON item_notes
BEGIN
    DELETE FROM search_fts WHERE kind = 'note' AND ref_id = OLD.item_id AND day IS OLD.date;
    INSERT INTO search_fts (text, kind, ref_id, day) VALUES (NEW.body, 'note', NEW.item_id, NEW.date);
END;
CREATE TRIGGER search_notes_delete AFTER DELETE ON item_notes
BEGIN
    DELETE FROM search_fts WHERE kind = 'note' AND ref_id = OLD.item_id AND day IS OLD.date;
END;
CREATE TRIGGER search_todos_insert AFTER INSERT ON todos
BEGIN
    INSERT INTO search_fts (text, kind, ref_id, day) VALUES (NEW.text, 'todo', NEW.id, NULL);
END;
CREATE TRIGGER search_todos_update AFTER UPDATE OF text ON todos
BEGIN
    UPDATE search_fts SET text = NEW.text WHERE kind = 'todo' AND ref_id = OLD.id;
END;
CREATE TRIGGER search_todos_delete AFTER DELETE ON todos
BEGIN
    DELETE FROM search_fts WHERE kind = 'todo' AND ref_id = OLD.id;
END;
";

fn temp_db() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.db");
    (dir, path)
}

/// Skips the syncs after each commit: these tests write a dozen transactions
/// to a file, and nothing here is about surviving a power cut.
fn fast(s: &Store) {
    s.conn().pragma_update(None, "synchronous", "OFF").unwrap();
}

/// Turns the database at `path` into the pre-D77 shape: the map table and its
/// index are dropped and the search triggers are the old ones. The index rows
/// and everything else stay.
fn make_old_shape(path: &Path) {
    let conn = Connection::open(path).unwrap();
    for name in names(&conn, "trigger", "search\\_%") {
        conn.execute_batch(&format!("DROP TRIGGER \"{name}\""))
            .unwrap();
    }
    conn.execute_batch("DROP TABLE search_fts_rows").unwrap();
    conn.execute_batch(OLD_SEARCH_TRIGGERS).unwrap();
}

fn names(conn: &Connection, kind: &str, like: &str) -> Vec<String> {
    conn.prepare(
        "SELECT name FROM sqlite_master WHERE type = ?1 AND name LIKE ?2 ESCAPE '\\' ORDER BY name",
    )
    .unwrap()
    .query_map([kind, like], |r| r.get(0))
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

/// `(type, name, sql)` of every schema object whose name starts with `prefix`
/// (`%` for all), triggers and the row map included.
fn master(conn: &Connection, like: &str) -> Vec<(String, String, Option<String>)> {
    conn.prepare(
        "SELECT type, name, sql FROM sqlite_master
         WHERE name LIKE ?1 ESCAPE '\\' ORDER BY type, name",
    )
    .unwrap()
    .query_map([like], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

fn pragma_int(conn: &Connection, name: &str) -> i64 {
    conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get(0))
        .unwrap()
}

/// Items, notes and todos in a database at `path`, with gaps among the index
/// rowids (a deleted item and a deleted todo), then the old shape. Returns the
/// ids of the item and the todo that are left.
fn old_database(path: &Path) -> (String, String) {
    let mut s = Store::open(path).unwrap();
    fast(&s);
    let doomed = s
        .create_item(&new_item("Doomed", "2026-10-20", 600, 30))
        .unwrap();
    let plumber = s
        .create_item(&new_item("Plumber", "2026-10-20", 660, 30))
        .unwrap();
    let gym = s
        .create_item(&series("Gym", "2026-10-21", Rule::Weekly, None))
        .unwrap();
    s.set_note(&plumber, None, "bring the wrench").unwrap();
    s.set_note(&gym, Some(d("2026-10-21")), "leg day").unwrap();
    let todo = s.add_todo("Buy washers").unwrap();
    let doomed_todo = s.add_todo("Doomed todo").unwrap();
    s.delete_item(&doomed).unwrap();
    s.delete_todo(&doomed_todo).unwrap();
    drop(s);
    make_old_shape(path);
    (plumber, todo)
}

#[test]
fn opening_an_old_database_adds_the_row_map_and_the_new_triggers() {
    let (_dir, path) = temp_db();
    old_database(&path);
    let old = Connection::open(&path).unwrap();
    assert!(master(&old, "search\\_fts\\_rows%").is_empty());
    let index_before = search_index_map(&old, "search_fts");
    assert_eq!(index_before.len(), 5, "two titles, two notes, one todo");
    let undo_log_before: i64 = old
        .query_row("SELECT COUNT(*) FROM undo_log", [], |r| r.get(0))
        .unwrap();
    let steps_before: i64 = old
        .query_row("SELECT COUNT(*) FROM undo_steps", [], |r| r.get(0))
        .unwrap();
    let undo_triggers_before = master(&old, "undo\\_%");
    assert!(!undo_triggers_before.is_empty());
    drop(old);

    let s = Store::open(&path).unwrap();

    let fresh = Store::open_in_memory().unwrap();
    for like in ["search\\_%", "undo\\_%"] {
        assert_eq!(master(s.conn(), like), master(fresh.conn(), like), "{like}");
    }
    assert_eq!(master(s.conn(), "search\\_fts\\_rows%").len(), 2);
    // The whole schema is the fresh one, object for object.
    assert_eq!(master(s.conn(), "%"), master(fresh.conn(), "%"));
    // The map holds the rows of the index, with their rowids.
    assert_search_row_map(s.conn());
    assert_eq!(search_index_map(s.conn(), "search_fts_rows"), index_before);
    // The undo history and its triggers are as they were.
    assert_eq!(master(s.conn(), "undo\\_%"), undo_triggers_before);
    assert_eq!(undo_step_count(&s), steps_before);
    let undo_log_after: i64 = s
        .conn()
        .query_row("SELECT COUNT(*) FROM undo_log", [], |r| r.get(0))
        .unwrap();
    assert_eq!(undo_log_after, undo_log_before);
    assert_eq!(s.schema_version().unwrap(), diurna_store::latest_version());
}

#[test]
fn searching_edits_and_undo_keep_the_index_and_map_in_step_after_the_repair() {
    let (_dir, path) = temp_db();
    let (plumber, todo) = old_database(&path);
    let mut s = Store::open(&path).unwrap();
    fast(&s);
    let today = d(TODAY);

    // The repaired index is searched as before.
    assert_eq!(s.search("wrench", today).unwrap().len(), 1);
    assert_eq!(s.search("washers", today).unwrap().len(), 1);
    assert!(s.search("doomed", today).unwrap().is_empty());

    let before = snapshot(&s);
    s.update_item(
        &plumber,
        &ItemEdit {
            title: Some("Electrician".into()),
            ..ItemEdit::default()
        },
    )
    .unwrap();
    s.set_note(&plumber, None, "bring the ladder").unwrap();
    s.set_todo_text(&todo, "Buy gaskets").unwrap();
    let added = s.add_todo("Call the landlord").unwrap();
    assert_ne!(snapshot(&s), before);
    assert_eq!(s.search("Electrician", today).unwrap().len(), 1);
    assert!(s.search("Plumber", today).unwrap().is_empty());
    assert_eq!(s.search("ladder", today).unwrap().len(), 1);
    assert!(s.search("wrench", today).unwrap().is_empty());
    assert_eq!(s.search("gaskets", today).unwrap().len(), 1);
    assert_eq!(s.search("landlord", today).unwrap().len(), 1);

    s.delete_todo(&added).unwrap();
    s.delete_item(&plumber).unwrap();
    assert!(s.search("Electrician", today).unwrap().is_empty());
    assert!(s.search("ladder", today).unwrap().is_empty());

    // Undo replays the search triggers; every step leaves index and map equal
    // (`snapshot` checks), and undoing the six edits above, not the history
    // the old database came with, brings the first state back.
    for _ in 0..6 {
        assert!(s.undo().unwrap().is_some());
        snapshot(&s);
    }
    assert_eq!(snapshot(&s), before);
    assert_eq!(s.search("wrench", today).unwrap().len(), 1);
    assert_eq!(s.search("Plumber", today).unwrap().len(), 1);
}

#[test]
fn a_second_open_changes_nothing() {
    let (_dir, path) = temp_db();
    old_database(&path);
    drop(Store::open(&path).unwrap());

    let conn = Connection::open(&path).unwrap();
    assert_eq!(master(&conn, "search\\_fts\\_rows%").len(), 2, "repaired");
    let objects = master(&conn, "%");
    let map = search_index_map(&conn, "search_fts_rows");
    let cookie = pragma_int(&conn, "schema_version");
    drop(conn);

    drop(Store::open(&path).unwrap());

    let conn = Connection::open(&path).unwrap();
    assert_eq!(master(&conn, "%"), objects);
    assert_eq!(search_index_map(&conn, "search_fts_rows"), map);
    assert_eq!(
        pragma_int(&conn, "schema_version"),
        cookie,
        "no DDL ran on the second open"
    );
    assert_eq!(pragma_int(&conn, "user_version"), 1);
}

#[test]
fn a_current_database_is_left_alone_at_open() {
    let (_dir, path) = temp_db();
    let mut s = Store::open(&path).unwrap();
    s.create_item(&new_item("Plumber", "2026-10-20", 600, 30))
        .unwrap();
    // A map row nobody would rebuild the same way: a repair that refilled the
    // map from the index would remove it.
    s.conn()
        .execute(
            "INSERT INTO search_fts_rows (rowid, kind, ref_id, day) VALUES (999, 'title', 'decoy', NULL)",
            [],
        )
        .unwrap();
    drop(s);
    let conn = Connection::open(&path).unwrap();
    let objects = master(&conn, "%");
    let cookie = pragma_int(&conn, "schema_version");
    drop(conn);

    drop(Store::open(&path).unwrap());

    let conn = Connection::open(&path).unwrap();
    assert_eq!(master(&conn, "%"), objects);
    assert_eq!(pragma_int(&conn, "schema_version"), cookie);
    let decoys: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM search_fts_rows WHERE rowid = 999",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(decoys, 1);
    assert_eq!(pragma_int(&conn, "user_version"), 1);
}

#[test]
fn a_failed_repair_fails_the_open_and_leaves_the_old_shape_whole() {
    let (_dir, path) = temp_db();
    old_database(&path);
    // An index row the map cannot hold (`ref_id` is NOT NULL there).
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO search_fts (text, kind, ref_id, day) VALUES ('broken', 'title', NULL, NULL)",
        [],
    )
    .unwrap();
    let objects = master(&conn, "%");
    let cookie = pragma_int(&conn, "schema_version");
    drop(conn);

    let Err(err) = Store::open(&path) else {
        panic!("the open must fail");
    };
    assert!(matches!(err, StoreError::SearchRowMapRepair(_)), "{err:?}");
    assert!(err.to_string().contains("search index"), "{err}");

    // Nothing of the repair stayed: no map, the old triggers, the same cookie.
    let conn = Connection::open(&path).unwrap();
    assert_eq!(master(&conn, "%"), objects);
    assert_eq!(pragma_int(&conn, "schema_version"), cookie);
    assert!(master(&conn, "search\\_fts\\_rows%").is_empty());
}

#[cfg(unix)]
#[test]
fn a_read_only_old_database_opens_with_its_old_triggers() {
    use std::os::unix::fs::PermissionsExt;

    let (_dir, path) = temp_db();
    let (_plumber, _todo) = old_database(&path);
    let writable = std::fs::metadata(&path).unwrap().permissions();
    let mut read_only = writable.clone();
    read_only.set_mode(0o444);
    std::fs::set_permissions(&path, read_only).unwrap();
    // A superuser writes through the mode bits, so the repair would succeed and
    // there would be nothing to see.
    if std::fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    let before = master(
        &Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap(),
        "%",
    );

    let s = Store::open(&path).expect("a read-only old database still opens");

    // Nothing was repaired (it could not be written): the old triggers, no map.
    assert!(master(s.conn(), "search\\_fts\\_rows%").is_empty());
    assert_eq!(master(s.conn(), "%"), before);
    // It reads: the index is searched as before.
    assert_eq!(s.search("wrench", d(TODAY)).unwrap().len(), 1);
    drop(s);

    // Writable again, the next open repairs it.
    // (SQLite gave the -shm file the database's read-only mode.)
    for entry in std::fs::read_dir(path.parent().unwrap()).unwrap() {
        std::fs::set_permissions(entry.unwrap().path(), writable.clone()).unwrap();
    }
    let s = Store::open(&path).unwrap();
    assert_eq!(master(s.conn(), "search\\_fts\\_rows%").len(), 2);
    assert_search_row_map(s.conn());
}
