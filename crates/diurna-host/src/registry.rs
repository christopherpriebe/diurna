//! The [`Registry`]: every loaded plugin by id, with health tracking.
//!
//! # Structure
//!
//! The registry owns one `Entry` per plugin. An entry pairs the plugin's
//! [`PluginRuntime`] with everything remembered about it between calls:
//!
//! | Piece | Role |
//! | --- | --- |
//! | `Entry::runtime` | The plugin itself. Immutable; its [`Info`] is read without locking. |
//! | `Entry::call_lock` | Serialises the calls to this one plugin. |
//! | `Entry::state` | The mutable `State` below. |
//! | `State::health` | Failure streaks per hook (see [`Health`]). |
//! | `State::proposals`, `warnings`, `stats` | The last good output of `plan`, `check` and `summarize`. |
//! | `State::timing` | The last good `timing` attachments per (extension, item). |
//!
//! The hooks whose output is cached (`timing`, `plan`, `check`, `summarize`)
//! go through `Registry::guarded`, which runs them under health tracking and
//! decides between returning the fresh output and the cached one. The calls
//! that are answered once and not remembered (`validate`, `upgrade`, `parse`
//! and the commands) go through `Registry::uncached`, which shares the
//! locking and the bookkeeping but has no cache to serve.
//!
//! # Locking
//!
//! - `Registry::entries` (an `RwLock`) is held only to look up, add or remove
//!   an entry, or to clone the list of entries. It is never held across a
//!   plugin call: callers copy the `Arc<Entry>` out and release it.
//! - Lock order is `call_lock`, then `state`; `state` is never held while
//!   acquiring `call_lock`. Status queries ([`Registry::health`],
//!   [`Registry::list`], ...) take only `state`, which is *not* held while the
//!   plugin runs, so they never wait for a slow plugin.
//! - Mutex poisoning is ignored: the guarded data is plain and stays
//!   consistent when another thread panics while holding a lock.
//!
//! # What is cached, and when it is stale
//!
//! A successful call replaces the cached output of its hook. A failed call,
//! or any call to a paused plugin, leaves the cache alone and returns it
//! marked stale. The cache is never aged by time; it lives until the hook
//! succeeds again, the `timing` cache is cleared to make room (see
//! `TimingCache`), or the plugin is unregistered. [`Registry::re_enable`]
//! resets health only, not the cache.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

use diurna_sdk::{
    Attachment, CollectionDef, Context, Date, Field, FieldValue, Hook, Info, Invocation, Item,
    Owner, ParseInput, Prepared, Problem, Proposal, Reading, Stat, Stored, View, Warning,
};

use crate::health::HealthTracker;
use crate::logs::{FailedCall, LogBuffer};
use crate::timing_cache::TimingCache;
use crate::validate;
use crate::{CallError, Health, HostError, PluginRuntime};

/// The result of a call through the [`Registry`].
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome<T> {
    /// The plugin's output, or, if `stale`, the last good output of the same
    /// hook (empty if there never was one). For `timing` that is the cached
    /// attachments of each item that has some, moved with the item if its
    /// planned span changed since, and none for the others.
    pub value: T,
    /// True if `value` is not fresh because the call failed or was skipped.
    /// The UI marks stale proposals, warnings and stats as such.
    pub stale: bool,
    /// Why the output is stale: the error of this call, or the error that
    /// paused the plugin.
    pub error: Option<String>,
}

impl<T> Outcome<T> {
    /// The plugin ran and returned `value`.
    fn from_call(value: T) -> Self {
        Outcome {
            value,
            stale: false,
            error: None,
        }
    }

    /// `value` comes from the cache, because the call failed or was skipped.
    fn from_cache(value: T, error: Option<String>) -> Self {
        Outcome {
            value,
            stale: true,
            error,
        }
    }
}

/// The answer to a call that is not cached: a plugin's verdict on a value, or
/// its upgrade of stored values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply<T> {
    /// The plugin answered.
    Done(T),
    /// The plugin was not asked: it is switched off, paused after repeated
    /// failures, or does not provide the hook. Nothing was recorded.
    Skipped,
    /// The call failed (the text says how); the failure is in the plugin's
    /// health and log.
    Failed(String),
}

/// A plugin as shown in the plugin list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginStatus {
    /// Plugin id.
    pub id: String,
    /// Name shown to the user.
    pub name: String,
    /// Plugin version.
    pub version: String,
    /// How the plugin is doing; carries the error to show.
    pub health: Health,
    /// False while the plugin is switched off ([`Registry::set_enabled`]):
    /// it is not called and contributes nothing.
    pub enabled: bool,
    /// How long the plugin's most recent call took (any hook, successful or
    /// not), measured by the registry with a monotonic timer. `None` until
    /// the plugin has been called; calls skipped while paused do not count.
    pub last_call: Option<Duration>,
}

