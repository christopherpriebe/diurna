# Diurna plugin architecture

Oct 10, 2026

## Overview

Diurna is a local-first desktop calendar (Tauri, Rust, SQLite) whose core tracks plans against what actually happened. Everything domain-specific, including sleep and overhead, is a Rust plugin compiled to a WebAssembly component and loaded at runtime by the Rust backend.

Goals:

- Add niche domains (running, Geometry Dash, climbing) with their own item formats and planning logic, without touching the core.
- A broken plugin can never corrupt data or crash the app.
- Planners re-run on every change and stay fast enough to feel instant.

Design principles:

1. **Plugins propose, the user commits.** Plugins never write to the calendar. They return proposals; the user accepts them.
2. **Plans are pure functions of history.** The host passes in everything a plugin needs, including the current time, and plugins return plain data. A history request returns the requested types' items and, for future days, their standing proposals as items, so a planner can see planned sleep before it is logged (D22).
3. **WIT is the single source of truth.** The contract lives in one `.wit` file; Rust bindings for both sides are generated from it.
4. **Built-ins use the public API.** Sleep and overhead are written against the same contract as third-party plugins, which proves it can express real features.

## Core vs plugins

The core owns time, storage and the screen; plugins own meaning. Anything that only makes sense for one kind of activity belongs in a plugin.

| Responsibility | Owner | Notes |
| --- | --- | --- |
| Items: span, plan vs actual, namespaced fields | Core | The only thing the core knows how to schedule |
| Day, week and month grids, layers | Core | Draws whatever item types plugins declare |
| Storage, undo, search index | Core | Plugins go through host services, never SQLite |
| Plugin host, permissions, proposal reconciliation | Core | Runs plugins and caches their output |
| Command palette and quick-add bar | Core | The slash command line and the type picker (D65) are the core's; the commands in ⌘K, the item-type commands and the parsers come from plugins |
| Recurrence | Core | Series rules, exceptions and scoped edits (This, This and later, All); the host expands occurrences of every item type before plugins see them (D58) |
| Todos | Core | Nested todos with a due date, priority and estimate, links to one occurrence of a block, the sidebar lists, and the fill that proposes todos into blocks marked open (D58, D59). Data and fill stay in the core: the 0.2 contract has no edit that links a todo, no todos in plugin contexts, and no way to draw rows in a block. A plugin version needs 0.3: a link edit, a `core/tasks` system collection and block section slots; the fill is already a pure function, `diurna_core::tasks::fill`, so a planner can call it unchanged |
| Events and task blocks | Built-in plugin `core` ("Events and blocks") | Item kinds like any other; type ids `core/event`, `core/block` |
| Sleep schedule and the sleep conflict warning | Built-in plugin `core-sleep` | One standing proposal per night on the background layer, plus a global rule |
| Overhead (commute, shower, warm-up) | Built-in plugin `core-overhead` | Extension that attaches to every item type |
| Running, Geometry Dash, climbing, calendar imports | External plugins | Anything else |

## Minimal core, broad API

The core stays small by owning only items, time and storage. The API stays broad by exposing a handful of general primitives and host services that compose, so a new kind of plugin should never need a core change.

**Two kinds of hooks**

- **Pure hooks** (`describe`, `timing`, `plan`, `check`, `summarize`, `parse`, `commands.prepare` (which also runs the reserved `upgrade` command, D56; no in-tree plugin implements it any more, D70), `validate`, and the value-migration hook `migrate.upgrade`) receive a context and return data. They import nothing but logging, so the host can call them at any time, cache them and re-run them freely. Every hook of 0.2 is pure: `commands.prepare` returns a summary and edits, the host applies them, and there are no service imports (D47).
- **Effectful hooks** (`run-command`, `on-trigger`, `sync`, panels) may call host services. They do not exist before 0.3; each service they use will be gated by a permission in the manifest.

Even effectful hooks never write the calendar directly. They return proposals or edits, and the host applies them under the same rules as everything else.

**The full API surface**

The WIT shown below is version 0.2, which covers every row marked 0.1 or 0.2. The rest arrives in the versions listed, each added only when a real plugin needs it.

| Concept | What a plugin provides | Example | Version |
| --- | --- | --- | --- |
| Item types | Kinds of items, their fields and layer | Run, climbing session, GD practice | 0.1 |
| Extensions | Fields and attached time on other plugins' types | Overhead on every item | 0.1 |
| Planners | Ghost or standing proposals from history | Next week's runs, tonight's sleep | 0.1 |
| Rules | Warnings over all items | Sleep conflict, back-to-back hard runs | 0.1 |
| Stats | Small summaries for the sidebar | Weekly km, logged sleep | 0.1 |
| Collections | Plugin-owned records that aren't on the calendar | GD level list, climbing route log | 0.2 |
| Parsers | Quick-add grammar, asked through the plugin's slash names and scored by confidence | `/run 6pm 45m` | 0.2 |
| Commands | Actions in the command palette | Log last night's sleep, plan next week | 0.2 |
| Triggers | Wake-ups at a time that return notifications or proposals | Leave now for the gym | 0.3 |
| Sources | Planners with network access whose items are read-only | Google Calendar, Strava | 0.3 |
| Night flag | An explicit item-type flag for "a night" (dated by the evening it starts), so the app no longer reads it from the background layer (D52) | Sleep | 0.3 |
| Migrate hook | The reserved `upgrade` command (D56) as a real hook, with its own interface and a declared context | Geometry Dash level list | 0.3 |
| Command arguments | Typed arguments to a command (text, day, ref), asked for in the palette, plus an `entry` command target. A command that takes text could also be a slash command, so a plugin command would no longer be limited to the palette (D65) | "Add todo <text>", "Add level <name> <id>" (D56, D58) | 0.3 |
| Slash name | An explicit `slash` field on `item-type` (the primary command name and its aliases), so a plugin chooses the name its type gets in quick-add instead of the host deriving it from the label and the local id (D65) | `/run`, `/sleep` | 0.3 |
| Occurrence expansion | A hook declaring repeat rules beyond daily, weekdays and weekly ("every 2nd Tue"). The host calls `expand(rule, start, until, from, to) -> list<date>` when it expands a series; storage, exceptions, scoped edits and undo stay in the core | Custom repeat rules (D58) | 0.3 |
| Sidebar sections | A plugin list in the sidebar backed by one of its collections (checkbox, label, link to an occurrence, per-entry actions), without a webview | Todos as a plugin (D58) | 0.3 |
| Link edit | An edit that links a collection record to one occurrence of an item (a todo to a block), so a plugin can file work into a block the way the core does | Todos as a plugin (D59) | 0.3 |
| System collections | A collection owned by the host, read-only to plugins except through edits, that appears in plugin contexts (`core/tasks`: the todo tree) | Todos as a plugin (D59) | 0.3 |
| Block section slots | A place in a block's detail panel where a plugin draws rows backed by its collection (the todos filled into a block, tentative rows), without a webview | Todos as a plugin (D59) | 0.3 |
| Panels | Custom views in a sandboxed webview, as a side pane or a top-level view next to Day, Week and Month | GD progress chart, life in weeks | 0.4 |

**Host services**

Only `log` exists in 0.2 (D47). The other services arrive in 0.3 or later, each added when a real plugin needs it; the rows marked 0.3+ are planned, not part of the contract.

| Service | What it does | Permission |
| --- | --- | --- |
| `log` | Write to the plugin's log | None |
| `items.query` (0.3+) | Read items in any date range, filtered by type | Own types by default; others named in the manifest |
| `items.summary` (0.3+) | Totals per day, week or month over a range, without loading every item | Same as items.query |
| `collections` | Not a service in 0.2 (D47): the plugin's own collections, and others' named in `reads`, arrive as snapshots in the context; changes are edits returned by a command (`commands.prepare`) and applied by the host | Own by default; others named in the manifest |
| `schedule` (0.3+) | Ask to be woken at a time | `trigger` |
| `notify` (0.3+) | Show a system notification | `notify` |
| `http` (0.3+) | Restricted `wasi:http` to named hosts | `net:<host>` |

**Plugins building on plugins**

- A plugin can declare dependencies and read another plugin's fields and collections. A Strava source can fill the actual fields of `running/run`, and a training-load plugin can read both running and climbing.
- Plugins coordinate through data, never by calling each other. A plugin reacts to items and fields changing, which keeps recomputes ordered and repeatable.
- Shared field conventions (such as `effort` from 1 to 10) let unrelated plugins understand each other's data without depending on each other.

**How the API grows without breaking**

- Changes within a major version are additive only. From 0.2 the WIT splits into a base world plus optional interfaces, and the host inspects which interfaces a component actually exports.
- Two escape hatches keep plugins unblocked while the API catches up: a `json` field kind for data the core doesn't model, and a `custom` layer drawn from a panel.
- **Rule of three:** when three plugins use an escape hatch the same way, that pattern becomes a real API concept in the next minor version.

Recurrence stays in the core (D58): a series is one `items` row plus its `item_exceptions`, and the host expands it into occurrences for every item type, so plugins see occurrences, never series. A plugin can't create or edit a series in 0.2.

## The five plugin concepts

A plugin is any combination of these five. Only the manifest is required; everything else defaults to doing nothing.

