//! The Diurna desktop app: Tauri commands, events and the window over `diurna-api`.
//!
//! The backend has three layers, each calling only the one below it (plus the
//! plugin host, see below):
//!
//! 1. [`commands`] are the `#[tauri::command]` handlers, one-line wrappers
//!    that decode arguments and run the matching `api` function on a worker
//!    thread. The managed state is [`Db`] (from `diurna-api`, with the
//!    `async` calls of [`db::DbAsync`]).
//! 2. [`api`] (the `diurna-api` crate, re-exported) is the testable core: plain functions over a `Store` and a
//!    [`Clock`](api::Clock), with serde DTOs ([`api::dto`]) and one
//!    serialisable error ([`ApiError`](api::ApiError), `{ code, message }`).
//!    It parses the string-typed arguments (dates, scopes, repeat rules) and
//!    converts store types into DTOs.
//! 3. `diurna_store` owns SQLite, the undo log and the recurrence logic over
//!    `diurna_core`. It has no clock and no time zone.
//!
//! The [`Clock`](api::Clock) is the one piece of the outside world the api
//! needs: "now" and the local time zone, for timers, "today" in the todo
//! lists and search, and the quick-add parser. [`run`] installs the
//! [`SystemClock`]; tests use a
//! [`FixedClock`](api::FixedClock).
//!
//! # Plugins
//!
//! [`Db`] also holds the [`PluginHost`](plugin_host::PluginHost): the registry
//! with the built-in plugins (registered at start-up), the proposal cache, the
//! scheduler and the timing cache behind the registry. Commands that change
//! items or settings report the item types they touched to the scheduler
//! ([`db::DbAsync::run_changing`]); a driver thread ([`plugin_host::Driver`]) wakes when
//! the scheduler says a batch is due (150 ms of quiet, at most 1 s after the
//! first change), runs it under the store lock and pushes the result as the
//! `plugins:update` event ([`events`]). Everything is marked dirty at start,
//! when a plugin is re-enabled and when the day changes. The module docs of
//! [`plugin_host`] describe the locking.
//!
//! # The app log
//!
//! [`app_log`] writes `logs/diurna.log` in the data folder (D86): a failed
//! start, failed recomputes with their count and retry time, the recovery, and
//! a failed daily backup. It rotates at 1 MiB and never fails its caller.
//!
//! # Threading
//!
//! The store is opened at startup in `diurna.sqlite` in the data folder (the app
//! data directory, with `-dev` added to its name in a debug build, D84) and held
//! in managed state as `Mutex<Store>` (inside [`Db`]). Commands
//! are `async` and run the store call with
//! `tauri::async_runtime::spawn_blocking`, so neither the UI thread nor the
//! async executor ever waits on SQLite. (Synchronous commands run on the main
//! thread in Tauri 2, which is why they are not used.) The plugin driver is
//! one more thread; a recompute holds the store lock while it runs, so a
//! command that writes waits for it (milliseconds with the built-ins).
//!
//! A second thread, the watcher ([`api::Watcher`], D106), looks once a second
//! at SQLite's `data_version`: when another process (the `diurna` command
//! line) committed, it marks the plugins dirty, refreshes the preset names and
//! pushes the `data:changed` event ([`events::push_data_changed`]) so that the
//! UI reloads what it shows. (D55's command token carries the same version.)
//!
//! Start-up is in two parts (D97). `setup` opens the store, starts the host
//! with the built-ins (switched off as saved, upgraded), starts the driver and
//! opens the window. Today's backup (D85) and the WASM plugins of the plugins
//! folder come after, on a plain thread ([`Db::load_plugins_at_start`]): the
//! backup first, so it predates any plugin's migration, then
//! [`Db::load_plugins_folder`], which compiles them without any lock,
//! then registers them and upgrades what they stored under the store lock, and
//! the driver reports the new plugin list in a `plugins:update`. Until then
//! the app runs with the built-ins, and a command that names a plugin not
//! loaded yet is `not_found`, and `copy_days` and `copy_range` wait (`invalid`)
//! until the folder has loaded.
//!
//! A failed start never makes `setup` fail (Tauri would panic and a bundled
//! app would vanish): the error goes to stderr and the app log, and a native
//! dialog (`tauri-plugin-dialog`) says what is wrong (D129, [`failed_start`]).
//! Diurna already running (D84) is an "OK" that ends the process; a refused
//! or damaged database offers "Move it aside and start fresh", which moves the
//! file into `backups/` and starts again on a new database; anything else is
//! the error and where the log is, with "Quit".
//!
//! # Conventions
//!
//! Commands and their arguments are `snake_case` on the JavaScript side too
//! (`invoke("edit_occurrence", { item_id, date, scope, edit })`). Dates are
//! `"YYYY-MM-DD"`, times are integer minutes from local midnight, instants
//! are epoch milliseconds. Errors reject with `{ code, message }` where code
//! is one of `not_found`, `not_an_occurrence`, `invalid`, `undo_failed`,
//! `undo_superseded`, `internal`. Optional arguments are `null` or omitted. Values that are
//! strings by convention are validated by the api, so a bad one rejects with
//! `invalid`: dates, the edit `scope` (`"this"`, `"future"`, `"all"`) and
//! repeat rules (`"daily"`, `"weekdays"`, `"weekly"`). Failures to decode the
//! arguments themselves (a missing argument, a wrong JSON type) are rejected by
//! Tauri before any of this code runs, with a plain string instead of
//! `{ code, message }`.
//!
//! # Contract with the UI
//!
//! `ui/src/lib/api/contract.json` lists every command with the exact argument
//! object the UI sends. The UI's `client.test.ts` checks the api client against
//! it and `tests/app/ipc_contract/` sends the same objects through Tauri's IPC
//! dispatch into [`invoke_handler`], so the two sides cannot drift apart.
//!
//! ## Adding to the contract
//!
//! Each step names the file whose test fails until it is done; the compiler
//! points at most of them.
//!
//! - **A command**: the function in `crates/diurna-api/src/`, its wrapper in
//!   `src/commands.rs` and a line in `register_commands!` below; an entry in
//!   `contract.json` `commands` (`args` with every field of every input
//!   object, and `result`); the `Api` method in `ui/src/lib/api/client.ts` and
//!   `types.ts`; the two UI tables that list every `Api` method (`RESULTS` in
//!   `contract.test.ts`, `CALLS` in `client.test.ts`); the demo backend in
//!   `ui/src/demo/`. If the seed gives it nothing to return, extend
//!   `tests/app/ipc_contract/harness.rs` (`seed_for`).
//! - **A result DTO**: the struct in `crates/diurna-api/src/dto*.rs` (it must derive
//!   `Deserialize`; for `flatten` or an internal tag see
//!   `tests/app/ipc_contract/reflect.rs`); the type in `types.ts`; `contract.json`
//!   `types` with one `fields` entry per serialised field, each a type
//!   expression (`?` for `Option`, `[]` for `Vec`); the `Named` table, a
//!   shape and an `of<..>()` helper in `contract.test.ts`; the Rust type in
//!   `reflect.rs` `roots`. Every nullable or array field must be non-null or
//!   non-empty in some result: extend the seed or `extras` in
//!   `tests/app/ipc_contract/mod.rs`, or list it with a reason in `uncovered`.
//! - **A string enum**: the Rust enum with an exhaustive `variants!` list in
//!   `tests/app/ipc_contract/enums.rs`; `contract.json` `enums`; the union in
//!   `types.ts` and `ENUMS` in `contract.test.ts`; a root in `reflect.rs` if
//!   a result field has it. A field must name it, or `enum_uses` says why
//!   not.
//! - **A `FieldValue` or `FieldKind` variant**: the `rows!` table in
//!   `enums.rs` (`field_value_samples`, `field_kind_samples`) fails to compile
//!   until it has a row; then `contract.json` `field_values` / `field_kinds`
//!   and `FIELD_VALUES` / `FIELD_KINDS` in `contract.test.ts`; the UI's union
//!   in `types.ts`.
//!
//! # Commands
//!
//! Items and occurrences: `occurrences(from, to)`, `get_item(id)`,
//! `running_item()`, `create_item(item)`, `update_item(id, edit)`,
//! `delete_item(id)` (`{ undo_step }`),
//! `edit_occurrence(item_id, date, scope, edit, new_date?)` (`{ item_id, undo_step }`; D92, D98; `new_date`, scope `this` only, also moves it, D102, D104: the only command that moves an occurrence),
//! `set_item_type(item_id, date, scope, type_id)`,
//! `skip(series_id, date)`,
//! `restore(detached_id)`, `set_until(id, until)`,
//! `set_series_start(id, date)`, `set_recur(id, occurrence_date, recur)`,
//! `duplicate(item_id, date, target)`,
//! `copy_days(from, to, days)` (copies the one-off items of a day, `days` 1, or of a week, `days` 7,
//! to another as one undo step; `{ copied, undo_step }`; D96),
//! `copy_range(from, through, to)` (copies the one-off items of the days `from` to `through`, 1 to 31
//! days, onto the days starting at `to`, as one undo step; refused if the target overlaps the range;
//! `{ copied, undo_step }`; D124).
//!
//! Actuals and timers: `set_actual(item_id, date, start_min, end_min)`,
//! `get_actual(item_id, date)`, `clear_actual(item_id, date)`,
//! `start_timer(item_id, date)`, `stop_timer(item_id)`.
//!
//! Notes: `set_note(item_id, date, body)`, `get_note(item_id, date)`,
//! `clear_note(item_id, date)`, `effective_note(item_id, date)`.
//!
//! Todos: `add_todo(text)`, `add_todo_to_block(text, item_id, date)`,
//! `add_task(fields, parent_id, link)` (fields `{ text, due, priority, estimate_min }`,
//! link `{ item_id, date }` or `null`),
//! `add_task_line(text, parent_id, link)` (a typed line like
//! `Write report due fri !high 1h30`; returns `{ id, warnings }`),
//! `update_task(id, fields)`,
//! `set_todo_parent(id, parent_id)`,
//! `list_todos()`, `set_todo_text(id, text)`, `set_todo_done(id, done)`,
//! `toggle_todo(id)`, `delete_todo(id)`, `clear_done_todos()`,
//! `link_todo(id, item_id, date)`, `unlink_todo(id)`,
//! `todos_for_occurrence(item_id, date)`, `todo_groups()`,
//! `todo_settings()` (`{ split_threshold_min }`, 90 until set, `null` for off) and
//! `set_todo_split_threshold(minutes)` (15 to 480, or `null`; an app setting, not
//! an undo step).
//!
//! The todo fill: `fill_plan()` (`{ assignments, unplaced, blocks }`: proposed
//! links, todos left out with a reason, and the open blocks looked at; today
//! and the time come from the app clock; nothing is stored),
//! `apply_fill(assignments)` (`{ linked, skipped }`; one undo step, only what
//! the current plan still proposes is linked), `skip_fill(todo_id, item_id,
//! date)` ("Not in this block"; one undo step) and `block_loads(from, to)`
//! (how full each block occurrence is).
//!
//! Search, undo and quick-add: `search(query)` (the first 200 hits and the
//! total, D128), `undo()`,
//! `next_undo_label()`, `undo_step(step)` (undoes only if `step` is still the
//! newest, else rejects with `undo_superseded`; D87; the step comes from the
//! `undo_step` field of the result of the change it names, which `accept_proposal`,
//! `edit_proposal`, `dismiss_proposal`, `run_command`, `quick_add`,
//! `add_task_line`, `set_item_type`, `apply_fill`, `delete_item`,
//! `edit_occurrence`, `copy_days` and `copy_range` carry: `null` if the change
//! recorded no step),
//! `parse_readings(input, selected_date)`,
//! `quick_add(reading)`, `slash_commands()` (the commands of the quick-add line,
//! `{ name, aliases, kind, type_id, plugin, label, description, color }`,
//! built-ins first, then the item types of plugins that are on and not
//! paused). A line that starts with `/` is a command (D65): `/todo` gives a
//! reading with `todo` set, which `quick_add` adds as a todo; `quick_add`
//! answers `{ id, warnings }` for every reading (warnings only for a todo); a type command reads the rest as that type and asks its plugin's
//! parser. `parse_readings` matches the overhead preset names and the slash
//! table cached in the plugin host, so it never waits for the store lock (a
//! recompute can hold it for the duration of the plugins); `quick_add` writes
//! the chosen preset's overhead chains with the new item (one undo step).
//!
//! Plugins: `list_plugins()` (manifest summary, health, whether it is on, last
//! call time), `plugin_state()` (everything the `plugins:update` events
//! carried so far), `re_enable_plugin(plugin)`, `set_visible_window(from, to)`;
//! managing them: `install_plugin(path)` (a component file, absolute path,
//! installed as `<plugins folder>/<id>.wasm` and run at once),
//! `uninstall_plugin(plugin)`, `set_plugin_enabled(plugin, enabled)`,
//! `plugin_logs(plugin)` (what it logged and its failed calls, oldest first)
//! and `unloaded_plugins()` (files of the plugins folder that did not load,
//! broken or duplicate, with the reason);
//! `list_proposals()`, `accept_proposal(plugin, key, actual)`,
//! `dismiss_proposal(plugin, key)`, `edit_proposal(plugin, key, edit, actual)`
//! (accepting and editing take an optional `actual` span, logged in the same
//! undo step; results carry the host `revision`, see
//! [`PluginsUpdateDto`](api::dto::PluginsUpdateDto));
//! `plugin_fields(item_id, date?)` (no date: the series-level values only),
//! `set_plugin_field(slot, value)`, `clear_plugin_field(slot)` (the `slot` is
//! a [`FieldSlotDto`](api::dto::FieldSlotDto): `{ item_id, date, plugin, key,
//! phase }`),
//! `plugin_settings(plugin)`, `set_plugin_setting(plugin, key, value)`,
//! `clear_plugin_setting(plugin, key)` (back to the declared default). Values are `{ "number": 8 }`-style
//! tagged unions (see [`api::dto`]); writes are validated against the
//! plugin's manifest and rejected with `invalid`. The event payload is
//! [`PluginsUpdateDto`](api::dto::PluginsUpdateDto), which carries the
//! per-item occupancy (`occupied` span and attachments with plugin, extension,
//! label and stale flag) the UI draws overhead from.
//!
//! Commands: `preview_command(plugin, command, target)` (what a plugin command
//! would do: summary, details and a token for the data it saw) and
//! `run_command(plugin, command, target, token)` (applies its edits as one undo
//! step labelled with the command, asking the plugin again if the data
//! changed since the token). A target is `{ item_id, date }` for a command on
//! an item, `{ date }` for one on a day, `null` for none. See `api::commands`.
//!
//! Collections: `list_collection_entries(collection)`,
//! `put_collection_entry(collection, key, fields)` (no key: a new entry),
//! `delete_collection_entry(collection, key)` and
//! `move_collection_entry(collection, key, to)`. Entries are `{ key, fields }`
//! with fields as `{ key, value }`; a put is checked against the collection's
//! field definitions (and the entries its refs name), the title, the plugin's
//! validator and its `unique` fields, and a
//! refusal lists its `problems` with the `field` each is about. Each is one
//! undo step.
//!
//! The app itself: `get_theme()` / `set_theme(mode)` (`"light"`, `"dark"` or
//! `"system"`, kept in the store's app settings and applied before first paint
//! by an initialization script, see [`window`]), `data_info()` (the database
//! path and a default backup path), `get_backups_kept()` /
//! `set_backups_kept(count)` (how many daily backups are kept, 1 to 60, 7 by
//! default; D116), `get_daily_backup_on()` / `set_daily_backup_on(on)` (whether
//! the daily backup is made at all; D119), `read_log_tail(max_lines)` (the last
//! lines of the app log, at most 500; D120) and `backup_db(path)` (a `VACUUM INTO` copy
//! to a new absolute path; refuses to overwrite). Apart from those, the app backs
//! the database up once a day (unless switched off) and copies a refused database
//! aside (D85).

