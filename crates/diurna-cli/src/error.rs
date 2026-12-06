//! What can go wrong in a run, with the exit code and the machine-readable
//! code of each failure.

use std::error::Error;
use std::path::PathBuf;

use diurna_api::ApiError;

/// Exit code of a failed command.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code of a mistake in the command line.
pub const EXIT_USAGE: u8 = 2;
/// Exit code of a write refused because the app holds the data folder
/// ([`CliError::Locked`]) or runs a different build ([`CliError::OtherBuild`]).
pub const EXIT_LOCKED: u8 = 3;

/// A failed run. The message is what stderr says after `diurna: `;
/// [`CliError::code`] is the `code` of the `--json` error object and
/// [`CliError::exit_code`] the process's exit code.
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    /// The command line is wrong: an unknown command or option, a missing or
    /// extra word, a date that is not one.
    #[error("{0}")]
    Usage(String),
    /// No command was given at all.
    #[error("no command given")]
    MissingCommand,
    /// The app holds the data folder and has no database in it yet, so the
    /// tool may not make one (D84, D127).
    #[error("Diurna is running with the data folder {}; close it to change data from the command line (reading works while it runs)", dir.display())]
    Locked {
        /// The data folder.
        dir: PathBuf,
    },
    /// The app holds the data folder and runs built-in plugins that upgrade
    /// the stored values differently from this build's, so `add`, `edit` and
    /// `type` (which read built-in plugin data) are refused while it runs
    /// (D127).
    #[error("Diurna is running a different build with the data folder {} (built-in plugins: {}); close it to {action} from the command line (reading works while it runs)", dir.display(), plugins.join(", "))]
    OtherBuild {
        /// What was refused, as the words of "close it to ...": `add`,
        /// `edit` or `change an item's type`.
        action: &'static str,
        /// The data folder.
        dir: PathBuf,
        /// The ids of the built-in plugins that differ.
        plugins: Vec<String>,
    },
    /// A read of a folder with no database in it.
    #[error("no Diurna database at {} (start Diurna once, or add something with `diurna add`)", path.display())]
    NoDatabase {
        /// Where the database would be.
        path: PathBuf,
    },
    /// The database cannot be opened: refused as older, newer or foreign, or
    /// locked or damaged. The message carries the whole chain of reasons.
    #[error("{0}")]
    Database(String),
    /// An application API function failed.
    #[error("{}", .0.message)]
    Api(ApiError),
    /// The line asks for something the command line does not do (a slash
    /// command of a plugin it does not load, or a name reserved for a later
    /// command, D118).
    #[error("{0}")]
    Refused(String),
    /// The plugin host could not start.
    #[error("{0}")]
    Internal(String),
    /// A file or folder problem, or standard output failing.
    #[error("{0}")]
    Io(String),
}

impl CliError {
    /// The process exit code: 2 for a usage error, 3 for a data folder the
    /// app holds that a write cannot share, 1 for everything else.
    pub fn exit_code(&self) -> u8 {
        match self {
            CliError::Usage(_) | CliError::MissingCommand => EXIT_USAGE,
            CliError::Locked { .. } | CliError::OtherBuild { .. } => EXIT_LOCKED,
            _ => EXIT_FAILURE,
        }
    }

