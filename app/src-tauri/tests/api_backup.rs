//! `backup_db`, `data_info`, and the theme preference.

mod common;

use common::*;
use diurna_app::api::{self, ErrorCode};
use diurna_app::window::theme_script;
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

#[test]
fn api_theme_script_sets_the_attribute_before_the_page_exists() {
    let dark = theme_script("dark");
    assert!(dark.contains(r#"var m="dark""#), "{dark}");
    assert!(dark.contains("__DIURNA_THEME__"));
    assert!(dark.contains("setAttribute(\"data-theme\""));
    assert!(theme_script("light").contains(r#"var m="light""#));
    // Anything else is the system mode, which leaves the attribute alone.
    assert!(theme_script("system").contains(r#"var m="system""#));
    assert!(theme_script("\"; alert(1); //").contains(r#"var m="system""#));
}