#![warn(missing_docs)]

pub mod commands;
pub mod db;
pub mod events;
pub mod failed_start;
pub mod window;

// The api layer, the plugin host and the app log live in `diurna-api`, which
// the command line shares; these keep every `diurna_app::api::…` path working.
pub use diurna_api as api;
pub use diurna_api::data_dir::{data_dir_for, DataDirLock, DB_FILE, LOCK_FILE};
pub use diurna_api::{app_log, plugin_host};

use anyhow::Context;
use diurna_host::PLUGINS_DIR;
use diurna_store::Store;
use tauri::Manager;

use crate::api::SystemClock;
use crate::commands::{Db, DbPath};

/// Takes the lock on the data folder `dir`, so two Diurna processes never open
/// one database (D84). [`diurna_api::data_dir::lock_data_dir`] with its error
/// in an `anyhow` chain.
///
/// # Errors
///
/// Fails if another process holds the lock ("Diurna is already running with
/// the data folder ..."), or if the lock file cannot be opened or locked, which
/// names the file.
pub fn lock_data_dir(dir: &std::path::Path) -> anyhow::Result<DataDirLock> {
    diurna_api::data_dir::lock_data_dir(dir).map_err(anyhow::Error::new)
}

/// Opens (creating if needed) the database at `path`:
/// [`diurna_api::data_dir::open_store`] with its error in an `anyhow` chain,
/// which [`setup_error`] prints in full and the start-up dialog sorts (D129).
/// A database refused for being from an older or newer build is copied aside
/// first, and the error says where (D66, D85).
///
/// # Errors
///
/// Fails if the file cannot be opened, is not a Diurna database of this
/// build, or is locked.
pub fn open_store(path: &std::path::Path) -> anyhow::Result<Store> {
    diurna_api::data_dir::open_store(path).map_err(anyhow::Error::new)
}

