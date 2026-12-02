//! End to end (`recompute_*`): a store, a registry with two native plugins,
//! the scheduler, the cache and `recompute`.
//!
//! `Walker` plans and summarizes: it proposes a ghost and a standing walk
//! and counts the items it was given. `Referee` has a rule: it flags
//! events titled "Clash" and notices standing proposals. Today is Monday
//! 2026-10-12, 10:00.

mod common;

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use common::{batch_of, d, moment, native, new_item};
use diurna_host::{
    item_id, recompute, CalendarEntry, CalendarError, CalendarSource, Change, ItemWarning,
    ProposalCache, RecomputeError, RecomputeResult, Registry, Scheduler, MAX_FEEDBACK_HOPS,
};
use diurna_sdk::prelude::*;
use diurna_store::{NewItem, Store};

const NO_WINDOW: Option<(Date, Date)> = None;

fn week() -> Option<(Date, Date)> {
    Some((d(12), d(18)))
}

struct Walker;
impl Plugin for Walker {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("walker", "Walker", "0.1.0")
            .item_type(ItemType::new("walk", "Walk", "#2f9e44"))
            .history(["core/event", "walker/walk"], 1, 3)
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        Ok(vec![
            Proposal::new(
                "walk:ghost",
                "walker/walk",
                "Walk",
                ctx.today,
                Span::new(1080, 1140),
                "fresh air",
            ),
            Proposal::new(
                "walk:standing",
                "walker/walk",
                "Daily walk",
                ctx.today,
                Span::new(420, 450),
                "every day",
            )
            .mode(Mode::Standing),
        ])
    }
    fn summarize(ctx: &Context, _: &diurna_sdk::View) -> Vec<Stat> {
        vec![Stat::new("Items seen", ctx.items.len().to_string())]
    }
}

struct Referee;
impl Plugin for Referee {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("referee", "Referee", "0.1.0")
    }
    fn check(ctx: &Context) -> Vec<Warning> {
        ctx.items
            .iter()
            .filter_map(|i| {
                if i.title == "Clash" {
                    Some(Warning::item(&i.id, Severity::Conflict, "clashes"))
                } else if i.id.starts_with("proposal:") {
                    Some(Warning::item(&i.id, Severity::Info, "standing seen"))
                } else {
                    None
                }
            })
            .collect()
    }
}

/// A one-hour `core/event`.
fn event(title: &str, date: Date, start: i32) -> NewItem {
    new_item("core/event", title, date, start, 60)
}

/// A one-hour item of `type_id` that the user made out of the proposal
/// `source`.
fn accepted(type_id: &str, title: &str, date: Date, start: i32, source: &str) -> NewItem {
    NewItem {
        source: Some(source.into()),
        ..new_item(type_id, title, date, start, 60)
    }
}

struct World {
    store: Store,
    registry: Registry,
    cache: ProposalCache,
    scheduler: Scheduler,
}

/// A scheduler that knows every plugin of `registry`.
fn scheduler_for(registry: &Registry) -> Scheduler {
    let mut scheduler = Scheduler::default();
    for status in registry.list() {
        scheduler.register(&registry.info(&status.id).unwrap());
    }
    scheduler
}

impl World {
    /// An empty calendar and cache around `registry`.
    fn of(registry: Registry) -> Self {
        World {
            store: Store::open_in_memory().unwrap(),
            scheduler: scheduler_for(&registry),
            registry,
            cache: ProposalCache::new(),
        }
    }

    /// `Walker` and `Referee`.
    fn new() -> Self {
        let registry = Registry::new();
        registry.register(native::<Walker>()).unwrap();
        registry.register(native::<Referee>()).unwrap();
        World::of(registry)
    }

    /// `Sleeper` and `Runner`.
    fn sleep() -> Self {
        let registry = Registry::new();
        registry.register(native::<Sleeper>()).unwrap();
        registry.register(native::<Runner>()).unwrap();
        World::of(registry)
    }

    /// Runs whatever the scheduler has due at `now_ms`.
    fn run(&mut self, now_ms: u64) -> RecomputeResult {
        let batch = self.scheduler.due(now_ms).expect("a batch is due");
        recompute(
            &self.store,
            &self.registry,
            &mut self.cache,
            &batch,
            moment(now_ms),
            week(),
        )
        .unwrap()
    }
}

fn keys(r: &RecomputeResult) -> Vec<&str> {
    r.current.iter().map(|c| c.proposal.key.as_str()).collect()
}

#[test]
fn recompute_produces_proposals_warnings_and_stats() {
    let mut w = World::new();
    let clash = w.store.create_item(&event("Clash", d(13), 540)).unwrap();
    w.store.create_item(&event("Dentist", d(14), 540)).unwrap();
    w.scheduler.mark_all(0);

    let r = w.run(150);
    assert_eq!(r.planned, ["walker", "referee"]);
    assert_eq!(r.checked, ["walker", "referee"]);

    // Proposals: both are new.
    assert_eq!(r.proposals.added.len(), 2);
    assert!(r.proposals.updated.is_empty() && r.proposals.removed.is_empty());
    assert_eq!(keys(&r), ["walk:ghost", "walk:standing"]);
    assert!(r.current.iter().all(|c| c.plugin == "walker" && !c.stale));

    // Warnings: the rule saw the item of another plugin's type (and, in the
    // same run, the standing proposal; see the test for that).
    let on_events: Vec<&ItemWarning> = r
        .warnings
        .iter()
        .filter(|w| !w.item_id.starts_with("proposal:"))
        .collect();
    assert_eq!(on_events.len(), 1);
    let w0 = on_events[0];
    assert_eq!(w0.plugin, "referee");
    assert_eq!(w0.item_id, clash);
    assert_eq!(w0.severity, Severity::Conflict);
    assert_eq!(w0.message, "clashes");
    assert!(!w0.stale);

    // Stats: per planned plugin; the walker sees both events (history
    // window 12-1..12+3 covers the 13th and 14th).
    let stats = |p: &str| r.stats.iter().find(|s| s.plugin == p).unwrap();
    assert_eq!(stats("walker").stats, [Stat::new("Items seen", "2")]);
    assert!(stats("referee").stats.is_empty());
    assert!(r.stale.is_empty() && r.stale_timing.is_empty());
}

