//! `backup_db`, `data_info`, and the theme preference.

use crate::common::*;
use diurna_api::{self as api, ErrorCode};
use diurna_store::Store;

#[test]
fn api_backup_restores_into_a_fresh_store_with_equal_occurrences() {
    let dir = tempfile::tempdir().unwrap();
    let mut live = Store::open(dir.path().join("live.sqlite")).unwrap();
    let gym = api::create_item(
        &mut live,
        series("Gym", "2026-10-05", diurna_core::Rule::Weekly, None),
    )
    .unwrap();
    api::create_item(&mut live, event("Dentist", "2026-10-12", 540, 30)).unwrap();
    api::set_note(&mut live, &gym, Some("2026-10-12"), "leg day").unwrap();
    api::set_theme(&mut live, "dark").unwrap();

    let target = dir.path().join("backups").join("copy.sqlite");
    let written = api::backup_db(&live, target.to_str().unwrap()).unwrap();
    assert_eq!(written, target.to_str().unwrap());

    let restored = Store::open(&target).unwrap();
    assert_eq!(
        api::occurrences(&restored, "2026-10-01", "2026-10-31").unwrap(),
        api::occurrences(&live, "2026-10-01", "2026-10-31").unwrap()
    );
    assert!(!api::occurrences(&restored, "2026-10-01", "2026-10-31")
        .unwrap()
        .is_empty());
    assert_eq!(
        api::get_item(&restored, &gym).unwrap(),
        api::get_item(&live, &gym).unwrap()
    );
    assert_eq!(
        api::effective_note(&restored, &gym, "2026-10-12").unwrap(),
        "leg day"
    );
    assert_eq!(api::get_theme(&restored).unwrap(), "dark");
}

#[test]
fn api_backup_refuses_to_overwrite_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let live = store();
    let target = dir.path().join("taken.sqlite");
    std::fs::write(&target, b"mine").unwrap();
    assert_code(
        api::backup_db(&live, target.to_str().unwrap()),
        ErrorCode::Invalid,
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"mine");
}

#[test]
fn api_backup_rejects_a_relative_path_without_creating_anything() {
    let live = store();
    assert_code(
        api::backup_db(&live, "diurna-backup-test-dir/x.sqlite"),
        ErrorCode::Invalid,
    );
    assert!(!std::path::Path::new("diurna-backup-test-dir").exists());
    assert_code(api::backup_db(&live, ""), ErrorCode::Invalid);
}

#[test]
fn api_backup_creates_missing_directories() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("a").join("b").join("c.sqlite");
    api::backup_db(&store(), target.to_str().unwrap()).unwrap();
    assert!(target.is_file());
}

#[test]
fn api_backup_data_info_offers_a_dated_path_next_to_the_database() {
    let info = api::data_info(std::path::Path::new("/data/diurna.sqlite"), &clock()).unwrap();
    assert_eq!(info.db_path, "/data/diurna.sqlite");
    // The test clock reads 2026-10-11 10:20:30 local.
    assert_eq!(
        info.default_backup_path,
        std::path::Path::new("/data")
            .join("backups")
            .join("diurna-2026-10-11-1020.sqlite")
            .to_str()
            .unwrap()
    );
}

#[test]
fn api_backup_data_info_skips_names_that_are_taken() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("diurna.sqlite");
    let backups = dir.path().join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    let name = |suffix: &str| backups.join(format!("diurna-2026-10-11-1020{suffix}.sqlite"));

    let first = api::data_info(&db_path, &clock())
        .unwrap()
        .default_backup_path;
    assert_eq!(first, name("").to_str().unwrap());
    // Backing up to the offered path makes the next offer a different one.
    api::backup_db(&store(), &first).unwrap();
    let second = api::data_info(&db_path, &clock())
        .unwrap()
        .default_backup_path;
    assert_eq!(second, name("-2").to_str().unwrap());
    api::backup_db(&store(), &second).unwrap();
    assert_eq!(
        api::data_info(&db_path, &clock())
            .unwrap()
            .default_backup_path,
        name("-3").to_str().unwrap()
    );
}

