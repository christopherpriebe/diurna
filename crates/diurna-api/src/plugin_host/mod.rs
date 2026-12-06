//! The plugin host as the app holds it: registry with the built-ins, proposal
//! cache, scheduler and the state the frontend is told about.
//!
//! [`PluginHost`] puts the pieces of `diurna_host` behind one lock so the app
//! can drive the recompute loop (see the `diurna_host` crate docs) without
//! knowing its parts:
//!
//! - Commands that change something report it with
//!   [`PluginHost::on_change`] (or [`mark_all`](PluginHost::mark_all),
//!   [`set_visible_window`](PluginHost::set_visible_window),
//!   [`re_enable`](PluginHost::re_enable)); that marks plugins dirty and wakes
//!   the driver.
//! - The driver (a thread, see [`Driver`]) sleeps until the scheduler's
//!   [`next_due_ms`](diurna_host::Scheduler::next_due_ms) and then calls
//!   [`PluginHost::run_pending`], which runs the due batch, feeds the result
//!   back to the scheduler and keeps the [`Snapshot`] up to date. A failed
//!   recompute is requeued. The driver also marks everything dirty when the
//!   day changes.
//! - [`Driver::spawn`] takes a callback that receives each [`Report`]; the
//!   app's one pushes the `plugins:update` Tauri event.
//!
//! The parts live in submodules and are re-exported here: `snapshot`
//! ([`Snapshot`], the merge rule), `driver` ([`Driver`] and [`Report`]),
//! `touch` ([`Touch`], how commands note what they changed) and `slash`
//! ([`SlashSet`], the quick-add commands per plugin epoch) and `files`
//! (WASM plugins as files, D43: loading the plugins folder at start,
//! [`PluginHost::install_runtime`], [`PluginHost::uninstall`] and the list of
//! files that did not load; the file rules themselves are
//! `diurna_host::plugin_files`).
//!
//! The host also owns the per-plugin log ([`PluginHost::logs`]): what plugins
//! log and the calls that failed, stamped with the app's clock.
//!
//! # Locking
//!
//! The one mutex of the host is always taken *after* the store lock
//! (`Db` in the app crate), never before it, so the two cannot
//! deadlock, and it is only held for short, plugin-free stretches. A
//! recompute ([`PluginHost::run_pending`]) takes the due batch and a copy of
//! the proposal cache under the host mutex, releases it, runs the plugins
//! against the calendar, and takes the mutex again to commit the result. Its
//! caller holds the store lock for the whole call, which serialises it with
//! everything else that changes the calendar or the cache (accepting and
//! dismissing proposals also run under the store lock), so the copy cannot go
//! stale in between. Commands that only read plugin state or report the
//! visible window take just the host mutex and never wait for plugins, so
//! the async executor does not stall on a slow recompute; a command that
//! writes the calendar waits for the store lock.
//!
//! The one read that happens on every keystroke and needs a setting, the
//! quick-add parser's overhead preset names, does not wait for the store lock
//! either: the host keeps the names ([`PluginHost::preset_names`]), the
//! writers that can change them refresh them while they hold the store lock
//! ([`refresh_preset_names`](crate::refresh_preset_names)) and
//! `Db::parse_readings` reads the
//! cache. See the `Db` docs for the numbers (a recompute may hold the store
//! lock for up to 200 ms per WASM plugin).
//!
//! The occupancy of an update carries its own `from` and `to`, and the
//! frontend matches it against the window on screen: a run that started before
//! the window changed commits the old window, and the next run (the window
//! change marks the checkers dirty) replaces it.
//!
//! # Revisions
//!
//! Every change to the proposal cache or to the [`Snapshot`] bumps a
//! revision, under the host mutex. Recompute results, accept/dismiss results
//! and `plugin_state` carry the revision they reflect, so the frontend can
//! tell which of two messages is newer when an event and a command response
//! cross on their way (see
//! [`PluginsUpdateDto`](crate::dto::PluginsUpdateDto)).

mod driver;
mod files;
mod previews;
mod slash;
mod snapshot;
mod touch;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use diurna_core::Date;
use diurna_host::{
    permissions, recompute, CachedProposal, CalendarSource, Change, ChangeKind, HostError,
    LogBuffer, Moment, PluginRuntime, ProposalCache, ProposalDiff, RecomputeResult, Registry,
    Scheduler, StalePlugin, WasmEngine, WasmLoadError,
};

