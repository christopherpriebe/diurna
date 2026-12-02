//! The [`Scheduler`]: which plugins to recompute, and when.
//!
//! See "Host architecture" (recompute loop, step 2) in
//! `docs/plugin-architecture.md`, and the crate docs for how the scheduler,
//! [`recompute`](crate::recompute) and the app fit together. The scheduler is
//! a pure state machine. It starts no thread or timer and reads no clock: the
//! app reports changes with the time they happened (`now_ms`, epoch
//! milliseconds) and asks [`Scheduler::due`] with the current time, e.g. from
//! a timer set to [`Scheduler::next_due_ms`]. What it hands out is a
//! [`Batch`] for [`recompute`](crate::recompute).
//!
//! ```
//! use diurna_host::{Change, Scheduler};
//! use diurna_sdk::prelude::*;
//!
//! let mut scheduler = Scheduler::default(); // 150 ms of quiet
//! scheduler.register(
//!     &Info::new("gym", "Gym", "0.1.0")
//!         .hooks([Hook::Plan, Hook::Check])
//!         .history(["gym/workout"], 7, 7),
//! );
//!
//! scheduler.on_change(&Change::item(["gym/workout"]), 1_000);
//! scheduler.on_change(&Change::item(["gym/workout"]), 1_100); // same burst
//! assert_eq!(scheduler.next_due_ms(), Some(1_250));
//! assert!(scheduler.due(1_249).is_none());
//!
//! let batch = scheduler.due(1_250).unwrap();
//! assert_eq!(batch.plan, ["gym"]);
//! assert_eq!(batch.check, ["gym"]);
//! assert!(batch.summarize.is_empty()); // gym declares no `Summarize` hook
//! assert!(!scheduler.is_dirty());
//! ```
//!
//! # Marking plugins dirty
//!
//! Each plugin is registered with what the rule needs from its manifest (a
//! `Profile`): the types its history request names (or all of them, for
//! `"*"`) and the hooks it declares. Only declared hooks are scheduled: a
//! plugin without `Check` never gets a `check` call, one without `Plan` never
//! a `plan` call, one without `Summarize` never a `summarize` call. Three sets
//! are kept, because not everything needs everything (D25, D48, D54):
//!
//! | Event | `plan` set | `summarize` set | `check` set |
//! | --- | --- | --- | --- |
//! | Item change touching types `T` ([`ChangeKind::Item`]) | planners whose history request names a type in `T` | stats providers whose history request names one | every checker |
//! | Visible window changed ([`Scheduler::on_visible_window`]) | none (plans do not depend on what is on screen) | every stats provider (the view moved) | every checker |
//! | Collection change of `c` ([`ChangeKind::Collection`]) | the owner of `c` and the plugins that `read` it, if planners | likewise, if stats providers | likewise, if checkers |
//! | Settings change of `p` ([`ChangeKind::Settings`]) | `p`, if it is a planner; if `p` has extensions, also the planners reading the types they apply to | `p`, if it provides stats; likewise for extensions | `p`, if it is a checker; if `p` has extensions, every checker |
//! | Standing proposals changed ([`Scheduler::on_recomputed`]) | planners whose history request names a changed type | stats providers likewise | every checker that did not already check in that recompute |
//! | [`Scheduler::mark_all`] | all planners | all stats providers | every checker |
//! | [`Scheduler::requeue`] | the batch's | the batch's | the batch's |
//!
//! The occupancy of the visible window is a fourth, plugin-less flag
//! ([`Batch::occupancy`]). [`Scheduler::mark_all`], the requeue of a batch that
//! had it and a settings change of a plugin with extensions set it. So does
//! every item change, changed visible window and feedback round, when some
//! registered plugin has extensions. The window and its occupancy are then
//! recomputed even in a host where no plugin declares `Check`. (A checker's
//! run reads the window and reports the occupancy as well.)
//!
//! Extensions do not make a plugin dirty: timing runs on every pass for
//! every item, so a plugin with extensions needs no re-plan of its own.
//!
//! Plugins that were never registered, or unregistered since, are not in a
//! batch.
//!
//! # Standing feedback
//!
//! A planner's standing proposals are items to the other planners that read
//! their type (D22). When a recompute added, updated or removed some,
//! [`RecomputeResult::standing_types`] names their types and
//! [`Scheduler::on_recomputed`] marks the readers for planning, and the
//! checkers that did not run in that recompute (those in
//! [`RecomputeResult::checked`] already judged the new proposals) for
//! checking. It does not go through [`Scheduler::on_change`]: feedback marks
//! only those plugins. It converges when the readers' next plan changes no
//! standing proposal. Planners that react to each other forever (A avoids
//! B's proposal and B avoids A's) are stopped by a hop limit: after
//! [`MAX_FEEDBACK_HOPS`] (3) feedback rounds without an external event,
//! `on_recomputed` marks nothing and
//! [`Scheduler::feedback_limit_reached`] says so (the app should log it).
//! The external events that start the count again are `on_change`,
//! `mark_all` and `requeue`. A changed visible window does not: it gives the
//! planners no new input.
//!
//! # What the app calls
//!
//! - [`Scheduler::mark_all`] on start, after a plugin is re-enabled and when
//!   the day changes (plans are relative to today).
//! - [`Scheduler::on_change`] and [`Scheduler::on_visible_window`] as the
//!   user edits and navigates.
//! - [`Scheduler::requeue`] with the batch when a recompute failed with an
//!   error, so the work is not lost. It also starts a backoff: the batch is
//!   not handed out again at once (see "Retrying").
//! - [`Scheduler::on_recomputed`] with every successful result. Besides the
//!   feedback, this ends the backoff, even when the result marks nothing.
//!
//! # Debounce
//!
//! Every event that marks something dirty restarts the quiet period.
//! [`Scheduler::due`] returns the batch only once `debounce_ms` (default
//! [`DEFAULT_DEBOUNCE_MS`], 150) have passed since the last such event, so a
//! burst of edits is one recompute. A change that marks nothing (the visible
//! window set to what it already is, a settings change of an unknown plugin)
//! does not restart it. The wait is capped: a batch is due at the latest
//! [`DEFAULT_MAX_WAIT_MS`] (1 s, see [`Scheduler::with_max_wait_ms`]) after
//! the first event of its burst, however long the burst goes on.
//!
//! # Retrying
//!
//! A recompute that fails because of the store or the host would fail again at
//! once, so [`Scheduler::requeue`] makes the batch wait. The wait grows with
//! each failure in a row: [`RETRY_BASE_MS`] (500 ms) after the first, then
//! 1 s, 2 s, 4 s and so on, at most [`RETRY_CAP_MS`] (60 s) from the 8th on,
//! counted from the call. [`Scheduler::next_due_ms`] and [`Scheduler::due`]
//! respect it, and the maximum wait does not shorten it. Nothing else does
//! either: changes, a moved window and [`Scheduler::mark_all`] still mark
//! plugins dirty and restart the quiet period (the failure comes from the
//! store or the host, not from what changed), but what they marked is handed
//! out with the batch at the retry time, and the cap bounds how stale results
//! get. [`Scheduler::due`] and [`Scheduler::unregister`] leave the backoff
//! alone, so it carries across due/requeue cycles. Only a successful
//! recompute ends it: [`Scheduler::on_recomputed`] resets the count (see
//! [`Scheduler::consecutive_failures`]) and the retry time, whatever the
//! result holds.
//!
//! # State
//!
//!
//! | Field | Meaning | Set by | Cleared by |
//! | --- | --- | --- | --- |
//! | `dirty_plan`, `dirty_summarize`, `dirty_check` | Plugin ids waiting to be planned / summarized / checked | the events in the table above | [`Scheduler::due`] (all emptied), [`Scheduler::unregister`] (one id) |
//! | `dirty_occupancy` | The window's occupancy must be recomputed whatever the checkers do | `mark_all`, `requeue`, settings of a plugin with extensions; item changes, a changed window and feedback rounds while some plugin has extensions | [`Scheduler::due`] |
//! | `last_change_ms` | Time of the last event that marked something; the quiet period runs from it | every marking event | `due`; `unregister` when nothing is left dirty |
//! | `first_change_ms` | Time of the first marking event of the burst; the maximum wait runs from it | the first marking event after a clean state (later ones leave it) | as `last_change_ms` |
//! | `feedback_hops` | Feedback rounds since the last external event | `on_recomputed`, when it marks something (+1) | `on_change`, `mark_all`, `requeue` |
//! | `feedback_limited` | The last feedback was refused at the hop limit | `on_recomputed`, at the limit | as `feedback_hops` |
//! | `visible` | The window last reported | `on_visible_window` | never |
//! | `consecutive_failures` | Failed recomputes since the last success | `requeue` (+1, saturating, even for an empty batch) | `on_recomputed`, with any result |
//! | `retry_at_ms` | No batch is handed out before this time | `requeue`: `now_ms` + the backoff for the new count | `on_recomputed`, with any result |
//!
//! [`Scheduler::next_due_ms`] is `max(min(last_change_ms + debounce_ms,
//! first_change_ms + max_wait_ms), retry_at_ms)` while anything is dirty (the
//! `retry_at_ms` term only when it is set), and `None` when nothing is.

