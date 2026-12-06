//! The plugins folder: installing a component into it and loading what is in
//! it.
//!
//! Both the app and `cargo xtask install` use this module, so they apply the
//! same rules (DECISIONS D42, D43). The app adds what only a running host has
//! (registering, the scheduler, uninstalling); see `plugin_host::files` there.
//!
//! - A plugin is stored as `<plugin id>.wasm`; the id is restricted to
//!   `[A-Za-z0-9_-]` by manifest validation, so it is a safe file name.
//! - A component file is read through [`read_component`]: a regular file of at
//!   most [`MAX_COMPONENT_BYTES`]. [`WasmRuntime::load_file`] (and its twin
//!   `load_file_identified`), and so
//!   [`scan_folder`], applies the same cap.
//! - A component is validated with the host's own load path before anything is
//!   written, and the bytes that were validated are the bytes that are
//!   written, through a temporary file and a rename ([`install_validated`]).
//! - Installing replaces the file of the same plugin, or one that no longer
//!   validates; a file of that name that holds a different plugin is refused.
//! - Loading ([`scan_folder`]) loads every `*.wasm` in the folder and groups the
//!   valid ones by id; [`Scan::resolve`] offers each group's files to the app in
//!   order (`<id>.wasm` first, then by file name) until one is registered, so a
//!   file the app refuses ([`SkipReason::Refused`]) does not hide another that
//!   would load; the files after the registered one are
//!   [`SkipReason::Duplicate`]. A file that fails validation is reported as
//!   [`SkipReason::Invalid`] with the reason; nothing fails the scan as a whole.
//!
//! # Examples
//!
//! A folder that does not exist yet is an empty scan:
//!
//! ```
//! use std::sync::Arc;
//! use diurna_host::plugin_files::scan_folder;
//! use diurna_host::{LogBuffer, LogSink, WasmEngine};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let engine = WasmEngine::new()?;
//! let sink: Arc<dyn LogSink> = Arc::new(LogBuffer::default());
//! let scan = scan_folder(&engine, "no/such/plugins/folder".as_ref(), &sink)?;
//! assert!(scan.groups.is_empty() && scan.invalid.is_empty());
//! # Ok(())
//! # }
//! ```

use std::collections::BTreeMap;
use std::fmt;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use diurna_sdk::Info;
use thiserror::Error;

use crate::logs::LogSink;
use crate::{PluginRuntime, WasmEngine, WasmLoadError, WasmRuntime};

/// The extension of plugin components.
const EXTENSION: &str = "wasm";

/// What an install replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replaced {
    /// A valid install of this plugin, at this version.
    Version(String),
    /// A file that did not validate (so it was replaced as junk), with the
    /// reason on one line.
    Invalid(String),
}

/// The result of an install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// The plugin id; the file is `<id>.wasm`.
    pub id: String,
    /// The installed version.
    pub version: String,
    /// The file written.
    pub path: PathBuf,
    /// Set if a file of that name existed before.
    pub replaced: Option<Replaced>,
    /// The bytes of the file that was replaced, as validated, for
    /// [`undo_install`]; `None` if there was none or it was too big to read.
    previous: Option<Bytes>,
}

/// Bytes that show only their length when debug-printed.
#[derive(Clone, PartialEq, Eq)]
struct Bytes(Vec<u8>);

impl fmt::Debug for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} bytes", self.0.len())
    }
}

impl fmt::Display for Installed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.replaced {
            None => write!(f, "installed {} {}", self.id, self.version)?,
            Some(Replaced::Version(old)) => {
                write!(f, "replaced {} {old} -> {}", self.id, self.version)?;
            }
            Some(Replaced::Invalid(reason)) => write!(
                f,
                "replaced an invalid {}.wasm ({reason}) with {} {}",
                self.id, self.id, self.version
            )?,
        }
        write!(f, " ({})", self.path.display())
    }
}

