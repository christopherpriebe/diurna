# M4-04c design: Geometry Dash level collection

Settled before implementation from a design review (record it as D56). Where this file and the PLAN entry differ, this file wins.

## Why a plain value `upgrade` can't do it

- **The value upgrade never runs.** `FieldKind::holds` compares only the variant tag. Changing `runs.level` from text to `ref` leaves every stored value a `rows` value, so the value `upgrade` never runs for it. Old rows would then be refused by the editor.
- **No context.** `upgrade` sees no context, so it can't apply D51's "a name with exactly one ID in the history is that level".
- **Commands take no arguments.** An "Add level with name and ID" command isn't possible.
- **No palette yet.** There is no command palette until M4-05, so a user-run migration can't be run yet.
- **The marker blocks a re-run.** `upgraded:geometry-dash` = 0.1.0 already exists. Without a version bump, no registration-time step will run.
- **The hook enum is frozen.** It is a 0.2.0 type, so a new interface can't be declared.

## Contract rule (no WIT type change; follows the D52 precedent; 0.3 may make it a hook)

- **The `upgrade` command.** A plugin command with id `upgrade` and target `none` is the plugin's migration step. `Info::validate` checks the target. The SDK exports an `UPGRADE_COMMAND` constant.
- **When it runs.** At registration (start, install, replace), once per plugin version, the app:
  1. runs the `upgrade` command, then the value `upgrade` hook if declared;
  2. records `upgraded:<plugin>` only when both finish.
