//! Why the app could not start, and what its dialog says (D129).
//!
//! The app shows a native dialog instead of disappearing when its start
//! fails. [`StartFailure::of`] sorts the failure by walking the error's
//! source chain: Diurna is already running with the folder (D84), the
//! database is refused as from an older or newer build (D66, D85), the
//! database file is damaged (not a SQLite database, corrupt, or another
//! application's), or anything else. [`StartDialog::for_error`] gives the
//! title, text, buttons and, for a database failure, where "Move it aside and
//! start fresh" will move the file ([`data_dir::move_aside`](crate::data_dir::move_aside)).
//! Nothing here shows a window: the app maps a [`StartDialog`] to the
//! dialog plugin.

use std::error::Error;
use std::path::{Path, PathBuf};

use diurna_store::StoreError;

use crate::app_log::{LOG_DIR, LOG_FILE};
use crate::data_dir::{move_aside_target, LockError, OpenError};

/// The button that moves a refused or damaged database aside and starts
/// with a new one.
pub const MOVE_ASIDE_BUTTON: &str = "Move it aside and start fresh";

/// The button that ends the app.
pub const QUIT_BUTTON: &str = "Quit";

/// What kind of failed start this is, as far as the dialog cares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartFailure {
    /// Another Diurna process holds the data folder's lock (D84).
    AlreadyRunning {
        /// The data folder.
        dir: PathBuf,
    },
    /// The database is from an older or a newer build and was refused (D66);
    /// D85 tried to copy it aside first.
    RefusedDatabase {
        /// The database file.
        path: PathBuf,
        /// Whether a newer build made it (else an older one).
        newer: bool,
        /// The copy D85 made in `backups/`, if it could be made.
        copy: Option<PathBuf>,
    },
    /// The database file is not a SQLite database, is corrupt, or is another
    /// application's database
    /// ([`StoreError::is_damaged_file`](diurna_store::StoreError::is_damaged_file)).
    DamagedDatabase {
        /// The database file.
        path: PathBuf,
        /// The store's reason, for the dialog.
        reason: String,
    },
    /// Anything else: the folder cannot be created or locked, the database
    /// is locked or unreadable, the window cannot be made, ...
    Other,
}

impl StartFailure {
    /// Sorts `err` by the first error in its source chain (itself included)
    /// that is a [`LockError::Held`] or an [`OpenError`]; an error that wraps
    /// one in context (as the app's `anyhow` chain does) is sorted by it.
    pub fn of(err: &(dyn Error + 'static)) -> Self {
        let mut next = Some(err);
        while let Some(e) = next {
            if let Some(LockError::Held { dir }) = e.downcast_ref::<LockError>() {
                return StartFailure::AlreadyRunning { dir: dir.clone() };
            }
            match e.downcast_ref::<OpenError>() {
                Some(OpenError::Refused { path, copy, source }) => {
                    return StartFailure::RefusedDatabase {
                        path: path.clone(),
                        newer: matches!(**source, StoreError::SchemaTooNew { .. }),
                        copy: copy.as_ref().ok().cloned(),
                    };
                }
                Some(OpenError::Failed { path, source }) if source.is_damaged_file() => {
                    return StartFailure::DamagedDatabase {
                        path: path.clone(),
                        reason: source.to_string(),
                    };
                }
                Some(OpenError::Failed { .. }) => return StartFailure::Other,
                None => {}
            }
            next = e.source();
        }
        StartFailure::Other
    }

    /// The database file a [`MOVE_ASIDE_BUTTON`] would move: only for a
    /// refused or damaged database.
    pub fn database(&self) -> Option<&Path> {
        match self {
            StartFailure::RefusedDatabase { path, .. }
            | StartFailure::DamagedDatabase { path, .. } => Some(path),
            StartFailure::AlreadyRunning { .. } | StartFailure::Other => None,
        }
    }
}

/// The icon of a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    /// Nothing is wrong with the data (Diurna is already running).
    Info,
    /// The database needs a decision.
    Warning,
    /// The app cannot start.
    Error,
}

/// The buttons of a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogButtons {
    /// One "OK" button, which ends the app.
    Ok,
    /// One [`QUIT_BUTTON`].
    Quit,
    /// [`MOVE_ASIDE_BUTTON`] and [`QUIT_BUTTON`]; closing the dialog quits.
    MoveAsideOrQuit,
}

