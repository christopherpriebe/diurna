//! The test app and its seed data.
//!
//! [`Harness`] is a mock Tauri app running the real invoke handler over an
//! in-memory store seeded by [`seed`] (plus what [`seed_for`] adds for one
//! command). The clock is the fixed one of `common` unless the test passes its
//! own to [`Harness::with_clock`].
//!
//! The flow, running, overhead and actual-by-hand tests reuse this file
//! (`crate::ipc_contract::harness`); it may only name `crate::common` and
//! external crates, not its siblings in `ipc_contract/`.

use std::sync::mpsc;

use diurna_app::api::{self, dto::NewItemDto, Clock};
use diurna_app::commands::{Db, DbPath};
use diurna_app::events;
use diurna_app::invoke_handler;
use diurna_app::plugin_host::{Driver, PLUGINS_EVENT};
use diurna_host::LogSink;
use diurna_store::Store;
use serde_json::Value;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
use tauri::webview::InvokeRequest;
use tauri::{App, Listener, WebviewWindow, WebviewWindowBuilder};

use crate::common;

/// The fixture's current day (the fixed clock reads 2026-10-11 10:20:30).
const TODAY: &str = "2026-10-11";

/// A mock app running the real invoke handler over a seeded in-memory store.
/// The app must stay alive while its webview is used.
pub struct Harness {
    _app: App<tauri::test::MockRuntime>,
    webview: WebviewWindow<tauri::test::MockRuntime>,
    db: Db,
    /// A private directory (removed on drop) that `backup_db` writes into.
    scratch: tempfile::TempDir,
}

impl Harness {
    /// Builds the app. `seed` runs on the store before it is handed over.
    pub fn new(seed: impl FnOnce(&mut Store)) -> Self {
        Harness::with_clock(seed, Box::new(common::clock()))
    }

    /// Like [`Harness::new`] with a clock of the caller's (for flows that
    /// need time to pass).
    pub fn with_clock(seed: impl FnOnce(&mut Store), clock: Box<dyn Clock>) -> Self {
        Harness::with_plugin_files(seed, clock, &[])
    }

    /// Like [`Harness::with_clock`], with `files` (name and bytes) already in
    /// the plugins folder when the app starts. The folder is `plugins/` in
    /// the harness's own scratch directory.
    pub fn with_plugin_files(
        seed: impl FnOnce(&mut Store),
        clock: Box<dyn Clock>,
        files: &[(&str, &[u8])],
    ) -> Self {
        let scratch = tempfile::tempdir().expect("scratch directory");
        let plugins = scratch.path().join("plugins");
        if !files.is_empty() {
            std::fs::create_dir_all(&plugins).expect("plugins folder");
        }
        for (name, bytes) in files {
            std::fs::write(plugins.join(name), bytes).expect("plugin file");
        }
        let mut store = common::store();
        seed(&mut store);
        let db = Db::with_plugins_dir(store, clock, plugins).expect("built-in plugins");
        // The app loads the folder after the window opens (D97); the tests start with it loaded.
        db.load_plugins_folder();
        let app = mock_builder()
            .manage(db.clone())
            .manage(DbPath("/data/diurna.sqlite".into()))
            .invoke_handler(invoke_handler())
            .build(mock_context(noop_assets()))
            .expect("mock app");
        let webview = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .expect("mock window");
        Harness {
            _app: app,
            webview,
            db,
            scratch,
        }
    }

    /// Starts the plugin driver the way the app does (its reports are pushed
    /// as `plugins:update` events) and returns it with the payloads of the
    /// events a listener on the app receives. Dropping the driver stops it.
    ///
    /// Like the app's start, it makes today's backup first. Otherwise the
    /// driver's first recompute would (`Db::backup_if_new_day`), with the store
    /// locked, and how long that write takes depends on the disk: on a busy one,
    /// seconds of a test's wait for its first event.
    #[allow(dead_code)] // Used by the flow tests, not by the contract test.
    pub fn start_driver(&self) -> (Driver, mpsc::Receiver<String>) {
        self.db.backup_if_new_day(&self.db.lock_store());
        let (tx, rx) = mpsc::channel();
        self._app.listen(PLUGINS_EVENT, move |event| {
            let _ = tx.send(event.payload().to_owned());
        });
        let handle = self._app.handle().clone();
        let driver = self
            .db
            .start_driver(move |report| events::push(&handle, report));
        (driver, rx)
    }

