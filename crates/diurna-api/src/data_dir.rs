//! The data folder: where it is, who may use it, and the database in it.
//!
//! Diurna keeps everything in one folder (`diurna.sqlite`, `plugins/`,
//! `backups/`, `logs/`). The desktop app and the command line both find it,
//! lock it and open the database the same way, so that code lives here and
//! not in either of them.
//!
//! - [`default_data_dir`] is the folder Tauri's `app_data_dir()` would name
//!   for the app, with the `-dev` sibling of a debug build (D84), without
//!   needing Tauri. [`data_dir_for`] is the `-dev` rule itself, for a caller
//!   that already has the folder.
//! - [`lock_data_dir`] keeps two processes from opening one database (D84).
//! - [`open_store`] opens the database, and for a database refused as older
//!   or newer than this build it first copies the file aside (D85, D66).
//! - [`move_aside_target`] and [`move_aside`] rename a refused or damaged
//!   database into `backups/`, so that the app can start on a new one (D129).
//!
//! # Examples
//!
//! ```
//! use diurna_api::data_dir::{lock_data_dir, open_store, DB_FILE};
//!
//! let dir = tempfile::tempdir().expect("temp dir");
//! let _lock = lock_data_dir(dir.path()).expect("the folder is free");
//! let store = open_store(&dir.path().join(DB_FILE)).expect("a new database");
//! assert_eq!(store.schema_version().expect("version"), diurna_store::latest_version());
//! ```

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use diurna_host::DEV_DATA_SUFFIX;
use diurna_store::{Store, StoreError};

/// File name of the database inside the app data directory.
pub const DB_FILE: &str = "diurna.sqlite";

/// File name of the lock file inside the data folder (see [`lock_data_dir`]).
pub const LOCK_FILE: &str = "diurna.lock";

/// The app identifier, which names the data folder. It must equal the
/// `identifier` in `app/src-tauri/tauri.conf.json` (a test checks), because
/// Tauri computes the app's folder from that one.
pub const APP_IDENTIFIER: &str = "app.diurna";

/// The folder, next to the database, where backups, refused copies and
/// databases moved aside go.
const BACKUPS_DIR: &str = "backups";

/// The data folder to use when none is given: the user data folder joined
/// with [`APP_IDENTIFIER`], computed the way Tauri does
/// (`~/Library/Application Support/app.diurna` on macOS,
/// `$XDG_DATA_HOME/app.diurna` on Linux, `%APPDATA%\app.diurna` on Windows),
/// then passed through [`data_dir_for`]: with `debug` it is the `-dev`
/// sibling (`app.diurna-dev`, D84).
///
/// Returns `None` if the platform has no user data folder.
pub fn default_data_dir(debug: bool) -> Option<PathBuf> {
    dirs::data_dir().map(|user_data| data_dir_in(&user_data, debug))
}

/// The data folder under `user_data`, the user data directory (see
/// [`default_data_dir`]).
fn data_dir_in(user_data: &Path, debug: bool) -> PathBuf {
    data_dir_for(&user_data.join(APP_IDENTIFIER), debug)
}

/// The data folder to use, given the one Tauri resolves for the app (`base`,
/// e.g. `~/.local/share/app.diurna`).
///
/// A release build uses `base` unchanged. A debug build uses the sibling folder
/// whose name is `base`'s with [`DEV_DATA_SUFFIX`] added (`app.diurna-dev`), so
/// that `cargo xtask dev` and debug builds never open the installed app's
/// database (D84).
///
/// # Examples
///
/// ```
/// use std::path::Path;
/// use diurna_api::data_dir::data_dir_for;
///
/// let base = Path::new("/data/app.diurna");
/// assert_eq!(data_dir_for(base, false), base);
/// assert_eq!(data_dir_for(base, true), Path::new("/data/app.diurna-dev"));
/// ```
pub fn data_dir_for(base: &Path, debug: bool) -> PathBuf {
    if !debug {
        return base.to_path_buf();
    }
    let mut name = base.file_name().unwrap_or_default().to_os_string();
    name.push(DEV_DATA_SUFFIX);
    base.with_file_name(name)
}

/// Proof that this process holds the lock on a data folder.
///
/// While it lives, another process's [`lock_data_dir`] on the same folder is
/// refused. The lock is released when this is dropped or when the process ends,
/// even by a crash, because the operating system owns it.
#[derive(Debug)]
pub struct DataDirLock {
    /// The open lock file; the lock belongs to this handle.
    _file: File,
}

