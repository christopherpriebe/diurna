//! The scheduler (`scheduler_*`): dirty marking and debounce, with an
//! injected clock (plain millisecond numbers).

mod common;

use common::{batch_of, d, ids};
use diurna_host::{
    Batch, Change, RecomputeResult, Scheduler, DEFAULT_DEBOUNCE_MS, DEFAULT_MAX_WAIT_MS,
    MAX_FEEDBACK_HOPS, RETRY_BASE_MS, RETRY_CAP_MS,
};
use diurna_sdk::prelude::*;

/// Reads `gym/workout`.
fn gym() -> Info {
    Info::new("gym", "Gym", "0.1.0")
        .item_type(ItemType::new("workout", "Workout", "#2f9e44"))
        .hooks([Hook::Plan, Hook::Summarize])
        .history(["gym/workout"], 7, 7)
}

/// Reads `core/event`.
fn diary() -> Info {
    Info::new("diary", "Diary", "0.1.0")
        .hooks([Hook::Plan, Hook::Summarize])
        .history(["core/event"], 7, 7)
}

/// Reads nothing, but extends everything (extensions do not make a plugin
/// plan-dirty).
fn commute() -> Info {
    Info::new("commute", "Commute", "0.1.0")
        .hooks([Hook::Timing])
        .extension(ExtensionDef::new("drive").applies_to(["*"]))
}

/// Reads nothing, extends nothing and provides no hook.
fn plain() -> Info {
    Info::new("plain", "Plain", "0.1.0")
}

/// Reads nothing but has rules.
fn checker() -> Info {
    checker_of("plain")
}

/// A plugin `id` that reads nothing and has rules.
fn checker_of(id: &str) -> Info {
    Info::new(id, id, "0.1.0").hooks([Hook::Check])
}

/// Plugins in registration order: gym, diary, commute, plain; none of them
/// a checker, so only history and extensions decide.
fn without_rules() -> Scheduler {
    let mut s = Scheduler::default();
    for info in [gym(), diary(), commute(), plain()] {
        s.register(&info);
    }
    s
}

#[test]
fn scheduler_default_debounce_is_150_ms() {
    assert_eq!(DEFAULT_DEBOUNCE_MS, 150);
    assert_eq!(Scheduler::default().debounce_ms(), 150);
}

#[test]
fn scheduler_nothing_is_due_without_changes() {
    let mut s = without_rules();
    assert!(!s.is_dirty());
    assert_eq!(s.next_due_ms(), None);
    assert!(s.due(1_000_000).is_none());
}

#[test]
fn scheduler_history_types_mark_plan_dirty_and_extensions_do_not() {
    let mut s = without_rules();
    s.on_change(&Change::item(["gym/workout"]), 1_000);
    let batch = s.due(1_150).unwrap();
    // Only gym reads the type; commute has extensions, which timing covers.
    assert_eq!(batch.plan, ids(&["gym"]));
    assert!(batch.check.is_empty());

    s.on_change(&Change::item(["core/event"]), 2_000);
    assert_eq!(s.due(2_150).unwrap().plan, ids(&["diary"]));

    // A type nobody asked for dirties no plan; only the occupancy, which commute's
    // extension on everything makes depend on any item.
    s.on_change(&Change::item(["other/thing"]), 3_000);
    let batch = s.due(3_150).unwrap();
    assert!(batch.plan.is_empty() && batch.summarize.is_empty() && batch.check.is_empty());
    assert!(batch.occupancy);

    // Several types: union.
    s.on_change(&Change::item(["gym/workout", "core/event"]), 4_000);
    assert_eq!(s.due(4_150).unwrap().plan, ids(&["gym", "diary"]));
}

