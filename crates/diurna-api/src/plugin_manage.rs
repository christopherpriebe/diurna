//! Managing plugins: switching them off and on, installing and uninstalling
//! WASM components, their logs and the files that did not load (D43).
//!
//! The file rules (what a valid component is, `<id>.wasm`, atomic writes,
//! duplicate ids) are `diurna_host::plugin_files`, shared with `cargo xtask
//! install`; what is specific to the app (the absolute-path rule for what the user
//! picks, the saved Off choice, mapping failures to [`ApiError`]) is here.
//!
//! # Install in two halves
//!
//! [`install_plugin`] is [`load_plugin_file`] (read, compile and validate; no
//! lock needed, and slow) followed by [`install_loaded`] (write the file, swap
//! the plugin in; needs the store lock). The Tauri command calls the halves
//! separately so a recompute and other commands are not held up by the
//! compiler.
//!
//! # Off is app state
//!
//! Which plugins are switched off is the app setting `plugins_off` (a JSON
//! array of ids, built-ins included). It is applied at start and after an
//! install, forgotten on uninstall, and travels with backups; unlike item
//! edits it is not an undo step.
//!
//! # Errors
//!
//! Callers' mistakes (a relative path, a file that is not a plugin, a
//! built-in's id, clashing item types) are `invalid`; an unknown plugin is
//! `not_found`; a file that cannot be read or written is `internal`.

use diurna_host::plugin_files::{self, ReadError};
use diurna_store::Store;

use super::clock::Clock;
use super::dto::{InstalledPluginDto, LogLineDto, UnloadedListDto};
use super::error::ApiError;
use super::plugins::{dtos, list_plugins};
use crate::plugin_host::{now_ms, PluginHost};

/// The app setting that lists the plugins the user switched off (a JSON array
/// of ids). It travels with backups; unlike the plugins, it is not an undo
/// step.
const PLUGINS_OFF_KEY: &str = "plugins_off";

/// The ids of the plugins the user switched off. A stored value that does not
/// parse counts as none.
///
/// # Errors
///
/// `internal` on a database failure.
pub fn switched_off_plugins(store: &Store) -> Result<Vec<String>, ApiError> {
    Ok(store
        .app_setting(PLUGINS_OFF_KEY)?
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default())
}

/// Saves the list of switched-off plugins.
fn save_switched_off(store: &mut Store, ids: &[String]) -> Result<(), ApiError> {
    let json = serde_json::to_string(ids)
        .map_err(|e| ApiError::internal(format!("cannot save the plugin list: {e}")))?;
    Ok(store.set_app_setting(PLUGINS_OFF_KEY, &json)?)
}

/// Switches a plugin off or on, built-ins included, and remembers the choice
/// (it survives a restart and a reinstall). A plugin that is off is not
/// called, and switching it off takes its proposals, warnings, stats and
/// attachments out of the plugin state at once (the host revision moves, so a
/// read of the state right after is already clean); the recompute that
/// follows reports its proposals as `removed` in the next `plugins:update`,
/// and no recompute brings them back while it is off. The list shows it as
/// off. Switching it on lets it run again with a clean health record; its
/// output comes back with the recompute that follows.
///
/// # Errors
///
/// `not_found` for an unknown plugin.
pub fn set_plugin_enabled(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
    enabled: bool,
) -> Result<(), ApiError> {
    host.registry().info(plugin)?;
    let mut off = switched_off_plugins(store)?;
    off.retain(|id| id != plugin);
    if !enabled {
        off.push(plugin.to_owned());
    }
    save_switched_off(store, &off)?;
    host.set_enabled(plugin, enabled, now_ms(clock))?;
    if enabled {
        // An upgrade that was skipped while the plugin was off is still
        // pending (its version is not recorded): run it now.
        super::upgrade_or_log(store, host, clock, plugin);
        // An upgrade may have changed the preset names quick-add matches.
        super::refresh_preset_names(store, host);
    }
    Ok(())
}

/// Installs the component at the absolute path `path` into the plugins folder
/// (as `<id>.wasm`, the same rules as `cargo xtask install`) and runs it,
/// after upgrading the values it stored in an older form (see
/// [`upgrade_plugin`](super::upgrade_plugin)). A
/// plugin of the same id that is running is replaced by the new version,
/// which starts healthy; whether the plugin is switched off stays as the user
/// chose. Everything is recomputed.
///
/// # Errors
///
/// `invalid` if the path is not absolute or too big, the file is not a valid
/// plugin (the message says why), the plugin's id is a built-in's, its item
/// types or extensions belong to another plugin, or the app has no plugins
/// folder; `internal` if the file cannot be read or the folder not written, or
/// if the file it replaces changed while the plugin was being installed.
pub fn install_plugin(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    path: &str,
) -> Result<InstalledPluginDto, ApiError> {
    install_loaded(store, host, clock, load_plugin_file(host, path)?)
}

/// A plugin component read from a file and compiled, not yet installed.
pub struct LoadedComponent {
    runtime: diurna_host::WasmRuntime,
    bytes: Vec<u8>,
}

/// The first half of [`install_plugin`], which needs no store lock: reads the
/// regular file at the absolute path `path` (at most [`plugin_files::MAX_COMPONENT_BYTES`]) and compiles and
/// validates it, so the slow part happens before the store is locked.
///
/// # Errors
///
/// `invalid` if the path is not absolute, is not a regular file, is too big or
/// is not a valid plugin; `internal` if the file cannot be read.
pub fn load_plugin_file(host: &PluginHost, path: &str) -> Result<LoadedComponent, ApiError> {
    let file = std::path::Path::new(path);
    if !file.is_absolute() {
        return Err(ApiError::invalid(format!(
            "{path:?} is not an absolute path"
        )));
    }
    let bytes = plugin_files::read_component(file).map_err(|e| match e {
        ReadError::Io { .. } => ApiError::internal(e.to_string()),
        other => ApiError::invalid(other.to_string()),
    })?;
    let runtime = host.load_component(&bytes)?;
    Ok(LoadedComponent { runtime, bytes })
}

