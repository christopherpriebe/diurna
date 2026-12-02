//! `build-plugins`: builds every crate under `plugins/` for `wasm32-wasip2`
//! in the `plugin` profile, so the files land in
//! `target/wasm32-wasip2/plugin/`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};
pub use diurna_wasm_build::{target_installed, PLUGIN_PROFILE, TARGET};

/// A crate under `plugins/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginCrate {
    /// The package name, e.g. `diurna-running-plugin`.
    pub name: String,
    /// Its `Cargo.toml`.
    pub manifest: PathBuf,
}

/// The workspace root (the folder above `xtask/`), where cargo is run so the
/// `.cargo/config.toml` and `target/` of the workspace apply.
pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// A cargo command (the one running this tool, if any) in the workspace root.
fn cargo() -> Command {
    let mut command = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    command.current_dir(workspace_root());
    command
}

/// The workspace members whose manifest sits under `plugins/`, found through
/// `cargo metadata`, sorted by name.
///
/// # Errors
///
/// If cargo cannot be run or its output is not understood.
pub fn plugin_crates() -> Result<Vec<PluginCrate>> {
    let output = cargo()
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .context("could not run `cargo metadata`")?;
    if !output.status.success() {
        bail!(
            "`cargo metadata` failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).context("unreadable `cargo metadata` output")?;
    let plugins_dir = workspace_root().join("plugins");
    let mut crates: Vec<PluginCrate> = metadata["packages"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|package| {
            let manifest = PathBuf::from(package["manifest_path"].as_str()?);
            let name = package["name"].as_str()?.to_owned();
            manifest
                .starts_with(&plugins_dir)
                .then_some(PluginCrate { name, manifest })
        })
        .collect();
    crates.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(crates)
}

/// Builds every plugin crate for `wasm32-wasip2` with `--locked` in the
/// [`PLUGIN_PROFILE`] (the workspace's `[profile.plugin]`: stripped, LTO, size
/// optimised), the profile every plugin build uses, and returns the `.wasm` files
/// it produced, sorted. Cargo's own progress goes to stderr.
///
/// # Errors
///
/// If the target is not installed (the message says how to add it), there is
/// no plugin crate, or the build fails.
pub fn build_plugins() -> Result<Vec<PathBuf>> {
    if !target_installed() {
        bail!("the {TARGET} target is missing: run `rustup target add {TARGET}`");
    }
    let crates = plugin_crates()?;
    if crates.is_empty() {
        bail!("no crates found under plugins/");
    }
    let messages = run_build(&crates)?;
    let mut wasm = artifacts(&messages, &crates);
    wasm.sort();
    wasm.dedup();
    if wasm.is_empty() {
        bail!("cargo built the plugins but reported no .wasm files; is each crate a cdylib?");
    }
    Ok(wasm)
}

/// Runs `cargo build` for `crates` and returns its JSON messages, one per
/// line; compiler diagnostics are shown on stderr as they arrive.
fn run_build(crates: &[PluginCrate]) -> Result<String> {
    let mut command = cargo();
    command.args([
        "build",
        "--locked",
        "--profile",
        PLUGIN_PROFILE,
        "--target",
        TARGET,
        "--message-format",
        "json-diagnostic-rendered-ansi",
    ]);
    for plugin in crates {
        command.args(["--package", &plugin.name]);
    }
    let mut child = command
        // The outer run's flags (e.g. coverage instrumentation) do not apply
        // to the wasm build.
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .context("could not run `cargo build`")?;
    let stdout = child.stdout.take().context("no cargo output")?;
    // The JSON messages carry both the artifacts and the compiler's
    // diagnostics; show the diagnostics as they arrive.
    let mut messages = String::new();
    for line in BufReader::new(stdout).lines() {
        let line = line.context("could not read the cargo output")?;
        if let Some(rendered) = rendered_diagnostic(&line) {
            eprint!("{rendered}");
        }
        messages.push_str(&line);
        messages.push('\n');
    }
    let status = child.wait().context("could not wait for `cargo build`")?;
    if !status.success() {
        bail!("building the plugins failed (see the compiler output above)");
    }
    Ok(messages)
}

/// The compiler's rendered text of a `compiler-message` line of cargo's JSON
/// output, if it is one.
fn rendered_diagnostic(line: &str) -> Option<String> {
    let message: serde_json::Value = serde_json::from_str(line).ok()?;
    if message["reason"] != "compiler-message" {
        return None;
    }
    message["message"]["rendered"].as_str().map(str::to_owned)
}

/// The `.wasm` files of the plugin crates among cargo's JSON messages.
fn artifacts(messages: &str, crates: &[PluginCrate]) -> Vec<PathBuf> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-artifact")
        .filter(|message| {
            message["manifest_path"]
                .as_str()
                .is_some_and(|path| crates.iter().any(|c| c.manifest == Path::new(path)))
        })
        .filter_map(|message| message["filenames"].as_array().cloned())
        .flatten()
        .filter_map(|file| file.as_str().map(PathBuf::from))
        .filter(|file| file.extension().is_some_and(|e| e == "wasm"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xtask_build_extracts_the_rendered_compiler_messages() {
        let message = r#"{"reason":"compiler-message","message":{"rendered":"error: boom\n"}}"#;
        assert_eq!(
            rendered_diagnostic(message).as_deref(),
            Some("error: boom\n")
        );
        for other in [
            r#"{"reason":"compiler-artifact","filenames":[]}"#,
            r#"{"reason":"compiler-message","message":{}}"#,
            "not json",
        ] {
            assert_eq!(rendered_diagnostic(other), None, "{other}");
        }
    }

    #[test]
    fn xtask_build_artifacts_keeps_only_the_wasm_of_plugin_crates() {
        let crates = [PluginCrate {
            name: "p".into(),
            manifest: "/w/plugins/p/Cargo.toml".into(),
        }];
        let messages = r#"
{"reason":"compiler-artifact","manifest_path":"/w/plugins/p/Cargo.toml","filenames":["/w/target/x/p.wasm","/w/target/x/p.d"]}
{"reason":"compiler-artifact","manifest_path":"/w/crates/sdk/Cargo.toml","filenames":["/w/target/x/sdk.wasm"]}
{"reason":"build-finished","success":true}
not json
"#;
        assert_eq!(
            artifacts(messages, &crates),
            vec![PathBuf::from("/w/target/x/p.wasm")]
        );
    }
}
