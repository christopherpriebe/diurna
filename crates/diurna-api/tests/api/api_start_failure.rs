//! A failed start, sorted for the dialog the app shows (D129): Diurna already
//! running, a database refused for its build, a damaged database, and
//! everything else; and the words, buttons and move-aside target of each
//! dialog.

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use diurna_api::app_log::{LOG_DIR, LOG_FILE};
use diurna_api::data_dir::{lock_data_dir, open_store, DB_FILE};
use diurna_api::start_failure::{
    DialogButtons, DialogKind, StartDialog, StartFailure, MOVE_ASIDE_BUTTON, QUIT_BUTTON,
};

/// A step of the start that wraps the real failure, the way the app's
/// `anyhow` contexts do: its own message, the failure as its source.
#[derive(Debug)]
struct Step(&'static str, Box<dyn Error + 'static>);

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Error for Step {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.1.as_ref())
    }
}

/// A plain failure with no source.
#[derive(Debug)]
struct Plain(&'static str);

impl fmt::Display for Plain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Error for Plain {}

fn old_database(path: &Path) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch("CREATE TABLE items (id TEXT); PRAGMA user_version = 8;")
        .unwrap();
}

fn newer_database(path: &Path) {
    drop(open_store(path).unwrap());
    rusqlite::Connection::open(path)
        .unwrap()
        .execute_batch("PRAGMA user_version = 9999;")
        .unwrap();
}

fn foreign_database(path: &Path) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch("CREATE TABLE notes (id TEXT); PRAGMA application_id = 305419896;")
        .unwrap();
}

fn not_a_database(path: &Path) {
    std::fs::write(
        path,
        b"these are notes, not a database, and long enough to have a header",
    )
    .unwrap();
}

fn names_in(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_held_lock_is_already_running_also_inside_a_context() {
    let dir = tempfile::tempdir().unwrap();
    let _first = lock_data_dir(dir.path()).unwrap();
    let err = lock_data_dir(dir.path()).unwrap_err();
    assert_eq!(
        StartFailure::of(&err),
        StartFailure::AlreadyRunning {
            dir: dir.path().to_path_buf()
        }
    );
    let wrapped = Step("cannot start", Box::new(err));
    assert!(matches!(
        StartFailure::of(&wrapped),
        StartFailure::AlreadyRunning { .. }
    ));
}

#[test]
fn a_lock_file_that_cannot_be_opened_is_another_failure() {
    let dir = tempfile::tempdir().unwrap();
    let err = lock_data_dir(&dir.path().join("missing")).unwrap_err();
    assert_eq!(StartFailure::of(&err), StartFailure::Other);
}

#[test]
fn an_older_database_is_refused_and_names_its_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_FILE);
    old_database(&path);
    let err = open_store(&path).err().unwrap();
    let StartFailure::RefusedDatabase {
        path: refused,
        newer,
        copy,
    } = StartFailure::of(&Step("cannot start", Box::new(err)))
    else {
        panic!("refused");
    };
    assert_eq!(refused, path);
    assert!(!newer);
    let copy = copy.expect("D85 made a copy");
    assert!(copy.exists(), "{}", copy.display());
}

#[test]
fn a_newer_database_is_refused_as_newer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_FILE);
    newer_database(&path);
    let err = open_store(&path).err().unwrap();
    assert!(matches!(
        StartFailure::of(&err),
        StartFailure::RefusedDatabase { newer: true, .. }
    ));
}

#[test]
fn a_refused_database_whose_copy_failed_names_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_FILE);
    old_database(&path);
    std::fs::write(dir.path().join("backups"), b"in the way").unwrap();
    let err = open_store(&path).err().unwrap();
    assert!(matches!(
        StartFailure::of(&err),
        StartFailure::RefusedDatabase { copy: None, .. }
    ));
}

#[test]
fn a_file_that_is_not_a_database_or_someone_elses_is_damaged() {
    for make in [not_a_database, foreign_database] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILE);
        make(&path);
        let err = open_store(&path).err().unwrap();
        let StartFailure::DamagedDatabase {
            path: damaged,
            reason,
        } = StartFailure::of(&err)
        else {
            panic!("damaged: {err}");
        };
        assert_eq!(damaged, path);
        assert!(!reason.is_empty());
    }
}

#[test]
fn a_database_that_cannot_be_opened_is_another_failure() {
    let dir = tempfile::tempdir().unwrap();
    // A folder where the file should be: nothing is wrong with a database.
    let err = open_store(dir.path()).err().unwrap();
    assert_eq!(StartFailure::of(&err), StartFailure::Other);
    assert_eq!(StartFailure::of(&Plain("no window")), StartFailure::Other);
}

#[test]
fn only_a_database_failure_names_a_database() {
    let path = PathBuf::from("/data/diurna.sqlite");
    let damaged = StartFailure::DamagedDatabase {
        path: path.clone(),
        reason: "file is not a database".to_owned(),
    };
    assert_eq!(damaged.database(), Some(path.as_path()));
    let refused = StartFailure::RefusedDatabase {
        path: path.clone(),
        newer: false,
        copy: None,
    };
    assert_eq!(refused.database(), Some(path.as_path()));
    let running = StartFailure::AlreadyRunning {
        dir: PathBuf::from("/data"),
    };
    assert_eq!(running.database(), None);
    assert_eq!(StartFailure::Other.database(), None);
}