    /// The managed state, to look at the plugin host behind the commands.
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// Sends one IPC request and returns the command's result or rejection.
    pub fn invoke(&self, command: &str, args: &Value) -> Result<Value, Value> {
        // The fixture's backup target is a placeholder: a real backup goes to
        // this harness's own directory, so runs never share or leave files.
        let mut args = args.clone();
        if command == "backup_db" && args["path"].is_string() {
            let target = self.scratch.path().join("backup.sqlite");
            args["path"] = Value::String(target.to_str().expect("UTF-8 path").to_owned());
        }
        // Likewise the component to install: a real file of this harness.
        if command == "install_plugin" && args["path"].is_string() {
            let source = self.scratch.path().join("download.wasm");
            std::fs::write(&source, common::sample_component().unwrap_or_default())
                .expect("component to install");
            args["path"] = Value::String(source.to_str().expect("UTF-8 path").to_owned());
        }
        let args = &args;
        let request = InvokeRequest {
            cmd: command.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: if cfg!(any(windows, target_os = "android")) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .expect("origin URL"),
            body: InvokeBody::Json(args.clone()),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        get_ipc_response(&self.webview, request)
            .map(|body| body.deserialize::<Value>().expect("JSON response"))
    }

    /// A harness seeded for `command` (see [`seed_for`]). For the plugin
    /// commands the plugins have also run over the visible week, so there are
    /// proposals, warnings, stats and occupancy to return.
    pub fn for_command(command: &str) -> Self {
        let sample = common::sample_component().unwrap_or_default();
        let junk: &[u8] = b"not a component";
        let files: Vec<(&str, &[u8])> = match command {
            // The sample is there to be replaced or removed.
            "install_plugin" | "uninstall_plugin" if !sample.is_empty() => {
                vec![("sample.wasm", sample)]
            }
            // One running, a duplicate of it and a broken file.
            "unloaded_plugins" if !sample.is_empty() => {
                vec![
                    ("sample.wasm", sample),
                    ("copy.wasm", sample),
                    ("junk.wasm", junk),
                ]
            }
            "unloaded_plugins" => vec![("junk.wasm", junk)],
            _ => vec![],
        };
        let harness = Harness::with_plugin_files(
            |store| seed_for(command, store),
            Box::new(common::clock()),
            &files,
        );
        if command == "plugin_logs" {
            // Something to return: built-ins do not log by themselves.
            harness
                .db
                .host()
                .logs()
                .log("core-sleep", diurna_host::Level::Info, "hello");
        }
        if command == "plugin_state" {
            // The built-ins raise no day, plugin or field warnings; these do,
            // about notes, and about every item.
            common::register_noter(&harness.db);
            common::register_frowner(&harness.db);
        }
        if LISTER_COMMANDS.contains(&command) {
            // The built-ins have no collections; this plugin does.
            common::register_lister(&harness.db);
        }
        if PLUGIN_COMMANDS.contains(&command) {
            harness.run_plugins();
        }
        harness
    }

    /// Runs one SQL statement on the store, to add what a call needs on top of
    /// the seed.
    pub fn exec(&self, statement: &str) {
        sql(&self.db.lock_store(), statement);
    }

    /// Shows the week of today and runs the plugins until nothing is dirty.
    pub fn run_plugins(&self) {
        let (db, clock) = (&self.db, self.db.clock());
        api::set_visible_window(db.host(), clock, TODAY, "2026-10-17").expect("window");
        for _ in 0..10 {
            if db.recompute_pending(true).expect("recompute").is_none() {
                return;
            }
        }
        panic!("the plugins do not settle");
    }
}

/// The commands that need a plugin with a collection (`lists/items`).
const LISTER_COMMANDS: &[&str] = &[
    "plugin_state",
    "list_plugins",
    "list_collection_entries",
    "put_collection_entry",
    "delete_collection_entry",
    "move_collection_entry",
    "preview_command",
    "run_command",
];

/// The commands that read what the plugins computed.
const PLUGIN_COMMANDS: &[&str] = &[
    "plugin_state",
    "list_proposals",
    "accept_proposal",
    "dismiss_proposal",
    "edit_proposal",
    "list_plugins",
];

/// Inserts an item with a fixed id. The api generates random ids, but the
/// fixture addresses items by the literal ids used below.
fn insert_item(store: &Store, id: &str, title: &str, date: &str, recur: Option<&str>) {
    store
        .conn()
        .execute(
            "INSERT INTO items (id, type_id, title, date, start_min, dur_min, recur)
             VALUES (?1, 'core/event', ?2, ?3, 540, 60, ?4)",
            rusqlite::params![id, title, date, recur],
        )
        .expect("seed item");
}

/// Inserts a one-hour `core/event` with a fixed id at `start_min`.
fn insert_item_at(store: &Store, id: &str, title: &str, date: &str, start_min: i32) {
    store
        .conn()
        .execute(
            "INSERT INTO items (id, type_id, title, date, start_min, dur_min)
             VALUES (?1, 'core/event', ?2, ?3, ?4, 60)",
            rusqlite::params![id, title, date, start_min],
        )
        .expect("seed item");
}

/// Runs one SQL statement of the seed.
fn sql(store: &Store, statement: &str) {
    store.conn().execute(statement, []).expect(statement);
}

/// Seeds what the fixture's ids refer to, and enough variety that every
/// optional part of every result type is non-null in some result:
///
/// - `i`: daily series "Deep work" from 2026-10-05 with a series note and an
///   actual on 2026-10-12,
/// - `s`: weekly series from 2026-10-05 (Mondays) with a note for that day,
/// - `d`: the one-off copy detached from `s` on 2026-10-19, dated 2026-10-14
///   so that the range query returns it,
/// - `e`: the one-off "Deep dive" on today,
/// - todos: `t` open and unlinked, `u` linked to `i` on 2026-10-12
///   (scheduled) with a child `x` ("deep prep", with a due date, priority and
///   estimate, covered by `u`'s link), `v` linked to `s` on 2026-10-05
///   (carried), `w` done (with a `done_at`),
/// - plugin data: `i` has an overhead step `before` on 2026-10-12 and the
///   `bedtime` setting of core-sleep is stored, so reads return fields.
///
/// Raw inserts bypass the undo log, so `undo` has nothing to undo unless
/// [`seed_for`] adds a step.
pub fn seed(store: &mut Store) {
    insert_item(store, "i", "Deep work", "2026-10-05", Some("daily"));
    insert_item(store, "s", "Series", "2026-10-05", Some("weekly"));
    insert_item(store, "d", "Detached", "2026-10-14", None);
    insert_item(store, "e", "Deep dive", TODAY, None);
    sql(store, "INSERT INTO item_exceptions (series_id, date, kind, detached_id) VALUES ('s', '2026-10-19', 'detached', 'd')");
    sql(
        store,
        "INSERT INTO item_notes (item_id, date, body) VALUES ('i', NULL, 'deep note')",
    );
    sql(
        store,
        "INSERT INTO item_notes (item_id, date, body) VALUES ('s', '2026-10-05', 'deep day note')",
    );
    sql(
        store,
        "INSERT INTO item_notes (item_id, date, body) VALUES ('i', '2026-10-12', 'day one')",
    );
    sql(store, "INSERT INTO item_actuals (item_id, date, start_min, end_min) VALUES ('i', '2026-10-12', 545, 660)");
    sql(store, "INSERT INTO todos (id, text) VALUES ('t', 'milk')");
    sql(store, "INSERT INTO todos (id, text, block_id, block_date) VALUES ('u', 'oat milk', 'i', '2026-10-12')");
    sql(store, "INSERT INTO todos (id, text, block_id, block_date) VALUES ('v', 'carried over', 's', '2026-10-05')");
    sql(store, "INSERT INTO todos (id, text, parent_id, due, priority, estimate_min) VALUES ('x', 'deep prep', 'u', '2026-10-14', 2, 45)");
    sql(
        store,
        "INSERT INTO todos (id, text, done, done_at) VALUES ('w', 'deep clean', 1, 1760000000000)",
    );
    sql(
        store,
        r#"INSERT INTO item_fields (item_id, date, plugin, key, phase, value_json)
        VALUES ('i', '2026-10-12', 'core-overhead', 'before', 'plan', '{"segments":[{"label":"Pack","minutes":10}]}')"#,
    );
    sql(
        store,
        r#"INSERT INTO plugin_settings (plugin, key, value_json)
        VALUES ('core-sleep', 'bedtime', '{"time":1380}')"#,
    );
}

/// Starts a timer on `id` at 09:00 today, before the fixed "now".
fn run_timer(store: &Store, id: &str) {
    let since = common::local_ms(TODAY, 9, 0, 0);
    store
        .conn()
        .execute(
            "UPDATE items SET running_date = ?2, running_since = ?3 WHERE id = ?1",
            rusqlite::params![id, TODAY, since],
        )
        .expect("seed running timer");
}

/// The commands of the todo fill, which need an open block and todos with
/// estimates (see [`seed_fill`]).
const FILL_COMMANDS: &[&str] = &["fill_plan", "apply_fill", "skip_fill", "block_loads"];

/// What the fill commands work on, on top of [`seed`]: `b`, a one-hour open
/// `core/block` today at 13:00, and the estimated todos `f1` (30 minutes, so
/// proposed for `b`), `f2` (45, which no longer fits after `f1`) and `f3`
/// (200, bigger than any block). `fill_plan` thereby returns assignments,
/// todos that were not placed and the block's load, and `apply_fill` gets a
/// proposed assignment and one the plan does not propose.
fn seed_fill(store: &Store) {
    sql(
        store,
        "INSERT INTO items (id, type_id, title, date, start_min, dur_min)
         VALUES ('b', 'core/block', 'Open block', '2026-10-11', 780, 60)",
    );
    sql(
        store,
        r#"INSERT INTO item_fields (item_id, date, plugin, key, phase, value_json)
        VALUES ('b', NULL, 'core', 'open', 'plan', '{"flag":true}')"#,
    );
    sql(
        store,
        "INSERT INTO todos (id, text, estimate_min) VALUES ('f1', 'write', 30)",
    );
    sql(
        store,
        "INSERT INTO todos (id, text, estimate_min) VALUES ('f2', 'review', 45)",
    );
    sql(
        store,
        "INSERT INTO todos (id, text, estimate_min) VALUES ('f3', 'rewrite', 200)",
    );
}

/// [`seed`] plus the extra state a command needs: a running timer to return
/// (`get_item`, `running_item`), to stop (`stop_timer`) or to be stopped by
/// the new one (`start_timer`), and a logged step for `undo`.
fn seed_for(command: &str, store: &mut Store) {
    seed(store);
    match command {
        "get_item" | "running_item" | "stop_timer" => run_timer(store, "i"),
        "start_timer" => run_timer(store, "e"),
        // Late enough to run into the planned night.
        "plugin_state" => {
            insert_item_at(store, "n", "Late meeting", TODAY, 1400);
            // A note of the test plugin, whose rules warn about days, the plugin and a row of the note.
            common::add_note(store, "note", "Idea", TODAY);
        }
        // Clearing a value that is not stored changes nothing (no change is reported), so there is one to clear.
        "clear_plugin_field" => {
            store
                .conn()
                .execute(
                    "INSERT INTO item_fields (item_id, date, plugin, key, phase, value_json)
                     VALUES ('i', NULL, 'core-overhead', 'before', 'plan', '{\"segments\":[]}')",
                    [],
                )
                .expect("seed field");
        }
        // Two entries of the lister's collection, under fixed keys.
        c if LISTER_COMMANDS.contains(&c) => {
            common::seed_lister_entries(store);
        }
        c if FILL_COMMANDS.contains(&c) => seed_fill(store),
        "undo" | "undo_step" | "next_undo_label" => {
            let item = NewItemDto {
                type_id: "core/event".into(),
                title: "Undoable".into(),
                date: "2026-10-13".into(),
                start_min: 600,
                dur_min: 30,
                recur: None,
                until: None,
            };
            api::create_item(store, item).expect("logged step");
        }
        _ => {}
    }
}