| Concept | What the plugin provides | When the host uses it | Example |
| --- | --- | --- | --- |
| Item types | A type id, label, colour, layer, and typed fields for the plan and for the actual | Once, at load, from the manifest | Run: planned distance and pace; actual distance, pace, effort |
| Extensions | Extra fields on other plugins' item types, plus extra time attached before or after an item | `timing` on every item it applies to, whenever the item changes | Overhead adds commute and shower segments to every item |
| Planners | Proposed future items computed from history and settings | Debounced after any change to the item types it reads | Next week's runs, sized from last week's actual mileage |
| Rules | Warnings about items, across all plugins | After each recompute, over the visible window | Sleep: "cuts into planned sleep by 25m" |
| Layers | How the plugin's items are drawn: block, background band, or marker | Once, at load | Sleep draws as a background band |

**A background-layer item type is a night.** Besides drawing it as a band (D29), the app treats such a type as a night of sleep: an item is dated by the evening it starts, its spans may pass 1440, and a new item whose start is in the early morning (before 12:00) is filed under the previous date with the start plus 1440 (quick-add and new items; not a Weekdays series). A start typed for tonight's night after midnight is logged on last night when that night has no actual and no running timer (a night being timed counts as logged) and tonight's night has no actual of its own; Start now on tonight's night while last night is being timed does nothing and offers last night instead. **Quick-add defaults for a night (D65).** The quick-add parser knows no plugin type. The app builds a `QuickType { type_id, label, default_minutes, night }` from the manifest of the type the line is read as, and `night` is true when the type's layer is `background`. A night then defaults to a 23:00 start (`NIGHT_DEFAULT_START`, a generic core constant) and reads a bare hour from 1 to 12 as pm first, because a night starts in the evening; the title with no words is the type's label and the length is its `default_minutes`. A night typed with a clock time before noon is filed under the previous date as above. Changing an existing item to or from a night files or unfiles it in the same way (see "Converting an item's type"). The WIT 0.2 contract is unchanged; 0.3 may add an explicit item-type flag instead of reading the layer (D52).

Two cross-cutting ideas make these work together:

- **Occupied time.** The host asks every extension for its attached time and gives each item an `occupied` span: the plan plus all attachments, plus the logged actual (time really spent is busy). An actual that overlaps or touches the plan joins it and the attachments stay; one apart from the plan replaces it, because the plan was not kept, and the attachments move with it the way a stale item's do (before the plan by the start delta, after it by the end delta). Planners and rules work with occupied time, so a run's commute counts against free time and against sleep without the running plugin knowing overhead exists.
- **Namespaces.** A plugin declares item types and extensions only under its own id (`<plugin>/<local>`), and an extension's field keys must differ from the plugin's item-type keys and from its other extensions' keys (item types may share keys), because field values are stored per item by plugin and key (D20, D21).
- **Plan and actual fields.** Every field is declared as plan, actual, or both. Planned 10 km and ran 8.4 km is the same plan-vs-actual idea the core already uses for time, applied to plugin data. It's what lets planners adapt.

## The WIT contract

One file, `wit/diurna-plugin.wit`, defines the whole API as version `diurna:plugin@0.2.0`. A plugin is a component that exports the `manifest` interface of the `base` world, or the `plugin` world, which adds the optional interfaces. The only Diurna interface it imports is logging, which keeps planners pure and makes them safe to re-run at any time. Of WASI 0.2 it may import only what a standard library pulls in (`wasi:io`, `wasi:clocks`, `wasi:cli` and `wasi:random/insecure-seed`, listed in `diurna_sdk::ALLOWED_IMPORTS`), and the host satisfies those with a deny-all context (D36): output goes to the plugin's log, the clocks never move, timers are always due, the seed is constant and the environment is empty. A component importing anything else (files, sockets, real randomness) is refused at load.

```wit
package diurna:plugin@0.2.0;

interface types {
  /// Local calendar date, "YYYY-MM-DD".
  type date = string;
  /// Minutes from local midnight of the item's date; may exceed 1440 or go negative.
  type minutes = s32;

  record span { start: minutes, end: minutes }
  record segment { label: string, minutes: u32 }

  /// Which phase of an item a field belongs to.
  enum phase { plan, actual, both }

  /// A value in one cell of a row. Same cases as `field-value` without `rows`.
  variant cell-value {
    number(f64),
    text(string),
    /// Seconds.
    duration(u32),
    choice(string),
    choices(list<string>),
    flag(bool),
    day(date),
    /// Minutes from midnight, 0 to 1440.
    time(minutes),
    segments(list<segment>),
    /// The key of a collection entry.
    ref(string),
  }
  record cell { key: string, value: cell-value }
  /// A column without a cell is empty.
  record row { cells: list<cell> }

  variant field-value {
    number(f64),
    text(string),
    /// Seconds.
    duration(u32),
    choice(string),
    choices(list<string>),
    flag(bool),
    day(date),
    /// Minutes from midnight, 0 to 1440.
    time(minutes),
    segments(list<segment>),
    /// The key of a collection entry.
    ref(string),
    /// A list of flat rows; replaced whole on every write.
    rows(list<row>),
  }
  record field { key: string, value: field-value }

  /// Field values a plugin stores on an item, under its own namespace.
  record plugin-data {
    plugin: string,
    plan: list<field>,
    actual: list<field>,
  }

  record item {
    id: string,
    /// "running/run", "core/event".
    type-id: string,
    title: string,
    date: date,
    planned: span,
    actual: option<span>,
    /// The planned span plus every extension's attached time, plus the logged
    /// actual (time really spent is busy). An actual that overlaps or touches
    /// the plan joins it; one apart from the plan replaces it and takes the
    /// attachments with it, since the plan was not kept.
    occupied: span,
    data: list<plugin-data>,
    /// The proposal key this item was accepted from.
    source: option<string>,
  }

  /// One entry of a plugin collection.
  record entry { key: string, fields: list<field> }
  /// A snapshot of a collection; `complete` is false if it was truncated.
  record collection { id: string, entries: list<entry>, complete: bool }

  /// What the host passes to every hook that works on items.
  record context {
    today: date,
    now: minutes,
    horizon-end: date,
    /// `plan`: the history request. `check`: every plugin's items in the visible window plus the plugin's own history request. `summarize`: the history request plus the requested types over the view. Occupied spans are filled in.
    items: list<item>,
    /// Stored values merged over the declared defaults.
    settings: list<field>,
    /// `plan` only: the plugin's own proposal keys dismissed in the history window, newest first.
    dismissed: list<string>,
    /// The plugin's own collections plus the ones it reads.
    collections: list<collection>,
  }
}

interface manifest {
  use types.{phase, cell-value, field-value};

  enum layer { block, background, marker }

  /// A hook a plugin provides. Each needs the interface of the same name: timing is `extension`, plan is `planner`, check is `rules`, summarize is `stats`, parse is `parser`, command is `commands`, validate is `validator`, upgrade is `migrate`.
  enum hook { timing, plan, check, summarize, parse, command, validate, upgrade }

  record number-spec {
    unit: option<string>,
    min: option<f64>,
    max: option<f64>,
    /// Valid values are min (or 0) plus a whole number of steps.
    step: option<f64>,
  }
  /// `seconds` shows "5:40", `minutes` shows "1h 20m" or "45m".
  enum duration-precision { seconds, minutes }
  record duration-spec {
    unit: option<string>,
    min: option<u32>,
    max: option<u32>,
    precision: duration-precision,
  }
  record text-spec { multiline: bool }

  record column-def {
    key: string,
    label: string,
    kind: cell-kind,
    required: bool,
    help: option<string>,
    placeholder: option<string>,
    /// Prefill for new rows in the editor only.
    default: option<cell-value>,
  }
  record rows-spec {
    columns: list<column-def>,
    max-rows: option<u32>,
    /// Column keys whose values must differ between rows.
    unique: list<string>,
  }

  /// What one cell of a row holds. Same cases as `field-kind` without `rows`.
  variant cell-kind {
    number(number-spec),
    text(text-spec),
    duration(duration-spec),
    choice(list<string>),
    choices(list<string>),
    flag,
    day,
    time,
    segments,
    /// The id of the collection the key refers to.
    ref(string),
  }
  variant field-kind {
    number(number-spec),
    text(text-spec),
    duration(duration-spec),
    choice(list<string>),
    choices(list<string>),
    flag,
    day,
    time,
    segments,
    /// The id of the collection the key refers to.
    ref(string),
    rows(rows-spec),
  }
  record field-def {
    key: string,
    label: string,
    kind: field-kind,
    phase: phase,
    help: option<string>,
    placeholder: option<string>,
    /// Settings only in 0.2.0; merged into `context.settings` when unset.
    default: option<field-value>,
  }

  record item-type {
    id: string,
    label: string,
    color: string,
    layer: layer,
    default-minutes: u32,
    fields: list<field-def>,
  }

  record extension-def {
    id: string,
    /// Type ids, or "*" for all.
    applies-to: list<string>,
    fields: list<field-def>,
  }

  /// Items of these types, from `days-back` days before today to `days-ahead` after it; "*" means every type.
  record history-range { type-ids: list<string>, days-back: u32, days-ahead: u32 }
  /// Which items the host passes to `plan` and `summarize`; at most 8 ranges.
  record history-request { ranges: list<history-range> }

  /// A collection the plugin owns.
  record collection-def {
    id: string,
    label: string,
    /// The phase of the fields is ignored.
    fields: list<field-def>,
    /// The field shown in pickers and `ref` cells.
    title: string,
    /// Field keys that identify an entry, e.g. a level id.
    unique: list<string>,
    /// At most 10 000.
    max-entries: u32,
  }

  enum command-target { none, item, day }
  /// A command in the palette.
  record command-def {
    id: string,
    label: string,
    keywords: list<string>,
    target: command-target,
  }

  record info {
    id: string,
    name: string,
    /// The plugin's own version, not the contract version.
    version: string,
    item-types: list<item-type>,
    extensions: list<extension-def>,
    settings: list<field-def>,
    history: history-request,
    permissions: list<string>,
    /// The hooks the plugin provides; the host checks them against the exports.
    hooks: list<hook>,
    collections: list<collection-def>,
    /// Ids of other plugins' collections the plugin wants to read.
    reads: list<string>,
    /// Lower case words; `parse` is called only when the quick-add line starts
    /// with `/<keyword>` or with the slash name of one of the plugin's item
    /// types. `text` is still the line as typed.
    parse-keywords: list<string>,
    commands: list<command-def>,
  }

  describe: func() -> info;
}

interface extension {
  use types.{item, span, field};
  record attachment { label: string, span: span }
  /// Time attached to each item, e.g. a commute before it; result[i] is for items[i].
  timing: func(extension-id: string, items: list<item>, settings: list<field>) -> list<list<attachment>>;
}

interface planner {
  use types.{date, span, field, context};

  enum mode { ghost, standing }

  record proposal {
    /// Stable across recomputes, e.g. "run:2026-W43:long".
    key: string,
    type-id: string,
    title: string,
    date: date,
    planned: span,
    plan: list<field>,
    /// Shown to the user: "Last week 31 km of 32 planned, +10%".
    reason: string,
    mode: mode,
  }

  plan: func(ctx: context) -> result<list<proposal>, string>;
}

interface rules {
  use types.{date, context};

  enum severity { info, warn, conflict }
  /// What a warning is about: an item in the context, a day, or the plugin itself.
  variant subject { item(string), day(date), plugin }
  /// A field of the item, and the row of a rows field.
  record field-ref { key: string, row: option<u32> }
  record warning { subject: subject, field: option<field-ref>, severity: severity, message: string }

  /// Sees every plugin's items in the window, not just its own.
  check: func(ctx: context) -> list<warning>;
}

interface stats {
  use types.{date, context};

  record stat { label: string, value: string }
  enum view-kind { day, week, month }
  /// The range on screen, inclusive.
  record view { kind: view-kind, start: date, end: date }

  summarize: func(ctx: context, view: view) -> list<stat>;
}

interface validator {
  use types.{field};

  variant owner { item-type(string), extension(string), setting, collection(string) }
  record problem { row: option<u32>, column: option<string>, message: string }

  /// Called on app writes of the plugin's own fields and settings, after the host's own checks.
  validate: func(owner: owner, field: field) -> list<problem>;
}

interface migrate {
  use types.{field-value};
  use validator.{owner};

  record stored { owner: owner, key: string, value: field-value }

  /// Values whose stored kind no longer matches the declaration; result[i] is for values[i]; none keeps it.
  upgrade: func(values: list<stored>) -> list<option<field-value>>;
}

interface parser {
  use types.{date, minutes, span, field};

  record core-reading { date: date, planned: option<span>, words: list<string> }
  record parse-input {
    text: string,
    today: date,
    now: minutes,
    selected: date,
    core: core-reading,
    settings: list<field>,
  }
  record reading {
    score: f32,
    type-id: string,
    title: string,
    date: date,
    planned: option<span>,
    plan: list<field>,
    summary: string,
  }

  parse: func(input: parse-input) -> list<reading>;
}

interface commands {
  use types.{item, date, field, span, phase, context};
  use planner.{proposal};

  record invocation {
    command: string,
    item: option<item>,
    day: option<date>,
    ctx: context,
  }
  record field-edit { item-id: string, phase: phase, field: field }
  record field-clear { item-id: string, phase: phase, key: string }
  record entry-put { collection: string, key: option<string>, fields: list<field> }
  record entry-delete { collection: string, key: string }
  record actual-edit { item-id: string, actual: span }
  variant edit {
    set-field(field-edit),
    clear-field(field-clear),
    set-setting(field),
    clear-setting(string),
    put-entry(entry-put),
    delete-entry(entry-delete),
    create-item(proposal),
    log-actual(actual-edit),
  }
  record prepared { summary: string, details: list<string>, edits: list<edit> }

  /// One pure step serves the palette preview and the run.
  prepare: func(inv: invocation) -> result<prepared, string>;
}

interface host {
  enum level { debug, info, warn, error }
  log: func(level: level, message: string);
}

/// The smallest valid plugin. Other languages can `include` it and add only what they implement.
world base {
  import host;
  export manifest;
}

/// What the Rust SDK targets. Only `manifest` is required; every other export is optional.
world plugin {
  include base;
  export extension;
  export planner;
  export rules;
  export stats;
  export parser;
  export commands;
  export validator;
  export migrate;
}
```