/// Declares the command list once and derives both the registered handler
/// ([`invoke_handler`]) and the names ([`COMMAND_NAMES`]) from it, so the two
/// cannot drift apart.
macro_rules! register_commands {
    ($($name:ident),+ $(,)?) => {
        /// The name of every registered command, in registration order. The
        /// IPC contract test compares it with the shared fixture
        /// `ui/src/lib/api/contract.json` that the UI's api client is tested
        /// against.
        pub const COMMAND_NAMES: &[&str] = &[$(stringify!($name)),+];

        /// The invoke handler with every [`commands`] handler registered.
        ///
        /// [`run`] installs it on the real app and the IPC contract test
        /// (`tests/app/ipc_contract/`) on a mock app, so both dispatch the same
        /// commands with Tauri's own argument decoding.
        pub fn invoke_handler<R: tauri::Runtime>() -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
            tauri::generate_handler![$(commands::$name),+]
        }
    };
}

register_commands![
    occurrences,
    get_item,
    running_item,
    create_item,
    update_item,
    delete_item,
    edit_occurrence,
    copy_days,
    copy_range,
    set_item_type,
    skip,
    restore,
    set_until,
    set_series_start,
    set_recur,
    set_actual,
    get_actual,
    clear_actual,
    start_timer,
    stop_timer,
    set_note,
    get_note,
    clear_note,
    effective_note,
    duplicate,
    add_todo,
    add_todo_to_block,
    add_task,
    add_task_line,
    update_task,
    set_todo_parent,
    list_todos,
    set_todo_text,
    set_todo_done,
    toggle_todo,
    delete_todo,
    clear_done_todos,
    link_todo,
    unlink_todo,
    todos_for_occurrence,
    todo_groups,
    todo_settings,
    set_todo_split_threshold,
    fill_plan,
    apply_fill,
    skip_fill,
    block_loads,
    search,
    undo,
    undo_step,
    next_undo_label,
    parse_readings,
    quick_add,
    slash_commands,
    list_plugins,
    plugin_state,
    re_enable_plugin,
    install_plugin,
    uninstall_plugin,
    set_plugin_enabled,
    plugin_logs,
    unloaded_plugins,
    set_visible_window,
    list_proposals,
    accept_proposal,
    dismiss_proposal,
    edit_proposal,
    plugin_fields,
    set_plugin_field,
    clear_plugin_field,
    plugin_settings,
    set_plugin_setting,
    clear_plugin_setting,
    preview_command,
    run_command,
    list_collection_entries,
    put_collection_entry,
    delete_collection_entry,
    move_collection_entry,
    get_theme,
    set_theme,
    get_backups_kept,
    set_backups_kept,
    get_daily_backup_on,
    set_daily_backup_on,
    read_log_tail,
    data_info,
    backup_db,
];