/// Everything the registry remembers about one plugin between calls.
#[derive(Default)]
struct State {
    health: HealthTracker,
    /// The last good output of each hook, served stale when a call fails.
    proposals: Vec<Proposal>,
    warnings: Vec<Warning>,
    stats: Vec<Stat>,
    timing: TimingCache,
    /// Switched off by the user: hooks are not called and return no output.
    disabled: bool,
    /// How long the latest call that ran took.
    last_call: Option<Duration>,
}

/// What the bookkeeping (`guarded`, `uncached`, `settle`) needs to know about
/// a hook call besides how to run it.
#[derive(Clone, Copy)]
struct HookCall {
    hook: Hook,
    /// Epoch milliseconds, stamped on a recorded failure.
    now_ms: u64,
    /// Whether the outcome counts for health tracking.
    record: bool,
}

impl HookCall {
    /// A call of `hook` made at `now_ms`; `record` says whether it counts for
    /// health.
    fn new(hook: Hook, now_ms: u64, record: bool) -> Self {
        HookCall {
            hook,
            now_ms,
            record,
        }
    }
}

/// One registered plugin. See the module docs for the locking rules.
struct Entry {
    runtime: Box<dyn PluginRuntime>,
    /// Held for a whole call, plugin run and state update, so calls to one
    /// plugin never overlap and the cache always ends with the result of the
    /// call that ran last. Other plugins have their own.
    call_lock: Mutex<()>,
    state: Mutex<State>,
}

impl Entry {
    /// A healthy, switched-on entry with nothing remembered yet.
    fn new(runtime: Box<dyn PluginRuntime>) -> Self {
        Entry {
            runtime,
            call_lock: Mutex::new(()),
            state: Mutex::new(State::default()),
        }
    }

    /// The plugin's manifest, read without locking.
    fn info(&self) -> &Info {
        self.runtime.info()
    }

    /// The plugin's id.
    fn id(&self) -> &str {
        &self.info().id
    }

    /// Locks the mutable state (never held while the plugin runs).
    fn lock_state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the right to call the plugin; see `Entry::call_lock`.
    fn lock_calls(&self) -> MutexGuard<'_, ()> {
        self.call_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether the plugin's manifest declares extension `extension_id`.
    fn declares_extension(&self, extension_id: &str) -> bool {
        self.info().extensions.iter().any(|e| e.id == extension_id)
    }

    /// The plugin as shown in the plugin list.
    fn status(&self) -> PluginStatus {
        let info = self.info();
        let state = self.lock_state();
        PluginStatus {
            id: info.id.clone(),
            name: info.name.clone(),
            version: info.version.clone(),
            health: state.health.health(),
            enabled: !state.disabled,
            last_call: state.last_call,
        }
    }
}

/// Whether the outcome of an uncached call is a health event (D25).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Counting {
    /// A success ends the hook's failure streak, a failure extends it.
    Yes,
    /// Neither: migration calls (D38, D56). A failure is still logged.
    No,
}

impl Counting {
    /// Whether the outcome counts for health tracking.
    fn counts(self) -> bool {
        self == Counting::Yes
    }
}

/// The item type and extension ids a plugin declares.
fn declared_ids(info: &Info) -> impl Iterator<Item = &str> {
    info.item_types
        .iter()
        .map(|t| t.id.as_str())
        .chain(info.extensions.iter().map(|e| e.id.as_str()))
}

/// Fails if `info` declares an item type or extension that a plugin other than
/// `info`'s own already declares.
fn check_clashes(entries: &[Arc<Entry>], info: &Info) -> Result<(), HostError> {
    for id in declared_ids(info) {
        if let Some(owner) = entries
            .iter()
            .filter(|e| e.id() != info.id)
            .find(|e| declared_ids(e.info()).any(|owned| owned == id))
        {
            return Err(HostError::IdClash {
                plugin: info.id.clone(),
                id: id.to_owned(),
                owner: owner.id().to_owned(),
            });
        }
    }
    Ok(())
}

/// The checks a manifest passes before it joins `entries`: its ids must not
/// clash with another plugin's ([`check_clashes`]) and the collections it
/// reads or refers to must exist ([`check_collections`]).
fn check_manifest(entries: &[Arc<Entry>], info: &Info) -> Result<(), HostError> {
    check_clashes(entries, info)?;
    check_collections(entries, info)
}

/// The id of the plugin that owns the collection `id` (`<plugin>/<local>`).
fn collection_owner(id: &str) -> &str {
    id.split_once('/').map_or(id, |(plugin, _)| plugin)
}

