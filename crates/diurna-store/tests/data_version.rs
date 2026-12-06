//! `Store::data_version`: SQLite's `PRAGMA data_version`, which moves only when
//! another connection commits (D106).

mod common;

use common::{d, new_item};
use diurna_store::Store;

fn temp_db() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    (dir, path)
}

#[test]
fn data_version_moves_on_another_connections_commit_only() {
    let (_dir, path) = temp_db();
    let mut mine = Store::open(&path).unwrap();
    let before = mine.data_version().unwrap();

    // Its own writes never move it, including a write big enough to run the WAL's
    // auto-checkpoint, and a checkpoint of its own.
    mine.create_item(&new_item("Standup", "2026-12-03", 450, 50))
        .unwrap();
    // One transaction of about 4 MB (over 1000 pages), so the commit runs the
    // WAL's auto-checkpoint.
    mine.conn()
        .execute_batch(
            "CREATE TABLE scratch (x BLOB);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
             INSERT INTO scratch SELECT zeroblob(2048) FROM n;",
        )
        .unwrap();
    mine.add_todo("Mine").unwrap();
    mine.conn()
        .execute_batch("PRAGMA wal_checkpoint(PASSIVE);")
        .unwrap();
    assert_eq!(mine.data_version().unwrap(), before, "own writes");
    assert_eq!(mine.data_version().unwrap(), before, "a read is stable");

    // A read-only connection's reads leave it alone, and so does its opening.
    let reader = Store::open_read_only(&path).unwrap();
    reader
        .occurrences(d("2026-12-03"), d("2026-12-03"))
        .unwrap();
    reader.list_todos().unwrap();
    assert_eq!(mine.data_version().unwrap(), before, "another's reads");

    // Another connection's commit moves it, once per commit seen.
    let mut other = Store::open(&path).unwrap();
    other.add_todo("From outside").unwrap();
    let after = mine.data_version().unwrap();
    assert_ne!(after, before, "another connection committed");
    assert_eq!(mine.data_version().unwrap(), after, "stable until the next");

    // Its own write after that still does not move it.
    mine.add_todo("Mine again").unwrap();
    assert_eq!(mine.data_version().unwrap(), after);
}

#[test]
fn data_version_is_not_moved_by_the_connections_own_backup() {
    let (dir, path) = temp_db();
    let mut mine = Store::open(&path).unwrap();
    mine.add_todo("Mine").unwrap();
    let before = mine.data_version().unwrap();

    // The daily backup (D85) is a `VACUUM INTO` through the app's own connection.
    mine.backup_to(dir.path().join("backup.sqlite")).unwrap();
    assert!(dir.path().join("backup.sqlite").exists(), "the backup ran");
    assert_eq!(mine.data_version().unwrap(), before, "own backup");

    // And a write after it still does not move it either.
    mine.add_todo("Mine again").unwrap();
    assert_eq!(mine.data_version().unwrap(), before);
}
