//! The plugin host: everything between the app and a plugin.
//!
//! See "Host architecture" and "Permissions, versioning and failures" in
//! `docs/plugin-architecture.md`.
//!
//! # Parts
//!
//! A call travels from the app down through these layers; each knows only
//! the one below it.
//!
//! | Layer | Item | Role |
//! | --- | --- | --- |
//! | Registry | [`Registry`] | All plugins by id. The only door the app uses: it serialises calls per plugin, tracks [`Health`] and serves the last good output, marked stale, when a call fails. |
//! | Health | [`Health`] | Per-plugin state machine: failures make a plugin degraded, [`MAX_CONSECUTIVE_FAILURES`] in a row of one hook pause it until [`Registry::re_enable`]. |
//! | Runtime | [`PluginRuntime`] | How one loaded plugin is called. Native built-ins ([`NativeRuntime`]) and WASM components ([`WasmRuntime`], one shared [`WasmEngine`]; deny-all WASI, imports checked against `diurna_sdk::is_allowed_import`) implement it, so nothing above cares which is which. |
//! | Validation | [`validate`] | Sanity checks on everything a plugin returns (shapes, limits, ids). A runtime applies them before output leaves it, so the registry only ever caches checked data. |
//! | Field writes | [`validate_field_write`], [`validate_field_clear`] | Checks a value the app is about to store on an item (or as a setting) against the owning plugin's field-def. The store does not know manifests. |
//! | Calendar data | [`CalendarSource`] | The five reads (occurrences, merged fields, settings, dismissals, accepted sources) the host needs from the calendar, implemented for `diurna_store::Store`. The only place the host touches the store; plugins never do. |
//! | Occupied time | [`apply_occupied`] | Asks every applicable extension for its attachments and sets each item's `occupied` span to the hull of plan and attachments, plus the logged actual ([`occupied_with_actual`]). |
//! | Contexts | [`ContextBuilder`] | Loads the calendar once per recompute ([`RecomputePass`]) and slices the [`Context`](diurna_sdk::Context)s of `plan`, `summarize` and `check` out of it: items with ids ([`item_id`]), merged fields, occupied spans, standing proposals as items, settings. Takes a [`Moment`]; reads no clock. |
//! | Proposals | [`ProposalCache`] | The proposals on offer per plugin. Applies a plan result: diffs by key, drops dismissed and accepted keys, keeps a failed plugin's last proposals marked stale, and hands the standing ones to the next pass. |
//! | Scheduling | [`Scheduler`] | Pure dirty tracking and debounce (no timers, no clock): which plugins a change affects, by the hooks they declare, and the [`Batch`] (plan, summarize and check sets) that is due once things were quiet for ~150 ms. |
//! | Recompute | [`recompute()`] | Runs a batch: one pass, `plan` for the plan set and `summarize` (with the view on screen) for the summarize set, the results applied to a copy of the cache, then `check` for the check set against the updated standing proposals (re-sliced, not re-read, when they changed), and finally the copy committed. Reports a [`RecomputeResult`]. |
//! | Permissions | [`permissions`] | What a manifest's `permissions` mean to this host: none are granted yet, so all are requested only; unknown names are reported in the plugin's log when the plugin is registered. |
//! | Plugins folder | [`plugin_files`] | Installing a component into `<app data>/plugins/<id>.wasm` and loading the folder, shared by the app and `cargo xtask install`: validation before any write, atomic replace, duplicate ids and broken files reported rather than fatal. |
//! | Errors, logs | [`CallError`], [`HostError`], [`LogSink`] | One failed call; a refused load or request; where a plugin's `log` calls go ([`LogBuffer`] keeps them for the plugins screen). |
//!
//! # Limits
//!
//! A WASM plugin call runs under a fuel budget ([`FUEL_PER_CALL`]), a 200 ms
//! wall-clock deadline ([`CALL_DEADLINE`], by epoch interruption) and a 64 MB
//! memory cap ([`MEMORY_LIMIT_BYTES`], over all of an instance's memories,
//! with caps on tables and instances too, and on the WASI resources, streams
//! and pollables, a store may hold at once: 4096, over the instance's life); see [`CallLimits`] and the
//! `WasmRuntime` docs. A component file is read through a size cap as well
//! ([`plugin_files::MAX_COMPONENT_BYTES`], 64 MiB), by
//! [`WasmRuntime::load_file`] too. Running out of fuel is [`CallError::OutOfFuel`],
//! passing the deadline [`CallError::Timeout`], and hitting the memory cap a
//! trap, so [`CallError::Panicked`] naming the limit. All three drop the
//! instance (the next call starts a fresh one; what the plugin had written to
//! stdout or stderr without a newline is logged as its last line as the
//! instance goes) and count as failures in the
//! plugin's [`Health`] like any other; other plugins are untouched, and
//! the failing one's last good output is served stale. Native built-ins
//! cannot be interrupted, so they have no limits.
//!
//! No failure reaches another plugin or the host: runtimes turn panics and
//! invalid output into a [`CallError`], and the registry turns that into a
//! stale [`Outcome`]. The host relies on unwinding panics, so the crate
//! refuses to build with `panic = "abort"`.
//!
//! The crate is synchronous and has no clock: the app calls it from its
//! blocking thread pool and passes `now_ms` where time matters.
//!
//! # The recompute loop
//!
//! One round trip from an edit to the screen, and back into the scheduler if
//! plugins react to each other. "App" is the Tauri backend; everything else
//! is this crate. (Architecture doc: "Recompute loop".)
//!
//! 1. **Change.** The app writes to the store, then tells the
//!    [`Scheduler`]: [`on_change`](Scheduler::on_change) with a [`Change`]
//!    (item types touched, or a plugin's settings),
//!    [`on_visible_window`](Scheduler::on_visible_window) when the user
//!    navigates. The scheduler marks plugins dirty (a `plan`, a `summarize`
//!    and a `check` set) and restarts its quiet period. It starts nothing itself.
//! 2. **Wait.** The app keeps one timer, set to
//!    [`next_due_ms`](Scheduler::next_due_ms) and re-set after every call
//!    that can move it. When it fires, [`due`](Scheduler::due)`(now_ms)`
//!    hands out the [`Batch`] (and empties the dirty sets), or `None` if the
//!    burst is not over yet. Edits in a burst thus become one batch, after
//!    ~150 ms of quiet and at most 1 s after the first edit.
//! 3. **Recompute.** On a blocking thread the app calls [`recompute()`] with
//!    the calendar ([`CalendarSource`], i.e. the store), the [`Registry`],
//!    the [`ProposalCache`], the batch, a [`Moment`] and the visible window.
//!    It builds one pass over the calendar ([`RecomputePass`]: items, merged
//!    fields, extension timing, standing proposals), calls `plan` for the
//!    batch's planners, `summarize` for its stats providers, then `check`
//!    for its checkers.
//!    Details are in the [`recompute()`] docs.
//! 4. **Cache.** The plan results go through the [`ProposalCache`]: diffed by
//!    key, minus dismissed and accepted proposals, with a failed planner's
//!    last proposals kept and marked stale. This happens on a copy; `check`
//!    sees the copy's standing proposals; the copy replaces the real cache as
//!    the last step, so a run that errors leaves no trace.
//! 5. **Result.** [`recompute()`] returns a [`RecomputeResult`]: the
//!    [`ProposalDiff`] and the full current set, warnings for the
//!    [`checked`](RecomputeResult::checked) plugins, stats for the
//!    [`planned`](RecomputeResult::planned) ones, what was stale, and the
//!    [`occupancy`](RecomputeResult::occupancy) of the visible window (each
//!    item's occupied span and the attachments behind it). The
//!    app sends it to the frontend as an event; the frontend replaces the
//!    warnings and stats of exactly the plugins listed and keeps the rest.
//! 6. **Feedback.** The app passes the result to
//!    [`Scheduler::on_recomputed`]. If standing proposals changed
//!    ([`standing_types`](RecomputeResult::standing_types)), the planners
//!    that read their types, and the checkers that did not just check, are
//!    marked dirty and the loop continues at step 2. It stops when a round
//!    changes no standing proposal, or after [`MAX_FEEDBACK_HOPS`] rounds
//!    without an external event ([`Scheduler::feedback_limit_reached`] says
//!    so; the app should log it).
//! 7. **Failure.** If [`recompute()`] returns a [`RecomputeError`] (the
//!    calendar could not be read, a plugin was unregistered mid-run), the
//!    app logs it and calls [`Scheduler::requeue`] with the same batch. The
//!    cache is unchanged, so the retry replays the whole run. The retry backs
//!    off (500 ms, doubling per failure in a row up to 60 s) until a
//!    recompute succeeds and its result goes to [`Scheduler::on_recomputed`]
//!    ([`Scheduler::consecutive_failures`] counts them). A plugin
//!    that fails is not an error: it shows up as stale output in the result
//!    and in its [`Health`].
//!
//! **Who calls what, besides step 1.** [`Scheduler::mark_all`] marks
//! everything: at start, after [`Registry::re_enable`] or a newly registered
//! plugin (register it with the scheduler too), and when the day changes
//! (plans are relative to today). [`Scheduler::unregister`] goes with
//! [`Registry::unregister`]. When the user accepts or dismisses a proposal,
//! the app writes the item or dismissal to the store, takes the proposal out
//! of the cache with [`ProposalCache::remove`] to update the screen at once,
//! and reports the change as in step 1. The loop has a single owner (it
//! needs `&mut` to the scheduler and the cache), so recomputes never overlap.
//!
//! ```
//! use diurna_host::{recompute, LogBuffer, Moment, NativeRuntime, ProposalCache, Registry, Scheduler};
//! use diurna_sdk::prelude::*;
//! use diurna_store::Store;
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
//!     fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
//!         Ok(vec![Proposal::new("run", "gym/workout", "Run", ctx.today, Span::new(420, 480), "weekly")])
//!     }
//! }
//!
//! let store = Store::open_in_memory()?;
//! let registry = Registry::new();
//! registry.register(NativeRuntime::<Gym>::with_log_buffer(&LogBuffer::default())?)?;
//! let mut cache = ProposalCache::new();
//! let mut scheduler = Scheduler::default();
//! scheduler.register(&registry.info("gym")?);
//!
//! // At start: everything is dirty. Set a timer for `next_due_ms`.
//! scheduler.mark_all(0);
//! assert_eq!(scheduler.next_due_ms(), Some(150));
//!
//! // The timer fires.
//! let batch = scheduler.due(150).expect("the quiet period is over");
//! let today = Date::new(2026, 10, 12)?;
//! let moment = Moment { today, now: 600, now_ms: 150 };
//! let visible = Some((today, Date::new(2026, 10, 18)?));
//! let result = recompute(&store, &registry, &mut cache, &batch, moment, visible)
//!     .map_err(|e| { scheduler.requeue(&batch, 150); e })?;
//!
//! assert_eq!(result.proposals.added.len(), 1);
//! assert_eq!(result.planned, ["gym"]);
//! assert_eq!(result.checked, ["gym"]);
//! assert_eq!(cache.len(), 1);
//!
//! // Push `result` to the frontend, then feed it back.
//! scheduler.on_recomputed(&result, 150);
//! assert!(!scheduler.is_dirty()); // no standing proposals changed: done
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Example: one plugin call
//!
//! Register a native plugin and run its `plan` hook (the loop above runs it
//! for you):
//!
//! ```
//! use diurna_host::{LogBuffer, NativeRuntime, Registry};
//! use diurna_sdk::prelude::*;
//!
//! struct Gym;
//! impl Plugin for Gym {
//!     const HOOKS: &'static [diurna_sdk::Hook] = diurna_sdk::Hook::CLASSIC;
//!
//!     fn describe() -> Info {
//!         Info::new("gym", "Gym", "0.1.0").item_type(ItemType::new("workout", "Workout", "#2f9e44"))
//!     }
//!     fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
//!         diurna_sdk::log::info!("planning around {} items", ctx.items.len());
//!         Ok(vec![Proposal::new(
//!             "monday-run",
//!             "gym/workout",
//!             "Run",
//!             ctx.today,
//!             Span::new(7 * 60, 8 * 60),
//!             "no workout this week yet",
//!         )])
//!     }
//! }
//!
//! let logs = LogBuffer::default();
//! let registry = Registry::new();
//! registry.register(NativeRuntime::<Gym>::with_log_buffer(&logs)?)?;
//!
//! let ctx = Context {
//!     today: Date::new(2026, 10, 11)?,
//!     now: 0,
//!     horizon_end: Date::new(2026, 10, 25)?,
//!     items: vec![],
//!     settings: vec![],
//!     dismissed: vec![],
//!     collections: vec![],
//! };
//! let outcome = registry.plan("gym", 0, &ctx)?;
//! assert!(!outcome.stale);
//! assert_eq!(outcome.value[0].key, "monday-run");
//! assert_eq!(logs.lines("gym")[0].message, "planning around 0 items");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![warn(missing_docs)]

