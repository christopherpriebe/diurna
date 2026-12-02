//! Connection handling.
//!
//! [`Store`] is the only way to get a database connection. It applies the
//! connection settings the schema relies on (foreign keys, WAL, a busy
//! timeout) and creates or checks the schema before returning, so any `Store`
//! is ready to use.

use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::Connection;

use crate::{schema, StoreError};

/// How long each wait for the lock lasts while [`Store::open`] runs, before
/// it fails with SQLITE_BUSY.
///
/// A first open syncs the disk several times while it holds the lock (the
/// switch to WAL, the baseline's commit, the checkpoint on close); on a slow
/// disk under load that has taken over 5 s, so the wait is generous (D76).
const OPEN_BUSY_TIMEOUT: Duration = Duration::from_secs(30);

/// How long each wait for the lock lasts once the store is open, so a
/// command against a database another process holds fails after a few
/// seconds instead of stalling (D76).
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// How many prepared statements a connection keeps for `prepare_cached`.
const STATEMENT_CACHE_CAPACITY: usize = 64;

/// How long [`enable_wal`] sleeps between attempts.
const WAL_RETRY_INTERVAL: Duration = Duration::from_millis(20);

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
    /// Concurrent openers are safe: while opening, each wait for a locked
    /// database lasts up to 30 seconds, and the schema is created under the
    /// write lock so it is created once. Once open, a wait lasts up to 5
    /// seconds.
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
        conn.busy_timeout(OPEN_BUSY_TIMEOUT)?;
        // Before WAL: a refused file must not be switched to another journal
        // mode (a persistent change).
        schema::check_header(&conn)?;
        enable_wal(&conn)?;
        let store = Self::init(conn)?;
        store.conn.busy_timeout(BUSY_TIMEOUT)?;
        Ok(store)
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
        // The hot reads (the range query, item and todo reads, field and
        // collection reads) use `prepare_cached`; rusqlite keeps 16 by default,
        // fewer than those plus the per-query variants search builds, so a view
        // load would re-prepare statements it evicted itself.
        conn.set_prepared_statement_cache_capacity(STATEMENT_CACHE_CAPACITY);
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
/// SQLITE_BUSY without consulting the busy handler, so it is retried for as
/// long as the busy handler would wait ([`OPEN_BUSY_TIMEOUT`]).
fn enable_wal(conn: &Connection) -> Result<(), StoreError> {
    let started = Instant::now();
    loop {
        match conn.pragma_update(None, "journal_mode", "WAL") {
            Ok(()) => return Ok(()),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.code == rusqlite::ErrorCode::DatabaseBusy
                    && started.elapsed() < OPEN_BUSY_TIMEOUT =>
            {
                std::thread::sleep(WAL_RETRY_INTERVAL);
            }
            Err(e) => return Err(e.into()),
        }
    }
}
