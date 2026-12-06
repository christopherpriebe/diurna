# Noticing outside changes, and command-line writes while the app runs: design

Settled during the features-2026-12 run (an opus planner). Steps 1 and 2 are recorded as D106; step 3 (CLI guest writes) as D127.

## 1. Detection

`PRAGMA data_version` on the app's connection: SQLite changes it only when another connection commits, so the app's own commits, auto-checkpoints and D85's `VACUUM INTO` never move it; the app has exactly one connection. In WAL mode the pragma reads the mmapped `-shm` header (microseconds, no database I/O). Rejected: `total_changes` and update/commit hooks (this connection only), the `-wal` file's mtime/size (the app's own writes move it), a file-watch crate (new dependency, same problem).

It runs on a dedicated **watcher thread**, not the driver (which sleeps up to 30 s, is busy during a recompute and backs off up to 60 s, D79). Every `WATCH_INTERVAL` = 1 s (`mpsc::Receiver::recv_timeout`; dropping the `Watcher` drops the sender and joins, like `Driver`), it takes the store lock (`Db::lock_store`, blocking is harmless on its own thread) and calls `OutsideChanges::poll`. The baseline is read once by `OutsideChanges::start(&store)` before the thread spawns. Latency ≤ 1 s plus any recompute holding the lock. A WAL read transaction never blocks a writer. A spurious tick costs one reload and one recompute.

## 2. On a change

`OutsideChanges::poll(&mut self, store, host, clock) -> Result<Option<DataChangedDto>, ApiError>` under the store lock: when `data_version` differs, do what `Touch::everything` does for an undo (`host.forget_all_timing()`, `host.mark_all(now_ms)`, `api::refresh_preset_names(store, host)`), read `store.next_undo()` and return `DataChangedDto { newest_step: Option<i64> }`, remembering the new value. No change → `None`. A failed read keeps the baseline and returns `Err` (the thread `eprintln!`s and goes on). Nothing else needs invalidating (slash table keyed on the plugin epoch; `plugins_off` is not undo-logged and the CLI never writes it; proposals are replaced by the recompute; `folder_loaded`, epoch unaffected). `mark_all` does not bring a D79 backed-off retry forward.

**D55's token** gains `Store::data_version(&self) -> Result<u64, StoreError>`: `"{epoch}.{revision}.{change_counter}.{data_version}.{today}"`; `token()` becomes fallible at its two call sites in `crates/diurna-api/src/commands.rs`. Today an outside write leaves the token unchanged, so `run_command` could apply a stale preview (a bug, fixed here).

**Event** `DATA_EVENT = "data:changed"`, payload `{"newest_step": 42}` or `{"newest_step": null}`, separate from `plugins:update` (a revision-ordered diff that exists only after a successful recompute; the data change must reach the UI even when recomputes fail). At most one per tick, so bursts coalesce.

**UI**: new `state/outsideChanges.ts`, wired in `createAppState`, with an injectable `DataEvents` (App prop `dataEvents`, default `listenDataChanged`, unlisten on cleanup, a failure reported only `inTauri()`, mirroring `createPluginView`). On the event: `reloadAfterWrite()` (range data and todos, open settings form, collections, `plugins.refresh()`), `void detail.refresh()` (an item edited outside is read again, a field being typed keeps its draft and commits on leave, an item deleted outside closes the panel), `void presets.refresh()`, `search.refresh()` (new: re-asks the answered query if the palette is open, generation pattern), `toasts.clearActions()` (D87: a later step exists), and remember `newest_step`.

**Undo annotation**: when ⌘Z or a toast's Undo returns an `Undone` whose id equals the last event's `newest_step`, the toast says "Undid: <label> (from the command line)" (`afterRevert(label, id)`, optional `UndoTargets.outsideStep` in `undo.ts`).

## 3. Command-line guest writes (step 3, built: D127)

`data::open_write` tries D84's lock. Free → exclusive mode as today (lock held, `open_store` with D85's copy, `add` runs `upgrade_registered`). Held → guest mode, no lock: `Store::open` directly with no D85 copy (a copy of a file being written may tear; a running app proves the file is fine); another schema → exit 1 `database_refused` ("this build of diurna cannot use the database the running Diurna has open: …"); `add` (and, amended by the review of 2026-12-05, `edit` and `type`, which also read built-in plugin data) skips `upgrade_registered` and calls a new `api::built_in_upgrades_differ(store, host) -> Result<Vec<String>, ApiError>` (sharing `upgrade_plugin_capped`'s condition: for every registered plugin that is on, `upgraded:<id>` must be `Some(version)` if it declares an upgrade, else absent or `Some(version)`); a non-empty list → `CliError::OtherBuild { dir, plugins }`, exit 3, code `other_build`, "Diurna is running a different build with the data folder <dir> (built-in plugins: …); close it to add from the command line (reading works while it runs)" (`edit` and `type` say "close it to edit ..." and "close it to change an item's type ..."). `task add`, `undo` and the writes that read no plugin data need no check. SQLite serialises the two writers (every mutation is `BEGIN IMMEDIATE`, 5 s busy wait each side). Accepted race: the app exits and a new build starts between the guest's check and its write (milliseconds; the new app waits for the write and upgrades afterwards).

Tests replaced (approved): `crates/diurna-cli/tests/cli/folder.rs::with_the_app_holding_the_folder_writes_exit_3_and_reads_still_work` and `crates/diurna-cli/src/data.rs::a_held_folder_refuses_a_write_but_not_a_read`; new: guest `task add`/`add`/`undo` succeed with the lock held (no `backups/` copy, lock unchanged); `upgraded:core = "999.0.0"` → `add` exit 3 `other_build`, nothing changed, `task add` still works; older schema with the lock held → exit 1 `database_refused`, no refused copy.

## 4. Tests for steps 1 and 2 (written first)

- diurna-store: `data_version_moves_on_another_connections_commit_only` (own writes incl. 1,100+ rows past the WAL auto-checkpoint leave it; another connection's commit moves it; a read-only connection's reads don't).
- diurna-api `outside.rs` units (two file `Store`s): first poll after `start` is `None`; own write `None`; another connection's `add_todo` gives `Some(newest_step == that step)`, next poll `None`; scheduler marked dirty; preset names refreshed from the store; `Watcher` with a 20 ms interval reports through its callback and stops promptly on drop.
- tests/app `api_outside.rs` (Docker): event within 5 s of another connection's `api::create_item` with that step, then a recompute report; own writes give no event within 2.5 s; presets set outside are matched by `db.parse_readings` after the event; in `api_commands.rs`, preview → outside write → `run_command` gives `rerun: true` (fails today); `ipc_contract` `check_data_event` against the fixture's new `DataChanged` type.
- UI: `listenDataChanged` subscribes to `data:changed`; `state/outsideChanges.test.ts` (reload, panel refresh, clearActions, search refresh; unlisten on cleanup; silent outside Tauri); `undo.test.ts` annotation; `search.test.ts` refresh only when open with an answer; `App.dataChanged.test.tsx` (occurrences and listTodos read again, the panel closes when `getItem` returns null, toast Undo buttons gone).

## 5. Steps

1. **Backend detection**: `Store::data_version` + test; the token; `crates/diurna-api/src/outside.rs` (`OutsideChanges`, `Watcher`, `WATCH_INTERVAL`, `DATA_EVENT`), `DataChangedDto`; `Db::start_watcher(report) -> Result<Watcher, ApiError>`; `events.rs` `push_data_changed`; `lib.rs` `start` manages the watcher after the driver (a failed start is logged, not fatal); tests/app `api_outside.rs`, `api_commands.rs`.
2. **UI**: `events.ts`, `types.ts`, `contract.json` + Rust `ipc_contract` `check_data_event`, `state/outsideChanges.ts`, `state/app.ts`, `App.tsx`, `state/undo.ts`, `state/search.ts`, tests.
3. **CLI guest writes + docs** (built: D127).

## Defaults taken

Poll interval 1 s; annotation "(from the command line)"; `other_build` exits 3; no build check for `task add`/`undo` (nor the other writes that read no plugin data); `add`, `edit` and `type` check.