use std::collections::{BTreeSet, HashSet};

use diurna_sdk::{Date, ExtensionDef, HistoryRange, Hook, Info};

use crate::RecomputeResult;

/// The default quiet period before a batch is due, in milliseconds.
pub const DEFAULT_DEBOUNCE_MS: u64 = 150;

/// The default longest wait from the first change of a burst, in
/// milliseconds.
pub const DEFAULT_MAX_WAIT_MS: u64 = 1_000;

/// The wait after the first failed recompute, in milliseconds; it doubles
/// with each failure in a row up to [`RETRY_CAP_MS`].
pub const RETRY_BASE_MS: u64 = 500;

/// The longest wait after a failed recompute, in milliseconds.
pub const RETRY_CAP_MS: u64 = 60_000;

/// How many times in a row [`Scheduler::on_recomputed`] marks plugins
/// without an external event in between.
pub const MAX_FEEDBACK_HOPS: u32 = 3;

/// What kind of change happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeKind {
    /// An item, or data on it (an actual, a plugin field, a note), was
    /// added, edited, moved or removed. `type_ids` names the types involved
    /// (for a move or retype, both the old and the new one).
    Item,
    /// The setting of the plugin with this id changed.
    Settings(String),
    /// An entry of the collection with this full id was added, edited,
    /// deleted or moved.
    Collection(String),
}