    /// The `code` of the JSON error object: the API's own codes
    /// (`not_found`, `invalid`, `undo_superseded`, ...) and `usage`,
    /// `locked`, `other_build`, `no_database`, `database_refused`, `internal`
    /// and `io`.
    pub fn code(&self) -> String {
        match self {
            CliError::Usage(_) | CliError::MissingCommand => "usage".to_owned(),
            CliError::Locked { .. } => "locked".to_owned(),
            CliError::OtherBuild { .. } => "other_build".to_owned(),
            CliError::NoDatabase { .. } => "no_database".to_owned(),
            CliError::Database(_) => "database_refused".to_owned(),
            CliError::Api(e) => serde_json::to_value(e.code)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| "internal".to_owned()),
            CliError::Refused(_) => "invalid".to_owned(),
            CliError::Internal(_) => "internal".to_owned(),
            CliError::Io(_) => "io".to_owned(),
        }
    }

    /// The same failure with `line N: ` before its message, for a line of
    /// standard input read with `--lines` (D121). The variant, so the code and
    /// exit code, stay as they were; a failure with no message of its own to
    /// prefix (the app holding the folder, no database, no command) is
    /// returned as it was.
    #[must_use]
    pub fn on_line(self, number: usize) -> CliError {
        let prefix = |message: String| format!("line {number}: {message}");
        match self {
            CliError::Usage(m) => CliError::Usage(prefix(m)),
            CliError::Database(m) => CliError::Database(prefix(m)),
            CliError::Api(mut e) => {
                e.message = prefix(e.message);
                CliError::Api(e)
            }
            CliError::Refused(m) => CliError::Refused(prefix(m)),
            CliError::Internal(m) => CliError::Internal(prefix(m)),
            CliError::Io(m) => CliError::Io(prefix(m)),
            other @ (CliError::MissingCommand
            | CliError::Locked { .. }
            | CliError::OtherBuild { .. }
            | CliError::NoDatabase { .. }) => other,
        }
    }

    /// Whether stderr should add "Try `diurna help`." after the message.
    pub fn suggests_help(&self) -> bool {
        matches!(self, CliError::Usage(_))
    }
}

impl From<ApiError> for CliError {
    fn from(e: ApiError) -> Self {
        CliError::Api(e)
    }
}

impl From<diurna_store::StoreError> for CliError {
    fn from(e: diurna_store::StoreError) -> Self {
        CliError::Api(e.into())
    }
}

/// An error and its whole chain of sources, joined with `: `.
pub fn chain(error: &(dyn Error + 'static)) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_exit_codes_follow_the_kind() {
        let usage = CliError::Usage("x".into());
        assert_eq!((usage.exit_code(), usage.code().as_str()), (2, "usage"));
        let locked = CliError::Locked { dir: "d".into() };
        assert_eq!((locked.exit_code(), locked.code().as_str()), (3, "locked"));
        let other = CliError::OtherBuild {
            action: "add",
            dir: "d".into(),
            plugins: vec!["core".into(), "core-sleep".into()],
        };
        assert_eq!(
            (other.exit_code(), other.code().as_str()),
            (3, "other_build")
        );
        assert_eq!(
            other.to_string(),
            "Diurna is running a different build with the data folder d (built-in plugins: core, core-sleep); close it to add from the command line (reading works while it runs)"
        );
        let none = CliError::NoDatabase { path: "p".into() };
        assert_eq!((none.exit_code(), none.code().as_str()), (1, "no_database"));
        let api = CliError::Api(ApiError::invalid("bad"));
        assert_eq!((api.exit_code(), api.code().as_str()), (1, "invalid"));
        assert_eq!(api.to_string(), "bad");
        let superseded = CliError::Api(ApiError::new(
            diurna_api::ErrorCode::UndoSuperseded,
            "later change",
        ));
        assert_eq!(superseded.code(), "undo_superseded");
    }

    #[test]
    fn on_line_prefixes_and_keeps_the_code() {
        let api = CliError::Api(ApiError::invalid("bad")).on_line(5);
        assert_eq!(api.to_string(), "line 5: bad");
        assert_eq!((api.exit_code(), api.code().as_str()), (1, "invalid"));
        let missing = CliError::Api(ApiError::new(diurna_api::ErrorCode::NotFound, "no such"));
        assert_eq!(missing.on_line(12).code(), "not_found");
        let refused = CliError::Refused("/run is not a command".into()).on_line(2);
        assert_eq!(refused.to_string(), "line 2: /run is not a command");
        assert_eq!(refused.code(), "invalid");
        let usage = CliError::Usage("x".into()).on_line(1);
        assert_eq!((usage.exit_code(), usage.code().as_str()), (2, "usage"));
        let locked = CliError::Locked { dir: "d".into() }.on_line(3);
        assert_eq!(locked.exit_code(), 3);
    }

    #[test]
    fn chain_joins_the_sources() {
        let error = diurna_api::data_dir::OpenError::Failed {
            path: "x.sqlite".into(),
            source: Box::new(diurna_store::StoreError::DatabaseTooOld),
        };
        let text = chain(&error);
        assert!(
            text.starts_with("cannot open the database x.sqlite: "),
            "{text}"
        );
        assert!(text.contains("older build"), "{text}");
    }
}
