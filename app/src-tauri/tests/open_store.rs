//! Opening the database at start-up: a database from an older build is
//! refused with a message that tells the user what to do (D66).

use diurna_app::{open_store, setup_error};

#[test]
fn open_store_creates_a_new_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    let store = open_store(&path).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        diurna_store::latest_version()
    );
}

#[test]
fn open_store_tells_the_user_to_delete_a_database_from_an_older_build() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE items (id TEXT); PRAGMA user_version = 8;")
            .unwrap();
    }
    let err = open_store(&path).expect_err("an old database is refused");
    // What Tauri prints when `setup` fails is the boxed error's `Display`: the
    // whole chain must be in it, not just the outermost context.
    let shown = setup_error(err).to_string();
    assert!(shown.contains(path.to_str().unwrap()), "{shown}");
    assert!(
        shown.contains("made by an older build of Diurna; delete it to start fresh"),
        "{shown}"
    );
}

#[test]
fn open_store_refuses_a_database_that_is_not_diurnas_without_saying_older_build() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("diurna.sqlite");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE notes (id TEXT); PRAGMA application_id = 305419896;")
            .unwrap();
    }
    let shown =
        setup_error(open_store(&path).expect_err("a foreign database is refused")).to_string();
    assert!(shown.contains("not one made by Diurna"), "{shown}");
    assert!(!shown.contains("older build"), "{shown}");
}

#[test]
fn setup_error_keeps_every_context_of_the_chain() {
    let err = anyhow::anyhow!("the reason").context("the outer step");
    // Plain `Display` of an anyhow error shows only the outermost context.
    assert_eq!(err.to_string(), "the outer step");
    assert_eq!(setup_error(err).to_string(), "the outer step: the reason");
}
