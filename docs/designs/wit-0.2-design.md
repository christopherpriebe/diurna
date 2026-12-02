# WIT 0.2 design (M4-03)

The design for the plugin contract revision, settled as D47 in `DECISIONS.md`. M4-03a–e and M4-04/M4-05 implement it. Where this file and `docs/plugin-architecture.md` disagree, update the architecture doc as part of the task that changes the behaviour.

Two facts from the toolchain shape it:
- wasmtime 49's generated bindings can look up each exported interface on its own (`<Iface>Indices::new(&InstancePre)` then `.load(store, &instance)`), so the host can treat exports as optional.
- Rust guests built through the SDK (wit-bindgen 0.61 `pub_export_macro`) must export the whole world, so which hooks a plugin really provides has to be declared in the manifest.

## 1. World structure, compatibility, versioning

- (The 0.1 file was frozen as a compat copy under `wit/`; TD-09 deleted it.) `wit/diurna-plugin.wit` becomes `diurna:plugin@0.2.0`. The D19 cleanup (`//` → `///`, unused `use`s) applies to 0.2 only.

```wit
package diurna:plugin@0.2.0;

/// The smallest valid plugin. Other languages can `include` it and add only what they implement.
world base { import host; export manifest; }

/// What the Rust SDK targets. Only `manifest` is required; every other export is optional.
world plugin {
  include base;
  export extension;  export planner;  export rules;  export stats;
  export parser;     export commands; export validator; export migrate;
}
```

- The manifest declares hooks (`info.hooks: list<hook>`); the host also inspects exports. A declared hook whose interface isn't exported is a load error; an exported interface that isn't declared is never called.
- SDK: `Plugin` gets a required associated const `const HOOKS: &'static [Hook]`; the guest adapter and `NativeRuntime` copy it into `info.hooks`. `Info::validate` cross-checks: extensions need `Timing`, commands need `Command`, `parse-keywords` need `Parse`.
- Payoff: "Provides" in Settings lists Planner/Rules/Stats truthfully; the scheduler stops treating every plugin as a checker.

### Compatibility with 0.1 components (removed, D66 / TD-09)
- This section described the 0.1 adapter: two `bindgen!` modules (`v01` frozen, `v02`), `enum Bound { V01, V02 }`, `convert/v01.rs` that down-converted inputs and up-converted outputs, the frozen compat copy of the 0.1 WIT, the checked-in 0.1 fixtures and an import allowlist that accepted `diurna:plugin/*` at `0.1.x`. All of it is deleted, together with the UI's scale guess for 0.1 plugins and the `contract` field of the plugin list.
- What remains: the host binds `0.2` only. `Bound` and `Indices` hold the 0.2 exports (`Option<Guest>` per optional interface); `Contract` has the one variant `V0_2` and `contract::detect` still reads the version of the `manifest` export, so a 0.3 adds a variant and its own bindings. Any other version fails with "contract X unsupported; this host loads 0.2" (a 0.1 component is refused before the import allowlist, so that is the message it gets). `xtask validate` reports the detected contract version.
- The SDK builds only 0.2.

### Versioning rules
- The package version is the contract version. The host loads the current minor only (0.2). It once loaded the previous minor as well; D66 dropped that.
- Within 0.2.x only new interfaces or worlds may be added; existing types and functions never change (component typechecking is structural and exact).
- So 0.2.0 defines every shape M4-04/M4-05 need (collections, `ref`, parser, commands). The host serves collections and `ref` since M4-04a (D54).
- `info.version` stays the plugin's own version; the SDK exports `CONTRACT_VERSION = "0.2.0"`.

## 2. Field kinds