#[test]
fn api_backup_free_backup_path_names_a_file_in_any_folder_and_skips_taken_names() {
    let dir = tempfile::tempdir().unwrap();
    let name = |suffix: &str| {
        dir.path()
            .join(format!("diurna-2026-10-11-1020{suffix}.sqlite"))
    };

    let first = api::free_backup_path(dir.path(), &clock()).unwrap();
    assert_eq!(first, name("").to_str().unwrap());
    std::fs::write(name(""), b"x").unwrap();
    std::fs::write(name("-2"), b"x").unwrap();
    assert_eq!(
        api::free_backup_path(dir.path(), &clock()).unwrap(),
        name("-3").to_str().unwrap()
    );
}

#[test]
fn api_backup_free_backup_path_is_what_data_info_offers_for_backups() {
    let dir = tempfile::tempdir().unwrap();
    let info = api::data_info(&dir.path().join("diurna.sqlite"), &clock()).unwrap();
    assert_eq!(
        api::free_backup_path(&dir.path().join("backups"), &clock()).unwrap(),
        info.default_backup_path
    );
}

#[test]
fn api_theme_defaults_to_system_and_round_trips() {
    let mut s = store();
    assert_eq!(api::get_theme(&s).unwrap(), "system");
    for mode in ["dark", "light", "system"] {
        api::set_theme(&mut s, mode).unwrap();
        assert_eq!(api::get_theme(&s).unwrap(), mode);
    }
    assert_code(api::set_theme(&mut s, "sepia"), ErrorCode::Invalid);
    assert_eq!(api::get_theme(&s).unwrap(), "system");
}

#[test]
fn api_theme_survives_reopening_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    api::set_theme(&mut Store::open(&path).unwrap(), "light").unwrap();
    assert_eq!(
        api::get_theme(&Store::open(&path).unwrap()).unwrap(),
        "light"
    );
}

#[test]
fn api_theme_is_not_an_undo_step() {
    let mut s = store();
    api::set_theme(&mut s, "dark").unwrap();
    assert_eq!(api::next_undo_label(&s).unwrap(), None);
}

// ---- the daily backup (D85) ----

use diurna_api::Db;
use diurna_api::{FixedClock, LocalTime, DAILY_BACKUPS_KEPT};
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

/// A [`Db`] whose data folder is `dir` (its plugins folder is `dir/plugins`).
fn db_in(dir: &Path, clock: impl api::Clock + 'static) -> Db {
    Db::with_plugins_dir(store(), Box::new(clock), dir.join("plugins")).unwrap()
}

/// The names in `dir/backups`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir.join("backups")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Puts an empty file called `name` in `dir/backups`.
fn touch(dir: &Path, name: &str) {
    let backups = dir.join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    std::fs::write(backups.join(name), b"").unwrap();
}

#[test]
fn daily_backup_writes_todays_copy_once() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    api::create_item(
        &mut db.lock_store(),
        event("Dentist", "2026-10-12", 540, 30),
    )
    .unwrap();

    let made = api::daily_backup(&db.lock_store(), db.host(), db.clock()).unwrap();
    // The test clock reads 2026-10-11 local.
    let expected = dir.path().join("backups").join("daily-2026-10-11.sqlite");
    assert_eq!(made, Some(expected.clone()));
    // The same day again: nothing is written, the file is untouched.
    let before = std::fs::metadata(&expected).unwrap().modified().unwrap();
    assert_eq!(
        api::daily_backup(&db.lock_store(), db.host(), db.clock()).unwrap(),
        None
    );
    assert_eq!(names(dir.path()), ["daily-2026-10-11.sqlite"]);
    assert_eq!(
        std::fs::metadata(&expected).unwrap().modified().unwrap(),
        before
    );

    // It is a whole, valid database (opened last: opening adds `-wal` files).
    let copy = Store::open(&expected).unwrap();
    let titles: Vec<String> = api::occurrences(&copy, "2026-10-12", "2026-10-12")
        .unwrap()
        .into_iter()
        .map(|o| o.title)
        .collect();
    assert_eq!(titles, ["Dentist"]);
}