Only `manifest` is required by the contract. The Rust SDK targets the `plugin` world, which exports every interface (guests built through the SDK's export macro must), so the SDK gives each hook a default that contributes nothing, and a plugin names the hooks it really provides in `info.hooks` (`const HOOKS` on the `Plugin` trait). The host checks the declared hooks against the exports: a declared hook whose interface is missing is a load error, and an exported interface that is not declared is never called. `diurna_sdk::Hook` is the one hook enum of the workspace (the host schedules and tracks health by it too); `Hook::ALL`, `Hook::name()` (also the serde name) and `Hook::interface()` (the WIT interface) are the only places hook names live (one table generates the enum and all three, so a variant cannot be missing from `ALL`; the host's stale-hook list, the app's DTO names, the wasm build's export list and the bindings' not-exported errors all use them). Rust cannot list the methods a trait impl overrides, so `HOOKS` is checked by test: each default hook body records that it ran, and `diurna_sdk::testing::assert_hooks_match::<P>()` calls every hook with a trivial input and fails on a hook that is implemented but undeclared (never called) or declared but not implemented (always empty). Every in-tree plugin's tests call it. The wildcard type id is `diurna_sdk::ALL_TYPES` (`"*"`); `ExtensionDef::applies_to_type` and `HistoryRange::covers` are how code asks whether a type is included.

Two details are worth calling out:

- **Proposal keys.** A planner gives each proposal a stable key. The host uses keys to tell "same proposal, recomputed" from "new proposal", to remember dismissals, and to drop a proposal once an item with that `source` exists.
- **Planned span limits.** A proposal's `planned` span (and that of a `create-item` edit or a parse reading) must be one the store can hold, or its ghost could never be accepted: the start from 0 to 2879, at most 1440 minutes long, and ending by 2880 (the end of the next day, as an occurrence is drawn on its own date and the day after). The host rejects other output as invalid. Attachments are wider (-2880 to 4320).
- **Proposal modes.** A `ghost` proposal waits for the user to accept it. A `standing` proposal is drawn like a real plan and becomes a real item the first time the user logs an actual or edits it. Sleep needs standing proposals; accepting every night by hand would be tedious.

## Host architecture

All plugins run in the Rust backend under `wasmtime`; the frontend only renders what the backend sends it. The frontend never calls a plugin directly.

```mermaid
flowchart LR
  FE["Frontend<br/>SolidJS UI<br/>grids, ghosts, warnings, stats"]
  subgraph BE["Rust backend"]
    ST["Store<br/>SQLite"]
    SC["Scheduler<br/>debounce, mark dirty"]
    subgraph PH["Plugin host (wasmtime)"]
      P1["core-sleep (native, built-in)"]
      P2["core-overhead (native, built-in)"]
      P3["running (WASM component)"]
    end
    PC["Proposal cache<br/>diffs, dismissals"]
  end
  FE -- command --> ST
  ST -- change --> SC
  SC -- "timing, plan, check" --> PH
  PH -- proposals --> PC
  PC -- event --> FE
```

Every arrow carries plain data: the frontend never calls a plugin, and a plugin never reaches the store.

**Recompute loop**

1. The user changes something (adds an item, logs an actual, edits a field). The frontend sends a Tauri command; the store writes it to SQLite.
2. The scheduler marks plugins dirty, by the hooks they declare: a planner or stats provider whose history request includes the changed item's type (or names `"*"`), plus every plugin with rules; a change to a collection marks its owner and the plugins that read it. A plugin that does not declare `check`, `plan` or `summarize` is never scheduled for it. Moving the visible window re-summarizes the stats providers and re-checks the rules, and changes nothing else. Changes are debounced by about 150 ms. A recompute that fails with a host error (the store could not be read) puts its batch back, and the retry backs off: 500 ms after the first failure, doubling with each one in a row, at most 60 s; the next successful recompute resets it, and changes in the meantime join the batch handed out at the retry time.
3. For each changed item, the host calls every applicable extension's `timing` and recomputes the item's `occupied` span. Ghost proposals in the visible window are timed the same way, for occupancy only; they stay out of the `plan` and `check` contexts, so rules never warn about suggestions.
4. For each dirty planner, the host builds a `context` from its history ranges (stored settings over the declared defaults, the plugin's own recently dismissed keys, and its collection snapshots) and calls `plan`. For each dirty stats provider it builds a context from the history ranges plus the requested types over the view on screen, and calls `summarize(ctx, view)` (the view is the range on screen; a month view is the calendar month of the visible grid's middle day, from its 1st to its last day, while the context holds the items of the whole grid). Then it calls `check` with every plugin's items in the visible window plus the plugin's own history request. A warning may be about an item of the context (optionally a field and row of it), a day inside the window or the plugin's history ranges, or the plugin itself; the host rejects any other.
5. The proposal cache diffs the new proposals against the old ones by key, drops dismissed keys and keys already accepted as items, and pushes the changes to the frontend as a Tauri event.
6. The frontend draws ghost and standing proposals, warnings and stats.

**Accepting and dismissing**

- Accepting a ghost copies the proposal into a real item with `source` set to its key. The plugin then sees it in history like any other item.
- Dismissing records `(plugin, key)` so the same proposal doesn't come back.
- Editing a ghost accepts it first; the edit applies to the real item.

**Runtime**

- One `wasmtime::Engine`, one component instance per plugin, reused across calls. Calls run on a blocking thread pool so the UI thread never waits.
- Each call gets a fuel budget and an epoch deadline (200 ms; the deadline starts after the host has converted the call's input, and fuel, 100 million per call, is the main guard against a runaway), and each instance gets a cap of 64 MiB on its linear memory, summed over its memories, caps on its tables and core instances, and a cap of 4096 on the WASI resources (streams and pollables) it holds at once. The instance, with its resource table, is reused across calls, so the cap counts over the instance's life: a plugin that leaks one pollable per call reaches it after about 2048 calls, fails that call, and gets a fresh instance. A component file over 64 MiB is refused when it is read, before it is all in memory. What a plugin wrote to stdout or stderr without a newline is logged as a last line when the stream is dropped, at the latest when its instance is dropped. Loading gets 10×, and so do migration calls (the `upgrade` command and the value `upgrade` hook), which see the plugin's whole history (D38).
- Built-ins implement the same Rust trait as the SDK and are linked natively at first. The host treats native and WASM plugins identically behind a `PluginRuntime` trait.

## Data model and storage

Plugin data lives in its own namespace on each item, so uninstalling a plugin never touches the items themselves. One SQLite file holds everything.

The schema is one baseline (D66), not a migration chain. `crates/diurna-store/src/baseline.sql` holds the tables, indexes, `CHECK`s and the search and todo triggers; the undo triggers are generated from the table and column lists in `undo/generator.rs` when a new database is created, and a test checks the live schema against them. A new database is stamped `user_version` 1 and Diurna's `application_id`. An existing database that is not at the baseline is refused: one from an older build (no `application_id` and a nonzero version, from the migration chain before the baseline, or Diurna's id with a lower version) with `StoreError::DatabaseTooOld` ("this database was made by an older build of Diurna; delete it to start fresh"; the app writes it to stderr and its log and shows it in a dialog that offers to move the database aside into `backups/` and start fresh, D85, D129), one from a newer build with `SchemaTooNew`, and a SQLite file that is not Diurna's at all (another `application_id`, or tables and no header) with `NotADiurnaDatabase`, left untouched (the app offers the same move for it and for a corrupt file, D129). `Store::open_read_only` (D105) checks the same header and then only reads: no create, no WAL switch, no baseline and no D99 repair. Changing the schema means editing the baseline, and raising `user_version` refuses every existing database. One exception was made without the bump (D77, D99): a version-1 database created before the search triggers moved to rowids has no `search_fts_rows`, and opening it creates the map, fills it from `search_fts` and replaces the search triggers, in one transaction, before anything writes.

| Table | Key columns | Purpose |
| --- | --- | --- |
| `items` | `id`, `type_id`, `title`, `date`, `start_min`, `dur_min`, `recur`, `until`, `source`, `running_date`, `running_since` | One row per one-off item or series; `running_*` is the live timer (at most one) |
| `item_exceptions` | `series_id`, `date`, `kind` (skip, detached), `detached_id` | Recurrence edits, as in the prototype |
| `item_actuals` | `item_id`, `date`, `start_min`, `end_min` | Actual time per occurrence |
| `item_fields` | `item_id`, `date` (null for the whole series), `plugin`, `key`, `phase`, `value_json` | Plugin field values, plan and actual |
| `item_notes` | `item_id`, `date` (null for every day), `body` | Notes per series or per day |
| `plugin_settings` | `plugin`, `key`, `value_json` | Settings declared in the manifest |
| `dismissed_proposals` | `plugin`, `key`, `dismissed_at` | Keeps dismissed ghosts from returning |
| `collection_entries` | `collection`, `key`, `plugin`, `fields_json`, `position` | Entries of the collections plugins own, in the user's order; kept when the plugin is uninstalled |
| `todos` | `id`, `text`, `done`, `block_id`, `block_date`, `position`, `parent_id`, `due`, `priority`, `estimate_min`, `done_at` | Same as the prototype, plus `position` for creation order and the task columns (D59): see "Task management" |
| `todo_fill_skips` | `todo_id`, `item_id`, `date` | Blocks the user refused for a todo ("Not in this block"); the fill skips that todo-block-day pair. Both keys cascade on delete |
| `search_fts` | `text`, `kind`, `ref_id`, `day` | FTS5 (trigram) index over titles, notes and todos, kept in sync by triggers |
| `search_fts_rows` | `rowid`, `kind`, `ref_id`, `day` | Rowid map for the search triggers (rowid = the `search_fts` row's), indexed on `ref_id, kind, day` so an edit finds its index row without scanning; kept by them |
| `undo_steps`, `undo_log`, `undo_state` | `step`, `label`; `seq`, `step`, `sql`; `open_step` | Undo history: inverse SQL logged by triggers per user-visible step |
| `app_settings` | `key`, `value` | App preferences as text; not logged for undo |

- **Todo columns.**
  - `parent_id`: the parent todo, `NULL` for a root. Deleting a parent deletes its subtree. Depth is capped at 32 levels and the trees stay acyclic: the store checks both on every write (`add_task`, `set_todo_parent`, including a moved subtree's height). The schema's triggers are only a flat second line of defence that refuse two todos being each other's parent (D59, D63).
  - `due`: a `YYYY-MM-DD` date, or `NULL`.
  - `priority`: 0 low, 1 normal, 2 high. `NULL` inherits from the parent; a root with `NULL` counts as normal.
  - `estimate_min`: minutes, 1 to 1440, or `NULL`.
  - `done_at`: epoch milliseconds when it was completed, `NULL` while open (a done row may have `NULL` too). It is kept for a later estimation helper.
- **The Too long threshold** is an app setting (`todo_split_threshold` in `app_settings`, minutes 15–480 as text, or `off`; absent or unreadable means 90), not an undo step (D33).
- **Plugins see occurrences, not series.** The host expands recurrence and merges per-day fields over series fields before building an `item`.
- **Unknown fields are kept.** If a plugin drops a field in a new version, the stored values stay until the user clears them.
- **Field values are JSON** in the database and typed `field-value` variants across the boundary. The host validates them against the plugin's `field-def` on write.

## Built-in plugins

Sleep and overhead together exercise four of the five concepts and both proposal modes. If they can be rebuilt on the API with the prototype's behaviour intact, the API is ready for external plugins.

### Events and blocks (`core`)

- **Item types** `core/event` (60 minutes by default) and `core/block` ("Task block", 90 minutes by default), both on the `block` layer. The plugin has no hooks.
- **Plan field `open`** on `core/block`: a flag, "Open for todos", with no default (off when unset). When it is on, Diurna may fill the block with todos that have an estimate.
  - It is an ordinary plan field, so it can be set per series or per day, and edits to it are undoable (D23, D31). A day's value wins over the series value.
  - The store's fill reads it; the plugin does not.
  - Quick-add's `+todos` after `/block` sets it on a block. The `core-overhead` validator refuses a preset named `todos` for that reason (D59).
  - "This and later" can't change it (D31).

### Sleep (`core-sleep`)

- **Item type** `core-sleep/night`, layer `background`. Actual fields: `quality` (choice: poor, ok, good), `wakeups` (number, step 1).
- **Settings:** `bedtime` (`time`, default 23:00), `target` (`duration`, minutes precision, default 8 h) and `weekend-bedtime` (`time`, optional, no default). A bedtime before 12:00 counts as after midnight at the end of the night's date (00:30 plans `1470..`).
- **Planner:** one `standing` proposal per night from last night through the horizon, keyed `sleep:<date>`. It becomes a real item when the user logs the night or moves it.
- **Rule:** for every item from any plugin except nights, warn with severity `conflict` when its `occupied` span overlaps a planned night, or the logged span of a night that has an actual: "Cuts into planned sleep by 25m, overhead included."
- **Stats:** average logged sleep over the nights in the view (the range on screen) against the target.
- **Quick-add (D65):** `/sleep`, `/night` and `/core-sleep/night` make a night. The plugin's native `parse` (no keywords) reads the user's bedtime plus a typed length, so `/sleep` alone starts at the `bedtime` setting and `/sleep 6h` lasts six hours from it. A typed time (`/sleep 11:30pm 7am`) is read by the core with the night defaults, and the plugin adds nothing. Plain "sleep 11pm 7am" is an event called "Sleep".
- **Nights after midnight (D52):** a night belongs to the date it starts on, and spans may pass 1440. The app (not the plugin) files a new night that starts before noon under the previous date (quick-add and new items), and logs an early-morning start or a timer on tonight's night to last night while that has no actual and no running timer (and tonight's night has no actual of its own). A logged night counts once, under its start date, in the rule and the stats. See "A background-layer item type is a night" under the layers.

### Overhead (`core-overhead`)

- **Extension** `core-overhead/steps`, applies to `*`. Plan fields: `before` and `after`, both of kind `segments`.
- **Settings:** `presets`, a `rows` setting of named segment chains (gym, commute) with the columns `name` (text, required, unique), `before` and `after` (segments). Its `validate` hook refuses a blank name, a name with spaces around it and names that differ only in case (quick-add's `+name` ignores case). The app's quick-add, the preset bar and the name cache read and write these rows.
- **Timing:** returns one attachment per segment, chained backwards from the planned start and forwards from the planned end. The host turns these into `occupied` and the frontend draws them striped, as in the prototype.

### What dogfooding added to the API

Writing these two out on paper surfaced three things the first sketch lacked: the `segments` field kind, `standing` proposals, and rules that see every plugin's items.

## Example plugins: Geometry Dash and climbing

Both are external plugins (WASM components) that exercise the 0.2 kinds. They carry no readers or migrations of older data (D66, TD-12). Their crate docs (`plugins/geometry-dash`, `plugins/climbing`) are the full reference; this is the part that shows the 0.2 kinds at work.

**Geometry Dash** (`geometry-dash/practice`, "GD session"):

- **The level list (D56).** The plugin owns the collection `geometry-dash/levels` ("Levels", title `name`, `unique` `level_id`, at most 5000, so a snapshot is always complete): `name`, `level_id` (whole number from 1, optional, "The ID shown in the game") and `notes`. A run's `level`, a session's planned `level` and the `current_level` setting are refs to it. Levels are added in the collection editor, or inline from the picker ("Add “name”").
- `runs` (actual) is a `rows` field, one run per row: `level` (ref, required), `start` and `end` (percent 0 to 100, optional) and `played` (duration, minutes precision, optional). A level's time is the sum of `played` over its rows; a row with a level and a time but no `end` is play time with no run. Its `validate` hook refuses a run that ends before it starts and a start without an end.
- **Identity.** Names are not unique in the game, level IDs are, so the identity of a level is its entry; the ID is an attribute of the entry. Stats group by entry, label it with its name plus ` #<id>` when two levels in a stat share a name, and read a ref to a deleted entry as "Missing level". Two entries without an ID that share a name are labelled `Name (1)` and `Name (2)`.
- **Settings:** `practice_days` (`choices`), `window_start`/`window_end` (`time`), `sessions_per_week`, `session_minutes`, `wind_down_minutes`, `max_in_a_row` (with declared defaults and steps) and `current_level`. The days and the window declare no default: unset, the plugin practices on Tue, Thu, Sat from 16:00 to 22:00. `focus` is multi-line.
- **Stats** follow the view: the session time and the per-level lines (best run from 0, longest run, completions, play time) cover the sessions in it; the current level is read from the history range only (90 days back, 14 ahead), whatever the view.

**Climbing** (`climbing/session`):

- `climbs` (actual) is a `rows` field: `grade` (text, required, with help; case tells Font from French), `status` (choice sent or project, required, new rows start as sent) and `count` (whole number 1 to 99, optional, absent means once). Its `validate` hook checks every grade and reports a bad one under its cell.
- **Stats:** the session time and the hardest send "this week" follow the view; the pyramids and open projects are over the 90 days of history.

## Example plugin: running

The running plugin sizes next week from what you actually ran last week and places the runs in free time, so a bad week automatically reshapes the plan.

**Item type** `running/run`, layer `block`:

| Field | Kind | Phase |
| --- | --- | --- |
| `type` | choice: easy, tempo, intervals, long | plan |
| `distance` | number, km | both |
| `pace` | duration per km (`unit "/km"`, seconds precision: "5:40 /km") | both |
| `effort` | number, 1 to 10, step 1 | actual |

The extension `running/prep` adds the plan fields `warmup` and `cooldown` (minutes, step 1).

**Settings:** `run_days` (`choices`, mon to sun), long-run day (default `sun`), weekly increase (default 10%), cutback every N weeks (default 4), goal race date, warm-up (default 10) and cool-down (default 5) minutes. The defaults are declared, except for the run days: while `run_days` is unset (or names no day) the plugin runs on Tue, Thu, Sun.

**Planner**, run over the last 4 weeks and the next 2:

1. Last week's actual km against its planned km, and its average effort.
2. If actual reached at least 90% of plan and average effort was 7 or below, next week grows by the increase setting. Otherwise it holds. Every Nth week drops 20%.
3. Split the week: long run about 30%, one tempo or interval session, the rest easy.
4. Place each run on a run day in the first free slot that fits its `occupied` length, outside planned sleep. Keys look like `run:2026-W43:long`.
5. Fill `reason` so the ghost explains itself: "Last week 31 of 32 km, effort 6: +10%."

**Rules:** warn when hard runs (tempo, intervals, long) land on consecutive days, and when planned weekly km jumps more than 15% over the last logged week.

**Stats:** km in the view (the range on screen), done vs planned; for a whole week with nothing accepted yet, vs the proposed week.

With the SDK, the plugin is a struct implementing a trait whose methods all have defaults:

```rust
use diurna_sdk::prelude::*;

struct Running;

impl Plugin for Running {
    const HOOKS: &'static [Hook] = &[Hook::Plan, Hook::Check, Hook::Summarize];

    fn describe() -> Info {
        Info::new("running", "Running", env!("CARGO_PKG_VERSION"))
            .item_type(ItemType::new("run", "Run", "#e8590c")
                .field("type", Kind::choice(["easy", "tempo", "intervals", "long"]), Phase::Plan)
                .field("distance", Kind::number().unit("km"), Phase::Both)
                .field("pace", Kind::duration().unit("/km"), Phase::Both)
                .field("effort", Kind::number().range(1.0, 10.0), Phase::Actual))
            .history(["running/run", "core-sleep/night", "core/event", "core/block"], 28, 14)
    }

    fn plan(ctx: &Context) -> Result<Vec<Proposal>, String> {
        let week = Week::containing(&ctx.today);
        let last = ctx.totals("running/run", "distance", week.prev());
        let target = next_week_km(&last, &ctx.settings);
        Ok(place_runs(split_week(target), &ctx.free_slots(week.next())))
    }
}

diurna_sdk::export!(Running);
```

It builds with `cargo xtask build-plugins` (`cargo build --target wasm32-wasip2 --profile plugin --locked`), and installing it means copying the `.wasm` into the plugins folder.

## Example plugin: life in weeks

The life plugin shows your whole life as a grid of weeks, each shaded by what you actually did that week. It's inspired by [Cronicle](https://cronicle.me/), and it's the first plugin that needs a view of its own rather than a slot in the existing grids.

| Piece | What it does | API |
| --- | --- | --- |
| Settings | Birth date, expected lifespan (default 80 years), which item types shade the grid | Settings, 0.1 |
| Item type `life/moment` | A dated memory, milestone or goal, with a `kind` field: memory, now, ahead. Drawn as a marker on the normal calendar | Item types, 0.1 |
| Collection `life/weeks` | One line of reflection per week, keyed by ISO week | Collections, 0.2 |
| Stats | Weeks lived, weeks left, share of life so far | Stats, 0.1 |
| Command | "Write this week's line" | Commands, 0.2 |
| Trigger | A Sunday-evening reminder to write it | Triggers, 0.3 |
| Panel "Life" | The grid: 52 squares per row, one row per year | Panels, 0.4 |

**The grid**

- Past weeks are filled, the current week is marked, future weeks are outlined. Moments appear as dots on their week.
- Shading comes from real history: hours of actual time logged that week in the chosen types, such as runs, climbing sessions and nights of good sleep.
- Hovering a week shows its line of reflection and its moments. Clicking it opens that week in the Week view.

**What it adds to the API**

1. **Panels as top-level views.** A panel can register as a fourth view beside Day, Week and Month, not only as a side pane.
2. **Aggregated queries.** A lifetime grid spans more than 4,000 weeks, so loading every item would be slow. A host service `items.summary(range, bucket, types)` returns totals per week instead.
3. **Navigation.** A panel can ask the host to open a date in another view.

Until panels land, the plugin still works partially: moments, the weekly line and the countdown stats need only 0.1 and 0.2.

## Permissions, versioning and failures

**Permissions.** A plugin gets nothing beyond `host.log` by default: no files, no network, and a clock that never moves. Later capabilities are named in the manifest's `permissions` and approved by the user at install. The first one will likely be `net:<host>` for syncing from services like Strava, which the host grants by linking a restricted `wasi:http` import for that host only. Today none is granted: names in `permissions` are only requested (the plugin list shows them so), and a name the host does not know is also logged in the plugin's log when it is registered.

**Installing and uninstalling.** An installed plugin is a `*.wasm` in the data folder's `plugins/`, loaded at start (on a thread after the window opens, D97). Installing from Settings validates the component as `cargo xtask validate` does, copies it to `plugins/<id>.wasm` and starts it at once, replacing a running plugin of that id (D100). A file that is not a valid plugin, whose id is a built-in's, or whose id another file already provides is listed under "Not loaded" with the reason. Uninstalling removes the file, the registration, the plugin's proposals and its log; the data it stored (item fields, settings, collections, dismissed proposals) and the items of its types stay, so installing it again picks them up. README "Installing a plugin in the app" is the user's view.

**Versioning.**

- The WIT package carries the API version. The host loads plugins built against the current version only (0.2); there is no support for older ones (D66). It reads the version from the component's `manifest` export before instantiating anything, so any other version, including a 0.1 plugin, fails with "contract X unsupported; this host loads 0.2". A future 0.3 adds its own bindings next to the 0.2 ones, chosen by the same version check; nothing adapts one contract to another. `cargo xtask validate` reports the detected contract version. The plugin list does not carry it: every plugin it can list speaks the one contract the host loads. Within a minor version only new interfaces or worlds may be added.
- Each plugin versions its own fields. When a field's declared kind changes, the plugin's `upgrade` hook (interface `migrate`) converts the stored values. The host runs it when the plugin is registered (at start, on install and on replace): it finds the plugin's item-field and setting values whose stored kind differs from the declared one, sends them in chunks of 100 and writes the answers back, off the undo stack. The writes also clear the undo history (an undo barrier, D67), since an older step would write the old shape back. Before writing anything it makes a `VACUUM INTO` backup `backups/diurna-pre-upgrade-<plugin>-<version>.sqlite` in the app data directory, and it records `upgraded:<plugin>` = the plugin's version in `app_settings`, so the same version does not run again. An answer of `none` keeps the value, and the plugin keeps reading the legacy form. An upgrade that fails is not recorded and is tried again at the next registration.
- **The `upgrade` command (D56).** A change that no value-by-value conversion can make (a field whose stored variant stays the same, a change that needs the other data of the plugin, entries to create) is a plugin command with the reserved id `upgrade` (the SDK constant `UPGRADE_COMMAND`) and the target `none`; `Info::validate` refuses it with another target. No WIT type changes (0.3 may make it a hook). At registration, once per plugin version, the app runs the `upgrade` command and then the value `upgrade` hook, and records `upgraded:<plugin>` only when both finished. The command runs in rounds: each builds the plugin's plan context, except that the history ranges for the plugin's own item types reach back to the earliest stored item of those types; calls `prepare` (an `Err` or no edits ends the loop); checks the edits exactly as `run_command` does; makes the backup before the first write; applies them in one transaction with no undo step, which also clears the undo history (D67); announces the changes and repeats. It stops at 50 rounds or after a round that proposes the very edits of the round before (it changed nothing), logs it, and records nothing, so the next registration continues; a failure is logged and records nothing. The command must be idempotent: once everything is migrated it refuses (any `Err`), and an `Err` from it, like an empty edit list, means done for this version. Its edits may only put entries and set or clear fields and settings (creating items, logging actuals and deleting entries are refused); a field edit on an occurrence of a recurring series whose value that day only inherits is written to the series itself, once. A palette run of the command uses the same context. "Retry now" on a paused plugin runs a migration still pending. A plugin that changes its migration bumps its own `version`. One plugin's upgrade is capped at 3 s of wall clock per registration (worst case about 7 s: 3 s plus two migration calls of up to 2 s each; fuel usually ends a runaway call well before); when it stops there it records nothing and the next registration continues where it stopped (the command from the data, the value step from a saved cursor) (D38, D56).
- **Validating writes.** When the app writes one of the plugin's own fields or settings, the host first checks it against the declaration, normalises it (choices in declared order, row cells in column order), then asks the plugin's `validate` hook; any `problem` refuses the write and is reported with its row and column. A plugin that is off, paused or does not declare `validate` is not asked.
- **Settings defaults.** A setting may declare a default, which the host merges into `context.settings` (and the settings `timing` receives) while the setting is unset. `clear_plugin_setting` removes the stored value, so the default applies again; the host forgets what it remembered of the plugin's extension timing when its settings change.
- **Collections and `ref` (D54).** A plugin declares collections in its manifest (`collection-def`: fields, a `title` field, `unique` fields, `max-entries`) and the user fills them in Settings → Plugins → the plugin: a generic editor lists the entries by their title and adds, edits, deletes and reorders them with the same field controls as the row editor. Entries live in `collection_entries` under the collection's full id (`<plugin>/<local>`, so ids are namespaced by the owner like item types), keep their order, have a host-generated stable key, and stay when the plugin is uninstalled. A put is checked by the collection's field definitions (each field's kind and its `ref`s), then the title, then the plugin's `validate` hook (owner `collection`), then by the store inside its transaction (`unique` fields, `max-entries`); each change is one undo step. A plugin writes entries only through a command's edits (see Commands and parsers).
  - **Snapshots.** Every hook context (`plan`, `check`, `summarize`) carries the plugin's own collections, always, and the collections it names in `reads` whose owner is installed, each in the user's order and cut to 5000 entries (`complete` is false when cut). A collection change marks the owner and the readers dirty for the hooks they declare.
  - **`reads`.** Registration refuses a read the owner has not declared (the owner is registered and has no such collection) and a `ref` into a collection the plugin neither owns nor reads. A read whose owner is not registered yet is accepted: plugin files load in file order, so refusing would make loading depend on names. The collection is absent from the reader's contexts until the owner is registered.
  - **`ref` values.** A `ref(collection)` field or cell holds an entry key. A write (item field, setting, collection entry, accepted proposal) must name entries that exist in a collection an installed plugin declares, for the references that are new or changed (one the value being replaced already holds is left alone); an upgrade's answer with a missing entry in the plugin's own collections is not written; a proposal's refs are checked against the snapshot the plan ran on. A reference whose entry is deleted later is kept and shown as "Missing entry" in the picker until the user changes that reference: deleting never fails, and undoing the delete heals the reference. The UI offers a searchable picker of entry titles in the detail panel, the row editor and the settings form.

- **Commands and parsers (D55).** `commands.prepare` is one pure call per invocation, used for the preview and the run. The app builds the plugin's `plan` context plus the selected item or day (`inv.item`, `inv.day`) and calls it from `preview_command(plugin, command, target)`, which answers with the summary, the details and a token. The returned `edits` are validated as a whole before anything is applied; the first bad edit refuses the command:
  - **Namespace:** `set-field` and `clear-field` name an item of the invocation or its context and a field the plugin declares for that item's type; settings and collections are the plugin's own (reading another plugin's collection is not enough to write it); `create-item` only of its own item types, with a planned span within the limits above; `log-actual` only for its own items.
  - **Checks:** each edit is checked like the matching app write: `FieldDef::check`, `ref`s (D54, counting entries earlier edits of the same command put or delete), the plugin's `validate` hook, a created item like an accepted proposal with the night-filing rule (D52), `unique` and the entry limit by the store.
  - **Limits:** 200 edits, 50 detail lines, 256 KiB of edits, 4096-byte strings.
  - **Apply and undo:** `run_command(plugin, command, target, token)` applies all edits in one store transaction and one undo step labelled with the command. The token fingerprints the plugin set, the host's revision (a recompute or accepted proposal), the store's change counter and today; if it no longer matches, `prepare` runs again and what it answers now is applied (`rerun`). A plugin declining (`Err`) is not a failure.
  - **Parsers (D55, D65):** a plugin that provides `parse` is asked only when the quick-add line is a slash command that names it: `/<keyword>` for one of its `parse-keywords`, or the slash name of one of its item types (see "Quick-add and slash commands"). Plain text, a `/name` later in the line and an unknown command never ask a plugin, and a plugin with `parse` but no keywords is still asked through its type names. The plugin gets `text`, the line as typed with its `/command` still in it (so a 0.2 plugin that looks for its keyword with punctuation trimmed still finds it); the core's reading as `CoreReading`, where `words` are the title words as typed with the command token left out and `planned` is set only if the line named a start time; the selected date, the time and its settings with defaults. The core's readings all score 0.5; plugin readings are merged with them by score, best first (ties: the core's first), and listed as alternatives in the quick-add line (↑/↓ or Tab). A plugin reading keeps the core's `+preset` and warnings. Accepting a plugin reading creates the item with its plan fields through the checks of a field write. A plugin that is off or paused is not asked and its settings are not read; only a line that asks a plugin takes the store lock (for its settings, D38). The built-in `core-sleep` provides a native `parse` with no keywords (no WIT change, built-ins are linked natively): it is reached through `/sleep` and its aliases, and when no time was typed (`core.planned` unset) it returns a reading at the user's `bedtime` setting that lasts the typed length (`/sleep 6h`) or else the `target`, with the score 0.9, so it is the default reading. When a start time was typed it adds nothing and the core's reading stands.
  - **Palette (D57):** ⌘K lists the commands of plugins that are on and not paused, above the search hits, each with its plugin's name; they are found by label or keyword (from the start of a word), not by the plugin's name, and a typed Enter prefers a matching command. A command on an item is offered while an occurrence is selected, one on a day takes the day in view, one on nothing is always offered; `upgrade` is found by a search but not listed for an empty query. The active row shows `preview_command`'s summary (details or a refusal in its words under the list; Tab asks at once and moves focus to them); Enter runs it with that preview's token, one undo step labelled with the command (⌘Z), and the toast names the command.

**Failures.** A plugin that traps, runs out of fuel, passes its deadline or returns an error is marked degraded:

- Its last good proposals stay visible with a stale marker, and its error appears in the plugin list.
- Its items and field data are untouched, and every other plugin keeps running.
- The host retries on the next relevant change. After three failures in a row it stops calling the plugin until the user re-enables it. Migration calls are the exception: a failed upgrade is logged but never counts towards pausing a plugin that otherwise works, and it is retried at the next registration (D38).

## Repo layout

One Cargo workspace. The WIT file sits at the root because both the host and the SDK generate bindings from it.

```
diurna/
  Cargo.toml              workspace
  wit/
    diurna-plugin.wit      the contract
  crates/
    diurna-core/           dates and spans, recurrence, quick-add and slash parsing, the todo fill, the night-filing and retype placement rules, ids of the built-ins
    diurna-store/          SQLite baseline schema, queries
    diurna-host/           PluginRuntime trait, wasmtime host, scheduler, proposal cache
    diurna-api/            the application API over the store and the host: functions, DTOs and errors, the plugin host and its driver, `Db` (the store behind a mutex, the clock and the host), the app log, the data folder (location, lock, opening); no Tauri
    diurna-cli/            the `diurna` command-line tool: a library `run(...)` and a thin binary over diurna-api (D105); built-in plugins only, reads read-only, writes under the data folder's lock
    diurna-sdk/            for plugin authors: bindings, Plugin trait, builders, helpers
    diurna-builtin/        core, core-sleep and core-overhead, linked natively
    diurna-wasm-build/     building plugins as components: the target check for xtask, a test helper
  plugins/
    sample/               tiny plugin that touches every hook; the host's WASM tests load it
    running/              first external plugin, built for wasm32-wasip2
    geometry-dash/        external plugin: runs as rows, per-level stats
    climbing/             external plugin: climbs as rows, grade pyramid
  app/
    src-tauri/            Tauri commands, events and window over diurna-api; the `async` calls of the managed `Db` (`DbAsync`)
    ui/                   SolidJS frontend
  xtask/                  build, validate and install plugins, build and run the app (app, run, dev); `cargo xtask check` runs the whole local gate
```

Because built-ins and external plugins share the `Plugin` trait, the same plugin can run natively in unit tests and as WASM in integration tests. Comparing the two outputs catches binding bugs early.

## Quick-add and slash commands

The command line at the bottom of the window (D65, `docs/designs/m6-slash-design.md`) makes things from the words you type. The type of what it makes is chosen on purpose: by a slash command first in the line, or with the type chip. A title never decides it.

- **Plain text is an event.** A line with no leading `/` always reads as a `core/event`, whatever the words: "sleep 11pm 7am" is an event called "Sleep". The date, time and length words, `+preset` and the bare-hour am/pm alternatives work as in the prototype. No plugin is asked and no lock is taken. There is no kind word and no "keyword as title" reading any more (this replaces D11's kind words and D55's "keyword anywhere" trigger).
- **A slash command is the first token only.**
  - A line whose first token starts with `/` is a command line. The command is that token, lower-cased with one trailing comma removed, like every token, so `/Sleep` is `/sleep`. The rest of the line is its argument.
  - **Exact names only.** The token must equal a name or alias. There is no prefix matching; the command list helps you type the full name.
  - **An unknown command** adds an event, keeps the token in the title as typed and warns: "No command /slep; added as an event". A lone `/`, or `/` and a space, is plain text without a warning, because the user is about to pick a command.
  - **A `/name` later in the line** is a title word. If it exactly names a command, the reading warns "Put /sleep first to use it". `/event` is the escape for a title that starts with a command name.
- **Built-in commands** (reserved names):

  | Command | Makes |
  | --- | --- |
  | `/event` | A `core/event`. The explicit default, and the escape above |
  | `/block`, `/task` | A `core/block` ("Task block") |
  | `/todo` | A todo in the inbox, read by `diurna_core::tasks::parse_task_line`: `/todo Draft report due fri !high 45m`. `+todos`, a preset word or a later command are words of the todo text and warn, as for any task line |

  `go`, `log`, `note` and `help` are reserved for later: no plugin is given them, and until they exist they are unknown commands.
- **Plugin type commands.** Every item type of a plugin that is on and not paused has a command. Naming is a convention, as D52 and D56 were (no WIT change; 0.3 may add an explicit `slash` field to `item-type`, see the version table):
  - **The primary name** is the first free of: the first word of the label as lower-case ASCII letters and digits, the local type id, the whole label with its words joined by `-`, the full type id. A candidate is free when it is non-empty, not reserved and not wanted by another type at the same step. When two types want the same word, neither gets it, so a built-in never loses a name to a plugin installed later.
  - **Aliases** are the local id and the full id (the full id is always unique). An alias shared by two entries is dropped for both.
  - **Parse keywords** of a plugin with `parse` are further names of that plugin's first type entry. A keyword is dropped, with one line in the plugin's log, when it is reserved or another plugin's name, when two plugins both list it (for both), or when its plugin has no item-type command to attach it to.
  - Today's table: `/sleep` (`/night`, `/core-sleep/night`), `/run` (`/running/run`), `/climbing` (`/session`, `/climbing/session`), `/gd` (`/practice`, `/geometry-dash/practice`), `/sample` (`/sample/task`).
  - `/event` and `/block` always work, even when the `core` plugin is off. A plugin that is switched off or paused loses its commands.
  - The table is built by the pure `diurna_core::slash::table(types, keywords)` and resolved by `slash::resolve`, so a CLI can reuse it. The app keeps it in `PluginHost`, rebuilt when the plugin epoch or the set of active plugins changes, so plain lines stay lock-free. `slash_commands()` lists it for the UI (name, aliases, kind, type, plugin, label, description, colour).
- **`+preset` and `+todos` after a command.** They work after any item command, exactly as in plain text: `/block Work thu 1pm +todos`, `/run 6pm +commute`. On `/todo` they are words of the text.
- **What a typed type does.** The core reads the rest of the line as that type, with the type's default length and the night defaults for a night. If the type's plugin provides `parse` it is asked as described under Parsers in "Commands and parsers". Choosing a type never adds readings; it rewrites the text, so the text stays the single source of truth.
- **Slash command or palette.** A slash command makes something from the words you type, and the rest of the line is its argument. The palette (⌘K) finds things and runs actions that take no words, usually on the selection or the day in view. Plugin commands take no arguments in 0.2, so they stay in ⌘K; a plugin's parser is reached through its slash names. Commands that take text (0.3) could be reached from both.
- **The command list.** While the caret is in a first token that starts with `/`, the listbox shows the commands that match it by prefix (names and aliases): `/sleep`, a colour dot and the plugin that provides it. A type row shows the type's label ("Sleep"); only `/todo` shows a description ("Add a todo: due fri !high 45m"). Tab or Enter completes to `/sleep ` and adds nothing; ↑ and ↓ move; Escape closes it. A lone `/` lists everything, and after the space the readings return. The global `/` shortcut (outside text fields) focuses the line, and a second `/` starts a command.
- **The type chip and picker.** The summary line starts with a chip for the reading's type (a colour dot and its label, `[Todo]` for a todo): `[● Sleep ▾] · Mon 12 · 11:30pm–7am (Tue)`. A click, or Alt+↓ in the line, opens the type picker: every command that makes a type, plus Todo, with label and colour. Choosing one replaces the first token with that command's primary name; choosing Event removes the token; the line is parsed again. Labels come from the plugin manifests.
- **The habit hint.** When a plain line's first word is the name of a non-event command ("sleep 11pm 7am"), a quiet hint says "/sleep makes it a Sleep" (for `/todo`, "/todo adds it as a todo"). It is not a warning and not a reading: Tab does not reach it, and Enter still adds the event.
- **Empty-line hints** are `/ add` and `⌘K commands`, and the placeholder shows the forms: `gym tue 6pm 1h · /block essay 9-11am · /sleep 11:30pm 7am · /todo report due fri`. Settings → Keyboard lists `/` in the command line and Alt+↓ for the type picker.

### Converting an item's type

An existing item's type is changed with `set_item_type(item_id, date, scope, type_id)` (the detail panel's Type chip, D65). The store's `Store::set_item_type(item_id, date, scope, &TypeChange { type_id, place })` applies the change in one IMMEDIATE transaction and one undo step, "Change type". It applies the placement its caller passes (`place`); when an item is filed into or out of a night (below) is decided by the pure `diurna_core::placement::Retype::placement` (and `file_night`), which the app feeds with the item and the registry's answer to "is this type a night?" (`place_for` in `crates/diurna-api/src/retype.rs`); which types are allowed is decided by the app (`require_creatable_type` in `crates/diurna-api/src/slash.rs`), as it needs the plugin registry.

- **Scopes.** They work as in `edit_occurrence`: This detaches the day, This and later splits the series, All edits the row. The answer names the item that now has the new type, how many todos were unlinked (`unlinked_todos`) and, when the item moved, the date it is filed under (`filed_date`).
- **Which types.** Any creatable type: a type of a plugin that is on and not paused (core always is), the same list as the picker. An unknown type or one of a plugin that is off or paused is `invalid`. Setting the type the item already has does nothing and records no step.
- **Todos.** Only `core/block` items hold todos in the interface (the store accepts todos on any item; the restriction is the UI's). Leaving `core/block` unlinks the open todos linked to the affected occurrences, and they go back to the pool; done todos keep their link as history. The count is of todos linked directly to the block, not their subtasks.
- **Filing and unfiling (D52).**
  - *To a night* (a type on the background layer): a one-off, or the copy a This scope detaches, whose start is in 0..720 and that has no actual that day is filed under the previous date with the start plus 1440.
  - *From a night:* a one-off or This copy with no actual whose start is 1440 or later is unfiled to the next date, with the start minus 1440. This is the reverse of filing.
  - *Exceptions:* neither move happens for a series (D62 allows a night series in the morning frame, and an evening-frame event series stays drawable), for an occurrence with an actual that day, or for one whose timer is running (a running timer counts as logged). The moved item takes its actual, dated fields, timer date and todo links with it.
  - The panel's toast says what happened: "Changed to Sleep · filed under Mon 12" into a night, "Changed to Event · moved to Tue 13" out of one, and " · 2 todos back in the pool" when a block gave up its todos; ⌘Z undoes it.
- **What stays.** The old type's plugin fields stay stored under their plugin namespace (D23), hidden while the new type does not declare them and shown again when the item is converted back; extensions that apply to `*` or to the new type stay visible. The `open` flag stays stored but does nothing outside `core/block` (the fill reads only blocks) and comes back into effect when the item is converted back. Actuals, notes and a running timer are kept.
- **Ordinary edits cannot change the type.** `ItemEdit` (and its DTO) has no `type_id`; only `Store::set_item_type` retypes an item, and proposal edits never send a type (D30).
- **Host.** Both the old and the new type are announced, so planners and rules recompute. Converting a planner's item (a run, a night) makes that plugin propose again for that day.

## Task management

Nested todos fill the work space the user declares (D59). The full design is `docs/designs/m5-tasks-design.md`. The core keeps it, because the 0.2 contract can't express it (see "Core vs plugins").

- **Nested todos.**
  - Any todo can have children, to 32 levels. Each level has its own due date, priority and estimate.
  - Effective due is the earliest of the todo's own due date and its ancestors'. Effective priority is its own, or the nearest ancestor's.
  - A parent keeps its own estimate as the guess. Its parts are the sum of the estimates of the open leaves below it, and the row shows both.
  - Completing a todo completes its open children. Reopening one reopens its done parents. Delete removes the subtree. Each is one undo step.
  - A todo with open children can't be linked to a block. A linked todo covers its subtree.
- **Too long.**
  - An open leaf whose estimate is over the threshold gets the warning "Too long — split into subtasks" and a **Split…** button.
  - The threshold is the setting **Split todos longer than**: 90 minutes by default, 15 minutes to 8 hours, or Off.
  - It is a nudge. The fill still places such a leaf when it fits.
  - The storage rules live in the store (`Store::todo_split_threshold`, `set_todo_split_threshold`): the text `off`, the 90-minute fallback for a missing or unreadable value, and the 15 to 480 range. The app only calls them.
- **The live fill.**
  - The plan is recomputed on every read and stores nothing. A pure function, `diurna_core::tasks::fill`, orders the pool and places it.
  - **The pool:** open leaves with an estimate that no link to an occurrence that has not ended covers. That includes carried-over todos. A todo without an estimate is never placed.
  - **Carried over (missed):** an open leaf whose nearest link is to an occurrence that has *ended*, meaning its end is at or before now. That is a block on a past day, and also a block that ended earlier today. A block still running keeps its todos. The store has no clock, so `todo_groups`, `fill_plan`, `apply_fill` and the `Unscheduled` task filter take `today` and `now` (minutes after local midnight). A missed leaf goes back to the pool: the fill can offer it a later open block today, or a later day. The sidebar lists its tree under Carried over with "Missed in Deep work, today" (or the day), and the sidebar reads the lists again when the clock passes the end of a linked block.
  - **Targets:** occurrences of open `core/block` items from today to 14 days ahead that haven't ended.
  - **Capacity:** the block's remaining length (from now, if it has begun) minus the remaining estimates of the open todos already linked to it. Events inside a block are ignored.
  - **Order:** effective due date (overdue counts as today, none last), then priority, then creation.
  - **A todo is placed whole or not at all.**
  - **Two passes.** Pass 1 puts a todo in the first block with room on or before its due date; an overdue todo may take today's blocks in pass 1 and is marked late. Pass 2 puts what is left, if it has a due date, in the first block with room after it, marked late.
  - **Not placed:** `too_big` (bigger than every open block's remaining length; never when there are no open blocks), `no_space_before_due` or `no_space`. The sidebar's "Doesn't fit" notice offers **Add work time**, which fills quick-add with `/block Work <day> +todos `.
- **Accept, skip, Plan all.**
  - Proposals are tentative rows (✓ and ×) in the sidebar and in the block's panel.
  - ✓ links one todo to its block, after a recheck against the current plan. **Plan all** links every proposal as one undo step. Neither moves a link to an occurrence that has not ended.
  - × ("Not in this block") records a `todo_fill_skips` row, and the next plan offers another block.
  - A collapsed parent with proposals inside shows "+n proposed", so Plan all (n) never counts rows that are hidden. When open todos wait for a block but the plan proposes nothing, Inbox says "Give a todo an estimate and turn on Open for todos in a block."
- **Block load.** A task block on the grid shows its done and linked leaves, and `+n` for tentative rows (`2/5 +2`). The week stats show "Todos in blocks".
- **Quick entry.**
  - `+todos` after `/block` (or `/task`) opens the block for todos, at series level when it repeats: `/block Work thu 1pm +todos`. After any other item command it is ignored with a warning.
  - `/todo` adds a todo to the inbox from the quick-add line, through the same task line: `/todo Write report due fri !high 45m`. The todo fields take a task line: `Write report due fri !high 1h30`. `due` takes a date word, `!`, `!high`, `!normal` or `!low` set the priority, and `45m`, `1h30` or `1h 30m` the estimate. The first value of each kind counts, and a word that can't be used stays in the text, with a warning.
- **For a CLI:** the rules live in the store and in `diurna_core::tasks` (`fill`, `parse_task_line`, `too_long`), so `task add`, `task move`, `task plan` need no new logic.

## Milestones and open questions

Each milestone ends with something usable day to day, and the WASM host comes only after the contract has been proven natively. Milestones 1 to 7 are built; `ROADMAP.md` lists what is built and what could come next.

1. **Core app.** Port the prototype to Tauri and SQLite: grids, quick add, plan vs actual, recurrence, todos, search, notes, duplication. No plugins yet.
2. **Contract and native host.** Write the WIT at 0.1, build the SDK trait, and reimplement sleep and overhead as native built-ins. Done when the app matches the prototype.
3. **WASM host.** Load components with `wasmtime`, add fuel, deadlines and memory limits, and an install flow. Ship running as the first WASM plugin.
4. **Stress the contract.** Write the Geometry Dash and climbing plugins, then revise the WIT to 0.2 with whatever they needed.
5. **Task management.** Nested todos with due dates, priorities and estimates, a "too long, split it" nudge, and a live fill that proposes todos into work blocks the user marks "Open for todos", and a quick task syntax (`+todos`, `due fri !high 1h30`). See "Task management" (D59, `docs/designs/m5-tasks-design.md`).
6. **Explicit item types.** Quick-add becomes a slash command line: plain text is an event and a type is chosen on purpose, with `/sleep`, `/block`, `/todo` and the types of plugins, or with the type chip. The detail panel gets a Type picker that converts an existing item. See "Quick-add and slash commands" and "Converting an item's type" (D65, `docs/designs/m6-slash-design.md`).
7. **Command-line tool.** A `diurna` binary over `diurna-api` that reads days, weeks, todos and search while the app runs, and writes (quick-add, todos, edit, type, repeat, delete, undo, backup) under the data folder's lock. Built-in plugins only (D105, `docs/designs/cli-design.md`).

**Open questions**

- [x] Should sleep stay a recurring item the user owns, or become standing proposals from the plugin as described above? Standing proposals (D26).
- [x] How do plugins declare field migrations between their own versions? The `upgrade` hook, run at registration (see Versioning).
- [ ] When do plugins get custom UI (a GD progress chart, a climbing grade pyramid), and is a sandboxed webview panel the right mechanism?
- [x] Is a multi-select field kind needed (run days, climbing styles), or are settings with several flags enough? Yes: the `choices` kind (several of a declared list), used by the run days and the GD practice days (D47).
- [x] Should rules see every plugin's data, or only the types they declare in their history request? Every plugin's items in the visible window (D18), plus the rule's own history request (D41); `plan` and `summarize` get the history request.
