//! Occupancy in the recompute result (`occupancy_*`): per item of the visible
//! window, the `occupied` span and the attachments behind it, with a stale
//! flag when the extension fell back to its cache.
//!
//! `Tailer` attaches 20 minutes after every item. `Nights` plans a standing
//! night so that proposals show up in the occupancy too. Today is Monday
//! 2026-10-12.

mod common;

use std::sync::atomic::Ordering::SeqCst;

use common::{batch_of, d, moment, native, new_item, occupancy_of, recompute_all, visible_week};
use diurna_host::{item_id, recompute, Batch, OccupancyAttachment, ProposalCache, Registry};
use diurna_sdk::prelude::*;
use diurna_store::{ItemEdit, Store};

// `Tailer` never fails; `Fragile` (its own statics) is switched off by one test.
common::tail_plugin!(Tailer, "tailer", 20, TAIL_DOWN, TAIL_CALLS);
common::tail_plugin!(Fragile, "fragile", 20, FRAGILE_DOWN, FRAGILE_CALLS);
// A second one, so the tests that switch one off do not disturb each other when they run in parallel.
common::tail_plugin!(Mover, "mover", 20, MOVER_DOWN, MOVER_CALLS);

struct Nights;
impl Plugin for Nights {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("nights", "Nights", "0.1.0").item_type(ItemType::new("night", "Night", "#364fc7"))
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        Ok(vec![Proposal::new(
            "night",
            "nights/night",
            "Night",
            ctx.today,
            Span::new(1380, 1860),
            "bedtime",
        )
        .mode(Mode::Standing)])
    }
}

#[test]
fn occupancy_has_the_hull_and_the_attachments_of_every_visible_item() {
    let mut store = Store::open_in_memory().unwrap();
    let standup = store
        .create_item(&new_item("core/event", "Standup", d(13), 540, 60))
        .unwrap();
    let registry = Registry::new();
    registry.register(native::<Tailer>()).unwrap();
    let r = recompute_all(&store, &registry, &mut ProposalCache::new(), visible_week());

    assert_eq!(r.occupancy_window, visible_week());
    let o = occupancy_of(&r, &standup);
    assert_eq!(o.date, d(13));
    assert_eq!(
        o.planned,
        Span::new(540, 600),
        "the plan the attachments sit against"
    );
    assert_eq!(o.occupied, Span::new(540, 620));
    assert_eq!(
        o.attachments,
        [OccupancyAttachment {
            plugin: "tailer".into(),
            extension: "tailer/tail".into(),
            label: "tail".into(),
            span: Span::new(600, 620),
            stale: false,
        }]
    );
}

#[test]
fn occupancy_leaves_out_items_outside_the_window() {
    let mut store = Store::open_in_memory().unwrap();
    let inside = store
        .create_item(&new_item("core/event", "In", d(14), 540, 60))
        .unwrap();
    let outside = store
        .create_item(&new_item("core/event", "Out", d(20), 540, 60))
        .unwrap();
    let registry = Registry::new();
    registry.register(native::<Tailer>()).unwrap();
    let r = recompute_all(&store, &registry, &mut ProposalCache::new(), visible_week());

    let ids: Vec<&str> = r.occupancy.iter().map(|o| o.item_id.as_str()).collect();
    assert!(ids.contains(&inside.as_str()));
    assert!(!ids.contains(&outside.as_str()), "{ids:?}");
}

#[test]
fn occupancy_item_without_attachments_occupies_its_plan() {
    let mut store = Store::open_in_memory().unwrap();
    let id = store
        .create_item(&new_item("core/event", "Plain", d(13), 540, 60))
        .unwrap();
    let registry = Registry::new();
    registry.register(native::<Nights>()).unwrap();
    let r = recompute_all(&store, &registry, &mut ProposalCache::new(), visible_week());

    let o = occupancy_of(&r, &id);
    assert_eq!(o.occupied, Span::new(540, 600));
    assert!(o.attachments.is_empty());
}

