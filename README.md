# diurna

A personal desktop calendar built with Tauri 2, Rust and SQLite, with a WASM plugin system.

Diurna is a personal project and has not been released. It is stable enough for daily use on macOS, but the plugin contract (WIT 0.2) and the database schema can still change without migrations.

## Documentation

- [`ROADMAP.md`](ROADMAP.md): what is built, known issues, and ideas for what comes next.
- [`docs/plugin-architecture.md`](docs/plugin-architecture.md): the architecture, the WIT plugin contract, the crate layout and the milestones.
- [`docs/decisions.md`](docs/decisions.md): the decision log. Code comments cite its entries as `D<n>`.
- [`docs/designs/`](docs/designs): longer design write-ups (task management, slash commands, WIT 0.2, the Geometry Dash level list, the command line, noticing outside changes).
- [`docs/design/`](docs/design) and [`docs/design-notes.md`](docs/design-notes.md): the UI design export and a summary of it.
- [`docs/prototype.html`](docs/prototype.html): the original single-file prototype, the behaviour reference.
- [`wit/diurna-plugin.wit`](wit/diurna-plugin.wit): the plugin contract itself.

## Repository layout

| Path | What it is |
|------|------------|
| `crates/diurna-core` | Domain types, recurrence, quick-add and slash parsing, task fill. |
| `crates/diurna-store` | SQLite store: items, todos, actuals, notes, search, undo. |
| `crates/diurna-sdk` | The plugin SDK (the `Plugin` trait, helpers, WIT conversions). |
| `crates/diurna-host` | The plugin host: registry, recompute, the WASM runtime and its sandbox. |
| `crates/diurna-api` | The api layer the app is built on: plain functions over the store and a clock, the plugin host, the app log and the data folder (location, lock, opening). No Tauri. |
| `crates/diurna-cli` | The `diurna` command-line tool: read days, weeks and todos and add to them from a terminal, over `diurna-api` (D105). |
| `crates/diurna-builtin` | The built-in plugins: events and blocks, sleep, overhead. |
| `crates/diurna-wasm-build` | Builds a plugin crate into a WASM component (used by tests and xtask). |
| `plugins/` | Example WASM plugins: sample, running, climbing, geometry-dash. |
| `app/src-tauri` | The Tauri app: commands, events, the window and the managed `Db` state, over `diurna-api`. |
| `app/ui` | The SolidJS + TypeScript UI. |
| `wit/` | The plugin contract (WIT 0.2). |
| `docker/` | Running the gate in a container with the Tauri system libraries (D83). |
| `xtask` | `cargo xtask` commands: build-plugins, validate, install, check, and app, run and dev for the app. |
| `CLAUDE.md`, `.claude/` | The setup for the AI coding agents that write Diurna: conventions, subagents, skills, path-scoped rules and hooks (see [AI disclosure](#ai-disclosure)). |

## Features

- **Calendar.** Day, week and month views; events and task blocks; repeats; plan versus what actually happened; notes; search (a typed date, `dec 3`, jumps to it; `copy to fri` copies a day or a week, `copy mon-wed to next mon` a range of days, as one undo step); undo; items can be dragged to another time or day, also across the month.
- **Plugins.** Sleep and overhead are built in; others (running, Geometry Dash, climbing) are WASM plugins you install. See [Building a plugin](#building-a-plugin).
- **Task management.**
  - **Nested todos.** A todo can have subtasks, up to 32 levels deep. Each one can have its own due date, priority and estimate. A subtask uses its parent's priority when it has none, the earliest due date up the tree applies, and estimates belong to each todo.
  - **Estimates.** A parent shows your guess next to the sum of its parts. A todo over 90 minutes (a setting) is marked "Too long" with a Split… button.
  - **Open blocks.** Turn on "Fill this block with todos" for a task block, or for one day of a repeating block. Diurna proposes todos that fit its free time, earliest due date first.
  - **Plan all.** Proposals are tentative until you accept them with ✓ (or × to try another block). "Plan all" accepts every proposal at once, and ⌘Z takes it back in one step. Work that fits nowhere is listed under "Doesn't fit", with "Add work time".
  - **Quick syntax.** In the todo field, type `Write report due fri !high 1h30` (due date, priority, estimate). In the quick-add bar, `/todo Write report due fri !high 1h30` adds the same todo, and `/block Work thu 1pm +todos` makes a block that is already open for todos.
- **Quick-add.** Plain text such as `gym tue 6pm 1h` is an event. To make something else, start the line with a slash command: `/block Work thu 1pm +todos`, `/sleep 11:30pm 7am`, `/todo Write report due fri`, or a plugin's type such as `/run 6pm 45m`. Typing `/` lists the commands, and the type chip beside the preview (or Alt+↓) changes the type. To change an item that already exists, use the Type picker in its detail panel. Clicking an empty part of a day or week column puts that day and time (snapped down to the quarter hour) into the line, such as `tue 3:30pm `, and leaves the caret there for the title.

Try it without installing anything: `npm --prefix app/ui run dev`, then open
the preview with `?demo` (see [Preview](#preview)).

## Quick start

Prerequisites: Rust (stable, with `cargo`), Node.js 20.19+ (with npm; the UI
tests need 22.22+ or 24.15+), the platform libraries Tauri needs (see
[Prerequisites](#prerequisites)) and the WASM target for the plugins, added once
with `rustup target add wasm32-wasip2`.

```sh
cargo xtask app    # build everything: all plugins, installed, and the app
cargo xtask run    # the same, then start the app
cargo xtask dev    # development: install the plugins, then the app with hot reload
```

`cargo xtask app` does it all in one go:

1. installs the UI dependencies (`npm ci`) if `app/ui/node_modules` is missing
   or older than `app/ui/package-lock.json`;
2. builds every plugin under `plugins/` (release);
3. builds the release app with the UI embedded; and
4. installs the plugins into the `plugins/` folder of the app's data folder (see
   [Data](#data), e.g. `~/Library/Application Support/app.diurna/plugins` on
   macOS), once everything has built.

The first build takes several minutes (wasmtime and Tauri in release); later
builds are incremental. Quit Diurna before running `cargo xtask app` again.

The app ends up in `target/release/diurna-app` (`target\release\diurna-app.exe`
on Windows). To start it again later without rebuilding, run
`./target/release/diurna-app` from a terminal in the repository and keep the
terminal open. (Double-clicking the bare binary in Finder opens a Terminal
window instead of the app.) `cargo xtask run` rebuilds and reinstalls
everything each time, so if nothing changed, just start the binary.

All plugins in the repo are installed, the sample plugin included. They are
switched on or off in Settings → Plugins; a plugin that is off is not called.

After pulling updates, run `cargo xtask app` again: it reinstalls the UI
dependencies when they changed, rebuilds the plugins and installs the newer
versions over the old ones. A plugin that declares an `upgrade` hook or
command converts its stored data the first time the app starts (none of the
in-tree plugins has one today).

Options: `--skip-plugins` (`app` and `run`) neither builds nor installs the
plugins, and `--debug` (`app` and `run`) builds the app without optimisations,
which is faster and writes `target/debug/diurna-app`. If a step fails the
command stops and says which one; the plugins are only installed after the
builds have succeeded.

## Run

### Prerequisites

- Rust (stable, with `cargo`).
- Node.js 20.19+ (and npm) to build and run the app. The UI tests (vitest,
  jsdom) need 22.22+ or 24.15+.
- For the browser flow tests and the screenshots, a headless Chromium: the
  installed Google Chrome, or Playwright's (`npx --prefix app/ui playwright
  install chromium`, once). Playwright refuses to download on Ubuntu 20.04; its
  Ubuntu 22.04 build runs there:
  `PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu22.04-x64 npx --prefix app/ui playwright install chromium`.
- The platform libraries Tauri needs (on macOS the Xcode command line tools;
  see the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for
  Linux and Windows).

### Install

`cargo xtask app`, `run` and `dev` do this when needed. By hand:

```sh
npm --prefix app/ui ci
```

This also installs the Tauri CLI (`@tauri-apps/cli`) into `app/ui`; there is
no global `cargo-tauri` to install.

### Development

```sh
cargo xtask dev
```

This builds the plugins (release) and installs them into the dev data folder
`app.diurna-dev` (see [Data](#data)), then runs
`npm --prefix app/ui run tauri dev`, which you can also run alone to leave the
plugins as they are. It starts the Vite dev server on port 5173 (it
must be free), compiles the app and opens the window with hot reload for the UI.

Stop it with Ctrl-C in the terminal or by closing the window. Sending SIGTERM to
npm or the Tauri CLI alone leaves Vite running on port 5173.

### Build with the UI embedded

```sh
cargo xtask app [--skip-plugins] [--debug]   # plugins + app
cargo xtask run [--skip-plugins] [--debug]   # the same, then starts the app
```

Both build the plugins and the app, then install the plugins (see the Quick start). To build
only the app, use `--skip-plugins` or call the Tauri CLI directly:

```sh
npm --prefix app/ui run tauri build -- --debug
```

This builds the UI, embeds `app/ui/dist` and writes the executable to
`target/debug/diurna-app` (`target\debug\diurna-app.exe` on Windows). Drop `--debug` for an optimised build in
`target/release`. `bundle.active` is `false`, so no installer is produced.

Equivalent without the Tauri CLI:

```sh
npm --prefix app/ui run build
cargo build -p diurna-app --features tauri/custom-protocol
```

Without `tauri/custom-protocol` the binary loads the UI from the dev server
instead of embedding it, so a plain `cargo build` is only useful together with
`tauri dev`.

### Preview

The interface runs in a plain browser on sample data (the design's example
week, with a fixed clock of Wednesday 14 October 2026, 2:20pm), without the
Rust backend:

```sh
npm --prefix app/ui run dev
```

Then open <http://localhost:5173/?demo>; add `&theme=dark` or `&theme=light`
to force a theme. The preview exists only in the dev server and is not part of
a production build.

To capture the design-review screenshots (every view in light and dark, as PNGs
in `app/ui/shots/`, git-ignored):

```sh
npm --prefix app/ui run shots
```

This starts its own dev server and a headless browser (installed Google
Chrome, else Playwright's cached Chromium; nothing is downloaded) and stops
both when done.

The browser flow tests drive the same preview in headless Chromium, as a user
would: quick-add, search, undo, todos, proposals, settings, and a layout check
of every view at desktop, laptop, tablet and phone widths in both themes
(nothing cut off by the window edge, the theme applied). A flow fails if the
page logs an error.

```sh
npm --prefix app/ui run e2e
```

They live in `app/ui/e2e/`, run with vitest and Playwright, and leave
screenshots for review in `app/ui/e2e-output/` (git-ignored; a failed flow's
shot goes in `failed/`). They test the interface against the demo's in-memory
backend; the Rust side of each command is covered by the IPC contract tests in
`app/src-tauri/tests`.

### Data

The database is `diurna.sqlite` in the app data directory (the identifier is
`app.diurna`):

- macOS: `~/Library/Application Support/app.diurna/`
- Linux: `$XDG_DATA_HOME/app.diurna/` (default `~/.local/share/app.diurna/`)
- Windows: `%APPDATA%\app.diurna\`

Diurna does not migrate its database between builds. A build that finds a
database made by an older one stops with "this database was made by an older
build of Diurna; delete it to start fresh": delete `diurna.sqlite` (and its
`-wal` and `-shm` files) and start again. The message is printed on stderr as
the app fails to start and is also written to the log file (below), so a
bundled app that does not open leaves it in `logs/diurna.log`. Before it
stops, Diurna copies the refused database (and its `-wal` and `-shm` files) to
`backups/refused-diurna-<date and time>.sqlite` in the data folder and the
message says where, so deleting the original loses nothing; these copies are
never deleted by the app. A database from a newer build is refused and copied
the same way.

Diurna backs the database up once a day: the first time it starts on a day, and
at the first recompute after midnight if it is left running, it writes
`backups/daily-YYYY-MM-DD.sqlite` in the data folder (a full copy, made while
the app runs). It keeps the newest seven (Settings, Data and backup, sets 1 to
60) and deletes older `daily-...` files; the same page has a "Daily backup" switch
that turns it off (then nothing is copied and nothing is deleted);
the other files in `backups/` (backups you made in Settings, the copies made
before a plugin upgrade, refused databases) are never touched. A failed backup
shows in the log of the built-in `core` plugin and does not stop the app. To
restore one, quit Diurna and copy a backup over `diurna.sqlite`, deleting the
`-wal` and `-shm` files next to it (there is no restore button yet). `diurna
backup` (below) writes the same copy as Settings' "Back up now" from a
terminal, also while Diurna runs.

Diurna keeps a log file, `logs/diurna.log` in the data folder, for what would
otherwise only go to stderr: a start that failed (the whole error), a plugin
recompute that failed and will be retried (with how many failures in a row and
when the next try is), the first recompute that works again after failures, and
a daily backup that failed. Each line is a local time, `INFO`, `WARN` or `ERROR`
and one line of text. When the file is over 1 MiB the next write renames it to
`diurna.log.1`, replacing the older one, and starts a new file, so the log
takes up to about 2 MiB; nothing else deletes it. Settings, Data and backup,
shows the last 200 lines (newest at the bottom) with a Refresh button, and the
file's path.

Debug builds (`cargo xtask dev`, `app --debug`, `run --debug`) use their own
data folder, `app.diurna-dev` next to the installed app's, so they never touch
its database or plugins. Only one Diurna can use a data folder at a time: a
second one started on the same folder stops with "Diurna is already running
with the data folder ...; close it first", printed on stderr like other start
failures. The lock is released when Diurna quits, even if it crashes.

### Command line

`diurna` reads the calendar and adds to it from a terminal, on the same data
folder as the app. Build it with `cargo build -p diurna-cli` (the binary is
`target/debug/diurna`) or install it with `cargo install --path crates/diurna-cli`.

```
diurna day                          today's items
diurna day show fri                 a day: today, tomorrow, yesterday, a weekday, M/D or YYYY-MM-DD
diurna week                         Monday to Sunday of this week
diurna task list [--all]            open todos as a tree (--all adds the done ones)
diurna task add Write report due fri !high 1h30
diurna task edit 3af3 Write the report due mon   a todo takes the line's text and the fields it states
diurna task done 3af3        mark a todo done (with its open parts); task reopen undoes it
diurna task delete 3af3      delete a todo with its parts
diurna task move 3af3 --under 91c0   a todo becomes a part of another (its parts go with it); --top makes it a root again
diurna task link 3af3 8b63 [fri]     link a todo to an item's occurrence (a series needs the day); task unlink 3af3 detaches it
diurna delete 8b63          delete an item; of a series: delete 8b63 fri (that day) or delete 8b63 --series (all)
diurna edit 8b63 Lifting 4pm        an item takes what a quick-add line states: title, time, length, date
diurna edit 8b63 fri 4pm            a series: that day (it becomes its own item); edit --series 8b63 9am for every day
diurna type 8b63 block [fri]        change an item's type; a series: fri (that day), --following fri, or --series
diurna repeat 8b63 weekly           change the repeat; repeat 8b63 never fri keeps only that day
diurna edit --series 8b63 mon       move a series' first day
diurna edit --following 8b63 fri 4pm  a series: that day and the ones after take the line (a new series from that day)
diurna repeat 8b63 until 12/31      the last day of a series; repeat 8b63 until never clears it
diurna add Gym tomorrow 6pm 1h      the quick-add line; /block, /sleep and /todo work
diurna add --dry-run Gym fri 6pm    say what would be added, write nothing
diurna search gym                   items (titles, notes) and todos that contain the text; read-only
echo "Gym fri 6pm" | diurna add -   the line from stdin: also task add -, edit ID [DATE] -, edit --following ID DATE -, task edit ID -
printf 'Gym fri 6pm\n/todo Pack bag\n' | diurna add --lines -   every line of stdin, one undo step (also task add --lines -)
diurna undo 42                      revert change 42, if it is still the latest; a write prints `undo: diurna undo 42` on stderr (a terminal only)
diurna backup                       copy the database to backups/diurna-DATE-HHMM.sqlite and print the path (works while Diurna runs)
diurna backup ~/Dropbox             the same file name, in that folder; diurna backup ~/b/copy.sqlite writes that new file
diurna data-dir                     the data folder in use
diurna help                         the full usage (also -h, --help)
diurna --version                    the version (also -V; with --json: {"version": "..."})
```

- **Undo.** After a write that recorded an undo step, a text-mode `diurna` prints
  `undo: diurna undo 42` on **stderr**, but only when stderr is a terminal: a script's
  output is unchanged and `--json` never prints it (it carries `undo_step`). A write that
  changed nothing (`Already done`, `Unchanged`) records no step and prints no hint.

- A lone `-` as the line of `add`, `task add`, `edit ID [DATE]`, `edit
  --following ID DATE` and `task edit ID` reads it from standard input: one line (surrounding whitespace, a leading
  byte order mark and blank lines are dropped; a lone `\r` ends a line); none,
  or more than one, is a usage error (exit 2) and nothing is written, and the
  second line fails at once, without waiting for the end of the input. A
  terminal as standard input is refused (pipe the line to it). Standard input is
  read only for that `-`; `--` makes a `-` the text.
- `add --lines -` and `task add --lines -` read every non-blank line of standard
  input (at most 1000 lines and 1 MiB) and add them as one undo step, so
  `diurna undo STEP` removes them all; `add` lines may mix items and `/todo`
  lines, and `--dry-run` works. Every line is checked first: the first that
  fails stops the run with `line 5: ...` (the line's number in the input, blank
  lines counted), exit 1, and nothing is written.
- `type [--series | --following] ID TYPE [DATE]` takes a slash name or alias of
  the built-in plugins (`event`, `block` or `task`, `sleep`, with or without the
  `/`) or a full type id; `repeat ID RULE [DATE]` takes `daily`, `weekdays`,
  `weekly` or `never`. Both are one undo step and say `Unchanged: ...` and record
  nothing when they would change nothing (`repeat ID until DATE|never` sets or
  clears a series' last day; a one-off has none and refuses, and a day before
  the series' first day is the api's error). Leaving `block` sends its open todos
  back to the pool, and a morning item made `sleep` is filed under the day before.
- `search TEXT...` prints one line per hit: an item as `date  time  title  id`
  (a matching note adds `note: snippet`), a todo as `[ ] text  id`;
  `No matches.` and exit 0 when there are none. `--json` prints
  `{query, hits}` with the hits as the app's search receives them.
- `task move ID --under PARENT` / `--top` and `task link ID ITEM [DATE]` /
  `task unlink ID` are one undo step each and say `Already ...` and record
  nothing when they would change nothing. Moving a todo under its own part is
  refused (`invalid`, a cycle).
- `task list`, `day` and `week` end each line with a short id (the first 8
  characters of the id). Commands that take an `ID` accept the whole id or any
  start of it from 4 characters on that names exactly one todo or item; an
  ambiguous start is an `invalid` error listing the candidates, an unknown one
  is `not_found`. `--json` carries the whole ids.
- `delete` of a series needs a day (`delete ID fri`, only that day goes) or
  `--series` (every day goes); with neither it refuses and changes nothing. A
  one-off is deleted whole. `task done` on a done todo (and `reopen` on an open
  one) succeeds, says so and records nothing. `--json` of these prints the id,
  what changed and the `undo_step`.
- `task edit ID TEXT...` reads TEXT as a task line, like `task add`: the todo
  takes its text and only the fields the line states (due, `!priority`,
  estimate), and keeps the others. `--no-due`, `--no-priority` and
  `--no-estimate` clear a field (not together with that field in the line). The
  edit is one undo step; one that changes nothing says `Unchanged` and records
  nothing. `task delete ID` removes the todo with its parts (`Deleted todo:
  Write report (and 2 parts)`), also one undo step.
- `edit ID [DATE] LINE...` reads LINE like quick-add and the item takes only
  what the line states (title words, a time or range, a length, a date, which
  moves it); the rest stays, so `edit 8b63 4pm` keeps the title and the length.
  A first word that reads as a date (`fri`, `tmr`, `12/10`) is the DATE, so a title
  that starts with one (`Friday dinner`) needs an explicit date before it:
  `edit ID fri Friday dinner`.
  A series needs a DATE before the line (that day becomes an item of its own,
  the others stay) or `--series` (every day); with neither it refuses. `edit
  --series ID DATE` moves the series' first day (a weekly series follows the new
  weekday), alone: other changes come in a step of their own. `edit --following
  ID DATE LINE` changes that day and the ones after in place (a new series from
  that day; a date in the line is refused, since it cannot move them); on a
  one-off DATE must be its own day. A line that begins with a slash command (a
  type change), states a repeat word or `+todos` is refused; the first two
  refusals name the command line's way, `diurna type ID TYPE` or `diurna repeat
  ID RULE`. One undo step; a line that changes nothing
  says `Unchanged` and records nothing. `--json` of a line that the reader had
  words to warn about carries them as `warnings` (text prints them on stderr).
- `--json` (anywhere) prints one JSON object instead of text; an error is a
  `{"error":{"code","message"}}` object on stderr. `--` ends the options, so a
  todo can be about `--json`. A word that starts with a dash is an option, so
  `task add Buy milk -urgent` is a usage error; write `task add -- Buy milk -urgent`.
  A `-h` or `--help` among the words of `add`, `task add`, `edit` or `task edit` is
  a usage error too (it would otherwise print the usage and add nothing), as is `-V`.
  A mistyped command or `task` subcommand names the nearest one (`did you mean task?`).
- The `--json` shape of every command. Write results share their keys: `item_id` is the
  item changed (`id` stays, for what scripts already read), `id` is the todo changed,
  `changed` says whether anything was written, `undo_step` is what `undo` takes (`null`
  if nothing was recorded).

  | Command | `--json` object |
  | --- | --- |
  | `day [DATE]` | `date`, `occurrences` |
  | `week [DATE]` | `from`, `to`, `occurrences` |
  | `task list` | `todos` |
  | `search` | `query`, `hits` |
  | `data-dir` | `data_dir`, `database`, `exists` |
  | `backup` | `path` |
  | `add` | `reading`, `added` (`id`, `warnings`, `undo_step`), `id`, `undo_step`, `warnings` (a dry run: `added`, `id` and `undo_step` are `null`) |
  | `add --lines -` | `added` (a list of `line`, `kind`, `reading`, `id`, `warnings`), `undo_step` |
  | `task add` | `id`, `warnings`, `undo_step` |
  | `task add --lines -` | `added` (a list of `line`, `id`, `warnings`), `undo_step` |
  | `task edit` | `todo`, `changed`, `undo_step`, `warnings` |
  | `task done`, `task reopen` | `id`, `text`, `done`, `changed`, `undo_step` |
  | `task delete` | `id`, `text`, `parts`, `changed` (always `true`), `undo_step` |
  | `task move` | `id`, `text`, `parent_id`, `parent_text`, `changed`, `undo_step` |
  | `task link` | `id`, `text`, `item_id`, `title`, `date`, `changed`, `undo_step` |
  | `task unlink` | `id`, `text`, `changed`, `undo_step` |
  | `delete` | `item_id`, `id`, `title`, `scope`, `date`, `changed` (always `true`), `undo_step` |
  | `edit` | `item_id`, `from_id`, `scope`, `changed`, `undo_step`, `title`, `date`, `start_min`, `dur_min`, `warnings` (a series: `starts`) |
  | `type` | `item_id`, `from_id`, `title`, `type_id`, `scope`, `date`, `filed_date`, `unlinked_todos`, `changed`, `undo_step` |
  | `repeat` | `item_id`, `id`, `title`, `recur`, `date`, `changed`, `undo_step` |
  | `repeat ID until` | `item_id`, `id`, `title`, `recur`, `until`, `changed`, `undo_step` |
  | `undo` | `id`, `undo_step` (both the step undone), `label` |
  | `--version` | `version` |
- The folder is `--data-dir DIR`, else `$DIURNA_DATA_DIR`, else the app's own
  (a debug build of `diurna` uses `app.diurna-dev`, like a debug build of the
  app; a release build uses `app.diurna`).
- Reading works while Diurna is running and never changes the database (SQLite may leave its `-wal` and `-shm` files beside it).
  So does `backup`: it reads the database through a read-only connection and writes the copy
  to a new file in `backups/` (`--json` prints `{"path"}`); it never overwrites a file.
  `backup PATH` writes elsewhere: into the folder `PATH` (with the same file name) or to the new
  file `PATH`, relative to the current directory. The folder must exist (it is not created), an
  existing file is refused (exit 1), and `-` is not accepted: a backup is a file, not standard output.
  The daily backup's pruning only looks in `backups/`, so such a copy is never deleted.
  Adding, completing, editing, deleting and undoing work while the app runs too (D127): the tool
  writes as a guest of the app's data folder, takes no lock and makes no copy, and SQLite
  makes the two wait for each other. The app notices the change within a second and
  reloads. The one refusal is `add`, `edit` and `type` when the running Diurna is a different build
  whose built-in plugins have upgraded the stored data differently (they read plugin data):
  it exits with code 3 (`other_build` in `--json`), changes nothing and names the plugins,
  and `task add`, `undo` and the rest still work. Close the app to `add`, `edit` or `type`. A database from an older or newer build than the tool's is
  refused (exit 1) with the app running or not. Each change is one step in the undo
  history, which the app's Undo reverts too.
- Only the built-in plugins are loaded. A slash command from another plugin
  (`/run 5k`) is refused rather than added as a plain event.
- Exit codes: 0 done, 1 failed, 2 a usage mistake, 3 `add`, `edit` or `type` while the
  running app is a different build. `diurna help` lists everything.

## Checks

One command runs the whole gate and stops at the first failing step:

```sh
rustup target add wasm32-wasip2   # once
cargo xtask check                 # about as long as a full build and test run
cargo xtask check --quick         # skips the all-features build and the UI
```

It runs, in order: `cargo fmt --check`; `cargo build --workspace`; the same with
`--all-features`; `cargo test --workspace`; `cargo test -p diurna-sdk
--features guest` (guest bindings and conversions, natively); `cargo clippy
--workspace --all-targets -- -D warnings`; clippy for the SDK (guest code) and
the plugins on `wasm32-wasip2`;
`cargo doc --workspace --no-deps` with `RUSTDOCFLAGS="-D warnings"`; and the UI
build, unit tests and browser flow tests (`npm --prefix app/ui run build` /
`test` / `e2e`). If `target/` is
over 25 GiB, or the disk has under 4 GiB free (and `target/` is at least
1 GiB), it empties `target/` first, as `cargo clean` would but keeping the folder (it may be a mount point, as in Docker), and says why. There is no CI; this is
the check.

The tests that run a plugin as a WASM component build it first, so they need
the `wasm32-wasip2` target (`rustup target add wasm32-wasip2`); with
`DIURNA_SKIP_WASM=1` they are skipped instead of failing when it is missing.

### Checking in Docker

On a host whose OS can't provide Tauri 2's system libraries (webkit2gtk-4.1 and
libsoup-3.0 need Ubuntu 22.04 or later), `docker/check.sh` runs the gate in an
Ubuntu 24.04 container that has them, with Rust, Node and Playwright's Chromium
pinned in `docker/Dockerfile` (D83):

```sh
docker/check.sh                              # cargo xtask check
docker/check.sh cargo xtask check --quick
docker/check.sh cargo test -p diurna-app     # any command
```

It builds the image the first time and whenever the Dockerfile changes, mounts
the repository, and runs as your user. The container keeps its build in the
Docker volumes `diurna-target` and `diurna-cargo`, so it never shares `target/`
with host builds; `docker volume rm diurna-target diurna-cargo` frees the space
(the first full run builds everything again, about 14 GB).

## Building a plugin

A plugin is a crate that implements `diurna_sdk::Plugin` and calls
`diurna_sdk::export!(MyPlugin);` once (see `plugins/sample` and the
`diurna-sdk` crate docs). It depends on `diurna-sdk` only and has
`crate-type = ["cdylib", "rlib"]`. Build the WASM component with

```sh
rustup target add wasm32-wasip2
cargo build --target wasm32-wasip2 -p diurna-sample-plugin   # quick, unoptimised
# -> target/wasm32-wasip2/debug/diurna_sample_plugin.wasm
cargo xtask build-plugins   # what gets installed: --profile plugin --locked
# -> target/wasm32-wasip2/plugin/diurna_sample_plugin.wasm
```

The guest bindings only exist on `wasm32` targets, so the same crate still
builds and unit-tests natively with the normal `cargo build`/`cargo test`.

The SDK builds plugins for contract `diurna:plugin@0.2.0`
(`wit/diurna-plugin.wit`). The app loads only those: it reads the
version of the component's `manifest` export, and rejects any other contract
version.

`cargo xtask` wraps the steps around the build:

```sh
cargo xtask check [--quick]              # the whole gate, see Checks
cargo xtask build-plugins                # every crate under plugins/ -> target/wasm32-wasip2/plugin/*.wasm
cargo xtask validate <wasm>              # the checks the app runs when it loads a plugin
cargo xtask install <wasm> [--dir <dir>] # validate, then copy to <dir>/<plugin id>.wasm
cargo xtask app [--skip-plugins] [--debug]  # build all plugins and the app, install the plugins
cargo xtask run [--skip-plugins] [--debug]  # the same, then start the app
cargo xtask dev                          # build + install all plugins, then the app with hot reload
```

- `build-plugins` builds with `--locked` in the workspace's `plugin` profile
  (`[profile.plugin]`: stripped, LTO, `opt-level = "s"`) and without the outer
  `RUSTFLAGS`: the same profile, lockfile and flags as the tests. It prints the
  `.wasm` files it built and tells you to run `rustup target add wasm32-wasip2`
  if the target is missing.
- `validate` uses the host's own loader, so it accepts exactly what the app
  would: a component of the `diurna:plugin` `0.2.x` world
  whose imports are all on the allowlist, which instantiates within the sandbox limits and whose
  `describe` returns a valid manifest. It prints the plugin's id, name,
  version, contract version, what it provides (item types, extensions,
  collections, commands, keywords, the collections it reads), and its imports and exports; any failure exits
  non-zero with the reason. `validate` and `install` read regular files of at
  most 64 MiB, as the app does.
- `install` validates first. Without `--dir` it writes to the installed
  (release) app's `plugins/` folder (see Data above, e.g.
  `~/Library/Application Support/app.diurna/plugins` on macOS), creating it if
  needed. Installing the same plugin again replaces it and prints the old and
  new version; a file of that name that holds a different plugin is never
  overwritten.
- `app`, `run` and `dev` run `build-plugins` and `install` for every
  crate under `plugins/` (see the Quick start), so you rarely call those two by
  hand. They install into the plugins folder of the data folder the app they
  build uses: `app.diurna` for `app` and `run`, `app.diurna-dev` for `--debug`
  and for `dev`.

### Installing a plugin in the app

The app loads every `*.wasm` in its `plugins/` folder when it starts and runs
the plugins next to the built-in ones. There are two ways to add one:

- Run `cargo xtask app` to install all the plugins in the repo at once, or copy
  one with `cargo xtask install <wasm>` (restart the app), or
- open Settings → Plugins, press **Install from file**, paste the full path of
  the `.wasm` and press Install. The component is validated like
  `cargo xtask validate`, copied to `plugins/<plugin id>.wasm` and started at
  once; installing a plugin that is already running replaces it (the new
  version starts healthy).

**After updating Diurna,** rebuild and reinstall the external plugins (Geometry
Dash, climbing, running and the like) to get their new versions: run `cargo xtask app` (or `cargo xtask dev`), which rebuilds and
reinstalls every plugin in the repo. By hand, run `cargo xtask build-plugins`,
then `cargo xtask install <wasm>` for each, or Settings → Plugins → **Install
from file**. The `.wasm` already in the app's `plugins/` folder keeps
running its old version until you do. The built-in plugins update with the app.
There is no backwards compatibility while Diurna is a solo project (D66):
after an update, a database from an older build is refused and must be
deleted.

In Settings → Plugins, a plugin's detail has a switch that turns it off (it is
not called and shows an "Off" badge; the choice is kept across restarts),
**View log** (what it logged and its failed calls, last 200 lines), and
**Uninstall** (installed plugins only, after a confirmation). Uninstalling
removes the file and the plugin, its proposals and its log; the data it stored
in the database (item fields, settings, dismissed proposals) and the items of
its types stay, so installing it again picks them up. A degraded plugin's
notice shows the latest log lines, **Retry now** and **Full log**.

Files that do not load are listed under "Not loaded" with the reason: a file
that is not a valid plugin (or whose id is a built-in's), and a second file
that provides a plugin id another file already provides. Of two files with
one id, `<id>.wasm` is loaded if it is one of them, otherwise the first by
file name. Fix or remove the file and restart the app.

### Sandbox limits

A plugin runs in a deny-all WASI sandbox (DECISIONS D36). The component may
import only `diurna:plugin/host` and the small WASI baseline Rust std needs
(`diurna_sdk::ALLOWED_IMPORTS`, pinned to WASI `0.2.x` and `diurna:plugin`
`0.2.x`); the host rejects anything else when it validates or loads the
component. In practice:

- Crates that pull in `getrandom`, `rand` or `uuid` (random IDs) import
  `wasi:random/random`, and `std::fs`, sockets and network crates import
  `wasi:filesystem`, `wasi:sockets` or `wasi:http`. All of these are rejected.
  Derive IDs from the data instead (e.g. the proposal key).
- Environment variables and command-line arguments are empty, stdin is empty,
  and stdout/stderr go to the plugin's log.
- Clocks are fixed: they always read the same instant, so a plugin cannot
  observe time. Use `Context::today` and `Context::now`.

## Dependencies

The direct dependencies the repository declares, and why each is there. The
exact versions are in `Cargo.lock` and `app/ui/package-lock.json`; transitive
dependencies are not listed. Shared Rust versions are declared once in
`[workspace.dependencies]` in `Cargo.toml`. The workspace crates depend on each
other too (internal path dependencies, not listed); see the crate layout in
`docs/plugin-architecture.md`. The plugin crates under `plugins/` declare no
external crates, only `diurna-sdk` (and, as dev-dependencies, `diurna-wasm-build`
and `diurna-host`).

### Rust (app and libraries)

| Dependency | Used by | Why |
| --- | --- | --- |
| `tauri` 2 | `diurna-app` | Desktop shell, window and IPC commands; the `test` feature (dev) adds the mock runtime for the IPC contract tests. |
| `tauri-build` 2 (build-only) | `diurna-app` | `build.rs` generates the Tauri context and capability schemas. |
| `tauri-plugin-dialog` 2.8 | `diurna-app` | Native message dialogs for a failed start (D129), used from Rust only, so no capability permission; later the file dialog. 2.8 is the newest line that runs on `tauri` 2.12 (2.9 needs 2.13). |
| `rusqlite` 0.40, feature `bundled` | `diurna-store` | The SQLite store, with SQLite (FTS5 trigram search included) compiled in. |
| `serde` 1, feature `derive` | `diurna-core`, `diurna-sdk`, `diurna-api` | Serialisation of domain types, the plugin SDK types and the IPC data; also a dev-dependency of `diurna-store`, `diurna-builtin` and `diurna-app`. |
| `serde_json` 1 | `diurna-sdk`, `diurna-store`, `diurna-api`, `diurna-cli` | JSON for plugin field values, manifests, settings and IPC payloads (also a dev-dependency of `diurna-builtin` and `diurna-app`); the store adds `float_roundtrip` so a number reads back as the same `f64`. |
| `thiserror` 2 | `diurna-core`, `diurna-sdk`, `diurna-store`, `diurna-host`, `diurna-api`, `diurna-cli` | Typed error enums in the library crates. |
| `anyhow` 1 | `diurna-app`, `xtask` | Error handling in the app binary (`run()`) and in the developer tool; never in the libraries. |
| `chrono` 0.4, default features off, `std` + `clock` | `diurna-api` | The system clock and local time zone behind `SystemClock`. |
| `uuid` 1, feature `v4` | `diurna-store` | Random ids for new items; host side only, plugins may not import `wasi:random` (D36). |
| `wasmtime` 50, features `runtime`, `cranelift`, `component-model`, `std`, `parallel-compilation` | `diurna-host` | Runs plugin components with per-call fuel and epoch limits (D19, D37, D38); the first four features are the minimum for compiling and running components, and `parallel-compilation` (which brings `rayon`) compiles a plugin's functions on all cores, about 3× faster (D91). |
| `wasmtime-wasi` 50, feature `p2` | `diurna-host` | The deny-all WASI preview 2 baseline the plugins' Rust std needs (D36); stays on the same release as `wasmtime`. |
| `bytes` 1 | `diurna-host` | `Bytes`, named by the stdout/stderr stream trait signatures that capture plugin logs. |
| `tokio` 1, default features off | `diurna-host` | Only the `AsyncWrite` trait named by those same `wasmtime-wasi` stream signatures; no runtime is started. |
| `tempfile` 3 | `diurna-host` | Atomic writes into the plugins folder (`plugin_files`); also a dev-dependency, see below. |

### Rust (plugins and SDK guest side)

| Dependency | Used by | Why |
| --- | --- | --- |
| `wit-bindgen` 0.63, features `macros` (+ `realloc` on `wasm32`) | `diurna-sdk` | Guest bindings for `wit/diurna-plugin.wit`; always on for `wasm32`, behind the `guest` feature on the host so the store and host never compile them (D23). Not pinned to the host's toolchain: the generator runs at compile time and only the finished component reaches the host, so two `wit-parser` versions in `Cargo.lock` are fine (D19, TD-16). |

### Rust (dev and build tooling)

| Dependency | Used by | Why |
| --- | --- | --- |
| `wit-parser` 0.261.0 (`std`, + `decoding` in `diurna-wasm-build`) | `diurna-wasm-build`; dev: `diurna-sdk`, `diurna-host` | Reads the built component's imports and exports, and the WIT files in the SDK parity tests; pinned to wasmtime 50's version (D19). |
| `wit-component` 0.261 (dev-only) | `diurna-host` | Wraps a core module into the smallest 0.2 plugin component for tests; same wasm-tools generation as `wit-parser` and wasmtime (see D19). |
| `wat` 1 (dev-only) | `diurna-host`, `diurna-api`, `xtask` | Writes deliberately bad or minimal components and modules as text in tests. |
| `wasmtime` feature `wat` (dev-only) | `diurna-host` | Lets tests load a component given as text. |
| `serde-reflection` 0.6 (dev-only) | `diurna-app` | Traces the IPC result DTOs so the contract test checks nullability and base types against the real Rust types (TD-13). |
| `tempfile` 3 (dev-only) | `diurna-store`, `diurna-api`, `diurna-cli`, `diurna-app`, `xtask` | Scratch databases, plugin folders and data folders in tests. |
| `rusqlite` feature `trace` (dev-only) | `diurna-store` | Lets a test count the statements a query runs. |
| `rusqlite` 0.40 (dev-only) | `diurna-cli`, `diurna-api`, `diurna-app` | Makes a database file of an older build and holds a write transaction in the command line's tests; the api's and the app's tests build the SQLite errors its error mapping reads. |
| `serde_json` 1 | `diurna-wasm-build`, `xtask`; dev: `diurna-core` | Reads `cargo --message-format json` and `cargo metadata` output; round-trip tests in core. |
| `dirs` 7 | `diurna-api` (and so `xtask`) | Finds the user data folder exactly as Tauri does, so `xtask install` writes to the app's `plugins/` folder. |

### UI runtime (npm)

`app/ui/package.json`, `dependencies`. All use caret ranges; none is pinned.

| Dependency | Used by | Why |
| --- | --- | --- |
| `solid-js` ^1.9.17 | `app/ui` | The UI framework (SolidJS, D2). |
| `@tauri-apps/api` ^2.12.3 | `app/ui` | `invoke` for the backend commands and `listen` for host events. |

### UI dev and test tooling (npm)

`app/ui/package.json`, `devDependencies`; none ships in the app. All use caret ranges.

| Dependency | Used by | Why |
| --- | --- | --- |
| `vite` ^8.3.4 | `app/ui` | Dev server (port 5173) and production bundle. |
| `vite-plugin-solid` ^2.11.14 | `app/ui` | Compiles Solid JSX in Vite and Vitest. |
| `typescript` ^7.0.2 | `app/ui` | Type-checking (`tsc --noEmit`) in `build` and `test`. |
| `vitest` ^5.0.3 | `app/ui` | The test runner, for the unit tests and the browser flow tests (`npm run e2e`). |
| `jsdom` ^30.1.2 | `app/ui` | The DOM the Vitest tests run in. |
| `@solidjs/testing-library` ^0.8.10 | `app/ui` | Renders Solid components in tests. |
| `@testing-library/user-event` ^14.6.7 | `app/ui` | Simulates typing and clicking in tests. |
| `@testing-library/jest-dom` ^7.0.1 | `app/ui` | DOM matchers such as `toBeInTheDocument`, set up in `src/test/setup.ts`. |
| `@tauri-apps/cli` ^2.12.2 | `app/ui` | The `tauri dev` / `tauri build` commands behind `npm run tauri`; no global `cargo-tauri` needed. |
| `playwright` ^1.64.0 | `app/ui` | Drives a headless browser for the design-review screenshots (`npm run shots`) and the browser flow tests (`npm run e2e`); it never downloads a browser itself. |

### Toolchain

Not declared in a manifest; see [Prerequisites](#prerequisites) for versions and
setup.

- Rust stable with `cargo`, plus the `wasm32-wasip2` target (`rustup target add
  wasm32-wasip2`) to build plugins as WASM components.
- Node.js and npm for the UI, its tests and the Tauri CLI.
- The platform libraries Tauri needs (Xcode command line tools on macOS; see the
  Tauri prerequisites for Linux and Windows).
- Optional: Docker, to run the gate where those libraries can't be installed
  ([Checking in Docker](#checking-in-docker)).

## AI disclosure

Much of the code in this repository is written by AI coding agents working
under the direction of Christopher Priebe, who decides what gets built and takes full
responsibility for all of it. Not every change is reviewed line by line, and
the git history says which ones were: a change the maintainer reviewed is
committed under the maintainer's name with a `Co-Authored-By: Claude`
trailer, and a change made without that review has Claude as its only author.
Every change passes the same automated gate regardless of who wrote it, and
any defect is the maintainer's to fix.