/// The whole chain of a start-up failure as one error: the text that goes to
/// stderr and the app log (D86, [`failed_start::report`]).
///
/// A boxed `anyhow::Error` displays only its outermost context, which would
/// drop the reason (an older build, a held lock), so the chain is flattened
/// into one message here.
pub fn setup_error(err: anyhow::Error) -> Box<dyn std::error::Error> {
    format!("{err:#}").into()
}

/// Creates the data folder `dir` if needed and takes its lock (D84), which
/// the app keeps for as long as it runs, also across a fresh start (D129):
/// the lock is per open file, so a second lock in the same process would be
/// refused as "already running".
///
/// # Errors
///
/// Fails if the folder cannot be created or the lock cannot be taken
/// ([`lock_data_dir`]).
pub fn prepare_data_dir(dir: &std::path::Path) -> anyhow::Result<DataDirLock> {
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    lock_data_dir(dir)
}

/// The body of Tauri's `setup` hook: picks the data folder, locks it and
/// [`start`]s the app in it. It never fails: a failure is written to stderr
/// and, once the folder is known, to the app log (D86), and shown in a dialog
/// that ends the app or, for a refused or damaged database, offers to move it
/// aside and start fresh (D129, [`failed_start`]).
fn setup(app: &mut tauri::App) {
    let handle = app.handle().clone();
    let base = match app
        .path()
        .app_data_dir()
        .context("cannot resolve the app data directory")
    {
        Ok(base) => base,
        // There is no folder, so no log to write it to.
        Err(err) => return fail(&handle, None, err, false),
    };
    let dir = data_dir_for(&base, cfg!(debug_assertions));
    match prepare_data_dir(&dir) {
        Ok(lock) => {
            app.manage(lock);
        }
        Err(err) => return fail(&handle, Some(&dir), err, false),
    }
    if let Err(err) = start(&handle, &dir) {
        fail(&handle, Some(&dir), err, true);
    }
}

