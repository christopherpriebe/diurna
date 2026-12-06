//! `install`: validates a component and copies it into the plugins folder.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use diurna_api::data_dir::default_data_dir;
use diurna_host::plugin_files::{self, InstallError};
use diurna_host::{WasmEngine, PLUGINS_DIR};

pub use diurna_host::plugin_files::{Installed, Replaced};

/// The plugins folder of the app: `plugins/` in the app data directory,
/// computed the way Tauri does ([`diurna_api::data_dir::default_data_dir`]).
/// A `debug` build of the app has its own data folder, named with
/// [`diurna_host::DEV_DATA_SUFFIX`] (`app.diurna-dev`, D84), so `debug` picks
/// that one.
///
/// # Errors
///
/// If the platform has no data directory.
pub fn default_plugins_dir(debug: bool) -> Result<PathBuf> {
    let data = default_data_dir(debug).context("cannot find the user data folder")?;
    Ok(data.join(PLUGINS_DIR))
}

/// Validates the component at `wasm` and copies it to `<dir>/<plugin id>.wasm`,
/// creating `dir` if needed. The rules are the host's
/// ([`diurna_host::plugin_files::install_bytes`]), which the app applies too.
///
/// The same plugin installed before is replaced. A file of that name holding a
/// different plugin is left alone and is an error; so is any validation
/// failure, before anything is written. The bytes that were validated are the
/// bytes that are written, and the new file appears with a rename, so a failure
/// does not leave half a plugin behind.
///
/// # Errors
///
/// If the component is not valid ([`crate::validate::validate_file`]), the file
/// name is taken by another plugin, or the folder cannot be written.
pub fn install(wasm: &Path, dir: &Path) -> Result<Installed> {
    let bytes = plugin_files::read_component(wasm)?;
    let engine = WasmEngine::new()?;
    plugin_files::install_bytes(&engine, dir, &diurna_builtin::BUILTIN_IDS, &bytes).map_err(
        |error| match error {
            InstallError::Invalid(load) => anyhow::Error::new(load)
                .context(format!("{} is not a valid plugin", wasm.display())),
            other => anyhow::Error::new(other),
        },
    )
}
