//! Command-line parsing for `cargo xtask`. Plain arguments: a handful of commands
//! with a few options don't need a parser crate.

use std::fmt;
use std::path::PathBuf;

/// The usage text printed for `help` and after a usage error.
pub const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  check [--quick]                run the whole gate: build, tests, clippy, fmt,
                                 rustdoc, UI; --quick skips the all-features
                                 build and the UI
  build-plugins                  build every crate under plugins/ for wasm32-wasip2
                                 (the plugin profile)
  validate <wasm>                check a component against the plugin contract
  install <wasm> [--dir <dir>]   validate, then copy it to <dir>/<plugin id>.wasm
                                 (default dir: the app's plugins folder)
  app [--skip-plugins] [--debug]
                                 build every plugin and the app (UI embedded),
                                 then install the plugins into the app's
                                 plugins folder
  run [--skip-plugins] [--debug]
                                 the same as `app`, then start the app
  dev                            build and install the plugins, then start the
                                 app with hot reload (`tauri dev`)
  help                           show this text

options of app and run:
  --skip-plugins                 do not build or install the plugins
  --debug                        build the app without optimisations: faster,
                                 writes target/debug/diurna-app";

/// A parsed `cargo xtask` command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `build-plugins`.
    BuildPlugins,
    /// `check [--quick]`.
    Check {
        /// Skip the all-features build and the UI steps.
        quick: bool,
    },
    /// `validate <wasm>`.
    Validate {
        /// The component to check.
        wasm: PathBuf,
    },
    /// `install <wasm> [--dir <dir>]`.
    Install {
        /// The component to install.
        wasm: PathBuf,
        /// The plugins folder; the app's own when `None`.
        dir: Option<PathBuf>,
    },
    /// `app [--skip-plugins] [--debug]`.
    App(AppOptions),
    /// `run [--skip-plugins] [--debug]`: `app`, then start the app.
    Run(AppOptions),
    /// `dev`: install the plugins, then `tauri dev`.
    Dev,
    /// `help` or no command at all.
    Help,
}

/// The options of `app` and `run`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppOptions {
    /// Do not build or install the plugins.
    pub skip_plugins: bool,
    /// Build the app in the debug profile (faster to build, slower to run).
    pub debug: bool,
}

/// The command line was not understood; the text says why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageError(pub String);

impl fmt::Display for UsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UsageError {}

/// Parses the arguments after `cargo xtask`. No arguments means
/// [`Command::Help`].
///
/// # Errors
///
/// [`UsageError`] for an unknown command or option, a missing or surplus
/// argument.
///
/// # Examples
///
/// ```
/// use xtask::cli::{parse, Command};
///
/// let args = ["install", "a.wasm", "--dir", "out"].map(String::from);
/// assert_eq!(
///     parse(args),
///     Ok(Command::Install { wasm: "a.wasm".into(), dir: Some("out".into()) })
/// );
/// assert!(parse(["frobnicate".to_owned()]).is_err());
/// ```
pub fn parse<I>(args: I) -> Result<Command, UsageError>
where
    I: IntoIterator<Item = String>,
{
    let mut args = args.into_iter();
    let Some(command) = args.next() else {
        return Ok(Command::Help);
    };
    let rest: Vec<String> = args.collect();
    match command.as_str() {
        "help" | "--help" | "-h" => Ok(Command::Help),
        "build-plugins" => parse_build_plugins(&rest),
        "check" => parse_check(&rest),
        "validate" => parse_validate(&rest),
        "install" => parse_install(&rest),
        "app" => parse_app_options("app", &rest).map(Command::App),
        "run" => parse_app_options("run", &rest).map(Command::Run),
        "dev" => parse_dev(&rest),
        other => Err(UsageError(format!("unknown command `{other}`"))),
    }
}

fn parse_build_plugins(rest: &[String]) -> Result<Command, UsageError> {
    match rest.first() {
        None => Ok(Command::BuildPlugins),
        Some(other) => Err(unexpected("build-plugins", other)),
    }
}

fn parse_check(rest: &[String]) -> Result<Command, UsageError> {
    let mut quick = false;
    for arg in rest {
        match arg.as_str() {
            "--quick" => quick = true,
            other => return Err(unexpected("check", other)),
        }
    }
    Ok(Command::Check { quick })
}

fn parse_validate(rest: &[String]) -> Result<Command, UsageError> {
    let (wasm, extra) = split_wasm("validate", rest)?;
    match extra.first() {
        None => Ok(Command::Validate { wasm }),
        Some(other) => Err(unexpected("validate", other)),
    }
}

fn parse_install(rest: &[String]) -> Result<Command, UsageError> {
    let (wasm, extra) = split_wasm("install", rest)?;
    let mut extra = extra.iter();
    let mut dir = None;
    while let Some(arg) = extra.next() {
        match arg.as_str() {
            "--dir" => dir = Some(dir_value(extra.next())?),
            other => return Err(unexpected("install", other)),
        }
    }
    Ok(Command::Install { wasm, dir })
}

/// The options of `app` and `run`: `--skip-plugins` and `--debug`, in any
/// order.
fn parse_app_options(command: &str, rest: &[String]) -> Result<AppOptions, UsageError> {
    let mut options = AppOptions::default();
    for arg in rest {
        match arg.as_str() {
            "--skip-plugins" => options.skip_plugins = true,
            "--debug" => options.debug = true,
            other => return Err(unexpected(command, other)),
        }
    }
    Ok(options)
}

