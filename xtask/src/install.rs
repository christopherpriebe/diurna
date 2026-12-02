//! `install`: validates a component and copies it into the plugins folder.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use diurna_host::plugin_files::{self, InstallError};
use diurna_host::{WasmEngine, PLUGINS_DIR};

/// The app identifier, which names its data folder (as in `tauri.conf.json`).
const APP_IDENTIFIER: &str = "app.diurna";

pub use diurna_host::plugin_files::{Installed, Replaced};

/// The app's plugins folder: `plugins/` in the app data directory, computed
/// the way Tauri does (`~/Library/Application Support/app.diurna` on macOS,
/// `$XDG_DATA_HOME/app.diurna` on Linux, `%APPDATA%\app.diurna` on Windows).
///
/// # Errors
///
/// If the platform has no data directory.
pub fn default_plugins_dir() -> Result<PathBuf> {
    let data = dirs::data_dir().context("cannot find the user data folder")?;
    Ok(data.join(APP_IDENTIFIER).join(PLUGINS_DIR))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xtask_install_uses_the_identifier_of_the_app() {
        let conf = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/src-tauri/tauri.conf.json"),
        )
        .unwrap();
        let conf: serde_json::Value = serde_json::from_str(&conf).unwrap();
        assert_eq!(conf["identifier"], APP_IDENTIFIER);
    }
}
