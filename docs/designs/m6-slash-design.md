# M6 design: the slash command line and explicit item types

Settled with the user before implementation (D65). Where this file and the PLAN entries differ, this file wins.

User choices (2026-10-22):
- **Plain text is an event.** Plain quick-add text always makes an event, whatever the words: "sleep 11pm 7am" is an Event called "Sleep".
- **Types are chosen on purpose.** A type is chosen only with a slash command first in the line (`/sleep 11pm 7am`, `/block essay 9am`, `/run 5k`), or with the type chip in the preview.
- **A slash-command line.** The bottom command line becomes a slash-command line in general: typing `/` lists the commands with descriptions. ⌘K stays the palette.
- **Exact names only.** There is no prefix matching: autocomplete helps you type the full name.
- **Type picker.** The detail panel gets a Type picker that converts an existing item. Converting a task block sends its open linked todos back to the pool.
- **Sleep.** "sleep" leaves the core and becomes the sleep plugin's name. `/sleep` with no time starts at the user's bedtime setting.

## What exists, and what is wrong

- **Today:**
  - `diurna_core::quick` treats `event`, `block`, `task` and `sleep` as kind words in the first token (D11).
  - Each kind word also gets a "keyword as title" reading.
  - Sleep's defaults (a 23:00 start, 8 h, bare hours read pm first) are a `QuickKind::Sleep` arm in the core.
  - A plugin parser is asked whenever its keyword appears anywhere in the line (D55).
  - The panel's "Kind" switch only toggles between Event and Task block, and the backend doesn't check the type.
- **Problems:**
  - A title decides the type.
  - The core names a plugin's type (`core-sleep/night`).
  - A word anywhere in a title wakes a plugin.
  - Plugin types without a parser (Run, Climbing session, GD session) can't be made from quick-add at all.
  - A plugin-type item can't be converted.

## Settled decisions

### Syntax
- **Sigil `/`.** The other candidates are taken:
  - `#` reads as a tag and `@` as a place or person;
  - `+` is used by `+preset` and `+todos`.
  - No date or time token starts with `/` (`M/D` starts with a digit).
  - The global `/` shortcut only acts outside text fields and suppresses the keypress. So `/` focuses the line, and typing a second `/` starts a command (as in Slack and Notion).
- **First token only.**
  - A line whose first token starts with `/` is a command line. The command is that token, lower-cased with one trailing comma removed, like every token. `/Sleep` equals `/sleep`.
  - The rest of the line is the argument.
  - A `/name` later in the line is a title word. If it exactly names a command, the reading warns "Put /sleep first to use it".
- **Modifiers stay modifiers.** `+preset` and `+todos` work after any item command, exactly as now: `/block Work thu 1pm +todos`, `/run 6pm +commute`. On `/todo` they are words of the task text, with the task-line warning (the M5-11 rule).
- **Plain text** never runs a command and never asks a plugin. It reads as an event, with the bare-hour alternatives as today. The "keyword as title" alternative is gone, because there are no kind words.
- **Habit hint.** When a plain line's first word is the name of a non-event command ("sleep 11pm 7am"), a quiet hint says "/sleep makes a Sleep night".
  - The code says "/sleep makes it a Sleep" (and "/todo adds it as a todo"); the text above is the original wording.
  - It is not a warning and not a reading: Tab doesn't reach it, and Enter still adds the event.
  - The UI computes it from the command table.

### The first set of slash commands
- **What is a slash command and what is a palette command.**
  - A slash command makes something from the words you type; the rest of the line is its argument.
  - The palette (⌘K) finds things and runs actions that take no words, usually on the selection or the day in view.
  - Plugin commands (D55, D57) take no arguments in 0.2, so they stay in ⌘K. A plugin's parser is reached through its slash names.
- **Built-in commands** (reserved names):

| Command | Does |
| --- | --- |
| `/event` | An Event. It is the explicit default, and also the escape for a title that starts with `/`. |
| `/block`, `/task` | A `core/block` |
| `/todo` | A todo in the inbox, through the M5 task-line parser: `/todo Draft report due fri !high 45m` |

- **Reserved for later:** `go`, `log`, `note`, `help`. They are never given to a plugin; until they exist they are unknown commands.
  - Decided later (D118): `/go` and `/help` are not built, since ⌘K and a lone `/` do their work; typed, they show a hint ("⌘K goes to dates and places", "Type / to list the commands") and the CLI refuses them as reserved. `/note` waits for a request and `/log` for plugin commands that take text.
- **Item-type commands.** There is one per item type of a plugin that is on and not paused, named by the rule below (no WIT change).
- **Parser names.** Each parse keyword of such a plugin is another name for that plugin's first item type entry.
- **Today's table:**