#[test]
fn occupancy_covers_standing_proposals_of_this_run() {
    let store = Store::open_in_memory().unwrap();
    let registry = Registry::new();
    registry.register(native::<Nights>()).unwrap();
    registry.register(native::<Tailer>()).unwrap();
    let r = recompute_all(&store, &registry, &mut ProposalCache::new(), visible_week());

    // The proposal is new in this run, so the check pass was re-sliced; its
    // occupancy must still show the tail attached to the night.
    assert_eq!(r.standing_types, ["nights/night"]);
    let night = occupancy_of(&r, &item_id::proposal("nights", "night"));
    assert_eq!(night.planned, Span::new(1380, 1860));
    assert_eq!(night.occupied, Span::new(1380, 1880));
    assert_eq!(night.attachments.len(), 1);
    assert_eq!(night.attachments[0].plugin, "tailer");
}

#[test]
fn occupancy_marks_attachments_of_a_failing_extension_stale() {
    let mut store = Store::open_in_memory().unwrap();
    let id = store
        .create_item(&new_item("core/event", "Standup", d(13), 540, 60))
        .unwrap();
    let registry = Registry::new();
    registry.register(native::<Fragile>()).unwrap();
    let mut cache = ProposalCache::new();

    // First run caches the attachments; then the extension goes down.
    assert!(
        !occupancy_of(
            &recompute_all(&store, &registry, &mut cache, visible_week()),
            &id
        )
        .attachments[0]
            .stale
    );
    FRAGILE_DOWN.store(true, SeqCst);
    let r = recompute_all(&store, &registry, &mut cache, visible_week());
    FRAGILE_DOWN.store(false, SeqCst);

    let o = occupancy_of(&r, &id);
    assert_eq!(
        o.occupied,
        Span::new(540, 620),
        "the cache still reserves it"
    );
    assert_eq!(o.attachments.len(), 1);
    assert!(o.attachments[0].stale);
    assert_eq!(r.stale_timing.len(), 1);
}

#[test]
fn occupancy_stale_attachments_carry_the_plan_they_now_sit_against() {
    let mut store = Store::open_in_memory().unwrap();
    let id = store
        .create_item(&new_item("core/event", "Standup", d(13), 540, 60))
        .unwrap();
    let registry = Registry::new();
    registry.register(native::<Mover>()).unwrap();
    let mut cache = ProposalCache::new();
    let first = recompute_all(&store, &registry, &mut cache, visible_week());
    assert_eq!(occupancy_of(&first, &id).planned, Span::new(540, 600));

    // The item moves while the extension is down: the cache follows it (D24),
    // and the entry says so by carrying the new plan.
    store
        .update_item(
            &id,
            &ItemEdit {
                start_min: Some(660),
                ..ItemEdit::default()
            },
        )
        .unwrap();
    MOVER_DOWN.store(true, SeqCst);
    let r = recompute_all(&store, &registry, &mut cache, visible_week());
    MOVER_DOWN.store(false, SeqCst);

    let o = occupancy_of(&r, &id);
    assert_eq!(o.planned, Span::new(660, 720));
    assert_eq!(o.attachments[0].span, Span::new(720, 740));
    assert!(o.attachments[0].stale);
    assert_eq!(o.occupied, Span::new(660, 740));
}

#[test]
fn occupancy_is_empty_without_a_visible_window() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create_item(&new_item("core/event", "Standup", d(13), 540, 60))
        .unwrap();
    let registry = Registry::new();
    registry.register(native::<Tailer>()).unwrap();
    let r = recompute_all(&store, &registry, &mut ProposalCache::new(), None);

    assert!(r.occupancy.is_empty());
    assert_eq!(r.occupancy_window, None);
}

