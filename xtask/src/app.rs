//! `app`, `run` and `dev`: build the plugins, install them into the app's
//! plugins folder, then build (and start) the app.
//!
//! The plugin steps ([`crate::build::build_plugins`] and [`install_built`])
//! reuse [`crate::build`] and [`crate::install`] and are what the tests
//! exercise. The npm and Tauri steps (`ensure_ui_dependencies`, `build_app`, `launch` and the
//! `tauri dev` call) run external programs and are only called from [`app`],
//! [`run`] and [`dev`].
//!
//! The plugins go into the plugins folder of the data folder the built app
//! uses ([`default_plugins_dir`]): `app.diurna` for a release build,
//! `app.diurna-dev` for a debug build (`--debug`, and `dev`, which is one;
//! D84). [`app`] installs them last, after the plugins and the app have built,
//! so a failed build leaves the installed plugins as they were.
//!
//! Every step prints a numbered heading, and a failing step stops the command
//! with an error naming it, e.g. `step "building the plugins" failed: ...`.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use diurna_host::plugin_files::undo_install;

use crate::build::{build_plugins, workspace_root};
use crate::cli::AppOptions;
use crate::install::{default_plugins_dir, install, Installed};

/// The npm program: `npm.cmd` on Windows, where `npm` alone is not an
/// executable `Command` can start.
pub const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };

/// The name of the app's binary (the `[[bin]]` of `app/src-tauri`), without the
/// platform's executable suffix.
const APP_BIN: &str = "diurna-app";

/// The folder of the UI project, whose npm scripts drive Tauri.
fn ui_dir() -> PathBuf {
    workspace_root().join("app").join("ui")
}

/// An error that names the failed `step`.
fn step_failed(step: &str) -> String {
    format!("step \"{step}\" failed")
}

/// Numbers the steps of a command: each [`Steps::next`] prints the heading
/// `[n/total] text`.
struct Steps {
    done: usize,
    total: usize,
}

impl Steps {
    /// A command of `total` steps, none started yet.
    fn new(total: usize) -> Self {
        Self { done: 0, total }
    }

    /// Prints the heading of the next step.
    fn next(&mut self, text: &str) {
        self.done += 1;
        println!("\n[{}/{}] {text}", self.done, self.total);
    }
}

/// Where the built app is: `target/release/diurna-app`, or
/// `target/debug/diurna-app` for a debug build (with `.exe` on Windows).
pub fn app_binary(debug: bool) -> PathBuf {
    let profile = if debug { "debug" } else { "release" };
    workspace_root()
        .join("target")
        .join(profile)
        .join(format!("{APP_BIN}{}", std::env::consts::EXE_SUFFIX))
}

/// Whether the UI dependencies of `ui` (the folder of `package.json`) need
/// `npm ci`: `node_modules` is missing, or `package-lock.json` is newer than
/// npm's copy of it in `node_modules/.package-lock.json` (or that copy is
/// missing), as after pulling a change to the dependencies.
pub fn needs_npm_ci(ui: &Path) -> bool {
    let modules = ui.join("node_modules");
    if !modules.exists() {
        return true;
    }
    let modified = |path: PathBuf| std::fs::metadata(path).and_then(|m| m.modified());
    match (
        modified(ui.join("package-lock.json")),
        modified(modules.join(".package-lock.json")),
    ) {
        (Ok(lock), Ok(installed)) => lock > installed,
        // No lock file: nothing to compare with.
        (Err(_), _) => false,
        (Ok(_), Err(_)) => true,
    }
}

/// Installs each component of `wasm` into `dir` with [`install`] (validate,
/// copy to `<id>.wasm`, replace an older version), in order, and returns what
/// was installed. Stops at the first failure and then undoes the installs of
/// this run (restoring the files they replaced), so a failed run leaves the
/// plugins folder as it was.
///
/// # Errors
///
/// The first component that is not valid or cannot be written.
pub fn install_built(wasm: &[PathBuf], dir: &Path) -> Result<Vec<Installed>> {
    let mut installed = Vec::with_capacity(wasm.len());
    for path in wasm {
        match install(path, dir) {
            Ok(done) => installed.push(done),
            Err(error) => {
                let failures = roll_back(&installed);
                return Err(if failures.is_empty() {
                    error
                } else {
                    error.context(format!(
                        "the plugins installed before it could not all be restored: {}",
                        failures.join("; ")
                    ))
                });
            }
        }
    }
    Ok(installed)
}

/// Puts back what `installed` replaced, newest first, and removes what was
/// new; returns a line for each file that could not be restored.
fn roll_back(installed: &[Installed]) -> Vec<String> {
    installed
        .iter()
        .rev()
        .filter_map(|done| {
            undo_install(done)
                .err()
                .map(|e| format!("{}: {e}", done.path.display()))
        })
        .collect()
}

/// Builds every plugin under `plugins/` in the `plugin` profile and returns the
/// `.wasm` files. The error names the step and, when the `wasm32-wasip2` target
/// is missing, says to run `rustup target add wasm32-wasip2`.
fn build_step() -> Result<Vec<PathBuf>> {
    build_plugins().with_context(|| step_failed("building the plugins"))
}

