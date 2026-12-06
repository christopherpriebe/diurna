//! `Registry`: switching plugins off, replacing them, and recording failed
//! calls in a log.

mod common;

use std::sync::atomic::Ordering::SeqCst;

use common::*;
use diurna_host::{Health, HostError, LogBuffer, Registry};
use diurna_sdk::prelude::*;

#[test]
fn runtime_log_records_failed_calls_with_hook_time_and_pause_marker() {
    let log = LogBuffer::default();
    let reg = Registry::with_failure_log(log.clone());
    reg.register(native::<Erroring>()).unwrap();
    for now in [100, 200, 300] {
        reg.plan("erroring", now, &ctx()).unwrap();
    }
    // A paused plugin is not called, so nothing more is recorded.
    reg.plan("erroring", 400, &ctx()).unwrap();

    let lines = log.lines("erroring");
    assert_eq!(lines.len(), 3, "{lines:?}");
    let seen: Vec<_> = lines
        .iter()
        .map(|l| (l.message.as_str(), l.hook.as_deref(), l.at_ms, l.paused))
        .collect();
    assert_eq!(
        seen,
        [
            ("no data", Some("plan"), Some(100), false),
            ("no data", Some("plan"), Some(200), false),
            ("no data", Some("plan"), Some(300), true),
        ]
    );
}

/// `plan` fails with an error far longer than a log message.
struct LongError;
impl Plugin for LongError {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        info("long")
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Err("x".repeat(5000))
    }
}

#[test]
fn runtime_log_cuts_a_long_error_at_the_message_cap_but_the_reply_keeps_it_whole() {
    let log = LogBuffer::default();
    let reg = Registry::with_failure_log(log.clone());
    reg.register(native::<LongError>()).unwrap();
    let outcome = reg.plan("long", 1, &ctx()).unwrap();
    // What the caller is told, and what the health state keeps, is whole ...
    assert_eq!(outcome.error.as_deref().map(str::len), Some(5000));
    // ... the log line is cut at the documented cap.
    let lines = log.lines("long");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].message.len(), diurna_host::MAX_LOG_MESSAGE_BYTES);
    assert!(lines[0].message.bytes().all(|b| b == b'x'));
}

#[test]
fn runtime_a_registry_without_a_log_records_nothing() {
    let log = LogBuffer::default();
    let reg = Registry::new();
    reg.register(native::<Erroring>()).unwrap();
    reg.plan("erroring", 1, &ctx()).unwrap();
    assert!(log.lines("erroring").is_empty());
}

#[test]
fn runtime_a_disabled_plugin_is_not_called_and_returns_fresh_nothing() {
    flaky!(Counted, "counted", FAIL, CALLS);
    let reg = Registry::new();
    reg.register(native::<Counted>()).unwrap();
    assert!(reg.status("counted").unwrap().enabled);
    assert_eq!(reg.plan("counted", 1, &ctx()).unwrap().value.len(), 1);
    assert_eq!(CALLS.load(SeqCst), 1);

    reg.set_enabled("counted", false).unwrap();
    assert!(!reg.status("counted").unwrap().enabled);
    let plan = reg.plan("counted", 2, &ctx()).unwrap();
    assert!(plan.value.is_empty() && !plan.stale && plan.error.is_none());
    let check = reg.check("counted", 2, &ctx(), None).unwrap();
    assert!(check.value.is_empty() && !check.stale);
    assert!(reg
        .summarize("counted", 2, &ctx(), &view())
        .unwrap()
        .value
        .is_empty());
    assert_eq!(CALLS.load(SeqCst), 1, "no call while it is off");

    reg.set_enabled("counted", true).unwrap();
    assert_eq!(reg.plan("counted", 3, &ctx()).unwrap().value.len(), 1);
    assert_eq!(CALLS.load(SeqCst), 2);
}

