//! `Registry`: registration rules and the health state machine.

mod common;

use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

use common::*;
use diurna_host::{Health, HostError, Registry, MAX_CONSECUTIVE_FAILURES};
use diurna_sdk::prelude::*;

#[test]
fn runtime_registry_serves_registered_plugins() {
    let reg = Registry::new();
    reg.register(native::<Good>()).unwrap();
    reg.register(native::<Erroring>()).unwrap();
    let list = reg.list();
    let ids: Vec<_> = list.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["good", "erroring"]);
    assert!(list.iter().all(|s| s.health == Health::Healthy));
    assert_eq!(reg.info("good").unwrap().name, "good");

    let out = reg.plan("good", 1, &ctx()).unwrap();
    assert!(!out.stale);
    assert_eq!(out.error, None);
    assert_eq!(out.value.len(), 2);
    assert_eq!(reg.check("good", 1, &ctx(), None).unwrap().value.len(), 1);
    assert_eq!(
        reg.summarize("good", 1, &ctx(), &view())
            .unwrap()
            .value
            .len(),
        1
    );
    let t = reg
        .timing_batch("good", 1, "good/pad", &[item("good/thing")], &[])
        .unwrap();
    assert_eq!(t.value.len(), 1);
    assert_eq!(t.value[0].len(), 1);
    assert_eq!(reg.health("good").unwrap(), Health::Healthy);
}

#[test]
fn runtime_registry_unknown_plugin_and_extension() {
    let reg = Registry::new();
    reg.register(native::<Good>()).unwrap();
    assert_eq!(
        reg.plan("nope", 0, &ctx()).unwrap_err(),
        HostError::UnknownPlugin("nope".into())
    );
    assert!(matches!(
        reg.re_enable("nope"),
        Err(HostError::UnknownPlugin(_))
    ));
    assert!(matches!(
        reg.timing_batch("good", 0, "good/other", &[item("good/thing")], &[]),
        Err(HostError::UnknownExtension { .. })
    ));
    // A caller's mistake is not a plugin failure.
    assert_eq!(reg.health("good").unwrap(), Health::Healthy);
}

#[test]
fn runtime_duplicate_registration_is_rejected() {
    let reg = Registry::new();
    reg.register(native::<Good>()).unwrap();
    assert_eq!(
        reg.register(native::<Good>()),
        Err(HostError::DuplicatePlugin("good".into()))
    );
    assert_eq!(reg.list().len(), 1);
}

#[test]
fn runtime_id_clashes_between_plugins_are_rejected() {
    let reg = Registry::new();
    reg.register(native::<Good>()).unwrap();

    let mut same_type = Info::new("squatter", "Squatter", "1");
    same_type.item_types = info("good").item_types;
    assert_eq!(
        reg.register(Squatter(same_type)),
        Err(HostError::IdClash {
            plugin: "squatter".into(),
            id: "good/thing".into(),
            owner: "good".into()
        })
    );

    let mut same_ext = Info::new("squatter2", "Squatter", "1");
    same_ext.extensions = info("good").extensions;
    assert!(matches!(
        reg.register(Squatter(same_ext)),
        Err(HostError::IdClash { id, .. }) if id == "good/pad"
    ));
    assert_eq!(reg.list().len(), 1);
}

#[test]
fn runtime_history_of_all_types_is_served() {
    let reg = Registry::new();
    let wildcard = Info::new("greedy", "Greedy", "1").history(["*"], 7, 0);
    assert_eq!(reg.register(Squatter(wildcard.clone())), Ok(()));
    assert_eq!(reg.check_replace(&wildcard), Ok(()));
    assert_eq!(reg.replace(Squatter(wildcard)), Ok(true));
}