#[test]
fn scheduler_only_checkers_check() {
    let mut s = Scheduler::default();
    for info in [gym(), diary(), commute(), plain(), checker_of("rules")] {
        s.register(&info);
    }
    s.on_change(&Change::item(["unrelated/type"]), 0);
    let batch = s.due(150).unwrap();
    assert!(batch.plan.is_empty() && batch.summarize.is_empty());
    assert_eq!(batch.check, ids(&["rules"]), "only the plugin with `Check`");

    // Only planners plan and only stats providers summarize.
    let mut s = Scheduler::default();
    let planner = Info::new("planner", "Planner", "1")
        .hooks([Hook::Plan])
        .history(["a/b"], 1, 1);
    let stats = Info::new("stats", "Stats", "1")
        .hooks([Hook::Summarize])
        .history(["a/b"], 1, 1);
    let silent = Info::new("silent", "Silent", "1").history(["a/b"], 1, 1);
    for info in [&planner, &stats, &silent] {
        s.register(info);
    }
    s.mark_all(0);
    let batch = s.due(150).unwrap();
    assert_eq!(batch.plan, ids(&["planner"]));
    assert_eq!(batch.summarize, ids(&["stats"]));
    assert!(batch.check.is_empty());
    s.on_change(&Change::item(["a/b"]), 1_000);
    let batch = s.due(1_150).unwrap();
    assert_eq!(
        (batch.plan, batch.summarize),
        (ids(&["planner"]), ids(&["stats"]))
    );
}

#[test]
fn scheduler_checkers_are_checked_on_every_item_change() {
    let mut s = Scheduler::default();
    s.register(&gym());
    s.register(&checker());
    s.on_change(&Change::item(["gym/workout"]), 0);
    let batch = s.due(150).unwrap();
    assert_eq!(batch.plan, ids(&["gym"]));
    assert_eq!(batch.check, ids(&["plain"]));
}

#[test]
fn scheduler_settings_change_marks_only_that_plugin() {
    let mut s = without_rules();
    s.on_change(&Change::settings("diary"), 500);
    let batch = s.due(650).unwrap();
    assert_eq!(batch.plan, ids(&["diary"]));
    assert_eq!(batch.summarize, ids(&["diary"]));
    assert!(batch.check.is_empty());

    // As a checker it is checked too, and only for the hooks it declares.
    let mut s = Scheduler::default();
    s.register(&gym());
    s.register(&checker());
    s.on_change(&Change::settings("plain"), 0);
    let batch = s.due(150).unwrap();
    assert!(batch.plan.is_empty() && batch.summarize.is_empty());
    assert_eq!(batch.check, ids(&["plain"]));
}

#[test]
fn scheduler_settings_change_of_unknown_plugin_is_ignored() {
    let mut s = without_rules();
    s.on_change(&Change::settings("nobody"), 0);
    assert!(!s.is_dirty());
    assert!(s.due(1_000).is_none());
    assert_eq!(s.next_due_ms(), None);
}

#[test]
fn scheduler_visible_window_marks_checkers_and_stats_providers_only() {
    let mut s = Scheduler::default();
    s.register(&gym());
    s.register(&plain());
    s.register(&checker_of("rules"));
    s.on_visible_window(d(12), d(18), 100);
    assert_eq!(s.visible_window(), Some((d(12), d(18))));
    let batch = s.due(250).unwrap();
    assert!(batch.plan.is_empty(), "plans do not depend on the window");
    assert_eq!(batch.summarize, ids(&["gym"]), "the view moved");
    assert_eq!(batch.check, ids(&["rules"]));

    // The same window again is not a change.
    s.on_visible_window(d(12), d(18), 1_000);
    assert!(!s.is_dirty());
    assert!(s.due(2_000).is_none());

    // A different one is.
    s.on_visible_window(d(19), d(25), 3_000);
    assert_eq!(s.due(3_150).unwrap().summarize, ids(&["gym"]));
}

#[test]
fn scheduler_debounce_waits_for_the_quiet_period() {
    let mut s = without_rules();
    s.on_change(&Change::item(["gym/workout"]), 1_000);
    assert_eq!(s.next_due_ms(), Some(1_150));
    assert!(s.due(1_000).is_none());
    assert!(s.due(1_149).is_none());
    // Asking does not consume anything.
    assert!(s.is_dirty());
    assert!(s.due(1_150).is_some());
    assert!(s.due(1_151).is_none(), "a batch is handed out once");
    assert!(!s.is_dirty());
}