#[test]
fn daily_backup_keeps_the_newest_seven_and_leaves_other_files_alone() {
    assert_eq!(DAILY_BACKUPS_KEPT, 7);
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    // Nine older days.
    for day in 1..=9 {
        touch(dir.path(), &format!("daily-2026-10-{day:02}.sqlite"));
    }
    touch(dir.path(), "diurna-2026-01-01-1200.sqlite");
    touch(dir.path(), "diurna-pre-upgrade-x-1.sqlite");
    // Near misses of the daily name are not daily backups.
    touch(dir.path(), "daily-2026-10-1.sqlite");
    touch(dir.path(), "daily-2026-10-02.sqlite.bak");
    touch(dir.path(), "notes.txt");

    api::daily_backup(&db.lock_store(), db.host(), db.clock())
        .unwrap()
        .expect("a backup is made");

    // Ten daily files existed after the new one; the seven newest stay.
    assert_eq!(
        names(dir.path()),
        [
            "daily-2026-10-02.sqlite.bak",
            "daily-2026-10-04.sqlite",
            "daily-2026-10-05.sqlite",
            "daily-2026-10-06.sqlite",
            "daily-2026-10-07.sqlite",
            "daily-2026-10-08.sqlite",
            "daily-2026-10-09.sqlite",
            "daily-2026-10-1.sqlite",
            "daily-2026-10-11.sqlite",
            "diurna-2026-01-01-1200.sqlite",
            "diurna-pre-upgrade-x-1.sqlite",
            "notes.txt",
        ]
    );
}

#[test]
fn backups_kept_defaults_to_seven_and_is_set_and_read_back() {
    let mut s = store();
    assert_eq!(api::get_backups_kept(&s).unwrap(), 7);
    for count in [1, 3, 60] {
        api::set_backups_kept(&mut s, count).unwrap();
        assert_eq!(api::get_backups_kept(&s).unwrap(), count);
    }
    // Not an undo step, and a refused value changes nothing.
    assert_eq!(api::next_undo_label(&s).unwrap(), None);
    for bad in [0, 61, 1000] {
        assert_code(api::set_backups_kept(&mut s, bad), ErrorCode::Invalid);
    }
    assert_eq!(api::get_backups_kept(&s).unwrap(), 60);
}

#[test]
fn backups_kept_falls_back_to_seven_for_a_stored_value_it_cannot_use() {
    let mut s = store();
    for stored in ["", "abc", "-3", "0", "61", "3.5", "99999999999999999999"] {
        s.set_app_setting("daily_backups_kept", stored).unwrap();
        assert_eq!(api::get_backups_kept(&s).unwrap(), 7, "stored {stored:?}");
    }
    s.set_app_setting("daily_backups_kept", "12").unwrap();
    assert_eq!(api::get_backups_kept(&s).unwrap(), 12);
}

#[test]
fn daily_backup_keeps_as_many_as_the_setting_says_from_the_next_backup() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    for day in 1..=9 {
        touch(dir.path(), &format!("daily-2026-10-{day:02}.sqlite"));
    }
    api::set_backups_kept(&mut db.lock_store(), 3).unwrap();
    // Setting it deletes nothing by itself.
    assert_eq!(names(dir.path()).len(), 9);

    api::daily_backup(&db.lock_store(), db.host(), db.clock())
        .unwrap()
        .expect("a backup is made");

    // The new one (the 11th) and the two newest before it.
    assert_eq!(
        names(dir.path()),
        [
            "daily-2026-10-08.sqlite",
            "daily-2026-10-09.sqlite",
            "daily-2026-10-11.sqlite",
        ]
    );
}

#[test]
fn daily_backup_keeps_more_than_seven_when_the_setting_is_higher() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    for day in 1..=9 {
        touch(dir.path(), &format!("daily-2026-10-{day:02}.sqlite"));
    }
    api::set_backups_kept(&mut db.lock_store(), 30).unwrap();
    api::daily_backup(&db.lock_store(), db.host(), db.clock())
        .unwrap()
        .expect("a backup is made");
    assert_eq!(names(dir.path()).len(), 10);
}

