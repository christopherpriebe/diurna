//! The app's integration tests, in one binary (D95).
//!
//! Each former test file is a module here, so `cargo test -p diurna-app --test
//! app <module>::` runs one of them. One binary instead of one per file saves
//! about 90 MB of `target/` and a link per file (D4: disk is tight). Add a
//! module to this list instead of a new file in `tests/`.
//!
//! Only the tests that need the app crate are here: Tauri's mock runtime, the
//! commands, the events, the `async` calls of `Db`, or the app's own
//! start-up wrappers. The others are in `crates/diurna-api/tests/api/`, which
//! runs on a machine that cannot build the app (D105).
//!
//! - `common`: the store, clock, native plugins and helpers the modules share.
//!   It is the file of `crates/diurna-api/tests/api/common/`, included by
//!   path, so that both binaries use one copy.
//! - `ipc_contract`: the contract test, and the harness, fixture and checks
//!   that `api_actual_by_hand`, `api_overhead_shows`, `api_plugins_flow` and
//!   `api_plugins_running` reuse.
//! - `running_ui`: support for `api_plugins_running`.
//!
//! The modules share one process, so none may change process-wide state (the
//! environment, the current directory, a panic hook); a `static` a module
//! keeps for its own tests is fine.

#[path = "../../../../crates/diurna-api/tests/api/common/mod.rs"]
mod common;
mod ipc_contract;
mod running_ui;

mod api_actual_by_hand;
mod api_capabilities;
mod api_db;
mod api_move_and_edit;
mod api_outside;
mod api_overhead_shows;
mod api_plugins_event;
mod api_plugins_flow;
mod api_plugins_running;
mod failed_start;
mod open_store;
mod window;
