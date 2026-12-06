//! The managed state that commands use: store calls run on a worker thread.

use crate::common::*;
use diurna_app::api::{self, ErrorCode};
use diurna_app::commands::DbAsync;
use tauri::async_runtime::block_on;

#[test]
fn api_db_runs_store_calls_off_the_caller_thread() {
    let db = db();
    let caller = std::thread::current().id();
    let (id, worker) = block_on(db.run(move |s, _| {
        let id = api::create_item(s, event("Run", "2026-10-11", 420, 45))?;
        Ok((id, std::thread::current().id()))
    }))
    .unwrap();
    assert_ne!(caller, worker);

    let title = block_on(db.run(move |s, _| Ok(api::get_item(s, &id)?.map(|i| i.title)))).unwrap();
    assert_eq!(title.as_deref(), Some("Run"));
}

#[test]
fn api_db_survives_a_panicking_call() {
    let db = db();
    let failed = block_on(db.run::<(), _>(|_, _| panic!("boom")));
    assert_code(failed, ErrorCode::Internal);
    // The mutex is poisoned, but the store is still usable.
    let todos = block_on(db.run(|s, _| api::list_todos(s))).unwrap();
    assert!(todos.is_empty());
}

#[test]
fn api_db_passes_the_clock_to_calls() {
    let db = db();
    let groups = block_on(db.run(|s, c| api::todo_groups(s, c))).unwrap();
    assert_eq!(groups.open_count, 0);
}