#[test]
fn daily_backup_with_an_unusable_setting_keeps_seven() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    for day in 1..=9 {
        touch(dir.path(), &format!("daily-2026-10-{day:02}.sqlite"));
    }
    db.lock_store()
        .set_app_setting("daily_backups_kept", "500")
        .unwrap();
    api::daily_backup(&db.lock_store(), db.host(), db.clock())
        .unwrap()
        .expect("a backup is made");
    let left = names(dir.path());
    assert_eq!(left.len(), 7, "{left:?}");
    assert_eq!(left[0], "daily-2026-10-04.sqlite");
}

#[test]
fn daily_backup_without_a_data_folder_does_nothing() {
    let db = Db::new(store(), Box::new(clock())).unwrap();
    assert_eq!(
        api::daily_backup(&db.lock_store(), db.host(), db.clock()).unwrap(),
        None
    );
}

#[test]
fn daily_backup_that_cannot_delete_an_old_one_still_succeeds_and_logs_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    // A directory with a daily name cannot be removed as a file.
    let backups = dir.path().join("backups");
    std::fs::create_dir_all(backups.join("daily-2026-01-01.sqlite")).unwrap();
    for day in 1..=7 {
        touch(dir.path(), &format!("daily-2026-10-{day:02}.sqlite"));
    }

    let made = api::daily_backup(&db.lock_store(), db.host(), db.clock()).unwrap();
    assert!(made.is_some_and(|p| p.is_file()));
    let log = api::plugin_logs(db.host(), "core").unwrap();
    assert!(
        log.iter()
            .any(|l| l.message.contains("could not delete an old one")),
        "{log:?}"
    );
}

#[test]
fn daily_backup_failure_is_logged_not_raised_by_a_recompute() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    // A file where the backups folder should be.
    std::fs::write(dir.path().join("backups"), b"in the way").unwrap();
    db.recompute_pending(true).unwrap();
    let log = api::plugin_logs(db.host(), "core").unwrap();
    assert!(
        log.iter()
            .any(|l| l.message.contains("daily backup failed")),
        "{log:?}"
    );
}

#[test]
fn daily_backup_failure_is_also_written_to_the_app_log_file() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    std::fs::write(dir.path().join("backups"), b"in the way").unwrap();
    db.recompute_pending(true).unwrap();
    let text = std::fs::read_to_string(dir.path().join("logs").join("diurna.log")).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.contains(" ERROR daily backup failed: "), "{text}");
}

/// A clock the test can move.
struct MovingClock(Arc<AtomicI64>);

impl api::Clock for MovingClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
    fn local_time(&self, ms: i64) -> Result<LocalTime, api::ApiError> {
        FixedClock::new(ms, OFFSET_SECS).local_time(ms)
    }
    fn midnight_ms(&self, date: diurna_core::Date) -> i64 {
        FixedClock::new(0, OFFSET_SECS).midnight_ms(date)
    }
}

#[test]
fn a_recompute_makes_a_backup_when_the_day_changes_and_not_more_than_once_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let now = Arc::new(AtomicI64::new(local_ms("2026-10-11", 23, 50, 0)));
    let db = db_in(dir.path(), MovingClock(now.clone()));

    db.recompute_pending(true).unwrap();
    assert_eq!(names(dir.path()), ["daily-2026-10-11.sqlite"]);

    // A file deleted mid-day is not remade by the next recompute.
    std::fs::remove_file(dir.path().join("backups/daily-2026-10-11.sqlite")).unwrap();
    db.recompute_pending(true).unwrap();
    assert!(names(dir.path()).is_empty());

    now.store(local_ms("2026-10-12", 0, 10, 0), Ordering::SeqCst);
    db.recompute_pending(true).unwrap();
    assert_eq!(names(dir.path()), ["daily-2026-10-12.sqlite"]);
}

// ---- switching the daily backup off (D119) ----