#[test]
fn scheduler_changes_within_the_window_coalesce() {
    let mut s = without_rules();
    s.on_change(&Change::item(["gym/workout"]), 1_000);
    s.on_change(&Change::item(["core/event"]), 1_100);
    s.on_change(&Change::item(["gym/workout"]), 1_240);
    // 150 ms after the first change, but not after the last.
    assert!(s.due(1_150).is_none());
    assert!(s.due(1_389).is_none());
    assert_eq!(s.next_due_ms(), Some(1_390));
    let batch = s.due(1_390).unwrap();
    assert_eq!(batch.plan, ids(&["gym", "diary"]));
    assert!(s.due(5_000).is_none());
}

#[test]
fn scheduler_repeated_change_to_dirty_plugins_restarts_the_quiet_period() {
    let mut s = Scheduler::default();
    s.register(&gym());
    s.on_change(&Change::item(["gym/workout"]), 0);
    s.on_change(&Change::item(["gym/workout"]), 100);
    assert!(s.due(200).is_none());
    assert!(s.due(250).is_some());
}

#[test]
fn scheduler_irrelevant_change_does_not_restart_the_quiet_period() {
    let mut s = Scheduler::default();
    s.register(&plain());
    s.register(&gym());
    s.on_change(&Change::item(["gym/workout"]), 0);
    // Touches no plugin at all.
    s.on_change(&Change::item(["other/thing"]), 100);
    s.on_change(&Change::settings("nobody"), 120);
    assert!(s.due(150).is_some());
}

#[test]
fn scheduler_configurable_debounce() {
    let mut s = Scheduler::new(40);
    s.register(&gym());
    s.on_change(&Change::item(["gym/workout"]), 10);
    assert!(s.due(49).is_none());
    assert!(s.due(50).is_some());

    let mut s = Scheduler::new(0);
    s.register(&gym());
    s.on_change(&Change::item(["gym/workout"]), 10);
    assert!(s.due(10).is_some());
}

#[test]
fn scheduler_clock_going_backwards_does_not_panic() {
    let mut s = Scheduler::default();
    s.register(&gym());
    s.on_change(&Change::item(["gym/workout"]), u64::MAX);
    assert!(s.due(0).is_none());
    assert!(s.due(u64::MAX).is_some());
}

#[test]
fn scheduler_mark_all_dirties_every_plugin() {
    let mut s = without_rules();
    s.mark_all(0);
    let batch = s.due(150).unwrap();
    assert_eq!(batch.plan, ids(&["gym", "diary"]));
    assert_eq!(batch.summarize, ids(&["gym", "diary"]));
    assert!(batch.check.is_empty());

    let mut empty = Scheduler::default();
    empty.mark_all(0);
    assert!(!empty.is_dirty());
}

#[test]
fn scheduler_unregistered_plugins_leave_the_batch() {
    let mut s = Scheduler::default();
    s.register(&gym());
    s.register(&diary());
    s.register(&checker());
    s.on_change(&Change::item(["gym/workout"]), 0);
    s.unregister("gym");
    let batch = s.due(150).unwrap();
    assert!(batch.plan.is_empty(), "gym is gone");
    assert_eq!(batch.check, ids(&["plain"]));

    s.on_change(&Change::item(["core/event"]), 1_000);
    s.unregister("diary");
    s.unregister("plain");
    assert!(s.due(2_000).is_none());
    assert_eq!(s.next_due_ms(), None);
}

#[test]
fn scheduler_registering_again_replaces_the_profile_in_place() {
    let mut s = Scheduler::default();
    s.register(&gym());
    s.register(&diary());
    let changed = Info::new("gym", "Gym", "0.2.0")
        .hooks([Hook::Plan])
        .history(["core/event"], 1, 1);
    s.register(&changed);
    s.on_change(&Change::item(["gym/workout"]), 0);
    assert!(s.due(150).is_none(), "gym no longer reads its own type");
    s.on_change(&Change::item(["core/event"]), 1_000);
    assert_eq!(s.due(1_150).unwrap().plan, ids(&["gym", "diary"]));
}

