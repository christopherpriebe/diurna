use diurna_store::{latest_version, Store, StoreError};
use rusqlite::{params, Connection};

fn object_exists(conn: &Connection, kind: &str, name: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = ?1 AND name = ?2",
        [kind, name],
        |r| r.get::<_, i64>(0),
    )
    .unwrap()
        == 1
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    object_exists(conn, "table", name)
}

fn index_exists(conn: &Connection, name: &str) -> bool {
    object_exists(conn, "index", name)
}

fn row_count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

/// Whether the database accepts `sql` (a statement without parameters).
fn accepts(conn: &Connection, sql: &str) -> bool {
    conn.execute(sql, []).is_ok()
}

/// Whether the database rejects `sql` (a statement without parameters).
fn rejects(conn: &Connection, sql: &str) -> bool {
    !accepts(conn, sql)
}

/// Reads an integer pragma such as `user_version`.
fn pragma_int(conn: &Connection, name: &str) -> i64 {
    conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get(0))
        .unwrap()
}

/// The journal mode of the database file at `path`, read on a fresh
/// connection: `delete` unless a `Store` switched the file to WAL.
fn journal_mode(path: &std::path::Path) -> String {
    Connection::open(path)
        .unwrap()
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap()
}

/// A temporary directory and a database path inside it.
fn temp_db() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.db");
    (dir, path)
}

fn store_with_item() -> Store {
    let s = Store::open_in_memory().unwrap();
    s.conn()
        .execute(
            "INSERT INTO items (id, type_id, title, date, start_min, dur_min, recur)
             VALUES ('a', 'core/event', 'Gym', '2026-10-11', 1080, 60, 'daily')",
            [],
        )
        .unwrap();
    s
}

#[test]
fn reopening_keeps_the_data() {
    let (_dir, path) = temp_db();
    let v1 = {
        let s = Store::open(&path).unwrap();
        assert!(accepts(
            s.conn(),
            "INSERT INTO items (id, type_id, title, date, start_min, dur_min)
             VALUES ('a', 'core/block', 'Deep work', '2026-10-11', 540, 120)",
        ));
        s.schema_version().unwrap()
    };
    let s = Store::open(&path).unwrap();
    assert_eq!(s.schema_version().unwrap(), v1);
    assert_eq!(v1, latest_version());
    assert_eq!(row_count(s.conn(), "items"), 1, "data survives re-open");
}

#[test]
fn file_database_uses_wal_and_foreign_keys() {
    let (_dir, path) = temp_db();
    let s = Store::open(&path).unwrap();
    assert_eq!(journal_mode(&path), "wal");
    assert_eq!(pragma_int(s.conn(), "foreign_keys"), 1);
}

/// A database file as an older build left it: a nonzero `user_version` and no
/// Diurna application id.
fn old_build_database(path: &std::path::Path, user_version: u32) {
    let conn = Connection::open(path).unwrap();
    conn.execute_batch("CREATE TABLE items (id TEXT PRIMARY KEY NOT NULL);")
        .unwrap();
    conn.pragma_update(None, "user_version", user_version)
        .unwrap();
}

#[test]
fn store_opens_a_fresh_database_at_the_baseline() {
    let (_dir, path) = temp_db();
    let s = Store::open(&path).unwrap();
    assert_eq!(latest_version(), 1, "the baseline is schema version 1");
    assert_eq!(s.schema_version().unwrap(), 1);
    assert_eq!(pragma_int(s.conn(), "user_version"), 1);
    for t in [
        "items",
        "item_exceptions",
        "item_actuals",
        "item_fields",
        "item_notes",
        "plugin_settings",
        "dismissed_proposals",
        "todos",
        "todo_fill_skips",
        "collection_entries",
        "app_settings",
        "undo_steps",
        "undo_log",
        "undo_state",
        "search_fts",
        "search_fts_rows",
    ] {
        assert!(table_exists(s.conn(), t), "missing table {t}");
    }
    for i in [
        "item_actuals_date",
        "item_exceptions_date",
        "items_date",
        "search_fts_rows_ref",
        "todos_parent",
    ] {
        assert!(index_exists(s.conn(), i), "missing index {i}");
    }
    assert_eq!(row_count(s.conn(), "undo_state"), 1);
    drop(s);
    // Re-opening is a no-op.
    assert_eq!(Store::open(&path).unwrap().schema_version().unwrap(), 1);
}

