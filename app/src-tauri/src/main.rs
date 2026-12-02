//! Binary entry point: runs the app and turns a startup failure into a
//! message on stderr and a non-zero exit code.

use std::process::ExitCode;

fn main() -> ExitCode {
    match diurna_app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("diurna: {err:#}");
            ExitCode::FAILURE
        }
    }
}