#[test]
fn occupancy_is_empty_when_nothing_is_checked() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create_item(&new_item("core/event", "Standup", d(13), 540, 60))
        .unwrap();
    let registry = Registry::new();
    registry.register(native::<Tailer>()).unwrap();
    // A plan-only batch: no check, so the window is not read, and the
    // frontend keeps the occupancy it has.
    let r = recompute(
        &store,
        &registry,
        &mut ProposalCache::new(),
        &batch_of(&["tailer"], &[]),
        moment(1_000),
        visible_week(),
    )
    .unwrap();
    assert!(r.occupancy.is_empty());
    assert_eq!(r.occupancy_window, None);
}

/// Attaches 20 minutes after every item, declares no `Check` (or any hook but
/// `Timing`).
struct TimingOnly;
impl Plugin for TimingOnly {
    const HOOKS: &'static [diurna_sdk::Hook] = &[diurna_sdk::Hook::Timing];

    fn describe() -> Info {
        Info::new("timing-only", "Timing only", "0.1.0")
            .extension(ExtensionDef::new("tail").applies_to(["*"]))
    }
    fn timing(_: &str, item: &Item, _: &[Field]) -> Vec<Attachment> {
        vec![Attachment::new(
            "tail",
            Span::new(item.planned.end, item.planned.end + 20),
        )]
    }
}

#[test]
fn occupancy_runs_without_a_checker_when_the_batch_asks_for_it() {
    let mut store = Store::open_in_memory().unwrap();
    let standup = store
        .create_item(&new_item("core/event", "Standup", d(13), 540, 60))
        .unwrap();
    let registry = Registry::new();
    registry.register(native::<TimingOnly>()).unwrap();
    let run = |batch: &Batch| {
        recompute(
            &store,
            &registry,
            &mut ProposalCache::new(),
            batch,
            moment(1_000),
            visible_week(),
        )
        .unwrap()
    };

    let asked = run(&Batch {
        occupancy: true,
        ..Batch::default()
    });
    assert!(asked.checked.is_empty(), "nothing to check");
    assert_eq!(asked.occupancy_window, visible_week());
    assert_eq!(occupancy_of(&asked, &standup).occupied, Span::new(540, 620));

    // Without the request (and without a checker) the window is not read.
    let not_asked = run(&Batch::default());
    assert_eq!(not_asked.occupancy_window, None);
    assert!(not_asked.occupancy.is_empty());
}

// A logged actual is busy time too (`occupied::occupied_with_actual`).

/// Plans one ghost block of an hour on Tuesday the 13th, in the first free
/// slot of the default day window (07:00 to 22:00) among the events.
struct Placer;
impl Plugin for Placer {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("placer", "Placer", "0.1.0")
            .item_type(ItemType::new("block", "Block", "#364fc7"))
            .history(["core/event"], 7, 7)
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let day = ctx.today.add_days(1).map_err(|e| e.to_string())?;
        let slot = ctx
            .free_slots_with([day], &SlotOptions::default())
            .into_iter()
            .find(|slot| slot.span.duration() >= 60);
        Ok(slot
            .map(|slot| {
                Proposal::new(
                    "block",
                    "placer/block",
                    "Block",
                    day,
                    Span::from_duration(slot.span.start, 60),
                    "first free hour",
                )
            })
            .into_iter()
            .collect())
    }
}

/// An event planned 07:00 to 08:00 on Tuesday the 13th, with `actual` logged
/// on it if given.
fn morning_event(actual: Option<Span>) -> (Store, String) {
    let mut store = Store::open_in_memory().unwrap();
    let id = store
        .create_item(&new_item("core/event", "Breakfast", d(13), 420, 60))
        .unwrap();
    if let Some(span) = actual {
        let mut store = store;
        store.set_actual(&id, d(13), span).unwrap();
        return (store, id);
    }
    (store, id)
}