| Name | Aliases | Target |
| --- | --- | --- |
| `/event` | | `core/event` |
| `/block` | `/task` | `core/block` |
| `/todo` | | todo line |
| `/sleep` | `/night`, `/core-sleep/night` | Sleep night |
| `/run` | `/running/run` | Run |
| `/climbing` | `/session`, `/climbing/session` | Climbing session |
| `/gd` | `/practice`, `/geometry-dash/practice` | GD session |
| `/sample` | `/sample/task` | Sample task and the sample parser |

The sample's `task` alias is dropped because `task` is reserved.

### Slash names for item types (convention, like D52/D56)
- **Primary name.** The first free one of these candidates:
  1. the first word of the label, as lower-case ASCII letters and digits;
  2. the local type id;
  3. the whole label with words joined by `-`;
  4. the full type id.

  A candidate is free when it is non-empty, not reserved, and not another type's candidate at the same step. When two types want the same word, neither gets it, so a built-in never loses a name to a plugin installed later.
- **Aliases** are the local id and the full type id, which is always unique. An alias shared by two entries is dropped for both.
- **Parse keywords** of a plugin with `parse` are further names of that plugin's entry. A keyword that is reserved, or that is another plugin's name, is dropped, and the plugin's log gets one line about it.
- **Parser asked by type name.** A plugin that has `parse` but no keywords is still asked when one of its types' names is used. `core-sleep` relies on this (below).
- **The table is pure.** `diurna_core::slash::table(types, keywords)` builds it, so a CLI can reuse it. The app rebuilds it on every plugin epoch change and keeps it in `PluginHost` beside the preset names, so plain lines stay lock-free (D38).

### Resolving a typed command (pure, `diurna_core::slash::resolve`)
- **Exact names only.** The token must equal a name or alias. Autocomplete helps the user type it.
- **Unknown names.** Anything else gets the warning "No command /slep; added as an event". The token stays in the title as typed, so nothing typed is silently lost (the M5-11 rule).

### Nights, and `/sleep` at your bedtime
- **`QuickType` replaces `QuickKind`.** `QuickType { type_id, label, default_minutes, night }` is data built by the app from the manifest, where `night` means the type's layer is background (D52's contract rule).
- **The core's generic rules:**
  - the title with no words is the label;
  - the default length is `default_minutes`;
  - a night defaults to a 23:00 start (`NIGHT_DEFAULT_START`, a generic core constant) and reads bare hours 1–12 pm first.
- **Removed from `diurna_core::quick`:** `TYPE_SLEEP`, `QuickKind::Sleep`, `keyword()`, `first_is_keyword` and `Variant::keyword_as_title`.
- **The user's bedtime.** `core-sleep` gains a `parse` hook with no keywords, so it is asked only for `/sleep` (and its aliases) through the type-name rule. When no time was typed (`core.planned` unset), it returns a reading at the user's bedtime setting. Its length is wake minus bedtime, or the plugin's target length, whichever the plugin already uses for its standing proposals. A higher score makes it the default reading. When a time was typed, it adds nothing and the core reading stands.
  - Built-ins are linked natively, so this is a native hook; no WIT change.
- **Filing stays.** `api/nights.rs` files `/sleep 2am` under the previous date, unchanged.

## Parser flow (`parse_readings`)

1. **No leading `/`:** the core's event readings. No plugin is asked and no lock is taken.
2. **`/todo`:** one reading carrying `todo: {text, due, priority, estimate_min}` from `diurna_core::tasks::parse_task_line`, with its warnings. It is pure and lock-free.
3. **A type entry:**
   - The core reads the rest as that type.
   - If the entry's plugin provides `parse`, it is asked:
     - `text` is the whole line as typed, so a 0.2 plugin that looks for its keyword with punctuation trimmed still finds it;
     - `core.words` leaves out the command token;
     - `core.planned` is set only when a time was typed.
   - The readings are merged by score (D55 unchanged) and nights are filed (D52).
   - Asking a parser takes the store lock for its settings, as today.
4. **An unknown name:** step 1 plus the warning.

- **Readings and Tab.** Tab and ↓ still cycle the readings of the chosen type: the bare-hour am/pm pair and the plugin's readings.
- **Choosing a type never adds readings.** It rewrites the text instead (below), so the text stays the single source of truth and `quickAdd.commit`'s rule ("trust readings only for the exact text") is untouched.
- **No plugin readings for plain text, not even as a Tab alternative.**
  - It would bring back "the title decides the type" ("run errands" would offer a Run).
  - It would call plugins on every keystroke while holding the store lock (D38).
  - The chip already reaches every type in one click, and the habit hint covers muscle memory.