/// What "Move it aside and start fresh" will do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveAside {
    /// The database file to move.
    pub database: PathBuf,
    /// Its new name, from [`move_aside_target`].
    pub to: PathBuf,
}

/// The dialog for a failed start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartDialog {
    /// The window title.
    pub title: String,
    /// The text, in short paragraphs separated by a blank line.
    pub message: String,
    /// The icon.
    pub kind: DialogKind,
    /// The buttons.
    pub buttons: DialogButtons,
    /// Set exactly when `buttons` is [`DialogButtons::MoveAsideOrQuit`].
    pub move_aside: Option<MoveAside>,
}

impl StartDialog {
    /// The dialog for the failed start `err`.
    ///
    /// `data_dir` is the data folder if it is known (the log is in it).
    /// `offer_fresh_start` is false once a fresh start has been tried, so a
    /// database failure then gets the plain error dialog: the offer is made
    /// once, never in a loop. A database whose new name cannot be found also
    /// gets the plain dialog.
    pub fn for_error(
        err: &(dyn Error + 'static),
        data_dir: Option<&Path>,
        offer_fresh_start: bool,
    ) -> Self {
        let failure = StartFailure::of(err);
        if let StartFailure::AlreadyRunning { dir } = &failure {
            return StartDialog {
                title: "Diurna is already running".to_owned(),
                message: format!(
                    "Diurna is already running with the data folder {}. \
                     Use its window, or close it before you start Diurna again.",
                    dir.display()
                ),
                kind: DialogKind::Info,
                buttons: DialogButtons::Ok,
                move_aside: None,
            };
        }
        let target = match failure.database() {
            Some(database) if offer_fresh_start => {
                move_aside_target(database).ok().map(|to| MoveAside {
                    database: database.to_path_buf(),
                    to,
                })
            }
            _ => None,
        };
        match target {
            Some(aside) => database_dialog(&failure, aside),
            None => other_dialog(err, data_dir),
        }
    }
}

/// The dialog for a refused or damaged database, offering `aside`.
fn database_dialog(failure: &StartFailure, aside: MoveAside) -> StartDialog {
    let path = aside.database.display();
    let what = match failure {
        StartFailure::RefusedDatabase { newer, copy, .. } => {
            let build = if *newer { "a newer" } else { "an older" };
            let copy = copy
                .as_ref()
                .map(|copy| format!(" A copy was saved as {}.", copy.display()))
                .unwrap_or_default();
            format!(
                "The database {path} was made by {build} build of Diurna, \
                 and this build cannot open it.{copy}"
            )
        }
        StartFailure::DamagedDatabase { reason, .. } => {
            format!("The database {path} is damaged or is not a Diurna database ({reason}).")
        }
        StartFailure::AlreadyRunning { .. } | StartFailure::Other => {
            format!("Diurna cannot open the database {path}.")
        }
    };
    let message = format!(
        "{what}\n\n\"{MOVE_ASIDE_BUTTON}\" moves it to {} and starts Diurna with a new, \
         empty database. Nothing is deleted: the old database is kept in that file.",
        aside.to.display()
    );
    StartDialog {
        title: "Diurna cannot open its database".to_owned(),
        message,
        kind: DialogKind::Warning,
        buttons: DialogButtons::MoveAsideOrQuit,
        move_aside: Some(aside),
    }
}

/// The dialog for any other failure: the whole error chain and, if the data
/// folder is known, where the log is.
fn other_dialog(err: &(dyn Error + 'static), data_dir: Option<&Path>) -> StartDialog {
    let mut message = chain_text(err);
    if let Some(dir) = data_dir {
        message.push_str(&format!(
            "\n\nThe details are in the log {}.",
            dir.join(LOG_DIR).join(LOG_FILE).display()
        ));
    }
    StartDialog {
        title: "Diurna could not start".to_owned(),
        message,
        kind: DialogKind::Error,
        buttons: DialogButtons::Quit,
        move_aside: None,
    }
}

/// Every message of `err`'s source chain joined by `: `, as `anyhow`'s
/// alternate display (`{:#}`) prints it.
fn chain_text(err: &(dyn Error + 'static)) -> String {
    let mut text = err.to_string();
    let mut next = err.source();
    while let Some(e) = next {
        text.push_str(": ");
        text.push_str(&e.to_string());
        next = e.source();
    }
    text
}