#[test]
fn runtime_error_degrades_and_serves_the_last_good_output_stale() {
    flaky!(Flaky, "flaky", FAIL, CALLS);
    let reg = Registry::new();
    reg.register(native::<Flaky>()).unwrap();

    // No good output yet: stale and empty.
    FAIL.store(true, SeqCst);
    let first = reg.plan("flaky", 100, &ctx()).unwrap();
    assert!(first.stale);
    assert!(first.value.is_empty());

    reg.re_enable("flaky").unwrap();
    FAIL.store(false, SeqCst);
    let good = reg.plan("flaky", 200, &ctx()).unwrap();
    assert!(!good.stale);
    assert_eq!(good.value.len(), 1);

    FAIL.store(true, SeqCst);
    let out = reg.plan("flaky", 300, &ctx()).unwrap();
    assert!(out.stale);
    assert_eq!(out.value, good.value);
    assert_eq!(out.error.as_deref(), Some("backend unavailable"));

    // check and summarize keep their own last good output, also stale.
    FAIL.store(false, SeqCst);
    let w = reg.check("flaky", 310, &ctx(), None).unwrap();
    let st = reg.summarize("flaky", 310, &ctx(), &view()).unwrap();
    assert!(!w.stale && !st.stale);
    FAIL.store(true, SeqCst);
    let w2 = reg.check("flaky", 320, &ctx(), None).unwrap();
    let st2 = reg.summarize("flaky", 320, &ctx(), &view()).unwrap();
    assert!(w2.stale && st2.stale);
    assert_eq!(w2.value, w.value);
    assert_eq!(st2.value, st.value);
    assert!(w2.error.unwrap().contains("check unavailable"));
}

#[test]
fn runtime_degraded_health_reports_the_error_and_since() {
    flaky!(Reported, "reported", FAIL, CALLS);
    let reg = Registry::new();
    reg.register(native::<Reported>()).unwrap();
    FAIL.store(true, SeqCst);
    reg.plan("reported", 300, &ctx()).unwrap();
    assert_eq!(
        reg.health("reported").unwrap(),
        Health::Degraded {
            error: "backend unavailable".into(),
            consecutive_failures: 1,
            since: 300
        }
    );
    assert_eq!(CALLS.load(SeqCst), 1);
}

#[test]
fn runtime_degraded_since_is_the_first_failure_of_the_streak() {
    let reg = Registry::new();
    reg.register(native::<Erroring>()).unwrap();
    reg.plan("erroring", 10, &ctx()).unwrap();
    reg.plan("erroring", 20, &ctx()).unwrap();
    assert_eq!(
        reg.health("erroring").unwrap(),
        Health::Degraded {
            error: "no data".into(),
            consecutive_failures: 2,
            since: 10
        }
    );
}

#[test]
fn runtime_three_failures_pause_the_plugin_until_re_enabled() {
    flaky!(Pausing, "pausing", FAIL, CALLS);
    let reg = Registry::new();
    reg.register(native::<Pausing>()).unwrap();

    // One good call to have something to serve stale.
    let good = reg.plan("pausing", 0, &ctx()).unwrap();
    assert_eq!(CALLS.load(SeqCst), 1);

    FAIL.store(true, SeqCst);
    for t in 1..=MAX_CONSECUTIVE_FAILURES {
        let out = reg.plan("pausing", u64::from(t), &ctx()).unwrap();
        assert!(out.stale);
        assert_eq!(out.value, good.value);
    }
    assert_eq!(CALLS.load(SeqCst), 1 + MAX_CONSECUTIVE_FAILURES as usize);
    assert_eq!(
        reg.health("pausing").unwrap(),
        Health::Paused {
            error: "backend unavailable".into(),
            consecutive_failures: 3,
            since: 3
        }
    );

    // Paused: not called again, even if it would work now.
    FAIL.store(false, SeqCst);
    let calls = CALLS.load(SeqCst);
    for _ in 0..5 {
        let out = reg.plan("pausing", 99, &ctx()).unwrap();
        assert!(out.stale);
        assert_eq!(out.value, good.value);
        assert_eq!(out.error.as_deref(), Some("backend unavailable"));
    }
    assert_eq!(CALLS.load(SeqCst), calls);
    assert!(reg.status("pausing").unwrap().health.is_paused());

    reg.re_enable("pausing").unwrap();
    assert_eq!(reg.health("pausing").unwrap(), Health::Healthy);
    let out = reg.plan("pausing", 100, &ctx()).unwrap();
    assert!(!out.stale);
    assert_eq!(CALLS.load(SeqCst), calls + 1);
}