## IPC

- **`QuickReadingDto` gains an optional `todo`.** When it is set, `type_id` is empty and `quick_add` calls `add_task_line(todo line, null, null)`. That step is "Add todo", and the answer carries the task id and the warnings.
- **New `slash_commands() -> SlashCommandDto[]`:** `{name, aliases, kind: "type"|"todo", type_id?, plugin?, label, description, color?}`.
  - Order: built-ins, then plugins in registration order.
  - Descriptions: a type says "New Sleep · Sleep"; `/todo` says "Add a todo: due fri !high 45m".
  - Lock-free, and refreshed when `plugins:update` reports a new epoch.
- **New `set_item_type(item_id, date, scope, type_id) -> TypeChangedDto`:** `{item_id, date, unlinked_todos, filed_date?}`.
- **No type change through edits.** `edit_occurrence` and `update_item` refuse a `type_id` that differs from the item's (`invalid`, "use set_item_type"). Proposal edits never send a type (D30).

## UI

- **Autocomplete** (`CommandLine.tsx`, `state/quickAdd.ts`).
  - While the caret is in a first token that starts with `/`, the listbox shows commands instead of readings, filtered by prefix on names and aliases. Filtering only helps typing; resolution is exact.
  - Each row shows `/sleep`, a colour dot, the description and the plugin.
  - Tab and Enter complete to `/sleep ` (with a space) and do not add. ↑ and ↓ move.
  - Escape closes the list; a second Escape clears, as now.
  - A lone `/` lists everything. After the space, the readings mode returns.
- **Type chip.**
  - It is the first part of the summary: `[● Sleep ▾] · Mon 12 · 11:30pm–7am (Tue)`. For a todo it is `[Todo]`.
  - A click, or Alt+↓ in the input (the combobox convention), opens `TypePicker`: every command that has a type, plus Todo, each with label and colour.
  - Choosing one replaces the first token with that command's primary name. Choosing Event removes the token. The line is then re-parsed.
- **Labels from the registry.** `kindLabel` gets labels from the plugin manifests, and `KIND_LABELS` goes (closing its TODO(M2)).
- **Empty-line hints:** `/ add` and `⌘K commands`, plus "Type / for commands" while focused.
- **Placeholder:** `gym tue 6pm 1h · /block essay 9-11am · /sleep 11:30pm 7am · /todo report due fri`.
- **Detail panel.**
  - The "Kind" segmented control becomes a "Type" chip, shown for every item including plugin types, using the same `TypePicker`.
  - It follows the panel's scope (This / This and later / All).
  - The toast says what happened: "Changed to Sleep · filed under Mon 12 · 2 todos back in the pool". ⌘Z undoes it.
- **Settings → Keyboard** lists "/ in the command line: commands and types" and "Alt+↓: type picker".

## Converting an existing item

- **Store** (`diurna-store`, CLI-ready). `Store::set_item_type(item_id, date, scope, &TypeChange { type_id, place: Option<(Date, Minutes)> }) -> Result<String>`.
  - It runs in one IMMEDIATE transaction as one undo step, "Change type".
  - The scope behaves as in `edit_occurrence`: This detaches the day, This and later splits the series, All edits the row. It returns the new id.
  - When the old type is `core/block` and the new one isn't, open todos linked to the affected occurrences are unlinked and go back to the pool. Done todos keep their link as history.
  - `place` moves a one-off, or the detached copy under This, to a new date and start.
- **App** (`api::set_item_type`).
  - **Checks.** The type must be registered and its plugin on and not paused (core always is). If the type is the item's current one, it returns at once with no step.
  - **Computes `place`:**
    - **To a night:** a one-off or This copy with no actual that day and a start in 0..720 is filed under the previous date, +1440 (`file_night`, D52).
    - **From a night:** a one-off with no actual and a start ≥ 1440 is unfiled to the next date, −1440.
    - **Series** are never placed: D62 allows a night series in the morning frame, and an evening-frame event series stays drawable.
  - **Notifies the host** about both types, so planners and rules recompute.
- **What stays:**
  - The old type's plugin fields stay stored under their plugin namespace (D23). They are hidden while the new type doesn't declare them and show again when the item is converted back.
  - Extensions that apply to `*` (overhead `steps`) or to the new type stay visible.
  - The `open` flag stays stored but does nothing (the fill reads only `core/block`). It comes back into effect when the item is converted back.
  - Actuals, notes and a running timer are kept as they are.