/// Why [`lock_data_dir`] failed.
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// Another process holds the lock: Diurna is running with this folder.
    #[error("Diurna is already running with the data folder {}; close it first", dir.display())]
    Held {
        /// The data folder that is locked.
        dir: PathBuf,
    },
    /// The lock file could not be opened or created (a missing folder, say).
    #[error("cannot open the lock file {}", path.display())]
    Open {
        /// The lock file.
        path: PathBuf,
        /// What the filesystem said.
        #[source]
        source: io::Error,
    },
    /// The lock file is open but locking it failed for a reason other than
    /// someone else holding it.
    #[error("cannot lock the lock file {}", path.display())]
    Lock {
        /// The lock file.
        path: PathBuf,
        /// What the filesystem said.
        #[source]
        source: io::Error,
    },
}

/// Takes the lock on the data folder `dir`, so two Diurna processes never open
/// one database (D84).
///
/// It opens (creating if needed) [`LOCK_FILE`] in `dir` and takes an exclusive
/// advisory lock on it without waiting. The folder must exist.
///
/// # Errors
///
/// [`LockError::Held`] if another process holds the lock; [`LockError::Open`]
/// or [`LockError::Lock`] if the lock file cannot be opened or locked, which
/// name the file. A filesystem that does not support locks is not an error:
/// the app starts without the protection rather than not at all.
///
/// # Examples
///
/// ```
/// use diurna_api::data_dir::{lock_data_dir, LockError};
///
/// let dir = tempfile::tempdir().expect("temp dir");
/// let first = lock_data_dir(dir.path()).expect("the folder is free");
/// assert!(matches!(lock_data_dir(dir.path()), Err(LockError::Held { .. })));
/// drop(first);
/// lock_data_dir(dir.path()).expect("free again once the first is dropped");
/// ```
pub fn lock_data_dir(dir: &Path) -> Result<DataDirLock, LockError> {
    use fs::TryLockError;

    let path = dir.join(LOCK_FILE);
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|source| LockError::Open {
            path: path.clone(),
            source,
        })?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            return Err(LockError::Held {
                dir: dir.to_path_buf(),
            })
        }
        // A filesystem without locks must not stop the app from starting.
        Err(TryLockError::Error(e)) if e.kind() == io::ErrorKind::Unsupported => {}
        Err(TryLockError::Error(source)) => return Err(LockError::Lock { path, source }),
    }
    Ok(DataDirLock { _file: file })
}

/// The suffixes of a database's files: the database itself, its write-ahead
/// log and the log's index.
const DB_SUFFIXES: [&str; 3] = ["", "-wal", "-shm"];

/// The start of the name of a refused database's copy (D85).
const REFUSED_PREFIX: &str = "refused";

/// The start of the name of a database file moved aside (D129).
const MOVED_ASIDE_PREFIX: &str = "moved-aside";

/// The local date and time as the names of copies carry it
/// (`2026-12-05-101500`).
fn local_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d-%H%M%S").to_string()
}

/// The first of `<prefix>-<stem>-<stamp>.sqlite`,
/// `<prefix>-<stem>-<stamp>-2.sqlite`, ... in `dir` that is free: neither it
/// nor its `-wal` or `-shm` sibling exists (a dangling link counts as taken).
/// `None` only if every number is taken.
fn free_name(dir: &Path, prefix: &str, stem: &str, stamp: &str) -> Option<PathBuf> {
    let taken = |main: &Path| {
        DB_SUFFIXES
            .iter()
            .any(|ext| with_suffix(main, ext).symlink_metadata().is_ok())
    };
    std::iter::once(format!("{prefix}-{stem}-{stamp}.sqlite"))
        .chain((2..).map(|n| format!("{prefix}-{stem}-{stamp}-{n}.sqlite")))
        .map(|name| dir.join(name))
        .find(|main| !taken(main))
}

/// Appends `suffix` to the last component of `path` (`a.sqlite` and `-wal`
/// make `a.sqlite-wal`).
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

