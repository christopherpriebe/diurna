//! Starting the plugin host with the built-in plugins.
//!
//! The desktop app and the command line both begin the same way: a host with
//! the built-ins registered and the user's saved "switched off" choice
//! applied. [`builtin_host`] is that step; what follows it (the upgrade of
//! stored values, warming the quick-add cache) is for the caller, because the
//! app does it under its own `Db` and a read-only caller does not do it.

use std::path::PathBuf;
use std::sync::Arc;

use diurna_host::{HostError, LogBuffer};
use diurna_store::Store;

use crate::clock::Clock;
use crate::plugin_host::{now_ms, PluginHost};

/// Starts a [`PluginHost`] with the built-in plugins registered and
/// everything marked dirty, the plugins that `store` records as switched off
/// registered off, and the host's log stamped with `clock`.
///
/// `plugins_dir` is the folder of installed WASM plugins (installs write
/// there, and the built-ins' pre-upgrade backups go next to it). The folder is
/// not read: this compiles no component. No recompute runs, nothing is
/// upgraded and the preset-name cache is cold; run [`upgrade_registered`]
/// and [`refresh_preset_names`] next, as the app does.
///
/// A saved switched-off choice that cannot be read leaves every plugin on.
///
/// # Errors
///
/// A built-in plugin failed to load.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use diurna_api::{builtin_host, FixedClock};
/// use diurna_store::Store;
///
/// let store = Store::open_in_memory().expect("in-memory store");
/// let host = builtin_host(&store, Arc::new(FixedClock::new(1_791_706_830_000, 0)), None)
///     .expect("built-in plugins");
/// assert!(host.is_builtin("core"));
/// ```
///
/// [`upgrade_registered`]: crate::upgrade_registered
/// [`refresh_preset_names`]: crate::refresh_preset_names
pub fn builtin_host(
    store: &Store,
    clock: Arc<dyn Clock>,
    plugins_dir: Option<PathBuf>,
) -> Result<PluginHost, HostError> {
    let now = now_ms(clock.as_ref());
    let logs = LogBuffer::default().with_time_source(move || now_ms(clock.as_ref()));
    let host = PluginHost::configured(now, logs, plugins_dir)?;
    // A saved choice that cannot be read leaves every plugin on.
    host.switch_off(&crate::switched_off_plugins(store).unwrap_or_default());
    Ok(host)
}
