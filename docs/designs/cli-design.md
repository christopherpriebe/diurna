# The `diurna` command-line tool (v1): design

Settled during the features-2026-12 run (an opus planner, defaults taken on the open questions at the end). Recorded as D105 when built.

## 0. Facts that shape it

- `app/src-tauri/src/api/**` (~9k lines), `plugin_host/**` (~2k) and `app_log.rs` use no `tauri::`. Their only links back into the app crate are intra-doc links to `crate::commands::Db` and `crate::setup_error`; `api/app.rs` uses `crate::app_log::AppLog`; `app_log::start_failed` takes `&anyhow::Error` (the only anyhow in the moved code).
- Tauri is used only in `commands.rs`, `db.rs` (`Db::blocking`, via `tauri::async_runtime::spawn_blocking`), `events.rs`, `window.rs`, `lib.rs`. In `lib.rs`, `data_dir_for`, `DataDirLock`, `lock_data_dir`, `open_store`, `copy_refused`, `already_copied`, `DB_FILE`, `LOCK_FILE` are plain std/chrono/anyhow.
- `quick_add` needs `PluginHost` (slash table, night filing D52, overhead presets, `require_creatable_type`): re-implementing it would duplicate ~1k lines. So the api is shared, not copied.
- `api::occurrences`, `api::list_todos`, `api::add_task_line`, `api::undo_step` need only a `Store` and a `Clock`.
- Tauri 2 computes `app_data_dir()` as `dirs::data_dir().join(identifier)`; `dirs` 7 is already in `Cargo.lock` and a direct dependency of xtask.
- `Store` has no read-only open; `Store::open` switches to WAL and may run the D99 repair (a write).
- An unknown slash command becomes an event with a warning (`api/slash.rs`, case 4); the app shows it before Enter, a CLI would commit it unseen.
- `cargo xtask check` builds `diurna-app`, which needs Docker on this host (D83).

## 1. Crates

A new library crate **`crates/diurna-api`**: the app's api layer moved as a whole (`api/mod.rs` becomes its `lib.rs`, so `diurna_api::quick_add`, `diurna_api::dto::…`), plus `plugin_host/`, `app_log.rs`, and a new `data_dir.rs` made from the folder/lock/open code in `lib.rs`. Dependencies are all already in the workspace (chrono, diurna-builtin, diurna-core, diurna-host, diurna-sdk, diurna-store, rusqlite, serde, serde_json, thiserror, dirs). Feature `test-support` (the app's forwards to it).

A binary crate **`crates/diurna-cli`** (binary `diurna`): a thin `main.rs` over a library `run(args, env, clock, out, err) -> ExitCode` (`args.rs`, `data.rs`, `commands.rs`, `render.rs`, `error.rs` with a thiserror `CliError` that has `exit_code()` and `code()`). No anyhow.

**`diurna-app` keeps** `Db`, `commands.rs`, `events.rs`, `window.rs`, `setup`/`start`/`run`, and re-exports so every `diurna_app::…` path and all app tests compile unchanged: `pub use diurna_api as api; pub use diurna_api::{app_log, plugin_host};`, plus thin anyhow wrappers `lock_data_dir` and `open_store` with the same messages as now.

Mechanical costs: `git mv` (~11.7k lines), `crate::api::` → `crate::` in `plugin_host`, doc tests `diurna_app::api` → `diurna_api`, intra-doc links to `crate::commands::Db` become plain text, `Touch::is_everything`/`Touch::report` go `pub` with docs, `AppLog::start_failed(&self, chain: &str)` (the app passes `&format!("{err:#}")`).

**Shared start-up:** `diurna_api::builtin_host(store: &Store, clock: Arc<dyn Clock>, plugins_dir: Option<PathBuf>) -> Result<PluginHost, HostError>` does what `Db::open` did before its upgrade: `LogBuffer` with the clock's time source, `PluginHost::configured`, `switch_off(switched_off_plugins)`, `refresh_preset_names`. `Db::open` becomes `builtin_host` + `upgrade_registered` + `refresh_preset_names`, unchanged in behaviour.

Rejected: a CLI on store+core only (duplicates quick-add); a partial move of `api` (dense mutual dependencies); a `[[bin]]` inside `diurna-api`.

## 2. Data folder

`--data-dir DIR`, else `DIURNA_DATA_DIR` (non-empty; read by the CLI only, passed into `run` by `main`), else `diurna_api::data_dir::default_data_dir(cfg!(debug_assertions))` = `dirs::data_dir()?.join("app.diurna")` through D84's `data_dir_for` (`-dev` in a debug build). `None` from `dirs` is "cannot find the user data folder; pass --data-dir". `dirs` moves to `[workspace.dependencies]`; xtask uses `default_data_dir` and drops its own `APP_IDENTIFIER`/`plugins_dir_in`; the identifier-matches-`tauri.conf.json` test moves to `diurna-api`.

## 3. Running alongside the app

