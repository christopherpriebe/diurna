//! The overhead plugin on the real host (`overhead_*`): built-ins registered
//! in a registry, a real in-memory store, the scheduler and one `recompute`.
//!
//! Today is Monday 2026-10-12, 10:00; the visible window is that week.

#![cfg(feature = "host")]

use std::sync::Arc;

use diurna_builtin::register_builtins;
use diurna_host::{
    recompute, LogBuffer, Moment, NativeRuntime, ProposalCache, RecomputeResult, Registry,
    Scheduler,
};
use diurna_sdk::prelude::*;
use diurna_store::{NewItem, Store};

fn d(day: u8) -> Date {
    Date::new(2026, 10, day).unwrap()
}

/// Reports the `occupied` span of every event as a warning of its own, so the
/// test can read what the host computed.
struct Probe;

impl Plugin for Probe {
    const HOOKS: &'static [Hook] = Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("probe", "Probe", "0.1.0")
    }
    fn check(ctx: &Context) -> Vec<Warning> {
        ctx.items
            .iter()
            .filter(|i| i.type_id == "core/event")
            .map(|i| {
                let o = i.occupied;
                Warning::item(&i.id, Severity::Info, format!("{}..{}", o.start, o.end))
            })
            .collect()
    }
}

struct World {
    store: Store,
    registry: Registry,
}

impl World {
    fn new() -> Self {
        let registry = Registry::new();
        let sink = Arc::new(LogBuffer::default());
        register_builtins(&registry, sink.clone()).unwrap();
        registry
            .register(NativeRuntime::<Probe>::new(sink).unwrap())
            .unwrap();
        World {
            store: Store::open_in_memory().unwrap(),
            registry,
        }
    }

    fn event(&mut self, title: &str, date: Date, start: i32, dur: i32) -> String {
        self.store
            .create_item(&NewItem::one_off("core/event", title, date, start, dur))
            .unwrap()
    }

    fn overhead(&mut self, id: &str, key: &str, segments: &[(&str, u32)]) {
        let value =
            FieldValue::Segments(segments.iter().map(|(l, m)| Segment::new(*l, *m)).collect());
        self.store
            .set_field(id, None, "core-overhead", key, Phase::Plan, &value)
            .unwrap();
    }

    fn run(&self) -> RecomputeResult {
        let mut scheduler = Scheduler::default();
        for status in self.registry.list() {
            scheduler.register(&self.registry.info(&status.id).unwrap());
        }
        scheduler.mark_all(0);
        let batch = scheduler.due(150).expect("a batch is due");
        recompute(
            &self.store,
            &self.registry,
            &mut ProposalCache::new(),
            &batch,
            Moment {
                today: d(12),
                now: 600,
                now_ms: 150,
            },
            Some((d(12), d(18))),
        )
        .unwrap()
    }
}

fn messages<'a>(r: &'a RecomputeResult, plugin: &str, id: &str) -> Vec<&'a str> {
    r.warnings
        .iter()
        .filter(|w| w.plugin == plugin && w.item_id == id)
        .map(|w| w.message.as_str())
        .collect()
}

#[test]
fn overhead_registered_with_the_other_built_ins() {
    let w = World::new();
    let info = w.registry.info("core-overhead").unwrap();
    assert_eq!(info.extensions[0].id, "core-overhead/steps");
}

#[test]
fn overhead_makes_occupied_the_hull_of_plan_and_segments() {
    let mut w = World::new();
    // Gym, 18:00 to 19:00, with the prototype's gym preset.
    let gym = w.event("Gym", d(12), 18 * 60, 60);
    w.overhead(&gym, "before", &[("Pack bag", 10), ("Commute", 20)]);
    w.overhead(&gym, "after", &[("Shower", 20), ("Commute", 20)]);
    let plain = w.event("Lunch", d(12), 12 * 60, 60);

    let r = w.run();
    // 17:30 to 19:40.
    assert_eq!(messages(&r, "probe", &gym), ["1050..1180"]);
    assert_eq!(messages(&r, "probe", &plain), ["720..780"]);
}

#[test]
fn overhead_counts_against_planned_sleep() {
    let mut w = World::new();
    // 22:30 to 22:50 does not touch the 23:00 night, but 20 minutes of
    // wrap-up after it, to 23:10, cuts 10 minutes into it.
    let dinner = w.event("Dinner", d(12), 22 * 60 + 30, 20);
    w.overhead(&dinner, "after", &[("Wrap up", 20)]);
    let clear = w.event("Reading", d(13), 12 * 60, 20);

    let r = w.run();
    assert_eq!(
        messages(&r, "core-sleep", &dinner),
        ["Cuts into planned sleep by 10m, overhead included."]
    );
    assert!(messages(&r, "core-sleep", &clear).is_empty());
}

#[test]
fn overhead_before_segments_of_an_early_item_reach_into_last_night() {
    let mut w = World::new();
    // 07:30 today; a 45 minute commute starts at 06:45, inside Sunday's night
    // (until 07:00).
    let meeting = w.event("Meeting", d(12), 7 * 60 + 30, 60);
    w.overhead(&meeting, "before", &[("Commute", 45)]);
    let r = w.run();
    assert_eq!(messages(&r, "probe", &meeting), ["405..510"]);
    assert_eq!(
        messages(&r, "core-sleep", &meeting),
        ["Cuts into planned sleep by 15m, overhead included."]
    );
}

#[test]
fn overhead_one_oversized_item_does_not_wipe_the_others() {
    let mut w = World::new();
    // Segments no form would accept (a stored value can be anything): the
    // plugin drops what would leave the host's window, and the batch of
    // timing calls is not rejected.
    let odd = w.event("Odd", d(12), 9 * 60, 60);
    w.overhead(&odd, "before", &[("Huge", u32::MAX), ("Fine", 15)]);
    w.overhead(
        &odd,
        "after",
        &[("Fine", 15), ("Huge", 100_000), ("Late", 5)],
    );
    let gym = w.event("Gym", d(12), 18 * 60, 60);
    w.overhead(&gym, "before", &[("Pack bag", 10), ("Commute", 20)]);
    w.overhead(&gym, "after", &[("Shower", 20), ("Commute", 20)]);

    let r = w.run();
    assert!(r.stale_timing.is_empty(), "{:?}", r.stale_timing);
    assert_eq!(messages(&r, "probe", &gym), ["1050..1180"]);
    // 08:45 to 10:15: the part that fits.
    assert_eq!(messages(&r, "probe", &odd), ["525..615"]);
}

#[test]
fn overhead_one_oversized_label_does_not_wipe_the_others() {
    let mut w = World::new();
    // A label over the host's string limit, with two-byte characters at the
    // cut point (4097 bytes), as `Store::set_field` stores it unchecked.
    let label = format!("a{}", "\u{e9}".repeat(2048));
    assert_eq!(label.len(), 4097);
    let odd = w.event("Odd", d(12), 9 * 60, 60);
    w.overhead(&odd, "before", &[(&label, 15)]);
    let gym = w.event("Gym", d(12), 18 * 60, 60);
    w.overhead(&gym, "before", &[("Pack bag", 10), ("Commute", 20)]);
    w.overhead(&gym, "after", &[("Shower", 20), ("Commute", 20)]);

    let r = w.run();
    assert!(r.stale_timing.is_empty(), "{:?}", r.stale_timing);
    assert_eq!(messages(&r, "probe", &gym), ["1050..1180"]);
    // 08:45 to 10:00: the segment is kept, with a shortened label.
    assert_eq!(messages(&r, "probe", &odd), ["525..600"]);
}