/// Why an install did not happen. Nothing was written in any of these cases
/// (except possibly a partial write that was removed again).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InstallError {
    /// The component failed validation.
    #[error(transparent)]
    Invalid(#[from] WasmLoadError),
    /// `<id>.wasm` exists and holds another plugin.
    #[error(
        "{path} holds the plugin `{found}`, not `{id}`; remove it first if you mean to replace it"
    )]
    Occupied {
        /// The file in the way.
        path: String,
        /// The plugin it holds.
        found: String,
        /// The plugin being installed.
        id: String,
    },
    /// The plugin's id is reserved (a built-in plugin's).
    #[error("`{0}` is a built-in plugin and can't be replaced")]
    Reserved(String),
    /// `<id>.wasm` exists but is not a regular file (a folder, say).
    #[error("{0} is not a file; remove it first if you mean to replace it")]
    NotAFile(String),
    /// The file that would be replaced is not what the caller last saw (see
    /// [`install_identified`]); trying again helps.
    #[error("{path} changed while the plugin was being installed; try again")]
    Changed {
        /// The file that changed.
        path: String,
    },
    /// The folder or file could not be read or written.
    #[error("could not write {path}: {message}")]
    Io {
        /// The path that failed.
        path: String,
        /// The I/O error.
        message: String,
    },
}

/// The biggest component file [`read_component`] reads: 64 MiB, the same as a
/// running plugin's memory cap, so a component that large could not run
/// anyway.
pub const MAX_COMPONENT_BYTES: u64 = 64 * 1024 * 1024;

/// Why [`read_component`] did not return a file's bytes. The messages name the
/// path, so callers can show them as they are.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReadError {
    /// The path cannot be inspected (it does not exist, or may not be seen).
    #[error("cannot read {path}: {message}")]
    Inaccessible {
        /// The path as given.
        path: String,
        /// The I/O error.
        message: String,
    },
    /// The path is not a regular file (a folder, say).
    #[error("{0} is not a file")]
    NotAFile(String),
    /// The file is bigger than [`MAX_COMPONENT_BYTES`].
    #[error("{path} is bigger than {limit} bytes, too big for a plugin")]
    TooBig {
        /// The path as given.
        path: String,
        /// The cap that was exceeded, in bytes.
        limit: u64,
    },
    /// Opening or reading the file failed.
    #[error("cannot read {path}: {message}")]
    Io {
        /// The path as given.
        path: String,
        /// The I/O error.
        message: String,
    },
}

impl ReadError {
    /// Why the file was not read, without the path: for callers that name the
    /// path themselves ([`WasmLoadError::Read`]).
    /// For the I/O variants it is the I/O error; the others are phrased to
    /// follow "could not read `<path>`: ".
    #[must_use]
    pub fn reason(&self) -> String {
        match self {
            ReadError::Inaccessible { message, .. } | ReadError::Io { message, .. } => {
                message.clone()
            }
            ReadError::NotAFile(_) => "it is not a file".to_owned(),
            ReadError::TooBig { limit, .. } => {
                format!("it is bigger than {limit} bytes, too big for a plugin")
            }
        }
    }
}

/// Reads the component file at `path`: it must be a regular file of at most
/// [`MAX_COMPONENT_BYTES`]. A wrong file (a movie, say) is refused before it
/// is all in memory; the read itself is capped too, so a file that grows or
/// lies about its size cannot fill the memory.
///
/// The app and `cargo xtask` read components through this, so they accept the
/// same files.
///
/// # Errors
///
/// [`ReadError`]; [`ReadError::Io`] is a failure of the machine, the other
/// variants are about the file the caller named.
pub fn read_component(path: &Path) -> Result<Vec<u8>, ReadError> {
    read_capped(path, MAX_COMPONENT_BYTES)
}