pub use driver::{Driver, Report};
pub use files::{FolderScan, Installation};
pub use previews::PreviewKey;
pub use slash::{SlashSet, SlashType};
pub use snapshot::Snapshot;
pub use touch::Touch;

use crate::{ApiError, Clock};

/// The Tauri event the backend pushes after each recompute; its payload is a
/// [`PluginsUpdateDto`](crate::dto::PluginsUpdateDto).
pub const PLUGINS_EVENT: &str = "plugins:update";

/// How often an idle driver looks at the date, to mark everything dirty when
/// the day changes (plans are relative to today).
const DAY_CHECK: Duration = Duration::from_secs(30);

/// Everything behind the host's mutex.
struct Shared {
    cache: ProposalCache,
    scheduler: Scheduler,
    snapshot: Snapshot,
    /// WASM plugins' files: where they came from, and what did not load.
    files: files::Files,
    /// Proposals taken out of the cache by an uninstall or a switch-off,
    /// reported as `removed` by the next recompute's update.
    purged: ProposalDiff,
    /// Bumped on every change to the cache or the snapshot.
    revision: u64,
    /// The overhead preset names the quick-add parser matches against, or
    /// `None` when they must be read from the store again.
    preset_names: Option<Arc<[String]>>,
    /// The slash table of the quick-add line, built for one plugin epoch.
    slash: Option<slash::SlashCache>,
    /// The date the driver last saw, to notice a day change.
    last_day: Option<Date>,
    stopped: bool,
}

impl Shared {
    /// Remembers `today`; if it is a different day from the last one seen,
    /// everything is marked dirty, because plans are relative to today. The
    /// first day seen is not a change (the host starts out all dirty).
    fn note_day(&mut self, today: Date, now_ms: u64) {
        if self
            .last_day
            .replace(today)
            .is_some_and(|before| before != today)
        {
            self.scheduler.mark_all(now_ms);
        }
    }

    /// Takes everything `plugin` contributed out of the cache and the
    /// snapshot, as the frontend sees it: its proposals (parked in `purged`,
    /// to be reported as `removed` by the next recompute's update), warnings,
    /// stats, stale markers and attachments. Bumps the revision.
    fn forget_output(&mut self, plugin: &str) {
        let keys: Vec<String> = self.cache.keys_of(plugin).map(str::to_owned).collect();
        for key in keys {
            let diff = self.cache.remove(plugin, &key);
            self.purged.merge(diff);
        }
        self.snapshot.forget(plugin);
        self.revision += 1;
    }
}

/// The registry, proposal cache, scheduler and snapshot of the app. See the
/// module docs.
pub struct PluginHost {
    registry: Registry,
    shared: Mutex<Shared>,
    /// Signalled whenever the scheduler's due time may have moved, or on stop.
    wake: Condvar,
    /// Ids of the plugins registered at start-up, which are built in.
    builtin: Vec<String>,
    /// The per-plugin logs: what plugins log, and the calls that failed.
    logs: LogBuffer,
    /// The folder of installed WASM plugins, if the app has one.
    plugins_dir: Option<PathBuf>,
    /// Whether the plugins folder has been loaded (D97): true from the start
    /// for a host without a folder, else set by
    /// [`PluginHost::mark_folder_loaded`] when `Db::load_plugins_folder`
    /// ends. Commands whose result would silently leave out the WASM plugins'
    /// part wait on it ([`PluginHost::folder_loaded`]).
    folder_loaded: AtomicBool,
    /// The engine all WASM plugins share, started on first use.
    engine: OnceLock<Result<WasmEngine, WasmLoadError>>,
    /// Bumped when the set of running plugins changes (see `previews`).
    epoch: AtomicU64,
    /// The previews of commands, until the data changes.
    previews: Mutex<Vec<previews::CachedPreview>>,
    /// The wall-clock cap of one plugin upgrade, in milliseconds:
    /// [`crate::MIGRATION_WALL_CAP`] unless a test set another.
    migration_wall_cap_ms: AtomicU64,
}