```wit
// types
variant cell-value {
  number(f64), text(string), duration(u32), choice(string), choices(list<string>),
  flag(bool), day(date), time(minutes), segments(list<segment>), ref(string),
}
record cell { key: string, value: cell-value }
record row { cells: list<cell> }                 // a column without a cell is empty
variant field-value {
  number(f64), text(string), duration(u32), choice(string), choices(list<string>),
  flag(bool), day(date), time(minutes), segments(list<segment>), ref(string),
  rows(list<row>),
}

// manifest
record number-spec   { unit: option<string>, min: option<f64>, max: option<f64>, step: option<f64> }
enum   duration-precision { seconds, minutes }   // seconds: "5:40"; minutes: "1h 20m" / "45m"
record duration-spec { unit: option<string>, min: option<u32>, max: option<u32>, precision: duration-precision }
record text-spec     { multiline: bool }
record column-def {
  key: string, label: string, kind: cell-kind, required: bool,
  help: option<string>, placeholder: option<string>,
  default: option<cell-value>,                   // prefill for new rows in the editor only
}
record rows-spec     { columns: list<column-def>, max-rows: option<u32>, unique: list<string> }
variant cell-kind {
  number(number-spec), text(text-spec), duration(duration-spec), choice(list<string>),
  choices(list<string>), flag, day, time, segments, ref(string),
}
variant field-kind {
  number(number-spec), text(text-spec), duration(duration-spec), choice(list<string>),
  choices(list<string>), flag, day, time, segments, ref(string), rows(rows-spec),
}
record field-def {
  key: string, label: string, kind: field-kind, phase: phase,
  help: option<string>, placeholder: option<string>,
  default: option<field-value>,                  // settings only in 0.2.0
}
```