/// [`read_component`] with the cap as a parameter, so it can be tested with
/// small files.
fn read_capped(path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
    use std::io::Read as _;

    let shown = || path.display().to_string();
    let meta = std::fs::metadata(path).map_err(|e| ReadError::Inaccessible {
        path: shown(),
        message: e.to_string(),
    })?;
    if !meta.is_file() {
        return Err(ReadError::NotAFile(shown()));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|e| ReadError::Io {
            path: shown(),
            message: e.to_string(),
        })?;
    if bytes.len() as u64 > limit {
        return Err(ReadError::TooBig {
            path: shown(),
            limit,
        });
    }
    Ok(bytes)
}

/// Validates the component in `bytes` ([`WasmRuntime::inspect`]) and installs
/// it into `dir`, as [`install_validated`]. `reserved` lists the ids a plugin
/// may not use (the built-ins').
///
/// # Errors
///
/// [`InstallError::Invalid`] before anything is written; otherwise as
/// [`install_validated`].
pub fn install_bytes(
    engine: &WasmEngine,
    dir: &Path,
    reserved: &[&str],
    bytes: &[u8],
) -> Result<Installed, InstallError> {
    let inspection = WasmRuntime::inspect(engine, bytes)?;
    install_validated(engine, dir, reserved, &inspection.info, bytes)
}

/// Writes `bytes`, a component that already validated as the plugin `info`,
/// to `<dir>/<id>.wasm`, creating `dir` if needed. The new file appears with
/// a rename, so a failure does not leave half a plugin behind.
///
/// An existing file of the same plugin, one that no longer validates, or one
/// over [`MAX_COMPONENT_BYTES`] is replaced and reported in
/// [`Installed::replaced`]. The existing file is read once, through the same
/// capped read as [`read_component`]; the bytes that were validated are the
/// ones [`undo_install`] puts back.
///
/// # Errors
///
/// [`InstallError::Reserved`] if `info.id` is in `reserved` (nothing is
/// written); [`InstallError::Occupied`] if the file holds another plugin;
/// [`InstallError::NotAFile`] if the name is taken by a folder or the like;
/// [`InstallError::Io`] if the existing file cannot be read or the folder
/// cannot be written.
pub fn install_validated(
    engine: &WasmEngine,
    dir: &Path,
    reserved: &[&str],
    info: &Info,
    bytes: &[u8],
) -> Result<Installed, InstallError> {
    install_identified(dir, reserved, info, bytes, |old| {
        Some(identity_of(engine, old))
    })
}

/// What a component file holds, as far as an install over it needs to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identity {
    /// A valid plugin, with its id and version.
    Plugin {
        /// The plugin id.
        id: String,
        /// Its version.
        version: String,
    },
    /// Not a valid plugin; the reason on one line.
    Invalid(String),
}

/// Finds out what the component in `bytes` is by inspecting it
/// ([`WasmRuntime::inspect`]), which compiles it: the slow way to get an
/// [`Identity`], for callers that may take their time.
pub fn identity_of(engine: &WasmEngine, bytes: &[u8]) -> Identity {
    match WasmRuntime::inspect(engine, bytes) {
        Ok(found) => Identity::Plugin {
            id: found.info.id,
            version: found.info.version,
        },
        Err(reason) => Identity::Invalid(one_line(&reason.to_string())),
    }
}

/// [`install_validated`] with the identity of an existing file taken from
/// `identify` instead of compiling it, so a caller that knows its contents
/// (see [`ContentId`]) can install without compiling anything. `identify` gets
/// the bytes of the file that is about to be replaced; `None` means "cannot
/// tell", and refuses the install with [`InstallError::Changed`] (the file changed
/// since the caller looked at it). It is not called if
/// the file is absent, too big or not a regular file.
///
/// # Errors
///
/// As [`install_validated`], plus that refusal.
pub fn install_identified(
    dir: &Path,
    reserved: &[&str],
    info: &Info,
    bytes: &[u8],
    identify: impl FnMut(&[u8]) -> Option<Identity>,
) -> Result<Installed, InstallError> {
    if reserved.contains(&info.id.as_str()) {
        return Err(InstallError::Reserved(info.id.clone()));
    }
    let path = component_path(dir, &info.id);
    let existing = replaced_by(identify, &path, &info.id, MAX_COMPONENT_BYTES)?;
    let (replaced, previous) = match existing {
        Some(Existing { replaced, bytes }) => (Some(replaced), bytes.map(Bytes)),
        None => (None, None),
    };
    write_atomically(&path, bytes).map_err(|e| InstallError::Io {
        path: path.display().to_string(),
        message: e.to_string(),
    })?;
    Ok(Installed {
        id: info.id.clone(),
        version: info.version.clone(),
        path,
        replaced,
        previous,
    })
}