#[test]
fn store_refuses_a_database_from_an_older_build() {
    // The versions an old chain went through, including 1, which the baseline
    // reuses: only the application id tells them apart.
    for version in [1, 2, 4, 8] {
        let (_dir, path) = temp_db();
        old_build_database(&path, version);
        let err = Store::open(&path).unwrap_err();
        assert!(
            matches!(err, StoreError::DatabaseTooOld),
            "version {version}: {err:?}"
        );
        assert_eq!(
            err.to_string(),
            "this database was made by an older build of Diurna; delete it to start fresh"
        );
        // Nothing was changed.
        let conn = Connection::open(&path).unwrap();
        assert_eq!(pragma_int(&conn, "user_version"), i64::from(version));
        assert!(!table_exists(&conn, "undo_state"));
    }
}

#[test]
fn store_refuses_a_diurna_database_below_the_baseline_as_too_old() {
    // Diurna's application id with a version below the baseline's: what a
    // database from before the next baseline bump will look like. It is
    // Diurna's own (too old), not someone else's.
    let (_dir, path) = temp_db();
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE items (id TEXT PRIMARY KEY NOT NULL);")
            .unwrap();
        conn.pragma_update(None, "application_id", 0x4455_524E_i32)
            .unwrap();
        conn.pragma_update(None, "user_version", 0).unwrap();
    }
    let err = Store::open(&path).unwrap_err();
    assert!(matches!(err, StoreError::DatabaseTooOld), "{err:?}");
    let conn = Connection::open(&path).unwrap();
    assert!(!table_exists(&conn, "undo_state"), "nothing was changed");
}

#[test]
fn store_refuses_someone_elses_database_and_leaves_it_alone() {
    // (application id, user version): another application's id, and a file
    // with tables but no header at all.
    let cases = [
        (0x1234_5678, 0),
        (0x1234_5678, 1),
        (-0x1234_5678, 3),
        (0, 0),
    ];
    for (application_id, version) in cases {
        let (_dir, path) = temp_db();
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE notes (id TEXT PRIMARY KEY NOT NULL);")
                .unwrap();
            conn.pragma_update(None, "application_id", application_id)
                .unwrap();
            conn.pragma_update(None, "user_version", version).unwrap();
        }
        let err = Store::open(&path).unwrap_err();
        assert!(
            matches!(err, StoreError::NotADiurnaDatabase),
            "id {application_id:#x}, version {version}: {err:?}"
        );
        assert!(!err.to_string().contains("older build"), "{err}");
        // Nothing was changed: no baseline, no WAL.
        let conn = Connection::open(&path).unwrap();
        assert!(!table_exists(&conn, "undo_state"));
        assert!(!table_exists(&conn, "items"));
        assert_eq!(
            journal_mode(&path),
            "delete",
            "id {application_id:#x}, version {version}"
        );
    }
}

#[test]
fn a_file_that_is_not_a_database_is_a_damaged_file() {
    let (_dir, path) = temp_db();
    std::fs::write(
        &path,
        b"these are notes, not a database, and long enough to have a header",
    )
    .unwrap();
    let err = Store::open(&path).unwrap_err();
    assert!(err.is_damaged_file(), "{err:?}");
}

