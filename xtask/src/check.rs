//! `check [--quick]`: the whole local gate in one command (DECISIONS D66: there
//! is no CI, everything runs here).
//!
//! The gate is a list of [`Step`]s built by [`steps`], plain data (a program,
//! its arguments and environment), so a test can read the list without running
//! anything. [`run`] runs them in order, prints a numbered heading for each, and
//! stops at the first failure with an error naming the step. Before the first
//! step it empties `target/` (as `cargo clean` does, but keeping the folder,
//! which may be a mount point), and says why, when either
//!
//! - `target/` has grown over [`CLEAN_THRESHOLD_BYTES`] (measured by walking
//!   the folder, [`dir_size`]), or
//! - the disk holding it has under [`MIN_FREE_BYTES`] free ([`free_space`], read
//!   from `df`) and `target/` is big enough, [`MIN_CLEANABLE_BYTES`], for a
//!   clean to help.
//!
//! [`clean_reason`] decides. Free space that cannot be read counts as plenty.
//!
//! `--quick` leaves out the all-features build and the UI steps (build, unit
//! tests and the browser flow tests).

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use crate::app::{ensure_ui_dependencies, run_step as run_command, NPM};
use crate::build::{plugin_crates, target_installed, workspace_root, TARGET};

/// One GiB in bytes.
const GIB: u64 = 1024 * 1024 * 1024;

/// A `target/` over this size is cleaned before the gate builds (25 GiB).
pub const CLEAN_THRESHOLD_BYTES: u64 = 25 * GIB;

/// With less than this free (4 GiB) on the disk holding `target/`, the gate
/// cleans first. It is low on purpose: a gate run refills `target/` to about its
/// old size, so a higher floor would make every run a cold build; this is the
/// point where there is too little room even for an incremental build.
pub const MIN_FREE_BYTES: u64 = 4 * GIB;

/// A `target/` smaller than this (1 GiB) is never cleaned for low disk space:
/// cleaning it would free too little to be worth the rebuild.
pub const MIN_CLEANABLE_BYTES: u64 = GIB;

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

/// Why the gate cleans `target/` before building.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanReason {
    /// `target/` is over [`CLEAN_THRESHOLD_BYTES`].
    Oversized,
    /// The disk has under [`MIN_FREE_BYTES`] free and `target/` is at least
    /// [`MIN_CLEANABLE_BYTES`].
    LowDiskSpace {
        /// The free bytes on the disk.
        free: u64,
    },
}

/// Whether, and why, a `target/` of `target_bytes` is cleaned before the gate,
/// given `free_bytes` free on its disk (`None` when unknown).
///
/// [`CleanReason::Oversized`] when `target_bytes` is strictly over
/// [`CLEAN_THRESHOLD_BYTES`] (it takes precedence); else
/// [`CleanReason::LowDiskSpace`] (carrying the free bytes) when `free_bytes` is known, under
/// [`MIN_FREE_BYTES`], and `target_bytes` is at least [`MIN_CLEANABLE_BYTES`];
/// else `None`.
///
/// # Examples
///
/// ```
/// use xtask::check::{clean_reason, CleanReason, MIN_FREE_BYTES};
///
/// let gib = 1024 * 1024 * 1024;
/// assert_eq!(clean_reason(5 * gib, None), None);
/// assert_eq!(
///     clean_reason(5 * gib, Some(MIN_FREE_BYTES - 1)),
///     Some(CleanReason::LowDiskSpace {
///         free: MIN_FREE_BYTES - 1
///     })
/// );
/// ```
pub fn clean_reason(target_bytes: u64, free_bytes: Option<u64>) -> Option<CleanReason> {
    if target_bytes > CLEAN_THRESHOLD_BYTES {
        Some(CleanReason::Oversized)
    } else if target_bytes >= MIN_CLEANABLE_BYTES {
        free_bytes
            .filter(|&free| free < MIN_FREE_BYTES)
            .map(|free| CleanReason::LowDiskSpace { free })
    } else {
        None
    }
}

