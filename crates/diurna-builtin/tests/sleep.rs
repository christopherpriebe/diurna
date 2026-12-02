//! The sleep plugin on the real host (`sleep_*`): built-ins registered in a
//! registry, a real in-memory store, the scheduler and one `recompute`.
//!
//! Today is Monday 2026-10-12, 10:00; the visible window is that week.

#![cfg(feature = "host")]

use std::sync::Arc;

use diurna_builtin::register_builtins;
use diurna_host::{
    recompute, Change, LogBuffer, Moment, ProposalCache, RecomputeResult, Registry, Scheduler,
};
use diurna_sdk::prelude::*;
use diurna_store::{NewItem, Store};

const NIGHT: &str = "core-sleep/night";

fn d(day: u8) -> Date {
    Date::new(2026, 10, day).unwrap()
}

fn item(type_id: &str, title: &str, date: Date, start: i32, dur: i32) -> NewItem {
    NewItem::one_off(type_id, title, date, start, dur)
}

fn event(title: &str, date: Date, start: i32, dur: i32) -> NewItem {
    item("core/event", title, date, start, dur)
}

/// A real night, as the user would log or move it; `source` is the proposal
/// it was made from, if any.
fn night(date: Date, start: i32, dur: i32, source: Option<&str>) -> NewItem {
    NewItem {
        source: source.map(Into::into),
        ..item(NIGHT, "Sleep", date, start, dur)
    }
}

/// The built-ins on a real in-memory store, with the scheduler that decides
/// when `recompute` runs.
struct World {
    store: Store,
    registry: Registry,
    cache: ProposalCache,
    scheduler: Scheduler,
}

impl World {
    fn new() -> Self {
        let registry = Registry::new();
        register_builtins(&registry, Arc::new(LogBuffer::default())).unwrap();
        let mut scheduler = Scheduler::default();
        for status in registry.list() {
            scheduler.register(&registry.info(&status.id).unwrap());
        }
        scheduler.mark_all(0);
        World {
            store: Store::open_in_memory().unwrap(),
            registry,
            cache: ProposalCache::new(),
            scheduler,
        }
    }

    /// Stores `new` and returns its id.
    fn create(&mut self, new: &NewItem) -> String {
        self.store.create_item(new).unwrap()
    }

    /// Stores a night and tells the scheduler, as the app does after the
    /// user logs or moves one, at `at_ms`.
    fn create_night(&mut self, new: &NewItem, at_ms: u64) {
        self.create(new);
        self.scheduler.on_change(&Change::item([NIGHT]), at_ms);
    }

    fn run(&mut self, now_ms: u64) -> RecomputeResult {
        let batch = self.scheduler.due(now_ms).expect("a batch is due");
        let moment = Moment {
            today: d(12),
            now: 600,
            now_ms,
        };
        recompute(
            &self.store,
            &self.registry,
            &mut self.cache,
            &batch,
            moment,
            Some((d(12), d(18))),
        )
        .unwrap()
    }
}

fn sleep_warnings(r: &RecomputeResult) -> Vec<(&str, &str)> {
    r.warnings
        .iter()
        .filter(|w| w.plugin == "core-sleep")
        .map(|w| (w.item_id.as_str(), w.message.as_str()))
        .collect()
}

/// Whether the cache holds the standing proposal with this key.
fn has_proposal(r: &RecomputeResult, key: &str) -> bool {
    r.current.iter().any(|c| c.proposal.key == key)
}

#[test]
fn sleep_standing_nights_appear_in_the_cache() {
    let mut w = World::new();
    let r = w.run(150);

    // Last night (the 11th, still running this morning) through today + 14
    // days.
    assert_eq!(r.current.len(), 16);
    let first = &r.current[0];
    assert_eq!(first.plugin, "core-sleep");
    assert_eq!(first.proposal.key, "sleep:2026-10-11");
    assert_eq!(first.proposal.mode, Mode::Standing);
    assert_eq!(first.proposal.planned, Span::new(1380, 1860));
    assert_eq!(r.current[15].proposal.key, "sleep:2026-10-26");
    assert_eq!(r.standing_types, [NIGHT]);
    assert_eq!(
        r.stats
            .iter()
            .find(|s| s.plugin == "core-sleep")
            .map(|s| s.stats.clone()),
        Some(vec![Stat::new("Sleep, avg", "— / 8h")])
    );
}

