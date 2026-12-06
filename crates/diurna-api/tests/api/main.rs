//! The api's integration tests, in one binary (D95).
//!
//! Each module is a former test file of the app, from before the api moved
//! into this crate (D105): none needs Tauri, so `cargo test -p diurna-api`
//! runs them on a machine that cannot build the app. `cargo test -p diurna-api
//! --test api api_tools::` runs one module. One binary instead of one per
//! file saves a link per file and the disk it takes (D4). Add a module to this
//! list instead of a new file in `tests/`.
//!
//! - `common`: the store, clock, native plugins and helpers the modules share.
//!   The app's own test binary (`app/src-tauri/tests/app`) includes this file
//!   too, for the tests that need Tauri.
//! - `ui_version`: reads the UI's source, not the api; it lives here because
//!   it needs nothing of the app crate either.
//!
//! The modules share one process, so none may change process-wide state (the
//! environment, the current directory, a panic hook); a `static` a module
//! keeps for its own tests is fine.

mod common;

mod api_backup;
mod api_collections;
mod api_commands;
mod api_copy;
mod api_errors;
mod api_fill;
mod api_items;
mod api_log;
mod api_nights;
mod api_parsers;
mod api_plugins;
mod api_plugins_deferred;
mod api_plugins_delete;
mod api_plugins_files;
mod api_plugins_install_failure;
mod api_plugins_logs;
mod api_plugins_migrate;
mod api_plugins_warnings;
mod api_slash;
mod api_start_failure;
mod api_todos;
mod api_tools;
mod api_upgrade_command;
mod api_upgrade_differs;
mod ui_version;
