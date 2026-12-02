//! One recompute: [`recompute()`] runs a [`Batch`] against the calendar.
//!
//! See "Host architecture" (recompute loop, steps 3 to 5) in
//! `docs/plugin-architecture.md` and D18, D22 and D24 in
//! `docs/decisions.md`. The function is synchronous and reads no clock;
//! the app calls it from its blocking thread pool when the
//! [`Scheduler`](crate::Scheduler) says a batch is due, and pushes the
//! [`RecomputeResult`] to the frontend as an event. The crate docs describe
//! the whole loop around it (scheduler, timer, feedback, retry) with an
//! example; this module is the run itself.
//!
//! # Steps
//!
//! The body of [`recompute()`] is these steps in order, each a small private
//! function or a few lines.
//!
//! 1. **Plan pass.** One [`ContextBuilder::pass_for`] for the plan contexts of
//!    `batch.plan`, the summarize contexts of `batch.summarize` (over the view
//!    derived from the visible window, see [`view_of_window`]) and, if a
//!    visible window is given and `batch.check` is not empty or
//!    `batch.occupancy` is set, the check window. This is the only full
//!    timing: one batch per extension, one health event each (step 3 of the
//!    loop). The cache's current standing proposals go in (D22), the ones from
//!    *before* this recompute.
//! 2. **Plan and summarize.** `plan` is called for each plugin in
//!    `batch.plan` with its plan context (D18) and `summarize` for each in
//!    `batch.summarize` with its summarize context and the view. A failing
//!    or paused plugin yields its last good output, marked stale (see
//!    [`Registry`]).
//! 3. **Decisions and cache.** For each planned plugin, the dismissed keys
//!    and the accepted sources of its proposals' keys are read from the
//!    calendar. The plan results are then applied to a *copy* of the cache
//!    (`next`).
//! 4. **Check.** `check` runs for each plugin in `batch.check` with its
//!    check context: every plugin's items in the visible window plus its
//!    own history request (D41), and the standing proposals of `next`, i.e.
//!    *of this run* (D25), so rules judge what the user will see. If the run
//!    changed no proposal (ghosts included, which only show in the occupancy,
//!    D39), the check contexts and occupancy come from the plan pass. Otherwise
//!    [`RecomputePass::with_offered`](crate::RecomputePass::with_offered)
//!    re-slices that pass: nothing is read again, unchanged items keep their
//!    attachments, and only added or changed proposal items are timed, in a
//!    batch that is not a health event.
//! 5. **Commit.** Only now `next` replaces the cache. Any error before this
//!    (a calendar read, a plugin that vanished mid-run) leaves the cache as
//!    it was, so the app can [`requeue`](crate::Scheduler::requeue) the batch
//!    and the retry replays the whole run, including its diff.
//!
//! Plugin calls are not undone by an error: their health and last-good output
//! stay as the calls left them.
//!
//! Plugins in a batch that are no longer registered when the run starts are
//! skipped.
//!
//! If a standing proposal was added, updated or removed (including by
//! becoming stale), [`RecomputeResult::standing_types`] names their types.
//! Other planners may read those types (D22), so the app passes the result
//! to [`Scheduler::on_recomputed`](crate::Scheduler::on_recomputed).
//!
//! # What the result says
//!
//! Warnings and stats are per plugin, and only for the plugins that were
//! run: [`RecomputeResult::checked`] and [`RecomputeResult::summarized`] list
//! them, so the frontend can replace those plugins' warnings and stats
//! (also when the new list is empty) and keep the others'. Proposals come as
//! a [`ProposalDiff`] plus the full current set.

use std::collections::{BTreeSet, HashMap, HashSet};

use diurna_sdk::{
    Context, Date, FieldRef, Hook, Mode, Proposal, Severity, Stat, Subject, View, ViewKind,
};
use thiserror::Error;

use crate::{
    Batch, CachedProposal, CalendarError, CalendarSource, ContextBuilder, ContextError, HostError,
    ItemOccupancy, Moment, Outcome, PassRequest, ProposalCache, ProposalDiff, RecomputePass,
    Registry, StaleTiming,
};

/// A plugin whose output in this recompute is not fresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StalePlugin {
    /// The plugin id.
    pub plugin: String,
    /// The hooks whose output is stale (plan, check or summarize), in that order.
    pub hooks: Vec<Hook>,
    /// The error of the first stale hook.
    pub error: Option<String>,
}

