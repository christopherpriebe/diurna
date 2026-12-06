//! `api_log_*`: the app log's tail for Settings (D120).

use diurna_api::app_log::{AppLog, LOG_DIR, LOG_FILE};
use diurna_api::{self as api, Db, LOG_TAIL_MAX};
use std::path::Path;

use crate::common::*;

/// A [`Db`] whose data folder is `dir`.
fn db_in(dir: &Path) -> Db {
    Db::with_plugins_dir(store(), Box::new(clock()), dir.join("plugins")).unwrap()
}

#[test]
fn api_log_tail_is_the_last_lines_oldest_first() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path());
    let log = AppLog::new(dir.path());
    for n in 1..=5 {
        log.info(&format!("entry {n}"));
    }

    let last_three = api::read_log_tail(db.host(), 3).unwrap();

    assert_eq!(last_three.len(), 3);
    for (line, n) in last_three.iter().zip(3..) {
        assert!(line.ends_with(&format!(" INFO entry {n}")), "{line}");
    }
    assert_eq!(api::read_log_tail(db.host(), 200).unwrap().len(), 5);
}

#[test]
fn api_log_tail_is_empty_when_there_is_no_file_or_no_data_folder() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path());
    assert!(api::read_log_tail(db.host(), 200).unwrap().is_empty());
    let no_folder = Db::new(store(), Box::new(clock())).unwrap();
    assert!(api::read_log_tail(no_folder.host(), 200)
        .unwrap()
        .is_empty());
}

#[test]
fn api_log_tail_asks_for_no_more_than_the_cap() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path());
    let folder = dir.path().join(LOG_DIR);
    std::fs::create_dir_all(&folder).unwrap();
    let text: String = (0..LOG_TAIL_MAX + 40)
        .map(|n| format!("2026-12-03 10:00:00 INFO line {n}\n"))
        .collect();
    std::fs::write(folder.join(LOG_FILE), text).unwrap();

    let lines = api::read_log_tail(db.host(), 100_000).unwrap();

    assert_eq!(lines.len(), LOG_TAIL_MAX);
    assert!(lines[0].ends_with(" line 40"), "{}", lines[0]);
    assert!(lines[LOG_TAIL_MAX - 1].ends_with(&format!(" line {}", LOG_TAIL_MAX + 39)));
    assert!(api::read_log_tail(db.host(), 0).unwrap().is_empty());
}

#[test]
fn api_log_tail_skips_blank_lines_and_survives_bytes_that_are_not_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path());
    let folder = dir.path().join(LOG_DIR);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(LOG_FILE), b"one\n\ntwo \xff\n").unwrap();

    let lines = api::read_log_tail(db.host(), 200).unwrap();

    assert_eq!(lines, ["one", "two \u{fffd}"]);
}

#[test]
fn api_log_tail_continues_into_the_rotated_file_when_the_new_one_is_short() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path());
    let folder = dir.path().join(LOG_DIR);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("diurna.log.1"), "old 1\nold 2\nold 3\n").unwrap();
    std::fs::write(folder.join(LOG_FILE), "new 1\nnew 2\n").unwrap();

    assert_eq!(
        api::read_log_tail(db.host(), 4).unwrap(),
        ["old 2", "old 3", "new 1", "new 2"]
    );
    assert_eq!(
        api::read_log_tail(db.host(), 2).unwrap(),
        ["new 1", "new 2"]
    );
}
