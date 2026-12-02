//! Unit tests that keep the undo triggers tied to the real schema.

use rusqlite::{Connection, OptionalExtension};

use super::ReplayError;
use crate::Store;

/// Names of the user tables in the live schema, read from `sqlite_master`
/// (everything except the FTS tables, the undo bookkeeping, SQLite's own and
/// `app_settings`, whose preferences are deliberately not undoable). The
/// search row map `search_fts_rows` is left out on purpose too: it is derived
/// data without undo triggers, and its rowids change when undo replays the
/// search triggers.
fn user_tables(conn: &Connection) -> Vec<String> {
    conn.prepare(
        "SELECT name FROM sqlite_master
         WHERE type = 'table' AND name NOT LIKE 'search\\_fts%' ESCAPE '\\'
           AND name NOT LIKE 'undo\\_%' ESCAPE '\\' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'
           AND name <> 'app_settings'
         ORDER BY name",
    )
    .unwrap()
    .query_map([], |r| r.get(0))
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

/// The text of the trigger called `name`, if it exists.
fn trigger_sql(conn: &Connection, name: &str) -> Option<String> {
    conn.query_row(
        "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = ?1",
        [name],
        |r| r.get(0),
    )
    .optional()
    .unwrap()
}

/// Every user table in the live schema has its three undo triggers, and the
/// delete and update triggers save every column the table has. Reads only the
/// database, not the generator, so a table or column added to the baseline
/// without a matching entry in the generator fails here.
#[test]
fn undo_triggers_cover_every_column_of_every_table() {
    let store = Store::open_in_memory().unwrap();
    let conn = store.conn();
    let tables = user_tables(conn);
    assert!(!tables.is_empty());

    for table in &tables {
        let columns: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info(?1) ORDER BY cid")
            .unwrap()
            .query_map([table], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for event in ["insert", "update", "delete"] {
            let name = format!("undo_{table}_{event}");
            let sql = trigger_sql(conn, &name).unwrap_or_else(|| panic!("missing trigger {name}"));
            if event == "insert" {
                continue;
            }
            for column in &columns {
                assert!(
                    sql.contains(&format!("quote(OLD.{column})")),
                    "{name} does not save column {column}"
                );
            }
        }
    }
}

/// Only a constraint violation means the step no longer applies; any other
/// SQLite failure keeps the step so that undo can be retried.
#[test]
fn replay_errors_are_classified_by_sqlite_code() {
    use rusqlite::ffi;

    let failure = |code| rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
    for code in [
        ffi::SQLITE_CONSTRAINT,
        ffi::SQLITE_CONSTRAINT_FOREIGNKEY,
        ffi::SQLITE_CONSTRAINT_PRIMARYKEY,
    ] {
        assert!(
            matches!(
                ReplayError::classify(failure(code)),
                ReplayError::Unreplayable(_)
            ),
            "code {code} should discard the step"
        );
    }
    for code in [
        ffi::SQLITE_FULL,
        ffi::SQLITE_IOERR,
        ffi::SQLITE_NOMEM,
        ffi::SQLITE_INTERRUPT,
        ffi::SQLITE_CORRUPT,
        ffi::SQLITE_BUSY,
    ] {
        assert!(
            matches!(ReplayError::classify(failure(code)), ReplayError::Other(_)),
            "code {code} should keep the step"
        );
    }
    assert!(matches!(
        ReplayError::classify(rusqlite::Error::QueryReturnedNoRows),
        ReplayError::Other(_)
    ));
}

/// Raw changes to `plugin_settings` and `dismissed_proposals` are covered
/// too, not only the typed mutators (`set_setting`, `dismiss_proposal` and
/// the like): with a step open they are logged and one undo reverts them.
#[test]
fn undo_covers_plugin_settings_and_dismissed_proposals() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .conn()
        .execute_batch(
            "INSERT INTO plugin_settings (plugin, key, value_json) VALUES ('p', 'a', '1'), ('p', 'b', '2');
             INSERT INTO dismissed_proposals (plugin, key, dismissed_at) VALUES ('p', 'x', 1), ('p', 'y', 2);",
        )
        .unwrap();
    let dump = |s: &Store| -> Vec<String> {
        s.conn()
            .prepare(
                "SELECT 's' || plugin || key || value_json FROM plugin_settings
                 UNION ALL SELECT 'd' || plugin || key || dismissed_at FROM dismissed_proposals
                 ORDER BY 1",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let before = dump(&store);

    store
        .conn()
        .execute_batch(
            "INSERT INTO undo_steps (label) VALUES ('Raw change');
             UPDATE undo_state SET open_step = last_insert_rowid();
             INSERT INTO plugin_settings (plugin, key, value_json) VALUES ('p', 'c', '3');
             UPDATE plugin_settings SET value_json = '\"it''s\"' WHERE key = 'a';
             DELETE FROM plugin_settings WHERE key = 'b';
             INSERT INTO dismissed_proposals (plugin, key, dismissed_at) VALUES ('p', 'z', 3);
             UPDATE dismissed_proposals SET dismissed_at = 99 WHERE key = 'x';
             DELETE FROM dismissed_proposals WHERE key = 'y';
             UPDATE undo_state SET open_step = NULL;",
        )
        .unwrap();
    assert_ne!(dump(&store), before);

    let undone = store.undo().unwrap().unwrap();
    assert_eq!(undone.label, "Raw change");
    assert_eq!(dump(&store), before);
    assert_eq!(store.undo().unwrap(), None);
}