/// A change to the calendar the scheduler should react to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The item types touched; ignored for [`ChangeKind::Settings`].
    pub type_ids: Vec<String>,
    /// What happened.
    pub kind: ChangeKind,
}

impl Change {
    /// A change to items of the given types.
    pub fn item<I, S>(type_ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Change {
            type_ids: type_ids.into_iter().map(Into::into).collect(),
            kind: ChangeKind::Item,
        }
    }

    /// A change to the entries of the collection `id` (`<plugin>/<local>`).
    pub fn collection(id: impl Into<String>) -> Self {
        Change {
            type_ids: Vec::new(),
            kind: ChangeKind::Collection(id.into()),
        }
    }

    /// A change to the settings of `plugin`.
    pub fn settings(plugin: impl Into<String>) -> Self {
        Change {
            type_ids: Vec::new(),
            kind: ChangeKind::Settings(plugin.into()),
        }
    }
}

/// The plugins to recompute, in registration order. See the module docs for
/// how they are chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    /// Plugins to call `plan` on.
    pub plan: Vec<String>,
    /// Plugins to call `summarize` on.
    pub summarize: Vec<String>,
    /// Plugins to call `check` on.
    pub check: Vec<String>,
    /// Whether the occupied time of the visible window must be recomputed even
    /// if no plugin is to be checked: [`recompute`](crate::recompute) then
    /// reads the window and reports the occupancy, so the frontend does not
    /// depend on some plugin declaring `Check`.
    pub occupancy: bool,
}

impl Batch {
    /// Whether nothing is to be recomputed.
    pub fn is_empty(&self) -> bool {
        self.plan.is_empty()
            && self.summarize.is_empty()
            && self.check.is_empty()
            && !self.occupancy
    }
}

/// What the dirty rule needs to know about a plugin.
#[derive(Debug, Clone)]
struct Profile {
    /// The plugin id.
    id: String,
    /// Types named in the history request.
    history: HashSet<String>,
    /// Whether the history request names `"*"`: every type. Cached from
    /// `HistoryRange::covers_all` at registration, because `reads` runs for
    /// every changed item of every edit and `covers` on the ranges would scan
    /// each range's type list per call, where `history` is a hashed lookup.
    history_all: bool,
    /// Whether the plugin declares the `Plan` hook.
    planner: bool,
    /// Whether the plugin declares the `Summarize` hook.
    stats: bool,
    /// Whether the plugin declares the `Check` hook.
    checker: bool,
    /// The types its extensions apply to.
    extends: HashSet<String>,
    /// Whether an extension applies to `"*"`: every type. Cached from
    /// `ExtensionDef::applies_to_all` at registration, so the dirty rule
    /// reads a flag instead of scanning the extensions on each mark.
    extends_all: bool,
    /// The ids of the collections the plugin owns.
    collections: HashSet<String>,
    /// The ids of the collections it reads.
    reads_collections: HashSet<String>,
}