#[test]
fn a_database_with_a_mangled_page_is_a_damaged_file() {
    let (_dir, path) = temp_db();
    {
        let store = Store::open(&path).unwrap();
        drop(store);
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "journal_mode", "DELETE").unwrap();
    }
    // Overwrite everything after the 100-byte header with garbage: the schema
    // page cannot be read.
    let mut bytes = std::fs::read(&path).unwrap();
    for byte in bytes.iter_mut().skip(100) {
        *byte = 0xA5;
    }
    std::fs::write(&path, bytes).unwrap();
    let err = Store::open(&path).unwrap_err();
    assert!(err.is_damaged_file(), "{err:?}");
}

#[test]
fn someone_elses_database_is_a_damaged_file_but_a_refused_build_is_not() {
    let (_dir, path) = temp_db();
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE notes (id TEXT);").unwrap();
        conn.pragma_update(None, "application_id", 0x1234_5678)
            .unwrap();
    }
    assert!(Store::open(&path).unwrap_err().is_damaged_file());

    let (_dir, old) = temp_db();
    old_build_database(&old, 4);
    assert!(!Store::open(&old).unwrap_err().is_damaged_file());
    assert!(!StoreError::SchemaTooNew {
        found: 99,
        supported: 1
    }
    .is_damaged_file());
}

#[test]
fn a_file_that_cannot_be_opened_is_not_a_damaged_file() {
    let (dir, _path) = temp_db();
    // A folder where the database should be: SQLite cannot open it, but there
    // is nothing wrong with any database.
    let err = Store::open(dir.path()).unwrap_err();
    assert!(!err.is_damaged_file(), "{err:?}");
    let missing = dir.path().join("no-such-folder").join("diurna.sqlite");
    assert!(!Store::open(missing).unwrap_err().is_damaged_file());
}

#[test]
fn an_empty_headerless_file_is_a_new_database() {
    // A zero-byte file and a file SQLite created but never wrote to.
    let (_dir, path) = temp_db();
    std::fs::write(&path, b"").unwrap();
    assert_eq!(Store::open(&path).unwrap().schema_version().unwrap(), 1);
}

#[test]
fn a_database_from_an_older_build_is_not_switched_to_wal() {
    let (_dir, path) = temp_db();
    old_build_database(&path, 4);
    assert!(Store::open(&path).is_err());
    assert_eq!(journal_mode(&path), "delete");
}

#[test]
fn newer_database_is_rejected() {
    let (_dir, path) = temp_db();
    drop(Store::open(&path).unwrap());
    Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", latest_version() + 1)
        .unwrap();
    assert!(matches!(
        Store::open(&path),
        Err(StoreError::SchemaTooNew { .. })
    ));
}

#[test]
fn schema_rejects_bad_exception_rows() {
    let s = store_with_item();
    let c = s.conn();
    let ins = |kind: &str, det: Option<&str>| {
        c.execute(
            "INSERT INTO item_exceptions (series_id, date, kind, detached_id) VALUES ('a', '2026-10-12', ?1, ?2)",
            params![kind, det],
        )
    };
    assert!(ins("bogus", None).is_err());
    assert!(ins("detached", None).is_err());
    assert!(ins("detached", Some("")).is_err());
    assert!(
        ins("skip", Some("x")).is_err(),
        "skip must not carry detached_id"
    );
    assert!(ins("skip", None).is_ok());
    // one exception per series + date
    assert!(ins("skip", None).is_err());
    assert!(accepts(
        c,
        "INSERT INTO item_exceptions VALUES ('a', '2026-10-13', 'detached', 'b')"
    ));
}