#[test]
fn runtime_success_after_failure_returns_to_healthy() {
    flaky!(Recovering, "recovering", FAIL, CALLS);
    let reg = Registry::new();
    reg.register(native::<Recovering>()).unwrap();

    FAIL.store(true, SeqCst);
    reg.plan("recovering", 1, &ctx()).unwrap();
    reg.plan("recovering", 2, &ctx()).unwrap();
    assert_eq!(reg.health("recovering").unwrap().consecutive_failures(), 2);

    FAIL.store(false, SeqCst);
    let out = reg.plan("recovering", 3, &ctx()).unwrap();
    assert!(!out.stale);
    assert_eq!(reg.health("recovering").unwrap(), Health::Healthy);

    // The streak starts over: two more failures do not pause.
    FAIL.store(true, SeqCst);
    reg.plan("recovering", 4, &ctx()).unwrap();
    reg.plan("recovering", 5, &ctx()).unwrap();
    assert!(!reg.health("recovering").unwrap().is_paused());
}

#[test]
fn runtime_panicking_plugin_does_not_stop_the_others() {
    let reg = Registry::new();
    reg.register(native::<Panicking>()).unwrap();
    reg.register(native::<Good>()).unwrap();

    let bad = reg.plan("panicking", 1, &ctx()).unwrap();
    assert!(bad.stale);
    assert!(bad.error.unwrap().contains("plan boom"));
    assert!(reg.health("panicking").unwrap().error().is_some());

    let good = reg.plan("good", 2, &ctx()).unwrap();
    assert!(!good.stale);
    assert_eq!(good.value.len(), 2);
    assert_eq!(reg.health("good").unwrap(), Health::Healthy);

    // Repeated panics pause only that plugin.
    reg.plan("panicking", 3, &ctx()).unwrap();
    reg.plan("panicking", 4, &ctx()).unwrap();
    assert!(reg.health("panicking").unwrap().is_paused());
    assert!(!reg.plan("good", 5, &ctx()).unwrap().stale);
}

#[test]
fn runtime_invalid_output_counts_as_a_failure() {
    let reg = Registry::new();
    reg.register(native::<NanField>()).unwrap();
    let out = reg.plan("nan", 7, &ctx()).unwrap();
    assert!(out.stale);
    assert!(out.value.is_empty());
    assert!(out.error.unwrap().contains("invalid plugin output"));
    assert!(matches!(
        reg.health("nan").unwrap(),
        Health::Degraded { since: 7, .. }
    ));
}

#[test]
fn runtime_registry_can_be_called_from_many_threads() {
    let reg = Registry::new();
    reg.register(native::<Good>()).unwrap();
    reg.register(native::<Panicking>()).unwrap();
    let reg = Arc::new(reg);
    let handles: Vec<_> = (0..8)
        .map(|n| {
            let reg = Arc::clone(&reg);
            std::thread::spawn(move || {
                let id = if n % 2 == 0 { "good" } else { "panicking" };
                reg.plan(id, n, &ctx()).unwrap().stale
            })
        })
        .collect();
    let stale: Vec<bool> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(stale.iter().filter(|s| **s).count(), 4);
}

#[test]
fn runtime_failure_streaks_are_kept_per_hook() {
    flaky!(Mixed, "mixed", FAIL, CALLS);
    let reg = Registry::new();
    reg.register(native::<Mixed>()).unwrap();

    // plan fails every round while summarize succeeds in between; the
    // successful summarize must not reset plan's streak.
    for round in 1..=3_u64 {
        FAIL.store(true, SeqCst);
        reg.plan("mixed", round, &ctx()).unwrap();
        FAIL.store(false, SeqCst);
        let s = reg.summarize("mixed", round, &ctx(), &view()).unwrap();
        // Until the third failure the other hook still runs.
        assert_eq!(s.stale, round == 3, "round {round}");
    }
    assert_eq!(
        reg.health("mixed").unwrap(),
        Health::Paused {
            error: "backend unavailable".into(),
            consecutive_failures: 3,
            since: 3
        }
    );
    // Paused is plugin-wide: other hooks are skipped too, not called.
    let calls = CALLS.load(SeqCst);
    let out = reg.plan("mixed", 9, &ctx()).unwrap();
    assert!(out.stale);
    assert_eq!(CALLS.load(SeqCst), calls);

    reg.re_enable("mixed").unwrap();
    assert_eq!(reg.health("mixed").unwrap(), Health::Healthy);
    assert!(!reg.plan("mixed", 10, &ctx()).unwrap().stale);
}

