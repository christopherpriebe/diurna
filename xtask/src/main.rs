//! `cargo xtask`: see the [`xtask`] library for the commands.

use std::process::ExitCode;

use anyhow::Result;
use diurna_host::WasmLoadError;
use xtask::cli::{self, Command, USAGE};
use xtask::{app, build, check, install, validate};

fn main() -> ExitCode {
    let command = match cli::parse(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("error: {error}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // wasmtime spreads some messages (a bad magic number) over many
            // lines; one line reads better.
            let message = if error.downcast_ref::<WasmLoadError>().is_some() {
                xtask::one_line(&error)
            } else {
                format!("{error:#}")
            };
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Runs one parsed command, printing its result on stdout.
fn run(command: Command) -> Result<()> {
    match command {
        Command::Help => println!("{USAGE}"),
        Command::BuildPlugins => {
            for path in build::build_plugins()? {
                println!("{}", path.display());
            }
        }
        Command::Check { quick } => {
            check::run(quick)?;
        }
        Command::Validate { wasm } => {
            let inspection = validate::validate_file(&wasm)?;
            println!(
                "{}: valid\n{}",
                wasm.display(),
                validate::describe(&inspection)
            );
        }
        Command::App(options) => {
            app::app(&options)?;
        }
        Command::Run(options) => app::run(&options)?,
        Command::Dev => app::dev()?,
        Command::Install { wasm, dir } => {
            let dir = match dir {
                Some(dir) => dir,
                None => install::default_plugins_dir(false)?,
            };
            println!("{}", install::install(&wasm, &dir)?);
        }
    }
    Ok(())
}
