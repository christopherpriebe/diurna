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

/// Makes `conn` ready: creates the baseline in a new database and checks that
/// an existing one is at it.
///
/// Fails with [`StoreError::DatabaseTooOld`] for a database from an older
/// build, [`StoreError::SchemaTooNew`] for one from a newer build,
/// [`StoreError::NotADiurnaDatabase`] for someone else's file, and
/// [`StoreError::Sqlite`] if creating the schema fails (the creation is rolled
/// back, leaving the file untouched).
pub(crate) fn prepare(conn: &mut Connection) -> Result<(), StoreError> {
    if !needs_baseline(conn)? {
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