#[test]
fn scheduler_batch_is_empty_when_nothing_is_in_it() {
    assert!(Batch::default().is_empty());
    assert!(!batch_of(&["a"], &[]).is_empty());
}

#[test]
fn scheduler_max_wait_caps_a_long_burst() {
    let mut s = Scheduler::default();
    s.register(&gym());
    assert_eq!(DEFAULT_MAX_WAIT_MS, 1_000);
    // A change every 100 ms never goes quiet for 150 ms.
    for i in 0..=10 {
        s.on_change(&Change::item(["gym/workout"]), i * 100);
        if i < 10 {
            assert!(s.due(i * 100 + 99).is_none());
        }
    }
    // The burst started at 0; the cap is 1000, the quiet end would be 1150.
    assert_eq!(s.next_due_ms(), Some(1_000));
    assert!(s.due(999).is_none());
    assert!(s.due(1_000).is_some());

    // The next burst gets a fresh cap.
    s.on_change(&Change::item(["gym/workout"]), 5_000);
    assert_eq!(s.next_due_ms(), Some(5_150));
}

#[test]
fn scheduler_max_wait_is_configurable() {
    let mut s = Scheduler::default().with_max_wait_ms(300);
    s.register(&gym());
    s.on_change(&Change::item(["gym/workout"]), 0);
    s.on_change(&Change::item(["gym/workout"]), 100);
    s.on_change(&Change::item(["gym/workout"]), 200);
    assert_eq!(s.next_due_ms(), Some(300));
    assert!(s.due(300).is_some());
}

#[test]
fn scheduler_requeue_puts_a_batch_back_and_backs_off() {
    let mut s = without_rules();
    s.on_change(&Change::item(["gym/workout"]), 0);
    let batch = s.due(150).unwrap();
    assert!(!s.is_dirty());

    // The first failure waits RETRY_BASE_MS (500), longer than the debounce.
    s.requeue(&batch, 400);
    assert!(s.is_dirty());
    assert!(s.due(899).is_none());
    assert_eq!(s.due(900).unwrap(), batch);

    // It merges with what is dirty already, and drops unknown plugins. This
    // is the second failure in a row: 1 s of backoff from 1_050.
    s.on_change(&Change::item(["core/event"]), 1_000);
    s.requeue(&batch_of(&["gym", "gone"], &["gone"]), 1_050);
    assert!(s.due(2_049).is_none());
    assert_eq!(s.due(2_050).unwrap().plan, ids(&["gym", "diary"]));

    // Nothing to put back: nothing starts.
    s.requeue(&Batch::default(), 2_000);
    assert!(!s.is_dirty());
}

fn standing_result(types: &[&str]) -> RecomputeResult {
    RecomputeResult {
        standing_types: ids(types),
        ..RecomputeResult::default()
    }
}

#[test]
fn scheduler_on_recomputed_marks_readers_of_changed_standing_types() {
    let mut s = without_rules();
    s.on_recomputed(&standing_result(&[]), 0);
    assert!(!s.is_dirty(), "no standing change, nothing to do");

    s.on_recomputed(&standing_result(&["core/event"]), 1_000);
    assert_eq!(s.next_due_ms(), Some(1_150));
    let batch = s.due(1_150).unwrap();
    assert_eq!(batch.plan, ids(&["diary"]));
    assert!(batch.check.is_empty());
}

#[test]
fn scheduler_on_recomputed_marks_unchecked_checkers_only() {
    let mut s = Scheduler::default();
    for info in [gym(), diary(), commute(), checker()] {
        s.register(&info);
    }
    let result = RecomputeResult {
        standing_types: ids(&["gym/workout"]),
        checked: ids(&["diary"]),
        ..RecomputeResult::default()
    };
    s.on_recomputed(&result, 0);
    let batch = s.due(150).unwrap();
    // Only gym reads the type; diary already judged the new proposals.
    assert_eq!(batch.plan, ids(&["gym"]));
    assert_eq!(batch.summarize, ids(&["gym"]));
    assert_eq!(batch.check, ids(&["plain"]));
}

