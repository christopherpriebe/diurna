//! `Store::backup_to` and the app settings table.

mod common;

use common::{assert_search_row_map, d, new_item};
use diurna_store::{ItemEdit, Store, StoreError};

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

/// The row map travels with the index in a backup, so the copy's triggers
/// still find the index rows of its items.
#[test]
fn backup_keeps_the_search_row_map_working() {
    let dir = tempfile::tempdir().unwrap();
    let mut live = Store::open(dir.path().join("live.sqlite")).unwrap();
    let id = live
        .create_item(&new_item("Gym", "2026-10-11", 1080, 60))
        .unwrap();
    let target = dir.path().join("backup.sqlite");
    live.backup_to(&target).unwrap();

    let mut copy = Store::open(&target).unwrap();
    assert_search_row_map(copy.conn());
    copy.update_item(
        &id,
        &ItemEdit {
            title: Some("Swimming".into()),
            ..ItemEdit::default()
        },
    )
    .unwrap();
    assert_search_row_map(copy.conn());
    assert_eq!(copy.search("swimm", d("2026-10-11")).unwrap().len(), 1);
    assert!(copy.search("gym", d("2026-10-11")).unwrap().is_empty());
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

/// A read-only connection (the command line's, D105) can back up: `VACUUM
/// INTO` only reads the source. The connection stays read-only afterwards.
#[test]
fn a_read_only_store_can_back_up_and_stays_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live.sqlite");
    {
        let mut live = Store::open(&path).unwrap();
        live.create_item(&new_item("Gym", "2026-10-11", 1080, 60))
            .unwrap();
        live.add_todo("Buy milk").unwrap();
    }
    let mut reader = Store::open_read_only(&path).unwrap();

    let target = dir.path().join("backup.sqlite");
    reader.backup_to(&target).unwrap();

    let copy = Store::open(&target).unwrap();
    assert_eq!(
        copy.occurrences(d("2026-10-11"), d("2026-10-11"))
            .unwrap()
            .len(),
        1
    );
    assert_eq!(copy.list_todos().unwrap().len(), 1);
    assert!(reader.add_todo("Nope").is_err(), "still query-only");
    assert_eq!(Store::open(&path).unwrap().list_todos().unwrap().len(), 1);
}