- `rows` is the list kind (`list`/`record` are WIT keywords). Rows are flat with keyed cells (columns can change across versions; unknown cells are kept). No nested rows; `segments` allowed in a cell. Rows have no ids; a rows value is replaced whole on each write (one undo step).
- Number `step`: value = min (or 0) + k·step within 1e-9. An explicit step of 1 with bounds of at most 10 steps renders as a scale (replaces D34's inference).
- Duration: `unit` suffix ("5:40 /km"), bounds, precision.
- `time`: minutes from midnight, 0..=1440 (1440 = "24:00").
- `choices`: distinct options, normalised to declared order on write (D31 compares JSON).
- `text-spec.multiline`; `help`/`placeholder` on fields and columns.
- `default` on settings only; the host merges declared defaults into `ctx.settings` when unset. A plugin needing "unset means infer" declares no default. Clearing settings: new app command `clear_plugin_setting` (store `clear_setting` exists; host `validate_setting_clear`; IPC fixture).

### Encoding
- Wire: WIT values as above; the SDK mirrors WIT (`CellKind`/`CellValue`, `From<CellValue> for FieldValue`).
- Store and DTO: serde, externally tagged. A row is a JSON object keyed by column, cells in column order, empty cells omitted: `{"rows":[{"level":{"text":"Bloodbath"},"level_id":{"number":10565740},"start":{"number":0},"end":{"number":52}}]}`.
- D23 slots unchanged: a rows value is one `item_fields` value; a day override replaces the whole list; M2-20 applies.
- TS: `"text"` and `"duration"` become objects (`{text:{multiline}}`, `{duration:{...}}`).

### Validation and limits
- `FieldDef::check`: step and duration bounds; `time` 0..=1440; `choices` a distinct subset; `ref` non-empty; `rows`: ≤ max-rows, declared column keys at most once per row, required cells present, each cell checked by its column kind, `unique` columns distinct, encoded value ≤ `MAX_VALUE_BYTES`.
- `Info::validate`: 1–16 columns, unique keys, cell kinds only; `default` only on settings and passes `check`; step finite > 0; min ≤ max; help/placeholder ≤ 512 bytes; hooks cross-checks.
- SDK constants: `MAX_ROWS` 200, `MAX_COLUMNS` 16, `MAX_VALUE_BYTES` 64 KiB, `MAX_HELP_BYTES` 512, `MAX_ENTRIES` 1000 (moved from host `validate` into the SDK so plugins can read the host's output limits). Strings in rows stay ≤ 4096 bytes.

### Plugin-side validation
```wit
interface validator {
  use types.{field};
  variant owner { item-type(string), extension(string), setting, collection(string) }
  record problem { row: option<u32>, column: option<string>, message: string }
  validate: func(owner: owner, field: field) -> list<problem>;
}
```
Called by the host on app writes of the plugin's own fields and settings, after `check`; a problem refuses the write and shows under the cell or row.

## 3. Hook signature changes

`context` moves into `types`:
```wit
record context {
  today: date, now: minutes, horizon-end: date,
  items: list<item>,
  settings: list<field>,          // stored values merged over declared defaults
  dismissed: list<string>,        // plan only: own keys dismissed in the history window, newest first, ≤ MAX_ENTRIES
  collections: list<collection>,  // own collections plus installed `reads` (M4-04a)
}
```

| Hook | Change |
| --- | --- |
| `extension.timing` | `timing: func(extension-id: string, items: list<item>, settings: list<field>) -> list<list<attachment>>`. SDK trait stays per item: `fn timing(ext, item, settings: &[Field])`; the adapter loops. The host drops an extension plugin's timing cache when its settings change. |
| `stats.summarize` | `summarize: func(ctx: context, view: view) -> list<stat>`, `enum view-kind { day, week, month }`, `record view { kind: view-kind, start: date, end: date }`. Context = history request plus requested types over the view. New scheduler dirty set `summarize`: a window change marks only stats providers. |
| `rules.check` | `variant subject { item(string), day(date), plugin }`, `record field-ref { key: string, row: option<u32> }`, `record warning { subject: subject, field: option<field-ref>, severity: severity, message: string }`. Host validation: an item must be in the context; a day inside the check window or history range; `field` only with `item`, naming a field the plugin declares that applies to the item's type. |
| `planner.plan` | Unchanged; the context gains `dismissed` and defaulted settings. |
| History request | `record history-range { type-ids: list<string>, days-back: u32, days-ahead: u32 }`, `record history-request { ranges: list<history-range> }` (≤ 8 ranges); `"*"` means every type. SDK: `.history(..)` keeps replace semantics; `.history_range(..)` appends. |

## 4. Collections (WIT shape now; host in M4-04)

No service imports in 0.2: reads arrive as snapshots in `context.collections`; writes are edits returned by `commands.prepare`, validated and applied by the host in one store step (keeps hooks pure and parity-testable, one undo step per command, and no re-entry into the store while a recompute holds the lock, D28). kv is dropped from 0.2.

```wit
// types
record entry { key: string, fields: list<field> }
record collection { id: string, entries: list<entry>, complete: bool }   // complete=false if truncated (cap 5000)

// manifest
record collection-def {
  id: string, label: string,
  fields: list<field-def>,        // phase ignored
  title: string,                  // field shown in pickers and `ref` cells
  unique: list<string>,           // e.g. GD level_id
  max-entries: u32,               // ≤ 10 000
}
// info: collections: list<collection-def>, reads: list<string>
```
- Keys are host-generated (or chosen by the plugin in an edit) and stable; identity comes from `unique`.
- A plugin's own collections are always passed; another plugin's needs `reads` (shown under "Reads"); writing another plugin's collection isn't possible in 0.2.
- Storage (M4-04, migration 6): `collection_entries(collection TEXT, key TEXT, plugin TEXT, fields_json TEXT CHECK(json_valid), position INTEGER, PRIMARY KEY(collection, key)) WITHOUT ROWID`; unique constraints checked in the store transaction; undo triggers from the generator; uninstall keeps the data.

## 5. Parsers and commands (WIT only; host/UI in M4-04/M4-05)

```wit
interface parser {
  use types.{date, minutes, span, field};
  record core-reading { date: date, planned: option<span>, words: list<string> }
  record parse-input { text: string, today: date, now: minutes, selected: date, core: core-reading, settings: list<field> }
  record reading {
    score: f32, type-id: string, title: string, date: date,
    planned: option<span>, plan: list<field>, summary: string,
  }
  parse: func(input: parse-input) -> list<reading>;
}
```
- Manifest: `parse-keywords: list<string>` (lower case, ≤ 32); the host calls `parse` only when a token matches. The core keeps parsing dates and times.

```wit
interface commands {
  use types.{context, item, date, field, span, phase};
  use planner.{proposal};
  // manifest: record command-def { id: string, label: string, keywords: list<string>, target: command-target }
  //           enum command-target { none, item, day }
  record invocation { command: string, item: option<item>, day: option<date>, ctx: context }
  record field-edit { item-id: string, phase: phase, field: field }
  record field-clear { item-id: string, phase: phase, key: string }
  record entry-put { collection: string, key: option<string>, fields: list<field> }
  record entry-delete { collection: string, key: string }
  record actual-edit { item-id: string, actual: span }
  variant edit {
    set-field(field-edit), clear-field(field-clear),
    set-setting(field), clear-setting(string),
    put-entry(entry-put), delete-entry(entry-delete),
    create-item(proposal), log-actual(actual-edit),
  }
  record prepared { summary: string, details: list<string>, edits: list<edit> }
  prepare: func(inv: invocation) -> result<prepared, string>;
}
```
- One pure `prepare` serves the palette preview and the run (Enter applies `edits`, re-running `prepare` if the data changed). Edits are limited to the plugin's own namespace and applied as one undo step labelled with the command.

## 6. Field migrations

```wit
interface migrate {
  use types.{field-value};
  use validator.{owner};
  record stored { owner: owner, key: string, value: field-value }
  /// Values whose stored kind no longer matches the declaration; result[i] for values[i]; none keeps it.
  upgrade: func(values: list<stored>) -> list<option<field-value>>;
}
```
- Runs at registration (start, install, replace): the app finds the plugin's `item_fields`/`plugin_settings` values whose variant tag differs from the declared kind, calls `upgrade` in chunks of 100 under the call budget and writes the results.
- Not on the undo stack; the app first makes an automatic `VACUUM INTO` backup `backups/diurna-pre-upgrade-<plugin>-<version>.sqlite` if anything will change, and records `upgraded:<plugin>` = version in `app_settings` so it doesn't retry within a version.
- Values that come back as `none` stay; plugins keep reading the legacy form; the UI shows a mismatched value read-only ("Old format") with a Clear button.

### Registration-time `upgrade` command (M4-04c, D56)

The value `upgrade` hook cannot migrate a change that leaves the stored variant as it is (a `rows` cell that was text becoming a `ref` is still a `rows` value, and `FieldKind::holds` compares tags only), cannot see the plugin's other data, and cannot create collection entries. Without changing any WIT type, a plugin command with the reserved id `upgrade` and target `none` is the plugin's migration step (the SDK constant `UPGRADE_COMMAND`, checked by `Info::validate`). The app runs it at registration, once per plugin version, before the value hook, in rounds of `prepare` (context: the plan context with the history of the plugin's own item types reaching back to the earliest stored item), the edits checked as `run_command` checks them, the backup first, applied in one transaction with no undo step (`Store::apply_edits_unlogged`), at most 50 rounds, stopped by a round that changes nothing. See "Versioning" in the architecture doc and D56. 0.3 may make this a hook (`migrate.prepare`).

### Per plugin
- **core-overhead:** `presets` becomes `rows { name: text required unique, before: segments, after: segments }` under the same key; `upgrade` converts the D27 text with `parse_presets`; name normalisation moves to its `validator`; quick-add, the preset bar, the D38 name cache and `set_plugin_setting` use rows; `validate_presets` is retired. `type_presets` (D39) is deferred.
- **core-sleep:** `bedtime`/`weekend-bedtime` become `time` (`upgrade`: seconds ÷ 60); `target` becomes `duration(precision minutes)`; declared defaults; `wakeups` step 1.
- **Geometry Dash:** (M4-04c moved the level to a ref to the plugin's level list, see the `upgrade` command above and D56; this is the M4-03e shape.) `runs` text → rows with columns `level` (text, required), `level_id` (number, step 1, min 1, optional), `start` (0–100), `end` (0–100), `played` (duration, minutes precision, optional; a level's time is the sum of `played` over its rows). `upgrade` reuses `parse_runs` (`52` → 0→52; a share goes on the level's first row); any unreadable entry keeps the whole value as text (the old parser and rule warning stay for it). Identity: rows with an ID group by ID; rows without one group by name key, unless that name maps to exactly one ID in the history. `current_level` accepts a name or an all-digit ID. Window hours become `time` settings (`window_start`/`window_end`, old hour numbers read as a fallback); practice days become a `choices` setting (old flags as fallback); `focus` multiline; declared defaults.
- **Climbing:** `climbs` text → rows with `grade` (text, required, help), `status` (choice sent/project, required, default sent), `count` (step 1, 1–99, optional, absent = 1); `upgrade` reuses the climbs parser; the `validator` checks grades per row.
- **Running:** `pace` becomes `duration{unit "/km", precision seconds}`; `effort` step 1; warm-up/cool-down step 1; run days become `choices` (old flags as fallback); declared defaults.
- **All:** `summarize` uses `view` (D31's "only when the current week is on screen" goes away); built-ins stay native, compiled against the 0.2 SDK with `HOOKS`.

### Deferred to 0.3 or later
Stat tables/series and panels, item subtitles, item status, intensity/load on items, dynamic choice options, availability across all plugins (partly covered by `"*"` ranges), per-type default overhead (`type_presets`).
