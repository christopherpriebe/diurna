//! WASM plugins as files: loading the plugins folder (after start, D97),
//! installing a component into it and uninstalling one.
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
//! ([`PluginHost::load_component`], [`PluginHost::prepare_uninstall`]); what
//! the locked steps need to know about a file already on disk they get from
//! the id of its contents, which the host remembers (D100), so they compile
//! nothing. [`PluginHost::install_runtime`] and
//! [`PluginHost::uninstall`] take the store (shared or exclusive) as a
//! reminder that the caller must hold the store lock (the commands pass the
//! locked store). The type cannot prove the lock is held; holding it is what
//! keeps a recompute from running against a plugin that is being swapped.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use diurna_host::plugin_files::{
    self, one_line, ContentId, Identity, InstallError, Replaced, Scan, SkipReason, SkippedFile,
};
use diurna_host::{permissions, PluginRuntime, WasmEngine, WasmRuntime};
use diurna_store::Store;

use super::PluginHost;
use crate::ApiError;

/// What the host knows about plugin files.
#[derive(Default)]
pub(super) struct Files {
    /// The file each WASM plugin was loaded or installed from, by plugin id.
    sources: HashMap<String, PathBuf>,
    /// Files in the plugins folder that did not load, in file-name order.
    skipped: Vec<SkippedFile>,
    /// What the host has found out a component is, by the id of its contents
    /// (D100). Filled when a file is loaded, installed or looked at before a
    /// replace or uninstall, so that deciding which files hold a plugin while
    /// the store is locked is a hash lookup and compiles nothing.
    known: HashMap<ContentId, Identity>,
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
        // Its files are gone or no longer its own, so what the host learned of
        // their contents would only grow (D100).
        self.known
            .retain(|_, identity| !matches!(identity, Identity::Plugin { id, .. } if id == plugin));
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

/// A plugins folder that was read and compiled but whose plugins are not
/// registered yet ([`PluginHost::scan_folder`], [`PluginHost::register_folder`]).
pub struct FolderScan {
    /// What was found, or the folder and why it could not be read.
    result: Result<Scan, (String, String)>,
    /// The files the running plugins came from when the scan began, so that
    /// [`PluginHost::register_folder`] can tell a plugin installed since from
    /// one that was already running.
    sources: HashMap<String, PathBuf>,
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

    /// Whether the plugins folder has been loaded: always true for a host
    /// without a folder. Until it is, the WASM plugins are not registered yet,
    /// so a command that would silently leave out their items or values
    /// should refuse (D97).
    pub fn folder_loaded(&self) -> bool {
        self.folder_loaded.load(Ordering::SeqCst)
    }

