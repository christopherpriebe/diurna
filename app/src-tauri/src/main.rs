//! Binary entry point: runs the app. A failed start is shown in a dialog and
//! ends the process from inside `run` (D129); what reaches this is Tauri
//! failing to start at all, which becomes a message on stderr and a non-zero
//! exit code.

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