#[test]
fn scheduler_feedback_stops_after_the_hop_limit_until_an_external_event() {
    assert_eq!(MAX_FEEDBACK_HOPS, 3);
    let mut s = without_rules();
    let result = standing_result(&["gym/workout"]);
    for hop in 0..MAX_FEEDBACK_HOPS {
        s.on_recomputed(&result, u64::from(hop) * 1_000);
        assert!(!s.feedback_limit_reached());
        assert!(s.due(u64::from(hop) * 1_000 + 150).is_some(), "hop {hop}");
    }
    // The fourth in a row marks nothing and says why.
    s.on_recomputed(&result, 10_000);
    assert!(s.feedback_limit_reached());
    assert!(!s.is_dirty());

    // A result without standing changes is not a hop.
    s.on_recomputed(&standing_result(&[]), 11_000);
    assert!(s.feedback_limit_reached());

    for external in 0..3 {
        let mut s = without_rules();
        for _ in 0..=MAX_FEEDBACK_HOPS {
            s.on_recomputed(&result, 0);
            s.due(1_000);
        }
        assert!(s.feedback_limit_reached());
        match external {
            0 => s.on_change(&Change::item(["other/thing"]), 20_000),
            1 => s.mark_all(20_000),
            _ => s.requeue(&Batch::default(), 20_000),
        }
        assert!(!s.feedback_limit_reached(), "external event {external}");
        s.due(30_000);
        s.on_recomputed(&result, 31_000);
        assert!(s.is_dirty(), "feedback works again after event {external}");
    }
}

#[test]
fn scheduler_visible_window_does_not_restart_the_feedback_count() {
    let mut s = without_rules();
    let result = standing_result(&["gym/workout"]);
    for _ in 0..=MAX_FEEDBACK_HOPS {
        s.on_recomputed(&result, 0);
        s.due(1_000);
    }
    assert!(s.feedback_limit_reached());

    // A new window gives the planners no new input: the limit stands.
    s.on_visible_window(d(1), d(7), 20_000);
    assert!(s.feedback_limit_reached());
    s.due(30_000);
    s.on_recomputed(&result, 31_000);
    assert!(!s.is_dirty());
}

#[test]
fn scheduler_settings_change_of_extension_plugin_marks_checkers() {
    // commute() has an extension on everything and only the `Timing` hook:
    // its settings are inputs of the occupied time of every item.
    let mut s = Scheduler::default();
    for info in [gym(), diary(), commute(), checker_of("rules"), plain()] {
        s.register(&info);
    }
    s.on_change(&Change::settings("commute"), 0);
    let batch = s.due(150).unwrap();
    assert_eq!(
        batch.plan,
        ids(&["gym", "diary"]),
        "every reader of every type"
    );
    assert_eq!(batch.summarize, ids(&["gym", "diary"]));
    assert_eq!(batch.check, ids(&["rules"]), "every checker");

    // An extension on one type reaches only the readers of that type.
    let mut s = Scheduler::default();
    let on_workouts = Info::new("pad", "Pad", "1")
        .hooks([Hook::Timing])
        .extension(ExtensionDef::new("pad").applies_to(["gym/workout"]));
    for info in [gym(), diary(), on_workouts, checker_of("rules")] {
        s.register(&info);
    }
    s.on_change(&Change::settings("pad"), 0);
    let batch = s.due(150).unwrap();
    assert_eq!(batch.plan, ids(&["gym"]));
    assert_eq!(batch.check, ids(&["rules"]));

    // A plugin without extensions marks only itself, as before.
    s.on_change(&Change::settings("diary"), 1_000);
    let batch = s.due(1_150).unwrap();
    assert_eq!(batch.plan, ids(&["diary"]));
    assert!(batch.check.is_empty());
}

