# Roadmap

This page covers where Diurna stands and what could come next. None of it is a commitment. `docs/plugin-architecture.md` describes the milestones in detail, and `docs/decisions.md` explains the choices behind them.

## Direction and decisions

The owner's calls, newest first. Agents planning work read this section first: build what is decided, don't reopen what is settled, and put anything that needs the owner's OK under "Waiting for the owner" instead of building it. Each item is recorded as a `D<n>` in `docs/decisions.md` when it is built.

### Decided, being built

Nothing at the moment.

### Decided and built

- **A dialog for start-up failures.** Through `tauri-plugin-dialog` (a new dependency, approved because it also serves the file dialog below): "Diurna is already running" with OK, "Move it aside and start fresh" or "Quit" for a refused or damaged database (moved into `backups/`, never deleted), and the error with the log's path for anything else. (D129)
- **Search cap.** At most 200 hits in today's order plus the total; the palette says "N more — keep typing". (D128)
- **CLI writes while the app runs.** The tool writes as a guest of the app's data folder (no lock, no copy); `add` refuses with exit 3 `other_build` only when the running app's built-ins differ (`docs/designs/outside-changes-design.md` section 3, D127). The two tests that pinned the refusal are replaced.
- **CLI wording.** "--series only applies to delete, edit and type"; the `--following` parenthetical is gone (D112, D113).
- **Plugin places in the palette.** "Running settings", "Geometry Dash settings" and the like in "Go to" (D115). No "loading plugins" line in Settings.
- **Two-digit years in date jumps.** `12/3/27`, `dec 3 '27` and `dec 3, 27` mean 2027; a bare `dec 3 20` stays unread as ambiguous (D88).
- **Enter before the search answer.** Opens the row the user arrowed to; without arrowing, the first hit as before (D114).

### Settled: not planned

- **Week numbers use the calendar year of today** (`w1` on 1 Jan 2027 is 4 Jan 2027), not the ISO week-year; Diurna shows no week numbers (D88, 2026-12-04).
- **Clicking or dragging the all-day and edge strips.** There is no all-day strip; revisit only with untimed items (D125).
- **`/go` and `/help`.** ⌘K and a lone `/` do their work (D118).

### Waiting for the owner

Nothing at the moment. Larger features under Ideas need a direction before they are designed.

## Built

1. **Core app.** Day, week and month views; events and task blocks; repeats with scoped edits; plan vs actual with a live timer; notes; search (items, notes, todos, ghost proposals and places to go to: D88, D114, D115); undo; quick-add; daily backups that can be switched off (D85, D116, D119) and the app log in Settings (D120).
2. **Plugin contract and native host.** The WIT contract and the SDK, with sleep and overhead as built-in plugins.
3. **WASM host.** Plugins run as `wasmtime` components with fuel, deadline and memory limits, and can be installed and uninstalled.
4. **Contract stress test.** Running, Geometry Dash and climbing plugins, which led to WIT 0.2 (collections, commands, settings, parsers).
5. **Task management.** Nested todos with due dates, priorities and estimates, and open blocks that fill with todos.
6. **Explicit item types.** A slash command line and converting an item to another type.
7. **Command-line tool.** `diurna day`, `week`, `search`, `task list`/`add`/`edit`/`done`/`reopen`/`move`/`link`/`unlink`/`delete`, `add` (the quick-add line, also from stdin; `add --lines -` takes many lines as one undo step), `edit` (also `--series ID DATE`, which moves a series, and `--following ID DATE LINE`), `type`, `repeat` (also `repeat ID until DATE|never`), `delete`, `undo`, `backup [PATH]` (a copy of the database, to `backups/` or where PATH says, also while the app runs) and `--json`, over the same data folder through `diurna-api` (D105, D107, D108, D110, D111, D112, D113, D119, D121, D122). Reads and writes work while the app runs (D127; `add` refuses with `other_build` if the running app is a different build). Built-in plugins only.

A tech-debt round followed. It added one baseline schema, schema-driven undo checks, typed validation, wasmtime 50, shared Rust/TypeScript case files and `cargo xtask check`. After it came a round of bug fixes (D72, D73), and then a hardening round: tests audited and tightened across every crate and the UI, a flaky first open fixed (D76), faster search triggers (D77), plugin host limits (D78), recompute backoff (D79), one shared minute clock (D80), a day view that reads its week once (D81) and behaviour-preserving refactors.