#[test]
fn recompute_second_run_without_changes_has_no_proposal_diff() {
    let mut w = World::new();
    w.scheduler.mark_all(0);
    w.run(150);
    w.scheduler.on_change(&Change::item(["core/event"]), 1_000);
    let r = w.run(1_150);
    assert!(r.proposals.is_empty());
    assert_eq!(r.current.len(), 2);
}

#[test]
fn recompute_check_sees_the_standing_proposals_of_this_run() {
    let mut w = World::new();
    w.scheduler.mark_all(0);
    // The cache is empty before this run; the planner makes the standing
    // proposal during it, and the rule must already judge it.
    let first = w.run(150);
    let seen: Vec<&str> = first.warnings.iter().map(|w| w.item_id.as_str()).collect();
    assert_eq!(seen, [item_id::proposal("walker", "walk:standing")]);
    assert_eq!(first.warnings[0].severity, Severity::Info);
    assert_eq!(first.standing_types, ["walker/walk"]);

    // Unchanged on the next run, and still seen.
    w.scheduler.on_change(&Change::item(["core/event"]), 1_000);
    let second = w.run(1_150);
    assert_eq!(second.warnings.len(), 1);
    assert!(second.standing_types.is_empty());
}

#[test]
fn recompute_reports_the_types_of_changed_standing_proposals() {
    let mut w = World::new();
    w.scheduler.mark_all(0);
    assert_eq!(w.run(150).standing_types, ["walker/walk"]);

    // Accepted: the standing proposal is removed, its type is reported.
    let walk = accepted("walker/walk", "Daily walk", d(12), 420, "walk:standing");
    w.store.create_item(&walk).unwrap();
    w.scheduler.on_change(&Change::item(["walker/walk"]), 1_000);
    let r = w.run(1_150);
    assert_eq!(r.standing_types, ["walker/walk"]);
    assert!(r
        .warnings
        .iter()
        .all(|w| !w.item_id.starts_with("proposal:")));
}

#[test]
fn recompute_dismissed_proposal_is_removed_and_stays_away() {
    let mut w = World::new();
    w.scheduler.mark_all(0);
    w.run(150);

    w.store.dismiss_proposal("walker", "walk:ghost", 5).unwrap();
    w.scheduler.on_change(&Change::item(["core/event"]), 1_000);
    let r = w.run(1_150);
    assert_eq!(r.proposals.removed.len(), 1);
    assert_eq!(r.proposals.removed[0].key, "walk:ghost");
    assert_eq!(keys(&r), ["walk:standing"]);

    w.scheduler.on_change(&Change::item(["core/event"]), 2_000);
    let r = w.run(2_150);
    assert!(r.proposals.is_empty());
    assert_eq!(keys(&r), ["walk:standing"]);

    // Restoring the dismissal brings it back as new.
    w.store.undismiss("walker", "walk:ghost").unwrap();
    w.scheduler.on_change(&Change::item(["core/event"]), 3_000);
    let r = w.run(3_150);
    assert_eq!(r.proposals.added.len(), 1);
    assert_eq!(keys(&r), ["walk:ghost", "walk:standing"]);
}

#[test]
fn recompute_accepted_proposal_is_dropped_wherever_the_item_is() {
    let mut w = World::new();
    w.scheduler.mark_all(0);
    w.run(150);

    // The accepted item was moved far outside every window of the pass.
    let far = Date::new(2027, 3, 1).unwrap();
    let walk = accepted("walker/walk", "Walk", far, 1080, "walk:ghost");
    w.store.create_item(&walk).unwrap();

    w.scheduler.on_change(&Change::item(["walker/walk"]), 1_000);
    let r = w.run(1_150);
    assert_eq!(r.proposals.removed.len(), 1);
    assert_eq!(r.proposals.removed[0].key, "walk:ghost");
    assert_eq!(keys(&r), ["walk:standing"]);
}

#[test]
fn recompute_accepted_standing_proposal_becomes_a_real_item() {
    let mut w = World::new();
    w.scheduler.mark_all(0);
    w.run(150);

    let walk = accepted("walker/walk", "Daily walk", d(12), 420, "walk:standing");
    w.store.create_item(&walk).unwrap();
    w.scheduler.on_change(&Change::item(["walker/walk"]), 1_000);
    let r = w.run(1_150);
    assert_eq!(keys(&r), ["walk:ghost"]);
    assert!(w.cache.standing().is_empty());
}

