//! `check [--quick]`: the whole local gate in one command (DECISIONS D66: there
//! is no CI, everything runs here).
//!
//! The gate is a list of [`Step`]s built by [`steps`], plain data (a program,
//! its arguments and environment), so a test can read the list without running
//! anything. [`run`] runs them in order, prints a numbered heading for each, and
//! stops at the first failure with an error naming the step. Before the first
//! step it runs `cargo clean` if `target/` has grown over
//! [`CLEAN_THRESHOLD_BYTES`], and says so; the size is measured by walking the
//! folder ([`dir_size`]).
//!
//! `--quick` leaves out the all-features build and the UI steps (build, unit
//! tests and the browser flow tests).

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};

use crate::app::{ensure_ui_dependencies, run_step as run_command, NPM};
use crate::build::{plugin_crates, target_installed, workspace_root, TARGET};

/// A `target/` over this size is cleaned before the gate builds (25 GiB).
pub const CLEAN_THRESHOLD_BYTES: u64 = 25 * 1024 * 1024 * 1024;

/// One command of the gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// What the step does, e.g. `clippy (wasm32 plugins)`; named in the error
    /// when it fails.
    pub name: String,
    /// The program, found on the `PATH`; for cargo steps the `cargo` running
    /// xtask (`$CARGO`).
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// Environment variables set for this step only.
    pub env: Vec<(String, String)>,
    /// Whether the step uses the UI's `node_modules` (installed first if
    /// missing or out of date).
    pub ui: bool,
    /// Whether `--quick` leaves the step out.
    pub skipped_when_quick: bool,
}

/// The `cargo` that runs xtask (`$CARGO`), else the one on the `PATH`.
fn cargo_program() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())
}

