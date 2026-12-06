//! The error that crosses the Tauri boundary: `{ code, message }`, with a
//! list of `problems` when a plugin value was refused.

use diurna_core::CoreError;
use diurna_host::{FieldWriteError, HostError};
use diurna_sdk::{FieldError, Problem};
use diurna_store::StoreError;
use serde::{Deserialize, Serialize};

/// Machine-readable error category, serialised as `snake_case`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The item or todo does not exist.
    NotFound,
    /// The item has no occurrence on that date.
    NotAnOccurrence,
    /// The request is not valid: a malformed date, an empty todo, a series
    /// operation on a one-off (or the reverse), a rejected value.
    Invalid,
    /// The newest undo step could not be replayed (and was discarded).
    UndoFailed,
    /// An undo was asked for one specific step (a toast's Undo button) and
    /// that step is no longer the newest change; nothing was changed.
    UndoSuperseded,
    /// Anything else: database failures, corrupt rows, a newer schema, a
    /// panicked worker. The UI should show the message and not retry.
    Internal,
}

/// One thing wrong with a plugin value that was refused: where it is and what
/// to tell the user. Serialises as `{ "row": 1, "column": "name", "field":
/// null, "message": "..." }`; `row` is zero-based, the index in the list that
/// was sent, and both `row` and `column` are `null` for a problem with the
/// value as a whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProblemDto {
    /// The row of a `rows` value.
    pub row: Option<u32>,
    /// The column key within the row.
    pub column: Option<String>,
    /// For an entry of a collection, the key of the field the problem is
    /// about (a value written to a field or setting has only one); `null`
    /// otherwise.
    #[serde(default)]
    pub field: Option<String>,
    /// Shown to the user.
    pub message: String,
}

impl From<&Problem> for ProblemDto {
    fn from(p: &Problem) -> Self {
        ProblemDto {
            row: p.row,
            column: p.column.clone(),
            field: None,
            message: p.message.clone(),
        }
    }
}

impl ProblemDto {
    /// The problem a [`FieldWriteError::MissingEntry`] makes, placed at the
    /// row and column of the `ref` cell it is in (both `None` for a `ref`
    /// field); `None` for any other error. D54 keeps a reference whose entry
    /// was deleted, so this only arises when the user sets a new one.
    pub(super) fn from_missing_entry(error: &FieldWriteError) -> Option<Self> {
        match error {
            FieldWriteError::MissingEntry { row, column, .. } => Some(ProblemDto {
                row: *row,
                column: column.clone(),
                field: None,
                message: "This entry no longer exists.".to_owned(),
            }),
            _ => None,
        }
    }

    /// The problem a [`FieldError`] of a `rows` value names, with its row
    /// and column: a missing required cell, a cell that does not fit its
    /// column, a repeated value in a unique column. `None` for the errors
    /// that are about the value as a whole (their message says it all).
    fn from_field_error(error: &FieldError) -> Option<Self> {
        let cell = |row: usize, column: &str, message: String| ProblemDto {
            row: u32::try_from(row).ok(),
            column: Some(column.to_owned()),
            field: None,
            message,
        };
        match error {
            FieldError::MissingCell { row, column } => {
                Some(cell(*row, column, "Required.".to_owned()))
            }
            FieldError::BadCell { row, column, error } => {
                Some(cell(*row, column, error.to_string()))
            }
            FieldError::NotUnique { row, column } => Some(cell(
                *row,
                column,
                "Already used in another row.".to_owned(),
            )),
            FieldError::DuplicateCell { row, column } => {
                Some(cell(*row, column, "Appears twice in the row.".to_owned()))
            }
            _ => None,
        }
    }
}

/// An error returned by every [`api`](crate) function and command.
///
/// Serialises as `{ "code": "not_found", "message": "..." }`. A refused plugin
/// field or setting write (`invalid`) also lists its `problems`, each with the
/// row and column it is in, so a table can mark the cell; the `message` then
/// puts them in words. Without problems the key is absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{code:?}: {message}")]
pub struct ApiError {
    /// What kind of failure this is.
    pub code: ErrorCode,
    /// A human-readable description.
    pub message: String,
    /// For a refused plugin value: each problem with its row and column.
    /// Empty (and absent from the JSON) for every other error.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<ProblemDto>,
}