#[test]
fn recompute_only_runs_the_batch() {
    let mut w = World::new();
    w.scheduler.mark_all(0);
    w.run(150);

    // A visible window change: checks and stats, no planning.
    w.scheduler.on_visible_window(d(19), d(25), 1_000);
    let r = w.run(1_150);
    assert!(r.planned.is_empty());
    assert_eq!(r.summarized, ["walker", "referee"]);
    assert_eq!(r.checked, ["walker", "referee"]);
    assert!(r.proposals.is_empty());
    assert_eq!(r.current.len(), 2, "the full set is always reported");

    // A settings change: one plugin.
    w.scheduler.on_change(&Change::settings("walker"), 2_000);
    let r = w.run(2_150);
    assert_eq!(r.planned, ["walker"]);
    assert_eq!(r.checked, ["walker"]);
}

#[test]
fn recompute_without_a_visible_window_skips_check() {
    let w = World::new();
    let mut cache = ProposalCache::new();
    let batch = batch_of(&["walker"], &["referee"]);
    let r = recompute(
        &w.store,
        &w.registry,
        &mut cache,
        &batch,
        moment(0),
        NO_WINDOW,
    )
    .unwrap();
    assert!(r.checked.is_empty() && r.warnings.is_empty());
    assert_eq!(r.planned, ["walker"]);
}

#[test]
fn recompute_skips_plugins_that_are_gone() {
    let w = World::new();
    let mut cache = ProposalCache::new();
    let batch = batch_of(&["ghost-plugin"], &["ghost-plugin"]);
    let r = recompute(&w.store, &w.registry, &mut cache, &batch, moment(0), week()).unwrap();
    assert!(r.planned.is_empty() && r.checked.is_empty() && r.current.is_empty());
}

static MOODY_FAILS: AtomicBool = AtomicBool::new(false);

/// Plans a ghost, but fails every hook while `MOODY_FAILS` is set.
struct Moody;
impl Plugin for Moody {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("moody", "Moody", "0.1.0").item_type(ItemType::new("thing", "Thing", "#e8590c"))
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        if MOODY_FAILS.load(SeqCst) {
            return Err("backend unavailable".into());
        }
        Ok(vec![Proposal::new(
            "m",
            "moody/thing",
            "Thing",
            ctx.today,
            Span::new(480, 540),
            "mood",
        )])
    }
    fn check(ctx: &Context) -> Vec<Warning> {
        if MOODY_FAILS.load(SeqCst) {
            panic!("check unavailable");
        }
        ctx.items
            .iter()
            .map(|i| Warning::item(&i.id, Severity::Warn, "moody"))
            .collect()
    }
    fn summarize(_: &Context, _: &diurna_sdk::View) -> Vec<Stat> {
        if MOODY_FAILS.load(SeqCst) {
            panic!("summarize unavailable");
        }
        vec![Stat::new("Mood", "good")]
    }
}

#[test]
fn recompute_degraded_plugin_keeps_stale_proposals_and_reports_it() {
    let mut store = Store::open_in_memory().unwrap();
    store.create_item(&event("Standup", d(12), 540)).unwrap();
    let registry = Registry::new();
    registry.register(native::<Moody>()).unwrap();
    let mut cache = ProposalCache::new();
    let batch = batch_of(&["moody"], &["moody"]);
    let run = |cache: &mut ProposalCache, ms: u64| {
        recompute(&store, &registry, cache, &batch, moment(ms), week()).unwrap()
    };

    MOODY_FAILS.store(false, SeqCst);
    let ok = run(&mut cache, 0);
    assert_eq!(ok.proposals.added.len(), 1);
    assert_eq!(ok.warnings.len(), 1);
    assert!(ok.stale.is_empty());

    MOODY_FAILS.store(true, SeqCst);
    let bad = run(&mut cache, 1_000);
    assert!(bad.proposals.added.is_empty() && bad.proposals.removed.is_empty());
    assert_eq!(bad.proposals.updated.len(), 1);
    assert!(bad.proposals.updated[0].stale);
    assert!(bad.current[0].stale);
    // Warnings and stats are the last good ones, marked stale.
    assert_eq!(bad.warnings.len(), 1);
    assert!(bad.warnings[0].stale);
    assert_eq!(bad.stats[0].stats, [Stat::new("Mood", "good")]);
    assert!(bad.stats[0].stale);
    assert_eq!(bad.stale.len(), 1);
    assert_eq!(bad.stale[0].plugin, "moody");
    assert_eq!(
        bad.stale[0].hooks,
        [Hook::Plan, Hook::Check, Hook::Summarize]
    );
    assert!(bad.stale[0].error.as_deref().unwrap().contains("backend"));

    MOODY_FAILS.store(false, SeqCst);
    let back = run(&mut cache, 2_000);
    assert!(back.stale.is_empty());
    assert_eq!(back.proposals.updated.len(), 1);
    assert!(!back.current[0].stale);
}

/// A calendar whose dismissals cannot be read.
struct BrokenDismissals<'a>(&'a Store);

