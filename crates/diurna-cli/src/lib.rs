//! The `diurna` command-line tool (D105): read the calendar and add to it
//! from a terminal, on the same data folder and through the same API as the
//! desktop app.
//!
//! [`run`] is the whole program with its inputs passed in (the arguments, the
//! environment, the clock and the two output streams), so tests drive it
//! without a process; `main` only supplies the real ones.
//!
//! - Reading (`day`, `week`, `task list`, `search`, `add --dry-run`) opens the
//!   database read-only, takes no lock and creates nothing, so it works while
//!   the app runs.
//! - Writing (`task add`, `task edit`, `task done`, `task reopen`,
//!   `task move`, `task link`, `task unlink`, `task delete`, `delete`, `edit`,
//!   `type`, `repeat`, `add`, `undo`) takes the data folder's lock like the app
//!   does. While the app holds it the write is a guest's instead (D127): no
//!   lock, no copy, SQLite serialising the two writers; `add` is refused with
//!   exit code 3 (`other_build`) only if the app runs different built-in
//!   plugins.
//! - A write that recorded an undo step prints `undo: diurna undo STEP` on
//!   stderr when that is a terminal (D126); `--json` carries `undo_step`.
//! - A lone `-` as the line of `add`, `task add`, `edit` and `task edit`
//!   reads it from standard input (D111); not when that is a terminal (D112).
//! - Only the built-in plugins are loaded; a slash command of any other
//!   plugin is refused.
//!
//! # Examples
//!
//! ```
//! use std::io;
//! use std::sync::Arc;
//! use diurna_api::FixedClock;
//! use diurna_cli::{run, Environment};
//!
//! let (mut out, mut err) = (Vec::new(), Vec::new());
//! let args = ["--version".to_owned()];
//! let code = run(&args, &Environment::default(), Arc::new(FixedClock::new(0, 0)), &mut io::empty(), &mut out, &mut err);
//! assert_eq!(code, std::process::ExitCode::SUCCESS);
//! assert!(String::from_utf8_lossy(&out).starts_with("diurna "));
//! ```

#![warn(missing_docs)]

mod args;
mod commands;
mod data;
mod error;
mod ids;
mod input;
mod render;

use std::io::{self, Read, Write};
use std::process::ExitCode;
use std::sync::Arc;

use diurna_api::Clock;

pub use args::{Command, Options, Parsed, USAGE};
pub use commands::Report;
pub use data::Environment;
pub use error::CliError;

/// Runs the tool with `args` (the command line without the program name).
///
/// `input` is standard input; it is read only by the commands whose line is a
/// lone `-` (`add -`, `task add -`, `edit ID [DATE] -`, `task edit ID -`).
/// Writes the result to `out` and everything else to `err`, and returns the
/// exit code: 0 done, 1 failed, 2 a usage mistake, 3 the app holds the data
/// folder and a write cannot share it (D127: `add` while the app runs another
/// build). A closed `out` (`diurna day | head`) is not a failure.
pub fn run(
    args: &[String],
    env: &Environment,
    clock: Arc<dyn Clock>,
    input: &mut dyn Read,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitCode {
    let json = args::wants_json(args);
    let outcome = args::parse(args).and_then(|parsed| match parsed.command {
        Command::Help => write_out(out, USAGE),
        Command::Version if parsed.options.json => write_out(
            out,
            &format!(
                "{}\n",
                serde_json::json!({"version": env!("CARGO_PKG_VERSION")})
            ),
        ),
        Command::Version => write_out(out, &format!("diurna {}\n", env!("CARGO_PKG_VERSION"))),
        command => {
            input::precheck(
                &command,
                parsed.dash_is_text,
                clock.as_ref(),
                env.stdin_is_terminal,
            )?;
            let command = input::resolve(command, parsed.dash_is_text, clock.as_ref(), input)?;
            let dir = data::resolve(parsed.options.data_dir.as_deref(), env.data_dir.as_deref())?;
            let ctx = commands::Context {
                dir: &dir,
                clock,
                json: parsed.options.json,
            };
            let report = commands::execute(&command, &ctx)?;
            write_out(out, &report.stdout)?;
            for warning in &report.warnings {
                // A closed stderr has nobody to tell.
                let _ = writeln!(err, "warning: {warning}");
            }
            // For a person at a terminal; a script has `--json` (D126).
            if let (Some(step), true, false) = (
                report.undo_step,
                env.stderr_is_terminal,
                parsed.options.json,
            ) {
                let _ = writeln!(err, "undo: diurna undo {step}");
            }
            Ok(())
        }
    });
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report_error(&error, json, err);
            ExitCode::from(error.exit_code())
        }
    }
}