- **The command loop.** Each round:
  1. builds the context;
  2. calls `prepare`. An `Err`, or an empty edit list, ends the loop;
  3. validates exactly as `run_command` does (`validate::prepared` plus the app's per-edit checks). Factor that planning out of `run_command`, so it runs without a token or the preview cache;
  4. makes the pre-upgrade backup before the first write;
  5. applies the edits in one transaction with **no undo step** (new `Store::apply_edits_unlogged`, like `replace_values`);
  6. announces the changes and repeats.
- **Stopping.** The loop stops at 50 rounds, or after a round that changes nothing (logged). A failure is logged, the marker stays unset, and the next registration retries.
- **Context.** The plugin's plan context, except that the history ranges for its own item types reach back to the earliest stored item of those types. This is a small change in `ContextBuilder`. It makes "no run lost" true whatever the 90-day request says.

## Geometry Dash shapes

- **Collection `geometry-dash/levels` ("Levels").**
  - `title: "name"`, `unique: ["level_id"]`, `max_entries: 5000`. The snapshot is then always complete.
  - Fields:
    - `name`: text, the title.
    - `level_id`: number, min 1, max 1e12, step 1, optional, help "The ID shown in the game".
    - `notes`: text, multiline, optional.
- **`runs`** (rows, actual phase, max 200): `level` is `ref(geometry-dash/levels)`, required, same key; then `start`, `end` and `played` as before. The `level_id` column is dropped; the ID lives on the entry. The `validate` rules are kept.
- **Other refs.** The plan field `level` and the setting `current_level` become refs to the collection. `current_level` has no declared default.
- **Entry keys.** Keys the plugin makes are `id:<digits>`, or `name:<runs::key(name)>` for a level known only by its name. UI-made keys stay uuids, so code treats every key as opaque. The key format only makes the migration idempotent.
- **The `upgrade` command ("Link runs to your level list").** Each `prepare`:
  1. builds a global `Levels` map over all practice items, from rows with IDs, 0.1 text via `parse_runs`, and existing entries;
  2. `put-entry` for each missing level, first and with an explicit key. It reuses an existing entry with the same `level_id`, or, for a name-only level, an ID-less entry with the same name key;
  3. `set-field runs` for each session whose rows hold text `level` cells, or whose value is 0.1 text. These become rows with a ref `level` plus the original start, end and played cells; unknown cells are kept;
  4. `set-field` for the plan `level`, and `set-setting current_level`, when the value is text and resolves without ambiguity;
  5. caps the round at 200 edits; the next round continues;
  6. returns `Err("Nothing to link")` when done.
- **What stays as it is.** 0.1 text with an unreadable entry stays text (D51). A `current_level` naming several levels stays text ("Old format").
- **Hooks and version.** Drop `Hook::Upgrade` from GD. **GD gets its own `version`**, e.g. 0.2.0, not the workspace version.
- **Command "Make this the current level".** Target item; sets `current_level` to the session's last level. It replaces the impossible "Add level"; record the deviation. Levels are added in the collection editor or inline from the picker.

## Identity

- **After migration.** Identity is the entry key; the level ID is an attribute of the entry. Stats group by key. Labels use the entry title, plus ` #<level_id>` when two levels in a stat share a name. A dangling ref reads "Missing level" (D54).
- **Legacy values** (text cells, 0.1 text, text settings) are resolved by one function, today's `Levels::key`, over the whole history:
  - an ID wins;
  - a name with exactly one ID is that level;
  - an all-digit name that never appears with an ID is that ID;
  - a name with several IDs stays separate.
- **Delete `Levels::reference`.** The digits rule then survives only for migrating legacy values.

## Row editor and generic UI (no host change)

- **Row layout:** `Level ▾ | From % | To % | Played | ×`. The editor is narrower than today.
- **RefPicker "Add “<query>”".** When nothing matches, it opens the existing `EntryForm` inline with the title prefilled (Level ID optional). It saves through `put_collection_entry` and picks the new entry. That takes two undo steps.
- **Same-name titles.** The picker and the cell show the collection's `unique` field values as a secondary label (`#10565740`) when titles collide.
- **"Add row".** It copies the row above's `ref` cells as defaults, not as edits.

## Also in this task

Drop the range phrase from stat labels that sit under a range heading ("Sleep, avg, this month" under THIS MONTH). Users of `View::phrase`: core-sleep, GD, climbing, running.

## Risks to document in D56

- **Contract convention.** A reserved command id becomes part of the contract.
- **Undo past the migration.** Undoing past it restores text rows. The plugin keeps reading legacy forms, and the user can re-run the command from the M4-05 palette.
- **Spellings collapse.** Several spellings of one ID collapse into the latest name; the backup keeps the old ones.
- **History boundary.** The migration uses all history, while stats use 90 days.
- **Recurring series.** Series values on recurring series are written as per-occurrence overrides.
- **Loop limits.** The caps and the progress guard limit how much the loop does.

## Tests

- **Plugin:**
  - `gd_manifest_levels_collection_and_ref_columns`
  - `gd_upgrade_rows_to_level_refs`: no run lost (runs, played and sessions per level equal); IDs on entries; a name-only row joins its single-ID level; ambiguous names stay separate; digit names; latest name wins.
  - `gd_upgrade_text_runs_to_refs`, which also keeps unreadable text.
  - `gd_upgrade_current_level_and_plan_level_to_ref`, which also keeps an ambiguous value.
  - `gd_upgrade_command_idempotent`
  - `gd_upgrade_command_caps_200_entries_first`
  - `gd_upgrade_command_reuses_existing_entries`, with a uuid key.
  - `gd_stats_by_level_ref`: duplicate names get `#id`; a missing entry; legacy rows mixed in.
  - `gd_stats_unchanged_after_upgrade`
  - `gd_planner_proposes_level_ref`
  - `gd_set_current_level_command`
- **Store, host and app:**
  - `store_apply_edits_unlogged_no_undo_step`
  - `upgrade_command_runs_before_value_upgrade`
  - `upgrade_command_loops_until_refused`
  - `upgrade_command_stops_without_progress`
  - `upgrade_command_failure_leaves_marker_unset`
  - `upgrade_command_once_per_version`
  - `upgrade_command_context_reaches_oldest_item`, with an item 400 days old.
  - `upgrade_command_edits_checked_like_run_command`
  - `upgrade_backup_before_command_writes`
  - `info_validate_upgrade_command_target_none`
- **End to end:** `gd_m4_03e_database_upgrades_to_level_refs`. Start from an M4-03e-format database with:
  - text-level rows, a 0.1 text value and a text `current_level`;
  - a session older than 90 days;
  - marker 0.1.0.

  Check that all sessions are linked, the entries exist, stats are identical, the backup exists, the marker is the new version, and there is no undo step.
- **UI (vitest):**
  - RefPicker add-from-query;
  - same-name disambiguation;
  - "Add row" carry-over;
  - demo parity: replace the demo's `target`, `focus_level` and `difficulty` with the real shape.
