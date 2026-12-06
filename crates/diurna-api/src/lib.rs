//! The application API: plain functions over a [`Store`](diurna_store::Store)
//! and a [`Clock`], with serde DTOs and a serialisable [`ApiError`], plus the
//! plugin host and the data-folder start-up the desktop app and the command
//! line share.
//!
//! Nothing here knows about Tauri or windows, so it is tested with an
//! in-memory store and a [`FixedClock`]. The Tauri commands of the app crate
//! (`diurna_app::commands`) are one-line wrappers over these functions, and
//! each command has the api function of the same name: the layering is
//! `commands` (decode arguments, hop to a worker thread) to `api` (parse
//! strings, call the store, convert to DTOs) to `diurna_store` (SQL and undo).
//!
//! The crate has five more parts next to the api functions:
//!
//! - [`Db`]: the state a process shares between its threads: one store behind
//!   a mutex, the clock and the plugin host, with the blocking calls that
//!   take the locks in the right order, the recompute driver and the watcher.
//!   The app adds `async` wrappers (`DbAsync`); the command line calls it
//!   directly.
//! - [`plugin_host`]: the [`PluginHost`](plugin_host::PluginHost) (registry,
//!   scheduler, proposal cache, folder loading) and its recompute
//!   [`Driver`](plugin_host::Driver). [`builtin_host`] starts one.
//! - [`OutsideChanges`] and [`Watcher`]: noticing a commit by another process
//!   (the command line) through `PRAGMA data_version`, and the
//!   [`DATA_EVENT`] the app pushes then (D106).
//! - [`app_log`]: the app's own log file in the data folder (D86).
//! - [`data_dir`]: where the data folder is, the lock that keeps two
//!   processes out of it (D84) and the opening of the database in it (D66,
//!   D85).
//!
//! # Modules
//!
//! - [`dto`]: the serde types that cross the boundary, and the conversions
//!   to and from the store's types. Conventions are described there: dates
//!   are `"YYYY-MM-DD"` strings, times are integer minutes, fields are
//!   `snake_case`.
//! - Items, occurrences, actuals, timers, notes and duplication: see
//!   [`occurrences`], [`create_item`], [`edit_occurrence`], [`start_timer`],
//!   [`set_note`] and the functions next to them.
//! - Todos and the sidebar groups: [`add_todo`], [`link_todo`],
//!   [`todo_groups`] and friends; the split threshold ([`todo_settings`],
//!   [`set_todo_split_threshold`]).
//! - The todo fill: [`fill_plan`], [`apply_fill`], [`skip_fill`] and
//!   [`block_loads`], which propose, accept and decline links of todos to
//!   open blocks and report how full the blocks are.
//! - Search, undo and quick-add: [`search`], [`undo`], [`parse_readings`] and
//!   [`quick_add`]. A line that starts with `/` is a slash command
//!   ([`slash_commands`] lists them).
//! - Plugins: [`list_plugins`], proposals ([`accept_proposal`],
//!   [`dismiss_proposal`], [`edit_proposal`]), plugin fields and settings
//!   ([`set_plugin_field`], [`clear_plugin_field`], [`set_plugin_setting`],
//!   validated against the plugin's manifest) and the state the event carries ([`plugins_update`],
//!   [`plugin_state`]). These take a [`PluginHost`](crate::plugin_host::PluginHost).
//!   Managing them is [`plugin_manage`](self): [`set_plugin_enabled`],
//!   [`install_plugin`], [`uninstall_plugin`], [`plugin_logs`] and
//!   [`unloaded_plugins`].
//! - Collections: the entries plugins keep for the user
//!   ([`list_collection_entries`], [`put_collection_entry`],
//!   [`delete_collection_entry`], [`move_collection_entry`]), validated by the
//!   collection's field definitions, its `unique` fields and the plugin's
//!   validator.
//! - Commands: plugin commands from the palette ([`preview_command`],
//!   [`run_command`]): the plugin's edits are checked against the store and
//!   applied as one undo step (see `commands`). Quick-add also asks plugin
//!   parsers (see `parsers`, [`CORE_SCORE`]).
//! - The app itself: the theme ([`get_theme`], [`set_theme`]) and the data
//!   ([`data_info`], [`free_backup_path`], [`backup_db`]).
//! - [`Clock`] with [`SystemClock`] and [`FixedClock`]: "now" and the local
//!   time zone, which the store deliberately lacks.
//!
//! # Errors
//!
//! Every function returns [`ApiError`], `{ code, message }`, and the
//! `# Errors` sections of the functions use its [`ErrorCode`]s by their
//! serialised names: `not_found`, `not_an_occurrence`, `invalid`,
//! `undo_failed`, `undo_superseded` and `internal`. Anything that is the caller's mistake
//! (a malformed date, an unknown scope or rule, a wrong kind of item, a value
//! the store refuses such as a negative duration or an empty type id) is
//! `invalid`; `internal` is for failures the UI cannot
//! fix. Store errors are mapped in one place, `impl From<StoreError> for
//! ApiError`.
//!
//! # Examples
//!
//! ```
//! use diurna_api::{self as api, ErrorCode};
//! use diurna_store::Store;
//!
//! let store = Store::open_in_memory().expect("in-memory store");
//! let err = api::occurrences(&store, "tomorrow", "2026-10-11").unwrap_err();
//! assert_eq!(err.code, ErrorCode::Invalid);
//! ```

#![warn(missing_docs)]

mod app;
pub mod app_log;
mod calendar;
mod clock;
mod collections;
mod commands;
mod copy;
pub mod data_dir;
mod db;
pub mod dto;
mod edit_plan;
mod error;
mod fill;
mod nights;
mod outside;
// Public only for the IPC contract test (feature `test-support`).
#[cfg(feature = "test-support")]
pub mod parse;
#[cfg(not(feature = "test-support"))]
mod parse;
mod parsers;
pub mod plugin_host;
mod plugin_manage;
mod plugins;
mod retype;
mod slash;
pub mod start_failure;
mod startup;
mod todos;
mod tools;
mod upgrade;

pub use app::*;
pub use calendar::*;
pub use clock::{Clock, FixedClock, LocalTime, SystemClock};
pub use collections::*;
pub use commands::*;
pub use copy::{copy_days, copy_range};
pub use db::Db;
pub use error::{ApiError, ErrorCode, ProblemDto};
pub use fill::*;
pub use nights::{file_new_item, file_reading};
pub use outside::{OutsideChanges, Watcher, DATA_EVENT, WATCH_INTERVAL};
pub use parsers::CORE_SCORE;
pub use plugin_manage::*;
pub use plugins::*;
pub use retype::set_item_type;
pub use slash::slash_commands;
pub use startup::builtin_host;
pub use todos::*;
pub use tools::*;
pub use upgrade::*;