impl CalendarSource for BrokenDismissals<'_> {
    fn occurrences(&self, from: Date, to: Date) -> Result<Vec<CalendarEntry>, CalendarError> {
        CalendarSource::occurrences(self.0, from, to)
    }
    fn fields(&self, requests: &[(&str, Date)]) -> Result<Vec<Vec<PluginData>>, CalendarError> {
        CalendarSource::fields(self.0, requests)
    }
    fn settings(&self, plugin: &str) -> Result<Vec<Field>, CalendarError> {
        CalendarSource::settings(self.0, plugin)
    }
    fn dismissed(&self, plugin: &str) -> Result<HashSet<String>, CalendarError> {
        if plugin == "referee" {
            return CalendarSource::dismissed(self.0, plugin);
        }
        Err(CalendarError::new(std::fmt::Error))
    }
    fn dismissed_since(
        &self,
        plugin: &str,
        since_ms: u64,
        limit: usize,
    ) -> Result<Vec<String>, CalendarError> {
        if plugin == "referee" {
            return CalendarSource::dismissed_since(self.0, plugin, since_ms, limit);
        }
        Err(CalendarError::new(std::fmt::Error))
    }
    fn accepted_sources(&self, keys: &[&str]) -> Result<HashSet<(String, String)>, CalendarError> {
        CalendarSource::accepted_sources(self.0, keys)
    }
    fn collection_entries(
        &self,
        id: &str,
        cap: usize,
    ) -> Result<(Vec<Entry>, bool), CalendarError> {
        CalendarSource::collection_entries(self.0, id, cap)
    }
    fn entry_exists(&self, id: &str, key: &str) -> Result<bool, CalendarError> {
        CalendarSource::entry_exists(self.0, id, key)
    }
}

#[test]
fn recompute_failed_calendar_read_leaves_the_cache_alone() {
    let mut w = World::new();
    w.scheduler.mark_all(0);
    w.run(150);
    let before = w.cache.clone();

    w.store.dismiss_proposal("walker", "walk:ghost", 5).unwrap();
    let batch = batch_of(&["referee", "walker"], &[]);
    let result = recompute(
        &BrokenDismissals(&w.store),
        &w.registry,
        &mut w.cache,
        &batch,
        moment(1_000),
        week(),
    );
    assert!(matches!(
        result,
        Err(RecomputeError::Calendar(_) | RecomputeError::Context(_))
    ));
    assert_eq!(w.cache, before);
}

const BEDTIME_SETTING: &str = "bedtime";

/// Plans a standing night at its `bedtime` setting (minutes, default 23:00)
/// and warns about events that run into it.
struct Sleeper;
impl Plugin for Sleeper {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("sleeper", "Sleeper", "0.1.0")
            .item_type(ItemType::new("night", "Night", "#364fc7"))
            .setting(FieldDef::setting(BEDTIME_SETTING, Kind::number()))
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let bedtime = ctx
            .settings
            .iter()
            .find_map(|f| match f.value {
                FieldValue::Number(n) if f.key == BEDTIME_SETTING => Some(n as i32),
                _ => None,
            })
            .unwrap_or(23 * 60);
        Ok(vec![Proposal::new(
            "night",
            "sleeper/night",
            "Night",
            ctx.today,
            Span::new(bedtime, bedtime + 480),
            "bedtime",
        )
        .mode(Mode::Standing)])
    }
    fn check(ctx: &Context) -> Vec<Warning> {
        let Some(night) = ctx.items.iter().find(|i| i.type_id == "sleeper/night") else {
            return Vec::new();
        };
        ctx.items
            .iter()
            .filter(|i| i.type_id == "core/event" && i.date == night.date)
            .filter(|i| {
                i.occupied.end > night.occupied.start && i.occupied.start < night.occupied.end
            })
            .map(|i| Warning::item(&i.id, Severity::Conflict, "runs into the night"))
            .collect()
    }
}

/// Plans a run before the night it can see, so its title shows whether it
/// has seen the standing proposal and where.
struct Runner;
impl Plugin for Runner {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("runner", "Runner", "0.1.0")
            .item_type(ItemType::new("run", "Run", "#e8590c"))
            .history(["sleeper/night"], 0, 3)
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let title = match ctx.items.iter().find(|i| i.type_id == "sleeper/night") {
            Some(night) => format!("Run before {}", night.planned.start),
            None => "Run".to_owned(),
        };
        Ok(vec![Proposal::new(
            "run",
            "runner/run",
            title,
            ctx.today,
            Span::new(1000, 1030),
            "fitness",
        )])
    }
}

impl World {
    /// Runs batches and feeds the results back until nothing is dirty;
    /// returns the results in order. Time moves 200 ms per round.
    fn settle(&mut self, mut now_ms: u64) -> Vec<RecomputeResult> {
        let mut results = Vec::new();
        while self.scheduler.is_dirty() {
            now_ms += 200;
            let r = self.run(now_ms);
            self.scheduler.on_recomputed(&r, now_ms);
            results.push(r);
            assert!(results.len() < 10, "the recompute loop does not converge");
        }
        results
    }

    fn run_title(&self) -> String {
        self.cache
            .get("runner", "run")
            .unwrap()
            .proposal
            .title
            .clone()
    }
}