/// A collection as registered: the plugin that owns it and its definition.
#[derive(Debug, Clone, PartialEq)]
pub struct CollectionOwner {
    /// The owning plugin's id.
    pub plugin: String,
    /// The collection's manifest entry.
    pub def: CollectionDef,
}

/// Every collection id a `ref` field or cell of the manifest points into.
fn ref_targets(info: &Info) -> Vec<&str> {
    use diurna_sdk::{CellKind, FieldKind};
    let fields = info
        .item_types
        .iter()
        .flat_map(|t| &t.fields)
        .chain(info.extensions.iter().flat_map(|e| &e.fields))
        .chain(info.collections.iter().flat_map(|c| &c.fields))
        .chain(&info.settings);
    let mut targets = Vec::new();
    for field in fields {
        match &field.kind {
            FieldKind::Ref(collection) => targets.push(collection.as_str()),
            FieldKind::Rows(spec) => {
                targets.extend(spec.columns.iter().filter_map(|c| match &c.kind {
                    CellKind::Ref(collection) => Some(collection.as_str()),
                    _ => None,
                }))
            }
            _ => {}
        }
    }
    targets
}

/// Checks the collections `info` reads and refers to (D54):
///
/// - A collection it `reads` must exist if its owner is registered (another
///   plugin, or `info` itself). When the owner is not registered yet the read
///   is accepted, since the plugins folder loads in file order; the collection
///   is then absent from the reader's contexts until the owner arrives.
/// - A `ref` field or cell must point into a collection `info` owns or reads.
fn check_collections(entries: &[Arc<Entry>], info: &Info) -> Result<(), HostError> {
    let unknown = |collection: &str| HostError::UnknownCollection {
        plugin: info.id.clone(),
        collection: collection.to_owned(),
    };
    for read in &info.reads {
        let owner = collection_owner(read);
        let declared = if owner == info.id {
            Some(info.collections.iter().any(|c| c.id == *read))
        } else {
            entries
                .iter()
                .find(|e| e.id() == owner)
                .map(|e| e.info().collections.iter().any(|c| c.id == *read))
        };
        if declared == Some(false) {
            return Err(unknown(read));
        }
    }
    for target in ref_targets(info) {
        let reachable = info.collections.iter().any(|c| c.id == target)
            || info.reads.iter().any(|r| r == target);
        if !reachable {
            return Err(unknown(target));
        }
    }
    Ok(())
}

/// All loaded plugins, by id, in registration order.
///
/// Every call to a plugin goes through the registry, which tracks its
/// [`Health`]:
///
/// - A failed call ([`CallError`] of any kind) makes the plugin
///   [`Health::Degraded`]; the call still returns the last good output of
///   that hook, marked [`Outcome::stale`]. The plugin's items and field data
///   are untouched and every other plugin keeps running.
/// - Failure streaks are counted per hook (`timing`, `plan`, `check`,
///   `summarize`); a success ends only its own hook's streak. The plugin is
///   [`Health::Healthy`] when no streak is running.
/// - After [`MAX_CONSECUTIVE_FAILURES`](crate::MAX_CONSECUTIVE_FAILURES)
///   failures in a row of any hook the plugin is [`Health::Paused`]: calls
///   to it, of every hook, are skipped (the runtime is not touched) and
///   return stale output until [`Registry::re_enable`].
///
/// Calls to one plugin are serialised: a second call waits for the first, so
/// the stale outputs and the health always reflect the call that ran last.
/// Calls to different plugins run in parallel, and no lock is held while
/// reading the plugin list or status. All methods take `&self`, so a
/// `Registry` shared in an `Arc` can be called from many pool threads and
/// plugins can be registered or removed at any time. Callers pass the
/// current time in milliseconds (`now_ms`); the registry never reads a
/// clock.
///
/// ```
/// use diurna_host::{LogBuffer, NativeRuntime, Registry};
/// use diurna_sdk::prelude::*;
///
/// struct Quiet;
/// impl Plugin for Quiet {
///     const HOOKS: &'static [diurna_sdk::Hook] = Hook::CLASSIC;
///
///     fn describe() -> Info {
///         Info::new("quiet", "Quiet", "0.1.0")
///     }
///     fn plan(_: &Context) -> Result<Vec<Proposal>, String> {
///         Err("nothing to plan".into())
///     }
/// }
///
/// let registry = Registry::new();
/// registry
///     .register(NativeRuntime::<Quiet>::with_log_buffer(&LogBuffer::default())?)?;
///
/// let ctx = Context {
///     today: Date::new(2026, 10, 11)?,
///     now: 0,
///     horizon_end: Date::new(2026, 10, 25)?,
///     items: vec![],
///     settings: vec![],
///     dismissed: vec![],
///     collections: vec![],
/// };
/// // The failure is reported in the outcome, and the plugin degrades.
/// let outcome = registry.plan("quiet", 1_000, &ctx)?;
/// assert!(outcome.stale);
/// assert_eq!(outcome.error.as_deref(), Some("nothing to plan"));
/// assert_eq!(registry.health("quiet")?.consecutive_failures(), 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Default)]
pub struct Registry {
    entries: RwLock<Vec<Arc<Entry>>>,
    /// Where failed calls are recorded, if anywhere.
    failure_log: Option<LogBuffer>,
    /// Ids that [`Registry::replace`] refuses to touch.
    protected: Mutex<Vec<String>>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Self {
        Registry::default()
    }