/// A cheap stand-in for the contents of a file: its length and a 64-bit hash
/// of its bytes. The same bytes always give the same id within a process, so a
/// caller that inspected a component once can recognise it again by reading
/// the file, with no compiling. It is not cryptographic: it tells files apart
/// that were not made to collide (the user's own plugins folder), nothing more,
/// and its value is not stable across Rust releases, so it is never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContentId {
    /// The number of bytes.
    len: u64,
    /// The hash of the bytes.
    hash: u64,
}

impl ContentId {
    /// The id of `bytes`.
    pub fn of(bytes: &[u8]) -> Self {
        use std::hash::{DefaultHasher, Hash as _, Hasher as _};

        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        ContentId {
            len: bytes.len() as u64,
            hash: hasher.finish(),
        }
    }
}

/// The file plugin `id` is installed as in `dir`: `<dir>/<id>.wasm`.
pub fn component_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.{EXTENSION}"))
}

/// Takes back an install whose follow-up failed (the app could not register
/// the plugin after the file was written), so no plugin is left half
/// installed:
///
/// - a file that did not exist before is removed;
/// - a file that was replaced gets its previous bytes (the ones
///   [`install_validated`] validated) back through the same atomic write;
/// - a replaced file that was too big to read was junk and is gone, so the new
///   file is removed;
/// - if the replaced file was a valid plugin but its bytes are not available,
///   the file is left in place rather than deleted.
///
/// # Errors
///
/// If the file cannot be removed or restored.
pub fn undo_install(installed: &Installed) -> std::io::Result<()> {
    match (&installed.replaced, &installed.previous) {
        (Some(_), Some(Bytes(bytes))) => write_atomically(&installed.path, bytes),
        (Some(Replaced::Version(_)), None) => Ok(()),
        _ => match std::fs::remove_file(&installed.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// A file an install replaces: what it was and, if it could be read, its bytes.
#[derive(Debug, PartialEq, Eq)]
struct Existing {
    /// What the file was.
    replaced: Replaced,
    /// Its bytes as read, `None` if it was over the cap.
    bytes: Option<Vec<u8>>,
}

/// What an install to `path` would replace, with the bytes that were read:
/// nothing if the file is absent, the old version if it holds plugin `id`,
/// or the reason it is invalid. The existing file is read through the
/// [`read_component`] code with `limit` as the cap, and `identify` says what
/// its bytes are (`None` refuses the install, see [`install_identified`]). A
/// file over the cap counts as invalid (and has no bytes to give back); a file
/// that is not a regular file or cannot be read refuses the install.
fn replaced_by(
    mut identify: impl FnMut(&[u8]) -> Option<Identity>,
    path: &Path,
    id: &str,
    limit: u64,
) -> Result<Option<Existing>, InstallError> {
    // `ReadError` keeps only the I/O message, not its kind, so "absent" cannot
    // be told from other inaccessible paths after `read_capped`; ask first.
    if matches!(std::fs::metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return Ok(None);
    }
    let old = match read_capped(path, limit) {
        Ok(old) => old,
        Err(reason @ ReadError::TooBig { .. }) => {
            return Ok(Some(Existing {
                replaced: Replaced::Invalid(one_line(&reason.to_string())),
                bytes: None,
            }))
        }
        Err(ReadError::NotAFile(path)) => return Err(InstallError::NotAFile(path)),
        Err(ReadError::Inaccessible { path, message } | ReadError::Io { path, message }) => {
            return Err(InstallError::Io { path, message })
        }
    };
    let replaced = match identify(&old) {
        Some(Identity::Plugin { id: found, .. }) if found != id => {
            return Err(InstallError::Occupied {
                path: path.display().to_string(),
                found,
                id: id.to_owned(),
            })
        }
        Some(Identity::Plugin { version, .. }) => Replaced::Version(version),
        Some(Identity::Invalid(reason)) => Replaced::Invalid(reason),
        None => {
            return Err(InstallError::Changed {
                path: path.display().to_string(),
            })
        }
    };
    Ok(Some(Existing {
        replaced,
        bytes: Some(old),
    }))
}

/// Writes `bytes` to `path` through a temporary file in the same folder and a
/// rename, creating the folder if needed.
fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.flush()?;
    // On disk before it gets its name, so a crash cannot leave a name without contents.
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Text on one line (runs of whitespace become one space): wasmtime spreads
/// some messages over many lines, and the skip reasons shown in a list should
/// not.
///
/// # Examples
///
/// ```
/// use diurna_host::plugin_files::one_line;
///
/// assert_eq!(one_line("bad component:\n  no `info` export\n"), "bad component: no `info` export");
/// ```
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A component that loaded.
pub struct LoadedFile {
    /// The file name inside the folder (`sample.wasm`).
    pub file: String,
    /// The full path.
    pub path: PathBuf,
    /// The loaded plugin.
    pub runtime: WasmRuntime,
    /// The id of the file's contents, to recognise the file later without
    /// compiling it again.
    pub content: ContentId,
}

/// Why a file in the plugins folder was not loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    /// It failed validation or could not be read; the reason on one line.
    Invalid(String),
    /// It is a valid plugin, but the app refused to register it (its id is a
    /// built-in's, or its item types belong to another plugin). It keeps its
    /// id and the reason.
    Refused {
        /// The plugin id the file claims.
        id: String,
        /// Why it was refused.
        reason: String,
    },
    /// Another file provides the same plugin id and was loaded instead.
    Duplicate {
        /// The plugin id both files claim.
        id: String,
        /// The file name that was loaded.
        kept: String,
    },
}

/// A file in the plugins folder that was not loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedFile {
    /// The file name inside the folder.
    pub file: String,
    /// Why it was not loaded.
    pub reason: SkipReason,
}

/// Every valid file that claims one plugin id, in the order to try them:
/// `<id>.wasm` first if it is one of them, then by file name.
pub struct Candidates {
    /// The plugin id.
    pub id: String,
    /// The files, most preferred first.
    pub files: Vec<LoadedFile>,
}

/// A plugin that was registered from the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedPlugin {
    /// The plugin id.
    pub id: String,
    /// The file name inside the folder.
    pub file: String,
    /// The full path.
    pub path: PathBuf,
}