#[test]
fn schema_rejects_orphans_and_bad_fields() {
    let s = store_with_item();
    let c = s.conn();
    assert!(rejects(
        c,
        "INSERT INTO item_actuals VALUES ('missing', '2026-10-11', 1, 2)"
    ));
    assert!(rejects(
        c,
        "INSERT INTO item_actuals VALUES ('a', '2026-10-11', 100, 100)"
    ));
    assert!(accepts(
        c,
        "INSERT INTO item_actuals VALUES ('a', '2026-10-11', 100, 160)"
    ));
    assert!(rejects(
        c,
        "INSERT INTO item_actuals VALUES ('a', '2026-10-11', 100, 170)"
    ));

    let field = |date: Option<&str>, phase: &str, json: &str| {
        c.execute(
            "INSERT INTO item_fields VALUES ('a', ?1, 'p', 'k', ?2, ?3)",
            params![date, phase, json],
        )
    };
    assert!(field(None, "bogus", "1").is_err());
    assert!(field(None, "plan", "{not json").is_err());
    assert!(field(None, "plan", "1").is_ok());
    assert!(field(None, "plan", "2").is_err(), "null date still unique");
    assert!(field(Some("2026-10-11"), "plan", "2").is_ok());
    assert!(field(None, "actual", "3").is_ok());

    assert!(accepts(c, "INSERT INTO item_notes VALUES ('a', NULL, 'x')"));
    assert!(rejects(c, "INSERT INTO item_notes VALUES ('a', NULL, 'y')"));
    assert!(accepts(
        c,
        "INSERT INTO item_notes VALUES ('a', '2026-10-11', 'y')"
    ));
}

#[test]
fn schema_rejects_bad_items() {
    let s = Store::open_in_memory().unwrap();
    let c = s.conn();
    let ins = |id: &str, ty: &str, date: &str, start: i64| {
        c.execute(
            "INSERT INTO items (id, type_id, title, date, start_min, dur_min) VALUES (?1, ?2, 't', ?3, ?4, 30)",
            params![id, ty, date, start],
        )
    };
    assert!(ins("a", "core/event", "2026-10-11", 0).is_ok());
    assert!(
        ins("a", "core/event", "2026-10-11", 0).is_err(),
        "duplicate id"
    );
    assert!(ins("b", "", "2026-10-11", 0).is_err());
    assert!(ins("c", "core/event", "tomorrow", 0).is_err());
    assert!(ins("d", "core/event", "2026-10-11", -1).is_err());
    assert!(rejects(
        c,
        "INSERT INTO items (id, type_id, title, date, start_min, dur_min, running_date) VALUES ('e','core/event','t','2026-10-11',0,30,'2026-10-11')"
    ));
}