    /// An empty registry that records every failed hook call in `log`, under
    /// the failing plugin's id: a line with the error, the hook, the time of
    /// the call and whether it paused the plugin (see
    /// [`LogLine`](crate::LogLine)). The same buffer is usually the sink the
    /// plugins log to.
    pub fn with_failure_log(log: LogBuffer) -> Self {
        Registry {
            failure_log: Some(log),
            ..Registry::default()
        }
    }

    /// The entry list for reading; release it before locking any entry.
    fn read_entries(&self) -> RwLockReadGuard<'_, Vec<Arc<Entry>>> {
        self.entries.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The entry list for adding or removing entries.
    fn write_entries(&self) -> RwLockWriteGuard<'_, Vec<Arc<Entry>>> {
        self.entries.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// The entry of plugin `id`, released from the `entries` lock.
    fn entry(&self, id: &str) -> Result<Arc<Entry>, HostError> {
        self.read_entries()
            .iter()
            .find(|e| e.id() == id)
            .cloned()
            .ok_or_else(|| HostError::UnknownPlugin(id.to_owned()))
    }

    /// Adds a plugin, healthy. The runtime's [`Info`] must already be
    /// validated (the runtimes do that when they are built).
    ///
    /// # Errors
    ///
    /// [`HostError::DuplicatePlugin`] if the id is taken,
    /// [`HostError::IdClash`] if another plugin already declares one of its
    /// item types or extensions, and [`HostError::UnknownCollection`] for a
    /// collection it reads or refers to that it can't have (see D54). The
    /// registry is unchanged on error.
    pub fn register(&self, runtime: impl PluginRuntime + 'static) -> Result<(), HostError> {
        self.register_as(runtime, true)
    }

    /// Like [`Registry::register`], with the plugin switched off from the
    /// first moment it is in the registry (as [`Registry::set_enabled`] with
    /// `false` leaves it), so that no call can reach it between the two steps.
    /// For a plugin the user had switched off before it was loaded.
    ///
    /// # Errors
    ///
    /// As [`Registry::register`].
    pub fn register_off(&self, runtime: impl PluginRuntime + 'static) -> Result<(), HostError> {
        self.register_as(runtime, false)
    }

    /// [`Registry::register`] and [`Registry::register_off`]: adds the plugin
    /// switched on or off.
    fn register_as(
        &self,
        runtime: impl PluginRuntime + 'static,
        enabled: bool,
    ) -> Result<(), HostError> {
        let mut entries = self.write_entries();
        if entries.iter().any(|e| e.id() == runtime.info().id) {
            return Err(HostError::DuplicatePlugin(runtime.info().id.clone()));
        }
        check_manifest(&entries, runtime.info())?;
        let entry = Entry::new(Box::new(runtime));
        entry.lock_state().disabled = !enabled;
        entries.push(Arc::new(entry));
        Ok(())
    }

    /// Protects the plugin ids in `ids` (the built-ins): [`Registry::replace`]
    /// and [`Registry::check_replace`] refuse them, whatever the plugin that
    /// claims the id.
    pub fn protect(&self, ids: impl IntoIterator<Item = String>) {
        self.protected
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(ids);
    }

    /// Fails with [`HostError::Protected`] if `id` was protected.
    fn check_protected(&self, id: &str) -> Result<(), HostError> {
        let protected = self
            .protected
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if protected.iter().any(|p| p == id) {
            return Err(HostError::Protected(id.to_owned()));
        }
        Ok(())
    }

    /// Whether [`Registry::replace`] would accept a plugin with this manifest:
    /// its item types and extensions must not belong to any plugin other than
    /// the one with its own id (which it would replace).
    ///
    /// # Errors
    ///
    /// [`HostError::Protected`], [`HostError::IdClash`],
    /// [`HostError::UnknownCollection`].
    pub fn check_replace(&self, info: &Info) -> Result<(), HostError> {
        self.check_protected(&info.id)?;
        check_manifest(&self.read_entries(), info)
    }

