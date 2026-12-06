//! Building plugin crates as WASM components, in one place.
//!
//! Two kinds of callers need this:
//!
//! - `cargo xtask build-plugins` only asks whether the [`TARGET`] is installed
//!   ([`target_installed`]) and runs its own, workspace-wide build.
//! - Tests that run a plugin as a component (`diurna-host`, `diurna-api`, the app, the
//!   plugins' own `tests/component.rs`) build one plugin crate on demand with
//!   [`build_plugin`] (or [`build_plugin_cached`], once per test binary), so they
//!   all build it the same way and skip the same way when the target is missing. [`assert_plugin_world`] checks the shape of
//!   what was built.
//!
//! [`build_plugin`] is test support: it panics instead of returning errors,
//! because a failed build is a failed test. It is a dev-dependency everywhere
//! but in `xtask`.
//!
//! # Skipping
//!
//! A machine without the `wasm32-wasip2` target (`rustup target add
//! wasm32-wasip2`) fails those tests with that hint, unless
//! `DIURNA_SKIP_WASM=1` is set, in which case [`build_plugin`] returns `None`
//! and the test returns early.

#![warn(missing_docs)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};

use wit_parser::decoding::{decode, DecodedWasm};
use wit_parser::{Resolve, WorldItem, WorldKey};

/// The target plugins are built for.
pub const TARGET: &str = "wasm32-wasip2";

/// The cargo profile every plugin is built with (`[profile.plugin]` in the
/// workspace `Cargo.toml`: release, stripped, LTO, `opt-level = "s"`), by
/// [`build_plugin`] and by `cargo xtask build-plugins`, so the components the
/// tests run are the ones that get installed.
pub const PLUGIN_PROFILE: &str = "plugin";

/// Whether the [`TARGET`] standard library is installed, asked of `rustc`.
pub fn target_installed() -> bool {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    Command::new(rustc)
        .args(["--print", "target-libdir", "--target", TARGET])
        .output()
        .ok()
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .is_some_and(|dir| dir.is_dir())
}

/// Whether tests that need the target may be skipped
/// (`DIURNA_SKIP_WASM=1`).
fn skipping_allowed() -> bool {
    std::env::var("DIURNA_SKIP_WASM").is_ok_and(|v| v == "1")
}

/// Whether a test that needs the [`TARGET`] can run. If the target is missing
/// this is `false` when `DIURNA_SKIP_WASM=1` (the test should return early)
/// and a panic otherwise.
///
/// # Panics
///
/// If the target is missing and `DIURNA_SKIP_WASM` is not `1`; the message says
/// how to install it.
pub fn target_available_for_tests() -> bool {
    if target_installed() {
        return true;
    }
    assert!(
        skipping_allowed(),
        "the {TARGET} target is missing: run `rustup target add {TARGET}` \
         (or set DIURNA_SKIP_WASM=1 to skip this test)"
    );
    eprintln!("skipped: DIURNA_SKIP_WASM=1");
    false
}