#[test]
fn schema_rejects_bad_todos_and_cascades() {
    let s = store_with_item();
    let c = s.conn();
    assert!(rejects(
        c,
        "INSERT INTO todos (id, text, done, block_id, block_date) VALUES ('t1', 'x', 2, NULL, NULL)"
    ));
    assert!(rejects(
        c,
        "INSERT INTO todos (id, text, done, block_id, block_date) VALUES ('t1', 'x', 0, 'nope', NULL)"
    ));
    c.execute(
        "INSERT INTO todos (id, text, done, block_id, block_date) VALUES ('t1', 'x', 0, 'a', '2026-10-11')",
        [],
    )
    .unwrap();
    c.execute("INSERT INTO item_notes VALUES ('a', NULL, 'x')", [])
        .unwrap();
    c.execute(
        "INSERT INTO item_actuals VALUES ('a', '2026-10-11', 1, 2)",
        [],
    )
    .unwrap();
    c.execute("DELETE FROM items WHERE id = 'a'", []).unwrap();
    for t in ["item_notes", "item_actuals"] {
        assert_eq!(row_count(c, t), 0, "{t} cascades");
    }
    let (block, date): (Option<String>, Option<String>) = c
        .query_row(
            "SELECT block_id, block_date FROM todos WHERE id = 't1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(block, None);
    assert_eq!(date, None, "block_date cleared with block_id");
}

#[test]
fn todo_block_columns_are_paired_and_dated() {
    let s = store_with_item();
    let c = s.conn();
    assert!(rejects(
        c,
        "INSERT INTO todos (id, text, done, block_id, block_date) VALUES ('t1', 'x', 0, 'a', NULL)"
    ));
    assert!(rejects(
        c,
        "INSERT INTO todos (id, text, done, block_id, block_date) VALUES ('t2', 'x', 0, NULL, '2026-10-11')"
    ));
    assert!(rejects(
        c,
        "INSERT INTO todos (id, text, done, block_id, block_date) VALUES ('t3', 'x', 0, 'a', 'soon')"
    ));
    assert!(accepts(
        c,
        "INSERT INTO todos (id, text, done, block_id, block_date) VALUES ('t4', 'x', 0, NULL, NULL)"
    ));
}

#[test]
fn item_source_is_nullable_without_default() {
    let s = store_with_item();
    let c = s.conn();
    let src: Option<String> = c
        .query_row("SELECT source FROM items WHERE id = 'a'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(src, None);
    let ins = |id: &str, src: &str| {
        c.execute(
            "INSERT INTO items (id, type_id, title, date, start_min, dur_min, source) VALUES (?1, 'core/event', 't', '2026-10-11', 0, 30, ?2)",
            params![id, src],
        )
    };
    assert!(ins("b", "").is_err());
    assert!(ins("c", "sleep:2026-10-11").is_ok());
    assert!(ins("d", "sleep:2026-10-11").is_ok(), "source is not unique");
    assert!(index_exists(c, "items_source"));
}

#[test]
fn items_have_no_notes_column() {
    let s = Store::open_in_memory().unwrap();
    assert!(s.conn().prepare("SELECT notes FROM items").is_err());
}

#[test]
fn only_one_item_runs_at_a_time() {
    let s = store_with_item();
    let c = s.conn();
    c.execute(
        "INSERT INTO items (id, type_id, title, date, start_min, dur_min) VALUES ('b','core/event','t','2026-10-11',0,30)",
        [],
    )
    .unwrap();
    let run = |id: &str| {
        c.execute(
            "UPDATE items SET running_date = '2026-10-11', running_since = 1000 WHERE id = ?1",
            [id],
        )
    };
    assert!(run("a").is_ok());
    assert!(run("b").is_err());
    c.execute(
        "UPDATE items SET running_date = NULL, running_since = NULL WHERE id = 'a'",
        [],
    )
    .unwrap();
    assert!(run("b").is_ok());
}

#[test]
fn schema_rejects_malformed_dates_and_recur() {
    let s = store_with_item();
    let c = s.conn();
    for sql in [
        "UPDATE items SET until = '2026-1-5' WHERE id = 'a'",
        "UPDATE items SET until = 'never' WHERE id = 'a'",
        "UPDATE items SET recur = 'monthly' WHERE id = 'a'",
        "UPDATE items SET recur = '' WHERE id = 'a'",
        "UPDATE items SET running_date = 'x', running_since = 1 WHERE id = 'a'",
        "INSERT INTO item_exceptions VALUES ('a', 'x', 'skip', NULL)",
        "INSERT INTO item_actuals VALUES ('a', 'x', 1, 2)",
        "INSERT INTO item_fields VALUES ('a', 'x', 'p', 'k', 'plan', '1')",
        "INSERT INTO item_notes VALUES ('a', 'x', 'n')",
    ] {
        assert!(rejects(c, sql), "should reject: {sql}");
    }
    for r in ["daily", "weekdays", "weekly"] {
        assert!(c
            .execute("UPDATE items SET recur = ?1 WHERE id = 'a'", [r])
            .is_ok());
    }
    assert!(accepts(
        c,
        "UPDATE items SET recur = NULL, until = '2026-12-31' WHERE id = 'a'"
    ));
}

#[test]
fn schema_rejects_orphan_exception_and_field_rows() {
    let s = store_with_item();
    let c = s.conn();
    assert!(rejects(
        c,
        "INSERT INTO item_exceptions VALUES ('nope', '2026-10-12', 'skip', NULL)"
    ));
    assert!(rejects(
        c,
        "INSERT INTO item_fields VALUES ('nope', NULL, 'p', 'k', 'plan', '1')"
    ));
    assert!(rejects(
        c,
        "INSERT INTO item_notes VALUES ('nope', NULL, 'n')"
    ));
    assert!(index_exists(c, "item_exceptions_detached"));
}

#[test]
fn schema_rejects_bad_settings() {
    let s = Store::open_in_memory().unwrap();
    let c = s.conn();
    assert!(rejects(
        c,
        "INSERT INTO plugin_settings VALUES ('p', 'k', 'oops{')"
    ));
    assert!(accepts(
        c,
        "INSERT INTO plugin_settings VALUES ('p', 'k', '[1]')"
    ));
    assert!(rejects(
        c,
        "INSERT INTO plugin_settings VALUES ('p', 'k', '[2]')"
    ));
    assert!(accepts(
        c,
        "INSERT INTO dismissed_proposals VALUES ('p', 'sleep:2026-10-11', 5)"
    ));
    assert!(rejects(
        c,
        "INSERT INTO dismissed_proposals VALUES ('p', 'sleep:2026-10-11', 6)"
    ));
}

#[test]
fn concurrent_first_open_creates_the_schema_once() {
    let (_dir, path) = temp_db();
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let p = path.clone();
            std::thread::spawn(move || Store::open(p).map(|s| s.schema_version().unwrap()))
        })
        .collect();
    for h in handles {
        assert_eq!(h.join().unwrap().unwrap(), latest_version());
    }
}