/// A warning of a rule about an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemWarning {
    /// The plugin whose rule raised it.
    pub plugin: String,
    /// The item id, as in the check context (see [`item_id`](crate::item_id)).
    pub item_id: String,
    /// The field (and row) of the item the warning points at.
    pub field: Option<FieldRef>,
    /// How serious it is.
    pub severity: Severity,
    /// Shown to the user.
    pub message: String,
    /// True if the plugin's `check` failed and this is its last good output.
    pub stale: bool,
}

/// A warning of a rule about a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayWarning {
    /// The plugin whose rule raised it.
    pub plugin: String,
    /// The day, inside the window or the plugin's history ranges.
    pub day: Date,
    /// How serious it is.
    pub severity: Severity,
    /// Shown to the user.
    pub message: String,
    /// True if the plugin's `check` failed and this is its last good output.
    pub stale: bool,
}

/// A warning of a rule about the plugin itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginWarning {
    /// The plugin whose rule raised it (and that it is about).
    pub plugin: String,
    /// How serious it is.
    pub severity: Severity,
    /// Shown to the user.
    pub message: String,
    /// True if the plugin's `check` failed and this is its last good output.
    pub stale: bool,
}

/// The stats of one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginStats {
    /// The plugin id.
    pub plugin: String,
    /// The stat lines.
    pub stats: Vec<Stat>,
    /// True if `summarize` failed and these are its last good lines.
    pub stale: bool,
}

/// What a recompute found out. See the module docs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecomputeResult {
    /// What changed in the proposal cache.
    pub proposals: ProposalDiff,
    /// Every proposal now on offer, all plugins.
    pub current: Vec<CachedProposal>,
    /// The plugins whose proposals were recomputed (planners).
    pub planned: Vec<String>,
    /// The plugins whose stats were recomputed (stats providers).
    pub summarized: Vec<String>,
    /// The plugins whose warnings were recomputed.
    pub checked: Vec<String>,
    /// The warnings about items, of the `checked` plugins.
    pub warnings: Vec<ItemWarning>,
    /// The warnings about days, of the `checked` plugins.
    pub day_warnings: Vec<DayWarning>,
    /// The warnings about plugins, of the `checked` plugins.
    pub plugin_warnings: Vec<PluginWarning>,
    /// The stats of the `summarized` plugins.
    pub stats: Vec<PluginStats>,
    /// Type ids of the standing proposals that were added, updated or
    /// removed, sorted and without duplicates. See the module docs.
    pub standing_types: Vec<String>,
    /// The plugins that returned stale output.
    pub stale: Vec<StalePlugin>,
    /// Extensions whose attachments came from the cache.
    pub stale_timing: Vec<StaleTiming>,
    /// The occupied time of every item of the visible window, proposals
    /// included, with the attachments behind it and a stale flag per
    /// attachment. Empty unless the window was read: a plugin was checked or
    /// the batch set `occupancy` (see
    /// [`occupancy_window`](RecomputeResult::occupancy_window)).
    pub occupancy: Vec<ItemOccupancy>,
    /// The window `occupancy` covers (inclusive dates), or `None` if this
    /// run did not read one: the frontend then keeps the occupancy it has,
    /// and otherwise replaces all of it.
    pub occupancy_window: Option<(Date, Date)>,
}