#[test]
fn runtime_a_success_only_resets_its_own_hook() {
    flaky!(Own, "own", FAIL, CALLS);
    let reg = Registry::new();
    reg.register(native::<Own>()).unwrap();

    FAIL.store(true, SeqCst);
    reg.plan("own", 1, &ctx()).unwrap();
    reg.check("own", 2, &ctx(), None).unwrap();
    // Degraded carries the error of the hook with the longer streak (first
    // wins on a tie), and the failures are 1 each.
    assert_eq!(reg.health("own").unwrap().consecutive_failures(), 1);
    FAIL.store(false, SeqCst);
    reg.plan("own", 3, &ctx()).unwrap();
    // check still has a streak, so the plugin is still degraded.
    assert!(matches!(
        reg.health("own").unwrap(),
        Health::Degraded { ref error, since: 2, .. } if error.contains("check unavailable")
    ));
    reg.check("own", 4, &ctx(), None).unwrap();
    assert_eq!(reg.health("own").unwrap(), Health::Healthy);
}

timed!(Timed, "timed", TIMED_CALLS);
timed!(Counted, "counted", COUNTED_CALLS);

fn titled(id: &str, title: &str) -> Item {
    let mut it = item("timed/thing");
    it.id = id.into();
    it.title = title.into();
    it
}

#[test]
fn runtime_timing_batch_is_one_health_event_and_caches_per_item() {
    let reg = Registry::new();
    reg.register(native::<Timed>()).unwrap();
    let items = [titled("a", "x"), titled("b", "y")];

    let ok = reg
        .timing_batch("timed", 1, "timed/pad", &items, &[])
        .unwrap();
    assert!(!ok.stale);
    assert_eq!(ok.value[0], [Attachment::new("a", Span::new(-15, 0))]);
    assert_eq!(ok.value[1], [Attachment::new("b", Span::new(-15, 0))]);

    // One item fails: one failure for the batch, cached results returned for
    // items that have them; "c" was never computed and gets none.
    let bad = [titled("a", "x"), titled("b", "boom"), titled("c", "z")];
    let out = reg
        .timing_batch("timed", 2, "timed/pad", &bad, &[])
        .unwrap();
    assert!(out.stale);
    assert!(out.error.unwrap().contains("timing boom"));
    assert_eq!(out.value[0], ok.value[0]);
    assert_eq!(out.value[1], ok.value[1]);
    assert!(out.value[2].is_empty());
    assert_eq!(
        reg.health("timed").unwrap(),
        Health::Degraded {
            error: "plugin panicked: timing boom".into(),
            consecutive_failures: 1,
            since: 2
        }
    );

    // A fully good batch resets the streak.
    let again = reg
        .timing_batch("timed", 3, "timed/pad", &items, &[])
        .unwrap();
    assert!(!again.stale);
    assert_eq!(reg.health("timed").unwrap(), Health::Healthy);
}

#[test]
fn runtime_timing_batch_pauses_after_three_failed_batches() {
    let reg = Registry::new();
    reg.register(native::<Counted>()).unwrap();
    let good = [titled("a", "x")];
    let bad = [titled("a", "x"), titled("b", "boom")];
    reg.timing_batch("counted", 0, "counted/pad", &good, &[])
        .unwrap();

    // Many failing items in a batch still count once: three batches, not
    // three items.
    let many: Vec<Item> = (0..5).map(|i| titled(&format!("m{i}"), "boom")).collect();
    reg.timing_batch("counted", 1, "counted/pad", &many, &[])
        .unwrap();
    assert_eq!(reg.health("counted").unwrap().consecutive_failures(), 1);
    reg.timing_batch("counted", 2, "counted/pad", &bad, &[])
        .unwrap();
    reg.timing_batch("counted", 3, "counted/pad", &bad, &[])
        .unwrap();
    assert!(reg.health("counted").unwrap().is_paused());

    // Paused: the plugin is not called; cached attachments are still served.
    let calls = COUNTED_CALLS.load(SeqCst);
    let out = reg
        .timing_batch("counted", 4, "counted/pad", &good, &[])
        .unwrap();
    assert!(out.stale);
    assert_eq!(out.value[0], [Attachment::new("a", Span::new(-15, 0))]);
    assert_eq!(COUNTED_CALLS.load(SeqCst), calls);
}

