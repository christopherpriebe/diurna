//! Building the [`Context`]s hooks are called with, one recompute pass at a
//! time.
//!
//! See "Host architecture" (recompute loop, steps 3 and 4) in
//! `docs/plugin-architecture.md`, and D18, D22 and D24 in
//! `docs/decisions.md`. A recompute asks for several contexts at once:
//! the plan context of every dirty plugin and the check contexts of every
//! plugin. They overlap, and building each separately would read the same
//! days again and ask every extension for the timing of the same items again
//! and again (one health event each time). So the work is split in two.
//!
//! # One pass, end to end
//!
//! [`ContextBuilder::pass`] does the expensive part once, for the union of
//! everything requested:
//!
//! 1. **Requests.** Resolve the plugins asked for into [`PlanRequest`]s
//!    (history window, horizon, settings) and, if a visible window is given,
//!    a [`CheckRequest`] with the settings of all registered plugins.
//! 2. **Ranges.** Turn them into dated, type-filtered ranges, one set for
//!    real items and one for standing proposals (`windows`). The ranges are
//!    merged, so overlapping contexts share one read; days between distant
//!    ranges are not read at all.
//! 3. **Fields.** Read the occurrences of the merged ranges and, in one
//!    batch, their merged plugin fields, giving SDK [`Item`](diurna_sdk::Item)s
//!    (`load`).
//! 4. **Proposals.** Add the caller's standing proposals (and, with a visible
//!    window, ghost ones, for occupancy only) that fall into the
//!    proposal ranges as items (`proposals`).
//! 5. **Occupied.** Ask each extension for timing **once** over all items and
//!    set every item's `occupied` span (see [`apply_occupied`]). A failing
//!    extension is served from the cache and reported by
//!    [`RecomputePass::stale`] instead of failing the pass.
//!
//! The result is a [`RecomputePass`]. Then
//! [`RecomputePass::plan_context`] and [`RecomputePass::check_contexts`]
//! slice contexts out of it; they only filter and clone (`slice`).
//!
//! The builder has no clock: the caller passes a [`Moment`].
//!
//! # What a context contains
//!
//! | Hook | Method | `horizon_end` | Real items | Standing proposals |
//! | --- | --- | --- | --- | --- |
//! | `plan`, `summarize` (D18) | [`RecomputePass::plan_context`] | `today + days_ahead` | of the requested types (D22), starting in `[today - days_back, today + days_ahead]` | of the requested types made by *other* plugins, dated in `[today, today + days_ahead]` |
//! | `check` (D18, D41) | [`RecomputePass::check_contexts`] | `visible_to` | of all types, starting in `[visible_from, visible_to]`, plus the plugin's history request over `[today - days_back, today + days_ahead]` | of all types, dated in `[visible_from, visible_to]`, own included, plus those of the requested types dated in `[today, today + days_ahead]` |
//!
//! Besides the window itself, each context takes items dated the day before
//! the window starts if they run past midnight (D24, see below). A check
//! context also carries the items of the plugin's history request (D41), so
//! a rule can compare the visible weeks with earlier ones; an item that is
//! both in the window and in the history appears once.
//!
//! - **Items.** One per occurrence: a one-off item or detached copy keeps its
//!   stored id, a series occurrence is `<id>@<date>` (see [`item_id`]).
//!   `data` holds the fields of every plugin, with per-day values merged over
//!   series-level ones by the calendar source. `source` is the key of the
//!   proposal the item was accepted from. Items are ordered by date, planned
//!   start and id, proposals among them.
//! - **Proposals as items (D22, D24, D39).** The caller passes the current
//!   proposals of all plugins, standing and ghost, as [`OfferedProposal`]s.
//!   Those of a requested type become items with id
//!   `proposal:<plugin>:<key>`, `source` = the key, the proposal's plan fields
//!   as the proposing plugin's `data`, no actual, and `occupied` computed
//!   like any other item's. Ghost proposals are never in a context. With a
//!   visible window they are also timed, as items of the same shape, and
//!   reported by [`RecomputePass::occupancy`] only (D39), so an extension
//!   that derives time from the proposal's own fields (a warm-up) shows on
//!   the suggestion without rules judging it.
//! - **Own proposals.** A plugin's own standing proposals are left out of its
//!   own plan context (D22 is about *other* plugins' plans; a planner
//!   recomputes its own from history), but other planners and every check
//!   context see them.
//! - **Previous day.** A night that started yesterday evening is still
//!   occupying this morning. Where a window starts, items dated the day
//!   before are included only if their `occupied` span ends after midnight
//!   (`end > 1440`). That holds for real items and proposals alike, at the
//!   start of a history request (`today - days_back`, even with
//!   `days_back = 0`), at the start of the visible window, and, for
//!   proposals, at `today`. Ghost proposals are timed from the day before the
//!   visible window on and kept if they run into it, like the occupancy of
//!   any other item.
//! - **Accepted proposals.** A standing proposal is left out when a real item
//!   of the same type that the pass loaded has its key as `source`. The pass
//!   loads the union window of everything requested, so an accepted item
//!   moved outside it is not seen here; dropping such proposals is the
//!   proposal cache's job (M2-07), this only covers the moment in between.
//! - **Stale timing.** If an extension failed, its cached attachments are used
//!   (shifted along with items that moved, see [`apply_occupied`]) and
//!   [`RecomputePass::stale`] reports it; contexts are always produced.
//! - **Settings.** The plugin's stored settings; ones never set are absent
//!   (the plugin applies its own defaults).
//!
//! # Example
//!
//! One pass for the plan context of a plugin and the check contexts of all,
//! over an in-memory store:
//!
//! ```
//! use diurna_host::{ContextBuilder, LogBuffer, Moment, NativeRuntime, Registry};
//! use diurna_sdk::prelude::*;
//! use diurna_store::{NewItem, Store};
//!
//! struct Gym;
//! impl Plugin for Gym {
//!     const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;
//!
//!     fn describe() -> Info {
//!         Info::new("gym", "Gym", "0.1.0")
//!             .item_type(ItemType::new("workout", "Workout", "#2f9e44"))
//!             .history(["gym/workout"], 7, 7)
//!     }
//! }
//!
//! let today = Date::new(2026, 10, 12)?;
//! let mut store = Store::open_in_memory()?;
//! store.create_item(&NewItem::one_off("gym/workout", "Legs", today, 7 * 60, 45))?;
//! let registry = Registry::new();
//! registry.register(NativeRuntime::<Gym>::with_log_buffer(&LogBuffer::default())?)?;
//!
//! let moment = Moment { today, now: 10 * 60, now_ms: 0 };
//! let pass = ContextBuilder::new(&registry, &store).pass(
//!     moment,
//!     &[],
//!     &["gym"],
//!     Some((today, today)),
//! )?;
//! let plan = pass.plan_context("gym")?;
//! assert_eq!(plan.context.items[0].title, "Legs");
//! assert_eq!(pass.check_contexts().contexts.len(), 1);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod command;
mod load;
mod proposals;
mod slice;
mod windows;