/// Reports the failed start `err` and shows its dialog (D129).
/// `offer_fresh_start` is false once the database was moved aside, so the
/// offer is never made twice.
fn fail(
    app: &tauri::AppHandle,
    dir: Option<&std::path::Path>,
    err: anyhow::Error,
    offer_fresh_start: bool,
) {
    let dialog = failed_start::start_dialog(&err, dir, offer_fresh_start);
    failed_start::report(err, dir);
    let handle = app.clone();
    let dir = dir.map(std::path::Path::to_path_buf);
    failed_start::show(app, dialog, move |aside| match dir {
        Some(dir) => start_fresh(&handle, &dir, &aside),
        // Not reached: a database failure comes after the folder is known.
        None => handle.exit(failed_start::FAILED_START_EXIT_CODE),
    });
}

/// "Move it aside and start fresh": moves the database as the dialog said and
/// [`start`]s again on a new, empty one, still under the lock taken in
/// `setup`. Runs on the dialog's thread; the window is made through the event
/// loop as from any thread. A failure of either step gets the plain error
/// dialog, which ends the app.
fn start_fresh(
    app: &tauri::AppHandle,
    dir: &std::path::Path,
    aside: &api::start_failure::MoveAside,
) {
    if let Err(err) = failed_start::move_aside_for_fresh_start(aside) {
        return fail(app, Some(dir), err, false);
    }
    let moved = format!(
        "moved the database {} aside to {}; starting with a new one",
        aside.database.display(),
        aside.to.display()
    );
    eprintln!("diurna: {moved}");
    app_log::AppLog::new(dir).info(&moved);
    // Running `start` again is only right while nothing was managed yet:
    // Tauri's `manage` keeps the first value of a type, so a second `start`
    // would leave the old state in place. A fresh start is offered only for a
    // failure to open the database (D129), which `start` hits before its first
    // `manage`.
    debug_assert!(
        app.try_state::<Db>().is_none(),
        "a fresh start needs a start that failed before managing any state"
    );
    if let Err(err) = start(app, dir) {
        fail(
            app,
            Some(dir),
            failed_start::fresh_start_failed(err, aside),
            false,
        );
    }
}