/// Why a recompute failed. The cache is unchanged unless noted.
#[derive(Debug, Error)]
pub enum RecomputeError {
    /// The pass could not be built, or a plugin vanished.
    #[error(transparent)]
    Context(#[from] ContextError),
    /// Dismissals or accepted items could not be read.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// A plugin was not found.
    #[error(transparent)]
    Host(#[from] HostError),
}

/// Runs `batch`: calls the plugins, updates `cache` and reports what
/// changed. See the module docs for the steps.
///
/// `visible` is the window on screen (inclusive dates); without it no `check`
/// runs. `moment` is the time of the run, for all plugin calls.
///
/// # Errors
///
/// [`RecomputeError`] if the calendar cannot be read or a window is out of
/// range. Plugin failures are not errors; they are in
/// [`RecomputeResult::stale`]. On an error `cache` is unchanged.
pub fn recompute(
    source: &dyn CalendarSource,
    registry: &Registry,
    cache: &mut ProposalCache,
    batch: &Batch,
    moment: Moment,
    visible: Option<(Date, Date)>,
) -> Result<RecomputeResult, RecomputeError> {
    let Selection {
        plan: plan_ids,
        summarize: summarize_ids,
        check: check_ids,
        window,
    } = Selection::of(registry, batch, visible);
    let mut stale = StaleCollector::default();
    let view = visible
        .map(|(from, to)| view_of_window(from, to))
        .unwrap_or_else(|| View::week_of(moment.today));

    // 1. Plan pass.
    let pass = ContextBuilder::new(registry, source).pass_for(
        moment,
        &cache.offered(),
        &PassRequest {
            plan: &plan_ids,
            summarize: &summarize_ids,
            view: Some(view),
            view_window: visible.filter(|_| view.kind == ViewKind::Month),
            check: window,
        },
    )?;
    let mut result = RecomputeResult {
        stale_timing: pass.stale().to_vec(),
        ..RecomputeResult::default()
    };

    // 2. Plan and summarize.
    let plans = plan_all(registry, &pass, &plan_ids, moment.now_ms, &mut stale)?;
    result.stats = summarize_all(
        registry,
        &pass,
        &summarize_ids,
        &view,
        moment.now_ms,
        &mut stale,
    )?;
    result.summarized = summarize_ids.iter().map(|id| (*id).to_owned()).collect();

    // 3. Decisions and cache.
    let decided = read_decisions(source, cache, plans)?;
    let before = standing_type_by_ref(cache);
    let mut next = cache.clone();
    for d in decided {
        result
            .proposals
            .merge(next.apply(d.id, d.outcome, &d.dismissed, &d.accepted));
        result.planned.push(d.id.to_owned());
    }
    result.standing_types = standing_types(&before, &result.proposals);

    // 4. Check.
    let contexts = check_contexts(registry, &pass, &next, window, &mut result)?;
    let checks = run_checks(
        registry,
        contexts,
        &check_ids,
        window,
        moment.now_ms,
        &mut stale,
    )?;
    result.checked = checks.checked;
    result.warnings = checks.items;
    result.day_warnings = checks.days;
    result.plugin_warnings = checks.plugins;

    // 5. Commit.
    *cache = next;
    result.current = cache.all();
    result.stale = stale.finish();
    Ok(result)
}

/// The range on screen the stats are about, derived from the visible window
/// the UI reports. Day and week views report their range plus the day after
/// (the early-morning items of the last column, D29), a month exactly its
/// grid. So a window of one or two days is a day view of its first day, one of
/// three to seven days a week view of the whole window, one of eight days a
/// week view of all but its last day, and a longer one a month view of the
/// calendar month of the grid's middle day, from its 1st to its last day (the
/// grid starts in the month before and ends in the one after, so its own
/// first and last day name no month; the context still holds the items of the
/// whole grid, see [`PassRequest::view_window`]).
pub fn view_of_window(from: Date, to: Date) -> View {
    let days = from.days_until(to) + 1;
    let (kind, start, end) = match days {
        ..=2 => (ViewKind::Day, from, from),
        3..=7 => (ViewKind::Week, from, to),
        8 => (ViewKind::Week, from, to.add_days(-1).unwrap_or(to)),
        _ => {
            let middle = from.add_days(days / 2).unwrap_or(from);
            let (first, last) = month_of(middle);
            (ViewKind::Month, first, last)
        }
    };
    View { kind, start, end }
}

/// The first and the last day of the month `day` is in.
fn month_of(day: Date) -> (Date, Date) {
    let first = day.add_days(-i64::from(day.day()) + 1).unwrap_or(day);
    let (year, month) = (first.year(), first.month());
    let next = if month == 12 {
        Date::new(year + 1, 1, 1)
    } else {
        Date::new(year, month + 1, 1)
    };
    let last = next.ok().and_then(|n| n.add_days(-1).ok()).unwrap_or(first);
    (first, last)
}

/// The part of a batch that takes part in a run.
struct Selection<'a> {
    /// Plugins to plan, in batch order.
    plan: Vec<&'a str>,
    /// Plugins to summarize, in batch order.
    summarize: Vec<&'a str>,
    /// Plugins to check, in batch order.
    check: Vec<&'a str>,
    /// The window the check contexts are built for: the visible one, if
    /// anything is to be checked or the batch asks for the occupancy.
    window: Option<(Date, Date)>,
}

impl<'a> Selection<'a> {
    /// Drops the plugins that are no longer registered.
    fn of(registry: &Registry, batch: &'a Batch, visible: Option<(Date, Date)>) -> Self {
        let known: HashSet<String> = registry.list().into_iter().map(|s| s.id).collect();
        let registered = |ids: &'a [String]| -> Vec<&'a str> {
            ids.iter()
                .map(String::as_str)
                .filter(|id| known.contains(*id))
                .collect()
        };
        let check = registered(&batch.check);
        Selection {
            plan: registered(&batch.plan),
            summarize: registered(&batch.summarize),
            window: visible.filter(|_| !check.is_empty() || batch.occupancy),
            check,
        }
    }
}

/// The result of a plugin's `plan` call in this run.
struct Planned<'a> {
    /// The plugin id.
    id: &'a str,
    /// What `plan` returned, fresh or stale.
    outcome: Outcome<Vec<Proposal>>,
}

