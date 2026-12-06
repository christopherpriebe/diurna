//! Finding the data folder and opening the database in it, for reading
//! (never creating or changing anything, taking no lock) and for writing
//! (D84's lock and D85's refused copy, or as a guest of the running app, D127).

use std::fs;
use std::path::{Path, PathBuf};

use diurna_api::data_dir::{
    default_data_dir, lock_data_dir, open_store, DataDirLock, LockError, DB_FILE,
};
use diurna_api::plugin_host::PluginHost;
use diurna_api::{self as api};
use diurna_store::{Store, StoreError};

use crate::error::{chain, CliError};

/// The environment a run reads, so tests and `main` decide what the process
/// sees: nothing in the library reads the real environment.
#[derive(Debug, Clone, Default)]
pub struct Environment {
    /// The value of `DIURNA_DATA_DIR`, if it is set.
    pub data_dir: Option<String>,
    /// Whether standard input is a terminal. A lone `-` for the line is
    /// then refused instead of waiting for typing (D111, amended by D112).
    pub stdin_is_terminal: bool,
    /// Whether standard error is a terminal. Only then does a write print the
    /// `undo: diurna undo STEP` hint (D126): a script's stderr stays as it was.
    pub stderr_is_terminal: bool,
}

/// The data folder to use: `--data-dir`, else a non-empty `DIURNA_DATA_DIR`,
/// else Diurna's own folder (`-dev` in a debug build, D84).
///
/// # Errors
///
/// [`CliError::Io`] if there is no flag, no variable and the platform has no
/// user data folder.
pub fn resolve(flag: Option<&str>, variable: Option<&str>) -> Result<PathBuf, CliError> {
    if let Some(dir) = flag {
        return Ok(PathBuf::from(dir));
    }
    if let Some(dir) = variable.filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    default_data_dir(cfg!(debug_assertions))
        .ok_or_else(|| CliError::Io("cannot find the user data folder; pass --data-dir".to_owned()))
}

/// The database file in the data folder `dir`.
pub fn database_path(dir: &Path) -> PathBuf {
    dir.join(DB_FILE)
}

/// Whether the database file exists. A path that cannot be examined counts
/// as present, so the open reports the real reason.
pub fn database_exists(dir: &Path) -> bool {
    database_path(dir).try_exists().unwrap_or(true)
}

/// The folder for the plugins' pre-upgrade backups.
pub fn plugins_dir(dir: &Path) -> PathBuf {
    dir.join("plugins")
}

/// Opens the existing database for reading. Creates nothing, switches
/// nothing and takes no lock, so it works while the app runs.
///
/// # Errors
///
/// [`CliError::NoDatabase`] if there is no database file;
/// [`CliError::Database`] if it is refused (older, newer, not Diurna's) or
/// cannot be opened.
pub fn open_read(dir: &Path) -> Result<Store, CliError> {
    let path = database_path(dir);
    if !database_exists(dir) {
        return Err(CliError::NoDatabase { path });
    }
    Store::open_read_only(&path).map_err(|e| read_failure(&path, &e))
}

fn read_failure(path: &Path, error: &StoreError) -> CliError {
    CliError::Database(format!(
        "cannot read the database {}: {}",
        path.display(),
        chain(error)
    ))
}

/// A database open for writing: either the only writer on the folder, with
/// its lock held for as long as it lives, or a guest of the running app
/// (D127). The store is dropped before the lock is released.
#[derive(Debug)]
pub struct Writable {
    /// The open database.
    pub store: Store,
    /// Keeps the app out of the folder. `None` for a guest, which holds no
    /// lock because the app holds it.
    _lock: Option<DataDirLock>,
}

impl Writable {
    /// Whether the app holds the folder and this is a guest of it (D127): the
    /// database was opened without D85's copy and without taking the lock, and
    /// the caller must not upgrade plugins' stored values.
    pub fn is_guest(&self) -> bool {
        self._lock.is_none()
    }
}

/// Opens the database for writing: creates the folder (and, with `create`,
/// the database) and tries D84's lock.
///
/// - **Lock free:** the only writer. The lock is held and the database opened
///   with D85's refused copy.
/// - **Lock held (the app is running):** a guest (D127). No lock, and
///   `Store::open` directly, with no copy: a copy of a file being written may
///   tear, and a running app proves the file is fine. SQLite serialises the
///   two writers (each mutation is one `BEGIN IMMEDIATE`, with a 5 s wait).
///
/// Without `create` a missing database is [`CliError::NoDatabase`], before
/// anything is created or locked.
///
/// # Errors
///
/// [`CliError::Locked`] if the app holds a folder that has no database yet
/// (a guest does not create one); [`CliError::Io`] if the folder or lock file
/// cannot be made; [`CliError::Database`] if the database is refused or cannot
/// be opened (as the only writer a refused one is copied to `backups/` first;
/// as a guest it is not copied, and the message says the running Diurna has it
/// open).
pub fn open_write(dir: &Path, create: bool) -> Result<Writable, CliError> {
    if !create && !database_exists(dir) {
        return Err(CliError::NoDatabase {
            path: database_path(dir),
        });
    }
    fs::create_dir_all(dir).map_err(|e| {
        CliError::Io(format!(
            "cannot create the data folder {}: {e}",
            dir.display()
        ))
    })?;
    match lock_data_dir(dir) {
        Ok(lock) => {
            let store =
                open_store(&database_path(dir)).map_err(|e| CliError::Database(chain(&e)))?;
            Ok(Writable {
                store,
                _lock: Some(lock),
            })
        }
        Err(LockError::Held { dir }) => open_guest(dir),
        Err(other) => Err(CliError::Io(chain(&other))),
    }
}