/// Opens the database in the locked data folder `dir` with the built-in
/// plugins, opens the main window and then loads the plugins folder in the
/// background.
fn start(app: &tauri::AppHandle, dir: &std::path::Path) -> anyhow::Result<()> {
    let path = dir.join(DB_FILE);
    let store = open_store(&path)?;
    // A theme that cannot be read is the system theme, not a failed start.
    let theme = api::get_theme(&store).unwrap_or_else(|_| api::DEFAULT_THEME.to_owned());
    let db = Db::with_plugins_dir(store, Box::new(SystemClock), dir.join(PLUGINS_DIR))
        .context("cannot load the built-in plugins")?;
    // The state first: the driver's reports look it up.
    app.manage(db.clone());
    app.manage(DbPath(path));
    let handle = app.clone();
    let outside = handle.clone();
    // The driver thread owns the logger, so it lives as long as the driver.
    let mut recompute_log = app_log::RecomputeLog::new(app_log::AppLog::new(dir));
    let reporting = db.clone();
    app.manage(db.start_driver(move |report| {
        recompute_log.record(reporting.host(), reporting.clock(), &report);
        events::push(&handle, report);
    }));
    // Notices commits by another process (D106). It is not needed to run, so a
    // failure to start it is logged and the app goes on without it.
    match db.start_watcher(move |change| events::push_data_changed(&outside, change)) {
        Ok(watcher) => {
            app.manage(watcher);
        }
        Err(err) => {
            eprintln!("diurna: cannot watch for changes from outside: {err}");
            app_log::AppLog::new(dir).error(&format!(
                "cannot watch for changes from outside; the app will not notice them: {err}"
            ));
        }
    }
    // The window, with the saved theme in its script, opens before the WASM
    // plugins are compiled and upgraded (D97).
    window::open_main_window(app, &theme).context("cannot create the main window")?;
    load_plugins_in_background(db, dir);
    Ok(())
}

