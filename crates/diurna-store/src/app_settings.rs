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
    /// a copy that fails half-way is removed.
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
        if let Err(e) = self.conn.execute("VACUUM INTO ?1", params![text]) {
            remove_partial_backup(path);
            return Err(e.into());
        }
        Ok(())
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
