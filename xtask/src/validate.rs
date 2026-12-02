//! `validate`: checks a component with the host's own load path.
//!
//! [`diurna_host::WasmRuntime::inspect`] does the work: it compiles the
//! component, checks its imports against the allowlist (versions included,
//! `diurna_sdk::is_allowed_import`) and its exports against the
//! `diurna:plugin` contract (`0.1.x` or `0.2.x`, whichever its `manifest`
//! export names; the summary reports it), instantiates it under the load limits
//! (DECISIONS D38), calls `describe` and runs `Info::validate`. Nothing here
//! re-implements a check, so validation cannot drift from loading.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context, Result};
use diurna_host::{plugin_files, Inspection, WasmEngine, WasmRuntime};

/// Validates the component in `bytes`.
///
/// # Errors
///
/// The host's [`diurna_host::WasmLoadError`], which names the failed check
/// (and the offending imports); it is the root of the returned error.
pub fn validate_bytes(bytes: &[u8]) -> Result<Inspection> {
    let engine = WasmEngine::new()?;
    Ok(WasmRuntime::inspect(&engine, bytes)?)
}

/// Validates the component stored at `path`.
///
/// # Errors
///
/// If the file cannot be read, or as [`validate_bytes`], with the path added.
pub fn validate_file(path: &Path) -> Result<Inspection> {
    let bytes = plugin_files::read_component(path)?;
    validate_bytes(&bytes).with_context(|| format!("{} is not a valid plugin", path.display()))
}

/// A readable summary of a valid plugin: id, name, version, what it provides
/// (item types, extensions, collections, commands), what it reads, its parse
/// keywords, and what it imports and exports.
pub fn describe(inspection: &Inspection) -> String {
    let info = &inspection.info;
    let mut out = String::new();
    let mut line = |label: &str, value: String| {
        // Writing to a String cannot fail.
        let _ = writeln!(out, "{label:<12}{value}");
    };
    line("id", info.id.clone());
    line("name", info.name.clone());
    line("version", info.version.clone());
    line(
        "contract",
        format!("diurna:plugin@{}", inspection.contract_version),
    );
    line(
        "hooks",
        hooks(&info.hooks.iter().map(|h| h.name()).collect::<Vec<_>>()),
    );
    line("item types", list(info.item_types.iter().map(|t| &t.id)));
    line("extensions", list(info.extensions.iter().map(|e| &e.id)));
    line("collections", list(info.collections.iter().map(|c| &c.id)));
    line("reads", list(info.reads.iter()));
    line("commands", list(info.commands.iter().map(|c| &c.id)));
    line("keywords", list(info.parse_keywords.iter()));
    line("settings", info.settings.len().to_string());
    line("permissions", list(info.permissions.iter()));
    line("imports", list(inspection.imports.iter()));
    line("exports", list(inspection.exports.iter()));
    out
}

/// The declared hooks by name, or `none`.
fn hooks(names: &[&str]) -> String {
    if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(", ")
    }
}

/// Comma-separated, or `none`.
fn list<'a>(items: impl Iterator<Item = &'a String>) -> String {
    let joined = items.map(String::as_str).collect::<Vec<_>>().join(", ");
    if joined.is_empty() {
        "none".to_owned()
    } else {
        joined
    }
}
