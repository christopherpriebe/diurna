//! Ghost proposals in the recompute (`recompute_ghost_*`, D39): they are timed
//! for the occupancy of the visible window, with the overhead extensions
//! derive from the proposal's own fields, and kept out of every plan and check
//! context.
//!
//! `Runner` and `Backlog` plan ghost runs that their own extension (`prep`)
//! gives a warm-up and a cool-down. `Watcher`, `FlipWatcher` and `PlanSpy`
//! record what their contexts contain, `Flipper` switches a proposal between
//! ghost and standing. Today is Monday 2026-10-12.

mod common;

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;

use common::{d, native, new_item, occupancy_of, recompute_all, visible_week};
use diurna_host::{item_id, ProposalCache, RecomputeResult, Registry};
use diurna_sdk::prelude::*;
use diurna_store::{NewItem, Store};

/// The manifest of a plugin `id` with the type `run` (warm-up and cool-down
/// plan fields) and an extension of its own on it.
fn run_info(id: &str) -> Info {
    Info::new(id, id, "0.1.0")
        .item_type(
            ItemType::new("run", "Run", "#e8590c")
                .field_def(FieldDef::new("warmup", Kind::duration(), Phase::Plan))
                .field_def(FieldDef::new("cooldown", Kind::duration(), Phase::Plan)),
        )
        .extension(ExtensionDef::new("prep").applies_to([format!("{id}/run")]))
}

/// Warm-up before and cool-down after a run, from its own `warmup` and
/// `cooldown` plan fields (seconds) under the namespace of `plugin`.
fn prep(plugin: &str, item: &Item) -> Vec<Attachment> {
    let minutes = |key: &str| {
        item.data
            .iter()
            .filter(|d| d.plugin == plugin)
            .flat_map(|d| &d.plan)
            .find_map(|f| match (&f.value, f.key == key) {
                (FieldValue::Duration(s), true) => i32::try_from(s / 60).ok(),
                _ => None,
            })
    };
    let mut out = Vec::new();
    if let Some(m) = minutes("warmup") {
        out.push(Attachment::new(
            "Warm-up",
            Span::new(item.planned.start - m, item.planned.start),
        ));
    }
    if let Some(m) = minutes("cooldown") {
        out.push(Attachment::new(
            "Cool-down",
            Span::new(item.planned.end, item.planned.end + m),
        ));
    }
    out
}

/// A ghost run of `plugin` with the given warm-up and cool-down in minutes.
fn ghost_run(
    plugin: &str,
    key: &str,
    date: Date,
    planned: Span,
    warmup: u32,
    cooldown: u32,
) -> Proposal {
    Proposal::new(key, format!("{plugin}/run"), "Run", date, planned, "base")
        .field("warmup", FieldValue::Duration(warmup * 60))
        .field("cooldown", FieldValue::Duration(cooldown * 60))
}

/// Plans one ghost run, two days from today, and times it with an extension
/// of its own type that reads the fields the proposal sets.
struct Runner;
impl Plugin for Runner {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        run_info("runner")
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let day = ctx.today.add_days(2).map_err(|e| e.to_string())?;
        Ok(vec![ghost_run(
            "runner",
            "easy",
            day,
            Span::new(1080, 1140),
            15,
            10,
        )])
    }
    fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        prep("runner", item)
    }
}

/// Plans two ghost runs for the day before today, one whose cool-down runs
/// past midnight into it and one that stays within its day.
struct Backlog;
impl Plugin for Backlog {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        run_info("backlog")
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let yesterday = ctx.today.add_days(-1).map_err(|e| e.to_string())?;
        Ok(vec![
            ghost_run("backlog", "late", yesterday, Span::new(1380, 1430), 0, 60),
            ghost_run("backlog", "early", yesterday, Span::new(600, 660), 0, 10),
        ])
    }
    fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        prep("backlog", item)
    }
}

