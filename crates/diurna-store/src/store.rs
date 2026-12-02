//! Connection handling.
//!
//! [`Store`] is the only way to get a database connection. It applies the
//! connection settings the schema relies on (foreign keys, WAL, a busy
//! timeout) and creates or checks the schema before returning, so any `Store`
//! is ready to use.

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::{schema, StoreError};

/// An open Diurna database with the baseline schema.
///
/// Every `Store` has had foreign key enforcement switched on and the schema
/// created or checked, so the schema invariants described in the
/// [crate documentation](crate) hold for anything written through it.
#[derive(Debug)]
pub struct Store {
    pub(crate) conn: Connection,
}

impl Store {
    /// Opens (creating if needed) the database at `path`, enables foreign keys
    /// and WAL, and creates the schema if the database is new.
    ///
    /// Concurrent openers are safe: a locked database is waited on for a few
    /// seconds, and the schema is created under the write lock so it is
    /// created once.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] if the file cannot be opened or is not
    /// a database, stays locked past the timeout, or creating the schema fails;
    /// [`StoreError::DatabaseTooOld`] if it was made by an older build, which
    /// is never migrated (D66); [`StoreError::SchemaTooNew`] if it was written
    /// by a newer Diurna; and [`StoreError::NotADiurnaDatabase`] if it is
    /// someone else's database. A refused file is not modified.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        // Wait for a concurrent opener instead of failing with SQLITE_BUSY.
        conn.busy_timeout(Duration::from_secs(5))?;
        // Before WAL: a refused file must not be switched to another journal
        // mode (a persistent change).
        schema::check_header(&conn)?;
        enable_wal(&conn)?;
        Self::init(conn)
    }

    /// Opens a private in-memory database, for tests. It gets the schema like
    /// a file database but is discarded when the `Store` is dropped.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] if SQLite cannot create the database or
    /// creating the schema fails.
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_store::{latest_version, Store};
    ///
    /// let store = Store::open_in_memory()?;
    /// assert_eq!(store.schema_version()?, latest_version());
    /// # Ok::<(), diurna_store::StoreError>(())
    /// ```
    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self, StoreError> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // REPLACE conflict resolution deletes the old row without firing
        // delete triggers unless this is on, which would leave stale rows in
        // the search index (`search_fts`).
        conn.pragma_update(None, "recursive_triggers", "ON")?;
        schema::prepare(&mut conn)?;
        Ok(Self { conn })
    }

    /// The underlying connection, for white-box tests of the schema.
    ///
    /// Only available with the `test-support` feature, which this crate's own
    /// tests enable. Production code goes through the typed operations on
    /// `Store`, which keep the undo log and search index consistent.
    #[cfg(any(test, feature = "test-support"))]
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// A number that grows with every row this connection has changed (undo
    /// and the bookkeeping of the undo log included), and never otherwise:
    /// two reads that see the same number saw the same data. Cheap; used to
    /// fingerprint what a command preview saw (D55).
    pub fn change_counter(&self) -> u64 {
        self.conn.total_changes()
    }

    /// The schema version recorded in the database; equal to
    /// [`latest_version`](crate::latest_version) for any open `Store`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Sqlite`] if the version cannot be read.
    pub fn schema_version(&self) -> Result<u32, StoreError> {
        schema::schema_version(&self.conn)
    }
}

/// Switches to WAL. Concurrent openers can make the first switch fail with
/// SQLITE_BUSY without consulting the busy handler, so retry briefly.
fn enable_wal(conn: &Connection) -> Result<(), StoreError> {
    let mut attempts = 0;
    loop {
        match conn.pragma_update(None, "journal_mode", "WAL") {
            Ok(()) => return Ok(()),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.code == rusqlite::ErrorCode::DatabaseBusy && attempts < 100 =>
            {
                attempts += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e.into()),
        }
    }
}