## Known issues worth fixing

### Robustness

- **A second launch only says Diurna is running.** A second launch shows "Diurna is already running" and exits (D129); it does not bring the running window forward, which needs `tauri-plugin-single-instance` (D84).

### Performance

- **Measured at scale (2026-12-03).** A 14 MB database built through the api (15,000 one-off items over five years, 25 series with edits and skips, 2,300 notes, 10,000 todos of which 8,000 done) answers every per-view call well under 50 ms in a release build: occurrences of a week or month 1–2 ms, the todo list and sidebar 8–10 ms, block loads and the fill (`Forest::load` included) 12 ms, a search for a word 37 ms with 2,000 hits; a full recompute of the built-ins 3 ms; opening the file 1 ms; `diurna day` 17 ms and `diurna task list` 57 ms. The one exception was a one-character search: 127 ms for 18,000 hits (queries under three characters scan in Rust, D9). The app's search now returns at most 200 hits and the total (D128), and builds only those 200 (the rest are counted), so that call no longer builds 18,000 hits; the release-build time has not been re-measured (in a dev build, a one-letter query over 15,000 items and 10,000 todos went from 420 ms to 86 ms). The command line's `search` still lists everything. Writes on a slow disk cost 0.2–0.4 s each (fsync), which nothing in the UI repeats in a loop.
- **Plugin compilation.** Plugins compile on all cores (D91), but wasmtime is built without its compile cache, so every plugin is compiled from scratch at every start.

### Tooling

- **A store timing test under disk load.** `schema::open_waits_out_a_lock_held_longer_than_a_slow_first_open` (diurna-store) holds a lock for 6 s and failed once with `DatabaseBusy` in the Docker gate while the whole workspace's tests ran on a loaded disk; it passed alone and on the rerun. If it recurs, give the test its own budget or measure the open's busy timeout against the lock it waits out.

## Ideas

Cheapest first within each group.

### Small UI features

None at the moment. (Ghost proposals in search are done: D114; so are the palette's "Go to" places: D115.)

### Larger features

- **`/note` and `/log`.** Reserved names (D65, D118). `/note` waits for a request: an action on the selection with words. `/log` waits for plugin commands that take text (0.3). `/go` and `/help` are not planned: ⌘K and a lone `/` do their work (D118).
- **Timer overrun notification.** A native notification when a running timer passes its planned end.
- **File dialog.** A file dialog and "Open folder" for plugin install and backups.
- **Sleep-cost chip.** A sleep-cost chip in the command line, which needs a hook for plugins to add chips to a reading.
- **Database profiles.** Profiles for manual cloud sync: open another SQLite file, checkpoint on close, and a lock file visible across devices.
- **CLI: more commands and WASM plugins.** Done (D107, D108): ids in the listings, `task done`, `task reopen`, `delete`, `task edit` and `task delete`; D110: `edit` for calendar items (title, time, length, move); D111: `search`, a line from stdin, `task move`, `task link` and `task unlink`; D112: `type`, `repeat` and `edit --series ID DATE` (moving a series), and a terminal or a second line on stdin fails at once. D113: `repeat ID until DATE|never` (a series' end date) and `edit --following ID DATE LINE`. D121: several lines from stdin as one undo step (`add --lines -`, `task add --lines -`). Still to do: load the plugins folder (cached compilation, D91, and a rule for WASM migrations from outside the app) so a plugin's slash commands and fields work from a terminal.

### Plugins and contract

- **Plan accuracy and time estimates.** A plan-accuracy stats plugin, then a time-estimation helper that suggests estimates from similar completed todos. This needs read access to todos in a future contract (0.3).
- **Background events.** Multi-day, untimed items such as "Away: Lisbon", shown as bands across the day headers. They would need a small core addition for untimed multi-day items.
- **Chained events.** An errand run of stops joined by travel legs, which move and reflow together.
- **Custom plugin UI.** A GD progress chart or a "life in weeks" panel, which needs a sandboxed panel mechanism.
- **Contract codegen.** If adding commands gets slow, compare ts-rs or tauri-specta with the bespoke IPC contract check.
- **Trim `Forest::load`.** It reads every todo, done ones included; trim it if that ever shows up in profiles.
