//! [`Db`]: the managed application state.
//!
//! One store behind a mutex, the clock and the plugin host. Everything that
//! touches the store takes its lock first; the host's own lock is only ever
//! taken while holding it or alone (see [`plugin_host`](crate::plugin_host)).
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

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use std::path::PathBuf;

use diurna_host::{HostError, LogBuffer};
use diurna_store::Store;

use crate::api::dto::{NewItemDto, QuickReadingDto};
use crate::api::{self, ApiError, Clock};
use crate::plugin_host::{now_ms, Driver, PluginHost, Recomputed, Report, Touch};

/// The path of the database file, managed next to [`Db`] so `data_info` can
/// report it (the store itself does not remember its path).
#[derive(Debug, Clone)]
pub struct DbPath(pub std::path::PathBuf);

/// The managed application state: the store behind a mutex (`rusqlite`
/// connections are not `Sync`), the clock and the plugin host. Cheap to clone.
#[derive(Clone)]
pub struct Db {
    inner: Arc<DbInner>,
}

struct DbInner {
    store: Mutex<Store>,
    clock: Arc<dyn Clock>,
    host: Arc<PluginHost>,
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
    /// plugins: every `*.wasm` in it is loaded and registered next to the
    /// built-ins (what does not load is listed by
    /// [`api::unloaded_plugins`]), and installs
    /// write there. The plugins the user switched off stay off. Compiling the
    /// components takes a moment, so call it from a plain thread (the app's
    /// `setup` does), not from an async task.
    ///
    /// # Errors
    ///
    /// A built-in plugin failed to load. A WASM plugin that fails is not an
    /// error: it is listed as unloaded.
    pub fn with_plugins_dir(
        store: Store,
        clock: Box<dyn Clock>,
        plugins_dir: PathBuf,
    ) -> Result<Self, HostError> {
        Self::open(store, clock, Some(plugins_dir))
    }

    fn open(
        store: Store,
        clock: Box<dyn Clock>,
        plugins_dir: Option<PathBuf>,
    ) -> Result<Self, HostError> {
        let clock: Arc<dyn Clock> = Arc::from(clock);
        let stamp = Arc::clone(&clock);
        let logs = LogBuffer::default().with_time_source(move || now_ms(stamp.as_ref()));
        let now = now_ms(clock.as_ref());
        let mut store = store;
        let host = Arc::new(PluginHost::configured(now, logs, plugins_dir)?);
        host.load_folder(now);
        // A saved choice that cannot be read leaves every plugin on.
        host.switch_off(&api::switched_off_plugins(&store).unwrap_or_default());
        // Convert what plugins stored in an older form (D47); a failure is in the plugin's log.
        api::upgrade_registered(&mut store, &host, clock.as_ref());
        // Warm the quick-add cache; if the read fails the first parse retries.
        api::refresh_preset_names(&store, &host);
        Ok(Db {
            inner: Arc::new(DbInner {
                store: Mutex::new(store),
                clock,
                host,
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

    /// Runs `f` on a blocking worker thread with this `Db`.
    async fn blocking<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&Db) -> Result<T, ApiError> + Send + 'static,
    {
        let db = self.clone();
        tauri::async_runtime::spawn_blocking(move || f(&db))
            .await
            .map_err(|e| ApiError::internal(format!("database task failed: {e}")))?
    }

    /// Runs `f` against the store on a blocking worker thread.
    ///
    /// # Errors
    ///
    /// Returns what `f` returns, or an `internal` error if the worker task
    /// failed to complete.
    pub async fn run<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, &dyn Clock) -> Result<T, ApiError> + Send + 'static,
    {
        self.blocking(move |db| f(&mut db.lock_store(), db.clock()))
            .await
    }

    /// Like [`Db::run`], with the plugin host for the plugin commands.
    ///
    /// # Errors
    ///
    /// As [`Db::run`].
    pub async fn run_host<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, &dyn Clock, &PluginHost) -> Result<T, ApiError> + Send + 'static,
    {
        self.blocking(move |db| f(&mut db.lock_store(), db.clock(), db.host()))
            .await
    }

    /// Like [`Db::run_host`] without the store lock, for the parts of a
    /// command that only need the plugin host (compiling a component).
    ///
    /// # Errors
    ///
    /// As [`Db::run`].
    pub async fn run_plugins<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&PluginHost, &dyn Clock) -> Result<T, ApiError> + Send + 'static,
    {
        self.blocking(move |db| f(db.host(), db.clock())).await
    }

    /// Like [`Db::run`] for a command that changes items: `f` notes the item
    /// types it touches in the [`Touch`], and when it has succeeded they are
    /// reported to the host as a change, so plugins that read them are
    /// recomputed. The report happens before the store lock is released.
    ///
    /// # Errors
    ///
    /// As [`Db::run`]; nothing is reported if `f` fails.
    pub async fn run_changing<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, &dyn Clock, &mut Touch) -> Result<T, ApiError> + Send + 'static,
    {
        self.blocking(move |db| db.changing(f)).await
    }

    /// The blocking core of [`Db::run_changing`].
    ///
    /// # Errors
    ///
    /// As [`Db::run_changing`].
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

    /// [`Db::parse_readings`] on a blocking worker thread.
    ///
    /// # Errors
    ///
    /// As [`Db::parse_readings`], or an `internal` error if the worker task
    /// failed to complete.
    pub async fn parse_readings_async(
        &self,
        input: String,
        selected_date: String,
    ) -> Result<Vec<QuickReadingDto>, ApiError> {
        self.blocking(move |db| db.parse_readings(&input, &selected_date))
            .await
    }

    /// Creates an item (the `create_item` command): a night that starts in the
    /// early morning is filed under the previous date first (D52,
    /// [`api::file_new_item`]). Blocking; see [`Db::create_item_async`].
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

    /// [`Db::create_item`] on a blocking worker thread.
    ///
    /// # Errors
    ///
    /// As [`Db::create_item`], or an `internal` error if the worker task
    /// failed to complete.
    pub async fn create_item_async(&self, item: NewItemDto) -> Result<String, ApiError> {
        self.blocking(move |db| db.create_item(item)).await
    }

    /// Deletes an item or series (the `delete_item` command) and reports the
    /// change: the item's type, and for a series the types of its detached
    /// copies, which go with it and may differ after a "this day" type
    /// change. Blocking; see [`Db::delete_item_async`].
    ///
    /// # Errors
    ///
    /// As [`api::delete_item`].
    pub fn delete_item(&self, id: &str) -> Result<(), ApiError> {
        self.changing(|store, _, touch| {
            touch.item_and_copies(store, id);
            api::delete_item(store, id)
        })
    }

    /// [`Db::delete_item`] on a blocking worker thread.
    ///
    /// # Errors
    ///
    /// As [`Db::delete_item`], or an `internal` error if the worker task
    /// failed to complete.
    pub async fn delete_item_async(&self, id: String) -> Result<(), ApiError> {
        self.blocking(move |db| db.delete_item(&id)).await
    }

    /// Runs the batch that is due, if any (all of it at once with `force`),
    /// under the store lock. See [`PluginHost::run_pending`].
    ///
    /// # Errors
    ///
    /// `internal` if the recompute fails; the batch is requeued.
    pub fn recompute_pending(&self, force: bool) -> Result<Option<Recomputed>, ApiError> {
        let store = self.lock_store();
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
}