/// A first open syncs the disk several times while it holds the lock (the
/// switch to WAL, the baseline's commit, the checkpoint on close); on a slow
/// disk under load that took longer than the 5 s the busy timeout used to
/// allow, and a second opener failed with SQLITE_BUSY (D76).
#[test]
fn open_waits_out_a_lock_held_longer_than_a_slow_first_open() {
    let (_dir, path) = temp_db();
    let holder = Connection::open(&path).unwrap();
    holder.execute_batch("BEGIN EXCLUSIVE").unwrap();
    let held = std::time::Duration::from_secs(6);
    // Taken before the release is scheduled, so it cannot come after it.
    let started = std::time::Instant::now();
    let release = std::thread::spawn(move || {
        std::thread::sleep(held);
        holder.execute_batch("COMMIT").unwrap();
    });
    let store = Store::open(&path).unwrap();
    assert!(
        started.elapsed() >= held,
        "opened before the lock was released"
    );
    assert_eq!(store.schema_version().unwrap(), latest_version());
    release.join().unwrap();
}

/// A RESERVED lock lets the header check read, but the switch to WAL then
/// fails with SQLITE_BUSY without consulting the busy handler, so it is
/// `Store::open`'s own retry loop that has to wait (D76). It used to give up
/// after about 2 s.
#[test]
fn open_retries_the_wal_switch_while_another_connection_is_writing() {
    let (_dir, path) = temp_db();
    let holder = Connection::open(&path).unwrap();
    holder.execute_batch("BEGIN IMMEDIATE").unwrap();
    let held = std::time::Duration::from_secs(3);
    let started = std::time::Instant::now();
    let release = std::thread::spawn(move || {
        std::thread::sleep(held);
        holder.execute_batch("COMMIT").unwrap();
    });
    let store = Store::open(&path).unwrap();
    assert!(
        started.elapsed() >= held,
        "opened before the lock was released"
    );
    let mode: String = store
        .conn()
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    release.join().unwrap();
}

/// The long wait is for opening only: once open, a locked database fails
/// after the usual 5 s, so a command does not stall for half a minute (D76).
#[test]
fn an_open_store_waits_5_seconds_for_a_lock() {
    let (_dir, path) = temp_db();
    let store = Store::open(&path).unwrap();
    let ms: i64 = store
        .conn()
        .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ms, 5000);
}

// The core enums and the schema's CHECK constraints spell the same strings in
// two places. These tests tie them together, so adding a variant on one side
// without the other fails here instead of at runtime.

