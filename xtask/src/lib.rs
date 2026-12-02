//! Developer tasks for Diurna, run as `cargo xtask <command>` (the alias is in
//! `.cargo/config.toml`):
//!
//! - [`build`]: `build-plugins` builds every crate under `plugins/` for
//!   `wasm32-wasip2` in the `plugin` profile.
//! - [`validate`]: `validate <wasm>` checks a component with the host's own
//!   load path (`WasmRuntime::inspect`), so it accepts exactly what the app
//!   would load.
//! - [`install`]: `install <wasm> [--dir <dir>]` validates, then copies the
//!   component into the plugins folder as `<plugin id>.wasm`.
//! - [`check`]: `check [--quick]` runs the whole local gate (build, tests,
//!   clippy, fmt, rustdoc, UI) and stops at the first failing step.
//! - [`app`]: `app`, `run` and `dev` build every plugin, install them into the
//!   plugins folder and build, start or hot-reload the app.
//!
//! Components are read with `diurna_host::plugin_files::read_component` (a
//! regular file of at most 64 MiB), the same function the app uses for the file
//! the user picks, and installs go through the host's
//! `plugin_files::install_bytes`; nothing about what a plugin file is lives in
//! this crate. The `wasm32-wasip2` target check is `diurna_wasm_build`'s.
//!
//! [`cli`] parses the command line; `main.rs` only dispatches and reports
//! errors. This is a binary-side tool, so errors are `anyhow::Error`; a
//! failed validation keeps the host's `WasmLoadError` as its root cause.

#![warn(missing_docs)]

pub mod app;
pub mod build;
pub mod check;
pub mod cli;
pub mod install;
pub mod validate;

/// An error and its causes on one line. Wasmtime spreads some messages (a bad
/// magic number) over many lines; one line reads better in a summary.
pub fn one_line(error: &anyhow::Error) -> String {
    diurna_host::plugin_files::one_line(&format!("{error:#}"))
}