impl PluginHost {
    /// A host with the built-in plugins registered and known to the
    /// scheduler, and everything marked dirty (the first recompute is due
    /// 150 ms after `now_ms`).
    ///
    /// # Errors
    ///
    /// The [`HostError`] of the first built-in that fails to load or
    /// register.
    pub fn new(now_ms: u64) -> Result<Self, HostError> {
        Self::configured(now_ms, LogBuffer::default(), None)
    }

    /// Like [`PluginHost::new`], with the log buffer the plugins and the
    /// registry write to (the app gives it a time source) and the folder WASM
    /// plugins are installed into. The folder is not read here; see
    /// [`PluginHost::scan_folder`].
    ///
    /// # Errors
    ///
    /// As [`PluginHost::new`].
    pub fn configured(
        now_ms: u64,
        logs: LogBuffer,
        plugins_dir: Option<PathBuf>,
    ) -> Result<Self, HostError> {
        let registry = Registry::with_failure_log(logs.clone());
        diurna_builtin::register_builtins(&registry, Arc::new(logs.clone()))?;
        registry.protect(registry.list().into_iter().map(|status| status.id));
        let mut scheduler = Scheduler::default();
        let mut builtin = Vec::new();
        for status in registry.list() {
            let info = registry.info(&status.id)?;
            permissions::report_unknown(&info, &logs);
            scheduler.register(&info);
            builtin.push(status.id);
        }
        scheduler.mark_all(now_ms);
        Ok(PluginHost {
            registry,
            shared: Mutex::new(Shared {
                cache: ProposalCache::new(),
                scheduler,
                snapshot: Snapshot::default(),
                files: files::Files::default(),
                purged: ProposalDiff::default(),
                revision: 0,
                preset_names: None,
                slash: None,
                last_day: None,
                stopped: false,
            }),
            wake: Condvar::new(),
            builtin,
            logs,
            folder_loaded: AtomicBool::new(plugins_dir.is_none()),
            plugins_dir,
            engine: OnceLock::new(),
            epoch: AtomicU64::new(0),
            previews: Mutex::new(Vec::new()),
            migration_wall_cap_ms: AtomicU64::new(millis(crate::MIGRATION_WALL_CAP)),
        })
    }

    /// Locks the shared state. A poisoned mutex is recovered: no plugin code
    /// runs under the lock, so a panic can only come from a bug in the short
    /// bookkeeping sections.
    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The plugin registry (manifests, health, calls).
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The log buffer: each plugin's last lines (what it logged, and the calls
    /// that failed), bounded per plugin.
    pub fn logs(&self) -> &LogBuffer {
        &self.logs
    }

    /// Whether `plugin` is linked into the app.
    pub fn is_builtin(&self, plugin: &str) -> bool {
        self.builtin.iter().any(|id| id == plugin)
    }

    /// Registers a plugin that was loaded after start-up (it is not built in)
    /// and marks everything dirty so it runs. Permissions of its manifest that
    /// the host does not know are reported in its log, once it is registered
    /// (a runtime that is refused writes nothing).
    ///
    /// # Errors
    ///
    /// The [`HostError`] of the registry (duplicate id, id clash).
    pub fn register(
        &self,
        runtime: impl PluginRuntime + 'static,
        now_ms: u64,
    ) -> Result<(), HostError> {
        self.register_as(runtime, true, now_ms)
    }

    /// [`PluginHost::register`], with the plugin on or, for one the user
    /// switched off, off from the moment it is registered (no call can reach it
    /// in between). The caller's store lock already keeps a recompute and the
    /// paths that take it from running in between; registering off is defence
    /// in depth for the ones that take no store lock, and keeps the registry's
    /// rule independent of every caller holding it.
    fn register_as(
        &self,
        runtime: impl PluginRuntime + 'static,
        enabled: bool,
        now_ms: u64,
    ) -> Result<(), HostError> {
        let info = runtime.info().clone();
        if enabled {
            self.registry.register(runtime)?;
        } else {
            self.registry.register_off(runtime)?;
        }
        self.bump_epoch();
        permissions::report_unknown(&info, &self.logs);
        self.lock().scheduler.register(&info);
        self.mark_all(now_ms);
        Ok(())
    }