/// Copies the database file `db` (and its `-wal` and `-shm` files, if there
/// are any) to `backups/refused-<stem>-<local date and time>.sqlite` next to
/// it, with `-wal` and `-shm` added for the others, and returns the path of the
/// copy of the main file. A name that is taken (by any of the three files) gets
/// `-2`, `-3`, ... so nothing is overwritten. A copy that fails halfway is
/// removed.
///
/// A refused file that is still the one already copied is not copied again:
/// every launch of a build that refuses it would otherwise add another full
/// copy. The copy keeps the source's modification time, and an existing
/// `refused-<stem>-*.sqlite` with the same length and modification time as
/// `db` (and a `-wal` of the same length) counts as that copy; its path is
/// returned.
fn copy_refused(db: &Path) -> io::Result<PathBuf> {
    let dir = db.parent().unwrap_or(Path::new("")).join(BACKUPS_DIR);
    fs::create_dir_all(&dir)?;
    let stem = db.file_stem().unwrap_or_default().to_string_lossy();
    if let Some(existing) = already_copied(db, &dir, &stem) {
        return Ok(existing);
    }
    let main = free_name(&dir, REFUSED_PREFIX, &stem, &local_stamp())
        .ok_or_else(|| io::Error::other("no free name for the copy"))?;
    let mut made = Vec::new();
    for ext in DB_SUFFIXES {
        let from = with_suffix(db, ext);
        if ext.is_empty() || from.symlink_metadata().is_ok() {
            let to = with_suffix(&main, ext);
            // `create_new`: never overwrite, even if a file appeared since the name was chosen.
            let copied = File::open(&from).and_then(|mut src| {
                let mut dst = OpenOptions::new().write(true).create_new(true).open(&to)?;
                made.push(to.clone());
                io::copy(&mut src, &mut dst)?;
                // So the next refusal can tell that the source is unchanged.
                dst.set_modified(src.metadata()?.modified()?)
            });
            if let Err(e) = copied {
                for file in &made {
                    // Best effort: the copy is already a failure being reported.
                    let _ = fs::remove_file(file);
                }
                return Err(e);
            }
        }
    }
    Ok(main)
}

/// The `refused-<stem>-*.sqlite` copy in `dir` that [`copy_refused`] made of
/// the database `db` as it is now, if there is one: a main file with the same
/// length and modification time as `db`, and a `-wal` of the same length (none
/// counts as empty). Anything unreadable counts as not matching.
fn already_copied(db: &Path, dir: &Path, stem: &str) -> Option<PathBuf> {
    let wal_len = |main: &Path| {
        with_suffix(main, "-wal")
            .metadata()
            .map_or(0, |meta| meta.len())
    };
    let source = db.metadata().ok()?;
    let (len, modified) = (source.len(), source.modified().ok()?);
    let prefix = format!("{REFUSED_PREFIX}-{stem}-");
    fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with(&prefix) && name.ends_with(".sqlite")
        })
        .map(|entry| entry.path())
        .find(|copy| {
            copy.metadata().is_ok_and(|meta| {
                meta.len() == len
                    && meta.modified().is_ok_and(|m| m == modified)
                    && wal_len(copy) == wal_len(db)
            })
        })
}

/// What [`copy_refused`] did about a refused database, as the message of
/// [`OpenError::Refused`] says it.
fn copy_note(copy: &io::Result<PathBuf>) -> String {
    match copy {
        Ok(copy) => format!("a copy was saved as {}", copy.display()),
        Err(e) => format!("a copy could not be saved: {e}"),
    }
}

/// Why [`open_store`] failed. The store's reason is the
/// [`source`](std::error::Error::source), so `{:#}` (alternate display) of
/// the error prints the whole chain, which is what a user should see.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    /// The file could not be opened, is not a Diurna database of this build,
    /// or is locked. Nothing was copied.
    #[error("cannot open the database {}", path.display())]
    Failed {
        /// The database file.
        path: PathBuf,
        /// Why the store refused it (boxed to keep the error small).
        #[source]
        source: Box<StoreError>,
    },
    /// The database is from an older or a newer build and was refused; it was
    /// first copied aside (D85), and the message says where, or why that
    /// failed.
    #[error("cannot open the database {} ({})", path.display(), copy_note(copy))]
    Refused {
        /// The database file.
        path: PathBuf,
        /// The copy made in `backups/`, or why it could not be made.
        copy: io::Result<PathBuf>,
        /// [`StoreError::DatabaseTooOld`] or [`StoreError::SchemaTooNew`]
        /// (boxed to keep the error small).
        #[source]
        source: Box<StoreError>,
    },
}

