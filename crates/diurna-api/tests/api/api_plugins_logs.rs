//! `api_plugins_logs_*`: the per-plugin log behind "Full log" and "View log":
//! what a WASM plugin logs through its `log` import, the calls the host
//! records as failed, and the bound on both.

use diurna_api::dto::HealthState;
use diurna_api::Db;
use diurna_api::{self as api, ErrorCode};
use diurna_host::{Level, LogSink, DEFAULT_LOG_LINES};
use diurna_sdk::FieldValue;

use crate::common::{assert_code, local_ms, settle};

/// A db with the sample plugin installed and its week planned.
fn with_sample() -> Option<(Db, tempfile::TempDir)> {
    let (db, tmp) = crate::common::db_with_sample()?;
    api::set_visible_window(db.host(), db.clock(), "2026-10-11", "2026-10-17").unwrap();
    settle(&db);
    Some((db, tmp))
}

fn set_fail(db: &Db, on: bool) {
    api::set_plugin_setting(
        &mut db.lock_store(),
        db.host(),
        db.clock(),
        "sample",
        "fail",
        FieldValue::Flag(on),
    )
    .unwrap();
}

#[test]
fn api_plugins_logs_hold_the_lines_the_plugin_logged_through_its_log_import() {
    let Some((db, _tmp)) = with_sample() else {
        return;
    };
    let lines = api::plugin_logs(db.host(), "sample").unwrap();
    let planning: Vec<_> = lines
        .iter()
        .filter(|l| l.message.starts_with("planning from"))
        .collect();
    assert!(!planning.is_empty(), "{lines:?}");
    let line = planning[0];
    assert_eq!(line.level, Level::Info);
    assert_eq!(line.hook, None, "the plugin's own line is not a failure");
    assert!(!line.paused);
    assert_eq!(line.at_ms, Some(local_ms("2026-10-11", 10, 20, 30) as u64));
    assert!(
        lines.windows(2).all(|w| w[0].seq < w[1].seq),
        "oldest first"
    );
}

#[test]
fn api_plugins_logs_record_a_failed_call_with_hook_time_and_the_paused_marker() {
    let Some((db, _tmp)) = with_sample() else {
        return;
    };
    set_fail(&db, true);
    db.recompute_pending(true).unwrap();

    let failures = |db: &Db| -> Vec<_> {
        api::plugin_logs(db.host(), "sample")
            .unwrap()
            .into_iter()
            .filter(|l| l.hook.is_some())
            .collect()
    };
    let first = failures(&db);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].message, "sample plugin asked to fail");
    assert_eq!(first[0].hook.as_deref(), Some("plan"));
    assert_eq!(
        first[0].at_ms,
        Some(local_ms("2026-10-11", 10, 20, 30) as u64)
    );
    assert!(!first[0].paused);
    // The plugin's own words about it are in the log too.
    let all = api::plugin_logs(db.host(), "sample").unwrap();
    assert!(all
        .iter()
        .any(|l| l.message == "the fail setting is on" && l.level == Level::Error));

    // Two more in a row pause it; the third failure carries the marker.
    for _ in 0..10 {
        if failures(&db).len() == 3 {
            break;
        }
        db.host().mark_all(0);
        db.recompute_pending(true).unwrap();
    }
    let paused = failures(&db);
    assert_eq!(paused.len(), 3);
    assert!(!paused[1].paused && paused[2].paused);
    assert!(paused[2].level == Level::Error);
    assert!(api::list_plugins(db.host())
        .iter()
        .any(|p| p.id == "sample" && p.health.state == HealthState::Paused));

    // A paused plugin is not called, so the log does not grow.
    db.host().mark_all(0);
    settle(&db);
    assert_eq!(failures(&db).len(), 3);
}

#[test]
fn api_plugins_logs_keep_only_the_last_lines_of_each_plugin() {
    let db = crate::common::db();
    let sink = db.host().logs();
    for n in 0..DEFAULT_LOG_LINES + 50 {
        sink.log("core-sleep", Level::Info, &format!("line {n}"));
    }
    sink.log("core-overhead", Level::Warn, "other plugin");

    let lines = api::plugin_logs(db.host(), "core-sleep").unwrap();
    assert_eq!(lines.len(), DEFAULT_LOG_LINES);
    assert_eq!(lines[0].message, "line 50");
    assert_eq!(
        lines[DEFAULT_LOG_LINES - 1].message,
        format!("line {}", DEFAULT_LOG_LINES + 49)
    );
    assert_eq!(
        api::plugin_logs(db.host(), "core-overhead").unwrap().len(),
        1
    );
}

#[test]
fn api_plugins_logs_of_builtins_use_the_hosts_buffer_and_unknown_plugins_are_refused() {
    let db = crate::common::db();
    assert!(api::plugin_logs(db.host(), "core-sleep")
        .unwrap()
        .is_empty());
    db.host().logs().log("core-sleep", Level::Debug, "hello");
    let lines = api::plugin_logs(db.host(), "core-sleep").unwrap();
    assert_eq!(lines[0].message, "hello");
    assert_eq!(
        lines[0].at_ms,
        Some(local_ms("2026-10-11", 10, 20, 30) as u64),
        "stamped by the clock"
    );
    assert_code(api::plugin_logs(db.host(), "nope"), ErrorCode::NotFound);
}