/// Step 2a: calls `plan` for each plugin with its plan context. Returns the
/// outcomes in `plan_ids` order and notes stale hooks in `stale`.
fn plan_all<'a>(
    registry: &Registry,
    pass: &RecomputePass,
    plan_ids: &[&'a str],
    now_ms: u64,
    stale: &mut StaleCollector,
) -> Result<Vec<Planned<'a>>, RecomputeError> {
    let mut plans = Vec::new();
    for &id in plan_ids {
        let built = pass.plan_context(id)?;
        let outcome = registry.plan(id, now_ms, &built.context)?;
        if outcome.stale {
            stale.add(id, Hook::Plan, outcome.error.clone());
        }
        plans.push(Planned { id, outcome });
    }
    Ok(plans)
}

/// Step 2b: calls `summarize` for each plugin with its summarize context and
/// the view. Returns the stats in `ids` order and notes stale hooks in
/// `stale`.
fn summarize_all(
    registry: &Registry,
    pass: &RecomputePass,
    ids: &[&str],
    view: &View,
    now_ms: u64,
    stale: &mut StaleCollector,
) -> Result<Vec<PluginStats>, RecomputeError> {
    let mut all_stats = Vec::new();
    for &id in ids {
        let built = pass.summarize_context(id)?;
        let summary = registry.summarize(id, now_ms, &built.context, view)?;
        if summary.stale {
            stale.add(id, Hook::Summarize, summary.error.clone());
        }
        all_stats.push(PluginStats {
            plugin: id.to_owned(),
            stats: summary.value,
            stale: summary.stale,
        });
    }
    Ok(all_stats)
}

/// A plan outcome with the user decisions that apply to it.
struct Decided<'a> {
    /// The plugin id.
    id: &'a str,
    /// What `plan` returned, fresh or stale.
    outcome: Outcome<Vec<Proposal>>,
    /// The proposal keys the user dismissed.
    dismissed: HashSet<String>,
    /// The `(type, key)` sources of items accepted from the plugin's proposals.
    accepted: HashSet<(String, String)>,
}

/// Step 3a: reads the dismissed keys and accepted sources for each plan
/// outcome. A stale outcome stands for the cache's proposals, so their keys
/// are looked up too. Everything is read before the first change to the
/// cache.
fn read_decisions<'a>(
    source: &dyn CalendarSource,
    cache: &ProposalCache,
    plans: Vec<Planned<'a>>,
) -> Result<Vec<Decided<'a>>, CalendarError> {
    plans
        .into_iter()
        .map(|Planned { id, outcome }| {
            let dismissed = source.dismissed(id)?;
            let mut keys: Vec<&str> = outcome.value.iter().map(|p| p.key.as_str()).collect();
            if outcome.stale {
                keys.extend(cache.keys_of(id));
            }
            let accepted = source.accepted_sources(&keys)?;
            Ok(Decided {
                id,
                outcome,
                dismissed,
                accepted,
            })
        })
        .collect()
}

/// The type id of every standing proposal in `cache`, by `(plugin, key)`.
/// All that is left of a removed proposal once the cache has been updated.
fn standing_type_by_ref(cache: &ProposalCache) -> HashMap<(String, String), String> {
    cache
        .standing()
        .into_iter()
        .map(|s| ((s.plugin, s.proposal.key), s.proposal.type_id))
        .collect()
}