**Reads** (`day`, `week`, `task list`, `add --dry-run`, `data-dir`) use a new `Store::open_read_only(path)`: `SQLITE_OPEN_READ_ONLY | NO_MUTEX` (no CREATE), `busy_timeout`, `schema::check_header` (older/newer refused as now), no baseline → `NotADiurnaDatabase`, `foreign_keys = ON`, `query_only = ON`; never switches to WAL, creates schema or runs the D99 repair. No lock taken, so they work while the app runs. A missing file: "no Diurna database at <path> (start Diurna once, or add something with `diurna add`)"; reads never create anything.

**Writes** (`task add`, `add`, `undo`) run `create_dir_all`, take the D84 lock, then `open_store` (with D85's refused copy). While the app holds the lock: exit 3, nothing changed, "Diurna is running with the data folder <dir>; close it to change data from the command line (reading works while it runs)". Why refuse: the app's views, todo sidebar, plugin scheduler dirt, D55 preview fingerprint and preset cache would go stale, and a tool from another build could run its built-in upgrade under the running app. Lifting it needs the app to watch `PRAGMA data_version` (ROADMAP).

**Undo:** each write is one step in the database's history; results carry `undo_step` (D87); `diurna undo STEP` reverts only the newest (`undo_if`, else `undo_superseded`); the app's Undo reverts the tool's step at its next start like any other.

No daily backup from the CLI (the app's D85 backup runs at its start).

## 4. Plugins

Built-ins only (`core`, `core-sleep`, `core-overhead`) via `builtin_host`, with the saved switched-off choice; `plugins_dir = Some(dir/plugins)` for the built-in pre-upgrade backups; `load_plugins_folder` never called (0.25 s per plugin per run, D91, no compile cache; WASM migrations D47 from outside the app). A line whose first token is a `/word` not among `api::slash_commands(&host)` names/aliases is refused with exit 1: "/run is not a command of the built-in plugins; the command line does not load the plugins folder". Items of WASM types are still listed with their type id; plugin field values are not shown.

## 5. Commands

```
diurna [--data-dir DIR] [--json] <command> [args]      (options anywhere; `--` ends options)

  day [show] [DATE]          one day's occurrences (default today)
  week [show] [DATE]         Monday..Sunday of the week holding DATE (default today)
  task list [--all]          open todos as a tree (--all: done ones too)
  task add TEXT...           a todo from a task line: Write report due fri !high 1h30
  add [--dry-run] LINE...    the quick-add line: Gym tomorrow 6pm 1h | /block 9-12 Deep work | /todo …
  undo STEP                  revert the change whose undo_step is STEP, only if it is still the newest
  data-dir                   print the data folder in use
  help | -h | --help         usage on stdout, exit 0
  --version | -V             "diurna 0.1.0"
```

Words after the command are joined with single spaces. DATE: `today`, `tomorrow`/`tmr`/`tmrw`, `yesterday` (CLI-side), a weekday (the next one, today included), `M/D`, `YYYY-MM-DD`, via `diurna_core::quick::parse_date_word` made `pub` with a doc test.

| Command | Store | Calls |
| --- | --- | --- |
| `day` | read-only | `api::occurrences(d, d)` (includes the previous day's items crossing midnight) |
| `week` | read-only | `occurrences(mon, sun)`, dropping `date < mon` |
| `task list` | read-only | `api::list_todos` |
| `task add` | write | `api::add_task_line(store, clock, text, None, None)` |
| `add` | write | `builtin_host`, `upgrade_registered`, `refresh_preset_names`, `api::parse_readings(…)`, reading 0, the slash rule, `api::quick_add` |
| `add --dry-run` | read-only, or `Store::open_in_memory()` with no database | the same parse, nothing written |

Human output on stdout using `diurna_core::fmt_range`/`fmt_dur`; dates like "Thu, Dec 3, 2026"; type label empty for `core/event`, else the part after `/`.

```
Thu, Dec 3, 2026
  11:30pm–7am  Sleep       night  (from Wed)
  7–7:50am     Standup
  9am–12pm     Deep work   block  repeats
  6–7pm        Gym                (actual 6:10–7pm)
```

Empty day: `  Nothing planned.` Sorted by `(date, planned.start)`. `week` prints each day Monday to Sunday.

```
[ ] Write report  due Fri, Dec 4  !high  1h 30m
  [ ] Outline
[x] Buy milk
```

Empty: `No open todos.` A child whose parent is filtered out is shown at the top level. Writes print `Added todo: …`, `Added Gym, Thu, Dec 10, 3–4pm` (+ `block`/`night`/`, repeats weekly`), `Would add …` (dry run), `Undid: <label>`; warnings to stderr as `warning: …`.

`--json`: one object on stdout reusing the api DTOs: `day` `{"date","occurrences":[…]}`; `week` `{"from","to","occurrences"}`; `task list` `{"todos":[…]}`; `task add` `AddedTaskDto`; `add` `{"reading":QuickReadingDto,"added":AddedTaskDto|null}`; `undo` `UndoneDto`; `data-dir` `{"data_dir","database","exists"}`.

Errors: stderr `diurna: <message>` (usage errors add "Try `diurna help`."); with `--json`, stderr `{"error":{"code","message"}}` (ApiError codes plus `usage`, `locked`, `no_database`, `database_refused`, `io`). Exit codes 0 ok, 1 failure, 2 usage, 3 data folder held by the app. `BrokenPipe` on stdout is success (`diurna day | head`).

Arguments are parsed with the standard library (~150 lines with table tests); clap would add ~10 crates for nothing v1 needs.

## 6. Tests

- `crates/diurna-store/tests/read_only.rs`: reads a database made by `Store::open`; a write through it fails; a missing file errors and creates nothing; an older database is refused and left byte-for-byte untouched; reads while another connection holds `BEGIN IMMEDIATE`; reads a WAL database whose writer closed (no `-wal`/`-shm`; report before changing approach if bundled SQLite refuses); a pre-D77 database opens unrepaired.
- `diurna-api` unit tests: `default_data_dir` with and without `-dev`; the identifier equals `tauri.conf.json`'s; a second `lock_data_dir` is `LockError::Held`; the moved tests pass unchanged.
- `diurna-cli` unit tests: argument table (options anywhere, `--`, joined words, usage errors), DATE words with a `FixedClock`, week bounds for a Sunday, day-line rendering (tail from the previous day, actual, repeats).
- `crates/diurna-cli/tests/cli/main.rs` (one target, modules, D95), running `env!("CARGO_BIN_EXE_diurna")` with `--data-dir <tempdir>` and `env_remove("DIURNA_DATA_DIR")`: (1) a read of an empty folder exits 1 "no Diurna database", creates nothing; (2) `task add "Write report due 2026-12-04 !high 1h30"` then `task list --json` has due/priority/estimate, human list shows `[ ] Write report`; (3) `add "Gym 2026-12-10 3pm 1h"` → `day show 2026-12-10 --json` planned 900–960, human `3–4pm  Gym`; (4) `/sleep 2026-12-10 11pm 8h` files the night, listed with `night`; (5) `add "/run 5k"` exits 1, items and undo history unchanged; (6) `add --dry-run` writes nothing, with and without a database; (7) with the test holding `lock_data_dir(dir)`, `task add` exits 3 and changes nothing while `task list` and `day show` exit 0; (8) reads succeed while an in-process `Store` holds an open write transaction; (9) reads never write (mtime and newest undo step unchanged); (10) an older database (user_version 5, no application id) exits 1 "older build" on a read, and a write also creates `backups/refused-diurna-*.sqlite`; (11) `--data-dir` beats `DIURNA_DATA_DIR`, the variable is used without the flag; (12) a `--json` error is one JSON object on stderr, nothing on stdout; (13) unknown command exits 2 with usage on stderr, `--help` exits 0 on stdout; (14) `undo STEP` with an `add`'s `undo_step` removes the item, a second exits 1 `undo_superseded`; (15) `week show 2026-12-06` (Sunday) covers Mon Nov 30 to Sun Dec 6, items under their own day.

## 7. Docs

D105 in `docs/decisions.md` (crates, data folder, reading, writing, undo, plugins, output, no new crate, not done: writing while the app runs, WASM plugins, completing/editing/deleting, stdin, a daily backup by the tool, a wasmtime-free `diurna-host`, moving `tests/app/api_*` to `diurna-api`). ROADMAP: the CLI under Built; Ideas "CLI writes while the app runs" (`PRAGMA data_version` watch) and "CLI: more commands and WASM plugins". README: layout rows for `diurna-api` and `diurna-cli`, `app/src-tauri` as "commands, events, window"; a "Command line" section; Dependencies rows (`dirs` used by `diurna-api`, `xtask`: "Finds the user data folder exactly as Tauri does"; `diurna-api`/`diurna-cli` added to the rows they use). `docs/plugin-architecture.md` repo layout.

## 8. Steps

1. **Extract `diurna-api`, no behaviour change.** Proof: the app's tests pass unchanged in Docker; `cargo test -p diurna-api -p xtask` on the host.
2. **`Store::open_read_only` and `parse_date_word` public.** Tests first.
3. **`diurna-cli`** with the section 6 tests first, D105, ROADMAP, README.

Gate per step: host `cargo clippy --workspace --exclude diurna-app --all-targets -- -D warnings` and `cargo test -p <crates>`, then `docker/check.sh cargo xtask check --quick`.

## Defaults taken (the user's to revisit)

1. Writes while the app runs: refused (exit 3); the `data_version` watch is the ROADMAP way to lift it.
2. A debug CLI build uses `app.diurna-dev` (D84); real data needs a release install or `--data-dir`.
3. `DIURNA_DATA_DIR`, read by the CLI only.
4. `undo STEP` is in v1.
