//! The plugin components the tests work on: the real plugins built through
//! xtask itself, and doctored copies of them.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

/// Where `cargo xtask build-plugins` leaves the plugins, built once per test
/// binary. `None` only if the target is missing and `DIURNA_SKIP_WASM=1`.
///
/// # Panics
///
/// If the build fails, or the target is missing without `DIURNA_SKIP_WASM=1`.
pub fn built() -> Option<&'static [PathBuf]> {
    static BUILT: OnceLock<Option<Vec<PathBuf>>> = OnceLock::new();
    BUILT
        .get_or_init(|| {
            if !diurna_wasm_build::target_available_for_tests() {
                return None;
            }
            match xtask::build::build_plugins() {
                Ok(paths) => Some(paths),
                Err(e) => panic!("build-plugins failed: {e:#}"),
            }
        })
        .as_deref()
}

/// The component the `plugin` profile built as `file` (e.g.
/// `diurna_sample_plugin.wasm`), or `None` when the wasm tests are skipped.
///
/// # Panics
///
/// If the build fails, or no plugin builds to `file`.
pub fn built_plugin(file: &str) -> Option<PathBuf> {
    let paths = built()?;
    let found = paths
        .iter()
        .find(|p| p.file_name().is_some_and(|n| n == file));
    Some(
        found
            .unwrap_or_else(|| panic!("no built plugin {file}"))
            .clone(),
    )
}

/// `wasm` with every occurrence of `from` replaced by `to` (same length).
///
/// # Panics
///
/// If the lengths differ or `from` does not occur.
pub fn patched(wasm: &Path, from: &str, to: &str) -> Vec<u8> {
    assert_eq!(from.len(), to.len());
    let mut bytes = std::fs::read(wasm).expect("read wasm");
    let (from, to) = (from.as_bytes(), to.as_bytes());
    let starts: Vec<usize> = bytes
        .windows(from.len())
        .enumerate()
        .filter(|(_, window)| *window == from)
        .map(|(start, _)| start)
        .collect();
    assert!(
        !starts.is_empty(),
        "`{}` should occur",
        String::from_utf8_lossy(from)
    );
    for start in starts {
        bytes[start..start + to.len()].copy_from_slice(to);
    }
    bytes
}

/// The sample plugin with its item type colour made invalid, so `describe`
/// returns a manifest that fails `Info::validate`.
pub fn sample_with_bad_manifest(sample: &Path) -> Vec<u8> {
    patched(sample, "#1c7ed6", "#1c7edz")
}

/// A component (from text) with an import plugins may not have.
pub fn filesystem_importer() -> Vec<u8> {
    wat::parse_str(r#"(component (import "wasi:filesystem/types@0.2.6" (instance)))"#)
        .expect("valid wat")
}

/// Runs the `xtask` binary with `args`.
pub fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        .output()
        .expect("xtask should run")
}

/// Lossy stdout of `output`.
pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Lossy stderr of `output`.
pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