/// Records the item ids of its `check` context into `$seen`.
macro_rules! watcher {
    ($name:ident, $id:literal, $seen:ident) => {
        static $seen: Mutex<Vec<String>> = Mutex::new(Vec::new());
        struct $name;
        impl Plugin for $name {
            const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

            fn describe() -> Info {
                Info::new($id, $id, "0.1.0")
            }
            fn check(ctx: &Context) -> Vec<Warning> {
                if let Ok(mut seen) = $seen.lock() {
                    *seen = ctx.items.iter().map(|i| i.id.clone()).collect();
                }
                Vec::new()
            }
        }
    };
}

watcher!(Watcher, "watcher", WATCHED);
watcher!(FlipWatcher, "flipwatcher", FLIP_WATCHED);

/// Records the item ids of its `plan` context; it reads the runs of
/// `runner`.
struct PlanSpy;
static PLANNED_WITH: Mutex<Option<Vec<String>>> = Mutex::new(None);
impl Plugin for PlanSpy {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("spy", "spy", "0.1.0").history(["runner/run"], 0, 7)
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        if let Ok(mut seen) = PLANNED_WITH.lock() {
            *seen = Some(ctx.items.iter().map(|i| i.id.clone()).collect());
        }
        Ok(Vec::new())
    }
}

/// Plans the proposal `k` as a standing one when [`FLIP_STANDING`] is set,
/// else as a ghost.
struct Flipper;
static FLIP_STANDING: AtomicBool = AtomicBool::new(false);
impl Plugin for Flipper {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("flipper", "flipper", "0.1.0")
            .item_type(ItemType::new("thing", "Thing", "#364fc7"))
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let mode = if FLIP_STANDING.load(SeqCst) {
            Mode::Standing
        } else {
            Mode::Ghost
        };
        let day = ctx.today.add_days(1).map_err(|e| e.to_string())?;
        Ok(vec![Proposal::new(
            "k",
            "flipper/thing",
            "Thing",
            day,
            Span::new(600, 660),
            "why",
        )
        .mode(mode)])
    }
}

fn has(r: &RecomputeResult, id: &str) -> bool {
    r.occupancy.iter().any(|o| o.item_id == id)
}

#[test]
fn recompute_ghost_proposals_get_occupancy() {
    let store = Store::open_in_memory().unwrap();
    let registry = Registry::new();
    registry.register(native::<Runner>()).unwrap();
    let mut cache = ProposalCache::new();
    let r = recompute_all(&store, &registry, &mut cache, visible_week());

    // A ghost: not a standing proposal, so the run touched no standing type.
    assert!(r.standing_types.is_empty());
    assert_eq!(r.current.len(), 1);
    assert_eq!(r.current[0].proposal.mode, Mode::Ghost);
    let o = occupancy_of(&r, &item_id::proposal("runner", "easy"));
    assert_eq!(o.date, d(14));
    assert_eq!(o.planned, Span::new(1080, 1140));
    assert_eq!(o.occupied, Span::new(1065, 1150));
    let spans: Vec<_> = o
        .attachments
        .iter()
        .map(|a| (a.label.as_str(), a.span, a.stale))
        .collect();
    assert_eq!(
        spans,
        [
            ("Warm-up", Span::new(1065, 1080), false),
            ("Cool-down", Span::new(1140, 1150), false),
        ]
    );

    // A second run with the ghost already cached still reports it.
    let again = recompute_all(&store, &registry, &mut cache, visible_week());
    assert_eq!(
        occupancy_of(&again, &item_id::proposal("runner", "easy")),
        o
    );

    // Outside the window it is not reported.
    let narrow = recompute_all(&store, &registry, &mut cache, Some((d(12), d(13))));
    assert!(!has(&narrow, &item_id::proposal("runner", "easy")));
}

#[test]
fn recompute_ghost_proposals_stay_out_of_check_contexts() {
    let mut store = Store::open_in_memory().unwrap();
    let event = store
        .create_item(&new_item("core/event", "Standup", d(14), 540, 60))
        .unwrap();
    let registry = Registry::new();
    registry.register(native::<Runner>()).unwrap();
    registry.register(native::<Watcher>()).unwrap();
    let mut cache = ProposalCache::new();
    // The first run's check pass is rebuilt with the new ghost, the second's
    // comes from the plan pass with the ghost from the cache.
    for _ in 0..2 {
        let r = recompute_all(&store, &registry, &mut cache, visible_week());
        assert!(has(&r, &item_id::proposal("runner", "easy")));
        assert_eq!(*WATCHED.lock().unwrap(), std::slice::from_ref(&event));
    }
}

