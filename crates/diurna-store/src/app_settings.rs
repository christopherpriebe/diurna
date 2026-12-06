//! The application's own preferences and database backups.
//!
//! - **App settings** (`app_settings`) are plain `key -> text` pairs that
//!   belong to the app, not to a plugin (plugin settings live under the
//!   plugin's id). They are not part of the undo history and travel with the
//!   database, so a backup restores them too.
//! - **Backups** are written with `VACUUM INTO`, which produces a consistent,
//!   compacted copy even while the database is in WAL mode.

use std::path::Path;

use rusqlite::{params, OptionalExtension};

use crate::{Store, StoreError};

impl Store {
    /// The app setting `key`, if it was ever set.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure.
    pub fn app_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Sets the app setting `key`, replacing any previous value. This is not
    /// an undo step.
    ///
    /// # Errors
    ///
    /// [`StoreError::Sqlite`] on database failure, or when `key` is empty (a
    /// constraint violation).
    pub fn set_app_setting(&mut self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Writes a consistent copy of the whole database to the new file `path`
    /// (`VACUUM INTO`). The copy is a complete Diurna database: opening it
    /// with [`Store::open`] gives the same items, fields, todos and settings, and
    /// carries the live undo history along. The parent directory must exist;
    /// a copy that fails half-way is removed. The file is created exclusively
    /// before `VACUUM INTO` fills it, so a file or link that appears between
    /// the check and the copy is refused, not written through.
    ///
    /// It only reads the database, so it also works on a store from
    /// [`Store::open_read_only`] (the command line's `backup`, D119): SQLite
    /// refuses `VACUUM INTO` while `query_only` is on, so that is switched
    /// off for the copy and on again after it. The connection still cannot
    /// write the file, since it was opened read-only.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidBackupPath`] if `path` is not absolute, not valid
    /// UTF-8 or already exists (nothing is overwritten);
    /// [`StoreError::Sqlite`] if SQLite cannot write the file (a missing
    /// parent directory, no permission, a full disk).
    ///
    /// # Examples
    ///
    /// ```
    /// use diurna_store::Store;
    ///
    /// let dir = tempfile::tempdir()?;
    /// let target = dir.path().join("backup.sqlite");
    /// Store::open_in_memory()?.backup_to(&target)?;
    /// assert_eq!(Store::open(&target)?.list_todos()?.len(), 0);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn backup_to(&self, path: impl AsRef<Path>) -> Result<(), StoreError> {
        let path = path.as_ref();
        let shown = path.display();
        if !path.is_absolute() {
            return Err(StoreError::InvalidBackupPath(format!(
                "{shown} is not an absolute path"
            )));
        }
        let text = path
            .to_str()
            .ok_or_else(|| StoreError::InvalidBackupPath(format!("{shown} is not valid UTF-8")))?;
        if path.symlink_metadata().is_ok() {
            return Err(StoreError::InvalidBackupPath(format!(
                "{shown} already exists"
            )));
        }
        // Created here, exclusively (`O_EXCL`: a name that appeared since the
        // check above, even a link, is refused and never followed), and then
        // filled by `VACUUM INTO`, which accepts an existing empty file.
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(StoreError::InvalidBackupPath(format!(
                    "{shown} already exists"
                )));
            }
            // A missing folder, no permission: reported as SQLite would have.
            Err(e) => {
                return Err(rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
                    Some(format!("cannot create {shown}: {e}")),
                )
                .into());
            }
        }
        let query_only: bool = self
            .conn
            .pragma_query_value(None, "query_only", |r| r.get(0))?;
        if query_only {
            self.conn.pragma_update(None, "query_only", "OFF")?;
        }
        let copied = self.conn.execute("VACUUM INTO ?1", params![text]);
        // Both steps run whatever the other did: a failed copy still leaves
        // `query_only` as it was, and a failed restore does not leave a
        // half-written copy behind. The copy's error is the one reported.
        let restored = if query_only {
            self.conn.pragma_update(None, "query_only", "ON")
        } else {
            Ok(())
        };
        if let Err(e) = copied {
            remove_partial_backup(path);
            return Err(e.into());
        }
        Ok(restored?)
    }
}

/// The first bytes of every SQLite database file.
const SQLITE_HEADER: &[u8] = b"SQLite format 3\0";

