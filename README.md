# diurna

A personal desktop calendar built with Tauri 2, Rust and SQLite, with a WASM plugin system.

Diurna is a personal project and has not been released. It is stable enough for daily use on macOS, but the plugin contract (WIT 0.2) and the database schema can still change without migrations.

## Documentation

- [`ROADMAP.md`](ROADMAP.md): what is built, known issues, and ideas for what comes next.
- [`docs/plugin-architecture.md`](docs/plugin-architecture.md): the architecture, the WIT plugin contract, the crate layout and the milestones.
- [`docs/decisions.md`](docs/decisions.md): the decision log. Code comments cite its entries as `D<n>`.
- [`docs/designs/`](docs/designs): longer design write-ups (task management, slash commands, WIT 0.2, the Geometry Dash level list).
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
| `crates/diurna-builtin` | The built-in plugins: events and blocks, sleep, overhead. |
| `crates/diurna-wasm-build` | Builds a plugin crate into a WASM component (used by tests and xtask). |
| `plugins/` | Example WASM plugins: sample, running, climbing, geometry-dash. |
| `app/src-tauri` | The Tauri app: commands, the `api` module, plugin hosting. |
| `app/ui` | The SolidJS + TypeScript UI. |
| `xtask` | `cargo xtask` build, install, check and validate commands. |
| `CLAUDE.md`, `.claude/` | The setup for the AI coding agents that write Diurna: conventions, subagents, skills, path-scoped rules and hooks (see [AI disclosure](#ai-disclosure)). |

## Features

- **Calendar.** Day, week and month views; events and task blocks; repeats; plan versus what actually happened; notes; search; undo.
- **Plugins.** Sleep and overhead are built in; others (running, Geometry Dash, climbing) are WASM plugins you install. See [Building a plugin](#building-a-plugin).
- **Task management.**
  - **Nested todos.** A todo can have subtasks, up to 32 levels deep. Each one can have its own due date, priority and estimate. A subtask uses its parent's priority when it has none, the earliest due date up the tree applies, and estimates belong to each todo.
  - **Estimates.** A parent shows your guess next to the sum of its parts. A todo over 90 minutes (a setting) is marked "Too long" with a Split… button.
  - **Open blocks.** Turn on "Fill this block with todos" for a task block, or for one day of a repeating block. Diurna proposes todos that fit its free time, earliest due date first.
  - **Plan all.** Proposals are tentative until you accept them with ✓ (or × to try another block). "Plan all" accepts every proposal at once, and ⌘Z takes it back in one step. Work that fits nowhere is listed under "Doesn't fit", with "Add work time".
  - **Quick syntax.** In the todo field, type `Write report due fri !high 1h30` (due date, priority, estimate). In the quick-add bar, `/todo Write report due fri !high 1h30` adds the same todo, and `/block Work thu 1pm +todos` makes a block that is already open for todos.
- **Quick-add.** Plain text such as `gym tue 6pm 1h` is an event. To make something else, start the line with a slash command: `/block Work thu 1pm +todos`, `/sleep 11:30pm 7am`, `/todo Write report due fri`, or a plugin's type such as `/run 6pm 45m`. Typing `/` lists the commands, and the type chip beside the preview (or Alt+↓) changes the type. To change an item that already exists, use the Type picker in its detail panel.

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

This builds and installs the plugins (release), then runs
`npm --prefix app/ui run tauri dev`, which you can also run alone to leave the
installed plugins as they are. It starts the Vite dev server on port 5173 (it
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
the app fails to start, so run Diurna from a terminal to see it.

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
1 GiB), it runs `cargo clean` first and says why. There is no CI; this is
the check.

The tests that run a plugin as a WASM component build it first, so they need
the `wasm32-wasip2` target (`rustup target add wasm32-wasip2`); with
`DIURNA_SKIP_WASM=1` they are skipped instead of failing when it is missing.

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
- `install` validates first. Without `--dir` it writes to the app's `plugins/`
  folder (see Data above, e.g.
  `~/Library/Application Support/app.diurna/plugins` on macOS), creating it if
  needed. Installing the same plugin again replaces it and prints the old and
  new version; a file of that name that holds a different plugin is never
  overwritten.
- `app`, `run` and `dev` run `build-plugins` and `install` for every
  crate under `plugins/` (see the Quick start), so you rarely call those two by
  hand. They always use the app's own plugins folder, the only one the app
  loads from.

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
| `rusqlite` 0.40, feature `bundled` | `diurna-store`, `diurna-app` | The SQLite store, with SQLite (FTS5 trigram search included) compiled in; the app maps constraint errors. |
| `serde` 1, feature `derive` | `diurna-core`, `diurna-sdk`, `diurna-builtin`, `diurna-app` | Serialisation of domain types, the plugin SDK types and the IPC data. |
| `serde_json` 1 | `diurna-sdk`, `diurna-store`, `diurna-builtin`, `diurna-app` | JSON for plugin field values, manifests, settings and IPC payloads; the store adds `float_roundtrip` so a number reads back as the same `f64`. |
| `thiserror` 2 | `diurna-core`, `diurna-sdk`, `diurna-store`, `diurna-host`, `diurna-app` | Typed error enums in the library crates. |
| `anyhow` 1 | `diurna-app`, `xtask` | Error handling in the app binary (`run()`) and in the developer tool; never in the libraries. |
| `chrono` 0.4, default features off, `std` + `clock` | `diurna-app` | The system clock and local time zone behind `SystemClock`. |
| `uuid` 1, feature `v4` | `diurna-store` | Random ids for new items; host side only, plugins may not import `wasi:random` (D36). |
| `wasmtime` 50, features `runtime`, `cranelift`, `component-model`, `std` | `diurna-host` | Runs plugin components with per-call fuel and epoch limits (D19, D37, D38); features are the minimum for compiling and running components. |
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
| `wat` 1 (dev-only) | `diurna-host`, `xtask` | Writes deliberately bad or minimal components and modules as text in tests. |
| `wasmtime` feature `wat` (dev-only) | `diurna-host` | Lets tests load a component given as text. |
| `serde-reflection` 0.6 (dev-only) | `diurna-app` | Traces the IPC result DTOs so the contract test checks nullability and base types against the real Rust types (TD-13). |
| `tempfile` 3 (dev-only) | `diurna-store`, `diurna-app`, `xtask` | Scratch databases, plugin folders and files in tests. |
| `rusqlite` feature `trace` (dev-only) | `diurna-store` | Lets a test count the statements a query runs. |
| `serde_json` 1 | `diurna-wasm-build`, `xtask`; dev: `diurna-core` | Reads `cargo --message-format json` and `cargo metadata` output; round-trip tests in core. |
| `dirs` 7 | `xtask` | Finds the user data folder so `install` writes to the app's `plugins/` folder. |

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

## AI disclosure

Much of the code in this repository is written by AI coding agents working
under the direction of Christopher Priebe, who decides what gets built and takes full
responsibility for all of it. Not every change is reviewed line by line, and
the git history says which ones were: a change the maintainer reviewed is
committed under the maintainer's name with a `Co-Authored-By: Claude`
trailer, and a change made without that review has Claude as its only author.
Every change passes the same automated gate regardless of who wrote it, and
any defect is the maintainer's to fix.