#[test]
fn runtime_timing_batch_of_nothing_is_not_a_call() {
    let reg = Registry::new();
    reg.register(native::<Timed>()).unwrap();
    let out = reg.timing_batch("timed", 0, "timed/pad", &[], &[]).unwrap();
    assert!(!out.stale && out.value.is_empty());
}

#[test]
fn runtime_calls_to_one_plugin_are_serialised() {
    let reg = Arc::new(Registry::new());
    reg.register(native::<Slow>()).unwrap();

    let first = {
        let reg = Arc::clone(&reg);
        std::thread::spawn(move || reg.plan("slow", 1, &ctx()).unwrap())
    };
    // Wait until the slow first call is running, then make a fast second one.
    SLOW_STARTED.wait();
    reg.plan("slow", 2, &ctx()).unwrap();
    first.join().unwrap();

    // The cache holds the result of the second call, whose proposal key is
    // call1. Without serialisation the slow first call would finish last and
    // overwrite it.
    SLOW_FAIL.store(true, SeqCst);
    let stale = reg.plan("slow", 3, &ctx()).unwrap();
    assert!(stale.stale);
    assert_eq!(stale.value[0].key, "call1");
}

#[test]
fn runtime_unregister_removes_a_plugin_and_registration_takes_a_shared_ref() {
    let reg = Arc::new(Registry::new());
    reg.register(native::<Good>()).unwrap();
    reg.register(native::<Erroring>()).unwrap();
    reg.unregister("good").unwrap();
    assert_eq!(reg.list().len(), 1);
    assert_eq!(
        reg.plan("good", 0, &ctx()).unwrap_err(),
        HostError::UnknownPlugin("good".into())
    );
    assert_eq!(
        reg.unregister("good"),
        Err(HostError::UnknownPlugin("good".into()))
    );
    // Its ids are free again.
    reg.register(native::<Good>()).unwrap();
    assert_eq!(reg.list().len(), 2);
}

fn many(prefix: &str, range: std::ops::Range<usize>) -> Vec<Item> {
    range
        .map(|i| titled(&format!("{prefix}{i}"), "x"))
        .collect()
}

/// How many of `items` the registry can still serve from its cache, found by
/// making a batch fail.
fn cached(reg: &Registry, id: &str, ext: &str, items: &[Item]) -> usize {
    let mut with_boom = items.to_vec();
    with_boom.push(titled("boom", "boom"));
    let out = reg.timing_batch(id, 0, ext, &with_boom, &[]).unwrap();
    assert!(out.stale);
    out.value.iter().filter(|v| !v.is_empty()).count()
}

timed!(Cache1, "cache1", CACHE1_CALLS);
timed!(Cache2, "cache2", CACHE2_CALLS);

#[test]
fn runtime_timing_cache_keeps_known_items_when_a_batch_adds_few_new_ones() {
    let reg = Registry::new();
    reg.register(native::<Cache1>()).unwrap();
    let a = many("a", 0..6000);
    reg.timing_batch("cache1", 0, "cache1/pad", &a, &[])
        .unwrap();
    // Half known, half new: 9000 distinct items, within the limit, so
    // nothing may be evicted.
    let mut mixed = a[..3000].to_vec();
    mixed.extend(many("b", 0..3000));
    reg.timing_batch("cache1", 1, "cache1/pad", &mixed, &[])
        .unwrap();
    let mut all = a.clone();
    all.extend(many("b", 0..3000));
    assert_eq!(cached(&reg, "cache1", "cache1/pad", &all), 9000);
}

#[test]
fn runtime_timing_cache_never_exceeds_its_limit() {
    let reg = Registry::new();
    reg.register(native::<Cache2>()).unwrap();
    let items = many("i", 0..10_050);
    let out = reg
        .timing_batch("cache2", 0, "cache2/pad", &items, &[])
        .unwrap();
    assert!(!out.stale);
    let held = cached(&reg, "cache2", "cache2/pad", &items);
    assert_eq!(held, 10_000);
}

#[test]
fn runtime_status_reports_the_duration_of_the_last_call() {
    let registry = Registry::new();
    registry.register(native::<Good>()).unwrap();
    assert_eq!(registry.status("good").unwrap().last_call, None);

    registry.plan("good", 0, &ctx()).unwrap();
    assert!(registry.status("good").unwrap().last_call.is_some());
    assert!(registry.list()[0].last_call.is_some());
}
