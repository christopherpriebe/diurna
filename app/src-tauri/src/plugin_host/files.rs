//! WASM plugins as files: loading the plugins folder at start, installing a
//! component into it and uninstalling one.
//!
//! The file rules (what a valid component is, `<id>.wasm`, atomic writes,
//! duplicate ids, broken files) are `diurna_host::plugin_files`, which
//! `cargo xtask install` uses too. This module adds what only the running app
//! has: registering with the registry and the scheduler, dropping what a
//! removed plugin left in the proposal cache and the snapshot, and the list of
//! files that did not load.
//!
//! These functions are for a blocking thread (they compile components, see
//! D37). Compiling is done before the store lock is taken
//! ([`PluginHost::load_component`]); [`PluginHost::install_runtime`] and
//! [`PluginHost::uninstall`] take the store (shared or exclusive) as a
//! reminder that the caller must hold the store lock (the commands pass the
//! locked store, so a call with no store in hand does not compile). The type
//! cannot prove the lock is held; holding it is what keeps a recompute from
//! running against a plugin that is being swapped.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use diurna_host::plugin_files::{self, one_line, InstallError, Replaced, SkipReason, SkippedFile};
use diurna_host::{permissions, PluginRuntime, WasmEngine, WasmRuntime};
use diurna_store::Store;

use super::PluginHost;
use crate::api::ApiError;

/// What the host knows about plugin files.
#[derive(Default)]
pub(super) struct Files {
    /// The file each WASM plugin was loaded or installed from, by plugin id.
    sources: HashMap<String, PathBuf>,
    /// Files in the plugins folder that did not load, in file-name order.
    skipped: Vec<SkippedFile>,
}

impl Files {
    /// Whether `reason` says the file holds a valid plugin `plugin` that is
    /// not the running one (a duplicate or a refused file).
    fn is_other_claim(reason: &SkipReason, plugin: &str) -> bool {
        matches!(reason, SkipReason::Duplicate { id, .. } | SkipReason::Refused { id, .. } if id == plugin)
    }

    /// Notes that the file at `path` now provides plugin `id`. The file the
    /// plugin ran from before becomes a duplicate of it, and a broken file of
    /// the same name is gone (it was overwritten).
    fn installed(&mut self, id: &str, path: PathBuf) {
        let file = file_name(&path);
        let before = self.sources.insert(id.to_owned(), path);
        self.skipped.retain(|s| s.file != file);
        for skipped in &mut self.skipped {
            if let SkipReason::Duplicate { id: dup, kept } = &mut skipped.reason {
                if dup == id {
                    kept.clone_from(&file);
                }
            }
        }
        if let Some(old) = before.filter(|old| file_name(old) != file && old.exists()) {
            self.skipped.push(SkippedFile {
                file: file_name(&old),
                reason: SkipReason::Duplicate {
                    id: id.to_owned(),
                    kept: file,
                },
            });
            self.skipped.sort_by(|a, b| a.file.cmp(&b.file));
        }
    }

    /// The files that may hold plugin `plugin` in `dir`: the one it runs from,
    /// then the duplicate and refused ones that claim the same id.
    fn files_of(&self, plugin: &str, dir: Option<&Path>) -> Vec<PathBuf> {
        let others = self
            .skipped
            .iter()
            .filter(|s| Self::is_other_claim(&s.reason, plugin))
            .filter_map(|s| dir.map(|dir| dir.join(&s.file)));
        self.sources
            .get(plugin)
            .cloned()
            .into_iter()
            .chain(others)
            .collect()
    }

    /// Forgets plugin `plugin` and the files that claimed its id.
    fn forget(&mut self, plugin: &str) {
        self.sources.remove(plugin);
        self.skipped
            .retain(|s| !Self::is_other_claim(&s.reason, plugin));
    }
}

/// The result of installing a component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installation {
    /// The id of the plugin that is now installed and running.
    pub id: String,
    /// The version it replaced, if the plugin was installed before.
    pub replaced: Option<String>,
}