use diurna_core::CoreError;
use std::collections::{hash_map, HashMap};

use diurna_sdk::{
    Collection, Context, Date, Field, Info, Item, Minutes, Proposal, View, MAX_SNAPSHOT_ENTRIES,
};
use thiserror::Error;

use crate::occupied::{apply_occupied, AppliedAttachment, PluginSettings, StaleTiming};
use crate::{CalendarError, CalendarSource, HostError, Registry};

pub use command::CommandContext;
use windows::{Wanted, Windows};

/// The collections a pass has read so far, by id.
type Snapshots = HashMap<String, Collection>;

/// Now, as the host gets it from the app: no clock is read in this crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// The current local date.
    pub today: Date,
    /// The current local time, in minutes from midnight of `today`.
    pub now: Minutes,
    /// The current instant in epoch milliseconds, for health tracking (see
    /// [`Registry`]).
    pub now_ms: u64,
}

/// A proposal on offer and the plugin that made it. Standing proposals feed
/// plan and check contexts, ghost proposals only the occupancy of the
/// visible window (D39).
#[derive(Debug, Clone, PartialEq)]
pub struct OfferedProposal {
    /// The proposing plugin's id.
    pub plugin: String,
    /// The proposal, of either [`Mode`](diurna_sdk::Mode).
    pub proposal: Proposal,
}