    /// Reports a change of the calendar or of a plugin's settings. A settings
    /// change also forgets the cached preset names, which the caller (it holds
    /// the store lock) refreshes with [`PluginHost::set_preset_names`].
    pub fn on_change(&self, change: &Change, now_ms: u64) {
        let mut shared = self.lock();
        if let ChangeKind::Settings(plugin) = &change.kind {
            shared.preset_names = None;
            // Settings are inputs of `timing`: what was remembered for the
            // plugin's extensions no longer says what it would answer.
            let _ = self.registry.forget_timing(plugin);
        }
        shared.scheduler.on_change(change, now_ms);
        drop(shared);
        self.wake.notify_all();
    }

    /// Marks every plugin dirty (start, re-enable, day change, undo). Does not
    /// touch the cached preset names: undo, the one caller that can change
    /// settings, refreshes them itself (see
    /// `Db::changing`).
    pub fn mark_all(&self, now_ms: u64) {
        self.lock().scheduler.mark_all(now_ms);
        self.wake.notify_all();
    }

    /// Forgets the remembered `timing` results of every plugin (settings may
    /// have changed in a way the host cannot tell, e.g. by an undo).
    pub fn forget_all_timing(&self) {
        for status in self.registry.list() {
            let _ = self.registry.forget_timing(&status.id);
        }
    }

    /// The overhead preset names last stored with
    /// [`set_preset_names`](PluginHost::set_preset_names), unless a change
    /// since then may have altered them.
    pub fn preset_names(&self) -> Option<Arc<[String]>> {
        self.lock().preset_names.clone()
    }

    /// Forgets the cached preset names; the next parse reads them again.
    pub fn forget_preset_names(&self) {
        self.lock().preset_names = None;
    }

    /// Stores the preset names read from the store. Call it while holding the
    /// store lock, after the read, so no change to the settings can slip in
    /// between (the changes that forget the names also run under that lock).
    pub fn set_preset_names(&self, names: Arc<[String]>) {
        self.lock().preset_names = Some(names);
    }

    /// Reports the window on screen; `check` runs for it on the next
    /// recompute, and its occupancy is what the next update carries.
    pub fn set_visible_window(&self, from: Date, to: Date, now_ms: u64) {
        self.lock().scheduler.on_visible_window(from, to, now_ms);
        self.wake.notify_all();
    }