#[test]
fn every_core_rule_is_accepted_by_the_recur_check() {
    use diurna_core::Rule;

    let s = Store::open_in_memory().unwrap();
    for rule in [Rule::Daily, Rule::Weekdays, Rule::Weekly] {
        // Forces this list to be extended when `Rule` gains a variant.
        match rule {
            Rule::Daily | Rule::Weekdays | Rule::Weekly => {}
        }
        assert!(
            s.conn()
                .execute(
                    "INSERT INTO items (id, type_id, title, date, start_min, dur_min, recur)
                     VALUES (?1, 'core/event', 'x', '2026-10-11', 0, 60, ?1)",
                    [rule.as_str()],
                )
                .is_ok(),
            "recur check rejects {rule}"
        );
    }
    // And the check allows nothing else.
    assert!(!accepts(
        s.conn(),
        "INSERT INTO items (id, type_id, title, date, start_min, dur_min, recur)
         VALUES ('m', 'core/event', 'x', '2026-10-11', 0, 60, 'monthly')"
    ));
}

#[test]
fn every_core_exception_kind_is_accepted_by_the_kind_check() {
    use diurna_core::ExceptionKind;

    let s = store_with_item();
    let kinds = [ExceptionKind::Skip, ExceptionKind::Detached("b".into())];
    for (day, kind) in kinds.iter().enumerate() {
        match kind {
            ExceptionKind::Skip | ExceptionKind::Detached(_) => {}
        }
        let detached = match kind {
            ExceptionKind::Detached(id) => Some(id.as_str()),
            ExceptionKind::Skip => None,
        };
        assert!(
            s.conn()
                .execute(
                    "INSERT INTO item_exceptions (series_id, date, kind, detached_id)
                     VALUES ('a', ?1, ?2, ?3)",
                    params![format!("2026-10-{:02}", 12 + day), kind.as_str(), detached],
                )
                .is_ok(),
            "kind check rejects {}",
            kind.as_str()
        );
    }
}

/// The core bounds that the `todos` CHECKs repeat: the estimate range and the
/// priorities. The store validates the estimate in Rust against the core
/// constants, so a drift would turn into a database error at runtime.
#[test]
fn schema_checks_match_core_bounds() {
    use diurna_core::tasks::{Priority, TaskFields, MAX_ESTIMATE_MIN, MIN_ESTIMATE_MIN};
    use diurna_store::NewTask;

    let mut s = Store::open_in_memory().unwrap();
    let insert = |s: &Store, id: &str, column: &str, value: i64| {
        s.conn()
            .execute(
                &format!("INSERT INTO todos (id, text, {column}) VALUES (?1, 'x', ?2)"),
                params![id, value],
            )
            .is_ok()
    };

    // The estimate range: both ends in, one step beyond either end out.
    let (min, max) = (i64::from(MIN_ESTIMATE_MIN), i64::from(MAX_ESTIMATE_MIN));
    assert!(insert(&s, "e-min", "estimate_min", min));
    assert!(insert(&s, "e-max", "estimate_min", max));
    assert!(!insert(&s, "e-below", "estimate_min", min - 1));
    assert!(!insert(&s, "e-above", "estimate_min", max + 1));

    // Every priority the store writes is one the CHECK accepts, and the CHECK
    // allows nothing beyond them.
    let all = [Priority::Low, Priority::Normal, Priority::High];
    for p in all {
        // Forces this list to be extended when `Priority` gains a variant.
        match p {
            Priority::Low | Priority::Normal | Priority::High => {}
        }
        let fields = TaskFields {
            priority: Some(p),
            ..TaskFields::new("x")
        };
        s.add_task(&NewTask {
            fields,
            parent_id: None,
            link: None,
        })
        .unwrap();
    }
    let stored: Vec<i64> = s
        .conn()
        .prepare("SELECT DISTINCT priority FROM todos WHERE priority IS NOT NULL ORDER BY 1")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(stored, [0, 1, 2]);
    assert!(!insert(&s, "p-below", "priority", -1));
    assert!(!insert(&s, "p-above", "priority", 3));

    // The store refuses the same estimates itself, before SQLite does.
    for bad in [MIN_ESTIMATE_MIN - 1, MAX_ESTIMATE_MIN + 1] {
        let task = NewTask {
            fields: TaskFields {
                estimate_min: Some(bad),
                ..TaskFields::new("x")
            },
            parent_id: None,
            link: None,
        };
        assert!(matches!(
            s.add_task(&task),
            Err(StoreError::InvalidEstimate(m)) if m == bad
        ));
    }
}

