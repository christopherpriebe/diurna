//! [`Db`]: the application state a process shares between its threads.
//!
//! One store behind a mutex, the clock and the plugin host. Everything here
//! is plain blocking Rust with no async runtime: the desktop app adds the
//! `async` wrappers that hop to a worker thread (`DbAsync` in the app crate)
//! and the command line calls the methods directly.
//!
//! Everything that touches the store takes its lock first; the host's own lock
//! is only ever taken while holding it or alone (see
//! [`plugin_host`](crate::plugin_host)).
//!
//! # Latency
//!
//! A recompute holds the store lock from taking its batch to committing
//! (D28), so every command that takes the lock waits behind the plugins: up to
//! the 200 ms call deadline per WASM plugin and hook (a bound; fuel stops a
//! runaway sooner and ordinary calls take a few ms), several times over for a
//! few plugins. That is fine for commands that write, but not for
//! [`Db::parse_readings`], which runs on every keystroke of the quick-add box:
//! it reads the overhead preset names from the plugin host's cache and takes
//! no store lock (measured: with a recompute holding the lock for 300 ms, a
//! parse took 0.1 ms through the cache and the whole 300 ms through the
//! store). The other reads still wait; they are one per user action, not one
//! per keystroke.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use diurna_core::Date;
use diurna_host::HostError;
use diurna_store::Store;

use crate::dto::{DataChangedDto, NewItemDto, QuickReadingDto};
use crate::plugin_host::{now_ms, Driver, PluginHost, Recomputed, Report, Touch};
use crate::{self as api, ApiError, Clock, OutsideChanges, Watcher, WATCH_INTERVAL};

/// Marks the plugins folder as loaded when dropped ([`PluginHost::mark_folder_loaded`]).
struct LoadedOnDrop<'a>(&'a PluginHost);

impl Drop for LoadedOnDrop<'_> {
    fn drop(&mut self) {
        self.0.mark_folder_loaded();
    }
}

/// The shared application state: the store behind a mutex (`rusqlite`
/// connections are not `Sync`), the clock and the plugin host. Cheap to clone.
#[derive(Clone)]
pub struct Db {
    inner: Arc<DbInner>,
}

struct DbInner {
    store: Mutex<Store>,
    clock: Arc<dyn Clock>,
    host: Arc<PluginHost>,
    /// The day [`Db::backup_if_new_day`] last looked at, so that a day's
    /// backup is tried once: a failed one is not retried by every recompute.
    backup_day: Mutex<Option<Date>>,
}

impl Db {
    /// Wraps an open store and a clock, and starts a plugin host with the
    /// built-ins registered and everything marked dirty. No recompute runs
    /// until a [`Driver`] is started ([`Db::start_driver`]) or
    /// [`Db::recompute_pending`] is called.
    ///
    /// # Errors
    ///
    /// A built-in plugin failed to load.
    pub fn new(store: Store, clock: Box<dyn Clock>) -> Result<Self, HostError> {
        Self::open(store, clock, None)
    }

    /// Like [`Db::new`], with `plugins_dir` as the folder of installed WASM
    /// plugins: installs write there, and [`Db::load_plugins_folder`] loads
    /// what is in it. The folder is not read here, so this returns without
    /// compiling any component (D97): the host has the built-ins only, with
    /// the saved switched-off choice applied to them and their stored values
    /// upgraded.
    ///
    /// # Errors
    ///
    /// A built-in plugin failed to load.
    pub fn with_plugins_dir(
        store: Store,
        clock: Box<dyn Clock>,
        plugins_dir: PathBuf,
    ) -> Result<Self, HostError> {
        Self::open(store, clock, Some(plugins_dir))
    }

    /// Loads the WASM plugins of the plugins folder and registers them next to
    /// the built-ins (what does not load is listed by
    /// [`api::unloaded_plugins`]), the part of start-up that takes time
    /// (compiling the components, then upgrading what they stored in an older
    /// form, D47). The app runs it on a plain thread after the window is open
    /// (D97); call it from a plain or blocking thread, never from an async
    /// task. Without a plugins folder it does nothing. Calling it again scans
    /// the folder again (a plugin whose id is registered is refused as a
    /// duplicate).
    ///
    /// The compiling holds no lock. The store lock is held from registering
    /// to the end of the upgrades, so a recompute cannot run between them:
    /// the plugins the user switched off are registered off and never called
    /// (not even once), and the others are upgraded before they first run. The
    /// registering marks everything dirty, so the driver's next recompute
    /// reports the new plugin list in a `plugins:update`. Commands that
    /// arrive meanwhile work with the built-ins; one that names a plugin not
    /// loaded yet gets `not_found`, and `copy_days` and `copy_range`, which would leave the
    /// WASM plugins' items out without saying so, is refused until the load
    /// has ended ([`PluginHost::folder_loaded`]).
    pub fn load_plugins_folder(&self) {
        let host = self.host();
        // Set on every way out, a panic included: a load that failed must not
        // leave `copy_days` refusing for the rest of the session.
        let _done = LoadedOnDrop(host);
        if host.plugins_dir().is_none() {
            return;
        }
        let scan = host.scan_folder();
        let mut store = self.lock_store();
        // A saved choice that cannot be read leaves every plugin on.
        let off = api::switched_off_plugins(&store).unwrap_or_default();
        let loaded = host.register_folder(&store, scan, &off, now_ms(self.clock()));
        // Convert what the plugins stored in an older form; a failure is in the plugin's log.
        api::upgrade_plugins(&mut store, host, self.clock(), &loaded);
        // An upgrade may have changed the preset names quick-add matches.
        api::refresh_preset_names(&store, host);
        // Still under the store lock, so no command sees the plugins registered
        // and the flag unset (the guard above covers a panic before this).
        host.mark_folder_loaded();
    }