/// A plan context with the attachments behind its items.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltContext {
    /// The context to call `plan` or `summarize` with.
    pub context: Context,
    /// The attachments of each of `context.items`, aligned with it.
    pub attachments: Vec<Vec<AppliedAttachment>>,
}

/// The check contexts of all plugins.
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltChecks {
    /// A context per registered plugin, in registration order. They share
    /// the visible window's items and differ in `settings` and in the
    /// history items each plugin asked for (D41).
    pub contexts: Vec<(String, Context)>,
    /// For each context, the attachments of each of its `items`, aligned
    /// with them.
    pub attachments: Vec<Vec<Vec<AppliedAttachment>>>,
}

/// Why a pass could not be built.
#[derive(Debug, Error)]
pub enum ContextError {
    /// The calendar could not be read.
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    /// A requested plugin is unknown.
    #[error(transparent)]
    Host(#[from] HostError),
    /// A date in the request is out of range.
    #[error("date out of range: {0}")]
    Date(#[from] CoreError),
    /// The occurrence a command is invoked on does not exist.
    #[error("no item {item_id} on {date}")]
    NoSuchItem {
        /// The stored item id.
        item_id: String,
        /// The day of the occurrence.
        date: Date,
    },
}

/// One history range of a plugin, resolved against today: the types it names
/// (or all of them) and the dates it covers.
///
/// This is not a `HistoryRange` plus dates, on purpose. `all` caches
/// `HistoryRange::covers_all` (set once in [`ranges_of`]), because `covers`
/// runs for every item against every range of every plugin, and
/// `HistoryRange::covers` would rescan `type_ids` for `"*"` on each call. The
/// ranges built here (the shown view, a plugin's own earlier history) are not
/// `HistoryRange`s at all: they merge or narrow the types, and building a
/// `HistoryRange` for them would allocate per range.
#[derive(Clone)]
struct Range {
    /// The type ids named; unused when `all`.
    types: Vec<String>,
    /// Whether the range names `"*"`: every type.
    all: bool,
    /// First date: `today - days_back`.
    start: Date,
    /// Last date: `today + days_ahead`.
    end: Date,
}

impl Range {
    /// Whether the range covers items of `type_id`.
    fn covers(&self, type_id: &str) -> bool {
        self.all || self.types.iter().any(|t| t == type_id)
    }

    /// The type filter of a [`Wanted`] for this range.
    fn types(&self) -> Option<&[String]> {
        (!self.all).then_some(self.types.as_slice())
    }
}

/// The ranges of `info`'s history request around `today`.
fn ranges_of(info: &Info, today: Date) -> Result<Vec<Range>, ContextError> {
    info.history
        .ranges
        .iter()
        .map(|r| {
            Ok(Range {
                all: r.covers_all(),
                types: r.type_ids.clone(),
                start: today.add_days(-i64::from(r.days_back))?,
                end: today.add_days(i64::from(r.days_ahead))?,
            })
        })
        .collect()
}

/// The settings a plugin sees: the stored values over the defaults its
/// manifest declares for settings nobody set, ordered by key. A setting with
/// neither stays absent, which is how a plugin tells "unset" (it declares no
/// default for those).
pub fn effective_settings(info: &Info, stored: Vec<Field>) -> Vec<Field> {
    let mut settings = stored;
    for def in &info.settings {
        if let Some(default) = &def.default {
            if !settings.iter().any(|f| f.key == def.key) {
                settings.push(Field::new(def.key.clone(), default.clone()));
            }
        }
    }
    settings.sort_by(|a, b| a.key.cmp(&b.key));
    settings
}

/// A plugin whose plan or summarize context was requested.
#[derive(Clone)]
struct ReaderRequest {
    id: String,
    /// Its history ranges (for `summarize`, plus the view over the requested
    /// types).
    ranges: Vec<Range>,
    /// The context's `horizon_end`: `today` plus the widest `days_ahead`.
    horizon_end: Date,
    /// Stored settings over declared defaults.
    settings: Vec<Field>,
    /// Its own proposal keys dismissed in the history window, newest first
    /// (`plan` contexts only).
    dismissed: Vec<String>,
    /// Snapshots of its own collections and those it reads.
    collections: Vec<Collection>,
}

/// A registered plugin whose check context was requested (D41).
#[derive(Clone)]
struct CheckPlugin {
    /// The plugin's id.
    id: String,
    /// Stored settings over declared defaults.
    settings: Vec<Field>,
    /// What it asked to see in `plan`, `summarize` and now `check`.
    ranges: Vec<Range>,
    /// Snapshots of its own collections and those it reads.
    collections: Vec<Collection>,
}

/// The check contexts of all plugins over a visible window.
#[derive(Clone)]
struct CheckRequest {
    visible_from: Date,
    visible_to: Date,
    /// Every registered plugin, in registration order.
    plugins: Vec<CheckPlugin>,
}

impl CheckRequest {
    /// The dates ghost proposals are timed for: the visible window and the
    /// day before it (a ghost can run past midnight into it).
    fn ghost_range(&self) -> Wanted<'static> {
        Wanted {
            from: self.visible_from.add_days(-1).unwrap_or(self.visible_from),
            to: self.visible_to,
            types: None,
        }
    }
}

/// One item of the pass with where it came from.
#[derive(Clone)]
struct PassItem {
    item: Item,
    attachments: Vec<AppliedAttachment>,
    /// The plugin that made the proposal this item stands for; `None` for a
    /// stored item.
    proposer: Option<String>,
    /// True for a ghost proposal (D39): timed, and reported in the
    /// occupancy, but left out of every context.
    ghost: bool,
}

impl PassItem {
    /// A stored item, not yet timed.
    fn real(item: Item) -> Self {
        PassItem {
            item,
            attachments: Vec::new(),
            proposer: None,
            ghost: false,
        }
    }