#[test]
fn recompute_settings_change_moves_warnings_in_the_same_recompute() {
    let mut w = World::sleep();
    // An event from 22:30 to 23:30 runs into a night starting at 23:00.
    let late = w
        .store
        .create_item(&event("Late call", d(12), 1350))
        .unwrap();
    w.scheduler.mark_all(0);
    let first = w.run(150);
    assert_eq!(first.warnings.len(), 1);
    assert_eq!(first.warnings[0].item_id, late);
    assert_eq!(first.warnings[0].severity, Severity::Conflict);

    // Bedtime moves to midnight: the same recompute that moves the
    // proposal also clears the warning.
    w.store
        .set_setting("sleeper", BEDTIME_SETTING, &FieldValue::Number(1440.0))
        .unwrap();
    w.scheduler.on_change(&Change::settings("sleeper"), 1_000);
    let second = w.run(1_150);
    assert_eq!(second.planned, ["sleeper"]);
    assert_eq!(second.checked, ["sleeper"]);
    assert_eq!(second.proposals.updated.len(), 1);
    assert_eq!(second.proposals.updated[0].proposal.planned.start, 1440);
    assert!(second.warnings.is_empty(), "{:?}", second.warnings);

    // And back: the warning follows in the same recompute.
    w.store
        .set_setting("sleeper", BEDTIME_SETTING, &FieldValue::Number(1380.0))
        .unwrap();
    w.scheduler.on_change(&Change::settings("sleeper"), 2_000);
    let third = w.run(2_150);
    assert_eq!(third.warnings.len(), 1);
    assert_eq!(third.warnings[0].item_id, late);
}

#[test]
fn recompute_standing_changes_replan_the_planners_that_read_them_and_converge() {
    let mut w = World::sleep();
    w.scheduler.mark_all(0);

    // Round 1 plans both; the runner could not see the night yet. Reporting
    // the new standing proposal marks the runner for round 2, which sees it.
    let rounds = w.settle(0);
    assert_eq!(rounds.len(), 2);
    assert_eq!(rounds[0].planned, ["sleeper", "runner"]);
    assert_eq!(rounds[1].planned, ["runner"]);
    assert_eq!(w.run_title(), "Run before 1380");
    assert!(!w.scheduler.is_dirty());

    // The setting moves the night; the runner follows, then it settles.
    w.store
        .set_setting("sleeper", BEDTIME_SETTING, &FieldValue::Number(1320.0))
        .unwrap();
    w.scheduler.on_change(&Change::settings("sleeper"), 10_000);
    let rounds = w.settle(10_000);
    assert_eq!(rounds[0].planned, ["sleeper"]);
    assert_eq!(rounds[0].standing_types, ["sleeper/night"]);
    assert_eq!(rounds[1].planned, ["runner"]);
    assert_eq!(rounds.len(), 2);
    assert_eq!(w.run_title(), "Run before 1320");
    assert!(!w.scheduler.is_dirty());
}

#[test]
fn recompute_requeued_batch_runs_again() {
    let mut w = World::new();
    w.scheduler.mark_all(0);
    let batch = w.scheduler.due(150).unwrap();
    // The recompute failed (say the database was locked): put it back.
    w.scheduler.requeue(&batch, 200);
    assert!(w.scheduler.due(699).is_none());
    assert_eq!(w.scheduler.due(700).unwrap(), batch);
}

// Planners that react to each other forever.

/// The slot after the other planner's, or 10:00 if it sees none.
fn after(ctx: &Context, other_type: &str) -> i32 {
    ctx.items
        .iter()
        .find(|i| i.type_id == other_type)
        .map_or(600, |other| other.planned.start + 60)
}

fn slot(plugin: &str, ctx: &Context, start: i32) -> Vec<Proposal> {
    vec![Proposal::new(
        "slot",
        format!("{plugin}/slot"),
        "Slot",
        ctx.today,
        Span::new(start, start + 60),
        "avoid the other",
    )
    .mode(Mode::Standing)]
}

/// Avoids the standing slot of `beta`.
struct Alpha;
impl Plugin for Alpha {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("alpha", "Alpha", "0.1.0")
            .item_type(ItemType::new("slot", "Slot", "#364fc7"))
            .history(["beta/slot"], 0, 3)
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        Ok(slot("alpha", ctx, after(ctx, "beta/slot")))
    }
}

/// Avoids the standing slot of `alpha`.
struct Beta;
impl Plugin for Beta {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("beta", "Beta", "0.1.0")
            .item_type(ItemType::new("slot", "Slot", "#e8590c"))
            .history(["alpha/slot"], 0, 3)
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        Ok(slot("beta", ctx, after(ctx, "alpha/slot")))
    }
}

#[test]
fn recompute_mutually_reacting_planners_stop_at_the_hop_limit() {
    let registry = Registry::new();
    registry.register(native::<Alpha>()).unwrap();
    registry.register(native::<Beta>()).unwrap();
    let mut w = World::of(registry);
    w.scheduler.mark_all(0);

    // The first run plus MAX_FEEDBACK_HOPS rounds of feedback; every round
    // pushes both slots one hour later, so without the limit this never ends.
    let rounds = w.settle(0);
    assert_eq!(rounds.len(), 1 + MAX_FEEDBACK_HOPS as usize);
    assert!(rounds.iter().all(|r| !r.standing_types.is_empty()));
    assert!(w.scheduler.feedback_limit_reached());
    assert!(!w.scheduler.is_dirty());

    // Any external event starts the count again.
    w.scheduler
        .on_change(&Change::item(["alpha/slot"]), 100_000);
    assert!(!w.scheduler.feedback_limit_reached());
    assert_eq!(w.settle(100_000).len(), 1 + MAX_FEEDBACK_HOPS as usize);
}

// Timing health events.

static TIMED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static TIMER_FAILS: AtomicBool = AtomicBool::new(false);