    /// What the app runs on the plugin thread after the window is open (D85,
    /// D97): today's backup ([`Db::backup_if_new_day`]), then
    /// [`Db::load_plugins_folder`]. The backup comes first so that it holds
    /// what the database was before the migration of any WASM plugin that was
    /// updated, which that load runs. It cannot come before the built-ins'
    /// own upgrade, which [`Db::with_plugins_dir`] runs while opening, since
    /// the window must not wait for a copy of the database (the upgrade of
    /// built-ins changes values only when a built-in's version changed).
    /// Call it from a plain or blocking thread.
    pub fn load_plugins_at_start(&self) {
        // As in `load_plugins_folder`: set even if the backup panics.
        let _done = LoadedOnDrop(self.host());
        self.backup_if_new_day(&self.lock_store());
        self.load_plugins_folder();
    }

    fn open(
        store: Store,
        clock: Box<dyn Clock>,
        plugins_dir: Option<PathBuf>,
    ) -> Result<Self, HostError> {
        let clock: Arc<dyn Clock> = Arc::from(clock);
        let mut store = store;
        let host = Arc::new(api::builtin_host(&store, Arc::clone(&clock), plugins_dir)?);
        // Convert what plugins stored in an older form (D47); a failure is in the plugin's log.
        api::upgrade_registered(&mut store, &host, clock.as_ref());
        // Warm the quick-add cache; if the read fails the first parse retries.
        api::refresh_preset_names(&store, &host);
        Ok(Db {
            inner: Arc::new(DbInner {
                store: Mutex::new(store),
                clock,
                host,
                backup_day: Mutex::new(None),
            }),
        })
    }

    /// The clock, for calls that do not touch the store.
    pub fn clock(&self) -> &dyn Clock {
        self.inner.clock.as_ref()
    }

    /// The plugin host, for calls that do not touch the store.
    pub fn host(&self) -> &PluginHost {
        &self.inner.host
    }

    /// Locks the store. A poisoned mutex (an earlier closure panicked) is
    /// recovered rather than propagated: every store operation is one
    /// transaction that rolls back when dropped during unwinding, so the
    /// connection stays consistent.
    pub fn lock_store(&self) -> MutexGuard<'_, Store> {
        self.inner
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `f` against the store for a command that changes items: `f` notes
    /// the item types it touches in the [`Touch`], and when it has succeeded
    /// they are reported to the host as a change, so plugins that read them
    /// are recomputed. The report happens before the store lock is released.
    ///
    /// # Errors
    ///
    /// Returns what `f` returns; nothing is reported if `f` fails.
    pub fn changing<T>(
        &self,
        f: impl FnOnce(&mut Store, &dyn Clock, &mut Touch) -> Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        let mut store = self.lock_store();
        let mut touch = Touch::default();
        let out = f(&mut store, self.clock(), &mut touch)?;
        // Undo can revert the presets: read them again before the store lock
        // is released.
        let everything = touch.is_everything();
        touch.report(self.host(), now_ms(self.clock()));
        if everything {
            api::refresh_preset_names(&store, self.host());
        }
        Ok(out)
    }

