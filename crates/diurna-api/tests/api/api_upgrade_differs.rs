//! `built_in_upgrades_differ` (D127): whether the database records upgrades
//! of the built-in plugins that this build's plugins would not make the same
//! way. The command line asks it before a guest `add` while the app runs.

use crate::common::*;
use diurna_api::{self as api, Db};
use diurna_sdk::prelude::*;
use diurna_sdk::{FieldValue, Stored, UPGRADE_COMMAND};
use diurna_store::Store;

/// Declares the `upgrade` hook (a value step) at version 2.0.0.
struct Valuer;

impl Plugin for Valuer {
    const HOOKS: &'static [Hook] = &[Hook::Upgrade];

    fn describe() -> Info {
        Info::new("valuer", "Valuer", "2.0.0")
    }

    fn upgrade(values: &[Stored]) -> Vec<Option<FieldValue>> {
        values.iter().map(|_| None).collect()
    }
}

/// Declares the `upgrade` command (a migration step) at version 3.0.0.
struct Commander;

impl Plugin for Commander {
    const HOOKS: &'static [Hook] = &[Hook::Command];

    fn describe() -> Info {
        Info::new("commander", "Commander", "3.0.0")
            .command(CommandDef::new(UPGRADE_COMMAND, "Migrate"))
    }
}

/// Declares no upgrade, at version 1.0.0.
struct Plain;

impl Plugin for Plain {
    const HOOKS: &'static [Hook] = &[Hook::Check];

    fn describe() -> Info {
        Info::new("plain", "Plain", "1.0.0")
    }

    fn check(_: &Context) -> Vec<Warning> {
        Vec::new()
    }
}

fn differ(db: &Db) -> Vec<String> {
    api::built_in_upgrades_differ(&db.lock_store(), db.host()).expect("the settings read")
}

fn record(db: &Db, plugin: &str, version: &str) {
    db.lock_store()
        .set_app_setting(&format!("upgraded:{plugin}"), version)
        .expect("recorded");
}

#[test]
fn a_fresh_database_differs_in_nothing() {
    let db = db();
    assert!(differ(&db).is_empty());
}

#[test]
fn a_plugin_without_an_upgrade_differs_only_by_a_marker_of_another_version() {
    let db = db();
    let version = db.host().registry().info("core").expect("core").version;

    record(&db, "core", &version);
    assert!(differ(&db).is_empty(), "this build's own version is fine");

    record(&db, "core", "999.0.0");
    assert_eq!(differ(&db), ["core"]);
}

#[test]
fn a_plugin_with_an_upgrade_must_have_recorded_this_versions_upgrade() {
    for (plugin, version) in [("valuer", "2.0.0"), ("commander", "3.0.0")] {
        let db = db();
        if plugin == "valuer" {
            register_native::<Valuer>(&db);
        } else {
            register_native::<Commander>(&db);
        }

        assert_eq!(differ(&db), [plugin], "{plugin}: not recorded yet");
        record(&db, plugin, "0.1.0");
        assert_eq!(differ(&db), [plugin], "{plugin}: an older version");
        record(&db, plugin, "999.0.0");
        assert_eq!(differ(&db), [plugin], "{plugin}: another build's version");
        record(&db, plugin, version);
        assert!(differ(&db).is_empty(), "{plugin}: recorded");
    }
}

#[test]
fn a_plugin_that_is_off_is_not_asked() {
    let db = db();
    register_native::<Valuer>(&db);
    assert_eq!(differ(&db), ["valuer"]);

    db.host().set_enabled("valuer", false, 0).expect("switched");

    assert!(differ(&db).is_empty());
}

#[test]
fn every_differing_plugin_is_named_and_a_plain_one_is_not() {
    let db = db();
    register_native::<Valuer>(&db);
    register_native::<Commander>(&db);
    register_native::<Plain>(&db);
    record(&db, "plain", "1.0.0");

    let mut found = differ(&db);
    found.sort();

    assert_eq!(found, ["commander", "valuer"]);
}

#[test]
fn it_only_reads() {
    let db = db();
    register_native::<Valuer>(&db);
    assert_eq!(differ(&db), ["valuer"]);

    let guard = db.lock_store();
    assert_eq!(guard.app_setting("upgraded:valuer").expect("read"), None);
}

#[test]
fn it_works_on_a_store_opened_read_only() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("diurna.sqlite");
    drop(Store::open(&path).expect("created"));
    let db = db();
    let reader = Store::open_read_only(&path).expect("read only");

    assert!(api::built_in_upgrades_differ(&reader, db.host())
        .expect("no write needed")
        .is_empty());
}