#[test]
fn scheduler_occupancy_is_asked_for_without_a_checker() {
    // No plugin declares `Check`, yet mark_all and the settings of an
    // extension plugin need the window pass for the occupancy.
    let mut s = Scheduler::default();
    for info in [commute(), plain()] {
        s.register(&info);
    }
    s.mark_all(0);
    let batch = s.due(150).unwrap();
    assert!(batch.occupancy);
    assert!(batch.check.is_empty() && batch.plan.is_empty());

    s.on_change(&Change::settings("commute"), 1_000);
    let batch = s.due(1_150).unwrap();
    assert!(batch.occupancy, "settings of an extension plugin");
    assert!(!batch.is_empty());

    // A plugin without extensions changes no occupied time.
    s.on_change(&Change::settings("plain"), 2_000);
    assert!(s.due(2_150).is_none());

    // A requeued batch keeps the request (after the 500 ms of backoff).
    s.requeue(
        &Batch {
            occupancy: true,
            ..Batch::default()
        },
        3_000,
    );
    assert!(s.due(3_499).is_none());
    assert!(s.due(3_500).unwrap().occupancy);
}

#[test]
fn scheduler_item_and_window_changes_ask_for_occupancy_without_a_checker() {
    // `commute` extends everything and nobody checks: the occupied time still has to be
    // recomputed when items change or the window moves.
    let mut s = Scheduler::default();
    s.register(&commute());
    s.on_change(&Change::item(["core/event"]), 0);
    let batch = s.due(150).unwrap();
    assert!(batch.occupancy && batch.check.is_empty());

    s.on_visible_window(d(12), d(18), 1_000);
    assert!(s.due(1_150).unwrap().occupancy);
    // The same window again changes nothing.
    s.on_visible_window(d(12), d(18), 2_000);
    assert!(s.due(2_150).is_none());

    // Standing proposals that changed (ghost overhead shows in the occupancy).
    let result = RecomputeResult {
        standing_types: vec!["core-sleep/night".into()],
        ..RecomputeResult::default()
    };
    s.on_recomputed(&result, 3_000);
    assert!(s.due(3_150).unwrap().occupancy);
}

#[test]
fn scheduler_occupancy_is_not_asked_for_when_nothing_extends() {
    let mut s = Scheduler::default();
    s.register(&plain());
    s.on_change(&Change::item(["core/event"]), 0);
    assert!(s.due(150).is_none());
    s.on_visible_window(d(12), d(18), 1_000);
    assert!(s.due(1_150).is_none());
}

// Retry backoff after a failed recompute.

/// A scheduler with `gym` dirty from a change at 0 and its batch handed out.
fn with_a_failed_batch() -> (Scheduler, Batch) {
    let mut s = without_rules();
    s.on_change(&Change::item(["gym/workout"]), 0);
    let batch = s.due(150).unwrap();
    (s, batch)
}

#[test]
fn scheduler_retry_constants_are_half_a_second_and_a_minute() {
    assert_eq!(RETRY_BASE_MS, 500);
    assert_eq!(RETRY_CAP_MS, 60_000);
}

#[test]
fn scheduler_requeue_backoff_doubles_per_consecutive_failure() {
    let (mut s, batch) = with_a_failed_batch();
    assert_eq!(s.consecutive_failures(), 0);
    let mut now = 1_000;
    for (failures, delay) in [(1, 500), (2, 1_000), (3, 2_000), (4, 4_000), (5, 8_000)] {
        s.requeue(&batch, now);
        assert_eq!(s.consecutive_failures(), failures);
        assert_eq!(s.next_due_ms(), Some(now + delay), "failure {failures}");
        assert_eq!(s.due(now + delay).unwrap(), batch);
        now += delay + 10;
    }
}