#[test]
fn built_in_item_type_ids_are_valid_items() {
    use diurna_core::builtin::{BLOCK_TYPE_ID, EVENT_TYPE_ID};

    let s = Store::open_in_memory().unwrap();
    for (id, type_id) in [("event", EVENT_TYPE_ID), ("block", BLOCK_TYPE_ID)] {
        assert!(
            s.conn()
                .execute(
                    "INSERT INTO items (id, type_id, title, date, start_min, dur_min)
                     VALUES (?1, ?2, 'x', '2026-10-11', 0, 60)",
                    [id, type_id],
                )
                .is_ok(),
            "items rejects type id {type_id}"
        );
    }
}

/// The deepest parenthesis nesting in `sql`, ignoring string literals, quoted
/// identifiers and comments.
fn nesting_depth(sql: &str) -> usize {
    let mut depth = 0usize;
    let mut deepest = 0usize;
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' | '`' => {
                // Skip to the closing quote; a doubled quote is an escape and
                // simply reopens the literal.
                for next in chars.by_ref() {
                    if next == c {
                        break;
                    }
                }
            }
            '-' if chars.peek() == Some(&'-') => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        break;
                    }
                }
            }
            '(' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

/// Every statement the baseline schema holds must stay readable by
/// old SQLite versions: macOS's system SQLite (3.43) fails to open a database
/// whose schema nests subqueries about 30 deep ("parser stack overflow"), and
/// with it the `sqlite3` CLI, DB browsers and Python. The schema today nests
/// at most 3 parentheses deep; the bound leaves room for ordinary growth.
#[test]
fn every_schema_statement_is_shallow_enough_for_old_sqlite() {
    const MAX_NESTING: usize = 8;
    let s = Store::open_in_memory().unwrap();
    let mut stmt = s
        .conn()
        .prepare("SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL")
        .unwrap();
    let rows: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(
        rows.len() > 30,
        "the schema was not read: {} rows",
        rows.len()
    );
    for (name, sql) in rows {
        let depth = nesting_depth(&sql);
        assert!(
            depth <= MAX_NESTING,
            "{name} nests parentheses {depth} deep (limit {MAX_NESTING}); \
             old SQLite versions cannot parse it:\n{sql}"
        );
    }
}

#[test]
fn nesting_depth_ignores_literals_and_comments() {
    assert_eq!(nesting_depth("SELECT ((1)), (2)"), 2);
    assert_eq!(nesting_depth("SELECT '((((' -- (((\n, (1)"), 1);
    assert_eq!(nesting_depth("SELECT \"(((\" FROM t"), 0);
}

/// If a `sqlite3` binary is on the PATH (it is the system one on macOS, an
/// old version), a freshly created file must open and pass its integrity check. Skips
/// when there is none.
#[test]
fn baseline_file_opens_in_the_sqlite3_cli() {
    let (_dir, path) = temp_db();
    drop(Store::open(&path).unwrap());
    let output = match std::process::Command::new("sqlite3")
        .args(["-init", "/dev/null", "-batch", "-noheader", "-list"])
        .arg(&path)
        .arg("PRAGMA integrity_check; SELECT count(*) FROM todos;")
        .output()
    {
        Ok(output) => output,
        Err(_) => {
            eprintln!("skipped: no sqlite3 binary on the PATH");
            return;
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "sqlite3 failed: {stderr}");
    let version = std::process::Command::new("sqlite3")
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    assert_eq!(stdout.trim(), "ok\n0", "sqlite3 {version}: {stderr}");
    eprintln!("sqlite3 {version} opened the baseline file");
}