/// Reserves ten minutes before every item, and records what it was asked
/// about.
struct Timer;
impl Plugin for Timer {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("timer", "Timer", "0.1.0").extension(ExtensionDef::new("pad").applies_to(["*"]))
    }
    fn timing(_: &str, item: &Item, _: &[diurna_sdk::Field]) -> Vec<Attachment> {
        if let Ok(mut timed) = TIMED.lock() {
            timed.push(item.id.clone());
        }
        if TIMER_FAILS.load(SeqCst) {
            panic!("timing unavailable");
        }
        vec![Attachment::new(
            "pad",
            Span::new(item.planned.start - 10, item.planned.start),
        )]
    }
}

fn timed_ids() -> Vec<String> {
    std::mem::take(&mut *TIMED.lock().unwrap())
}

#[test]
fn recompute_times_each_item_once_even_when_standing_proposals_change() {
    let registry = Registry::new();
    registry.register(native::<Sleeper>()).unwrap();
    registry.register(native::<Timer>()).unwrap();
    let mut w = World::of(registry);
    let standup = w.store.create_item(&event("Standup", d(12), 540)).unwrap();
    let night = item_id::proposal("sleeper", "night");
    let count = |ids: &[String], id: &str| ids.iter().filter(|i| *i == id).count();

    // The proposal is new in this run: the plan pass times the event, the
    // re-sliced check pass only the proposal.
    w.scheduler.mark_all(0);
    timed_ids();
    let first = w.run(150);
    assert_eq!(first.standing_types, ["sleeper/night"]);
    let ids = timed_ids();
    assert_eq!(
        (count(&ids, &standup), count(&ids, &night)),
        (1, 1),
        "{ids:?}"
    );

    // Nothing changed: one pass over both.
    w.scheduler.on_change(&Change::item(["core/event"]), 1_000);
    let second = w.run(1_150);
    assert!(second.standing_types.is_empty());
    let ids = timed_ids();
    assert_eq!(
        (count(&ids, &standup), count(&ids, &night)),
        (1, 1),
        "{ids:?}"
    );

    // The proposal moves: the event is still timed once, the old and the new
    // proposal once each.
    w.store
        .set_setting("sleeper", BEDTIME_SETTING, &FieldValue::Number(1320.0))
        .unwrap();
    w.scheduler.on_change(&Change::settings("sleeper"), 2_000);
    let third = w.run(2_150);
    assert_eq!(third.standing_types, ["sleeper/night"]);
    let ids = timed_ids();
    assert_eq!(
        (count(&ids, &standup), count(&ids, &night)),
        (1, 2),
        "{ids:?}"
    );
    assert!(third.stale_timing.is_empty());

    // A failing extension has one failure per recompute, not two.
    TIMER_FAILS.store(true, SeqCst);
    w.store
        .set_setting("sleeper", BEDTIME_SETTING, &FieldValue::Number(1200.0))
        .unwrap();
    w.scheduler.on_change(&Change::settings("sleeper"), 3_000);
    let fourth = w.run(3_150);
    assert_eq!(fourth.standing_types, ["sleeper/night"]);
    assert_eq!(
        w.registry.health("timer").unwrap().consecutive_failures(),
        1
    );
    assert_eq!(fourth.stale_timing.len(), 1);
    assert_eq!(fourth.stale_timing[0].extension, "timer/pad");
    TIMER_FAILS.store(false, SeqCst);
}

// Transactional cache.

static REGISTRY: Mutex<Option<Arc<Registry>>> = Mutex::new(None);

/// Plans a standing night, and removes the plugin `victim` from the registry
/// while the recompute runs.
struct Saboteur;
impl Plugin for Saboteur {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("saboteur", "Saboteur", "0.1.0")
            .item_type(ItemType::new("night", "Night", "#364fc7"))
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        if let Ok(guard) = REGISTRY.lock() {
            if let Some(registry) = guard.as_ref() {
                // Fails once it is gone; that is fine.
                let _ = registry.unregister("victim");
            }
        }
        Ok(vec![Proposal::new(
            "night",
            "saboteur/night",
            "Night",
            ctx.today,
            Span::new(1380, 1860),
            "bedtime",
        )
        .mode(Mode::Standing)])
    }
}

struct Victim;
impl Plugin for Victim {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("victim", "Victim", "0.1.0")
    }
}

#[test]
fn recompute_error_leaves_the_cache_untouched_and_the_requeued_batch_replays_it() {
    let registry = Arc::new(Registry::new());
    registry.register(native::<Saboteur>()).unwrap();
    registry.register(native::<Victim>()).unwrap();
    *REGISTRY.lock().unwrap() = Some(Arc::clone(&registry));
    let store = Store::open_in_memory().unwrap();
    let mut cache = ProposalCache::new();
    let mut scheduler = scheduler_for(&registry);
    scheduler.mark_all(0);
    let batch = scheduler.due(150).unwrap();

    // The plan call removes `victim`, whose summarize then fails the run
    // before step 3 touches the cache (the populated-cache test below fails
    // it after the cache copy was updated).
    let failed = recompute(&store, &registry, &mut cache, &batch, moment(150), week());
    assert!(matches!(failed, Err(RecomputeError::Host(_))));
    assert!(cache.is_empty());
    assert!(cache.standing().is_empty());

    // Requeue and replay: the diff and the standing types arrive now.
    scheduler.requeue(&batch, 200);
    let again = scheduler.due(700).unwrap();
    assert_eq!(again, batch);
    let r = recompute(&store, &registry, &mut cache, &again, moment(700), week()).unwrap();
    assert_eq!(r.proposals.added.len(), 1);
    assert_eq!(r.standing_types, ["saboteur/night"]);
    assert_eq!(r.checked, ["saboteur"]);
    assert_eq!(cache.len(), 1);
    *REGISTRY.lock().unwrap() = None;
}