#[test]
fn runtime_a_plugin_registered_off_is_never_called_until_it_is_switched_on() {
    flaky!(CountedOff, "counted-off", FAIL, CALLS);
    let reg = Registry::new();
    reg.register_off(native::<CountedOff>()).unwrap();
    assert!(!reg.status("counted-off").unwrap().enabled);
    let plan = reg.plan("counted-off", 1, &ctx()).unwrap();
    assert!(plan.value.is_empty() && !plan.stale && plan.error.is_none());
    assert_eq!(CALLS.load(SeqCst), 0, "not called even once");
    // The registry's other rules apply as for `register`.
    assert!(matches!(
        reg.register_off(native::<CountedOff>()),
        Err(HostError::DuplicatePlugin(_))
    ));

    reg.set_enabled("counted-off", true).unwrap();
    assert_eq!(reg.plan("counted-off", 2, &ctx()).unwrap().value.len(), 1);
    assert_eq!(CALLS.load(SeqCst), 1);
}

#[test]
fn runtime_a_disabled_extension_attaches_nothing_for_every_item() {
    let reg = Registry::new();
    reg.register(native::<Good>()).unwrap();
    let items = [item("good/thing"), item("good/thing")];
    assert_eq!(
        reg.timing_batch("good", 1, "good/pad", &items, &[])
            .unwrap()
            .value[0]
            .len(),
        1
    );
    reg.set_enabled("good", false).unwrap();
    let off = reg
        .timing_batch("good", 2, "good/pad", &items, &[])
        .unwrap();
    assert_eq!(off.value, vec![Vec::new(), Vec::new()]);
    assert!(!off.stale);
}

#[test]
fn runtime_enabling_starts_the_failure_streaks_over() {
    let reg = Registry::new();
    reg.register(native::<Erroring>()).unwrap();
    for now in 1..=3 {
        reg.plan("erroring", now, &ctx()).unwrap();
    }
    assert!(reg.health("erroring").unwrap().is_paused());
    reg.set_enabled("erroring", false).unwrap();
    assert!(
        reg.health("erroring").unwrap().is_paused(),
        "off keeps health"
    );
    reg.set_enabled("erroring", true).unwrap();
    assert_eq!(reg.health("erroring").unwrap(), Health::Healthy);
    assert!(matches!(
        reg.set_enabled("nope", true),
        Err(HostError::UnknownPlugin(_))
    ));
}

#[test]
fn runtime_replace_swaps_a_plugin_in_place_with_fresh_state() {
    let reg = Registry::new();
    reg.register(native::<Good>()).unwrap();
    reg.register(native::<Erroring>()).unwrap();
    reg.plan("good", 1, &ctx()).unwrap();
    reg.set_enabled("good", false).unwrap();

    let mut newer = info("good");
    newer.version = "0.2.0".into();
    assert_eq!(reg.replace(Squatter(newer)), Ok(true));
    let ids: Vec<_> = reg.list().into_iter().map(|s| s.id).collect();
    assert_eq!(ids, ["good", "erroring"], "same position");
    let status = reg.status("good").unwrap();
    assert_eq!(status.version, "0.2.0");
    assert!(status.enabled, "a replaced plugin starts switched on");

    // A plugin that was not there is added.
    assert_eq!(
        reg.replace(Squatter(Info::new("new", "New", "1"))),
        Ok(false)
    );
    assert_eq!(reg.list().len(), 3);
}

#[test]
fn runtime_replace_refuses_ids_of_other_plugins_and_changes_nothing() {
    let reg = Registry::new();
    reg.register(native::<Good>()).unwrap();
    let mut squatter = Info::new("squatter", "Squatter", "1");
    squatter.item_types = info("good").item_types;
    assert!(matches!(
        reg.check_replace(&squatter),
        Err(HostError::IdClash { owner, .. }) if owner == "good"
    ));
    assert!(matches!(
        reg.replace(Squatter(squatter)),
        Err(HostError::IdClash { .. })
    ));
    assert_eq!(reg.list().len(), 1);
    // Its own ids are fine.
    assert_eq!(reg.check_replace(&info("good")), Ok(()));
}

#[test]
fn runtime_replace_refuses_a_protected_id() {
    let reg = Registry::new();
    reg.register(native::<Good>()).unwrap();
    reg.protect(["good".to_owned()]);
    let newer = Squatter(info("good"));
    assert_eq!(
        reg.check_replace(&info("good")),
        Err(HostError::Protected("good".into()))
    );
    assert_eq!(reg.replace(newer), Err(HostError::Protected("good".into())));
    assert_eq!(reg.status("good").unwrap().version, "0.1.0");
}
