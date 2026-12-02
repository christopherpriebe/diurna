//! The Diurna desktop app: Tauri commands over `diurna-core` and `diurna-store`.
//!
//! The backend has three layers, each calling only the one below it (plus the
//! plugin host, see below):
//!
//! 1. [`commands`] are the `#[tauri::command]` handlers, one-line wrappers
//!    that decode arguments and run the matching `api` function on a worker
//!    thread. The managed state is [`Db`] ([`db`]).
//! 2. [`api`] is the testable core: plain functions over a `Store` and a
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
//! ([`Db::run_changing`]); a driver thread ([`plugin_host::Driver`]) wakes when
//! the scheduler says a batch is due (150 ms of quiet, at most 1 s after the
//! first change), runs it under the store lock and pushes the result as the
//! `plugins:update` event ([`events`]). Everything is marked dirty at start,
//! when a plugin is re-enabled and when the day changes. The module docs of
//! [`plugin_host`] describe the locking.
//!
//! # Threading
//!
//! The store is opened at startup in `<app_data_dir>/diurna.sqlite` and held
//! in managed state as `Mutex<Store>` (inside [`Db`]). Commands
//! are `async` and run the store call with
//! `tauri::async_runtime::spawn_blocking`, so neither the UI thread nor the
//! async executor ever waits on SQLite. (Synchronous commands run on the main
//! thread in Tauri 2, which is why they are not used.) The plugin driver is
//! one more thread; a recompute holds the store lock while it runs, so a
//! command that writes waits for it (milliseconds with the built-ins).
//!
//! # Conventions
//!
//! Commands and their arguments are `snake_case` on the JavaScript side too
//! (`invoke("edit_occurrence", { item_id, date, scope, edit })`). Dates are
//! `"YYYY-MM-DD"`, times are integer minutes from local midnight, instants
//! are epoch milliseconds. Errors reject with `{ code, message }` where code
//! is one of `not_found`, `not_an_occurrence`, `invalid`, `undo_failed`,
//! `internal`. Optional arguments are `null` or omitted. Values that are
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
//! it and `tests/ipc_contract/` sends the same objects through Tauri's IPC
//! dispatch into [`invoke_handler`], so the two sides cannot drift apart.
//!
//! ## Adding to the contract
//!
//! Each step names the file whose test fails until it is done; the compiler
//! points at most of them.
//!
//! - **A command**: the function in `src/api/`, its wrapper in
//!   `src/commands.rs` and a line in `register_commands!` below; an entry in
//!   `contract.json` `commands` (`args` with every field of every input
//!   object, and `result`); the `Api` method in `ui/src/lib/api/client.ts` and
//!   `types.ts`; the two UI tables that list every `Api` method (`RESULTS` in
//!   `contract.test.ts`, `CALLS` in `client.test.ts`); the demo backend in
//!   `ui/src/demo/`. If the seed gives it nothing to return, extend
//!   `tests/ipc_contract/harness.rs` (`seed_for`).
//! - **A result DTO**: the struct in `src/api/dto*.rs` (it must derive
//!   `Deserialize`; for `flatten` or an internal tag see
//!   `tests/ipc_contract/reflect.rs`); the type in `types.ts`; `contract.json`
//!   `types` with one `fields` entry per serialised field, each a type
//!   expression (`?` for `Option`, `[]` for `Vec`); the `Named` table, a
//!   shape and an `of<..>()` helper in `contract.test.ts`; the Rust type in
//!   `reflect.rs` `roots`. Every nullable or array field must be non-null or
//!   non-empty in some result: extend the seed or `extras` in
//!   `tests/ipc_contract/main.rs`, or list it with a reason in `uncovered`.
//! - **A string enum**: the Rust enum with an exhaustive `variants!` list in
//!   `tests/ipc_contract/enums.rs`; `contract.json` `enums`; the union in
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
//! `delete_item(id)`, `edit_occurrence(item_id, date, scope, edit)`,
//! `set_item_type(item_id, date, scope, type_id)`,
//! `move_occurrence(item_id, date, new_date)`, `skip(series_id, date)`,
//! `restore(detached_id)`, `set_until(id, until)`,
//! `set_series_start(id, date)`, `set_recur(id, occurrence_date, recur)`,
//! `duplicate(item_id, date, target)`.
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
//! Search, undo and quick-add: `search(query)`, `undo()`,
//! `next_undo_label()`, `parse_readings(input, selected_date)`,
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
//! path and a default backup path) and `backup_db(path)` (a `VACUUM INTO` copy
//! to a new absolute path; refuses to overwrite).