#[test]
fn sleep_a_late_event_conflicts_in_the_same_recompute() {
    let mut w = World::new();
    // 23:00 to 00:30 on Monday, and 06:00 to 07:00 on Tuesday, which is
    // inside Monday night (ends 07:00 Tuesday).
    let late = w.create(&event("Party", d(12), 1380, 90));
    let early = w.create(&event("Run", d(13), 360, 60));
    let fine = w.create(&event("Lunch", d(13), 720, 60));

    // The nights are created by this very recompute, and judged by it.
    let r = w.run(150);
    assert!(r.standing_types.contains(&NIGHT.to_string()));
    let got = sleep_warnings(&r);
    assert!(got.contains(&(
        late.as_str(),
        "Cuts into planned sleep by 1h 30m, overhead included."
    )));
    assert!(got.contains(&(
        early.as_str(),
        "Cuts into planned sleep by 1h, overhead included."
    )));
    assert!(got.iter().all(|(id, _)| *id != fine));
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(r
        .warnings
        .iter()
        .all(|w| w.severity == Severity::Conflict && !w.stale));
}

#[test]
fn sleep_a_logged_night_replaces_its_proposal() {
    let mut w = World::new();
    w.run(150);

    // The user logs Monday night: a real night with the proposal as source.
    w.create_night(&night(d(12), 1380, 480, Some("sleep:2026-10-12")), 1_000);
    let r = w.run(1_150);

    assert_eq!(r.current.len(), 15);
    assert!(!has_proposal(&r, "sleep:2026-10-12"));
    assert_eq!(r.proposals.removed.len(), 1);
}

#[test]
fn sleep_a_moved_night_changes_the_conflict() {
    let mut w = World::new();
    let party = w.create(&event("Party", d(12), 1380, 90));
    assert_eq!(sleep_warnings(&w.run(150)).len(), 1);

    // The user moves Monday's night to start at 00:30 (1470), exactly when
    // the party ends, so nothing overlaps any more.
    w.create_night(&night(d(12), 1470, 480, Some("sleep:2026-10-12")), 1_000);
    let r = w.run(1_150);
    let got = sleep_warnings(&r);
    assert!(
        got.iter().all(|(id, _)| *id != party),
        "the moved night no longer overlaps the party: {got:?}"
    );
}

#[test]
fn sleep_settings_reach_the_planner() {
    let mut w = World::new();
    w.store
        .set_setting("core-sleep", "bedtime", &FieldValue::Time(22 * 60))
        .unwrap();
    w.scheduler.on_change(&Change::settings("core-sleep"), 0);
    let r = w.run(150);
    assert_eq!(r.current[1].proposal.planned, Span::new(1320, 1800));
}

#[test]
fn sleep_an_early_item_today_conflicts_with_last_night() {
    let mut w = World::new();
    // 06:00 today is inside Sunday's night, which ends at 07:00 today. The
    // night is a standing proposal of the same run.
    let run = w.create(&event("Run", d(12), 360, 60));
    let r = w.run(150);
    assert!(has_proposal(&r, "sleep:2026-10-11"));
    assert_eq!(
        sleep_warnings(&r),
        [(
            run.as_str(),
            "Cuts into planned sleep by 1h, overhead included."
        )]
    );
}

#[test]
fn sleep_a_user_night_with_an_overlapping_event_is_counted_once() {
    let mut w = World::new();
    // A night the user made themselves (no source), starting at 00:30 on the
    // 13th, so it is Monday's night; and an event in it, 02:00 to 02:25.
    // Both are new in this run.
    w.create(&night(d(13), 30, 480, None));
    let call = w.create(&event("Call", d(13), 120, 25));
    let r = w.run(150);

    // Monday's proposal is not made, the other fifteen are.
    assert_eq!(r.current.len(), 15);
    assert!(!has_proposal(&r, "sleep:2026-10-12"));
    assert!(has_proposal(&r, "sleep:2026-10-13"));
    // One warning, for 25 minutes: the real night is judged, not also a
    // proposal for the same night.
    assert_eq!(
        sleep_warnings(&r),
        [(
            call.as_str(),
            "Cuts into planned sleep by 25m, overhead included."
        )]
    );
}