#[test]
fn recompute_ghost_proposals_stay_out_of_plan_contexts() {
    let store = Store::open_in_memory().unwrap();
    let registry = Registry::new();
    registry.register(native::<Runner>()).unwrap();
    registry.register(native::<PlanSpy>()).unwrap();
    let mut cache = ProposalCache::new();
    for round in 0..2 {
        let r = recompute_all(&store, &registry, &mut cache, visible_week());
        // The ghost is in the pass (it is in the occupancy) but a planner
        // reading its type does not see it.
        assert!(
            has(&r, &item_id::proposal("runner", "easy")),
            "round {round}"
        );
        assert_eq!(
            *PLANNED_WITH.lock().unwrap(),
            Some(Vec::new()),
            "round {round}"
        );
    }
}

#[test]
fn recompute_ghost_proposals_flipping_mode_follow_the_new_mode() {
    let store = Store::open_in_memory().unwrap();
    let registry = Registry::new();
    registry.register(native::<Flipper>()).unwrap();
    registry.register(native::<FlipWatcher>()).unwrap();
    let mut cache = ProposalCache::new();
    let id = item_id::proposal("flipper", "k");
    let seen = || FLIP_WATCHED.lock().unwrap().clone();

    // Ghost: timed for the occupancy, not in the check context.
    FLIP_STANDING.store(false, SeqCst);
    let r = recompute_all(&store, &registry, &mut cache, visible_week());
    assert!(has(&r, &id));
    assert!(seen().is_empty());

    // Standing: the same key and plan, now in the check context.
    FLIP_STANDING.store(true, SeqCst);
    let r = recompute_all(&store, &registry, &mut cache, visible_week());
    assert!(has(&r, &id));
    assert_eq!(seen(), std::slice::from_ref(&id));

    // And back to a ghost: out of it again.
    FLIP_STANDING.store(false, SeqCst);
    let r = recompute_all(&store, &registry, &mut cache, visible_week());
    assert!(has(&r, &id));
    assert!(seen().is_empty());
}

#[test]
fn recompute_ghost_proposals_of_the_day_before_count_if_they_run_into_the_window() {
    let store = Store::open_in_memory().unwrap();
    let registry = Registry::new();
    registry.register(native::<Backlog>()).unwrap();
    let mut cache = ProposalCache::new();
    for _ in 0..2 {
        let r = recompute_all(&store, &registry, &mut cache, visible_week());
        // 23:00 to 23:50 plus an hour of cool-down ends at 00:50 tomorrow.
        let late = occupancy_of(&r, &item_id::proposal("backlog", "late"));
        assert_eq!(late.date, d(11));
        assert_eq!(late.occupied, Span::new(1380, 1490));
        assert!(!has(&r, &item_id::proposal("backlog", "early")));
    }
}

#[test]
fn recompute_accepted_ghost_proposals_leave_only_the_stored_item() {
    let mut store = Store::open_in_memory().unwrap();
    let registry = Registry::new();
    registry.register(native::<Runner>()).unwrap();
    let mut cache = ProposalCache::new();
    assert!(has(
        &recompute_all(&store, &registry, &mut cache, visible_week()),
        &item_id::proposal("runner", "easy")
    ));

    // The user accepts it: a stored run with the key as its source.
    let stored = store
        .create_item(&NewItem {
            source: Some("easy".into()),
            ..new_item("runner/run", "Easy run", d(14), 1080, 60)
        })
        .unwrap();
    let r = recompute_all(&store, &registry, &mut cache, visible_week());
    assert!(has(&r, &stored));
    assert!(
        !has(&r, &item_id::proposal("runner", "easy")),
        "{:?}",
        r.occupancy
    );
    assert!(r.current.is_empty());
}