    /// Adds a plugin, or, if one with the same id is registered, swaps it for
    /// the new one in place (same position in the list). The new plugin starts
    /// healthy, with no remembered output and switched on; what the old
    /// instance had cached is gone. Returns whether a plugin was replaced.
    ///
    /// A call to the old instance that is still running finishes normally and
    /// its result is discarded.
    ///
    /// # Errors
    ///
    /// [`HostError::Protected`] if the id is protected;
    /// [`HostError::IdClash`] if another plugin declares one of its item types
    /// or extensions; [`HostError::UnknownCollection`] as for
    /// [`Registry::register`]. The registry is unchanged on error.
    pub fn replace(&self, runtime: impl PluginRuntime + 'static) -> Result<bool, HostError> {
        self.check_protected(&runtime.info().id)?;
        let mut entries = self.write_entries();
        check_manifest(&entries, runtime.info())?;
        let entry = Arc::new(Entry::new(Box::new(runtime)));
        match entries.iter().position(|e| e.id() == entry.id()) {
            Some(at) => {
                entries[at] = entry;
                Ok(true)
            }
            None => {
                entries.push(entry);
                Ok(false)
            }
        }
    }

    /// Switches plugin `id` off or on. A plugin that is off is not called:
    /// every hook returns an empty, fresh output (so its proposals, warnings,
    /// stats and attachments disappear at the next recompute; a caller that
    /// caches them drops them at once, as the app's host does), and nothing is
    /// recorded in its health. Switching it on starts its failure streaks over
    /// (as [`Registry::re_enable`]). Callers recompute afterwards.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), HostError> {
        let entry = self.entry(id)?;
        let mut state = entry.lock_state();
        state.disabled = !enabled;
        if enabled {
            state.health.reset();
        }
        Ok(())
    }

    /// Removes plugin `id`, forgetting its health and cached output. A call
    /// already running finishes normally; its result is discarded. The
    /// plugin's ids become free for registration again.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn unregister(&self, id: &str) -> Result<(), HostError> {
        let mut entries = self.write_entries();
        let at = entries
            .iter()
            .position(|e| e.id() == id)
            .ok_or_else(|| HostError::UnknownPlugin(id.to_owned()))?;
        entries.remove(at);
        Ok(())
    }

    /// Every plugin with its health, in registration order.
    pub fn list(&self) -> Vec<PluginStatus> {
        // Release `entries` before taking any `state` lock.
        let entries: Vec<Arc<Entry>> = self.read_entries().clone();
        entries.iter().map(|e| e.status()).collect()
    }

    /// The manifest of plugin `id`.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn info(&self, id: &str) -> Result<Info, HostError> {
        Ok(self.entry(id)?.info().clone())
    }

    /// The collection `id` (`<plugin>/<local>`) and the plugin that owns it,
    /// if that plugin is registered and declares it.
    pub fn collection(&self, id: &str) -> Option<CollectionOwner> {
        let owner = collection_owner(id);
        let entries = self.read_entries();
        let entry = entries.iter().find(|e| e.id() == owner)?;
        let def = entry.info().collections.iter().find(|c| c.id == id)?;
        Some(CollectionOwner {
            plugin: owner.to_owned(),
            def: def.clone(),
        })
    }

    /// The ids of the collections plugin `id` sees in its contexts: its own,
    /// in declaration order, then the ones it `reads` whose owner is
    /// registered and declares them. A read whose owner is absent is left out
    /// (D54).
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn visible_collections(&self, id: &str) -> Result<Vec<String>, HostError> {
        let info = self.entry(id)?.info().clone();
        let mut ids: Vec<String> = info.collections.iter().map(|c| c.id.clone()).collect();
        for read in &info.reads {
            if !ids.contains(read) && self.collection(read).is_some() {
                ids.push(read.clone());
            }
        }
        Ok(ids)
    }

    /// The status of plugin `id`.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn status(&self, id: &str) -> Result<PluginStatus, HostError> {
        Ok(self.entry(id)?.status())
    }

    /// The health of plugin `id`.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn health(&self, id: &str) -> Result<Health, HostError> {
        Ok(self.entry(id)?.lock_state().health.health())
    }

    /// Lets a paused (or degraded) plugin be called again: every failure
    /// streak starts over. The last good outputs are kept until fresh ones
    /// replace them.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn re_enable(&self, id: &str) -> Result<(), HostError> {
        self.entry(id)?.lock_state().health.reset();
        Ok(())
    }

    /// Calls `timing` of plugin `id` for extension `extension_id` on every
    /// item of `items`, as one unit: the result lines up with `items`
    /// (`value[i]` belongs to `items[i]`). `settings` are the plugin's
    /// settings with its declared defaults merged in
    /// ([`effective_settings`](crate::effective_settings)).
    ///
    /// The batch is one health event, however many items there are: it
    /// succeeds if every item does, and fails at the first item that fails
    /// (the rest are not tried). On success the attachments are remembered
    /// per (extension, item id). On failure, and while the plugin is paused,
    /// the outcome is stale and carries the remembered attachments for the
    /// items that have some, so other plugins' occupied time does not jump;
    /// items the plugin never computed get none. An empty batch is not a
    /// call.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`], or [`HostError::UnknownExtension`] if
    /// the plugin does not declare `extension_id` (a caller bug, not a plugin
    /// failure).
    pub fn timing_batch(
        &self,
        id: &str,
        now_ms: u64,
        extension_id: &str,
        items: &[Item],
        settings: &[Field],
    ) -> Result<Outcome<Vec<Vec<Attachment>>>, HostError> {
        self.timing(id, now_ms, extension_id, items, settings, true)
    }

    /// Like [`Registry::timing_batch`], but the call is not a health event:
    /// neither a success nor a failure is recorded (a paused plugin is still
    /// not called, and a failed call still serves the cache). For timing the
    /// few items that appear after a recompute's main batch, namely new
    /// standing proposals, so that a recompute stays one health event per
    /// extension. A failure is not lost: the same items go through the main
    /// batch of the next pass.
    ///
    /// # Errors
    ///
    /// As [`Registry::timing_batch`].
    pub fn timing_batch_unrecorded(
        &self,
        id: &str,
        now_ms: u64,
        extension_id: &str,
        items: &[Item],
        settings: &[Field],
    ) -> Result<Outcome<Vec<Vec<Attachment>>>, HostError> {
        self.timing(id, now_ms, extension_id, items, settings, false)
    }

    /// Shared body of [`Registry::timing_batch`] and
    /// [`Registry::timing_batch_unrecorded`]; `record` says whether the call
    /// is a health event.
    fn timing(
        &self,
        id: &str,
        now_ms: u64,
        extension_id: &str,
        items: &[Item],
        settings: &[Field],
        record: bool,
    ) -> Result<Outcome<Vec<Vec<Attachment>>>, HostError> {
        let entry = self.entry(id)?;
        if !entry.declares_extension(extension_id) {
            return Err(HostError::UnknownExtension {
                plugin: id.to_owned(),
                extension: extension_id.to_owned(),
            });
        }
        if items.is_empty() {
            return Ok(Outcome::from_call(Vec::new()));
        }
        Ok(self.guarded(
            &entry,
            HookCall::new(Hook::Timing, now_ms, record),
            |runtime| runtime.timing(extension_id, items, settings),
            |state, fresh: &Vec<Vec<Attachment>>| state.timing.store(extension_id, items, fresh),
            |state| state.timing.lookup(extension_id, items),
            || vec![Vec::new(); items.len()],
        ))
    }

    /// Calls `plan` of plugin `id`; stale outcomes carry the last good
    /// proposals.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`]. Plugin failures are reported in the
    /// [`Outcome`], not as errors.
    pub fn plan(
        &self,
        id: &str,
        now_ms: u64,
        ctx: &Context,
    ) -> Result<Outcome<Vec<Proposal>>, HostError> {
        let entry = self.entry(id)?;
        Ok(self.guarded(
            &entry,
            HookCall::new(Hook::Plan, now_ms, true),
            |runtime| {
                // References to entries the plugin was not shown are the
                // plugin's mistake, like any other bad output (D54).
                let proposals = runtime.plan(ctx)?;
                validate::proposal_refs(entry.info(), ctx, &proposals)?;
                Ok(proposals)
            },
            |state, fresh| state.proposals.clone_from(fresh),
            |state| state.proposals.clone(),
            Vec::new,
        ))
    }

    /// Calls `check` of plugin `id` (`window` is the visible window `ctx` was
    /// built for, which bounds the days a warning may be about); stale
    /// outcomes carry the last good warnings.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn check(
        &self,
        id: &str,
        now_ms: u64,
        ctx: &Context,
        window: Option<(Date, Date)>,
    ) -> Result<Outcome<Vec<Warning>>, HostError> {
        Ok(self.guarded(
            &*self.entry(id)?,
            HookCall::new(Hook::Check, now_ms, true),
            |runtime| runtime.check(ctx, window),
            |state, fresh| state.warnings.clone_from(fresh),
            |state| state.warnings.clone(),
            Vec::new,
        ))
    }

    /// Calls `summarize` of plugin `id`; stale outcomes carry the last good
    /// stats.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn summarize(
        &self,
        id: &str,
        now_ms: u64,
        ctx: &Context,
        view: &View,
    ) -> Result<Outcome<Vec<Stat>>, HostError> {
        Ok(self.guarded(
            &*self.entry(id)?,
            HookCall::new(Hook::Summarize, now_ms, true),
            |runtime| runtime.summarize(ctx, view),
            |state, fresh| state.stats.clone_from(fresh),
            |state| state.stats.clone(),
            Vec::new,
        ))
    }

    /// Forgets the remembered `timing` results of plugin `id`. Call it when
    /// the plugin's settings change: they are inputs of `timing`, so what was
    /// remembered no longer says what the plugin would answer, and serving it
    /// as stale output would show the old settings' time.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn forget_timing(&self, id: &str) -> Result<(), HostError> {
        self.entry(id)?.lock_state().timing = TimingCache::default();
        Ok(())
    }

    /// Asks plugin `id` what is wrong with `field`, a value the user is
    /// writing to the field's `owner` (`validate` hook). Not cached; a plugin
    /// that is off, paused or does not provide the hook is [`Reply::Skipped`].
    /// A success or failure counts in the plugin's health like any call.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn validate(
        &self,
        id: &str,
        now_ms: u64,
        owner: &Owner,
        field: &Field,
    ) -> Result<Reply<Vec<Problem>>, HostError> {
        Ok(self.uncached(
            &*self.entry(id)?,
            Hook::Validate,
            Counting::Yes,
            now_ms,
            |runtime| runtime.validate(owner, field),
        ))
    }

    /// Asks plugin `id` to upgrade stored `values` (`upgrade` hook):
    /// `Done` holds one entry per value, `None` keeping it. Skipped like
    /// [`Registry::validate`]. A migration call: it runs under the migration
    /// budget, and its outcome is not a health event (see
    /// [`Registry::prepare_migration`]).
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn upgrade(
        &self,
        id: &str,
        now_ms: u64,
        values: &[Stored],
    ) -> Result<Reply<Vec<Option<FieldValue>>>, HostError> {
        Ok(self.uncached(
            &*self.entry(id)?,
            Hook::Upgrade,
            Counting::No,
            now_ms,
            |runtime| runtime.upgrade(values),
        ))
    }

    /// Asks plugin `id` to read the quick-add text in `input` (`parse` hook).
    /// Not cached; a plugin that is off, paused or does not provide the hook is
    /// [`Reply::Skipped`]. A success or failure counts in the plugin's health.
    /// The readings passed [`validate::readings`](crate::validate::readings).
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn parse(
        &self,
        id: &str,
        now_ms: u64,
        input: &ParseInput,
    ) -> Result<Reply<Vec<Reading>>, HostError> {
        Ok(self.uncached(
            &*self.entry(id)?,
            Hook::Parse,
            Counting::Yes,
            now_ms,
            |runtime| runtime.parse(input),
        ))
    }

    /// Asks plugin `id` what the command `inv.command` will do (`command`
    /// hook). `Done(Ok(..))` is the prepared command, whose edits passed
    /// [`validate::prepared`](crate::validate::prepared) as a whole;
    /// `Done(Err(message))` is the plugin declining, with a message for the
    /// user, which is not a failure and is not counted as one. Skipped (the
    /// plugin is off, paused or has no `command` hook) and recorded like
    /// [`Registry::validate`]; an invalid answer is a failed call.
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn prepare(
        &self,
        id: &str,
        now_ms: u64,
        inv: &Invocation,
    ) -> Result<Reply<Result<Prepared, String>>, HostError> {
        Ok(self.uncached(
            &*self.entry(id)?,
            Hook::Command,
            Counting::Yes,
            now_ms,
            |runtime| runtime.prepare(inv),
        ))
    }

    /// Like [`Registry::prepare`], for the reserved `upgrade` command (D56),
    /// whose context reaches the plugin's whole history: the call runs under
    /// the migration budget ([`PluginRuntime::prepare_migration`]).
    ///
    /// A failed migration call is logged to the failure log like any other,
    /// but it is not a health event: a plugin that works otherwise must not
    /// be paused because its migration cannot finish (it is retried at the
    /// next start anyway). Neither does a success end the failure streak of
    /// the plugin's ordinary commands. A plugin that is off or paused is
    /// still [`Reply::Skipped`].
    ///
    /// # Errors
    ///
    /// [`HostError::UnknownPlugin`].
    pub fn prepare_migration(
        &self,
        id: &str,
        now_ms: u64,
        inv: &Invocation,
    ) -> Result<Reply<Result<Prepared, String>>, HostError> {
        Ok(self.uncached(
            &*self.entry(id)?,
            Hook::Command,
            Counting::No,
            now_ms,
            |runtime| runtime.prepare_migration(inv),
        ))
    }

    /// Writes a failed call of `entry`'s plugin to the failure log, if there
    /// is one. `state` is the plugin's state after the failure was counted,
    /// so the line says whether the plugin is paused now.
    fn log_failure(&self, entry: &Entry, state: &State, hook: Hook, message: &str, now_ms: u64) {
        if let Some(log) = &self.failure_log {
            log.record_failure(
                entry.id(),
                FailedCall {
                    hook: hook.name(),
                    message,
                    at_ms: now_ms,
                    paused: state.health.is_paused(),
                },
            );
        }
    }

    /// Books a finished call in `state`, which the caller holds locked: when
    /// it took, the health event if `meta` says it counts, and a failure in
    /// the failure log either way.
    fn settle<T>(
        &self,
        entry: &Entry,
        state: &mut State,
        meta: HookCall,
        took: Duration,
        result: &Result<T, String>,
    ) {
        let HookCall {
            hook,
            now_ms,
            record,
        } = meta;
        state.last_call = Some(took);
        match result {
            Ok(_) => {
                if record {
                    state.health.record_success(hook);
                }
            }
            Err(message) => {
                if record {
                    state.health.record_failure(hook, message.clone(), now_ms);
                }
                self.log_failure(entry, state, hook, message, now_ms);
            }
        }
    }

    /// Runs a call whose answer is not remembered, under health tracking and
    /// serialised with the plugin's other calls (the bookkeeping of
    /// `guarded`, without a cache to serve). A plugin that is off, paused or
    /// does not provide `hook` is [`Reply::Skipped`]. Whether the outcome is a
    /// health event is up to `counting`; a failure is logged either way.
    fn uncached<T>(
        &self,
        entry: &Entry,
        hook: Hook,
        counting: Counting,
        now_ms: u64,
        call: impl FnOnce(&dyn PluginRuntime) -> Result<T, CallError>,
    ) -> Reply<T> {
        if !entry.info().provides(hook) {
            return Reply::Skipped;
        }
        let _serial = entry.lock_calls();
        {
            let state = entry.lock_state();
            if state.disabled || state.health.is_paused() {
                return Reply::Skipped;
            }
        }
        let (result, took) = run_timed(entry, call);
        let meta = HookCall::new(hook, now_ms, counting.counts());
        self.settle(entry, &mut entry.lock_state(), meta, took, &result);
        match result {
            Ok(value) => Reply::Done(value),
            Err(message) => Reply::Failed(message),
        }
    }

    /// Runs one hook call under health tracking, serialised with the
    /// plugin's other calls.
    ///
    /// - `meta` says which hook this is, when, and whether the call counts
    ///   for health tracking.
    /// - `call` runs the plugin. It is skipped while the plugin is paused.
    /// - `store` remembers a fresh output of a successful call.
    /// - `last_good` rebuilds the output to serve when the call failed or was
    ///   skipped.
    /// - `nothing` builds the empty output served, fresh, while the plugin is
    ///   switched off.
    ///
    /// `store` and `last_good` run under the `state` lock and must be cheap;
    /// `call` runs without it.
    fn guarded<T>(
        &self,
        entry: &Entry,
        meta: HookCall,
        call: impl FnOnce(&dyn PluginRuntime) -> Result<T, CallError>,
        store: impl FnOnce(&mut State, &T),
        last_good: impl FnOnce(&State) -> T,
        nothing: impl FnOnce() -> T,
    ) -> Outcome<T> {
        let _serial = entry.lock_calls();
        {
            let state = entry.lock_state();
            if state.disabled {
                // Switched off: no call, no health event, and fresh nothing
                // rather than stale output.
                return Outcome::from_call(nothing());
            }
            if state.health.is_paused() {
                let error = state.health.health().error().map(str::to_owned);
                return Outcome::from_cache(last_good(&state), error);
            }
        }
        let (result, took) = run_timed(entry, call);
        let mut state = entry.lock_state();
        self.settle(entry, &mut state, meta, took, &result);
        match result {
            Ok(value) => {
                store(&mut state, &value);
                Outcome::from_call(value)
            }
            Err(message) => Outcome::from_cache(last_good(&state), Some(message)),
        }
    }
}

/// Runs `call` against `entry`'s plugin and times it with a monotonic clock,
/// without the `state` lock, so status queries never wait for a slow plugin.
/// A failure comes back as its text.
fn run_timed<T>(
    entry: &Entry,
    call: impl FnOnce(&dyn PluginRuntime) -> Result<T, CallError>,
) -> (Result<T, String>, Duration) {
    let started = Instant::now();
    let result = call(entry.runtime.as_ref());
    let took = started.elapsed();
    (result.map_err(|err| err.to_string()), took)
}