static DRIFT_REGISTRY: Mutex<Option<Arc<Registry>>> = Mutex::new(None);

/// Plans two standing proposals, a `night` at its `bedtime` setting and a
/// `nap`. While its `armed` setting is set it plans only the night and
/// removes the plugin `victim` from the registry while the recompute runs, so
/// the run fails after the cache copy was updated.
struct Drifter;
impl Plugin for Drifter {
    const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;

    fn describe() -> Info {
        Info::new("drifter", "Drifter", "0.1.0")
            .item_type(ItemType::new("night", "Night", "#364fc7"))
            .item_type(ItemType::new("nap", "Nap", "#5c7cfa"))
            .setting(FieldDef::setting("bedtime", Kind::number()))
            .setting(FieldDef::setting("armed", Kind::number()))
    }
    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let number = |key: &str| {
            ctx.settings.iter().find_map(|f| match f.value {
                FieldValue::Number(n) if f.key == key => Some(n),
                _ => None,
            })
        };
        let armed = number("armed").is_some_and(|n| n > 0.0);
        if armed {
            if let Ok(guard) = DRIFT_REGISTRY.lock() {
                if let Some(registry) = guard.as_ref() {
                    // Fails once it is gone; that is fine.
                    let _ = registry.unregister("victim");
                }
            }
        }
        let bedtime = number("bedtime").map_or(1380, |n| n as i32);
        let mut out = vec![Proposal::new(
            "night",
            "drifter/night",
            "Night",
            ctx.today,
            Span::new(bedtime, bedtime + 480),
            "bedtime",
        )
        .mode(Mode::Standing)];
        if !armed {
            out.push(
                Proposal::new(
                    "nap",
                    "drifter/nap",
                    "Nap",
                    ctx.today,
                    Span::new(780, 840),
                    "afternoon",
                )
                .mode(Mode::Standing),
            );
        }
        Ok(out)
    }
}

#[test]
fn recompute_error_leaves_a_populated_cache_unchanged_and_the_replay_diffs_against_it() {
    let registry = Arc::new(Registry::new());
    registry.register(native::<Drifter>()).unwrap();
    registry.register(native::<Victim>()).unwrap();
    *DRIFT_REGISTRY.lock().unwrap() = Some(Arc::clone(&registry));
    let mut store = Store::open_in_memory().unwrap();
    let mut cache = ProposalCache::new();
    let mut scheduler = scheduler_for(&registry);

    // A first run succeeds and fills the cache with both standing proposals.
    scheduler.mark_all(0);
    let first = scheduler.due(150).unwrap();
    let r = recompute(&store, &registry, &mut cache, &first, moment(150), week()).unwrap();
    assert_eq!(r.proposals.added.len(), 2);
    assert_eq!(cache.len(), 2);
    let night = cache.get("drifter", "night").cloned().unwrap();
    assert_eq!(night.proposal.planned, Span::new(1380, 1860));
    let snapshot = cache.clone();

    // The next run would move the night and drop the nap, but the plan call
    // removes `victim`, whose check then fails the run at step 4, after the
    // copy of the cache was updated.
    store
        .set_setting("drifter", "bedtime", &FieldValue::Number(1320.0))
        .unwrap();
    store
        .set_setting("drifter", "armed", &FieldValue::Number(1.0))
        .unwrap();
    // Only the check step asks for `victim`: plan and summarize, which run
    // before the cache is touched, do not.
    let second = common::batch_with(&["drifter"], &["drifter"], &["drifter", "victim"]);
    let failed = recompute(
        &store,
        &registry,
        &mut cache,
        &second,
        moment(1_150),
        week(),
    );
    assert!(matches!(failed, Err(RecomputeError::Host(_))), "{failed:?}");
    assert_eq!(cache, snapshot);
    assert_eq!(cache.len(), 2);
    assert_eq!(cache.get("drifter", "night"), Some(&night));
    assert!(cache.get("drifter", "nap").is_some());

    // Requeue and replay: the diff is against the old cache, exactly the
    // moved night and the dropped nap.
    scheduler.requeue(&second, 1_200);
    let again = scheduler.due(1_700).unwrap();
    assert_eq!(again.plan, ["drifter"]);
    let r = recompute(&store, &registry, &mut cache, &again, moment(1_700), week()).unwrap();
    assert!(r.proposals.added.is_empty());
    assert_eq!(r.proposals.updated.len(), 1);
    let moved = &r.proposals.updated[0];
    assert_eq!(moved.proposal.key, "night");
    assert_eq!(moved.proposal.planned, Span::new(1320, 1800));
    assert_eq!(
        r.proposals.removed,
        [diurna_host::ProposalRef {
            plugin: "drifter".into(),
            key: "nap".into()
        }]
    );
    assert_eq!(cache.len(), 1);
    *DRIFT_REGISTRY.lock().unwrap() = None;
}

/// A planner without stats, a stats provider that echoes the view it was
/// given, and a plugin with rules: who is called when the window changes.
struct JustPlans;
impl Plugin for JustPlans {
    const HOOKS: &'static [Hook] = &[Hook::Plan];
    fn describe() -> Info {
        Info::new("justplans", "Just plans", "1").history(["core/event"], 7, 7)
    }
    fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
        Ok(Vec::new())
    }
}