    /// Lets a paused plugin run again and recomputes everything.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn re_enable(&self, plugin: &str, now_ms: u64) -> Result<(), HostError> {
        self.registry.re_enable(plugin)?;
        self.bump_epoch();
        self.mark_all(now_ms);
        Ok(())
    }

    /// Switches a plugin off or on and recomputes everything. A plugin that is
    /// off is not called and contributes nothing: switching it off takes its
    /// proposals, warnings, stats and attachments out of the accumulated state
    /// at once (see [`PluginHost::state`]) and bumps the revision, and the
    /// recompute that follows reports the removed proposals to the frontend.
    /// Switching it on starts its failure streaks over; its output comes back
    /// with the recompute.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn set_enabled(&self, plugin: &str, enabled: bool, now_ms: u64) -> Result<(), HostError> {
        self.registry.set_enabled(plugin, enabled)?;
        self.bump_epoch();
        if !enabled {
            self.lock().forget_output(plugin);
        }
        self.mark_all(now_ms);
        Ok(())
    }

    /// Switches off the listed plugins (the saved choice, applied at start
    /// and after an install), dropping what they contributed as
    /// [`PluginHost::set_enabled`] does; ids that are not registered are
    /// ignored.
    pub fn switch_off(&self, plugins: &[String]) {
        for plugin in plugins {
            if self.registry.set_enabled(plugin, false).is_ok() {
                self.lock().forget_output(plugin);
            }
        }
    }

    /// Every proposal on offer.
    pub fn proposals(&self) -> Vec<CachedProposal> {
        self.lock().cache.all()
    }

    /// One proposal on offer.
    pub fn proposal(&self, plugin: &str, key: &str) -> Option<CachedProposal> {
        self.lock().cache.get(plugin, key).cloned()
    }

    /// Takes a proposal out of the cache at once (it was accepted or
    /// dismissed) and returns the change with the revision it produced.
    pub fn remove_proposal(&self, plugin: &str, key: &str) -> (ProposalDiff, u64) {
        let mut shared = self.lock();
        let diff = shared.cache.remove(plugin, key);
        if !diff.is_empty() {
            shared.revision += 1;
        }
        (diff, shared.revision)
    }

    /// The accumulated state: the proposals now on offer, the snapshot and
    /// the revision they reflect.
    pub fn state(&self) -> (Vec<CachedProposal>, Snapshot, u64) {
        let shared = self.lock();
        (shared.cache.all(), shared.snapshot.clone(), shared.revision)
    }

    /// The revision of the proposal cache and snapshot: it changes with every
    /// recompute that committed and every accept or dismiss.
    pub fn revision(&self) -> u64 {
        self.lock().revision
    }

    /// How many recomputes failed since the last one that worked (see
    /// [`Scheduler::consecutive_failures`]); the app logs it (D86).
    pub fn consecutive_failures(&self) -> u32 {
        self.lock().scheduler.consecutive_failures()
    }

    /// When the scheduler wants to run next, if anything is dirty.
    pub fn next_due_ms(&self) -> Option<u64> {
        self.lock().scheduler.next_due_ms()
    }

    /// Runs the batch that is due, if any, and returns its result. With
    /// `force` the quiet period is not waited for (the batch is run as if its
    /// time had come).
    ///
    /// The batch and a copy of the cache are taken under the host mutex, the
    /// plugins run without it, and the result is committed under it again
    /// (see the module docs). The caller must hold the store lock (`source`
    /// is the locked store) from before the call until it returns: that is
    /// what keeps the cache copy from going stale. On success the result goes
    /// to the scheduler's feedback and into the snapshot and the revision is
    /// bumped; on an error the batch is requeued and nothing else changes.
    ///
    /// # Errors
    ///
    /// `internal` if the clock or the recompute fails.
    pub fn run_pending(
        &self,
        source: &dyn CalendarSource,
        clock: &dyn Clock,
        force: bool,
    ) -> Result<Option<Recomputed>, ApiError> {
        let moment = moment(clock)?;
        let now_ms = moment.now_ms;
        let (batch, mut cache, visible) = {
            let mut shared = self.lock();
            let at = if force {
                shared
                    .scheduler
                    .next_due_ms()
                    .map_or(now_ms, |due| due.max(now_ms))
            } else {
                now_ms
            };
            let Some(batch) = shared.scheduler.due(at) else {
                return Ok(None);
            };
            (
                batch,
                shared.cache.clone(),
                shared.scheduler.visible_window(),
            )
        };
        // `due` emptied the dirty sets, so a panic in the host's own code must
        // requeue the batch like an error (plugin panics are caught lower
        // down and never get here).
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            recompute(source, &self.registry, &mut cache, &batch, moment, visible)
        }));
        let mut shared = self.lock();
        let failure = match outcome {
            Ok(Ok(mut result)) => {
                shared.cache = cache;
                shared.scheduler.on_recomputed(&result, now_ms);
                shared.snapshot.absorb(&result);
                // What an uninstall or a switch-off purged goes out with this update.
                // Not the ones this very run proposes again (a plugin that was
                // reinstalled): that would list them as added and removed.
                let mut purged = std::mem::take(&mut shared.purged);
                let again = |r: &diurna_host::ProposalRef| {
                    result
                        .proposals
                        .added
                        .iter()
                        .chain(&result.proposals.updated)
                        .any(|p| p.plugin == r.plugin && p.proposal.key == r.key)
                };
                purged.removed.retain(|r| !again(r));
                result.proposals.merge(purged);
                shared.revision += 1;
                // Feedback may have marked plugins dirty.
                self.wake.notify_all();
                return Ok(Some(Recomputed {
                    revision: shared.revision,
                    stale: shared.snapshot.stale.clone(),
                    result,
                }));
            }
            Ok(Err(err)) => format!("recompute failed: {err}"),
            Err(_) => "recompute failed: it panicked".to_owned(),
        };
        shared.scheduler.requeue(&batch, now_ms);
        self.wake.notify_all();
        Err(ApiError::internal(failure))
    }

    /// Blocks until a batch is due or the host is stopped; `false` on stop.
    /// Marks everything dirty when the day has changed since the last call.
    fn wait_until_due(&self, clock: &dyn Clock) -> bool {
        let mut shared = self.lock();
        loop {
            if shared.stopped {
                return false;
            }
            let now = now_ms(clock);
            if let Ok(today) = clock.today() {
                shared.note_day(today, now);
            }
            let wait = match shared.scheduler.next_due_ms() {
                Some(due) if due <= now => return true,
                Some(due) => Duration::from_millis(due - now).min(DAY_CHECK),
                None => DAY_CHECK,
            };
            shared = self
                .wake
                .wait_timeout(shared, wait)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Makes the driver stop at its next wake-up.
    fn stop(&self) {
        self.lock().stopped = true;
        self.wake.notify_all();
    }
}

/// The clock's now as the scheduler wants it (epoch milliseconds, never
/// negative).
pub fn now_ms(clock: &dyn Clock) -> u64 {
    unsigned_ms(clock.now_ms())
}

/// An epoch instant as the hooks take it: a time before the epoch is 0.
fn unsigned_ms(ms: i64) -> u64 {
    u64::try_from(ms).unwrap_or(0)
}

/// The clock's now as the hooks' contexts take it: the local date, the minute
/// of the day and the instant, all from one reading of the clock so they agree.
///
/// # Errors
///
/// `internal` if the clock's now is out of the supported range.
pub fn moment(clock: &dyn Clock) -> Result<Moment, ApiError> {
    let ms = clock.now_ms();
    let local = clock.local_time(ms)?;
    Ok(Moment {
        today: local.date,
        now: local.minute_of_day_rounded_up(),
        now_ms: unsigned_ms(ms),
    })
}

/// A finished recompute, as the app reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct Recomputed {
    /// What the recompute found out.
    pub result: RecomputeResult,
    /// The host's revision after committing it.
    pub revision: u64,
    /// The plugins with stale output after it: the snapshot's merged list,
    /// not just this run's.
    pub stale: Vec<StalePlugin>,
}