impl Profile {
    /// Whether the plugin has extensions: they change the occupied time of
    /// the items they apply to.
    fn has_extensions(&self) -> bool {
        self.extends_all || !self.extends.is_empty()
    }

    /// Whether the plugin's history request covers any of `type_ids`.
    fn reads(&self, type_ids: &[String]) -> bool {
        !type_ids.is_empty()
            && (self.history_all || type_ids.iter().any(|t| self.history.contains(t)))
    }
}

/// Dirty tracking and debounce. See the module docs.
#[derive(Debug, Clone)]
pub struct Scheduler {
    debounce_ms: u64,
    max_wait_ms: u64,
    /// Registered plugins, in registration order.
    profiles: Vec<Profile>,
    dirty_plan: BTreeSet<String>,
    dirty_summarize: BTreeSet<String>,
    dirty_check: BTreeSet<String>,
    /// Whether the occupancy of the window is out of date whatever the
    /// checkers do (see [`Batch::occupancy`]).
    dirty_occupancy: bool,
    /// When something was last marked dirty.
    last_change_ms: Option<u64>,
    /// When the current burst started: the first mark after a clean state.
    first_change_ms: Option<u64>,
    /// The window last reported with [`Scheduler::on_visible_window`].
    visible: Option<(Date, Date)>,
    /// Feedback rounds since the last external event.
    feedback_hops: u32,
    /// Whether the last feedback was refused for reaching the limit.
    feedback_limited: bool,
    /// Failed recomputes ([`Scheduler::requeue`] calls) since the last
    /// success ([`Scheduler::on_recomputed`]).
    consecutive_failures: u32,
    /// Not before this time is a batch handed out: the end of the backoff
    /// after the last failure.
    retry_at_ms: Option<u64>,
}

impl Default for Scheduler {
    fn default() -> Self {
        Scheduler::new(DEFAULT_DEBOUNCE_MS)
    }
}

impl Scheduler {
    /// A scheduler with no plugins that waits `debounce_ms` of quiet.
    pub fn new(debounce_ms: u64) -> Self {
        Scheduler {
            debounce_ms,
            max_wait_ms: DEFAULT_MAX_WAIT_MS,
            profiles: Vec::new(),
            dirty_plan: BTreeSet::new(),
            dirty_summarize: BTreeSet::new(),
            dirty_check: BTreeSet::new(),
            dirty_occupancy: false,
            last_change_ms: None,
            first_change_ms: None,
            visible: None,
            feedback_hops: 0,
            feedback_limited: false,
            consecutive_failures: 0,
            retry_at_ms: None,
        }
    }

    /// Sets the longest wait from the first change of a burst (default
    /// [`DEFAULT_MAX_WAIT_MS`]).
    #[must_use]
    pub fn with_max_wait_ms(mut self, max_wait_ms: u64) -> Self {
        self.max_wait_ms = max_wait_ms;
        self
    }

    /// The quiet period, in milliseconds.
    pub fn debounce_ms(&self) -> u64 {
        self.debounce_ms
    }

    /// Makes the scheduler know the plugin described by `info`: its history
    /// request and the hooks it declares decide when it is scheduled (see the
    /// module docs). Registering an id again replaces its profile and keeps
    /// its place. Does not mark anything dirty; call [`Scheduler::mark_all`]
    /// after loading plugins.
    pub fn register(&mut self, info: &Info) {
        let ranges = &info.history.ranges;
        let profile = Profile {
            id: info.id.clone(),
            history: ranges.iter().flat_map(|r| r.type_ids.clone()).collect(),
            history_all: ranges.iter().any(HistoryRange::covers_all),
            planner: info.provides(Hook::Plan),
            stats: info.provides(Hook::Summarize),
            checker: info.provides(Hook::Check),
            extends: info
                .extensions
                .iter()
                .flat_map(|e| e.applies_to.clone())
                .collect(),
            extends_all: info.extensions.iter().any(ExtensionDef::applies_to_all),
            collections: info.collections.iter().map(|c| c.id.clone()).collect(),
            reads_collections: info.reads.iter().cloned().collect(),
        };
        match self.profiles.iter_mut().find(|p| p.id == profile.id) {
            Some(slot) => *slot = profile,
            None => self.profiles.push(profile),
        }
    }

