//! The database schema: one baseline, created in a new database.
//!
//! There is no migration chain (D66). A new database gets the whole schema in
//! one go and is stamped with `PRAGMA user_version` = [`latest_version`] and
//! `PRAGMA application_id` = [`APPLICATION_ID`]. A database that is not at the
//! baseline is refused: one from an older build with
//! [`StoreError::DatabaseTooOld`] (the user deletes it), one from a newer
//! build with [`StoreError::SchemaTooNew`], and a file that is not a Diurna
//! database at all with [`StoreError::NotADiurnaDatabase`]. To change the
//! schema, edit the baseline.
//!
//! The application id exists because the baseline reuses `user_version` 1,
//! which the earlier migration chain also went through: a nonzero
//! `user_version` without any application id is a database from an older
//! build, whatever the number. A file with another application's id, or with
//! neither id nor version but with tables in it, belongs to someone else and
//! is left alone.
//!
//! A database made before D77 is at the same version, but has the old search
//! triggers, which scan the whole index on every edit, and no
//! `search_fts_rows` map. [`prepare`] brings it to the current shape at open,
//! in one transaction and before anything writes: it runs the part of
//! `baseline.sql` between the `search-row-map` markers (the map, its index and
//! the search triggers; there is no second copy of that SQL), after dropping
//! the old search triggers, and fills the map from `search_fts`. It is
//! detected by the missing map table, so a second open does nothing; a
//! database that cannot be written (`SQLITE_READONLY`) is opened as it is, with
//! the old triggers, and repaired by the first open that can write; the
//! version, the undo triggers and the undo history are not touched (D77).
//!
//! The baseline is two parts, run in one transaction:
//!
//! - `baseline.sql`, checked in: every table, index, `CHECK`, foreign key and
//!   the non-undo triggers. This is where the schema's invariants live; the
//!   crate-level documentation summarises them and the comments in the SQL give
//!   the reasons behind the less obvious ones. Keep every statement shallow: a
//!   test refuses nested subqueries beyond a small depth, because macOS's
//!   system SQLite (3.43) fails with "parser stack overflow" on deep ones, and
//!   with it the `sqlite3` CLI, DB browsers and Python.
//! - The undo triggers of every user table, generated at open time from the
//!   table and column lists in [`crate::undo`]'s generator, so a column cannot
//!   be added to the SQL without the triggers being asked to save it (a test
//!   checks the live schema against the triggers).

use rusqlite::{Connection, TransactionBehavior};

use crate::undo::undo_triggers_sql;
use crate::StoreError;

/// The schema version of the baseline, which is the version every database is
/// at after [`Store::open`](crate::Store::open).
const BASELINE_VERSION: u32 = 1;

/// Written to the database header's `application_id` when the baseline is
/// created: "DURN" in ASCII. It tells a database of this schema from one an
/// older build made, whose `user_version` is not comparable.
const APPLICATION_ID: i32 = 0x4455_524E;

/// The tables, indexes and fixed triggers of the baseline schema.
const BASELINE_SQL: &str = include_str!("baseline.sql");

/// The line of `baseline.sql` that starts the part [`repair_search_row_map`]
/// runs on its own: the search row map, its index and the search triggers.
const SEARCH_ROW_MAP_BEGIN: &str = "-- search-row-map:begin";

/// The line that ends that part.
const SEARCH_ROW_MAP_END: &str = "-- search-row-map:end";

/// The schema version of the baseline, which every open
/// [`Store`](crate::Store) is at.
pub fn latest_version() -> u32 {
    BASELINE_VERSION
}

/// Reads the schema version recorded in `conn`.
pub(crate) fn schema_version(conn: &Connection) -> Result<u32, StoreError> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

/// What the header of an opened database says about its schema.
#[derive(Debug, PartialEq, Eq)]
enum Header {
    /// Never initialised: version 0, no application id and no tables.
    New,
    /// At the baseline.
    Current,
    /// Made by a newer build of Diurna.
    Newer(u32),
    /// Made by an older build of Diurna: no application id and a nonzero
    /// version (the migration chain before the baseline), or Diurna's id and a
    /// version below the baseline's (a baseline since replaced).
    Older,
    /// Not a Diurna database: another application's id, or no id and no
    /// version but tables.
    Foreign,
}

/// Classifies `conn` by its `user_version`, `application_id` and contents.
fn read_header(conn: &Connection) -> Result<Header, StoreError> {
    let version = schema_version(conn)?;
    let application_id: i32 = conn.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    Ok(match (application_id, version) {
        (0, 0) => {
            let objects: i64 =
                conn.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
            if objects == 0 {
                Header::New
            } else {
                Header::Foreign
            }
        }
        (0, _) => Header::Older,
        (APPLICATION_ID, BASELINE_VERSION) => Header::Current,
        (APPLICATION_ID, v) if v > BASELINE_VERSION => Header::Newer(v),
        (APPLICATION_ID, _) => Header::Older,
        _ => Header::Foreign,
    })
}

/// Whether `conn` still needs the baseline (it is a new database), or is
/// already at it. Fails for a database that is neither.
fn needs_baseline(conn: &Connection) -> Result<bool, StoreError> {
    match read_header(conn)? {
        Header::New => Ok(true),
        Header::Current => Ok(false),
        Header::Newer(found) => Err(StoreError::SchemaTooNew {
            found,
            supported: BASELINE_VERSION,
        }),
        Header::Older => Err(StoreError::DatabaseTooOld),
        Header::Foreign => Err(StoreError::NotADiurnaDatabase),
    }
}

