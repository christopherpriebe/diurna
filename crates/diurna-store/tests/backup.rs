//! `Store::backup_to` and the app settings table.

mod common;

use common::{d, new_item};
use diurna_store::{Store, StoreError};

#[test]
fn backup_copies_everything_into_a_fresh_database() {
    let dir = tempfile::tempdir().unwrap();
    let mut live = Store::open(dir.path().join("live.sqlite")).unwrap();
    let id = live
        .create_item(&new_item("Gym", "2026-10-11", 1080, 60))
        .unwrap();
    live.add_todo("Buy milk").unwrap();
    live.set_app_setting("theme", "dark").unwrap();

    let target = dir.path().join("backup.sqlite");
    live.backup_to(&target).unwrap();

    let copy = Store::open(&target).unwrap();
    assert_eq!(copy.get_item(&id).unwrap().unwrap().title, "Gym");
    assert_eq!(copy.list_todos().unwrap().len(), 1);
    assert_eq!(copy.app_setting("theme").unwrap().as_deref(), Some("dark"));
    assert_eq!(
        copy.occurrences(d("2026-10-11"), d("2026-10-11"))
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn backup_refuses_to_overwrite_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let live = Store::open_in_memory().unwrap();
    let target = dir.path().join("taken.sqlite");
    std::fs::write(&target, b"precious").unwrap();
    assert!(matches!(
        live.backup_to(&target),
        Err(StoreError::InvalidBackupPath(_))
    ));
    assert_eq!(std::fs::read(&target).unwrap(), b"precious");
}

#[test]
fn backup_needs_an_absolute_path() {
    let live = Store::open_in_memory().unwrap();
    assert!(matches!(
        live.backup_to("relative/backup.sqlite"),
        Err(StoreError::InvalidBackupPath(_))
    ));
}

#[test]
fn app_settings_round_trip_and_replace() {
    let mut s = Store::open_in_memory().unwrap();
    assert_eq!(s.app_setting("theme").unwrap(), None);
    s.set_app_setting("theme", "light").unwrap();
    s.set_app_setting("theme", "dark").unwrap();
    assert_eq!(s.app_setting("theme").unwrap().as_deref(), Some("dark"));
    assert!(matches!(
        s.set_app_setting("", "x"),
        Err(StoreError::Sqlite(_))
    ));
}

#[test]
fn app_settings_are_not_undoable() {
    let mut s = Store::open_in_memory().unwrap();
    s.set_app_setting("theme", "dark").unwrap();
    assert_eq!(s.undo().unwrap(), None);
    assert_eq!(s.app_setting("theme").unwrap().as_deref(), Some("dark"));
}