/// Builds the plugin crate `plugins/<plugin_dir>` of this workspace for the
/// [`TARGET`] and returns the bytes of the component `artifact` (a file name
/// such as `diurna_sample_plugin.wasm`), or `None` if the target is missing and
/// `DIURNA_SKIP_WASM=1`.
///
/// Cargo is run with `--locked` in the [`PLUGIN_PROFILE`], and without the
/// outer run's `RUSTFLAGS` (for instance coverage instrumentation, which does
/// not apply to a wasm build).
///
/// # Panics
///
/// If the target is missing and `DIURNA_SKIP_WASM` is not `1`, the build
/// fails, cargo reports no such artifact, or the artifact cannot be read.
pub fn build_plugin(plugin_dir: &str, artifact: &str) -> Option<Vec<u8>> {
    if !target_available_for_tests() {
        return None;
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins")
        .join(plugin_dir)
        .join("Cargo.toml");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .args(["build", "--locked", "--profile", PLUGIN_PROFILE])
        .args(["--target", TARGET])
        .args(["--message-format", "json"])
        .arg("--manifest-path")
        .arg(&manifest)
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .output()
        .unwrap_or_else(|e| panic!("cargo should run: {e}"));
    assert!(
        out.status.success(),
        "wasm build failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let wasm = artifact_path(&String::from_utf8_lossy(&out.stdout), artifact)
        .unwrap_or_else(|| panic!("cargo should report the artifact {artifact}"));
    Some(std::fs::read(&wasm).unwrap_or_else(|e| panic!("read {}: {e}", wasm.display())))
}

/// [`build_plugin`], run once per plugin and test binary: later calls return
/// the bytes of the first. Test files that run one component in many tests use
/// this instead of each keeping a `OnceLock` of their own.
///
/// # Panics
///
/// As [`build_plugin`].
pub fn build_plugin_cached(plugin_dir: &str, artifact: &str) -> Option<&'static [u8]> {
    type Cache = Mutex<HashMap<(String, String), Option<&'static [u8]>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let key = (plugin_dir.to_owned(), artifact.to_owned());
    // Held across the build so two tests asking for the same plugin never
    // run cargo twice; a panicking build only poisons a test-only cache.
    let mut cache = CACHE
        .get_or_init(Cache::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *cache.entry(key).or_insert_with(|| {
        build_plugin(plugin_dir, artifact).map(|bytes| &*Box::leak(bytes.into_boxed_slice()))
    })
}

/// The path of the file called `artifact` among the `compiler-artifact`
/// messages of cargo's JSON output.
fn artifact_path(messages: &str, artifact: &str) -> Option<PathBuf> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-artifact")
        .filter_map(|message| message["filenames"].as_array().cloned())
        .flatten()
        .filter_map(|file| file.as_str().map(PathBuf::from))
        .find(|file| file.file_name().is_some_and(|name| name == artifact))
}

/// One name per import or export of a world, for the allowlist check.
///
/// Named interfaces give `ns:pkg/iface@version`. Anything else (a bare
/// function or type, an unnamed interface) gets a `<...>` placeholder that
/// `is_allowed_import` rejects, so it can never slip through unnoticed.
fn item_names<'a>(
    resolve: &Resolve,
    items: impl Iterator<Item = (&'a WorldKey, &'a WorldItem)>,
) -> Vec<String> {
    items
        .map(|(key, item)| match item {
            WorldItem::Interface { id, .. } => resolve
                .id_of(*id)
                .unwrap_or_else(|| "<unnamed interface>".to_owned()),
            WorldItem::Function(f) => format!("<function {}>", f.name),
            WorldItem::Type { .. } => match key {
                WorldKey::Name(name) => format!("<type {name}>"),
                WorldKey::Interface(_) => "<type>".to_owned(),
            },
        })
        .collect()
}

/// The interfaces a component built by the SDK exports at contract 0.2: the
/// manifest, and the seven optional interfaces (the SDK's guest adapter
/// exports the whole `plugin` world, see `docs/designs/wit-0.2-design.md`).
fn exports_v0_2() -> Vec<&'static str> {
    std::iter::once("manifest")
        .chain(diurna_sdk::Hook::ALL.iter().map(|h| h.interface()))
        .collect()
}

/// Checks that `component` (the bytes of a built plugin) is a component of the
/// `diurna:plugin@0.2.0` `plugin` world: it exports the manifest and the
/// hook interfaces at `0.2.0`, imports the host interface, and every import is
/// on the SDK's allowlist ([`diurna_sdk::is_allowed_import`], DECISIONS D36).
///
/// This looks at the component's type with `wit-parser`, without running it;
/// the host's own load path (`WasmRuntime::inspect`) is the authority on what
/// loads.
///
/// # Panics
///
/// If any of that does not hold.
pub fn assert_plugin_world(component: &[u8]) {
    assert_world(component, "0.2.0", &exports_v0_2());
}

fn assert_world(component: &[u8], version: &str, exports_wanted: &[&str]) {
    let DecodedWasm::Component(resolve, world) = decode(component).expect("a valid component")
    else {
        panic!("the build output is not a component");
    };
    let world = &resolve.worlds[world];

    let exports = item_names(&resolve, world.exports.iter());
    for want in exports_wanted {
        let id = format!("diurna:plugin/{want}@{version}");
        assert!(exports.contains(&id), "missing export {id} in {exports:?}");
    }
    let stray: Vec<_> = exports
        .iter()
        .filter(|name| {
            !exports_wanted
                .iter()
                .any(|w| **name == format!("diurna:plugin/{w}@{version}"))
        })
        .collect();
    assert!(
        stray.is_empty(),
        "exports of another contract version: {stray:?}"
    );

    let imports = item_names(&resolve, world.imports.iter());
    let host = format!("diurna:plugin/host@{version}");
    assert!(imports.contains(&host), "missing {host} in {imports:?}");
    let denied: Vec<_> = imports
        .iter()
        .filter(|name| !diurna_sdk::is_allowed_import(name))
        .collect();
    assert!(
        denied.is_empty(),
        "imports outside the allowlist: {denied:?} (all imports: {imports:?})"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_build_finds_the_named_artifact_in_cargo_messages() {
        let messages = r#"
{"reason":"compiler-artifact","filenames":["/t/a.d","/t/a.wasm"]}
{"reason":"compiler-message","filenames":["/t/b.wasm"]}
not json
{"reason":"build-finished","success":true}
"#;
        assert_eq!(
            artifact_path(messages, "a.wasm"),
            Some(PathBuf::from("/t/a.wasm"))
        );
        assert_eq!(artifact_path(messages, "b.wasm"), None);
    }
}
