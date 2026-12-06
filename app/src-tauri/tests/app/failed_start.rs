//! The parts of a failed start that need no window (D129): the dialog found
//! through the app's `anyhow` chain, the move aside, the fresh start on a new
//! database, and the last dialog after a fresh start failed too. Showing the
//! dialog and clicking it need a display, so they are not tested here.

use std::path::Path;

use anyhow::Context;
use diurna_app::api::start_failure::{DialogButtons, DialogKind};
use diurna_app::failed_start::{
    fresh_start_failed, move_aside_for_fresh_start, report, start_dialog,
};
use diurna_app::{open_store, prepare_data_dir, DB_FILE};

fn old_database(path: &Path) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch("CREATE TABLE items (id TEXT); PRAGMA user_version = 8;")
        .unwrap();
}

fn log_text(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("logs").join("diurna.log")).unwrap_or_default()
}

#[test]
fn a_refused_database_in_the_apps_chain_is_moved_aside_and_a_new_one_opens() {
    let dir = tempfile::tempdir().unwrap();
    let _lock = prepare_data_dir(dir.path()).unwrap();
    let path = dir.path().join(DB_FILE);
    old_database(&path);
    let original = std::fs::read(&path).unwrap();
    let Err(err) = open_store(&path).context("while starting") else {
        panic!("an old database is refused");
    };
    let dialog = start_dialog(&err, Some(dir.path()), true);
    assert_eq!(dialog.buttons, DialogButtons::MoveAsideOrQuit);
    let aside = dialog.move_aside.expect("the offer");
    assert_eq!(aside.database, path);

    move_aside_for_fresh_start(&aside).unwrap();
    assert_eq!(
        std::fs::read(&aside.to).unwrap(),
        original,
        "kept as it was"
    );
    let store = open_store(&path).expect("a new database, under the same lock");
    assert_eq!(
        store.schema_version().unwrap(),
        diurna_store::latest_version()
    );
}

#[test]
fn a_damaged_database_in_the_apps_chain_is_offered_the_move() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_FILE);
    std::fs::write(
        &path,
        b"not a database at all, but long enough for a header",
    )
    .unwrap();
    let err = open_store(&path).context("while starting").err().unwrap();
    let dialog = start_dialog(&err, Some(dir.path()), true);
    assert_eq!(dialog.buttons, DialogButtons::MoveAsideOrQuit);
    assert!(dialog.message.contains("damaged"), "{}", dialog.message);
}

#[test]
fn a_second_launch_is_told_diurna_is_already_running() {
    let dir = tempfile::tempdir().unwrap();
    let _first = prepare_data_dir(dir.path()).unwrap();
    let err = prepare_data_dir(dir.path()).unwrap_err();
    let dialog = start_dialog(&err, Some(dir.path()), false);
    assert_eq!(dialog.kind, DialogKind::Info);
    assert_eq!(dialog.buttons, DialogButtons::Ok);
}

#[test]
fn prepare_data_dir_creates_the_folder_and_locks_it() {
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("app.diurna-dev");
    let _lock = prepare_data_dir(&inner).unwrap();
    assert!(inner.is_dir());
    assert!(prepare_data_dir(&inner).is_err(), "the lock is held");
}

#[test]
fn a_failed_fresh_start_says_where_the_old_database_went_and_only_quits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_FILE);
    old_database(&path);
    let err = open_store(&path).err().unwrap();
    let aside = start_dialog(&err, Some(dir.path()), true)
        .move_aside
        .unwrap();
    move_aside_for_fresh_start(&aside).unwrap();

    let again = fresh_start_failed(
        anyhow::anyhow!("no display").context("cannot create the main window"),
        &aside,
    );
    let dialog = start_dialog(&again, Some(dir.path()), false);
    assert_eq!(dialog.buttons, DialogButtons::Quit);
    assert!(dialog.move_aside.is_none());
    for part in [
        aside.to.to_str().unwrap(),
        "cannot create the main window: no display",
        "diurna.log",
    ] {
        assert!(
            dialog.message.contains(part),
            "{part:?} in {}",
            dialog.message
        );
    }
}

#[test]
fn a_move_aside_that_fails_is_the_plain_dialog_and_moves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(DB_FILE);
    old_database(&path);
    let err = open_store(&path).err().unwrap();
    let aside = start_dialog(&err, Some(dir.path()), true)
        .move_aside
        .unwrap();
    // Something takes the name between the dialog and the click.
    std::fs::write(&aside.to, b"someone's").unwrap();
    let failed = move_aside_for_fresh_start(&aside).unwrap_err();
    let shown = format!("{failed:#}");
    assert!(
        shown.contains("cannot start with a new database"),
        "{shown}"
    );
    assert!(shown.contains("already exists"), "{shown}");
    assert!(path.exists(), "the database stays");
    assert_eq!(std::fs::read(&aside.to).unwrap(), b"someone's");
    let dialog = start_dialog(&failed, Some(dir.path()), false);
    assert_eq!(dialog.buttons, DialogButtons::Quit);
}

#[test]
fn report_writes_the_whole_chain_to_the_app_log() {
    let dir = tempfile::tempdir().unwrap();
    report(
        anyhow::anyhow!("the reason").context("the outer step"),
        Some(dir.path()),
    );
    let text = log_text(dir.path());
    assert!(
        text.contains(" ERROR the app could not start: the outer step: the reason"),
        "{text}"
    );
    // Without a folder there is no log to write.
    report(anyhow::anyhow!("no folder"), None);
}