/// Writes `text` to `out`. A broken pipe means the reader has had enough,
/// which is success.
fn write_out(out: &mut dyn Write, text: &str) -> Result<(), CliError> {
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(CliError::Io(format!("cannot write the output: {e}"))),
    }
}

/// Prints `error` on `err`: `diurna: <message>` (a usage mistake adds a
/// pointer to `diurna help`; no command at all prints the usage), or with
/// `json` one `{"error":{"code","message"}}` object.
fn report_error(error: &CliError, json: bool, err: &mut dyn Write) {
    // A closed stderr has nobody to tell.
    let _ = if json {
        let value =
            serde_json::json!({"error": {"code": error.code(), "message": error.to_string()}});
        writeln!(err, "{value}")
    } else if matches!(error, CliError::MissingCommand) {
        write!(err, "{USAGE}")
    } else if error.suggests_help() {
        writeln!(err, "diurna: {error}\nTry `diurna help`.")
    } else {
        writeln!(err, "diurna: {error}")
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use diurna_api::FixedClock;

    /// 2026-12-03 10:00 UTC, a Thursday.
    fn clock() -> Arc<dyn Clock> {
        Arc::new(FixedClock::new(1_796_292_000_000, 0))
    }

    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    #[test]
    fn a_closed_stdout_is_success() {
        let mut err = Vec::new();
        let code = run(
            &args(&["help"]),
            &Environment::default(),
            clock(),
            &mut io::empty(),
            &mut Closed,
            &mut err,
        );
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(err.is_empty());
    }

    #[test]
    fn a_closed_stdout_after_a_read_is_success() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = dir.path().display().to_string();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let env = Environment::default();
        let add = args(&["--data-dir", &folder, "task", "add", "Seed"]);
        assert_eq!(
            run(&add, &env, clock(), &mut io::empty(), &mut out, &mut err),
            ExitCode::SUCCESS
        );

        let list = args(&["--data-dir", &folder, "task", "list"]);
        let code = run(
            &list,
            &env,
            clock(),
            &mut io::empty(),
            &mut Closed,
            &mut err,
        );

        assert_eq!(code, ExitCode::SUCCESS);
    }

    #[test]
    fn dates_are_read_against_the_clock() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = dir.path().display().to_string();
        let env = Environment::default();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        run(
            &args(&["--data-dir", &folder, "task", "add", "Seed"]),
            &env,
            clock(),
            &mut io::empty(),
            &mut out,
            &mut err,
        );

        out.clear();
        let day = args(&["--data-dir", &folder, "day", "tomorrow"]);
        assert_eq!(
            run(&day, &env, clock(), &mut io::empty(), &mut out, &mut err),
            ExitCode::SUCCESS
        );
        assert!(String::from_utf8_lossy(&out).starts_with("Fri, Dec 4, 2026\n"));

        out.clear();
        let week = args(&["--data-dir", &folder, "week"]);
        assert_eq!(
            run(&week, &env, clock(), &mut io::empty(), &mut out, &mut err),
            ExitCode::SUCCESS
        );
        let text = String::from_utf8_lossy(&out);
        assert!(text.starts_with("Mon, Nov 30, 2026\n"), "{text}");
        assert!(text.contains("Sun, Dec 6, 2026\n"), "{text}");

        out.clear();
        let sunday = args(&["--data-dir", &folder, "week", "show", "2026-12-06"]);
        run(&sunday, &env, clock(), &mut io::empty(), &mut out, &mut err);
        assert!(String::from_utf8_lossy(&out).starts_with("Mon, Nov 30, 2026\n"));

        out.clear();
        let yesterday = args(&["--data-dir", &folder, "day", "yesterday"]);
        run(
            &yesterday,
            &env,
            clock(),
            &mut io::empty(),
            &mut out,
            &mut err,
        );
        assert!(String::from_utf8_lossy(&out).starts_with("Wed, Dec 2, 2026\n"));
    }

    #[test]
    fn a_json_error_is_one_object_on_stderr() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(
            &args(&["nope", "--json"]),
            &Environment::default(),
            clock(),
            &mut io::empty(),
            &mut out,
            &mut err,
        );
        assert_eq!(code, ExitCode::from(2));
        assert!(out.is_empty());
        let value: serde_json::Value = serde_json::from_slice(&err).expect("JSON");
        assert_eq!(value["error"]["code"], "usage");
    }

    #[test]
    fn a_lone_dash_with_a_terminal_for_stdin_is_a_usage_error_that_reads_nothing() {
        struct Panics;
        impl Read for Panics {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                panic!("standard input was read");
            }
        }
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = dir.path().display().to_string();
        let env = Environment {
            stdin_is_terminal: true,
            ..Environment::default()
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());

        let code = run(
            &args(&["--data-dir", &folder, "add", "-"]),
            &env,
            clock(),
            &mut Panics,
            &mut out,
            &mut err,
        );

        assert_eq!(code, ExitCode::from(2));
        let text = String::from_utf8_lossy(&err);
        assert!(
            text.contains("standard input is a terminal: pipe one line to it"),
            "{text}"
        );
        assert_eq!(std::fs::read_dir(dir.path()).expect("readable").count(), 0);
    }

    #[test]
    fn lines_with_a_terminal_is_a_usage_error_that_reads_nothing() {
        struct Panics;
        impl Read for Panics {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                panic!("standard input was read");
            }
        }
        let env = Environment {
            stdin_is_terminal: true,
            ..Environment::default()
        };
        for words in [
            &["add", "--lines", "-"][..],
            &["task", "add", "--lines", "-"],
        ] {
            let dir = tempfile::tempdir().expect("temp dir");
            let folder = dir.path().display().to_string();
            let mut all = vec!["--data-dir", folder.as_str()];
            all.extend_from_slice(words);
            let (mut out, mut err) = (Vec::new(), Vec::new());

            let code = run(&args(&all), &env, clock(), &mut Panics, &mut out, &mut err);

            assert_eq!(code, ExitCode::from(2));
            let text = String::from_utf8_lossy(&err);
            assert!(
                text.contains("standard input is a terminal: pipe the lines to it"),
                "{text}"
            );
            assert_eq!(std::fs::read_dir(dir.path()).expect("readable").count(), 0);
        }
    }

    #[test]
    fn a_terminal_for_stdin_does_not_matter_to_a_command_that_reads_none() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = dir.path().display().to_string();
        let env = Environment {
            stdin_is_terminal: true,
            ..Environment::default()
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());

        let code = run(
            &args(&["--data-dir", &folder, "task", "add", "Buy milk"]),
            &env,
            clock(),
            &mut io::empty(),
            &mut out,
            &mut err,
        );

        assert_eq!(code, ExitCode::SUCCESS, "{}", String::from_utf8_lossy(&err));
    }

    /// Runs `words` against `folder` with the stderr-is-a-terminal flag as
    /// given; returns the exit code, stdout and stderr.
    fn run_on(folder: &str, terminal: bool, words: &[&str]) -> (ExitCode, String, String) {
        let env = Environment {
            stderr_is_terminal: terminal,
            ..Environment::default()
        };
        let mut all = vec!["--data-dir", folder];
        all.extend_from_slice(words);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(
            &args(&all),
            &env,
            clock(),
            &mut io::empty(),
            &mut out,
            &mut err,
        );
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }

    #[test]
    fn a_write_on_a_terminal_hints_the_undo_step_on_stderr() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = dir.path().display().to_string();

        let (code, out, err) = run_on(&folder, true, &["task", "add", "Pack bag"]);

        assert_eq!(code, ExitCode::SUCCESS, "{err}");
        assert!(!out.contains("undo"), "{out}");
        let (code, json_out, _) = run_on(&folder, false, &["--json", "task", "add", "Other"]);
        assert_eq!(code, ExitCode::SUCCESS);
        let step = serde_json::from_str::<serde_json::Value>(&json_out).expect("JSON")["undo_step"]
            .as_i64()
            .expect("a step");
        let first: i64 = err
            .trim()
            .strip_prefix("undo: diurna undo ")
            .unwrap_or_else(|| panic!("no hint in {err:?}"))
            .parse()
            .expect("a step number");
        assert_eq!(first + 1, step, "{err}");
        assert_eq!(err.lines().count(), 1, "{err}");
    }

    #[test]
    fn the_undo_hint_comes_after_the_warnings_and_names_the_step_of_every_write() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = dir.path().display().to_string();
        for words in [
            &["add", "Gym fri 6pm"][..],
            &["add", "--lines", "-"],
            &["task", "add", "Pack bag"],
        ] {
            let env = Environment {
                stderr_is_terminal: true,
                ..Environment::default()
            };
            let mut all = vec!["--data-dir", folder.as_str()];
            all.extend_from_slice(words);
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let mut input: &[u8] = b"Run sat 7am\n";
            let code = run(&args(&all), &env, clock(), &mut input, &mut out, &mut err);
            assert_eq!(code, ExitCode::SUCCESS, "{words:?}");
            let text = String::from_utf8_lossy(&err);
            assert!(
                text.lines()
                    .last()
                    .is_some_and(|l| l.starts_with("undo: diurna undo ")),
                "{words:?}: {text}"
            );
        }
    }

    #[test]
    fn no_undo_hint_without_a_terminal_in_json_for_a_no_op_or_for_a_read() {
        let dir = tempfile::tempdir().expect("temp dir");
        let folder = dir.path().display().to_string();
        let (_, _, err) = run_on(&folder, false, &["task", "add", "Pack bag"]);
        assert!(err.is_empty(), "{err}");
        let (_, _, err) = run_on(&folder, true, &["--json", "task", "add", "Json one"]);
        assert!(err.is_empty(), "{err}");

        // A no-op write: the todo is open, so reopening records nothing.
        let listed = run_on(&folder, false, &["--json", "task", "list"]).1;
        let id = serde_json::from_str::<serde_json::Value>(&listed).expect("JSON")["todos"][0]
            ["id"]
            .as_str()
            .expect("an id")
            .to_owned();
        let (code, out, err) = run_on(&folder, true, &["task", "reopen", &id]);
        assert_eq!(code, ExitCode::SUCCESS, "{err}");
        assert!(out.starts_with("Already open"), "{out}");
        assert!(!err.contains("undo"), "{err}");

        // Reads.
        for words in [&["task", "list"][..], &["day"], &["search", "pack"]] {
            let (code, _, err) = run_on(&folder, true, words);
            assert_eq!(code, ExitCode::SUCCESS, "{words:?}: {err}");
            assert!(!err.contains("undo"), "{words:?}: {err}");
        }
    }

    #[test]
    fn json_version_is_an_object() {
        let (code, out, err) = run_on("unused", false, &["--json", "--version"]);
        assert_eq!(code, ExitCode::SUCCESS, "{err}");
        let value: serde_json::Value = serde_json::from_str(&out).expect("JSON");
        assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
        let (_, plain, _) = run_on("unused", false, &["--version"]);
        assert_eq!(plain, format!("diurna {}\n", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn a_series_edit_with_a_leading_date_and_a_dash_reads_nothing() {
        struct Panics;
        impl Read for Panics {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                panic!("standard input was read");
            }
        }
        let (mut out, mut err) = (Vec::new(), Vec::new());

        let code = run(
            &args(&["edit", "--series", "abcd1234", "fri", "-"]),
            &Environment::default(),
            clock(),
            &mut Panics,
            &mut out,
            &mut err,
        );

        assert_eq!(code, ExitCode::from(2));
        assert!(String::from_utf8_lossy(&err).contains("--series"));
    }
}