/// The second half of [`install_plugin`], with the store lock held: writes the
/// file, swaps the plugin in and reapplies the saved Off choice (a failure
/// reading it leaves the plugin on and does not undo the install).
///
/// # Errors
///
/// `invalid` for a built-in's id or clashing item types, `internal` if the
/// folder cannot be written or the file it replaces changed since
/// [`load_plugin_file`] looked at it (the message says to try again).
pub fn install_loaded(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    loaded: LoadedComponent,
) -> Result<InstalledPluginDto, ApiError> {
    let LoadedComponent { runtime, bytes } = loaded;
    let installation = host.install_runtime(store, runtime, &bytes, now_ms(clock))?;
    // The new version may declare kinds the stored values do not have yet.
    super::upgrade_or_log(store, host, clock, &installation.id);
    super::refresh_preset_names(store, host);
    host.switch_off(&switched_off_plugins(store).unwrap_or_else(|e| {
        eprintln!(
            "cannot read the list of switched-off plugins: {}",
            e.message
        );
        Vec::new()
    }));
    let plugin = list_plugins(host)
        .into_iter()
        .find(|p| p.id == installation.id)
        .ok_or_else(|| ApiError::internal("the installed plugin is not registered"))?;
    Ok(InstalledPluginDto {
        plugin,
        replaced: installation.replaced,
    })
}

/// An uninstall whose files have been looked at, not yet carried out: the
/// result of [`prepare_uninstall_plugin`], the input of [`uninstall_prepared`].
pub struct PreparedUninstall {
    plugin: String,
}

/// The first half of [`uninstall_plugin`], which needs no store lock: looks at
/// the files that may hold `plugin` and compiles those the host has not seen
/// before (a file put there since it loaded), so [`uninstall_prepared`] can
/// tell which files still hold the plugin without compiling anything (D100).
/// A file that changes after this is left alone by the second half.
pub fn prepare_uninstall_plugin(host: &PluginHost, plugin: &str) -> PreparedUninstall {
    host.prepare_uninstall(plugin);
    PreparedUninstall {
        plugin: plugin.to_owned(),
    }
}

/// Removes an installed (WASM) plugin: its file, the plugin, its proposals,
/// warnings, stats and log. Its data stays in the database (item fields,
/// settings, dismissals) and so do the items of its types, so installing it
/// again finds them; its choice to be off is forgotten (if that cannot be
/// saved, the failure is only logged: the plugin is removed and the call
/// succeeds). Any other file that holds the same plugin is removed too.
///
/// This is [`prepare_uninstall_plugin`] followed by [`uninstall_prepared`],
/// for callers that hold the store lock anyway; the Tauri command calls the
/// halves separately, so the compiler is not run under the lock.
///
/// # Errors
///
/// `not_found` for an unknown plugin; `invalid` for a built-in one;
/// `internal` if its file cannot be removed.
pub fn uninstall_plugin(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    plugin: &str,
) -> Result<(), ApiError> {
    uninstall_prepared(store, host, clock, prepare_uninstall_plugin(host, plugin))
}

/// The second half of [`uninstall_plugin`], with the store lock held: removes
/// the files that still hold the plugin (recognised by their contents, with
/// no compiling) and then the plugin.
///
/// # Errors
///
/// As [`uninstall_plugin`].
pub fn uninstall_prepared(
    store: &mut Store,
    host: &PluginHost,
    clock: &dyn Clock,
    prepared: PreparedUninstall,
) -> Result<(), ApiError> {
    let plugin = prepared.plugin.as_str();
    host.uninstall(store, plugin, now_ms(clock))?;
    // The plugin is gone, so the call has succeeded: forgetting its choice to
    // be off is best effort. A stale id in the list only means that installing
    // the plugin again finds it switched off, which the user can undo.
    if let Err(e) = forget_switched_off(store, plugin) {
        eprintln!(
            "cannot forget that `{plugin}` was switched off: {}",
            e.message
        );
    }
    Ok(())
}

/// Removes `plugin` from the saved list of switched-off plugins, if it is in it.
fn forget_switched_off(store: &mut Store, plugin: &str) -> Result<(), ApiError> {
    let mut off = switched_off_plugins(store)?;
    if off.iter().any(|id| id == plugin) {
        off.retain(|id| id != plugin);
        save_switched_off(store, &off)?;
    }
    Ok(())
}

/// The log of a plugin, oldest line first, bounded to the last
/// [`DEFAULT_LOG_LINES`](diurna_host::DEFAULT_LOG_LINES): what it logged
/// (built-ins included) and the calls of it that failed, each with its hook,
/// time and whether it paused the plugin.
///
/// # Errors
///
/// `not_found` for an unknown plugin.
pub fn plugin_logs(host: &PluginHost, plugin: &str) -> Result<Vec<LogLineDto>, ApiError> {
    host.registry().info(plugin)?;
    Ok(dtos(host.logs().lines(plugin)))
}

/// The files of the plugins folder that are not running (broken ones and
/// refused ones with the reason, and duplicates of a plugin another file
/// provides), with the folder they are in. Read when the plugins folder is
/// loaded (a moment after the window opens, D97) and updated by installs and
/// uninstalls.
pub fn unloaded_plugins(host: &PluginHost) -> UnloadedListDto {
    UnloadedListDto {
        folder: host.plugins_dir().map(|dir| dir.display().to_string()),
        files: dtos(host.unloaded()),
    }
}