#[test]
fn already_running_is_an_info_with_one_ok_and_names_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let _first = lock_data_dir(dir.path()).unwrap();
    let err = lock_data_dir(dir.path()).unwrap_err();
    let dialog = StartDialog::for_error(&err, Some(dir.path()), true);
    assert_eq!(dialog.kind, DialogKind::Info);
    assert_eq!(dialog.buttons, DialogButtons::Ok);
    assert!(dialog.move_aside.is_none());
    assert!(dialog.title.contains("already running"), "{}", dialog.title);
    assert!(
        dialog.message.contains(dir.path().to_str().unwrap()),
        "{}",
        dialog.message
    );
}

#[test]
fn a_refused_database_offers_to_move_it_aside_and_says_where() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_FILE);
    old_database(&path);
    let before = names_in(&dir.path().join("backups"));
    let err = open_store(&path).err().unwrap();
    let copy = match StartFailure::of(&err) {
        StartFailure::RefusedDatabase { copy: Some(c), .. } => c,
        other => panic!("{other:?}"),
    };
    let after_open = names_in(&dir.path().join("backups"));
    let dialog = StartDialog::for_error(&err, Some(dir.path()), true);
    assert_eq!(dialog.kind, DialogKind::Warning);
    assert_eq!(dialog.buttons, DialogButtons::MoveAsideOrQuit);
    let aside = dialog.move_aside.as_ref().expect("the offer");
    assert_eq!(aside.database, path);
    assert_eq!(aside.to.parent().unwrap(), dir.path().join("backups"));
    let message = &dialog.message;
    for part in [
        path.to_str().unwrap(),
        copy.to_str().unwrap(),
        aside.to.to_str().unwrap(),
        "older build",
        MOVE_ASIDE_BUTTON,
    ] {
        assert!(message.contains(part), "{part:?} missing in {message}");
    }
    assert!(message.contains("Nothing is deleted"), "{message}");
    assert!(!message.contains("delete it"), "{message}");
    // Making the dialog moved nothing and wrote nothing.
    assert!(path.exists());
    assert!(!aside.to.exists());
    assert_eq!(names_in(&dir.path().join("backups")), after_open);
    assert_eq!(before.len() + 1, after_open.len());
}

#[test]
fn a_newer_database_says_newer_build() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_FILE);
    newer_database(&path);
    let err = open_store(&path).err().unwrap();
    let dialog = StartDialog::for_error(&err, Some(dir.path()), true);
    assert!(dialog.message.contains("newer build"), "{}", dialog.message);
    assert_eq!(dialog.buttons, DialogButtons::MoveAsideOrQuit);
}

#[test]
fn a_damaged_database_offers_to_move_it_aside_without_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_FILE);
    not_a_database(&path);
    let err = open_store(&path).err().unwrap();
    let dialog = StartDialog::for_error(&err, Some(dir.path()), true);
    assert_eq!(dialog.buttons, DialogButtons::MoveAsideOrQuit);
    let aside = dialog.move_aside.as_ref().expect("the offer");
    assert!(
        dialog
            .message
            .contains("damaged or is not a Diurna database"),
        "{}",
        dialog.message
    );
    assert!(dialog.message.contains(aside.to.to_str().unwrap()));
    assert!(!dialog.message.contains("A copy"), "{}", dialog.message);
}

#[test]
fn after_a_fresh_start_failed_a_database_failure_is_not_offered_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_FILE);
    not_a_database(&path);
    let err = open_store(&path).err().unwrap();
    let dialog = StartDialog::for_error(&err, Some(dir.path()), false);
    assert_eq!(dialog.buttons, DialogButtons::Quit);
    assert_eq!(dialog.kind, DialogKind::Error);
    assert!(dialog.move_aside.is_none());
    assert!(
        dialog.message.contains("file is not a database"),
        "{}",
        dialog.message
    );
}

#[test]
fn another_failure_shows_the_whole_chain_and_where_the_log_is() {
    let dir = tempfile::tempdir().unwrap();
    let err = Step(
        "cannot create the main window",
        Box::new(Plain("no display")),
    );
    let dialog = StartDialog::for_error(&err, Some(dir.path()), true);
    assert_eq!(dialog.kind, DialogKind::Error);
    assert_eq!(dialog.buttons, DialogButtons::Quit);
    assert!(dialog.move_aside.is_none());
    assert!(
        dialog
            .message
            .contains("cannot create the main window: no display"),
        "{}",
        dialog.message
    );
    let log = dir.path().join(LOG_DIR).join(LOG_FILE);
    assert!(
        dialog.message.contains(log.to_str().unwrap()),
        "{}",
        dialog.message
    );
}

#[test]
fn another_failure_without_a_data_folder_names_no_log() {
    let dialog = StartDialog::for_error(&Plain("no data folder"), None, true);
    assert_eq!(dialog.buttons, DialogButtons::Quit);
    assert!(dialog.message.contains("no data folder"));
    assert!(!dialog.message.contains(LOG_FILE), "{}", dialog.message);
}

#[test]
fn the_buttons_are_the_decided_words() {
    assert_eq!(MOVE_ASIDE_BUTTON, "Move it aside and start fresh");
    assert_eq!(QUIT_BUTTON, "Quit");
}