fn parse_dev(rest: &[String]) -> Result<Command, UsageError> {
    match rest.first() {
        None => Ok(Command::Dev),
        Some(other) => Err(unexpected("dev", other)),
    }
}

/// The folder after `--dir`.
fn dir_value(value: Option<&String>) -> Result<PathBuf, UsageError> {
    value
        .map(PathBuf::from)
        .ok_or_else(|| UsageError("--dir needs a folder".to_owned()))
}

/// The first argument as the wasm path, and the arguments after it.
fn split_wasm<'a>(
    command: &str,
    rest: &'a [String],
) -> Result<(PathBuf, &'a [String]), UsageError> {
    match rest.split_first() {
        Some((wasm, extra)) if !wasm.starts_with("--") => Ok((PathBuf::from(wasm), extra)),
        _ => Err(UsageError(format!("`{command}` needs the path of a .wasm"))),
    }
}

/// The error for an argument `command` does not take.
fn unexpected(command: &str, arg: &str) -> UsageError {
    UsageError(format!("`{command}` does not take `{arg}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_strs(args: &[&str]) -> Result<Command, UsageError> {
        parse(args.iter().map(|a| (*a).to_owned()))
    }

    #[test]
    fn xtask_cli_parses_the_three_commands() {
        assert_eq!(parse_strs(&["build-plugins"]), Ok(Command::BuildPlugins));
        assert_eq!(
            parse_strs(&["validate", "a.wasm"]),
            Ok(Command::Validate {
                wasm: "a.wasm".into()
            })
        );
        assert_eq!(
            parse_strs(&["install", "a.wasm"]),
            Ok(Command::Install {
                wasm: "a.wasm".into(),
                dir: None
            })
        );
        assert_eq!(
            parse_strs(&["install", "a.wasm", "--dir", "out"]),
            Ok(Command::Install {
                wasm: "a.wasm".into(),
                dir: Some("out".into())
            })
        );
    }

    #[test]
    fn xtask_cli_parses_check_and_quick() {
        assert_eq!(parse_strs(&["check"]), Ok(Command::Check { quick: false }));
        assert_eq!(
            parse_strs(&["check", "--quick"]),
            Ok(Command::Check { quick: true })
        );
        assert!(USAGE.lines().any(|l| l.starts_with("  check [--quick]")));
    }

    #[test]
    fn xtask_cli_no_command_or_help_is_help() {
        assert_eq!(parse_strs(&[]), Ok(Command::Help));
        assert_eq!(parse_strs(&["help"]), Ok(Command::Help));
    }

    #[test]
    fn xtask_cli_rejects_bad_command_lines_with_the_reason() {
        const NEEDS_WASM_INSTALL: &str = "`install` needs the path of a .wasm";
        for (bad, message) in [
            (&["frobnicate"][..], "unknown command `frobnicate`"),
            (&["validate"], "`validate` needs the path of a .wasm"),
            (
                &["validate", "a.wasm", "b.wasm"],
                "`validate` does not take `b.wasm`",
            ),
            (&["install"], NEEDS_WASM_INSTALL),
            (&["install", "--dir", "x"], NEEDS_WASM_INSTALL),
            (&["install", "a.wasm", "--dir"], "--dir needs a folder"),
            (
                &["install", "a.wasm", "--force"],
                "`install` does not take `--force`",
            ),
            (
                &["build-plugins", "--debug"],
                "`build-plugins` does not take `--debug`",
            ),
            (
                &["build-plugins", "--release"],
                "`build-plugins` does not take `--release`",
            ),
            (&["check", "--debug"], "`check` does not take `--debug`"),
            (&["check", "quick"], "`check` does not take `quick`"),
            (&["app", "--release"], "`app` does not take `--release`"),
            (&["app", "--dir", "out"], "`app` does not take `--dir`"),
            (&["app", "extra"], "`app` does not take `extra`"),
            (&["run", "--force"], "`run` does not take `--force`"),
            (&["run", "--dir", "out"], "`run` does not take `--dir`"),
            (&["dev", "--debug"], "`dev` does not take `--debug`"),
            (
                &["dev", "--skip-plugins"],
                "`dev` does not take `--skip-plugins`",
            ),
            (&["dev", "--dir", "out"], "`dev` does not take `--dir`"),
            (&["dev", "extra"], "`dev` does not take `extra`"),
        ] {
            assert_eq!(
                parse_strs(bad),
                Err(UsageError(message.to_owned())),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn xtask_cli_parses_app_run_and_dev() {
        let none = AppOptions::default();
        assert_eq!(parse_strs(&["app"]), Ok(Command::App(none.clone())));
        assert_eq!(parse_strs(&["run"]), Ok(Command::Run(none)));
        assert_eq!(
            parse_strs(&["app", "--skip-plugins", "--debug"]),
            Ok(Command::App(AppOptions {
                skip_plugins: true,
                debug: true,
            }))
        );
        assert_eq!(
            parse_strs(&["run", "--debug"]),
            Ok(Command::Run(AppOptions {
                skip_plugins: false,
                debug: true,
            }))
        );
        assert_eq!(parse_strs(&["dev"]), Ok(Command::Dev));
    }

    #[test]
    fn xtask_cli_usage_lists_the_app_commands() {
        for command in ["app", "run", "dev"] {
            assert!(
                USAGE
                    .lines()
                    .any(|l| l.starts_with(&format!("  {command} "))),
                "{command} is not in the usage"
            );
        }
        for option in ["--skip-plugins", "--debug"] {
            assert!(USAGE.contains(option), "{option}");
        }
    }
}
