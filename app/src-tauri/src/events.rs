//! Pushing plugin updates to the frontend.
//!
//! The driver thread hands each finished recompute to [`push`], which turns
//! it into a [`PluginsUpdateDto`](crate::api::dto::PluginsUpdateDto) and emits
//! it as the [`PLUGINS_EVENT`] Tauri event (`plugins:update`). The frontend
//! merges it into what it holds; the DTO's docs say how.

use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::api;
use crate::commands::Db;
use crate::plugin_host::{Report, PLUGINS_EVENT};

/// Emits the outcome of a recompute: the `plugins:update` event on success.
/// A failed recompute is logged to stderr; the driver retries it by itself.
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