/// Removes what a failed `VACUUM INTO` left at `path`, but only if it is
/// plainly that: a regular file that is empty or starts with the SQLite header.
///
/// `path` did not exist when the backup began, yet a file that appeared there
/// since (made by someone else) must never be deleted, and a half-written copy
/// must not be left looking like a backup. Failures to remove are ignored: the
/// caller is already reporting the original error.
fn remove_partial_backup(path: &Path) {
    use std::io::Read;

    let Ok(meta) = path.symlink_metadata() else {
        return;
    };
    if !meta.is_file() {
        return;
    }
    let mut head = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(SQLITE_HEADER.len() as u64).read_to_end(&mut head));
    if read.is_ok() && (head.is_empty() || head == SQLITE_HEADER) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the store's connection has `query_only` on.
    fn query_only(store: &Store) -> bool {
        store
            .conn
            .pragma_query_value(None, "query_only", |r| r.get(0))
            .unwrap()
    }

    /// A read-only store on a fresh database file in `dir`.
    fn read_only_store(dir: &Path) -> Store {
        let path = dir.join("live.sqlite");
        drop(Store::open(&path).unwrap());
        Store::open_read_only(&path).unwrap()
    }

    #[test]
    fn a_backup_leaves_a_read_only_store_query_only() {
        let dir = tempfile::tempdir().unwrap();
        let store = read_only_store(dir.path());
        assert!(query_only(&store));

        let target = dir.path().join("copy.sqlite");
        store.backup_to(&target).unwrap();

        assert!(target.is_file());
        assert!(query_only(&store), "query_only was not restored");
    }

    #[test]
    fn a_failed_backup_leaves_a_read_only_store_query_only() {
        let dir = tempfile::tempdir().unwrap();
        let store = read_only_store(dir.path());

        // The folder is missing, so `VACUUM INTO` itself fails.
        let missing = dir.path().join("none").join("copy.sqlite");
        assert!(matches!(
            store.backup_to(&missing),
            Err(StoreError::Sqlite(_))
        ));
        assert!(query_only(&store), "query_only was not restored");

        // A taken name is refused before anything is switched.
        let taken = dir.path().join("taken.sqlite");
        std::fs::write(&taken, b"mine").unwrap();
        assert!(matches!(
            store.backup_to(&taken),
            Err(StoreError::InvalidBackupPath(_))
        ));
        assert!(query_only(&store));
    }

    #[test]
    fn a_backup_of_a_writable_store_does_not_turn_query_only_on() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_in_memory().unwrap();
        store.backup_to(dir.path().join("copy.sqlite")).unwrap();
        assert!(!query_only(&store));
    }

    #[test]
    fn a_backup_to_an_existing_empty_file_is_refused_and_leaves_it_as_it_was() {
        // SQLite's `VACUUM INTO` would accept an empty file: the store must not.
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("empty.sqlite");
        std::fs::write(&target, b"").unwrap();

        let result = Store::open_in_memory().unwrap().backup_to(&target);

        assert!(matches!(result, Err(StoreError::InvalidBackupPath(_))));
        assert_eq!(std::fs::read(&target).unwrap(), b"");
    }

    #[test]
    fn a_failing_vacuum_leaves_no_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_in_memory().unwrap();
        // `VACUUM` cannot run inside a transaction.
        store.conn.execute_batch("BEGIN").unwrap();
        let target = dir.path().join("copy.sqlite");

        let result = store.backup_to(&target);

        assert!(matches!(result, Err(StoreError::Sqlite(_))), "{result:?}");
        assert!(!target.exists(), "a half-made backup was left behind");
        store.conn.execute_batch("ROLLBACK").unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_backup_to_a_dangling_symlink_is_refused_and_does_not_follow_it() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside.sqlite");
        let link = dir.path().join("link.sqlite");
        std::os::unix::fs::symlink(&outside, &link).unwrap();

        let result = Store::open_in_memory().unwrap().backup_to(&link);

        assert!(matches!(result, Err(StoreError::InvalidBackupPath(_))));
        assert!(!outside.exists());
        assert_eq!(std::fs::read_link(&link).unwrap(), outside);
    }

    fn cleaned(content: &[u8]) -> bool {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.sqlite");
        std::fs::write(&path, content).unwrap();
        remove_partial_backup(&path);
        !path.exists()
    }

    #[test]
    fn a_partial_backup_is_removed() {
        assert!(cleaned(b""));
        assert!(cleaned(b"SQLite format 3\0 and more"));
    }

    #[test]
    fn a_file_that_is_not_ours_is_kept() {
        assert!(!cleaned(b"mine"));
    }

    #[test]
    fn a_directory_or_missing_path_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        remove_partial_backup(dir.path());
        assert!(dir.path().is_dir());
        remove_partial_backup(&dir.path().join("none"));
    }
}