struct Statistician;
impl Plugin for Statistician {
    const HOOKS: &'static [Hook] = &[Hook::Summarize];
    fn describe() -> Info {
        Info::new("statistician", "Statistician", "1").history(["core/event"], 7, 7)
    }
    fn summarize(ctx: &Context, view: &View) -> Vec<Stat> {
        vec![Stat::new(
            format!("{:?} {} to {}", view.kind, view.start, view.end),
            ctx.items.len().to_string(),
        )]
    }
}

#[test]
fn recompute_window_change_resummarizes_stats_plugins_only() {
    let registry = Registry::new();
    registry.register(native::<JustPlans>()).unwrap();
    registry.register(native::<Statistician>()).unwrap();
    let mut w = World::of(registry);
    w.store.create_item(&event("Dentist", d(14), 540)).unwrap();
    w.scheduler.mark_all(0);
    let first = w.run(150);
    assert_eq!(first.planned, ["justplans"]);
    assert_eq!(first.summarized, ["statistician"]);
    assert_eq!(
        first.stats[0].stats[0].label,
        "Week 2026-10-12 to 2026-10-18"
    );

    // The user moves to the next week (the window is the week plus a day).
    w.scheduler.on_visible_window(d(19), d(26), 1_000);
    let batch = w.scheduler.due(1_150).unwrap();
    assert!(batch.plan.is_empty(), "plans do not follow the window");
    assert_eq!(batch.summarize, ["statistician"]);
    let r = recompute(
        &w.store,
        &w.registry,
        &mut w.cache,
        &batch,
        moment(1_150),
        Some((d(19), d(26))),
    )
    .unwrap();
    assert!(r.planned.is_empty());
    assert_eq!(r.summarized, ["statistician"]);
    // The view is the week on screen, not the window.
    assert_eq!(r.stats[0].stats[0].label, "Week 2026-10-19 to 2026-10-25");
}

/// A stats provider that reports the view it is given, how many items its
/// context holds and how many of them lie in the view.
struct MonthCounter;
impl Plugin for MonthCounter {
    const HOOKS: &'static [Hook] = &[Hook::Summarize];
    fn describe() -> Info {
        Info::new("monthcounter", "Month counter", "1").history(["core/event"], 1, 1)
    }
    fn summarize(ctx: &Context, view: &View) -> Vec<Stat> {
        let inside = ctx.items.iter().filter(|i| view.contains(i.date)).count();
        vec![Stat::new(
            format!(
                "{:?} {} to {} ({})",
                view.kind,
                view.start,
                view.end,
                view.phrase(ctx.today)
            ),
            format!("{} items, {inside} in the view", ctx.items.len()),
        )]
    }
}

#[test]
fn recompute_month_view_is_the_calendar_month_of_the_grids_middle() {
    // Today is Monday 2026-10-12. The grid of September (6 weeks, Monday
    // 2026-08-31 to Sunday 2026-10-11) starts in the previous month; the view
    // is September, from its 1st to its last day, and the context keeps the
    // items of the whole grid.
    let registry = Registry::new();
    registry.register(native::<MonthCounter>()).unwrap();
    let mut w = World::of(registry);
    let mut on = |date: &str| {
        let date = Date::parse(date).unwrap();
        w.store.create_item(&event("E", date, 540)).unwrap();
    };
    on("2026-08-31");
    on("2026-09-15");
    on("2026-10-05");
    w.scheduler.mark_all(0);
    let from = Date::parse("2026-08-31").unwrap();
    let to = Date::parse("2026-10-11").unwrap();
    w.scheduler.on_visible_window(from, to, 1_000);
    let batch = w.scheduler.due(1_150).unwrap();
    let r = recompute(
        &w.store,
        &w.registry,
        &mut w.cache,
        &batch,
        moment(1_150),
        Some((from, to)),
    )
    .unwrap();
    let stat = &r.stats[0].stats[0];
    assert_eq!(stat.label, "Month 2026-09-01 to 2026-09-30 (in Sep 2026)");
    assert_eq!(stat.value, "3 items, 1 in the view");

    // October viewed from the grid that starts on Monday 2026-09-28 is "this month".
    let (from, to) = (
        Date::parse("2026-09-28").unwrap(),
        Date::parse("2026-11-08").unwrap(),
    );
    let view = diurna_host::view_of_window(from, to);
    assert_eq!(
        (view.start.to_string(), view.end.to_string()),
        ("2026-10-01".into(), "2026-10-31".into())
    );
    // November viewed on 2026-10-28 is not "this month".
    let (from, to) = (
        Date::parse("2026-10-26").unwrap(),
        Date::parse("2026-12-06").unwrap(),
    );
    let view = diurna_host::view_of_window(from, to);
    assert_eq!(
        view.phrase(Date::parse("2026-10-28").unwrap()),
        "in Nov 2026"
    );
    // December's grid reaches into January; a February grid is 4 weeks.
    let view = diurna_host::view_of_window(
        Date::parse("2026-11-30").unwrap(),
        Date::parse("2027-01-10").unwrap(),
    );
    assert_eq!(
        (view.start.to_string(), view.end.to_string()),
        ("2026-12-01".into(), "2026-12-31".into())
    );
    let view = diurna_host::view_of_window(
        Date::parse("2026-02-02").unwrap(),
        Date::parse("2026-03-01").unwrap(),
    );
    assert_eq!(
        (view.start.to_string(), view.end.to_string()),
        ("2026-02-01".into(), "2026-02-28".into())
    );
}
