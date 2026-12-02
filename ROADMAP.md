# Roadmap

This page covers where Diurna stands and what could come next. None of it is a commitment. `docs/plugin-architecture.md` describes the milestones in detail, and `docs/decisions.md` explains the choices behind them.

## Built

1. **Core app.** Day, week and month views; events and task blocks; repeats with scoped edits; plan vs actual with a live timer; notes; search; undo; quick-add.
2. **Plugin contract and native host.** The WIT contract and the SDK, with sleep and overhead as built-in plugins.
3. **WASM host.** Plugins run as `wasmtime` components with fuel, deadline and memory limits, and can be installed and uninstalled.
4. **Contract stress test.** Running, Geometry Dash and climbing plugins, which led to WIT 0.2 (collections, commands, settings, parsers).
5. **Task management.** Nested todos with due dates, priorities and estimates, and open blocks that fill with todos.
6. **Explicit item types.** A slash command line and converting an item to another type.

A tech-debt round followed. It added one baseline schema, schema-driven undo checks, typed validation, wasmtime 50, shared Rust/TypeScript case files and `cargo xtask check`. After it came a round of bug fixes (D72, D73), and then a hardening round: tests audited and tightened across every crate and the UI, a flaky first open fixed (D76), faster search triggers (D77), plugin host limits (D78), recompute backoff (D79), one shared minute clock (D80), a day view that reads its week once (D81) and behaviour-preserving refactors.

## Known issues worth fixing

### Robustness

- **One shared data folder.** Dev builds and the installed app use the same data folder (`app.diurna`), and nothing stops two processes opening one database. Fix: give debug builds their own folder and add a lock or `tauri-plugin-single-instance`.
- **Silent start failure.** If start-up fails in the bundled app, the app just disappears and the error only goes to stderr. It should show a dialog and offer to move the database aside.
- **No automatic backup.** There is no daily `VACUUM INTO backups/` with pruning, and an old database isn't copied aside before it is refused.
- **Recompute failures are not logged to a file.** A failing recompute now backs off (D79), but nothing writes the failure to a log file; `Scheduler::consecutive_failures` gives the count to record.
- **Type-change rules live in the app.** Which types an item may take and when a retyped item is filed into or out of a night are decided in `app/src-tauri/src/api/retype.rs` and `api/nights.rs`; `Store::set_item_type` only applies the placement it is given. Moving `place_for` and `file_night` into `diurna-core` would let a CLI share them.
- **Uninstall reads the whole plugin file.** The app's `claims` check (`app/src-tauri/src/plugin_host/files.rs`) reads a plugin file with an uncapped `std::fs::read`; it should use `plugin_files::read_component`, as install, replace and the folder scan do (D78).

### Performance

- **Plugin compilation.** wasmtime is built without `parallel-compilation` or its compile cache, so every plugin is compiled from scratch, on one thread, at every start. Replacing or uninstalling a plugin also compiles the old file while the store is locked.
- **Window waits for plugins.** The window opens only after every plugin is compiled and upgraded. Loading plugins after the window shows would start the app faster.
- **Search index on older databases.** The search triggers find their row by rowid (D77), but a database created before that keeps its old triggers, which scan the whole index on every edit, until it is recreated.

### Tooling

- **Test binaries.** `app/src-tauri/tests` builds about 27 integration-test binaries of about 90 MB each. Merging them into one would save about 2 GB of `target/` and most of the link time.

## Ideas

Cheapest first within each group.

### Small UI features

- **Timer pill.** A running-timer pill in the toolbar, with a Stop button and an overrun colour.
- **Click to add.** Clicking an empty grid slot pre-fills the command line with that day and time (`yToMinute` already exists).
- **Item keyboard actions.** On the selected item: start or stop the timer, delete, nudge and resize.
- **Grid zoom and visible hours** (`WeekGrid` already takes a `window`).
- **Jump to a date** from the palette ("dec 3").
- **Undo button** on toasts.
- **Week stats key.** An overhead swatch in the week stats key.
- **Actual glyph in search.** A filled glyph for search hits that have an actual.
- **Ghost proposals in search.**

### Larger features

- **Drag on the grid.** Drag to move and resize items, and drag to create a block.
- **Timer overrun notification.** A native notification when a running timer passes its planned end.
- **Copy a day or a week** as one undo step.
- **File dialog.** A file dialog and "Open folder" for plugin install and backups.
- **Sleep-cost chip.** A sleep-cost chip in the command line, which needs a hook for plugins to add chips to a reading.
- **Startup migration off the setup thread.**
- **Database profiles.** Profiles for manual cloud sync: open another SQLite file, checkpoint on close, and a lock file visible across devices.
- **Command-line interface.** A `diurna` CLI over the same database (`task add`, `task list`, `day show`, `--json`), for scripting and for Claude skills.

### Plugins and contract

- **Plan accuracy and time estimates.** A plan-accuracy stats plugin, then a time-estimation helper that suggests estimates from similar completed todos. This needs read access to todos in a future contract (0.3).
- **Background events.** Multi-day, untimed items such as "Away: Lisbon", shown as bands across the day headers. They would need a small core addition for untimed multi-day items.
- **Chained events.** An errand run of stops joined by travel legs, which move and reflow together.
- **Custom plugin UI.** A GD progress chart or a "life in weeks" panel, which needs a sandboxed panel mechanism.
- **Contract codegen.** If adding commands gets slow, compare ts-rs or tauri-specta with the bespoke IPC contract check.
- **Trim `Forest::load`.** It reads every todo, done ones included; trim it if that ever shows up in profiles.