- **Allowed types:** any creatable type, meaning any type of a plugin that is on and not paused. This is the same list as the picker's.

## Contract notes

- **No WIT shape change; 0.1 is untouched.**
- **`parse-keywords` doc comment** (`wit/diurna-plugin.wit` and its copy in the architecture doc) now reads: "Lower case words; `parse` is called only when the quick-add line starts with `/<keyword>` or with the slash name of one of the plugin's item types." The new trigger only narrows "called only when", so it stays within 0.2.x; D61 is the precedent for a doc-only change. `text` is still the line as typed.
- **Slash names of item types** become a contract rule by convention, as D52 and D56 did. 0.3 may add an explicit `slash` field to `item-type`; list it in the version table.

## Migration

- **Stored items** are unchanged.
- **Presets.** There are no built-in presets. A user preset named "sleep", "task", "block" or "event" now applies to a plain line ("title equals a preset"), where the kind word used to win. That is the intended reading.
- **Prefills and examples:**
  - "Add work time" (`lib/todoFill.ts` and the demo) becomes `/block Work <day> +todos `.
  - The placeholder and the README quick-syntax line change.
  - Update these sections of `docs/plugin-architecture.md`: quick-add, Parsers (D55), and "background layer is a night".
- **Superseded:** D11's kind words and keyword-as-title reading, and D55's "keyword anywhere" trigger. Record the deviation from the prototype in `DESIGN-NOTES.md`.
- **Tests that type `sleep …`, `block …`, `task …` or `sample …`** move to the slash form: `quick/tests.rs`, `api_tools.rs`, `api_parsers.rs`, `api_nights.rs`, the demo tests, `App.quickAdd.test.tsx` and the shot scenarios.

## Risks

1. **Muscle memory.** "sleep 11pm 7am" quietly makes an Event. The chip saying Event, the habit hint and the `Sleep · Event` summary make this visible before Enter.
2. **Name stability.** If a new plugin wants the same first word as an existing type, neither gets it. The losing type keeps its other names, and the full type id always works. Autocomplete shows the current names.
3. **External 0.2 parsers** that relied on their keyword appearing anywhere now need the slash. Only `sample` is in the repo.
4. **Converting changes plugin coverage.** Converting a planner's item (a Run, a night) makes that plugin propose again for that day. This is expected and documented.
5. **The demo twin can drift** from the Rust resolver. A shared `crates/diurna-core/tests/slash_cases.json` (like `task_line_cases.json`) pins both.

## Tests

- **Core:**
  - `slash_table_names_types_by_label_word_then_local_id`
  - `slash_table_reserved_names_beat_plugins`
  - `slash_table_drops_contested_words_for_both`
  - `slash_resolve_exact_only_and_unknown_warns`
  - `slash_cases_json_matches` (shared with the demo)
  - `quick_plain_text_is_always_an_event`
  - `quick_night_type_defaults_and_pm_first_hours`
  - `quick_type_defaults_come_from_quick_type`
  - `quick_later_slash_token_stays_in_title_with_warning`
- **Sleep plugin:** `sleep_parse_uses_bedtime_when_no_time_typed`, `sleep_parse_adds_nothing_when_time_typed`.
- **App:**
  - `api_tools_slash_sleep_reads_and_files_a_night`
  - `api_tools_slash_sleep_without_time_starts_at_bedtime`
  - `api_tools_plain_sleep_line_is_an_event`
  - `api_tools_slash_todo_adds_a_task_line`
  - `api_tools_unknown_slash_adds_event_with_warning`
  - `api_tools_plus_todos_after_slash_block`
  - `api_parsers_parser_runs_only_with_its_slash`
  - `api_parsers_text_keeps_the_slash_and_words_drop_it`
  - `api_parsers_type_only_plugin_with_parse_is_asked`
  - `api_slash_commands_follow_plugin_switch_off`
  - `api_items_set_item_type_validates_type_and_plugin`
  - `api_items_edit_occurrence_refuses_type_change`
  - `api_nights_set_item_type_files_and_unfiles`
- **Store:**
  - `store_set_item_type_scopes`
  - `store_set_item_type_unlinks_open_todos_keeps_done`
  - `store_set_item_type_keeps_fields_actuals_timer`
  - `store_set_item_type_is_one_undo_step`
- **vitest:**
  - **Command list:** opens on `/` and completes without adding; the global `/` shortcut focuses the line, while `/` typed in the field opens the list.
  - **Type chip:** clicking it or Alt+↓ rewrites the token.
  - **Hints and prefills:** the habit hint; the Add work time prefill.
  - **Panel Type picker:** scope and toast.
  - **Demo parity.**