/// What [`scan_folder`] found, before the app has decided what to register.
#[derive(Default)]
pub struct Scan {
    /// The valid components by plugin id, groups in the file-name order of
    /// their preferred file.
    pub groups: Vec<Candidates>,
    /// Files that failed validation, in file-name order.
    pub invalid: Vec<SkippedFile>,
}

/// What [`Scan::resolve`] ended up with.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Resolved {
    /// The plugins that were registered.
    pub loaded: Vec<LoadedPlugin>,
    /// Every file that was not, in file-name order.
    pub skipped: Vec<SkippedFile>,
}

impl Scan {
    /// Decides what loads. For each plugin id the candidates are offered to
    /// `accept` in order until one is accepted, so a preferred file that the
    /// app refuses does not hide another file that would load. Refused
    /// candidates are skipped as [`SkipReason::Refused`] with the reason
    /// `accept` gave; the candidates after the accepted one are
    /// [`SkipReason::Duplicate`] of it. If none is accepted they are all
    /// refused.
    pub fn resolve(self, mut accept: impl FnMut(LoadedFile) -> Result<(), String>) -> Resolved {
        let mut out = Resolved {
            loaded: Vec::new(),
            skipped: self.invalid,
        };
        for Candidates { id, files } in self.groups {
            let mut kept: Option<String> = None;
            for file in files {
                let (name, path) = (file.file.clone(), file.path.clone());
                match &kept {
                    Some(kept) => out.skipped.push(SkippedFile {
                        file: name,
                        reason: SkipReason::Duplicate {
                            id: id.clone(),
                            kept: kept.clone(),
                        },
                    }),
                    None => match accept(file) {
                        Ok(()) => {
                            kept = Some(name.clone());
                            out.loaded.push(LoadedPlugin {
                                id: id.clone(),
                                file: name,
                                path,
                            });
                        }
                        Err(reason) => out.skipped.push(SkippedFile {
                            file: name,
                            reason: SkipReason::Refused {
                                id: id.clone(),
                                reason,
                            },
                        }),
                    },
                }
            }
        }
        out.loaded.sort_by(|a, b| a.file.cmp(&b.file));
        out.skipped.sort_by(|a, b| a.file.cmp(&b.file));
        out
    }
}