#[test]
fn scheduler_requeue_backoff_stops_doubling_at_the_cap() {
    let (mut s, batch) = with_a_failed_batch();
    let mut now = 0;
    for failure in 1..=20_u32 {
        s.requeue(&batch, now);
        let delay = (RETRY_BASE_MS << (failure - 1).min(20)).min(RETRY_CAP_MS);
        match failure {
            7 => assert_eq!(delay, 32_000),
            8 => assert_eq!(delay, 60_000),
            _ => {}
        }
        assert_eq!(s.next_due_ms(), Some(now + delay), "failure {failure}");
        s.due(now + delay);
        now += delay;
    }
    // 500 * 2^6 = 32 s, 2^7 = 64 s: from the 8th failure on, the cap.
    s.requeue(&batch, 1_000_000);
    assert_eq!(s.next_due_ms(), Some(1_000_000 + RETRY_CAP_MS));
}

#[test]
fn scheduler_requeue_backoff_never_overflows() {
    let (mut s, batch) = with_a_failed_batch();
    for _ in 0..200 {
        s.requeue(&batch, 1_000);
    }
    assert_eq!(s.consecutive_failures(), 200);
    assert_eq!(s.next_due_ms(), Some(1_000 + RETRY_CAP_MS));

    // Near the end of time the sum saturates instead of overflowing.
    s.requeue(&batch, u64::MAX - 10);
    assert_eq!(s.next_due_ms(), Some(u64::MAX));
}

#[test]
fn scheduler_requeue_counts_a_failure_even_for_an_empty_batch() {
    let mut s = without_rules();
    s.requeue(&Batch::default(), 0);
    s.requeue(&Batch::default(), 10);
    assert_eq!(s.consecutive_failures(), 2);
    assert!(!s.is_dirty());
    assert_eq!(s.next_due_ms(), None);

    // The backoff is remembered for what comes next: the third delay is 2 s.
    s.on_change(&Change::item(["gym/workout"]), 20);
    s.requeue(&batch_of(&["gym"], &[]), 100);
    assert_eq!(s.consecutive_failures(), 3);
    assert_eq!(s.next_due_ms(), Some(100 + 2_000));
}

#[test]
fn scheduler_due_waits_for_the_retry_time_exactly() {
    let (mut s, batch) = with_a_failed_batch();
    s.requeue(&batch, 10_000);
    assert!(s.due(10_000).is_none());
    assert!(s.due(10_499).is_none());
    assert!(s.is_dirty(), "a refused due() keeps the batch");
    assert_eq!(s.due(10_500).unwrap(), batch);
}

#[test]
fn scheduler_retry_waits_when_the_debounce_is_longer_than_the_backoff() {
    let mut s = Scheduler::new(2_000).with_max_wait_ms(10_000);
    s.register(&gym());
    s.on_change(&Change::item(["gym/workout"]), 0);
    let batch = s.due(2_000).unwrap();
    s.requeue(&batch, 5_000);
    // max(quiet end 7_000, retry 5_500): the debounce still restarts.
    assert_eq!(s.next_due_ms(), Some(7_000));
    assert!(s.due(6_999).is_none());
    assert_eq!(s.due(7_000).unwrap(), batch);
}

#[test]
fn scheduler_success_resets_the_backoff() {
    let (mut s, batch) = with_a_failed_batch();
    s.requeue(&batch, 1_000);
    s.requeue(&batch, 2_000);
    s.requeue(&batch, 4_000);
    assert_eq!(s.consecutive_failures(), 3);
    assert_eq!(s.next_due_ms(), Some(6_000));
    assert!(s.due(6_000).is_some());

    // A successful result with nothing to feed back ends it.
    s.on_recomputed(&RecomputeResult::default(), 6_100);
    assert_eq!(s.consecutive_failures(), 0);

    // The next change is due after the normal debounce...
    s.on_change(&Change::item(["gym/workout"]), 7_000);
    assert_eq!(s.next_due_ms(), Some(7_150));
    let batch = s.due(7_150).unwrap();

    // ...and the next failure starts again at 500 ms.
    s.requeue(&batch, 8_000);
    assert_eq!(s.consecutive_failures(), 1);
    assert_eq!(s.next_due_ms(), Some(8_500));
}