// Plugin panics are caught with `catch_unwind`; with `panic = "abort"` a
// panicking plugin would take the whole host down.
#[cfg(panic = "abort")]
compile_error!("diurna-host needs panic = \"unwind\": plugin panics are caught with catch_unwind");

/// Name of the folder inside the app data directory that holds installed
/// plugin components (`<plugin id>.wasm`). `cargo xtask install` writes there;
/// it lives in the host so that whatever loads the folder shares the name.
pub const PLUGINS_DIR: &str = "plugins";

/// Appended to the name of the app data folder by debug builds of the app
/// (`app.diurna` becomes `app.diurna-dev`), so they never touch the installed
/// app's database or plugins (D84). Shared with `cargo xtask`, which installs
/// plugins into that folder for debug builds, the way [`PLUGINS_DIR`] is.
pub const DEV_DATA_SUFFIX: &str = "-dev";

mod cache;
mod calendar;
mod context;
mod error;
mod field_write;
mod health;
pub mod item_id;
mod logs;
mod native;
mod occupied;
pub mod permissions;
pub mod plugin_files;
mod recompute;
mod registry;
mod runtime;
mod scheduler;
mod timing_cache;
pub mod validate;
mod wasm;

pub use cache::{CachedProposal, ProposalCache, ProposalDiff, ProposalRef};
pub use calendar::{CalendarEntry, CalendarError, CalendarSource};
pub use context::{
    effective_settings, BuiltChecks, BuiltContext, CommandContext, ContextBuilder, ContextError,
    Moment, OfferedProposal, PassRequest, RecomputePass,
};
pub use error::{CallError, HostError};
pub use field_write::{
    check_entry_fields, check_refs, check_refs_with, find_field, validate_field_clear,
    validate_field_write, validate_setting_clear, validate_setting_write, EntryProblem,
    FieldWriteError, RefScope, ValidatedClear, ValidatedSetting, ValidatedSettingClear,
    ValidatedWrite,
};
pub use health::{Health, MAX_CONSECUTIVE_FAILURES};
pub use logs::{Level, LogBuffer, LogLine, LogSink, DEFAULT_LOG_LINES, MAX_LOG_MESSAGE_BYTES};
pub use native::NativeRuntime;
pub use occupied::{
    actual_replaces_plan, apply_occupied, occupied_with_actual, AppliedAttachment, ItemOccupancy,
    Occupancy, OccupancyAttachment, StaleTiming,
};
pub use recompute::{
    recompute, view_of_window, DayWarning, ItemWarning, PluginStats, PluginWarning, RecomputeError,
    RecomputeResult, StalePlugin,
};
pub use registry::{CollectionOwner, Outcome, PluginStatus, Registry, Reply};
pub use runtime::PluginRuntime;
pub use scheduler::{
    Batch, Change, ChangeKind, Scheduler, DEFAULT_DEBOUNCE_MS, DEFAULT_MAX_WAIT_MS,
    MAX_FEEDBACK_HOPS, RETRY_BASE_MS, RETRY_CAP_MS,
};
pub use validate::{
    MAX_DETAILS, MAX_EDITS, MAX_EDITS_BYTES, MAX_ENTRIES, MAX_READINGS, MAX_SEGMENTS,
    MAX_STRING_BYTES, SPAN_MAX, SPAN_MIN,
};
pub use wasm::{
    CallLimits, Contract, Inspection, WasmEngine, WasmLoadError, WasmRuntime, CALL_DEADLINE,
    EPOCH_TICK, FUEL_PER_CALL, LOAD_BUDGET_FACTOR, MAX_INSTANCES, MAX_MEMORIES, MAX_TABLES,
    MEMORY_LIMIT_BYTES, MIGRATION_BUDGET_FACTOR, TABLE_ELEMENTS_LIMIT,
};
