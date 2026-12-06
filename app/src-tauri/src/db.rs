//! The app's side of the managed state: [`DbAsync`], the `async` calls of
//! [`Db`] that commands use, and [`DbPath`].
//!
//! [`Db`] itself (one store behind a mutex, the clock and the plugin host)
//! lives in [`diurna_api`], where the command line and the tests that need no
//! Tauri use it. Only the hop to a worker thread needs Tauri's async runtime,
//! so only that is here: every command is `async`, and runs its blocking
//! store call through one of these methods so that the webview's IPC thread
//! never waits for SQLite or a plugin.

use std::future::Future;

use diurna_api::plugin_host::{PluginHost, Touch};
use diurna_api::{ApiError, Clock, Db};
use diurna_store::Store;

use crate::api::dto::{NewItemDto, QuickReadingDto};

/// The path of the database file, managed next to [`Db`] so `data_info` can
/// report it (the store itself does not remember its path).
#[derive(Debug, Clone)]
pub struct DbPath(pub std::path::PathBuf);

/// Runs `f` on a blocking worker thread with a clone of `db`.
async fn blocking<T, F>(db: &Db, f: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(&Db) -> Result<T, ApiError> + Send + 'static,
{
    let db = db.clone();
    tauri::async_runtime::spawn_blocking(move || f(&db))
        .await
        .map_err(|e| ApiError::internal(format!("database task failed: {e}")))?
}

/// The `async` calls of [`Db`]: each runs its blocking counterpart on a
/// worker thread of Tauri's runtime.
///
/// A trait because [`Db`] is defined in another crate; `use` it where a
/// command (or a test) calls `db.run(..)`.
pub trait DbAsync {
    /// Runs `f` against the store on a blocking worker thread.
    ///
    /// # Errors
    ///
    /// Returns what `f` returns, or an `internal` error if the worker task
    /// failed to complete.
    fn run<T, F>(&self, f: F) -> impl Future<Output = Result<T, ApiError>> + Send
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, &dyn Clock) -> Result<T, ApiError> + Send + 'static;

    /// Like [`DbAsync::run`], with the plugin host for the plugin commands.
    ///
    /// # Errors
    ///
    /// As [`DbAsync::run`].
    fn run_host<T, F>(&self, f: F) -> impl Future<Output = Result<T, ApiError>> + Send
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, &dyn Clock, &PluginHost) -> Result<T, ApiError> + Send + 'static;

    /// Like [`DbAsync::run_host`] without the store lock, for the parts of a
    /// command that only need the plugin host (compiling a component).
    ///
    /// # Errors
    ///
    /// As [`DbAsync::run`].
    fn run_plugins<T, F>(&self, f: F) -> impl Future<Output = Result<T, ApiError>> + Send
    where
        T: Send + 'static,
        F: FnOnce(&PluginHost, &dyn Clock) -> Result<T, ApiError> + Send + 'static;

    /// [`Db::changing`] on a blocking worker thread: for a command that
    /// changes items, `f` notes the item types it touches in the [`Touch`],
    /// and when it has succeeded they are reported to the host as a change,
    /// so plugins that read them are recomputed.
    ///
    /// # Errors
    ///
    /// As [`DbAsync::run`]; nothing is reported if `f` fails.
    fn run_changing<T, F>(&self, f: F) -> impl Future<Output = Result<T, ApiError>> + Send
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, &dyn Clock, &mut Touch) -> Result<T, ApiError> + Send + 'static;

    /// [`Db::parse_readings`] on a blocking worker thread.
    ///
    /// # Errors
    ///
    /// As [`Db::parse_readings`], or an `internal` error if the worker task
    /// failed to complete.
    fn parse_readings_async(
        &self,
        input: String,
        selected_date: String,
    ) -> impl Future<Output = Result<Vec<QuickReadingDto>, ApiError>> + Send;

    /// [`Db::create_item`] on a blocking worker thread.
    ///
    /// # Errors
    ///
    /// As [`Db::create_item`], or an `internal` error if the worker task
    /// failed to complete.
    fn create_item_async(
        &self,
        item: NewItemDto,
    ) -> impl Future<Output = Result<String, ApiError>> + Send;
}

impl DbAsync for Db {
    async fn run<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, &dyn Clock) -> Result<T, ApiError> + Send + 'static,
    {
        blocking(self, move |db| f(&mut db.lock_store(), db.clock())).await
    }

    async fn run_host<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, &dyn Clock, &PluginHost) -> Result<T, ApiError> + Send + 'static,
    {
        blocking(self, move |db| {
            f(&mut db.lock_store(), db.clock(), db.host())
        })
        .await
    }

    async fn run_plugins<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&PluginHost, &dyn Clock) -> Result<T, ApiError> + Send + 'static,
    {
        blocking(self, move |db| f(db.host(), db.clock())).await
    }

    async fn run_changing<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, &dyn Clock, &mut Touch) -> Result<T, ApiError> + Send + 'static,
    {
        blocking(self, move |db| db.changing(f)).await
    }

    async fn parse_readings_async(
        &self,
        input: String,
        selected_date: String,
    ) -> Result<Vec<QuickReadingDto>, ApiError> {
        blocking(self, move |db| db.parse_readings(&input, &selected_date)).await
    }

    async fn create_item_async(&self, item: NewItemDto) -> Result<String, ApiError> {
        blocking(self, move |db| db.create_item(item)).await
    }
}