/// Loads the plugins folder on a plain thread of its own: compiling the
/// components is CPU-bound and must not run on an async task (see
/// [`Db::with_plugins_dir`]), and the setup hook must not wait for it. A
/// panic or a thread that cannot be started is written to the app log and
/// leaves the app running with the built-ins; everything else that can go
/// wrong with a file is in the plugin list and the plugin's log (D43).
fn load_plugins_in_background(db: Db, dir: &std::path::Path) {
    let log = app_log::AppLog::new(dir);
    let failure_log = app_log::AppLog::new(dir);
    let spawned = std::thread::Builder::new()
        .name("diurna-plugins".to_owned())
        .spawn(move || {
            let loaded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // Today's backup first, so it holds the data as it was before
                // any WASM plugin's migration; a failure is in the log of the
                // `core` plugin and the app log and never stops the load (D85).
                db.load_plugins_at_start();
            }));
            if loaded.is_err() {
                log.error("loading the plugins folder panicked; only the built-in plugins run");
            }
        });
    if let Err(e) = spawned {
        failure_log.error(&format!(
            "cannot start the thread that loads the plugins folder: {e}"
        ));
    }
}

/// Builds and runs the Tauri app until the last window closes.
///
/// A start-up failure (such as a database from an older build, or Diurna
/// already running) is not returned: it is printed on stderr, appended to the
/// app log (`logs/diurna.log`, see [`app_log`]) and shown in a dialog, after
/// which the process exits with [`failed_start::FAILED_START_EXIT_CODE`], or
/// starts on a new database if the user moved a refused or damaged one aside
/// (D129). Tauri ends the process itself when the app exits, so this returns
/// only an error.
///
/// # Errors
///
/// Fails if Tauri itself fails to start.
pub fn run() -> anyhow::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            setup(app);
            Ok(())
        })
        .invoke_handler(invoke_handler())
        .run(tauri::generate_context!())
        .context("error while running the Tauri application")
}