#[test]
fn scheduler_success_forgets_the_retry_time() {
    let (mut s, batch) = with_a_failed_batch();
    s.requeue(&batch, 1_000); // retry at 1_500
    s.on_recomputed(&RecomputeResult::default(), 1_100);
    s.on_change(&Change::item(["core/event"]), 1_200);
    assert_eq!(s.next_due_ms(), Some(1_350), "the normal debounce again");
}

#[test]
fn scheduler_success_with_feedback_ends_the_backoff_too() {
    let (mut s, batch) = with_a_failed_batch();
    s.requeue(&batch, 1_000);
    s.requeue(&batch, 2_000);
    assert!(s.due(4_000).is_some());
    s.on_recomputed(&standing_result(&["core/event"]), 4_100);
    assert_eq!(s.consecutive_failures(), 0);
    // The feedback round is due after the normal debounce, not a backoff.
    assert_eq!(s.next_due_ms(), Some(4_250));
    assert_eq!(s.due(4_250).unwrap().plan, ids(&["diary"]));
}

#[test]
fn scheduler_a_change_during_the_backoff_does_not_cut_it_short() {
    let (mut s, batch) = with_a_failed_batch();
    s.requeue(&batch, 1_000); // retry at 1_500
    s.on_change(&Change::item(["core/event"]), 1_100);
    // The user's change is quiet at 1_250, but the backoff runs to 1_500.
    assert_eq!(s.next_due_ms(), Some(1_500));
    assert!(s.due(1_250).is_none());
    assert!(s.due(1_499).is_none());
    let handed_out = s.due(1_500).unwrap();
    assert_eq!(handed_out.plan, ids(&["gym", "diary"]), "joined the batch");

    // The other events that mark things dirty wait too.
    s.requeue(&batch, 2_000); // 2nd failure: retry at 3_000
    s.mark_all(2_100);
    s.on_visible_window(d(1), d(7), 2_200);
    assert_eq!(s.next_due_ms(), Some(3_000));
    assert!(s.due(2_999).is_none());
    assert!(s.due(3_000).is_some());
}

#[test]
fn scheduler_max_wait_does_not_override_the_backoff() {
    // The 1 s cap against the 2 s third delay.
    let (mut s, batch) = with_a_failed_batch();
    assert_eq!(DEFAULT_MAX_WAIT_MS, 1_000);
    s.requeue(&batch, 0);
    s.requeue(&batch, 0);
    s.requeue(&batch, 0);
    assert_eq!(s.next_due_ms(), Some(2_000));
    assert!(s.due(1_000).is_none());
    assert!(s.due(1_999).is_none());
    assert!(s.due(2_000).is_some());

    // A tight cap changes nothing either.
    let mut s = Scheduler::default().with_max_wait_ms(100);
    s.register(&gym());
    s.requeue(&batch_of(&["gym"], &[]), 0);
    assert_eq!(s.next_due_ms(), Some(500));
    assert!(s.due(499).is_none());
    assert!(s.due(500).is_some());
}

#[test]
fn scheduler_backoff_survives_due_and_unregister() {
    let (mut s, batch) = with_a_failed_batch();
    s.requeue(&batch, 1_000);
    s.requeue(&batch, 1_100); // retry at 2_100
    assert_eq!(s.due(2_100).unwrap(), batch);
    assert_eq!(s.consecutive_failures(), 2, "due() does not clear it");

    // Nothing is dirty; a later change is still held back by the old retry
    // time only if it is later than the debounce, which it is not here.
    s.on_change(&Change::item(["gym/workout"]), 3_000);
    assert_eq!(s.next_due_ms(), Some(3_150));
    let batch = s.due(3_150).unwrap();

    // The next failure continues the count: the third, 2 s.
    s.requeue(&batch, 4_000);
    assert_eq!(s.next_due_ms(), Some(6_000));

    // Unregistering a plugin leaves it alone.
    s.unregister("gym");
    assert_eq!(s.consecutive_failures(), 3);
    s.on_change(&Change::item(["core/event"]), 4_100);
    assert_eq!(s.next_due_ms(), Some(6_000));
}