/// `d` in whole milliseconds, saturating.
fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

impl PluginHost {
    /// How long one plugin upgrade may run ([`crate::upgrade_plugin`]).
    pub(crate) fn migration_wall_cap(&self) -> Duration {
        Duration::from_millis(self.migration_wall_cap_ms.load(Ordering::Relaxed))
    }

    /// How many components this host has compiled so far, by loading or
    /// inspecting them, counted by the engine where it compiles (0 before the
    /// engine has started). A test reads it before and after a step to see
    /// whether the step compiled anything (D100).
    #[cfg(feature = "test-support")]
    pub fn compilations(&self) -> usize {
        self.engine
            .get()
            .and_then(|engine| engine.as_ref().ok())
            .map_or(0, WasmEngine::compilations)
    }

    /// Sets the wall-clock cap of plugin upgrades, so that tests which are
    /// not about the cap don't depend on how fast the machine is.
    #[cfg(feature = "test-support")]
    pub fn set_migration_wall_cap(&self, cap: Duration) {
        self.migration_wall_cap_ms
            .store(millis(cap), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_day_marks_everything_dirty_but_the_first_sight_does_not() {
        let host = PluginHost::new(0).unwrap();
        let mut shared = host.lock();
        let (monday, tuesday) = (
            Date::new(2026, 10, 12).unwrap(),
            Date::new(2026, 10, 13).unwrap(),
        );
        // Start out clean.
        let _ = shared.scheduler.due(10_000);
        assert!(!shared.scheduler.is_dirty());

        shared.note_day(monday, 20_000);
        assert!(!shared.scheduler.is_dirty());
        shared.note_day(monday, 21_000);
        assert!(!shared.scheduler.is_dirty());
        shared.note_day(tuesday, 22_000);
        assert!(shared.scheduler.is_dirty());
    }

    #[test]
    fn a_new_host_has_the_builtins_and_is_dirty() {
        let host = PluginHost::new(1_000).unwrap();
        let ids: Vec<String> = host.registry().list().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["core", "core-sleep", "core-overhead"]);
        assert!(ids.iter().all(|id| host.is_builtin(id)));
        assert!(!host.is_builtin("running"));
        assert_eq!(
            host.next_due_ms(),
            Some(1_150),
            "mark_all on start, 150 ms debounce"
        );
    }
}