/// Step 4a: the check contexts of the run, for every plugin; empty without a
/// `window`. Rules judge this run's standing proposals (`next`): when the run
/// changed any proposal, the contexts and occupancy of the plan pass are out
/// of date and are re-sliced.
///
/// The extensions that fell back to the cache in that re-slice replace
/// `result.stale_timing` (they include those of the plan pass). The pass the
/// contexts come from also gives the run's occupancy (`result.occupancy`).
fn check_contexts(
    registry: &Registry,
    pass: &RecomputePass,
    next: &ProposalCache,
    window: Option<(Date, Date)>,
    result: &mut RecomputeResult,
) -> Result<Vec<(String, Context)>, RecomputeError> {
    let Some(window) = window else {
        return Ok(Vec::new());
    };
    let rebuilt;
    // Ghosts only show in the occupancy, so a changed ghost needs the
    // re-slice too (D39); the diff covers both modes and every change of a
    // standing proposal is in it.
    let used = if result.proposals.is_empty() {
        pass
    } else {
        rebuilt = pass.with_offered(registry, &next.offered())?;
        result.stale_timing = rebuilt.stale().to_vec();
        &rebuilt
    };
    result.occupancy = used.occupancy();
    result.occupancy_window = Some(window);
    Ok(used.check_contexts().contexts)
}

/// What the `check` calls of a run found.
#[derive(Default)]
struct Checks {
    /// The plugins that were checked.
    checked: Vec<String>,
    /// Their warnings about items.
    items: Vec<ItemWarning>,
    /// Their warnings about days.
    days: Vec<DayWarning>,
    /// Their warnings about themselves.
    plugins: Vec<PluginWarning>,
}

/// Step 4b: calls `check` for the plugins of `check_ids` among `contexts`
/// (with the window they were built for), sorts their warnings by subject,
/// and notes stale hooks in `stale`.
fn run_checks(
    registry: &Registry,
    contexts: Vec<(String, Context)>,
    check_ids: &[&str],
    window: Option<(Date, Date)>,
    now_ms: u64,
    stale: &mut StaleCollector,
) -> Result<Checks, RecomputeError> {
    let mut checks = Checks::default();
    for (id, ctx) in contexts {
        if !check_ids.contains(&id.as_str()) {
            continue;
        }
        let outcome = registry.check(&id, now_ms, &ctx, window)?;
        if outcome.stale {
            stale.add(&id, Hook::Check, outcome.error.clone());
        }
        let stale_flag = outcome.stale;
        for w in outcome.value {
            let plugin = id.clone();
            match w.subject {
                Subject::Item(item_id) => checks.items.push(ItemWarning {
                    plugin,
                    item_id,
                    field: w.field,
                    severity: w.severity,
                    message: w.message,
                    stale: stale_flag,
                }),
                Subject::Day(day) => checks.days.push(DayWarning {
                    plugin,
                    day,
                    severity: w.severity,
                    message: w.message,
                    stale: stale_flag,
                }),
                Subject::Plugin => checks.plugins.push(PluginWarning {
                    plugin,
                    severity: w.severity,
                    message: w.message,
                    stale: stale_flag,
                }),
            }
        }
        checks.checked.push(id);
    }
    Ok(checks)
}

/// The type ids of the standing proposals a diff touched. `before` maps
/// `(plugin, key)` of the standing proposals the cache held before it to
/// their type, which is all that is left of a removed one.
fn standing_types(before: &HashMap<(String, String), String>, diff: &ProposalDiff) -> Vec<String> {
    let mut types = BTreeSet::new();
    let was = |plugin: &str, key: &str| before.get(&(plugin.to_owned(), key.to_owned()));
    for c in diff.added.iter().chain(&diff.updated) {
        if c.proposal.mode == Mode::Standing {
            types.insert(c.proposal.type_id.clone());
        }
        if let Some(old) = was(&c.plugin, &c.proposal.key) {
            types.insert(old.clone());
        }
    }
    for r in &diff.removed {
        if let Some(old) = was(&r.plugin, &r.key) {
            types.insert(old.clone());
        }
    }
    types.into_iter().collect()
}

/// Groups stale hooks by plugin.
#[derive(Default)]
struct StaleCollector(Vec<StalePlugin>);

impl StaleCollector {
    /// Notes that `hook` of `plugin` is stale; the first error seen for the
    /// plugin is the one kept.
    fn add(&mut self, plugin: &str, hook: Hook, error: Option<String>) {
        match self.0.iter_mut().find(|s| s.plugin == plugin) {
            Some(entry) => {
                entry.hooks.push(hook);
                if entry.error.is_none() {
                    entry.error = error;
                }
            }
            None => self.0.push(StalePlugin {
                plugin: plugin.to_owned(),
                hooks: vec![hook],
                error,
            }),
        }
    }

    /// The stale plugins, each with its hooks in plan, check, summarize order.
    fn finish(mut self) -> Vec<StalePlugin> {
        for entry in &mut self.0 {
            entry.hooks.sort();
        }
        self.0
    }
}