    /// Forgets a plugin and anything pending for it.
    pub fn unregister(&mut self, id: &str) {
        self.profiles.retain(|p| p.id != id);
        self.dirty_plan.remove(id);
        self.dirty_summarize.remove(id);
        self.dirty_check.remove(id);
        if self.is_clean() {
            self.last_change_ms = None;
            self.first_change_ms = None;
        }
    }

    /// Records a change at `now_ms` and marks plugins dirty.
    pub fn on_change(&mut self, change: &Change, now_ms: u64) {
        self.reset_feedback();
        let marked = match &change.kind {
            ChangeKind::Item => {
                let readers = self.mark_readers(&change.type_ids, true);
                self.mark_occupancy() | readers
            }
            ChangeKind::Settings(plugin) => self.mark_plugin(plugin),
            ChangeKind::Collection(id) => self.mark_collection_users(id),
        };
        // Selecting plugins that are dirty already still continues the
        // burst, so the quiet period restarts.
        self.touch(now_ms, marked);
    }

    /// Marks the occupancy of the window out of date if any registered plugin
    /// has extensions (nothing else changes the occupied time). Returns whether
    /// it did.
    fn mark_occupancy(&mut self) -> bool {
        let extended = self.profiles.iter().any(Profile::has_extensions);
        self.dirty_occupancy |= extended;
        extended
    }

    /// Marks the planners and stats providers that read any of `type_ids`,
    /// and with `checkers` every checker. Returns whether anything was
    /// marked.
    fn mark_readers(&mut self, type_ids: &[String], checkers: bool) -> bool {
        self.mark_readers_of(type_ids, false, checkers)
    }

    /// Like [`Scheduler::mark_readers`]; with `all_types` every planner and
    /// stats provider counts as reading.
    fn mark_readers_of(&mut self, type_ids: &[String], all_types: bool, checkers: bool) -> bool {
        let mut marked = false;
        for p in &self.profiles {
            if all_types || p.reads(type_ids) {
                if p.planner {
                    self.dirty_plan.insert(p.id.clone());
                    marked = true;
                }
                if p.stats {
                    self.dirty_summarize.insert(p.id.clone());
                    marked = true;
                }
            }
            if checkers && p.checker {
                self.dirty_check.insert(p.id.clone());
                marked = true;
            }
        }
        marked
    }

    /// Marks, for every hook it declares, each plugin that owns or reads the
    /// collection `id`: its entries are part of their contexts. Returns
    /// whether anything was marked.
    fn mark_collection_users(&mut self, id: &str) -> bool {
        let mut marked = false;
        for p in &self.profiles {
            if !(p.collections.contains(id) || p.reads_collections.contains(id)) {
                continue;
            }
            if p.planner {
                self.dirty_plan.insert(p.id.clone());
                marked = true;
            }
            if p.stats {
                self.dirty_summarize.insert(p.id.clone());
                marked = true;
            }
            if p.checker {
                self.dirty_check.insert(p.id.clone());
                marked = true;
            }
        }
        marked
    }

    /// Marks plugin `id` for every hook it declares (its settings changed).
    /// If it has extensions, the settings are inputs of their `timing`, so
    /// the occupied time of the items they apply to changes: the planners and
    /// stats providers that read those types and every checker (they judge
    /// the occupied time, and the check pass also reports the occupancy) are
    /// marked too.
    fn mark_plugin(&mut self, id: &str) -> bool {
        let Some(p) = self.profiles.iter().find(|p| p.id == id) else {
            return false;
        };
        let (planner, stats, checker) = (p.planner, p.stats, p.checker);
        let extends_any = p.has_extensions();
        if extends_any {
            let types: Vec<String> = p.extends.iter().cloned().collect();
            let all_types = p.extends_all;
            self.mark_readers_of(&types, all_types, true);
            self.dirty_occupancy = true;
        }
        if planner {
            self.dirty_plan.insert(id.to_owned());
        }
        if stats {
            self.dirty_summarize.insert(id.to_owned());
        }
        if checker {
            self.dirty_check.insert(id.to_owned());
        }
        extends_any || planner || stats || checker
    }