/// Opens the database of a folder the running app holds, as a guest (D127).
fn open_guest(dir: PathBuf) -> Result<Writable, CliError> {
    let path = database_path(&dir);
    if !database_exists(&dir) {
        // The app is starting and has not made its database yet: leave that
        // to it.
        return Err(CliError::Locked { dir });
    }
    let store = Store::open(&path).map_err(|e| match e {
        StoreError::DatabaseTooOld | StoreError::SchemaTooNew { .. } => {
            CliError::Database(format!(
                "this build of diurna cannot use the database the running Diurna has open: {}",
                chain(&e)
            ))
        }
        other => CliError::Database(chain(&other)),
    })?;
    Ok(Writable { store, _lock: None })
}

/// Refuses a guest's `add`, `edit` or `type` (`action` names it, as the words
/// of "close it to ...") when the running app is a different build (D127):
/// some built-in plugin's stored values are in a form this build's plugin
/// would change (or has not reached), so reading a line with it could differ
/// from what the app does. The check is [`api::built_in_upgrades_differ`],
/// with the limits that lists. A guest only knows that the folder's lock is
/// held, not by whom: another `diurna` process holding it is taken for the
/// app, and the messages say "Diurna is running" all the same.
///
/// # Errors
///
/// [`CliError::OtherBuild`] naming the plugins; [`CliError::Api`] if the
/// settings cannot be read.
pub fn require_same_build(
    dir: &Path,
    store: &Store,
    host: &PluginHost,
    action: &'static str,
) -> Result<(), CliError> {
    let plugins = api::built_in_upgrades_differ(store, host)?;
    if plugins.is_empty() {
        Ok(())
    } else {
        Err(CliError::OtherBuild {
            action,
            dir: dir.to_path_buf(),
            plugins,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_beats_the_variable_which_beats_the_default() {
        assert_eq!(
            resolve(Some("/flag"), Some("/var")).expect("flag"),
            Path::new("/flag")
        );
        assert_eq!(
            resolve(None, Some("/var")).expect("variable"),
            Path::new("/var")
        );
        let default = default_data_dir(cfg!(debug_assertions));
        assert_eq!(resolve(None, Some("")).ok(), default);
        assert_eq!(resolve(None, None).ok(), default);
    }

    #[test]
    fn a_missing_database_is_no_database_for_a_read_and_an_undo() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(matches!(
            open_read(dir.path()),
            Err(CliError::NoDatabase { .. })
        ));
        assert!(matches!(
            open_write(dir.path(), false),
            Err(CliError::NoDatabase { .. })
        ));
        assert_eq!(fs::read_dir(dir.path()).expect("readable").count(), 0);
    }

    #[test]
    fn a_held_folder_opens_a_guest_that_writes_and_leaves_the_lock_alone() {
        let dir = tempfile::tempdir().expect("temp dir");
        drop(open_write(dir.path(), true).expect("created"));
        let held = lock_data_dir(dir.path()).expect("free");

        let mut guest = open_write(dir.path(), true).expect("a guest");
        assert!(guest.is_guest());
        guest.store.add_todo("Guest").expect("a guest writes");
        drop(guest);
        assert!(matches!(
            lock_data_dir(dir.path()),
            Err(LockError::Held { .. })
        ));
        assert!(!dir.path().join("backups").exists());
        let read = open_read(dir.path()).expect("a read");
        assert_eq!(read.list_todos().expect("todos").len(), 1);
        drop(read);

        drop(held);
        let writer = open_write(dir.path(), true).expect("the only writer");
        assert!(!writer.is_guest());
    }

    #[test]
    fn a_held_folder_without_a_database_is_not_created_by_a_guest() {
        let dir = tempfile::tempdir().expect("temp dir");
        let _held = lock_data_dir(dir.path()).expect("free");

        assert!(matches!(
            open_write(dir.path(), true),
            Err(CliError::Locked { .. })
        ));
        assert!(!database_exists(dir.path()));
    }
}