/// The available bytes in the output of `df -Pk`: the Available column of the
/// first data line (the header line is skipped), in KiB, times 1024.
///
/// The filesystem name and the mount point may contain spaces, so columns are
/// not counted from either end: the Capacity column is the first `NN%` token
/// after the filesystem name, and Available is the token just before it. To
/// tell it from a percent-like token in the name, the three tokens before it
/// (size, used, available) must all be numbers. A negative Available, which
/// `df` prints past the reserved blocks, is 0 free bytes. `None` when the output
/// is empty, has no data line or no such column, or the value overflows.
///
/// # Examples
///
/// ```
/// use xtask::check::parse_df_available;
///
/// let out = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
///            /dev/sda1 1000 400 600 40% /\n";
/// assert_eq!(parse_df_available(out), Some(600 * 1024));
/// assert_eq!(parse_df_available(""), None);
/// ```
pub fn parse_df_available(output: &str) -> Option<u64> {
    let line = output.lines().nth(1)?;
    let tokens: Vec<&str> = line.split_whitespace().collect();
    // The name takes at least the first token, so Capacity is at index 4 or later.
    let capacity = (4..tokens.len()).find(|&i| {
        is_percentage(tokens[i])
            && is_count(tokens[i - 3])
            && is_count(tokens[i - 2])
            && (is_count(tokens[i - 1]) || is_negative_count(tokens[i - 1]))
    })?;
    let available = tokens[capacity - 1];
    if is_negative_count(available) {
        return Some(0);
    }
    available.parse::<u64>().ok()?.checked_mul(1024)
}

