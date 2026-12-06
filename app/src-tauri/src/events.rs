//! Pushing plugin updates to the frontend.
//!
//! The driver thread hands each finished recompute to [`push`], which turns
//! it into a [`PluginsUpdateDto`](crate::api::dto::PluginsUpdateDto) and emits
//! it as the [`PLUGINS_EVENT`] Tauri event (`plugins:update`). The frontend
//! merges it into what it holds; the DTO's docs say how.
//!
//! The watcher thread (D106) hands each commit by another process to
//! [`push_data_changed`], which emits the [`DATA_EVENT`] (`data:changed`):
//! the frontend reloads what it shows.

use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::api::dto::DataChangedDto;
use crate::api::{self, DATA_EVENT};
use crate::commands::Db;
use crate::plugin_host::{Report, PLUGINS_EVENT};

/// Emits the outcome of a recompute: the `plugins:update` event on success.
/// A failed recompute is logged to stderr; the driver retries it by itself.
/// (The app log file gets it from [`RecomputeLog`](crate::app_log::RecomputeLog),
/// which the driver's callback runs first.)
///
/// Does nothing if the app has no [`Db`] state yet, or if the event cannot be
/// sent (logged).
pub fn push<R: Runtime>(app: &AppHandle<R>, report: Report) {
    match report {
        Ok(result) => {
            let Some(db) = app.try_state::<Db>() else {
                return;
            };
            let update = api::plugins_update(db.host(), result);
            if let Err(err) = app.emit(PLUGINS_EVENT, update) {
                eprintln!("diurna: cannot send {PLUGINS_EVENT}: {err}");
            }
        }
        Err(err) => eprintln!("diurna: plugin recompute failed, will retry: {err}"),
    }
}

/// Emits the `data:changed` event for a commit by another process (D106). A
/// failure to send is logged to stderr; the next change sends again.
pub fn push_data_changed<R: Runtime>(app: &AppHandle<R>, change: DataChangedDto) {
    if let Err(err) = app.emit(DATA_EVENT, change) {
        eprintln!("diurna: cannot send {DATA_EVENT}: {err}");
    }
}