#[test]
fn daily_backup_is_on_until_switched_off_and_round_trips() {
    let mut s = store();
    assert!(api::get_daily_backup_on(&s).unwrap());
    api::set_daily_backup_on(&mut s, false).unwrap();
    assert!(!api::get_daily_backup_on(&s).unwrap());
    // Stored as the key the setting is named for: "1" when off.
    assert_eq!(
        s.app_setting("daily_backup_off").unwrap().as_deref(),
        Some("1")
    );
    api::set_daily_backup_on(&mut s, true).unwrap();
    assert!(api::get_daily_backup_on(&s).unwrap());
}

#[test]
fn daily_backup_switch_only_counts_a_stored_one_as_off() {
    let mut s = store();
    for stored in ["", "0", "yes", "true", "2"] {
        s.set_app_setting("daily_backup_off", stored).unwrap();
        assert!(api::get_daily_backup_on(&s).unwrap(), "stored {stored:?}");
    }
}

#[test]
fn daily_backup_switch_is_not_an_undo_step() {
    let mut s = store();
    api::create_item(&mut s, event("Dentist", "2026-10-12", 540, 30)).unwrap();
    let before = api::next_undo_label(&s).unwrap();
    api::set_daily_backup_on(&mut s, false).unwrap();
    assert_eq!(api::next_undo_label(&s).unwrap(), before);
}

#[test]
fn daily_backup_switched_off_writes_nothing_and_prunes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    for day in 1..=9 {
        touch(dir.path(), &format!("daily-2026-10-{day:02}.sqlite"));
    }
    api::set_daily_backup_on(&mut db.lock_store(), false).unwrap();

    let made = api::daily_backup(&db.lock_store(), db.host(), db.clock()).unwrap();

    assert_eq!(made, None);
    let left = names(dir.path());
    assert_eq!(left.len(), 9, "{left:?}");
    assert!(!left.contains(&"daily-2026-10-11.sqlite".to_owned()));
}

#[test]
fn daily_backup_makes_a_copy_again_once_switched_back_on() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    api::set_daily_backup_on(&mut db.lock_store(), false).unwrap();
    assert_eq!(
        api::daily_backup(&db.lock_store(), db.host(), db.clock()).unwrap(),
        None
    );
    api::set_daily_backup_on(&mut db.lock_store(), true).unwrap();
    assert!(api::daily_backup(&db.lock_store(), db.host(), db.clock())
        .unwrap()
        .is_some());
    assert_eq!(names(dir.path()), ["daily-2026-10-11.sqlite"]);
}

#[test]
fn a_recompute_while_the_daily_backup_is_off_does_not_use_up_the_day() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    api::set_daily_backup_on(&mut db.lock_store(), false).unwrap();

    db.recompute_pending(true).unwrap();
    assert!(names(dir.path()).is_empty());

    // Switched back on, the next check makes today's copy at once rather
    // than waiting for tomorrow or a restart.
    api::set_daily_backup_on(&mut db.lock_store(), true).unwrap();
    db.recompute_pending(true).unwrap();
    assert_eq!(names(dir.path()), ["daily-2026-10-11.sqlite"]);
}

#[test]
fn daily_backup_pruning_only_looks_in_backups_so_a_copy_written_elsewhere_stays() {
    let dir = tempfile::tempdir().unwrap();
    let db = db_in(dir.path(), clock());
    // `diurna backup PATH` (D122) may write a daily-looking name outside
    // `backups/`: next to the database, in a folder of its own.
    let elsewhere = dir.path().join("mine");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let kept = [
        dir.path().join("daily-2020-01-01.sqlite"),
        elsewhere.join("daily-2020-01-02.sqlite"),
    ];
    for file in &kept {
        api::backup_db(&store(), file.to_str().unwrap()).unwrap();
    }
    for day in 1..=9 {
        touch(dir.path(), &format!("daily-2026-10-{day:02}.sqlite"));
    }

    api::daily_backup(&db.lock_store(), db.host(), db.clock())
        .unwrap()
        .expect("a backup is made");

    for file in &kept {
        assert!(file.is_file(), "{} was deleted", file.display());
    }
    assert_eq!(names(dir.path()).len(), 7);
}