/// Checks the header of `conn` without changing anything, so a file that is
/// going to be refused is refused before any pragma writes to it.
///
/// Fails like [`prepare`] does for a database that is not new and not at the
/// baseline.
pub(crate) fn check_header(conn: &Connection) -> Result<(), StoreError> {
    needs_baseline(conn).map(|_| ())
}

/// Like [`check_header`], and also refuses a database that was never
/// initialised (version 0, no tables) with [`StoreError::NotADiurnaDatabase`]:
/// a read-only open cannot create the schema, so there is nothing to read.
pub(crate) fn check_initialised(conn: &Connection) -> Result<(), StoreError> {
    if needs_baseline(conn)? {
        return Err(StoreError::NotADiurnaDatabase);
    }
    Ok(())
}

/// The SQL of the search row map, its index and the search triggers, taken
/// from `baseline.sql` between its markers. `None` only if the markers were
/// removed from the file, which a unit test rules out.
fn search_row_map_sql() -> Option<&'static str> {
    let after = BASELINE_SQL.split_once(SEARCH_ROW_MAP_BEGIN)?.1;
    Some(after.split_once(SEARCH_ROW_MAP_END)?.0)
}

/// Whether the database has the search row map (D77): every database made
/// from the current baseline does, one made before it does not.
fn has_search_row_map(conn: &Connection) -> Result<bool, StoreError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'search_fts_rows')",
        [],
        |r| r.get(0),
    )?)
}

/// Brings a database made before D77 to the current search shape: drops its
/// search triggers, creates the map, its index and the current triggers from
/// `baseline.sql`, and fills the map from `search_fts`. One transaction: on an
/// error the database is as it was.
fn repair_search_row_map(conn: &mut Connection) -> Result<(), rusqlite::Error> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Another opener may have repaired it while this one waited for the lock.
    let present: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'search_fts_rows')",
        [],
        |r| r.get(0),
    )?;
    if present {
        return Ok(());
    }
    let sql = search_row_map_sql().ok_or(rusqlite::Error::InvalidQuery)?;
    let old: Vec<String> = tx
        .prepare(
            "SELECT name FROM sqlite_schema
             WHERE type = 'trigger' AND name LIKE 'search\\_%' ESCAPE '\\'",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for name in old {
        tx.execute_batch(&format!("DROP TRIGGER \"{}\"", name.replace('"', "\"\"")))?;
    }
    tx.execute_batch(sql)?;
    tx.execute(
        "INSERT INTO search_fts_rows (rowid, kind, ref_id, day)
         SELECT rowid, kind, ref_id, day FROM search_fts",
        [],
    )?;
    tx.commit()
}

/// Makes `conn` ready: creates the baseline in a new database, brings a
/// database made before D77 to the current search shape, and checks that an
/// existing one is at the baseline.
///
/// Fails with [`StoreError::DatabaseTooOld`] for a database from an older
/// build, [`StoreError::SchemaTooNew`] for one from a newer build,
/// [`StoreError::NotADiurnaDatabase`] for someone else's file, and
/// [`StoreError::Sqlite`] if creating the schema fails (the creation is rolled
/// back, leaving the file untouched), and [`StoreError::SearchRowMapRepair`]
/// if the search repair of an old database fails (also rolled back). A repair
/// that cannot run because the database is read-only is skipped, not an error.
pub(crate) fn prepare(conn: &mut Connection) -> Result<(), StoreError> {
    if !needs_baseline(conn)? {
        if !has_search_row_map(conn)? {
            match repair_search_row_map(conn) {
                Ok(()) => {}
                // A read-only file or medium (a copy on a read-only disk, a
                // file with its write bit cleared): the repair cannot run
                // and nothing could be written to the database anyway, so it
                // opens with the old triggers, as it did before D99, and is
                // repaired by the first open that can write.
                Err(rusqlite::Error::SqliteFailure(e, _))
                    if e.code == rusqlite::ErrorCode::ReadOnly => {}
                Err(e) => return Err(StoreError::SearchRowMapRepair(e)),
            }
        }
        return Ok(());
    }
    // IMMEDIATE takes the write lock up front, so a concurrent opener waits
    // and then sees the finished baseline instead of creating it again.
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !needs_baseline(&tx)? {
        return Ok(());
    }
    tx.execute_batch(BASELINE_SQL)?;
    tx.execute_batch(&undo_triggers_sql())?;
    tx.pragma_update(None, "application_id", APPLICATION_ID)?;
    tx.pragma_update(None, "user_version", BASELINE_VERSION)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_row_map_section_holds_the_map_and_all_nine_triggers() {
        let sql = search_row_map_sql().expect("baseline.sql keeps its markers");
        assert!(sql.contains("CREATE TABLE search_fts_rows"));
        assert!(sql.contains("CREATE INDEX search_fts_rows_ref"));
        assert_eq!(sql.matches("CREATE TRIGGER search_").count(), 9);
        assert!(!sql.contains("search_fts USING"), "the index stays outside");
        assert!(
            !sql.contains("undo_"),
            "no undo table or trigger is part of it"
        );
    }
}
