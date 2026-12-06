//! The dialog for a failed start (D129).
//!
//! When the start fails, `setup` does not return the error (Tauri would panic
//! and the bundled app would vanish): it writes the error to stderr and the
//! app log ([`report`]) and shows a native dialog with the words of
//! [`StartDialog`] (`diurna-api`, where they are tested). The dialog is shown
//! with the dialog plugin's non-blocking `show`: `setup` runs on the main
//! thread inside the event loop, where a blocking dialog would freeze the
//! app, so its answer arrives in a callback on a thread of its own. That
//! callback either ends the app ([`FAILED_START_EXIT_CODE`]) or, after "Move
//! it aside and start fresh", runs the given closure, which moves the
//! database ([`move_aside_for_fresh_start`]) and starts again; a failure there
//! is shown with the offer switched off ([`fresh_start_failed`]), so it is
//! made once.
//!
//! The plugin is used from Rust only, so the window's capability needs no
//! dialog permission (those gate the plugin's JavaScript commands).

use std::path::Path;

use anyhow::Context;
use diurna_api::app_log::AppLog;
use diurna_api::data_dir::move_aside;
use diurna_api::start_failure::{
    DialogButtons, DialogKind, MoveAside, StartDialog, MOVE_ASIDE_BUTTON, QUIT_BUTTON,
};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::setup_error;

/// The exit code of the process after a failed start, whichever dialog was
/// shown, also "Diurna is already running": this process did not run the
/// app, and a script that launched it can tell.
pub const FAILED_START_EXIT_CODE: i32 = 1;

/// The dialog for the failed start `err`: [`StartDialog::for_error`] over the
/// `anyhow` chain, which finds the lock or database error inside any
/// context. `data_dir` is the data folder if it is known; `offer_fresh_start`
/// is false once a fresh start was tried.
pub fn start_dialog(
    err: &anyhow::Error,
    data_dir: Option<&Path>,
    offer_fresh_start: bool,
) -> StartDialog {
    let err: &(dyn std::error::Error + 'static) = err.as_ref();
    StartDialog::for_error(err, data_dir, offer_fresh_start)
}

/// Writes a failed start to stderr and, when the data folder is known, to
/// the app log (D86), with the whole chain ([`setup_error`]). This also logs
/// "Diurna is already running" (D84) for a second launch: harmless, the line
/// is only appended, and the running instance's log is the same file.
pub fn report(err: anyhow::Error, data_dir: Option<&Path>) {
    let shown = setup_error(err);
    eprintln!("diurna: {shown}");
    if let Some(dir) = data_dir {
        AppLog::new(dir).start_failed(&shown);
    }
}

/// Moves the database aside as the dialog said, for a fresh start.
///
/// # Errors
///
/// Fails if the files cannot be moved; nothing is lost then
/// ([`move_aside`]).
pub fn move_aside_for_fresh_start(aside: &MoveAside) -> anyhow::Result<()> {
    move_aside(&aside.database, &aside.to).context("cannot start with a new database")
}

/// `err`, from the start that followed a move aside, with where the old
/// database went in front, so that the last dialog still says it.
pub fn fresh_start_failed(err: anyhow::Error, aside: &MoveAside) -> anyhow::Error {
    err.context(format!(
        "the old database was moved to {}, but Diurna could not start with a new one",
        aside.to.display()
    ))
}

/// Shows `dialog` without waiting for it. Its answer comes on another thread:
/// "Move it aside and start fresh" calls `on_move_aside` with the dialog's
/// [`MoveAside`]; every other answer (OK, Quit, closing the dialog) ends the
/// app with [`FAILED_START_EXIT_CODE`].
pub fn show(
    app: &AppHandle,
    dialog: StartDialog,
    on_move_aside: impl FnOnce(MoveAside) + Send + 'static,
) {
    let kind = match dialog.kind {
        DialogKind::Info => MessageDialogKind::Info,
        DialogKind::Warning => MessageDialogKind::Warning,
        DialogKind::Error => MessageDialogKind::Error,
    };
    let buttons = match dialog.buttons {
        DialogButtons::Ok => MessageDialogButtons::Ok,
        DialogButtons::Quit => MessageDialogButtons::OkCustom(QUIT_BUTTON.to_owned()),
        DialogButtons::MoveAsideOrQuit => MessageDialogButtons::OkCancelCustom(
            MOVE_ASIDE_BUTTON.to_owned(),
            QUIT_BUTTON.to_owned(),
        ),
    };
    let handle = app.clone();
    let move_aside = dialog.move_aside;
    app.dialog()
        .message(dialog.message)
        .title(dialog.title)
        .kind(kind)
        .buttons(buttons)
        .show(move |first_button| match move_aside {
            // The first button is "Move it aside and start fresh" only when
            // there is something to move.
            Some(aside) if first_button => on_move_aside(aside),
            _ => handle.exit(FAILED_START_EXIT_CODE),
        });
}