/// Installs the built plugins into the plugins folder of the app's data folder
/// (the dev folder when `debug`) and prints each.
fn install_step(wasm: &[PathBuf], debug: bool) -> Result<()> {
    let dir =
        default_plugins_dir(debug).with_context(|| step_failed("finding the plugins folder"))?;
    for installed in
        install_built(wasm, &dir).with_context(|| step_failed("installing the plugins"))?
    {
        println!("{installed}");
    }
    println!("plugins are in {}", dir.display());
    Ok(())
}

/// Runs `command` to the end with the terminal attached; a failure to start
/// it or a non-zero exit is an error naming `step`.
pub(crate) fn run_step(step: &str, mut command: Command) -> Result<()> {
    let program = command.get_program().to_string_lossy().into_owned();
    let status = command
        .status()
        .with_context(|| format!("{}: could not run `{program}`", step_failed(step)))?;
    if !status.success() {
        bail!("{} ({status})", step_failed(step));
    }
    Ok(())
}

/// An npm command for the UI project, run from the workspace root.
fn npm(args: &[&str]) -> Command {
    let mut command = Command::new(NPM);
    command
        .arg("--prefix")
        .arg(ui_dir())
        .args(args)
        .current_dir(workspace_root());
    command
}

/// Runs `npm ci` for the UI if `app/ui/node_modules` is missing or out of date
/// (see [`needs_npm_ci`]).
pub(crate) fn ensure_ui_dependencies() -> Result<()> {
    if needs_npm_ci(&ui_dir()) {
        println!("app/ui/node_modules is missing or out of date: running `npm ci`");
        run_step("installing the UI dependencies", npm(&["ci"]))?;
    }
    Ok(())
}

/// Builds the app with the UI embedded (`tauri build`, which builds the UI
/// first) and returns the executable.
fn build_app(debug: bool) -> Result<PathBuf> {
    let mut args = vec!["run", "tauri", "build"];
    if debug {
        args.extend(["--", "--debug"]);
    }
    run_step("building the app", npm(&args))?;
    let binary = app_binary(debug);
    if !binary.is_file() {
        bail!(
            "{}: {} was not written",
            step_failed("building the app"),
            binary.display()
        );
    }
    Ok(binary)
}

/// Starts the built app and waits for it to exit.
fn launch(binary: &Path) -> Result<()> {
    let status = Command::new(binary)
        .current_dir(workspace_root())
        .status()
        .with_context(|| {
            format!(
                "{}: could not start {}",
                step_failed("starting the app"),
                binary.display()
            )
        })?;
    if !status.success() {
        bail!("{} ({status})", step_failed("running the app"));
    }
    Ok(())
}

/// The path as the user types it from the workspace root: `./target/...`.
fn display_from_root(path: &Path) -> String {
    match path.strip_prefix(workspace_root()) {
        Ok(relative) => format!(".{}{}", std::path::MAIN_SEPARATOR, relative.display()),
        Err(_) => path.display().to_string(),
    }
}

/// `cargo xtask app`: installs the UI dependencies if needed, builds every
/// plugin (unless `skip_plugins`), builds the app, then installs the plugins
/// into the plugins folder of the data folder the built app uses (the dev
/// folder for `--debug`) and tells where the app is. Returns the
/// executable.
///
/// # Errors
///
/// If a step fails; the error names it.
pub fn app(options: &AppOptions) -> Result<PathBuf> {
    let mut steps = Steps::new(if options.skip_plugins { 2 } else { 4 });
    steps.next("Checking the UI dependencies");
    ensure_ui_dependencies()?;
    let mut built = None;
    if !options.skip_plugins {
        steps.next("Building the plugins");
        built = Some(build_step()?);
    }
    steps.next(if options.debug {
        "Building the app (debug)"
    } else {
        "Building the app"
    });
    let binary = build_app(options.debug)?;
    if let Some(built) = built {
        steps.next("Installing the plugins");
        install_step(&built, options.debug)?;
    }
    println!(
        "\nThe app is built: {0}\nQuit Diurna before running this again. Start the app from a \
         terminal in this folder with {1} and keep the terminal open; the plugins are switched \
         on or off in Settings → Plugins.",
        binary.display(),
        display_from_root(&binary)
    );
    Ok(binary)
}

/// `cargo xtask run`: [`app`], then starts the built app and waits for it.
///
/// # Errors
///
/// If a step fails, or the app exits with an error.
pub fn run(options: &AppOptions) -> Result<()> {
    let binary = app(options)?;
    println!("\nStarting {}", display_from_root(&binary));
    launch(&binary)
}

/// `cargo xtask dev`: installs the UI dependencies if needed, builds and
/// installs every plugin (`plugin` profile) into the dev data folder, then runs
/// `tauri dev` (hot reload, a debug build).
///
/// # Errors
///
/// If a step fails; the error names it.
pub fn dev() -> Result<()> {
    let mut steps = Steps::new(4);
    steps.next("Checking the UI dependencies");
    ensure_ui_dependencies()?;
    steps.next("Building the plugins");
    let built = build_step()?;
    steps.next("Installing the plugins");
    // `tauri dev` runs a debug build, which has its own data folder.
    install_step(&built, true)?;
    steps.next("Starting the app with hot reload (Ctrl-C to stop)");
    run_step("running the app", npm(&["run", "tauri", "dev"]))
}