/// Opens (creating if needed) the database at `path`.
///
/// A failure names the file, and the store's reason follows it in the error
/// chain. In particular a database from an older build is refused with "this
/// database was made by an older build of Diurna; delete it to start fresh"
/// (D66): Diurna does not migrate old databases.
///
/// A database refused for being from an older or a newer build is first copied
/// aside, with its `-wal` and `-shm` files, to
/// `backups/refused-<name>-<date and time>.sqlite` next to it, and the error
/// says where (D85), so that deleting the file as the message advises does not
/// lose the data. A launch that is refused again with the file unchanged does
/// not copy it again and names the copy made before. A copy that cannot be
/// made is reported in the error too. A
/// file that is not a Diurna database, or one that cannot be opened for any
/// other reason, is not copied.
///
/// # Errors
///
/// [`OpenError::Refused`] for a database of an older or newer build,
/// [`OpenError::Failed`] if the file cannot be opened, is not a Diurna
/// database, or is locked.
///
/// # Examples
///
/// ```
/// use diurna_api::data_dir::open_store;
///
/// let dir = tempfile::tempdir().expect("temp dir");
/// let path = dir.path().join("diurna.sqlite");
/// let store = open_store(&path).expect("a new database is created");
/// assert!(path.exists());
/// # drop(store);
/// ```
pub fn open_store(path: &Path) -> Result<Store, OpenError> {
    match Store::open(path) {
        Ok(store) => Ok(store),
        Err(source @ (StoreError::DatabaseTooOld | StoreError::SchemaTooNew { .. })) => {
            Err(OpenError::Refused {
                path: path.to_path_buf(),
                copy: copy_refused(path),
                source: Box::new(source),
            })
        }
        Err(source) => Err(OpenError::Failed {
            path: path.to_path_buf(),
            source: Box::new(source),
        }),
    }
}

/// Why [`move_aside`] failed. Nothing was lost: a file is either still where
/// it was or already at its new name.
#[derive(Debug, thiserror::Error)]
pub enum MoveAsideError {
    /// The folder for the moved files could not be created.
    #[error("cannot create the folder {}", dir.display())]
    Folder {
        /// The folder.
        dir: PathBuf,
        /// What the filesystem said.
        #[source]
        source: io::Error,
    },
    /// A file already has the new name (or one of its `-wal`, `-shm`
    /// siblings); nothing was moved, since a move never overwrites.
    #[error("{} already exists; nothing was moved", path.display())]
    Taken {
        /// The file in the way.
        path: PathBuf,
    },
    /// No free name was found for the moved files.
    #[error("no free name in {} for the moved database", dir.display())]
    NoFreeName {
        /// The folder searched.
        dir: PathBuf,
    },
    /// A file could not be renamed. The files moved before it were moved back.
    #[error("cannot move {} to {}", from.display(), to.display())]
    Rename {
        /// The file that stayed.
        from: PathBuf,
        /// Its new name.
        to: PathBuf,
        /// What the filesystem said.
        #[source]
        source: io::Error,
    },
}

/// Where [`move_aside`] would move the database file `db`:
/// `backups/moved-aside-<stem>-<local date and time>.sqlite` next to it, with
/// `-2`, `-3`, ... added when that name or its `-wal` or `-shm` sibling is
/// taken. Nothing is created.
///
/// # Errors
///
/// [`MoveAsideError::NoFreeName`] if no name is free (not in practice).
pub fn move_aside_target(db: &Path) -> Result<PathBuf, MoveAsideError> {
    let dir = db.parent().unwrap_or(Path::new("")).join(BACKUPS_DIR);
    let stem = db.file_stem().unwrap_or_default().to_string_lossy();
    free_name(&dir, MOVED_ASIDE_PREFIX, &stem, &local_stamp())
        .ok_or(MoveAsideError::NoFreeName { dir })
}

/// Moves the database file `db`, and its `-wal` and `-shm` files if there are
/// any, to `to` (with `-wal` and `-shm` added for the others), so that the
/// next [`open_store`] of `db` creates a new, empty database and the old one
/// is kept (D129). `to` comes from [`move_aside_target`]; its folder is
/// created if needed.
///
/// A move never overwrites: if `to` or one of its siblings exists, nothing is
/// moved. If one rename fails, the files already moved are moved back, so the
/// database is never split from its `-wal`. Files are renamed, never copied
/// or deleted; the new name must be on the same filesystem, as `backups/`
/// next to the database is.
///
/// # Errors
///
/// [`MoveAsideError::Folder`], [`MoveAsideError::Taken`] or
/// [`MoveAsideError::Rename`] (also when `db` does not exist).
pub fn move_aside(db: &Path, to: &Path) -> Result<(), MoveAsideError> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|source| MoveAsideError::Folder {
            dir: dir.to_path_buf(),
            source,
        })?;
    }
    move_files(db, to, |from, to| fs::rename(from, to))
}