    /// The item standing for a standing proposal of `proposer`, not yet
    /// timed.
    fn proposal(item: Item, proposer: &str) -> Self {
        PassItem {
            proposer: Some(proposer.to_owned()),
            ..PassItem::real(item)
        }
    }

    /// The item standing for a ghost proposal of `proposer`, not yet timed.
    fn ghost(item: Item, proposer: &str) -> Self {
        PassItem {
            ghost: true,
            ..PassItem::proposal(item, proposer)
        }
    }
}

/// What a pass is built for.
#[derive(Debug, Clone, Copy, Default)]
pub struct PassRequest<'a> {
    /// Plugins whose `plan` context is wanted.
    pub plan: &'a [&'a str],
    /// Plugins whose `summarize` context is wanted.
    pub summarize: &'a [&'a str],
    /// The range on screen the `summarize` contexts cover; the week of today
    /// without one.
    pub view: Option<View>,
    /// The days whose items the `summarize` contexts carry on top of the
    /// history, when that is not the view's own range: a month view's grid
    /// reaches into the neighbouring months, and the plugin is shown the grid's
    /// items but the month as the view. The view's range without one.
    pub view_window: Option<(Date, Date)>,
    /// The visible window `check` contexts are wanted for (of all plugins).
    pub check: Option<(Date, Date)>,
}

/// Starts [`RecomputePass`]es from a [`Registry`] (for timing) and a
/// [`CalendarSource`] (for data).
pub struct ContextBuilder<'a> {
    registry: &'a Registry,
    source: &'a dyn CalendarSource,
}

/// How far back the history ranges of a plugin's own item types reach in a
/// pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HistoryReach {
    /// As the manifest requests.
    AsRequested,
    /// To the earliest stored item of those types, so a migration sees all of
    /// its data (see [`ContextBuilder::migration_context`]).
    ToEarliest,
}

