# Roadmap

This page covers where Diurna stands and what could come next. None of it is a commitment. `docs/plugin-architecture.md` describes the milestones in detail, and `docs/decisions.md` explains the choices behind them.

## Built

1. **Core app.** Day, week and month views; events and task blocks; repeats with scoped edits; plan vs actual with a live timer; notes; search; undo; quick-add.
2. **Plugin contract and native host.** The WIT contract and the SDK, with sleep and overhead as built-in plugins.
3. **WASM host.** Plugins run as `wasmtime` components with fuel, deadline and memory limits, and can be installed and uninstalled.
4. **Contract stress test.** Running, Geometry Dash and climbing plugins, which led to WIT 0.2 (collections, commands, settings, parsers).
5. **Task management.** Nested todos with due dates, priorities and estimates, and open blocks that fill with todos.
6. **Explicit item types.** A slash command line and converting an item to another type.

A tech-debt round followed. It added one baseline schema, schema-driven undo checks, typed validation, wasmtime 50, shared Rust/TypeScript case files and `cargo xtask check`. After it came a round of bug fixes (D72, D73).

## Known issues worth fixing

### Robustness

- **One shared data folder.** Dev builds and the installed app use the same data folder (`app.diurna`), and nothing stops two processes opening one database. Fix: give debug builds their own folder and add a lock or `tauri-plugin-single-instance`.
- **Silent start failure.** If start-up fails in the bundled app, the app just disappears and the error only goes to stderr. It should show a dialog and offer to move the database aside.
- **No automatic backup.** There is no daily `VACUUM INTO backups/` with pruning, and an old database isn't copied aside before it is refused.
- **Endless recompute retries.** A failing recompute retries forever with no backoff, and nothing is logged to a file.
- **Plugin host limits.** Small gaps: the WASI resource-table capacity, a size cap in `load_file`, and flushing a plugin's last log line on drop.

### Performance

- **Plugin compilation.** wasmtime is built without `parallel-compilation` or its compile cache, so every plugin is compiled from scratch, on one thread, at every start. Replacing or uninstalling a plugin also compiles the old file while the store is locked.
- **Window waits for plugins.** The window opens only after every plugin is compiled and upgraded. Loading plugins after the window shows would start the app faster.
- **Search index.** The FTS sync triggers scan the whole index on every edit (`kind`/`ref_id` are UNINDEXED).
- **Statement caching.** The hot store queries use `prepare` instead of `prepare_cached`.
- **Day view reloads.** Each ←/→ in the day view reloads its data and then reads the whole week again for the stats.
- **Minute clocks.** The UI keeps four separate minute clocks, and none of them ticks on wake or focus.

### Tooling

- **Test binaries.** `app/src-tauri/tests` builds about 27 integration-test binaries of about 90 MB each. Merging them into one would save about 2 GB of `target/` and most of the link time.
- **Free space check.** `cargo xtask check` cleans `target/` only above 25 GB and ignores free disk space.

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