#![warn(missing_docs)]

pub mod api;
pub mod commands;
pub mod db;
pub mod events;
pub mod plugin_host;
pub mod window;

use anyhow::Context;
use diurna_host::PLUGINS_DIR;
use diurna_store::Store;
use tauri::Manager;

use crate::api::SystemClock;
use crate::commands::{Db, DbPath};

/// File name of the database inside the app data directory.
pub const DB_FILE: &str = "diurna.sqlite";

/// Opens (creating if needed) the database at `path`.
///
/// A failure names the file, and the store's reason follows it in the error
/// chain, which [`setup_error`] prints in full. In particular a database from
/// an older build is refused with "this database was made by an older build of
/// Diurna; delete it to start fresh" (D66): Diurna does not migrate old
/// databases.
///
/// # Errors
///
/// Fails if the file cannot be opened, is not a Diurna database of this
/// build, or is locked.
pub fn open_store(path: &std::path::Path) -> anyhow::Result<Store> {
    Store::open(path).with_context(|| format!("cannot open the database {}", path.display()))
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
        /// (`tests/ipc_contract/`) on a mock app, so both dispatch the same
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
    set_item_type,
    move_occurrence,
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
    data_info,
    backup_db,
];

/// Turns a start-up failure into the error Tauri's `setup` hook takes.
///
/// Tauri does not return a setup error from [`run`]: it panics with
/// `Failed to setup app: {error}`, and a boxed `anyhow::Error` displays only
/// its outermost context, which would drop the reason ("delete it to start
/// fresh"). So the whole chain is flattened into one message here, before the
/// error crosses into Tauri, and that message is what reaches the user on
/// stderr.
pub fn setup_error(err: anyhow::Error) -> Box<dyn std::error::Error> {
    format!("{err:#}").into()
}

/// The body of Tauri's `setup` hook: opens the database, loads the plugins and
/// opens the main window.
fn setup(app: &mut tauri::App) -> anyhow::Result<()> {
    let dir = app
        .path()
        .app_data_dir()
        .context("cannot resolve the app data directory")?;
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let path = dir.join(DB_FILE);
    let store = open_store(&path)?;
    // A theme that cannot be read is the system theme, not a failed start.
    let theme = api::get_theme(&store).unwrap_or_else(|_| api::DEFAULT_THEME.to_owned());
    let db = Db::with_plugins_dir(store, Box::new(SystemClock), dir.join(PLUGINS_DIR))
        .context("cannot load the built-in plugins")?;
    // The state first: the driver's reports look it up.
    app.manage(db.clone());
    app.manage(DbPath(path));
    let handle = app.handle().clone();
    app.manage(db.start_driver(move |report| events::push(&handle, report)));
    // The window comes last, with the saved theme in its script.
    window::open_main_window(app.handle(), &theme).context("cannot create the main window")?;
    Ok(())
}

/// Builds and runs the Tauri app until the last window closes.
///
/// A start-up failure (such as a database from an older build) is not
/// returned: Tauri panics with the message from [`setup_error`], which is
/// printed on stderr as the app fails to start.
///
/// # Errors
///
/// Fails if Tauri itself fails to start.
pub fn run() -> anyhow::Result<()> {
    tauri::Builder::default()
        .setup(|app| setup(app).map_err(setup_error))
        .invoke_handler(invoke_handler())
        .run(tauri::generate_context!())
        .context("error while running the Tauri application")
}
