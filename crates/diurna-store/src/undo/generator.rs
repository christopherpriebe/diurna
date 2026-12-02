//! Generator for the undo triggers of the baseline schema.
//!
//! [`undo_triggers_sql`] writes, for every table in [`LOGGED_TABLES`], the
//! three triggers that append the inverse of a change to `undo_log` while a
//! step is open. The schema runs it when it creates the baseline
//! ([`crate::schema`]). A test checks the triggers in the live schema against
//! the real tables without looking at this module, so a table or column added
//! to `baseline.sql` and not to the list below fails there.

/// A user table whose changes are logged.
struct LoggedTable {
    name: &'static str,
    /// Every column, in table order.
    columns: &'static [&'static str],
    /// Columns that identify a row, and whether each may be NULL (compared
    /// with `IS` instead of `=`).
    key: &'static [(&'static str, bool)],
}

/// The tables the triggers cover, with their columns as `baseline.sql` creates
/// them. `search_fts` and its row map `search_fts_rows` are derived data, and
/// `app_settings` holds preferences that are not calendar edits; all three are
/// left out.
const LOGGED_TABLES: &[LoggedTable] = &[
    LoggedTable {
        name: "items",
        columns: &[
            "id",
            "type_id",
            "title",
            "date",
            "start_min",
            "dur_min",
            "recur",
            "until",
            "source",
            "running_date",
            "running_since",
        ],
        key: &[("id", false)],
    },
    LoggedTable {
        name: "item_exceptions",
        columns: &["series_id", "date", "kind", "detached_id"],
        key: &[("series_id", false), ("date", false)],
    },
    LoggedTable {
        name: "item_actuals",
        columns: &["item_id", "date", "start_min", "end_min"],
        key: &[("item_id", false), ("date", false)],
    },
    LoggedTable {
        name: "item_fields",
        columns: &["item_id", "date", "plugin", "key", "phase", "value_json"],
        key: &[
            ("item_id", false),
            ("date", true),
            ("plugin", false),
            ("key", false),
            ("phase", false),
        ],
    },
    LoggedTable {
        name: "item_notes",
        columns: &["item_id", "date", "body"],
        key: &[("item_id", false), ("date", true)],
    },
    LoggedTable {
        name: "todos",
        columns: &[
            "id",
            "text",
            "done",
            "block_id",
            "block_date",
            "position",
            "due",
            "priority",
            "estimate_min",
            "done_at",
            "parent_id",
        ],
        key: &[("id", false)],
    },
    LoggedTable {
        name: "todo_fill_skips",
        columns: &["todo_id", "item_id", "date"],
        key: &[("todo_id", false), ("item_id", false), ("date", false)],
    },
    LoggedTable {
        name: "plugin_settings",
        columns: &["plugin", "key", "value_json"],
        key: &[("plugin", false), ("key", false)],
    },
    LoggedTable {
        name: "dismissed_proposals",
        columns: &["plugin", "key", "dismissed_at"],
        key: &[("plugin", false), ("key", false)],
    },
    LoggedTable {
        name: "collection_entries",
        columns: &["collection", "key", "plugin", "fields_json", "position"],
        key: &[("collection", false), ("key", false)],
    },
];

/// SQL that adds a trigger-side `undo_log` row with the SQL expression
/// `inverse` (which evaluates to the inverse statement's text), if a step is
/// open.
fn log_row(inverse: &str) -> String {
    format!(
        "INSERT INTO undo_log (step, sql)
         SELECT open_step, {inverse} FROM undo_state WHERE open_step IS NOT NULL;"
    )
}

/// `col = quote(<row>.col) AND ...` as a SQL expression building the text of
/// a `WHERE` clause that finds the row.
fn key_condition(table: &LoggedTable, row: &str) -> String {
    let parts: Vec<String> = table
        .key
        .iter()
        .map(|(col, nullable)| {
            let op = if *nullable { "IS" } else { "=" };
            format!("'{col} {op} ' || quote({row}.{col})")
        })
        .collect();
    parts.join(" || ' AND ' || ")
}

/// The three undo triggers of `table`: they append the inverse of each insert,
/// update and delete to `undo_log` while a step is open.
fn table_triggers(table: &LoggedTable) -> String {
    let name = table.name;
    let cols = table.columns.join(", ");

    let on_insert = log_row(&format!(
        "'DELETE FROM {name} WHERE ' || {}",
        key_condition(table, "NEW")
    ));

    let values: Vec<String> = table
        .columns
        .iter()
        .map(|c| format!("quote(OLD.{c})"))
        .collect();
    let on_delete = log_row(&format!(
        "'INSERT INTO {name} ({cols}) VALUES (' || {} || ')'",
        values.join(" || ', ' || ")
    ));

    let assignments: Vec<String> = table
        .columns
        .iter()
        .map(|c| format!("'{c} = ' || quote(OLD.{c})"))
        .collect();
    let changed: Vec<String> = table
        .columns
        .iter()
        .map(|c| format!("OLD.{c} IS NOT NEW.{c}"))
        .collect();
    let on_update = log_row(&format!(
        "'UPDATE {name} SET ' || {} || ' WHERE ' || {}",
        assignments.join(" || ', ' || "),
        key_condition(table, "NEW")
    ));

    format!(
        "
CREATE TRIGGER undo_{name}_insert AFTER INSERT ON {name}
BEGIN
    {on_insert}
END;
CREATE TRIGGER undo_{name}_delete AFTER DELETE ON {name}
BEGIN
    {on_delete}
END;
CREATE TRIGGER undo_{name}_update AFTER UPDATE ON {name}
WHEN {when}
BEGIN
    {on_update}
END;
",
        when = changed.join(" OR "),
    )
}

/// The undo triggers of every table in [`LOGGED_TABLES`], as one SQL script.
pub(crate) fn undo_triggers_sql() -> String {
    LOGGED_TABLES.iter().map(table_triggers).collect()
}