/// Milliseconds in a day, for the dismissal window.
const DAY_MS: u64 = 86_400_000;

impl<'a> ContextBuilder<'a> {
    /// A builder reading timing from `registry` and data from `source`.
    pub fn new(registry: &'a Registry, source: &'a dyn CalendarSource) -> Self {
        ContextBuilder { registry, source }
    }

    /// Loads everything needed for the plan contexts of `plan` (plugin ids)
    /// and, if `check` is `Some((visible_from, visible_to))`, the check
    /// contexts of all plugins, and computes occupied time for it with one
    /// batch per extension. `offered` is every plugin's current proposals,
    /// ghosts included (they are only timed, see the module docs). The steps
    /// are in the module docs. A shorthand for [`ContextBuilder::pass_for`]
    /// without summarize contexts.
    ///
    /// # Errors
    ///
    /// As [`ContextBuilder::pass_for`].
    pub fn pass(
        &self,
        moment: Moment,
        offered: &[OfferedProposal],
        plan: &[&str],
        check: Option<(Date, Date)>,
    ) -> Result<RecomputePass, ContextError> {
        self.pass_for(
            moment,
            offered,
            &PassRequest {
                plan,
                check,
                ..PassRequest::default()
            },
        )
    }

    /// Like [`ContextBuilder::pass`], for the contexts in `request`: plan,
    /// summarize and check.
    ///
    /// # Errors
    ///
    /// [`ContextError::Host`] for an unknown plugin in `plan` or `summarize`,
    /// [`ContextError::Calendar`] if the calendar cannot be read,
    /// [`ContextError::Date`] if a window reaches outside the supported dates.
    pub fn pass_for(
        &self,
        moment: Moment,
        offered: &[OfferedProposal],
        request: &PassRequest<'_>,
    ) -> Result<RecomputePass, ContextError> {
        self.pass_with(moment, offered, request, HistoryReach::AsRequested)
    }