    /// Reports a finished recompute: if it changed standing proposals, the
    /// planners that read their types are marked for planning and the
    /// checkers that did not run in it for checking (see "Standing feedback"
    /// in the module docs). After [`MAX_FEEDBACK_HOPS`] rounds in a row
    /// without an external event it marks nothing and sets
    /// [`Scheduler::feedback_limit_reached`].
    ///
    /// Every successful result ends the retry backoff, whether or not it
    /// marks anything: the failure count returns to 0 and the retry time is
    /// forgotten.
    pub fn on_recomputed(&mut self, result: &RecomputeResult, now_ms: u64) {
        self.consecutive_failures = 0;
        self.retry_at_ms = None;
        if result.standing_types.is_empty() {
            return;
        }
        if self.feedback_hops >= MAX_FEEDBACK_HOPS {
            self.feedback_limited = true;
            return;
        }
        let mut marked = self.mark_readers(&result.standing_types, false);
        // Ghost proposals are timed for the occupancy too (D39).
        marked |= self.mark_occupancy();
        for p in &self.profiles {
            if p.checker && !result.checked.contains(&p.id) {
                self.dirty_check.insert(p.id.clone());
                marked = true;
            }
        }
        if marked {
            self.feedback_hops += 1;
            self.touch(now_ms, true);
        }
    }

    /// Whether the last [`Scheduler::on_recomputed`] refused to mark plugins
    /// because the feedback hop limit was reached. Cleared by the next
    /// external event.
    pub fn feedback_limit_reached(&self) -> bool {
        self.feedback_limited
    }

    /// Puts a batch back, e.g. after its recompute failed with an error, and
    /// restarts the quiet period. Plugins unregistered since are dropped.
    ///
    /// Each call is one more failure in a row, even with an empty batch: the
    /// batch is not handed out again before [`RETRY_BASE_MS`] doubled for
    /// each earlier failure (500 ms, 1 s, 2 s, ... up to [`RETRY_CAP_MS`])
    /// have passed since this call. See "Retrying" in the module docs.
    ///
    /// Like any external event this starts the feedback count again. That is
    /// harmless: a failed recompute committed nothing and was never passed to
    /// [`Scheduler::on_recomputed`], so it was no feedback round and cannot be
    /// part of a feedback cycle. A cycle that keeps failing never reaches
    /// `on_recomputed`; one that recovers gets at most [`MAX_FEEDBACK_HOPS`]
    /// more rounds per failure, so the loop still ends.
    pub fn requeue(&mut self, batch: &Batch, now_ms: u64) {
        self.consecutive_failures = self.consecutive_failures.saturating_add(1);
        self.retry_at_ms = Some(now_ms.saturating_add(self.retry_delay_ms()));
        self.reset_feedback();
        let mut marked = batch.occupancy;
        self.dirty_occupancy |= batch.occupancy;
        for p in &self.profiles {
            if batch.plan.contains(&p.id) {
                self.dirty_plan.insert(p.id.clone());
                marked = true;
            }
            if batch.summarize.contains(&p.id) {
                self.dirty_summarize.insert(p.id.clone());
                marked = true;
            }
            if batch.check.contains(&p.id) {
                self.dirty_check.insert(p.id.clone());
                marked = true;
            }
        }
        self.touch(now_ms, marked);
    }

    /// Records that the window on screen is now `from..=to` (inclusive). A
    /// different window marks every checker dirty (they judge what is on
    /// screen) and every stats provider (it summarizes the view); the same
    /// one changes nothing.
    ///
    /// Unlike item changes, settings changes, [`Scheduler::mark_all`] and
    /// [`Scheduler::requeue`], this does not start the feedback count again:
    /// a new window gives the planners no new input, so it cannot break a
    /// feedback cycle between them.
    pub fn on_visible_window(&mut self, from: Date, to: Date, now_ms: u64) {
        if self.visible == Some((from, to)) {
            return;
        }
        self.visible = Some((from, to));
        let mut any = self.mark_occupancy();
        for p in &self.profiles {
            if p.checker {
                self.dirty_check.insert(p.id.clone());
                any = true;
            }
            if p.stats {
                self.dirty_summarize.insert(p.id.clone());
                any = true;
            }
        }
        self.touch(now_ms, any);
    }