#[test]
fn occupancy_covers_the_logged_actual_that_overlaps_the_plan() {
    let (store, id) = morning_event(Some(Span::new(450, 600)));
    let registry = Registry::new();
    registry.register(native::<Tailer>()).unwrap();
    let r = recompute_all(&store, &registry, &mut ProposalCache::new(), visible_week());

    let o = occupancy_of(&r, &id);
    assert_eq!(o.planned, Span::new(420, 480));
    assert_eq!(o.actual, Some(Span::new(450, 600)));
    // The plan and its tail (to 08:20), joined by what really happened (to 10:00).
    assert_eq!(o.occupied, Span::new(420, 600));
}

#[test]
fn occupancy_of_an_actual_apart_from_the_plan_is_the_actual() {
    let (store, id) = morning_event(Some(Span::new(840, 900)));
    let registry = Registry::new();
    registry.register(native::<Tailer>()).unwrap();
    let r = recompute_all(&store, &registry, &mut ProposalCache::new(), visible_week());

    // Done in the afternoon: the morning was never spent, and the tail (20 minutes after the plan) moved with it.
    let o = occupancy_of(&r, &id);
    assert_eq!(o.occupied, Span::new(840, 920));
    assert_eq!(o.attachments[0].span, Span::new(900, 920));
}

#[test]
fn occupancy_without_an_actual_is_as_before() {
    let (store, id) = morning_event(None);
    let registry = Registry::new();
    registry.register(native::<Tailer>()).unwrap();
    let r = recompute_all(&store, &registry, &mut ProposalCache::new(), visible_week());

    let o = occupancy_of(&r, &id);
    assert_eq!(o.actual, None);
    assert_eq!(o.occupied, Span::new(420, 500));
}

#[test]
fn occupancy_extensions_do_not_see_the_actual_in_occupied() {
    // `Spy` labels its attachment by whether it was shown anything beyond the
    // plan in `occupied`; the actual is added after the extensions have run.
    struct Spy;
    impl Plugin for Spy {
        const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

        fn describe() -> Info {
            Info::new("spy", "Spy", "0.1.0").extension(ExtensionDef::new("peek").applies_to(["*"]))
        }
        fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
            let label = if item.occupied == item.planned {
                "bare"
            } else {
                "saw the actual"
            };
            vec![Attachment::new(label, Span::new(0, 0))]
        }
    }
    let (store, id) = morning_event(Some(Span::new(450, 600)));
    let registry = Registry::new();
    registry.register(native::<Spy>()).unwrap();
    let r = recompute_all(&store, &registry, &mut ProposalCache::new(), visible_week());

    assert_eq!(occupancy_of(&r, &id).attachments[0].label, "bare");
}

#[test]
fn occupancy_planner_places_a_ghost_after_the_actual_not_after_the_plan() {
    let plan_of = |actual: Option<Span>| {
        let (store, _) = morning_event(actual);
        let registry = Registry::new();
        registry.register(native::<Placer>()).unwrap();
        let r = recompute_all(&store, &registry, &mut ProposalCache::new(), visible_week());
        r.proposals
            .added
            .iter()
            .find(|c| c.plugin == "placer")
            .map(|c| c.proposal.planned)
    };
    // 07:00 to 08:00 planned: the first free hour starts at 08:00 ...
    assert_eq!(plan_of(None), Some(Span::new(480, 540)));
    // ... but breakfast ran to 10:00, so it starts then.
    assert_eq!(
        plan_of(Some(Span::new(420, 600))),
        Some(Span::new(600, 660))
    );
}

#[test]
fn occupancy_forgetting_a_plugin_keeps_the_actual() {
    let (store, id) = morning_event(Some(Span::new(450, 600)));
    let registry = Registry::new();
    registry.register(native::<Tailer>()).unwrap();
    let r = recompute_all(&store, &registry, &mut ProposalCache::new(), visible_week());

    let mut o = occupancy_of(&r, &id).clone();
    o.without_attachments_of("tailer");
    assert_eq!(o.occupied, Span::new(420, 600));
}