impl ApiError {
    /// Builds an error with the given code.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        ApiError {
            code,
            message: message.into(),
            problems: Vec::new(),
        }
    }

    /// An [`ErrorCode::Invalid`] error that names where in a value each
    /// problem is.
    pub fn invalid_with_problems(message: impl Into<String>, problems: Vec<ProblemDto>) -> Self {
        ApiError {
            problems,
            ..Self::invalid(message)
        }
    }

    /// An [`ErrorCode::Invalid`] error.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Invalid, message)
    }

    /// An [`ErrorCode::Internal`] error.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }
}

impl From<CoreError> for ApiError {
    fn from(err: CoreError) -> Self {
        ApiError::invalid(err.to_string())
    }
}

impl From<StoreError> for ApiError {
    /// Maps a store error to a code:
    ///
    /// - missing item or todo: `not_found`;
    /// - no occurrence on the date: `not_an_occurrence`;
    /// - wrong item kind, bad range, empty text, an estimate outside 1 to 1440
    ///   minutes, a negative duration or empty type id (`InvalidInput`), a
    ///   todo move that makes a cycle or goes too deep, linking a todo that
    ///   has open subtasks and bad date arithmetic:
    ///   `invalid`, as are an entry that repeats a `unique` value and a full
    ///   collection (a missing entry is `not_found`);
    /// - a discarded undo step: `undo_failed`;
    /// - an undo of a step that is not the newest: `undo_superseded`;
    /// - everything else (SQLite failures, constraint violations the store
    ///   should have caught first, malformed stored rows, a newer schema):
    ///   `internal`.
    fn from(err: StoreError) -> Self {
        let code = match &err {
            StoreError::ItemNotFound(_)
            | StoreError::TodoNotFound(_)
            | StoreError::EntryNotFound { .. } => ErrorCode::NotFound,
            StoreError::NotAnOccurrence { .. } => ErrorCode::NotAnOccurrence,
            StoreError::NotASeries(_)
            | StoreError::IsASeries(_)
            | StoreError::NotDetached(_)
            | StoreError::InvalidUntil { .. }
            | StoreError::InvalidActual { .. }
            | StoreError::EmptyTodo
            | StoreError::InvalidEstimate(_)
            | StoreError::InvalidSplitThreshold(_)
            | StoreError::TodoCycle(_)
            | StoreError::TodoTooDeep(_)
            | StoreError::HasOpenChildren(_)
            | StoreError::InvalidInput { .. }
            | StoreError::InvalidPluginData(_)
            | StoreError::NotUnique { .. }
            | StoreError::CollectionFull { .. }
            | StoreError::InvalidBackupPath(_)
            | StoreError::Date(_) => ErrorCode::Invalid,
            StoreError::UndoFailed { .. } => ErrorCode::UndoFailed,
            StoreError::UndoSuperseded { .. } => ErrorCode::UndoSuperseded,
            StoreError::Sqlite(_)
            | StoreError::DatabaseTooOld
            | StoreError::NotADiurnaDatabase
            | StoreError::SearchRowMapRepair(_)
            | StoreError::SchemaTooNew { .. }
            | StoreError::MalformedRow { .. }
            | StoreError::MalformedValue { .. } => ErrorCode::Internal,
        };
        ApiError::new(code, err.to_string())
    }
}