/// The file name of `path`, lossily.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl PluginHost {
    /// The folder WASM plugins are installed into and loaded from, if this
    /// host has one.
    pub fn plugins_dir(&self) -> Option<&Path> {
        self.plugins_dir.as_deref()
    }

    /// The app data directory, the parent of the plugins folder, if this host
    /// has one: where backups go.
    pub fn data_dir(&self) -> Option<&Path> {
        self.plugins_dir().and_then(Path::parent)
    }

    /// The shared WASM engine, started on first use.
    fn engine(&self) -> Result<&WasmEngine, ApiError> {
        self.engine
            .get_or_init(WasmEngine::new)
            .as_ref()
            .map_err(|e| ApiError::internal(e.to_string()))
    }

    /// The files of the plugins folder that were not loaded: invalid ones
    /// with their reason, refused ones (valid plugins the app would not
    /// register) and the ones whose plugin id another file already provides.
    pub fn unloaded(&self) -> Vec<SkippedFile> {
        self.lock().files.skipped.clone()
    }

    /// Why a plugin with this manifest may not be registered next to the
    /// built-ins, if so: its id is a built-in's.
    fn builtin_refusal(&self, id: &str) -> Option<String> {
        self.is_builtin(id)
            .then(|| InstallError::Reserved(id.to_owned()).to_string())
    }

    /// Loads the plugins folder and registers what it holds next to the
    /// built-ins (without a folder this does nothing). Each plugin id's files
    /// are tried in turn (`<id>.wasm`, then by file name) until one is
    /// accepted, so a file that is refused (a built-in's id, item types that
    /// belong to another plugin) does not hide another that would load. Every
    /// file that is not loaded is kept for [`PluginHost::unloaded`] with its
    /// reason.
    pub fn load_folder(&self, now_ms: u64) {
        let Some(dir) = self.plugins_dir() else {
            return;
        };
        let sink: Arc<dyn diurna_host::LogSink> = Arc::new(self.logs.clone());
        let scan = self.engine().map_err(|e| e.message).and_then(|engine| {
            plugin_files::scan_folder(engine, dir, &sink)
                .map_err(|e| format!("could not read the plugins folder: {e}"))
        });
        let resolved = match scan {
            Ok(scan) => scan.resolve(|file| {
                let id = file.runtime.info().id.clone();
                if let Some(reason) = self.builtin_refusal(&id) {
                    return Err(reason);
                }
                self.register(file.runtime, now_ms)
                    .map_err(|e| e.to_string())
            }),
            Err(reason) => {
                self.lock().files.skipped.push(SkippedFile {
                    file: dir.display().to_string(),
                    reason: SkipReason::Invalid(one_line(&reason)),
                });
                return;
            }
        };
        let mut shared = self.lock();
        for plugin in resolved.loaded {
            shared.files.sources.insert(plugin.id, plugin.path);
        }
        shared.files.skipped = resolved.skipped;
    }

    /// Compiles and validates the component in `bytes` (the part of an
    /// install that takes time and needs no lock).
    ///
    /// # Errors
    ///
    /// `invalid` if it is not a valid plugin.
    pub fn load_component(&self, bytes: &[u8]) -> Result<WasmRuntime, ApiError> {
        WasmRuntime::load(self.engine()?, bytes, Arc::new(self.logs.clone())).map_err(|e| {
            ApiError::invalid(format!("not a valid plugin: {}", one_line(&e.to_string())))
        })
    }

    /// Installs the component in `bytes`: [`PluginHost::load_component`], then
    /// [`PluginHost::install_runtime`]. For callers that already hold the
    /// store lock; the commands load first and lock after.
    ///
    /// # Errors
    ///
    /// As those two.
    pub fn install(
        &self,
        store: &Store,
        bytes: &[u8],
        now_ms: u64,
    ) -> Result<Installation, ApiError> {
        let runtime = self.load_component(bytes)?;
        self.install_runtime(store, runtime, bytes, now_ms)
    }

    /// Installs `runtime`, which was loaded from `bytes`, into the plugins
    /// folder as `<id>.wasm`, then runs it: a plugin with that id already
    /// running is swapped for the new one (fresh health and caches, its log
    /// kept, its proposals diffed by the next recompute), otherwise it is
    /// added. Everything is marked dirty. The caller must hold the store lock
    /// (see the module docs).
    ///
    /// Nothing changes unless the plugin is not a built-in's id and does not
    /// declare item types or extensions of another plugin.
    ///
    /// The file is written first and the plugin swapped in second. The other
    /// order would leave a running plugin with no file if the write failed,
    /// and the old instance is gone once swapped, so it could not be put back.
    /// Written first, a failed swap can be undone from the file: it is removed
    /// again, or the file it replaced is restored
    /// ([`plugin_files::undo_install`]), so neither failure leaves a
    /// half-installed plugin. (The checks before the write make a refused swap
    /// unlikely; this covers a registry that changed in between.)
    ///
    /// # Errors
    ///
    /// `invalid` for those refusals (and for a host without a plugins
    /// folder); `internal` if the folder cannot be written.
    pub fn install_runtime(
        &self,
        _store: &Store,
        runtime: impl PluginRuntime + 'static,
        bytes: &[u8],
        now_ms: u64,
    ) -> Result<Installation, ApiError> {
        let info = runtime.info().clone();
        if let Some(reason) = self.builtin_refusal(&info.id) {
            return Err(ApiError::invalid(reason));
        }
        let dir = self
            .plugins_dir()
            .ok_or_else(|| ApiError::invalid("this app has no plugins folder"))?;
        self.registry
            .check_replace(&info)
            .map_err(|e| ApiError::invalid(e.to_string()))?;
        let engine = self.engine()?;
        let running = self.registry.info(&info.id).ok().map(|i| i.version);
        let reserved: Vec<&str> = self.builtin.iter().map(String::as_str).collect();
        let installed = plugin_files::install_validated(engine, dir, &reserved, &info, bytes)
            .map_err(|e| match e {
                InstallError::Io { .. } => ApiError::internal(e.to_string()),
                other => ApiError::invalid(other.to_string()),
            })?;
        let replaced = self.registry.replace(runtime);
        self.bump_epoch();
        if let Err(refusal) = replaced {
            let undone = plugin_files::undo_install(&installed);
            let also = undone.err().map_or_else(String::new, |e| {
                format!(
                    " (and {} could not be put back: {e})",
                    installed.path.display()
                )
            });
            return Err(ApiError::internal(format!("{refusal}{also}")));
        }
        permissions::report_unknown(&info, &self.logs);

        {
            let mut shared = self.lock();
            shared.scheduler.register(&info);
            shared.files.installed(&info.id, installed.path);
            shared.revision += 1;
        }
        self.mark_all(now_ms);
        let replaced = running.or(match installed.replaced {
            Some(Replaced::Version(old)) => Some(old),
            _ => None,
        });
        Ok(Installation {
            id: info.id,
            replaced,
        })
    }

    /// Whether the file at `path` is still a component of plugin `plugin`
    /// (it may have been replaced since it was loaded).
    fn claims(&self, path: &Path, plugin: &str) -> bool {
        let Ok(engine) = self.engine() else {
            return false;
        };
        std::fs::read(path)
            .ok()
            .and_then(|bytes| WasmRuntime::inspect(engine, &bytes).ok())
            .is_some_and(|inspection| inspection.info.id == plugin)
    }

    /// Removes those of `files` that still hold plugin `plugin`; a file that
    /// is already gone counts as removed.
    ///
    /// # Errors
    ///
    /// `internal` for the first file that cannot be removed; the message names
    /// the files removed before it.
    fn remove_claimed_files(&self, files: &[PathBuf], plugin: &str) -> Result<(), ApiError> {
        let mut removed: Vec<String> = Vec::new();
        for path in files.iter().filter(|p| self.claims(p, plugin)) {
            match std::fs::remove_file(path) {
                Ok(()) => removed.push(file_name(path)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    let done = if removed.is_empty() {
                        String::new()
                    } else {
                        format!(" (already removed: {})", removed.join(", "))
                    };
                    return Err(ApiError::internal(format!(
                        "could not remove {}{done}: {e}",
                        path.display()
                    )));
                }
            }
        }
        Ok(())
    }

    /// Removes a WASM plugin: its file (and any other file that still claims
    /// the same id, which would bring it back at the next start), then the
    /// plugin itself, its proposals, its warnings, stats and occupancy and
    /// its log. A file that no longer holds the plugin (it was replaced since
    /// it was loaded) is left alone. What the plugin stored in the database
    /// (item fields, settings, dismissals) and the items of its types stay, so
    /// installing it again finds them. The proposals that were purged show up
    /// as `removed` in the next `plugins:update`. Everything is marked dirty.
    /// The caller must hold the store lock (see the module docs).
    ///
    /// # Errors
    ///
    /// `not_found` for an unknown plugin, `invalid` for a built-in one,
    /// `internal` if a file cannot be removed (nothing else has changed then;
    /// the message names the files that were already removed).
    pub fn uninstall(&self, _store: &mut Store, plugin: &str, now_ms: u64) -> Result<(), ApiError> {
        self.registry.info(plugin)?;
        if self.is_builtin(plugin) {
            return Err(ApiError::invalid(format!(
                "`{plugin}` is a built-in plugin and can't be uninstalled"
            )));
        }
        let files = self.lock().files.files_of(plugin, self.plugins_dir());
        self.remove_claimed_files(&files, plugin)?;
        self.registry.unregister(plugin)?;
        self.bump_epoch();
        {
            let mut shared = self.lock();
            shared.files.forget(plugin);
            shared.scheduler.unregister(plugin);
            shared.forget_output(plugin);
        }
        self.logs.clear(plugin);
        self.mark_all(now_ms);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use diurna_builtin::sleep::Sleep;
    use diurna_host::{HostError, LogBuffer, NativeRuntime};

    use super::*;
    use crate::api::ErrorCode;

    fn host_in(dir: &Path) -> PluginHost {
        PluginHost::configured(0, LogBuffer::default(), Some(dir.join("plugins"))).unwrap()
    }

    #[test]
    fn install_runtime_refuses_a_builtin_id_and_changes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let host = host_in(tmp.path());
        let store = Store::open_in_memory().unwrap();
        let before: Vec<String> = host.registry().list().into_iter().map(|s| s.id).collect();
        let version = host.registry().info("core-sleep").unwrap().version;

        // A component that claims the id of a built-in (junk bytes: the guard
        // comes before anything is written).
        let impostor = NativeRuntime::<Sleep>::with_log_buffer(host.logs()).unwrap();
        let err = host
            .install_runtime(&store, impostor, b"junk", 0)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(err.message.contains("built-in"), "{}", err.message);
        let after: Vec<String> = host.registry().list().into_iter().map(|s| s.id).collect();
        assert_eq!(after, before);
        assert_eq!(host.registry().info("core-sleep").unwrap().version, version);
        assert!(!tmp.path().join("plugins").exists(), "nothing was written");
        assert!(host.unloaded().is_empty());
    }

    #[test]
    fn the_registry_protects_the_builtins_even_without_the_hosts_guard() {
        let tmp = tempfile::tempdir().unwrap();
        let host = host_in(tmp.path());
        let impostor = NativeRuntime::<Sleep>::with_log_buffer(host.logs()).unwrap();
        assert_eq!(
            host.registry().replace(impostor),
            Err(HostError::Protected("core-sleep".into()))
        );
    }

    #[test]
    fn uninstall_refuses_a_builtin() {
        let tmp = tempfile::tempdir().unwrap();
        let host = host_in(tmp.path());
        let mut store = Store::open_in_memory().unwrap();
        let err = host.uninstall(&mut store, "core-sleep", 0).unwrap_err();
        assert_eq!(err.code, ErrorCode::Invalid);
        assert!(host.registry().info("core-sleep").is_ok());
    }
}