/// [`move_aside`] after the folder exists, with the rename given, so that a
/// test can make one fail.
///
/// The names are checked first, all three, so that a taken one moves nothing.
/// `rename` would replace an existing file, so a name taken between the
/// check and the rename would be lost; while the app runs nothing else
/// writes `moved-aside-` names, and the caller holds the data folder's lock
/// (D84).
fn move_files(
    db: &Path,
    to: &Path,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), MoveAsideError> {
    if let Some(path) = DB_SUFFIXES
        .iter()
        .map(|ext| with_suffix(to, ext))
        .find(|path| path.symlink_metadata().is_ok())
    {
        return Err(MoveAsideError::Taken { path });
    }
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for ext in DB_SUFFIXES {
        let from = with_suffix(db, ext);
        // The database itself is always moved (a missing one is an error);
        // its `-wal` and `-shm` only if they are there.
        if !ext.is_empty() && from.symlink_metadata().is_err() {
            continue;
        }
        let dest = with_suffix(to, ext);
        if let Err(source) = rename(&from, &dest) {
            for (back_to, now_at) in moved.iter().rev() {
                // Best effort: the failure being reported is the first one.
                let _ = rename(now_at, back_to);
            }
            return Err(MoveAsideError::Rename {
                from,
                to: dest,
                source,
            });
        }
        moved.push((from, dest));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dir_in_a_release_build_is_the_installed_apps_folder() {
        let dir = data_dir_in(Path::new("/data"), false);
        assert_eq!(dir, Path::new("/data/app.diurna"));
    }

    #[test]
    fn data_dir_in_a_debug_build_is_the_dev_folder() {
        let dir = data_dir_in(Path::new("/data"), true);
        assert_eq!(dir, Path::new("/data/app.diurna-dev"));
    }

    #[test]
    fn default_data_dir_is_the_user_data_folder_plus_the_identifier() {
        assert_eq!(
            default_data_dir(false),
            dirs::data_dir().map(|dir| dir.join(APP_IDENTIFIER))
        );
    }

    #[test]
    fn the_identifier_is_the_one_in_tauri_conf() {
        let conf = fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src-tauri/tauri.conf.json"),
        )
        .unwrap();
        let conf: serde_json::Value = serde_json::from_str(&conf).unwrap();
        assert_eq!(conf["identifier"], APP_IDENTIFIER);
    }

    #[test]
    fn a_second_lock_is_held_and_names_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let _first = lock_data_dir(dir.path()).unwrap();
        let err = lock_data_dir(dir.path()).unwrap_err();
        assert!(matches!(&err, LockError::Held { dir: held } if held == dir.path()));
        assert!(err.to_string().contains("already running"), "{err}");
    }

    #[test]
    fn a_missing_folder_is_an_open_error_naming_the_lock_file() {
        let dir = tempfile::tempdir().unwrap();
        let err = lock_data_dir(&dir.path().join("missing")).unwrap_err();
        assert!(matches!(err, LockError::Open { .. }));
        assert!(err.to_string().contains(LOCK_FILE), "{err}");
    }
    /// An old-build database at `path`.
    fn make_old_database(path: &Path) {
        let conn = rusqlite::Connection::open(path).unwrap();
        conn.execute_batch("CREATE TABLE items (id TEXT); PRAGMA user_version = 8;")
            .unwrap();
    }

    #[test]
    fn the_move_aside_target_is_a_new_name_in_backups() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_FILE);
        fs::write(&db, b"anything").unwrap();
        let to = move_aside_target(&db).unwrap();
        assert_eq!(to.parent().unwrap(), dir.path().join(BACKUPS_DIR));
        let name = to.file_name().unwrap().to_str().unwrap();
        assert!(
            name.starts_with("moved-aside-diurna-") && name.ends_with(".sqlite"),
            "{name}"
        );
        assert!(!dir.path().join(BACKUPS_DIR).exists(), "nothing is created");
    }

    #[test]
    fn a_taken_name_gets_a_number_also_when_only_a_sibling_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join(BACKUPS_DIR);
        fs::create_dir_all(&backups).unwrap();
        let stamp = "2026-12-05-101500";
        fs::write(
            backups.join("moved-aside-diurna-2026-12-05-101500.sqlite"),
            b"x",
        )
        .unwrap();
        fs::write(
            backups.join("moved-aside-diurna-2026-12-05-101500-2.sqlite-wal"),
            b"x",
        )
        .unwrap();
        let name = free_name(&backups, MOVED_ASIDE_PREFIX, "diurna", stamp).unwrap();
        assert_eq!(
            name,
            backups.join("moved-aside-diurna-2026-12-05-101500-3.sqlite")
        );
    }

    #[test]
    fn move_aside_moves_the_database_and_its_log_and_a_new_one_opens_empty() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_FILE);
        fs::write(&db, b"main").unwrap();
        fs::write(with_suffix(&db, "-wal"), b"wal").unwrap();
        fs::write(with_suffix(&db, "-shm"), b"shm").unwrap();
        let to = move_aside_target(&db).unwrap();
        move_aside(&db, &to).unwrap();
        for (ext, bytes) in [("", &b"main"[..]), ("-wal", b"wal"), ("-shm", b"shm")] {
            assert!(!with_suffix(&db, ext).exists(), "{ext} is gone");
            assert_eq!(fs::read(with_suffix(&to, ext)).unwrap(), bytes, "{ext}");
        }
        let store = open_store(&db).unwrap();
        assert_eq!(store.list_todos().unwrap().len(), 0);
    }

    #[test]
    fn move_aside_of_a_database_without_a_log_moves_only_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_FILE);
        fs::write(&db, b"main").unwrap();
        let to = move_aside_target(&db).unwrap();
        move_aside(&db, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"main");
        assert!(!with_suffix(&to, "-wal").exists());
        assert!(!with_suffix(&to, "-shm").exists());
        assert!(!db.exists());
    }

    #[test]
    fn move_aside_never_overwrites_and_then_moves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_FILE);
        fs::write(&db, b"main").unwrap();
        fs::write(with_suffix(&db, "-wal"), b"wal").unwrap();
        for ext in ["", "-wal", "-shm"] {
            let to = dir.path().join(BACKUPS_DIR).join("taken.sqlite");
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(with_suffix(&to, ext), b"someone's").unwrap();
            let err = move_aside(&db, &to).unwrap_err();
            assert!(matches!(&err, MoveAsideError::Taken { .. }), "{ext}: {err}");
            assert_eq!(fs::read(&db).unwrap(), b"main");
            assert_eq!(fs::read(with_suffix(&db, "-wal")).unwrap(), b"wal");
            assert_eq!(fs::read(with_suffix(&to, ext)).unwrap(), b"someone's");
            fs::remove_file(with_suffix(&to, ext)).unwrap();
        }
    }

    #[test]
    fn move_aside_of_a_missing_database_fails_and_creates_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_FILE);
        let to = move_aside_target(&db).unwrap();
        let err = move_aside(&db, &to).unwrap_err();
        assert!(matches!(err, MoveAsideError::Rename { .. }), "{err}");
        assert!(!to.exists());
    }

    #[test]
    fn a_failed_rename_moves_the_files_already_moved_back() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_FILE);
        fs::write(&db, b"main").unwrap();
        fs::write(with_suffix(&db, "-wal"), b"wal").unwrap();
        let to = dir.path().join("aside.sqlite");
        let wal = with_suffix(&db, "-wal");
        let err = move_files(&db, &to, |from, to| {
            if from == wal {
                Err(io::Error::other("the disk said no"))
            } else {
                fs::rename(from, to)
            }
        })
        .unwrap_err();
        assert!(
            matches!(&err, MoveAsideError::Rename { from, .. } if *from == wal),
            "{err}"
        );
        assert_eq!(fs::read(&db).unwrap(), b"main", "the main file is back");
        assert_eq!(fs::read(&wal).unwrap(), b"wal");
        assert!(!to.exists());
    }

    #[test]
    fn a_refused_database_moved_aside_is_kept_next_to_its_copy() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join(DB_FILE);
        make_old_database(&db);
        let original = fs::read(&db).unwrap();
        let Err(OpenError::Refused { copy: Ok(copy), .. }) = open_store(&db) else {
            panic!("an old database is refused with a copy");
        };
        let to = move_aside_target(&db).unwrap();
        move_aside(&db, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), original);
        assert_eq!(fs::read(&copy).unwrap(), original);
        let store = open_store(&db).expect("a new database opens");
        assert_eq!(
            store.schema_version().unwrap(),
            diurna_store::latest_version()
        );
    }
}
