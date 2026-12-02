//! Helpers shared by the integration tests of the store.
//!
//! Each test binary uses a different subset, so unused ones are allowed.
#![allow(dead_code)]

pub mod mutators;

use std::collections::BTreeMap;

use diurna_core::{Date, Rule};
use diurna_store::{NewItem, Store};
use rusqlite::{params, Connection};

/// Parses a `YYYY-MM-DD` date.
pub fn d(s: &str) -> Date {
    Date::parse(s).unwrap()
}

/// A one-off `core/event` item on `date`.
pub fn new_item(title: &str, date: &str, start_min: i32, dur_min: i32) -> NewItem {
    NewItem::one_off("core/event", title, d(date), start_min, dur_min)
}

/// A `core/event` series from `date` at 18:00 for an hour.
pub fn series(title: &str, date: &str, rule: Rule, until: Option<&str>) -> NewItem {
    NewItem {
        recur: Some(rule),
        until: until.map(d),
        ..new_item(title, date, 1080, 60)
    }
}

/// The `(item id, date)` the todo is linked to, if it is linked.
pub fn link_of(s: &Store, id: &str) -> Option<(String, String)> {
    let todo = s.get_todo(id).unwrap().expect("todo exists");
    todo.link.map(|l| (l.item_id, l.date.to_string()))
}

/// The date of the item's running timer, if one is running.
pub fn running_date(s: &Store, id: &str) -> Option<String> {
    s.get_item(id)
        .unwrap()
        .and_then(|i| i.running)
        .map(|t| t.date.to_string())
}

/// Inserts a plugin field row directly under an explicit `(plugin, key,
/// phase)`; a `None` date makes it an undated row. `value` is the raw
/// `value_json` text. Unlike [`Store::set_field`] this can create rows the
/// typed API never writes, such as the undated base a one-off holds after a
/// detach.
pub fn add_field_as(
    s: &Store,
    id: &str,
    date: Option<&str>,
    (plugin, key, phase): (&str, &str, &str),
    value: &str,
) {
    s.conn()
        .execute(
            "INSERT INTO item_fields (item_id, date, plugin, key, phase, value_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, date, plugin, key, phase, value],
        )
        .unwrap();
}

/// The item's plugin fields as `(date, value_json)`, null dates first.
pub fn fields(s: &Store, id: &str) -> Vec<(Option<String>, String)> {
    let mut stmt = s
        .conn()
        .prepare("SELECT date, value_json FROM item_fields WHERE item_id = ?1 ORDER BY date")
        .unwrap();
    let rows = stmt
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    rows.map(Result::unwrap).collect()
}

/// How many steps the undo history holds.
pub fn undo_step_count(s: &Store) -> i64 {
    s.conn()
        .query_row("SELECT COUNT(*) FROM undo_steps", [], |r| r.get(0))
        .unwrap()
}

/// Every row of every table, keyed by table name, as sorted rows of
/// `quote()`d cells. See [`snapshot`].
pub type Snapshot = BTreeMap<String, Vec<String>>;

/// The first column of every row `sql` returns, as strings.
fn strings(conn: &Connection, sql: &str) -> Vec<String> {
    conn.prepare(sql)
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// The tables an undo step must restore, read from `sqlite_master` so a new
/// table is covered the day it is added: every table except the undo
/// bookkeeping (`undo_*`), SQLite's own, the FTS5 shadow tables and the search
/// row map (`search_fts_*`; the index itself, `search_fts`, is included and
/// read through its columns) and `app_settings`, whose preferences are
/// deliberately not undoable. The row map `search_fts_rows` is excluded on
/// purpose: it is derived data without undo triggers, and its rowids change
/// when undo replays the search triggers. [`assert_search_row_map`] checks it
/// instead.
pub fn snapshot_tables(conn: &Connection) -> Vec<String> {
    strings(
        conn,
        "SELECT name FROM sqlite_master
         WHERE type = 'table' AND name NOT LIKE 'search\\_fts\\_%' ESCAPE '\\'
           AND name NOT LIKE 'undo\\_%' ESCAPE '\\' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'
           AND name <> 'app_settings'
         ORDER BY name",
    )
}

/// `(rowid, kind, ref_id, day)` of every row of `table`, ordered by rowid.
pub fn search_index_map(
    conn: &Connection,
    table: &str,
) -> Vec<(i64, String, String, Option<String>)> {
    conn.prepare(&format!(
        "SELECT rowid, kind, ref_id, day FROM {table} ORDER BY rowid"
    ))
    .unwrap()
    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

/// Asserts that the search row map mirrors the search index row for row: the
/// same `(rowid, kind, ref_id, day)` in `search_fts` and `search_fts_rows`.
pub fn assert_search_row_map(conn: &Connection) {
    assert_eq!(
        search_index_map(conn, "search_fts"),
        search_index_map(conn, "search_fts_rows"),
        "search_fts_rows differs from search_fts"
    );
}

/// Every user table plus the search index, as sorted rows of `quote()`d cells,
/// so two snapshots are equal exactly when the database content is. Also
/// asserts that no undo step is left open and that the search row map
/// mirrors the index ([`assert_search_row_map`]).
pub fn snapshot(s: &Store) -> Snapshot {
    let conn = s.conn();
    assert_search_row_map(conn);
    let mut out = BTreeMap::new();
    for table in snapshot_tables(conn) {
        let columns = strings(
            conn,
            &format!("SELECT name FROM pragma_table_info('{table}')"),
        );
        assert!(!columns.is_empty(), "{table} has no columns");
        let row = columns
            .iter()
            .map(|c| format!("quote({c})"))
            .collect::<Vec<_>>()
            .join(" || '|' || ");
        let rows = strings(conn, &format!("SELECT {row} FROM {table} ORDER BY 1"));
        out.insert(table, rows);
    }
    let open: Option<i64> = conn
        .query_row("SELECT open_step FROM undo_state", [], |r| r.get(0))
        .unwrap();
    assert_eq!(open, None, "no step may stay open");
    out
}