impl Step {
    /// A step running `cargo` with `args`.
    fn cargo(name: &str, args: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            program: cargo_program(),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            env: Vec::new(),
            ui: false,
            skipped_when_quick: false,
        }
    }

    /// A step running the UI's npm `script`; it needs `node_modules` and is left
    /// out by `--quick`.
    fn npm(name: &str, script: &str) -> Self {
        Self {
            name: name.to_owned(),
            program: NPM.to_owned(),
            args: ["--prefix", "app/ui", "run", script]
                .map(str::to_owned)
                .to_vec(),
            env: Vec::new(),
            ui: true,
            skipped_when_quick: true,
        }
    }

    /// Marks the step as one `--quick` leaves out.
    fn only_in_full(mut self) -> Self {
        self.skipped_when_quick = true;
        self
    }

    /// Sets an environment variable for this step only.
    fn with_env(mut self, key: &str, value: &str) -> Self {
        self.env.push((key.to_owned(), value.to_owned()));
        self
    }

    /// The command as typed, for the heading.
    pub fn command_line(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The steps of the gate, in the order they run. `plugins` are the package
/// names of the crates under `plugins/` (see [`crate::build::plugin_crates`]),
/// which the wasm32 clippy covers. With `quick`, the all-features build and the
/// UI steps are left out.
///
/// # Examples
///
/// ```
/// use xtask::check::steps;
///
/// let plugins = vec!["diurna-sample-plugin".to_owned()];
/// let full = steps(&plugins, false);
/// let quick = steps(&plugins, true);
/// assert!(quick.len() < full.len());
/// assert!(quick.iter().all(|step| !step.ui));
/// ```
pub fn steps(plugins: &[String], quick: bool) -> Vec<Step> {
    // The SDK's guest bindings are always on for wasm32, so it is linted there too.
    let mut wasm_clippy = vec!["clippy", "--target", TARGET, "-p", "diurna-sdk"];
    for plugin in plugins {
        wasm_clippy.extend(["-p", plugin]);
    }
    wasm_clippy.extend(["--", "-D", "warnings"]);

    let all = vec![
        Step::cargo("formatting", &["fmt", "--check"]),
        Step::cargo("build", &["build", "--workspace"]),
        Step::cargo(
            "build (all features)",
            &["build", "--workspace", "--all-features"],
        )
        .only_in_full(),
        Step::cargo("tests", &["test", "--workspace"]),
        Step::cargo(
            "SDK guest tests",
            &["test", "-p", "diurna-sdk", "--features", "guest"],
        ),
        Step::cargo(
            "clippy",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        Step::cargo("clippy (wasm32 plugins)", &wasm_clippy),
        Step::cargo("rustdoc", &["doc", "--workspace", "--no-deps"])
            .with_env("RUSTDOCFLAGS", "-D warnings"),
        Step::npm("UI build", "build"),
        Step::npm("UI tests", "test"),
        Step::npm("UI flows (browser)", "e2e"),
    ];
    all.into_iter()
        .filter(|step| !(quick && step.skipped_when_quick))
        .collect()
}

/// Whether a `target/` of `bytes` is cleaned before the gate: only one strictly
/// over [`CLEAN_THRESHOLD_BYTES`].
pub fn needs_clean(bytes: u64) -> bool {
    bytes > CLEAN_THRESHOLD_BYTES
}

/// The size of the files under `path`, added up by walking the folder. Links
/// are not followed; a missing or unreadable folder counts as empty.
pub fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => dir_size(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

/// The time one step took.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timing {
    /// The step's name.
    pub name: String,
    /// How long it ran.
    pub elapsed: Duration,
}

/// Runs `cargo clean` when `target/` is over the threshold, and says so.
fn clean_oversized_target() -> Result<()> {
    let root = workspace_root();
    let size = dir_size(&root.join("target"));
    if !needs_clean(size) {
        return Ok(());
    }
    println!(
        "target/ is {:.1} GiB, over {} GiB: running `cargo clean` first",
        size as f64 / (1024.0 * 1024.0 * 1024.0),
        CLEAN_THRESHOLD_BYTES / (1024 * 1024 * 1024)
    );
    let mut command = Command::new(cargo_program());
    command.arg("clean").current_dir(&root);
    run_command("cleaning target/", command)
}

/// The command of a step, run from the workspace root.
fn command_of(step: &Step) -> Command {
    let mut command = Command::new(&step.program);
    command
        .args(&step.args)
        .envs(step.env.iter().map(|(k, v)| (k, v)))
        .current_dir(workspace_root());
    command
}

/// `cargo xtask check [--quick]`: cleans an oversized `target/`, then runs
/// [`steps`] in order and prints how long each took. Stops at the first failing
/// step.
///
/// # Errors
///
/// If the `wasm32-wasip2` target is missing, or a step fails; the error names
/// the step.
pub fn run(quick: bool) -> Result<Vec<Timing>> {
    if !target_installed() {
        bail!("the {TARGET} target is missing: run `rustup target add {TARGET}`");
    }
    let plugins: Vec<String> = plugin_crates()?.into_iter().map(|c| c.name).collect();
    let steps = steps(&plugins, quick);
    let started = Instant::now();
    clean_oversized_target()?;
    let mut timings = Vec::with_capacity(steps.len());
    let mut ui_ready = false;
    for (index, step) in steps.iter().enumerate() {
        println!(
            "\n[{}/{}] {}: {}",
            index + 1,
            steps.len(),
            step.name,
            step.command_line()
        );
        if step.ui && !ui_ready {
            ensure_ui_dependencies()?;
            ui_ready = true;
        }
        let step_started = Instant::now();
        run_command(&step.name, command_of(step))?;
        timings.push(Timing {
            name: step.name.clone(),
            elapsed: step_started.elapsed(),
        });
    }
    println!("\nAll {} steps passed:", timings.len());
    for timing in &timings {
        println!("  {:>8.1}s  {}", timing.elapsed.as_secs_f64(), timing.name);
    }
    println!("  {:>8.1}s  total", started.elapsed().as_secs_f64());
    Ok(timings)
}
