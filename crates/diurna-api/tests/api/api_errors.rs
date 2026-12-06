//! How store and core errors cross the boundary.

use crate::common::*;
use diurna_api::{self as api, ApiError, ErrorCode};
use diurna_core::Rule;
use diurna_store::StoreError;

#[test]
fn api_error_serialises_as_code_and_message() {
    let err = ApiError::new(ErrorCode::NotAnOccurrence, "nope");
    assert_eq!(
        serde_json::to_value(&err).unwrap(),
        serde_json::json!({"code": "not_an_occurrence", "message": "nope"})
    );
    let back: ApiError = serde_json::from_str(r#"{"code":"undo_failed","message":"x"}"#).unwrap();
    assert_eq!(back.code, ErrorCode::UndoFailed);
}

#[test]
fn api_error_not_found() {
    let mut s = store();
    assert_code(api::delete_item(&mut s, "missing"), ErrorCode::NotFound);
    assert_code(
        api::update_item(&mut s, "missing", rename("x")),
        ErrorCode::NotFound,
    );
    assert_code(
        api::set_todo_done(&mut s, &clock(), "missing", true),
        ErrorCode::NotFound,
    );
    assert_code(
        api::start_timer(&mut s, &clock(), "missing", "2026-10-11"),
        ErrorCode::NotFound,
    );
}

#[test]
fn api_error_not_an_occurrence() {
    let mut s = store();
    let id = api::create_item(&mut s, event("Run", "2026-10-11", 420, 45)).unwrap();
    assert_code(
        api::set_actual(&mut s, &id, "2026-10-12", 420, 450),
        ErrorCode::NotAnOccurrence,
    );
    assert_code(
        api::duplicate(&mut s, &id, "2026-10-12", "2026-10-13"),
        ErrorCode::NotAnOccurrence,
    );
}

#[test]
fn api_error_invalid_input() {
    let host = diurna_api::plugin_host::PluginHost::new(0).unwrap();
    let mut s = store();
    let one_off = api::create_item(&mut s, event("Run", "2026-10-11", 420, 45)).unwrap();

    // Malformed and impossible dates.
    assert_code(
        api::occurrences(&s, "tomorrow", "2026-10-11"),
        ErrorCode::Invalid,
    );
    assert_code(
        api::occurrences(&s, "2026-02-30", "2026-03-01"),
        ErrorCode::Invalid,
    );
    assert_code(
        api::create_item(&mut s, event("x", "11/10/2026", 0, 10)),
        ErrorCode::Invalid,
    );
    assert_code(
        api::parse_readings(&s, &host, &clock(), "gym", "nope"),
        ErrorCode::Invalid,
    );
    // Wrong kind of item for the operation.
    assert_code(
        api::skip(&mut s, &one_off, "2026-10-11"),
        ErrorCode::Invalid,
    );
    assert_code(
        api::set_until(&mut s, &one_off, Some("2026-10-20")),
        ErrorCode::Invalid,
    );
    // Bad ranges and values.
    let series_id =
        api::create_item(&mut s, series("Gym", "2026-10-05", Rule::Daily, None)).unwrap();
    assert_code(
        api::set_until(&mut s, &series_id, Some("2026-10-01")),
        ErrorCode::Invalid,
    );
    assert_code(
        api::set_actual(&mut s, &one_off, "2026-10-11", 500, 500),
        ErrorCode::Invalid,
    );
    assert_code(api::add_todo(&mut s, "   "), ErrorCode::Invalid);
    // A value the store refuses (a negative duration) is the caller's mistake.
    assert_code(
        api::create_item(&mut s, event("Neg", "2026-10-11", 0, -5)),
        ErrorCode::Invalid,
    );
}

#[test]
fn api_error_internal_for_corrupt_rows() {
    let s = store();
    // Passes the schema's shape check but is not a real day.
    s.conn()
        .execute(
            "INSERT INTO items (id, type_id, title, date, start_min, dur_min)
             VALUES ('bad', 'core/event', 'Bad', '2026-13-45', 0, 10)",
            [],
        )
        .unwrap();
    let err = assert_code(api::get_item(&s, "bad"), ErrorCode::Internal);
    assert!(err.message.contains("bad"), "{}", err.message);
}

#[test]
fn api_error_mapping_covers_the_remaining_store_errors() {
    let schema = StoreError::SchemaTooNew {
        found: 9,
        supported: 4,
    };
    assert_eq!(ApiError::from(schema).code, ErrorCode::Internal);
    assert_eq!(
        ApiError::from(StoreError::DatabaseTooOld).code,
        ErrorCode::Internal
    );
    assert_eq!(
        ApiError::from(StoreError::NotADiurnaDatabase).code,
        ErrorCode::Internal
    );
    let sqlite = StoreError::Sqlite(rusqlite::Error::QueryReturnedNoRows);
    assert_eq!(ApiError::from(sqlite).code, ErrorCode::Internal);
    assert_eq!(
        ApiError::from(StoreError::TodoNotFound("t".into())).code,
        ErrorCode::NotFound
    );
    assert_eq!(
        ApiError::from(StoreError::NotASeries("i".into())).code,
        ErrorCode::Invalid
    );
    assert_eq!(
        ApiError::from(StoreError::IsASeries("i".into())).code,
        ErrorCode::Invalid
    );
    assert_eq!(
        ApiError::from(StoreError::NotDetached("i".into())).code,
        ErrorCode::Invalid
    );
    assert_eq!(
        ApiError::from(StoreError::InvalidPluginData("x".into())).code,
        ErrorCode::Invalid
    );
    let malformed = StoreError::MalformedValue {
        table: "item_fields",
        key: "i".into(),
        detail: "d".into(),
    };
    assert_eq!(ApiError::from(malformed).code, ErrorCode::Internal);
    assert_eq!(
        ApiError::from(StoreError::EmptyTodo).code,
        ErrorCode::Invalid
    );
    for tree_error in [
        StoreError::TodoCycle("t".into()),
        StoreError::TodoTooDeep("t".into()),
        StoreError::HasOpenChildren("t".into()),
    ] {
        assert_eq!(ApiError::from(tree_error).code, ErrorCode::Invalid);
    }
    let undo = StoreError::UndoFailed {
        label: "Edit item".into(),
        source: rusqlite::Error::QueryReturnedNoRows,
    };
    assert_eq!(ApiError::from(undo).code, ErrorCode::UndoFailed);
    let superseded = StoreError::UndoSuperseded { step: 3 };
    assert_eq!(ApiError::from(superseded).code, ErrorCode::UndoSuperseded);
}

#[test]
fn api_error_invalid_estimate_is_invalid() {
    let err = ApiError::from(StoreError::InvalidEstimate(0));
    assert_eq!(err.code, ErrorCode::Invalid);
}

#[test]
fn api_error_constraint_bug_is_internal_not_invalid() {
    // A constraint violation that the store's own checks did not catch is a
    // bug, not bad input: it must not be shown as the caller's mistake.
    let violation = rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE),
        Some("UNIQUE constraint failed: items.id".into()),
    );
    assert_eq!(
        ApiError::from(StoreError::Sqlite(violation)).code,
        ErrorCode::Internal
    );
    // Typed input errors stay `invalid`.
    let typed = StoreError::InvalidInput {
        field: "dur_min",
        reason: "must not be negative",
    };
    assert_eq!(ApiError::from(typed).code, ErrorCode::Invalid);
}