    /// Parses a quick-add line (see [`api::parse_readings`]) without taking
    /// the store lock when the plugin host has the preset names, so typing
    /// never waits for a recompute (see the module docs). The names are read
    /// from the store, under its lock, only when they are not cached. A line
    /// that starts with a slash command of a plugin that has a parser also
    /// asks that plugin (reading its settings under the store lock), and the
    /// readings are merged by score (see [`api::CORE_SCORE`]). A plain line
    /// asks no plugin. A night is answered filed under the date it starts on
    /// (D52, [`api::file_reading`]).
    ///
    /// # Errors
    ///
    /// As [`api::parse_readings`].
    pub fn parse_readings(
        &self,
        input: &str,
        selected_date: &str,
    ) -> Result<Vec<QuickReadingDto>, ApiError> {
        let names = match self.host().preset_names() {
            Some(names) => names,
            None => {
                let store = self.lock_store();
                let names: Arc<[String]> = api::preset_names(&store)?.into();
                self.host().set_preset_names(Arc::clone(&names));
                names
            }
        };
        let settings = |plugin: &str| Ok(self.lock_store().settings(plugin)?);
        api::parse_readings_merged(
            self.host(),
            &names,
            self.clock(),
            input,
            selected_date,
            &settings,
        )
    }

    /// Creates an item (the `create_item` command): a night that starts in the
    /// early morning is filed under the previous date first (D52,
    /// [`api::file_new_item`]).
    ///
    /// # Errors
    ///
    /// As [`api::create_item`], and `invalid` for a malformed date.
    pub fn create_item(&self, item: NewItemDto) -> Result<String, ApiError> {
        let item = api::file_new_item(self.host(), item)?;
        self.changing(|store, _, touch| {
            touch.types([item.type_id.clone()]);
            api::create_item(store, item)
        })
    }

    /// Makes today's daily backup ([`api::daily_backup`], D85) the first time
    /// this is called on a given local day, and does nothing on later calls
    /// that day, so calling it on every recompute costs a clock reading and a
    /// comparison (and, while the backup is off, one settings read). The attempt
    /// is recorded even if it fails (the failure is in the `core` plugin's
    /// log), so a failing disk is not retried on every edit; the next day, or
    /// the next start, tries again. While the daily backup is switched off
    /// (D119) the day is not recorded, so switching it on makes today's copy
    /// at the next call. `store` is the locked store of the caller.
    pub fn backup_if_new_day(&self, store: &Store) {
        let Ok(today) = self.inner.clock.today() else {
            return;
        };
        let mut tried = self
            .inner
            .backup_day
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *tried == Some(today) {
            return;
        }
        // Off: nothing to try, and the day stays unmarked. A failed read
        // counts as on, as in `api::daily_backup`.
        if !api::get_daily_backup_on(store).unwrap_or(true) {
            return;
        }
        *tried = Some(today);
        api::daily_backup_or_log(store, self.host(), self.inner.clock.as_ref());
    }

    /// Runs the batch that is due, if any (all of it at once with `force`),
    /// under the store lock. See [`PluginHost::run_pending`].
    ///
    /// # Errors
    ///
    /// `internal` if the recompute fails; the batch is requeued.
    pub fn recompute_pending(&self, force: bool) -> Result<Option<Recomputed>, ApiError> {
        let store = self.lock_store();
        // A day change marks everything dirty, so this runs shortly after
        // midnight while the app is open (and at the first recompute).
        self.backup_if_new_day(&store);
        self.host()
            .run_pending(&*store, self.inner.clock.as_ref(), force)
    }

    /// Starts the thread that runs recomputes as they fall due and hands each
    /// [`Report`] to `report`. Dropping the returned [`Driver`] stops it.
    pub fn start_driver(&self, report: impl FnMut(Report) + Send + 'static) -> Driver {
        let db = self.clone();
        Driver::spawn(
            self.inner.host.clone(),
            self.inner.clock.clone(),
            move || db.recompute_pending(false),
            report,
        )
    }

    /// Starts the thread that looks once a second ([`WATCH_INTERVAL`]) for a
    /// commit by another process (the command line, D106) and hands each
    /// change to `report`. The baseline is read here, under the store lock,
    /// before the thread starts, and each poll takes the store lock: see
    /// [`OutsideChanges::poll`] for what it does to the plugin host. Dropping
    /// the returned [`Watcher`] stops the thread.
    ///
    /// # Errors
    ///
    /// `internal` if the baseline cannot be read or the thread cannot be
    /// started.
    pub fn start_watcher(
        &self,
        report: impl FnMut(DataChangedDto) + Send + 'static,
    ) -> Result<Watcher, ApiError> {
        self.start_watcher_every(WATCH_INTERVAL, report)
    }

    /// [`Db::start_watcher`] with a different interval, for tests.
    ///
    /// # Errors
    ///
    /// As [`Db::start_watcher`].
    pub fn start_watcher_every(
        &self,
        interval: std::time::Duration,
        report: impl FnMut(DataChangedDto) + Send + 'static,
    ) -> Result<Watcher, ApiError> {
        let mut changes = OutsideChanges::start(&self.lock_store())?;
        let db = self.clone();
        Watcher::spawn(
            interval,
            move || changes.poll(&db.lock_store(), db.host(), db.clock()),
            report,
        )
    }
}