    /// How many recomputes failed since the last success: the number of
    /// [`Scheduler::requeue`] calls since [`Scheduler::on_recomputed`] last
    /// ran. The app can log it or show it. It sets the length of the retry
    /// backoff (see "Retrying" in the module docs).
    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    /// The window last reported with [`Scheduler::on_visible_window`].
    pub fn visible_window(&self) -> Option<(Date, Date)> {
        self.visible
    }

    /// Marks everything dirty, e.g. at startup or after a plugin was
    /// enabled.
    pub fn mark_all(&mut self, now_ms: u64) {
        self.reset_feedback();
        // The occupied time depends on the extensions, whichever hooks the
        // plugins declare.
        let any = !self.profiles.is_empty();
        self.dirty_occupancy |= any;
        for p in &self.profiles {
            if p.planner {
                self.dirty_plan.insert(p.id.clone());
            }
            if p.stats {
                self.dirty_summarize.insert(p.id.clone());
            }
            if p.checker {
                self.dirty_check.insert(p.id.clone());
            }
        }
        self.touch(now_ms, any);
    }

    /// Whether anything waits to be recomputed.
    pub fn is_dirty(&self) -> bool {
        !self.is_clean()
    }

    /// The time at which [`Scheduler::due`] will return a batch if nothing
    /// else happens, or `None` if nothing is dirty: the end of the quiet
    /// period, but not later than the maximum wait after the first change of
    /// the burst, and never before the end of the retry backoff after a
    /// failed recompute (which the maximum wait does not shorten). For setting
    /// a timer.
    pub fn next_due_ms(&self) -> Option<u64> {
        if self.is_clean() {
            return None;
        }
        let quiet = self.last_change_ms?.saturating_add(self.debounce_ms);
        let cap = self.first_change_ms?.saturating_add(self.max_wait_ms);
        let due = quiet.min(cap);
        Some(self.retry_at_ms.map_or(due, |retry| due.max(retry)))
    }

    /// The batch to recompute, if something is dirty and at least
    /// `debounce_ms` have passed since the last change (or the maximum wait
    /// since the first) and the retry backoff, if any, is over. Hands the dirty set out and starts a clean one.
    pub fn due(&mut self, now_ms: u64) -> Option<Batch> {
        if now_ms < self.next_due_ms()? {
            return None;
        }
        let in_order = |set: &BTreeSet<String>| -> Vec<String> {
            self.profiles
                .iter()
                .filter(|p| set.contains(&p.id))
                .map(|p| p.id.clone())
                .collect()
        };
        let batch = Batch {
            plan: in_order(&self.dirty_plan),
            summarize: in_order(&self.dirty_summarize),
            check: in_order(&self.dirty_check),
            occupancy: self.dirty_occupancy,
        };
        self.dirty_plan.clear();
        self.dirty_summarize.clear();
        self.dirty_check.clear();
        self.dirty_occupancy = false;
        self.last_change_ms = None;
        self.first_change_ms = None;
        (!batch.is_empty()).then_some(batch)
    }

    /// The backoff for the current failure count: [`RETRY_BASE_MS`] doubled
    /// for each failure after the first, at most [`RETRY_CAP_MS`].
    fn retry_delay_ms(&self) -> u64 {
        // 2^17 times the base is far past the cap; clamping the exponent keeps
        // the shift from overflowing.
        let exponent = self.consecutive_failures.saturating_sub(1).min(17);
        RETRY_BASE_MS
            .saturating_mul(1 << exponent)
            .min(RETRY_CAP_MS)
    }

    /// Starts the feedback count again, as every external event does.
    fn reset_feedback(&mut self) {
        self.feedback_hops = 0;
        self.feedback_limited = false;
    }

    /// Whether no plugin is marked for any hook.
    fn is_clean(&self) -> bool {
        self.dirty_plan.is_empty()
            && self.dirty_summarize.is_empty()
            && self.dirty_check.is_empty()
            && !self.dirty_occupancy
    }

    /// Notes an event at `now_ms`. With `restart` (the event marked something)
    /// the quiet period starts over and the burst, if none runs, starts now.
    fn touch(&mut self, now_ms: u64, restart: bool) {
        if restart {
            self.last_change_ms = Some(now_ms);
            self.first_change_ms.get_or_insert(now_ms);
        }
    }
}