/// Loads every `*.wasm` in `dir` and groups the valid ones by plugin id (see
/// the module docs for the rules on duplicates and invalid files); the plugins
/// log to `sink`. Each file is read through [`WasmRuntime::load_file_identified`], so one
/// over [`MAX_COMPONENT_BYTES`] is reported as [`SkipReason::Invalid`]
/// without being read in full. A folder that does not exist yet is an empty scan. Hidden
/// files (names starting with a dot) and other extensions are ignored. The
/// caller registers the candidates with [`Scan::resolve`].
///
/// Like [`WasmRuntime::load`], call it from a plain or blocking thread.
///
/// # Errors
///
/// If the folder exists but cannot be read.
pub fn scan_folder(
    engine: &WasmEngine,
    dir: &Path,
    sink: &Arc<dyn LogSink>,
) -> std::io::Result<Scan> {
    let names = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_file())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('.') && has_extension(name))
            .collect::<std::collections::BTreeSet<_>>(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Scan::default()),
        Err(e) => return Err(e),
    };
    let mut scan = Scan::default();
    // The valid files by plugin id, in file-name order.
    let mut by_id: BTreeMap<String, Vec<LoadedFile>> = BTreeMap::new();
    for file in names {
        let path = dir.join(&file);
        let loaded = WasmRuntime::load_file_identified(engine, &path, Arc::clone(sink));
        match loaded {
            Ok((runtime, content)) => {
                by_id
                    .entry(runtime.info().id.clone())
                    .or_default()
                    .push(LoadedFile {
                        file,
                        path,
                        runtime,
                        content,
                    })
            }
            Err(e) => scan.invalid.push(SkippedFile {
                file,
                reason: SkipReason::Invalid(one_line(&e.to_string())),
            }),
        }
    }
    for (id, mut files) in by_id {
        let own_name = format!("{id}.{EXTENSION}");
        if let Some(own) = files.iter().position(|f| f.file == own_name) {
            let preferred = files.remove(own);
            files.insert(0, preferred);
        }
        scan.groups.push(Candidates { id, files });
    }
    scan.groups
        .sort_by(|a, b| a.files[0].file.cmp(&b.files[0].file));
    scan.invalid.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(scan)
}