    /// Records that the plugins folder has been loaded
    /// ([`PluginHost::folder_loaded`]). `Db::load_plugins_folder` calls it
    /// when it ends, also when it panics.
    pub fn mark_folder_loaded(&self) {
        self.folder_loaded.store(true, Ordering::SeqCst);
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

    /// Reads and compiles every `*.wasm` of the plugins folder (without a
    /// folder the scan is empty), the slow half of loading it: no store lock
    /// is taken and the host mutex only for an instant (to note which files
    /// the running plugins came from), so call it from a plain thread while
    /// the app runs. [`PluginHost::register_folder`] is the other half.
    pub fn scan_folder(&self) -> FolderScan {
        // A copy of a small map, under the host mutex for an instant, before
        // the slow part.
        let sources = self.lock().files.sources.clone();
        let Some(dir) = self.plugins_dir() else {
            return FolderScan {
                result: Ok(Scan::default()),
                sources,
            };
        };
        let sink: Arc<dyn diurna_host::LogSink> = Arc::new(self.logs.clone());
        let result = self
            .engine()
            .map_err(|e| e.message)
            .and_then(|engine| {
                plugin_files::scan_folder(engine, dir, &sink)
                    .map_err(|e| format!("could not read the plugins folder: {e}"))
            })
            .map_err(|reason| (dir.display().to_string(), reason));
        FolderScan { result, sources }
    }

    /// Registers what a [`PluginHost::scan_folder`] found next to the
    /// built-ins and returns the ids it registered, in file-name order. Each
    /// plugin id's files are tried in turn (`<id>.wasm`, then by file name)
    /// until one is accepted, so a file that is refused (a built-in's id, item
    /// types that belong to another plugin) does not hide another that would
    /// load. Every file that is not loaded is kept for
    /// [`PluginHost::unloaded`] with its reason, replacing the list of an
    /// earlier scan.
    ///
    /// The plugins in `off` (the saved switched-off choice) are registered
    /// switched off, so they are never called. The caller must hold the store
    /// lock (see the module docs): that is what keeps a recompute from running
    /// while the plugins are being added. Everything is marked dirty, so the
    /// driver reports the new plugin list.
    pub fn register_folder(
        &self,
        _store: &Store,
        scan: FolderScan,
        off: &[String],
        now_ms: u64,
    ) -> Vec<String> {
        let FolderScan {
            result,
            sources: at_scan,
        } = scan;
        let scan = match result {
            Ok(scan) => scan,
            Err((dir, reason)) => {
                self.lock().files.skipped = vec![SkippedFile {
                    file: dir,
                    reason: SkipReason::Invalid(one_line(&reason)),
                }];
                self.mark_all(now_ms);
                return Vec::new();
            }
        };
        let found: Vec<(ContentId, Identity)> = scan
            .groups
            .iter()
            .flat_map(|group| &group.files)
            .map(|file| {
                let info = file.runtime.info();
                let identity = Identity::Plugin {
                    id: info.id.clone(),
                    version: info.version.clone(),
                };
                (file.content, identity)
            })
            .collect();
        let resolved = scan.resolve(|file| {
            let id = file.runtime.info().id.clone();
            if let Some(reason) = self.builtin_refusal(&id) {
                return Err(reason);
            }
            let enabled = !off.contains(&id);
            self.register_as(file.runtime, enabled, now_ms)
                .map_err(|e| e.to_string())
        });
        let mut shared = self.lock();
        shared.files.known.extend(found);
        let ids = resolved.loaded.iter().map(|p| p.id.clone()).collect();
        for plugin in resolved.loaded {
            shared.files.sources.insert(plugin.id, plugin.path);
        }
        // An install while the folder was being compiled may have registered a
        // plugin from a file the scan also saw: that file is the running
        // plugin's own, whatever the scan made of it, not one that failed to
        // load. (A plugin that was running when the scan began is not that
        // case: a second scan of its file reports it as already registered.)
        let running: Vec<String> = shared
            .files
            .sources
            .iter()
            .filter(|(id, path)| at_scan.get(*id) != Some(*path))
            .map(|(_, path)| file_name(path))
            .collect();
        shared.files.skipped = resolved
            .skipped
            .into_iter()
            .filter(|skipped| !running.contains(&skipped.file))
            .collect();
        drop(shared);
        // A folder with nothing to register still changes what Settings lists.
        self.mark_all(now_ms);
        ids
    }

    /// Compiles and validates the component in `bytes` (the part of an
    /// install that takes time and needs no lock), then looks at the file the
    /// plugin would replace ([`PluginHost::prepare_install`]).
    ///
    /// # Errors
    ///
    /// `invalid` if it is not a valid plugin.
    pub fn load_component(&self, bytes: &[u8]) -> Result<WasmRuntime, ApiError> {
        let engine = self.engine()?;
        let runtime =
            WasmRuntime::load(engine, bytes, Arc::new(self.logs.clone())).map_err(|e| {
                ApiError::invalid(format!("not a valid plugin: {}", one_line(&e.to_string())))
            })?;
        self.prepare_install(&runtime.info().id);
        Ok(runtime)
    }

    /// What the host knows the contents of a file to be, without compiling.
    fn known_identity(&self, bytes: &[u8]) -> Option<Identity> {
        self.lock().files.known.get(&ContentId::of(bytes)).cloned()
    }

    /// Makes sure the host knows what the file at `path` holds, compiling it
    /// if it has not seen those contents before. Slow: not for under the store
    /// lock. A file that cannot be read is skipped (the later step meets the
    /// same problem and reports it).
    fn learn(&self, path: &Path) {
        let Ok(bytes) = plugin_files::read_component(path) else {
            return;
        };
        let content = ContentId::of(&bytes);
        // Only a plugin is final. `describe` runs under a wall-clock deadline,
        // so on a busy machine a good component can fail as invalid; that
        // answer is not kept, the file is looked at again.
        if matches!(
            self.lock().files.known.get(&content),
            Some(Identity::Plugin { .. })
        ) {
            return;
        }
        let Ok(engine) = self.engine() else {
            return;
        };
        let identity = plugin_files::identity_of(engine, &bytes);
        self.lock().files.known.insert(content, identity);
    }

    /// The part of an install that needs no store lock and has not been done
    /// by loading: looks at the file `<id>.wasm` that installing plugin `id`
    /// would replace, so [`PluginHost::install_runtime`] can tell what it holds
    /// without compiling it (D100). [`PluginHost::load_component`] does this
    /// once it knows the id.
    pub fn prepare_install(&self, id: &str) {
        if let Some(dir) = self.plugins_dir() {
            self.learn(&plugin_files::component_path(dir, id));
        }
    }

    /// The part of an uninstall that needs no store lock: looks at the files
    /// that may hold `plugin`, so [`PluginHost::uninstall`] can tell which of
    /// them still do without compiling anything (D100). Only a file whose
    /// contents changed since the host last saw them costs a compile here. A
    /// file this has not looked at, and that changed, is left alone by the
    /// uninstall.
    pub fn prepare_uninstall(&self, plugin: &str) {
        let files = self.lock().files.files_of(plugin, self.plugins_dir());
        for path in files {
            self.learn(&path);
        }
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
    /// folder); `internal` if the folder cannot be written, or if the file it
    /// would replace changed after [`PluginHost::load_component`] looked at it
    /// (the message says to try again).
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
        let running = self.registry.info(&info.id).ok().map(|i| i.version);
        let reserved: Vec<&str> = self.builtin.iter().map(String::as_str).collect();
        // The file it replaces is identified from what the host knows of it,
        // not by compiling it: this runs under the store lock (D100).
        let installed = plugin_files::install_identified(dir, &reserved, &info, bytes, |old| {
            self.known_identity(old)
        })
        .map_err(|e| match e {
            InstallError::Io { .. } | InstallError::Changed { .. } => {
                ApiError::internal(e.to_string())
            }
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
            shared.files.known.insert(
                ContentId::of(bytes),
                Identity::Plugin {
                    id: info.id.clone(),
                    version: info.version.clone(),
                },
            );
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
    /// (it may have been replaced since it was loaded): its contents are
    /// recognised by their id, as loaded, installed or looked at by
    /// [`PluginHost::prepare_uninstall`]; contents the host has never seen are
    /// not claimed. Nothing is compiled, as this runs under the store lock
    /// (D100). It is read with the capped reader, as install and the folder
    /// scan read (D78), so a file that is not a regular file or is over the
    /// cap is not claimed.
    fn claims(&self, path: &Path, plugin: &str) -> bool {
        plugin_files::read_component(path)
            .ok()
            .and_then(|bytes| self.known_identity(&bytes))
            .is_some_and(|identity| matches!(identity, Identity::Plugin { id, .. } if id == plugin))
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
    use diurna_sdk::prelude::*;

    use super::*;
    use crate::ErrorCode;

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

    /// A plugin that does nothing, for a native install.
    struct Idle;

    impl Plugin for Idle {
        const HOOKS: &'static [Hook] = &[];

        fn describe() -> Info {
            Info::new("idle", "Idle", "1.0.0")
        }
    }

    #[test]
    fn uninstall_forgets_what_the_host_learned_of_the_plugins_files() {
        let tmp = tempfile::tempdir().unwrap();
        let host = host_in(tmp.path());
        let mut store = Store::open_in_memory().unwrap();
        let idle = NativeRuntime::<Idle>::with_log_buffer(host.logs()).unwrap();
        host.install_runtime(&store, idle, b"idle component", 0)
            .unwrap();
        assert_eq!(host.lock().files.known.len(), 1);

        host.uninstall(&mut store, "idle", 0).unwrap();

        assert!(host.lock().files.known.is_empty());
        assert!(host.lock().files.sources.is_empty());
    }
}
