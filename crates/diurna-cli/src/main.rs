//! The `diurna` binary: the real arguments, environment, clock and streams
//! for [`diurna_cli::run`].

use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::sync::Arc;

use diurna_api::SystemClock;
use diurna_cli::{run, Environment};

fn main() -> ExitCode {
    let args: Result<Vec<String>, _> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string())
        .collect();
    let Ok(args) = args else {
        eprintln!("diurna: arguments must be valid UTF-8");
        return ExitCode::from(2);
    };
    let env = Environment {
        data_dir: std::env::var("DIURNA_DATA_DIR").ok(),
        stdin_is_terminal: io::stdin().is_terminal(),
        stderr_is_terminal: io::stderr().is_terminal(),
    };
    run(
        &args,
        &env,
        Arc::new(SystemClock),
        &mut io::stdin().lock(),
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    )
}