/// Whether `name` ends in `.wasm`.
fn has_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext == EXTENSION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_files_engine_counts_every_compile_even_of_junk() {
        let engine = WasmEngine::new().unwrap();
        assert_eq!(engine.compilations(), 0);
        let _ = WasmRuntime::inspect(&engine, b"junk");
        assert_eq!(engine.compilations(), 1);
        let _ = WasmRuntime::load(&engine, b"junk", Arc::new(crate::LogBuffer::default()));
        assert_eq!(engine.clone().compilations(), 2, "clones share the count");
    }

    #[test]
    fn plugin_files_content_ids_tell_contents_apart() {
        assert_eq!(ContentId::of(b"abc"), ContentId::of(b"abc"));
        assert_ne!(ContentId::of(b"abc"), ContentId::of(b"abd"));
        assert_ne!(ContentId::of(b"abc"), ContentId::of(b"abcd"));
        assert_ne!(ContentId::of(b""), ContentId::of(b"\0"));
    }

    #[test]
    fn plugin_files_install_identified_takes_the_identity_from_the_caller() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let info = Info::new("sample", "Sample", "2.0.0");
        let path = component_path(dir, "sample");
        let mut asked = 0;
        let mut install = |old: Option<Identity>| {
            install_identified(dir, &[], &info, b"new", |_| {
                asked += 1;
                old.clone()
            })
        };

        // Nothing there: nobody is asked.
        install(None).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        // The same plugin: replaced, with the version the caller gave.
        let again = install(Some(Identity::Plugin {
            id: "sample".into(),
            version: "1.0.0".into(),
        }))
        .unwrap();
        assert_eq!(again.replaced, Some(Replaced::Version("1.0.0".into())));
        // Junk: replaced as invalid, with the caller's reason.
        let junk = install(Some(Identity::Invalid("not a component".into()))).unwrap();
        assert_eq!(
            junk.replaced,
            Some(Replaced::Invalid("not a component".into()))
        );
        // Another plugin: refused, and the file stays.
        std::fs::write(&path, b"theirs").unwrap();
        let err = install(Some(Identity::Plugin {
            id: "other".into(),
            version: "1.0.0".into(),
        }))
        .unwrap_err();
        assert!(matches!(err, InstallError::Occupied { ref found, .. } if found == "other"));
        // Not known: refused too, and the file stays.
        let err = install(None).unwrap_err();
        assert!(matches!(err, InstallError::Changed { .. }), "{err}");
        assert_eq!(std::fs::read(&path).unwrap(), b"theirs");
        assert_eq!(asked, 4, "only an existing file is identified");
    }

    #[test]
    fn plugin_files_replaced_file_is_read_with_the_cap() {
        let tmp = tempfile::tempdir().unwrap();
        let engine = WasmEngine::new().unwrap();
        let replaced = |path: &Path, limit| {
            replaced_by(|old| Some(identity_of(&engine, old)), path, "sample", limit)
        };

        // Absent: nothing replaced.
        assert_eq!(replaced(&tmp.path().join("sample.wasm"), 4), Ok(None));

        // Over the cap: replaced as invalid, with the reason, unread.
        let big = tmp.path().join("big.wasm");
        std::fs::write(&big, b"12345").unwrap();
        let Ok(Some(Existing {
            replaced: Replaced::Invalid(reason),
            bytes: None,
        })) = replaced(&big, 4)
        else {
            panic!("a file over the cap is invalid and not kept");
        };
        assert!(reason.contains("bigger than 4 bytes"), "{reason}");

        // Within the cap but not a component: invalid for its own reason, and
        // its bytes are kept for an undo.
        let Ok(Some(Existing {
            replaced: Replaced::Invalid(reason),
            bytes: Some(bytes),
        })) = replaced(&big, 5)
        else {
            panic!("junk is invalid");
        };
        assert!(!reason.contains("bigger than"), "{reason}");
        assert_eq!(bytes, b"12345");

        // Not a regular file: the install is refused, as invalid input.
        assert_eq!(
            replaced(tmp.path(), 4),
            Err(InstallError::NotAFile(tmp.path().display().to_string()))
        );
    }

    #[test]
    fn plugin_files_undo_install_restores_removes_or_leaves_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("p.wasm");
        let installed = |replaced, previous: Option<&[u8]>| Installed {
            id: "p".into(),
            version: "2".into(),
            path: path.clone(),
            replaced,
            previous: previous.map(|b| Bytes(b.to_vec())),
        };

        // Restored: the bytes that were there come back.
        std::fs::write(&path, b"new").unwrap();
        undo_install(&installed(
            Some(Replaced::Version("1".into())),
            Some(b"old"),
        ))
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"old");

        // A valid file whose bytes are unknown is left alone.
        undo_install(&installed(Some(Replaced::Version("1".into())), None)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"old");

        // Nothing was there before, or only unreadable junk: the new file goes.
        undo_install(&installed(Some(Replaced::Invalid("big".into())), None)).unwrap();
        assert!(!path.exists());
        std::fs::write(&path, b"new").unwrap();
        undo_install(&installed(None, None)).unwrap();
        assert!(!path.exists());
        undo_install(&installed(None, None)).unwrap();
    }

    #[test]
    fn plugin_files_read_error_reason_leaves_the_path_out() {
        let path = "/x/p.wasm".to_owned();
        let too_big = ReadError::TooBig {
            path: path.clone(),
            limit: 5,
        };
        assert_eq!(
            too_big.reason(),
            "it is bigger than 5 bytes, too big for a plugin"
        );
        assert_eq!(
            ReadError::NotAFile(path.clone()).reason(),
            "it is not a file"
        );
        let io = ReadError::Io {
            path: path.clone(),
            message: "boom".into(),
        };
        assert_eq!(io.reason(), "boom");
        let inaccessible = ReadError::Inaccessible {
            path,
            message: "gone".into(),
        };
        assert_eq!(inaccessible.reason(), "gone");
    }

    #[test]
    fn plugin_files_read_capped_reads_up_to_the_cap() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("a.wasm");
        std::fs::write(&file, b"12345").unwrap();
        assert_eq!(read_capped(&file, 5).unwrap(), b"12345");
        assert_eq!(
            read_capped(&file, 4),
            Err(ReadError::TooBig {
                path: file.display().to_string(),
                limit: 4
            })
        );
    }

    #[test]
    fn plugin_files_read_component_refuses_what_is_not_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(matches!(
            read_component(tmp.path()),
            Err(ReadError::NotAFile(_))
        ));
        assert!(matches!(
            read_component(&tmp.path().join("missing.wasm")),
            Err(ReadError::Inaccessible { .. })
        ));
    }

    #[test]
    fn plugin_files_only_wasm_files_count() {
        assert!(has_extension("a.wasm"));
        assert!(!has_extension("a.wasm.bak"));
        assert!(!has_extension("wasm"));
    }

    #[test]
    fn plugin_files_a_missing_folder_is_an_empty_scan() {
        let tmp = tempfile::tempdir().unwrap();
        let engine = WasmEngine::new().unwrap();
        let sink: Arc<dyn LogSink> = Arc::new(crate::LogBuffer::default());
        let scan = scan_folder(&engine, &tmp.path().join("nope"), &sink).unwrap();
        assert!(scan.groups.is_empty() && scan.invalid.is_empty());
    }

    #[test]
    fn plugin_files_an_unreadable_wasm_is_skipped_with_its_reason() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("junk.wasm"), b"nope").unwrap();
        std::fs::write(tmp.path().join(".hidden.wasm"), b"nope").unwrap();
        std::fs::write(tmp.path().join("notes.txt"), b"nope").unwrap();
        let engine = WasmEngine::new().unwrap();
        let sink: Arc<dyn LogSink> = Arc::new(crate::LogBuffer::default());
        let scan = scan_folder(&engine, tmp.path(), &sink).unwrap();
        assert!(scan.groups.is_empty());
        assert_eq!(scan.invalid.len(), 1);
        assert_eq!(scan.invalid[0].file, "junk.wasm");
        assert!(
            matches!(&scan.invalid[0].reason, SkipReason::Invalid(r) if r.contains("not a valid"))
        );
    }
}