    /// [`ContextBuilder::pass_for`]; with [`HistoryReach::ToEarliest`] the
    /// history ranges of the `plan` contexts for the plugin's own item types
    /// start at the earliest stored item of those types (see
    /// [`ContextBuilder::migration_context`]).
    fn pass_with(
        &self,
        moment: Moment,
        offered: &[OfferedProposal],
        request: &PassRequest<'_>,
        reach: HistoryReach,
    ) -> Result<RecomputePass, ContextError> {
        let mut snapshots = Snapshots::default();
        let plans = request
            .plan
            .iter()
            .map(|&id| self.reader_request(moment, id, None, reach, &mut snapshots))
            .collect::<Result<Vec<_>, _>>()?;
        let view = request.view.unwrap_or_else(|| View::week_of(moment.today));
        let shown = request.view_window.unwrap_or((view.start, view.end));
        let summaries = request
            .summarize
            .iter()
            .map(|&id| {
                self.reader_request(
                    moment,
                    id,
                    Some(shown),
                    HistoryReach::AsRequested,
                    &mut snapshots,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let check = request
            .check
            .map(|(from, to)| self.check_request(moment.today, from, to, &mut snapshots))
            .transpose()?;
        let timing_settings = self.timing_settings()?;

        let windows = Windows::new(moment.today, &plans, &summaries, check.as_ref())?;
        let (items, stale) = if windows.items.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            self.load_and_time(moment, offered, &windows, check.as_ref(), &timing_settings)?
        };
        Ok(RecomputePass {
            moment,
            items,
            plans,
            summaries,
            check,
            timing_settings,
            stale,
        })
    }

    /// Steps 3 to 5 of a pass (see the module docs): reads the items of the
    /// merged `windows`, adds the offered proposals, sorts everything into
    /// context order and times it. Also returns the extensions served from
    /// the cache.
    fn load_and_time(
        &self,
        moment: Moment,
        offered: &[OfferedProposal],
        windows: &Windows<'_>,
        check: Option<&CheckRequest>,
        timing_settings: &PluginSettings,
    ) -> Result<(Vec<PassItem>, Vec<StaleTiming>), ContextError> {
        let mut items = load::load_items(self.source, &windows.items)?;
        let ghost_range = check.map(CheckRequest::ghost_range);
        proposals::add_proposals(&mut items, offered, &windows.proposals, ghost_range);
        items.sort_by(|a, b| {
            let key = |i: &PassItem| (i.item.date, i.item.planned.start);
            (key(a), &a.item.id).cmp(&(key(b), &b.item.id))
        });
        let stale = self.apply_timing(moment.now_ms, &mut items, timing_settings)?;
        Ok((items, stale))
    }

    /// The request of a plan context (`shown` is `None`) or a summarize
    /// context: the history ranges, and for a summarize context one more
    /// range, the days `shown` (the view's, or the grid's around it, see
    /// [`PassRequest::view_window`]) over every type the history names.
    fn reader_request(
        &self,
        moment: Moment,
        id: &str,
        shown: Option<(Date, Date)>,
        reach: HistoryReach,
        snapshots: &mut Snapshots,
    ) -> Result<ReaderRequest, ContextError> {
        let info = self.registry.info(id)?;
        let mut ranges = ranges_of(&info, moment.today)?;
        let horizon_end = ranges.iter().map(|r| r.end).max().unwrap_or(moment.today);
        let dismissed = if shown.is_none() {
            self.dismissed_in_history(moment, id, &ranges)?
        } else {
            Vec::new()
        };
        if reach == HistoryReach::ToEarliest {
            ranges.extend(self.own_history(&info, &ranges)?);
        }
        if let Some((start, end)) = shown {
            ranges.push(Range {
                all: ranges.iter().any(|r| r.all),
                types: ranges.iter().flat_map(|r| r.types.clone()).collect(),
                start,
                end,
            });
        }
        Ok(ReaderRequest {
            id: id.to_owned(),
            ranges,
            horizon_end,
            settings: effective_settings(&info, self.source.settings(id)?),
            dismissed,
            collections: self.snapshots_for(id, snapshots)?,
        })
    }

    /// The extra ranges that make `ranges` reach back to the earliest stored
    /// item of the plugin's own item types: one per range that covers some of
    /// them and starts later, over just those types, with the same end.
    fn own_history(&self, info: &Info, ranges: &[Range]) -> Result<Vec<Range>, ContextError> {
        let own: Vec<String> = info.item_types.iter().map(|t| t.id.clone()).collect();
        let Some(earliest) = self.source.earliest_date(&own)? else {
            return Ok(Vec::new());
        };
        Ok(ranges
            .iter()
            .filter(|r| earliest < r.start)
            .filter_map(|r| {
                let types: Vec<String> = own.iter().filter(|t| r.covers(t)).cloned().collect();
                (!types.is_empty()).then_some(Range {
                    types,
                    all: false,
                    start: earliest,
                    end: r.end,
                })
            })
            .collect())
    }

    /// The keys of `id`'s proposals the user dismissed within the span of its
    /// history `ranges` back from today, newest first.
    fn dismissed_in_history(
        &self,
        moment: Moment,
        id: &str,
        ranges: &[Range],
    ) -> Result<Vec<String>, ContextError> {
        let back = ranges
            .iter()
            .map(|r| moment.today.days_until(r.start).unsigned_abs())
            .max()
            .unwrap_or(0);
        // Local midnight is taken as `now` minus the minutes since it, and
        // a day as 24 hours, so across a DST change the window is off by up
        // to an hour; accepted (the keys come newest first, so only the
        // oldest edge is fuzzy).
        let midnight = moment
            .now_ms
            .saturating_sub(u64::from(moment.now.max(0).unsigned_abs()) * 60_000);
        let since = midnight.saturating_sub(back * DAY_MS);
        Ok(self
            .source
            .dismissed_since(id, since, diurna_sdk::MAX_ENTRIES)?)
    }

    /// The request of the check contexts of all registered plugins over the
    /// visible window `visible_from..=visible_to`.
    fn check_request(
        &self,
        today: Date,
        visible_from: Date,
        visible_to: Date,
        snapshots: &mut Snapshots,
    ) -> Result<CheckRequest, ContextError> {
        let mut plugins = Vec::new();
        for status in self.registry.list() {
            let info = self.registry.info(&status.id)?;
            let ranges = ranges_of(&info, today)?;
            plugins.push(CheckPlugin {
                settings: effective_settings(&info, self.source.settings(&status.id)?),
                ranges,
                collections: self.snapshots_for(&status.id, snapshots)?,
                id: status.id,
            });
        }
        Ok(CheckRequest {
            visible_from,
            visible_to,
            plugins,
        })
    }

    /// The collection snapshots of plugin `id`'s contexts: its own, then the
    /// ones it reads that are installed (see
    /// [`Registry::visible_collections`]), each cut to
    /// [`MAX_SNAPSHOT_ENTRIES`] entries and marked incomplete if it was.
    /// `snapshots` keeps what the pass already read, so a collection owned by
    /// one plugin and read by others is read once.
    fn snapshots_for(
        &self,
        id: &str,
        snapshots: &mut Snapshots,
    ) -> Result<Vec<Collection>, ContextError> {
        let mut out = Vec::new();
        for id in self.registry.visible_collections(id)? {
            let snapshot = match snapshots.entry(id) {
                hash_map::Entry::Occupied(held) => held.into_mut(),
                hash_map::Entry::Vacant(slot) => {
                    let (entries, complete) = self
                        .source
                        .collection_entries(slot.key(), MAX_SNAPSHOT_ENTRIES)?;
                    let id = slot.key().clone();
                    slot.insert(Collection {
                        id,
                        entries,
                        complete,
                    })
                }
            };
            out.push(snapshot.clone());
        }
        Ok(out)
    }

    /// The settings (defaults merged in) of every plugin that has extensions:
    /// what `timing` is called with.
    fn timing_settings(&self) -> Result<PluginSettings, ContextError> {
        let mut all = PluginSettings::new();
        for status in self.registry.list() {
            let Ok(info) = self.registry.info(&status.id) else {
                continue;
            };
            if !info.extensions.is_empty() {
                all.insert(
                    status.id.clone(),
                    effective_settings(&info, self.source.settings(&status.id)?),
                );
            }
        }
        Ok(all)
    }

    /// Sets `occupied` on all `items` and keeps their attachments with them.
    /// Returns the extensions that were served from the cache.
    fn apply_timing(
        &self,
        now_ms: u64,
        items: &mut [PassItem],
        settings: &PluginSettings,
    ) -> Result<Vec<StaleTiming>, HostError> {
        // `apply_occupied` works on a plain slice of items.
        let mut plain: Vec<Item> = items.iter().map(|i| i.item.clone()).collect();
        let occupancy = apply_occupied(self.registry, now_ms, &mut plain, settings)?;
        for ((slot, item), attachments) in items.iter_mut().zip(plain).zip(occupancy.attachments) {
            slot.item = item;
            slot.attachments = attachments;
        }
        Ok(occupancy.stale)
    }
}

/// The calendar, loaded and timed once, ready to be sliced into contexts.
/// See the module docs; made by [`ContextBuilder::pass`].
pub struct RecomputePass {
    moment: Moment,
    /// Every item any requested context may need, in the order contexts
    /// list them.
    items: Vec<PassItem>,
    plans: Vec<ReaderRequest>,
    summaries: Vec<ReaderRequest>,
    check: Option<CheckRequest>,
    /// The settings `timing` was called with, kept for the items that are
    /// timed later (see `with_offered`).
    timing_settings: PluginSettings,
    stale: Vec<StaleTiming>,
}

impl RecomputePass {
    /// Extensions whose attachments came from the cache in this pass.
    pub fn stale(&self) -> &[StaleTiming] {
        &self.stale
    }
}