/// Whether `token` is only digits.
fn is_count(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `token` is a `-` and digits, like `-1234`.
fn is_negative_count(token: &str) -> bool {
    token.strip_prefix('-').is_some_and(is_count)
}

/// Whether `token` is digits followed by `%`, like `42%`.
fn is_percentage(token: &str) -> bool {
    token.strip_suffix('%').is_some_and(is_count)
}

/// The free bytes on the disk holding `path`, from `df -Pk`. `None` when `df`
/// cannot be run, fails (for example on a missing path) or prints something
/// unreadable; never an error, so the gate does not depend on it.
#[cfg(unix)]
pub fn free_space(path: &Path) -> Option<u64> {
    let output = Command::new("df").arg("-Pk").arg(path).output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_df_available(&String::from_utf8_lossy(&output.stdout))
}

/// The free bytes on the disk holding `path`: not known off unix, so `None`.
#[cfg(not(unix))]
pub fn free_space(_path: &Path) -> Option<u64> {
    None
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

/// Bytes as GiB, for messages.
fn gib(bytes: u64) -> f64 {
    bytes as f64 / GIB as f64
}

/// The line printed before cleaning `target/` (of `target_bytes`) for `reason`.
fn clean_message(reason: CleanReason, target_bytes: u64) -> String {
    match reason {
        CleanReason::Oversized => format!(
            "target/ is {:.1} GiB, over {} GiB: emptying it first, as `cargo clean` would",
            gib(target_bytes),
            CLEAN_THRESHOLD_BYTES / GIB
        ),
        CleanReason::LowDiskSpace { free } => format!(
            "only {:.1} GiB free on the disk, under {} GiB; target/ is {:.1} GiB: \
             emptying it first, as `cargo clean` would",
            gib(free),
            MIN_FREE_BYTES / GIB,
            gib(target_bytes)
        ),
    }
}

/// The warning to print when, after cleaning, `free_after` bytes are free: only
/// when that is known and still under [`MIN_FREE_BYTES`].
fn still_short_warning(free_after: Option<u64>) -> Option<String> {
    free_after
        .filter(|&free| free < MIN_FREE_BYTES)
        .map(|free| {
            format!(
                "warning: still only {:.1} GiB free after cleaning, under {} GiB; \
             the gate may run out of disk",
                gib(free),
                MIN_FREE_BYTES / GIB
            )
        })
}

/// Removes everything inside `dir` and keeps `dir` itself; a missing `dir` is
/// already empty. This is what `cargo clean` does to `target/`, except that
/// `cargo clean` removes the folder too, which fails when `target/` is a mount
/// point, as the Docker gate's volume is (D83).
///
/// # Errors
///
/// The first entry that cannot be removed.
pub fn empty_dir(dir: &Path) -> std::io::Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Empties `target/` ([`empty_dir`], as `cargo clean` would) when [`clean_reason`] says to, and says why. After a
/// clean, warns if the disk is still short of [`MIN_FREE_BYTES`], and carries on.
fn clean_target_if_needed() -> Result<()> {
    let root = workspace_root();
    let size = dir_size(&root.join("target"));
    // The workspace root, not target/, which may not exist yet.
    let Some(reason) = clean_reason(size, free_space(&root)) else {
        return Ok(());
    };
    println!("{}", clean_message(reason, size));
    let target = root.join("target");
    empty_dir(&target).with_context(|| {
        format!(
            "step \"cleaning target/\" failed: cannot empty {}",
            target.display()
        )
    })?;
    if let Some(warning) = still_short_warning(free_space(&root)) {
        println!("{warning}");
    }
    Ok(())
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

/// `cargo xtask check [--quick]`: cleans `target/` if it is over
/// [`CLEAN_THRESHOLD_BYTES`], or if the disk has under [`MIN_FREE_BYTES`] free
/// and `target/` is at least [`MIN_CLEANABLE_BYTES`] (see [`clean_reason`]);
/// then runs [`steps`] in order and prints how long each took. Stops at the
/// first failing step.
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
    clean_target_if_needed()?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_dir_removes_files_and_folders_and_keeps_the_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("target");
        std::fs::create_dir_all(dir.join("debug/deps")).unwrap();
        std::fs::write(dir.join("debug/deps/x.rlib"), b"x").unwrap();
        std::fs::write(dir.join(".rustc_info.json"), b"{}").unwrap();

        empty_dir(&dir).unwrap();

        assert!(
            dir.is_dir(),
            "the folder itself stays (it may be a mount point)"
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn empty_dir_of_a_missing_folder_is_fine() {
        let tmp = tempfile::tempdir().unwrap();
        empty_dir(&tmp.path().join("nothing")).unwrap();
    }

    #[test]
    fn the_oversized_message_names_the_size_and_the_threshold() {
        let message = clean_message(CleanReason::Oversized, 26 * GIB + GIB / 2);
        assert!(message.contains("26.5 GiB"), "{message}");
        assert!(message.contains("over 25 GiB"), "{message}");
        assert!(message.contains("cargo clean"), "{message}");
    }

    #[test]
    fn the_low_space_message_names_the_free_space_and_the_floor() {
        let reason = CleanReason::LowDiskSpace {
            free: 3 * GIB + GIB / 2,
        };
        let message = clean_message(reason, 6 * GIB);
        assert!(message.contains("only 3.5 GiB free"), "{message}");
        assert!(message.contains("under 4 GiB"), "{message}");
        assert!(message.contains("target/ is 6.0 GiB"), "{message}");
        assert!(message.contains("cargo clean"), "{message}");
    }

    #[test]
    fn the_still_short_warning_needs_known_free_space_under_the_floor() {
        let warning = still_short_warning(Some(MIN_FREE_BYTES - 1));
        assert!(
            warning.is_some_and(|w| w.starts_with("warning:") && w.contains("under 4 GiB")),
            "a warning below the floor"
        );
        assert_eq!(still_short_warning(Some(MIN_FREE_BYTES)), None);
        assert_eq!(still_short_warning(Some(MIN_FREE_BYTES + 1)), None);
        assert_eq!(still_short_warning(None), None);
    }
}