impl From<FieldWriteError> for ApiError {
    /// A value the plugin's manifest does not allow is the caller's mistake:
    /// an unknown field, a field of the other phase, a wrong kind or a value
    /// out of bounds are all `invalid`.
    fn from(err: FieldWriteError) -> Self {
        let problems = match &err {
            FieldWriteError::Invalid { source, .. } => {
                ProblemDto::from_field_error(source).into_iter().collect()
            }
            // A ref cell in a table is marked where it is.
            FieldWriteError::MissingEntry { row: Some(_), .. } => {
                ProblemDto::from_missing_entry(&err).into_iter().collect()
            }
            _ => Vec::new(),
        };
        ApiError::invalid_with_problems(err.to_string(), problems)
    }
}

impl From<HostError> for ApiError {
    /// An unknown plugin is `not_found`; anything else the host refuses
    /// (it only does so for loading, which the app does at start) is
    /// `internal`.
    fn from(err: HostError) -> Self {
        let code = match &err {
            HostError::UnknownPlugin(_) => ErrorCode::NotFound,
            _ => ErrorCode::Internal,
        };
        ApiError::new(code, err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use diurna_sdk::prelude::*;

    use super::*;

    fn rows_field() -> FieldDef {
        FieldDef::setting(
            "climbs",
            Kind::rows()
                .column(ColumnDef::new("name", CellKind::text()).required())
                .column(ColumnDef::new("grade", Kind::number().range(1.0, 9.0)))
                .unique(["name"]),
        )
    }

    fn refused(rows: Vec<Row>) -> ApiError {
        let field = rows_field();
        let source = field.check(&FieldValue::Rows(rows)).unwrap_err();
        FieldWriteError::Invalid {
            key: "climbs".into(),
            source,
        }
        .into()
    }

    #[test]
    fn api_error_without_problems_serialises_as_code_and_message_only() {
        let json = serde_json::to_value(ApiError::invalid("bad")).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "code": "invalid", "message": "bad" })
        );
        let back: ApiError = serde_json::from_value(json).unwrap();
        assert!(back.problems.is_empty());
    }

    #[test]
    fn api_error_problems_are_row_column_message() {
        let error = ApiError::invalid_with_problems(
            "x",
            vec![ProblemDto {
                row: Some(2),
                column: None,
                field: None,
                message: "odd".into(),
            }],
        );
        assert_eq!(
            serde_json::to_value(&error).unwrap()["problems"],
            serde_json::json!([{ "row": 2, "column": null, "field": null, "message": "odd" }])
        );
    }

    #[test]
    fn api_error_missing_required_cell_names_row_and_column() {
        let error = refused(vec![
            Row::new().cell("name", CellValue::Text("a".into())),
            Row::new().cell("grade", CellValue::Number(3.0)),
        ]);
        assert_eq!(error.code, ErrorCode::Invalid);
        assert_eq!(
            error.problems,
            [ProblemDto {
                row: Some(1),
                column: Some("name".into()),
                field: None,
                message: "Required.".into()
            }]
        );
    }

    #[test]
    fn api_error_bad_cell_and_repeated_unique_value_name_their_cell() {
        let error = refused(vec![Row::new()
            .cell("name", CellValue::Text("a".into()))
            .cell("grade", CellValue::Number(12.0))]);
        assert_eq!(error.problems.len(), 1);
        assert_eq!(error.problems[0].row, Some(0));
        assert_eq!(error.problems[0].column.as_deref(), Some("grade"));
        assert!(error.problems[0].message.contains("above the maximum"));

        let error = refused(vec![
            Row::new().cell("name", CellValue::Text("a".into())),
            Row::new().cell("name", CellValue::Text("a".into())),
        ]);
        assert_eq!(error.problems[0].row, Some(1));
        assert_eq!(error.problems[0].message, "Already used in another row.");
    }

    #[test]
    fn api_error_value_level_failures_have_a_message_and_no_problems() {
        let field = FieldDef::setting("n", Kind::number().range(0.0, 1.0));
        let source = field.check(&FieldValue::Number(5.0)).unwrap_err();
        let error: ApiError = FieldWriteError::Invalid {
            key: "n".into(),
            source,
        }
        .into();
        assert!(error.problems.is_empty());
        assert!(
            error.message.contains("above the maximum"),
            "{}",
            error.message
        );
    }
}
