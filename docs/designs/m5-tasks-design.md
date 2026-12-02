# M5 design: task management, filling declared work space

Settled with the user before implementation (D59). Where this file and the PLAN entries differ, this file wins.

User choices (2026-10-19):
- Todos without an estimate are never placed.
- Order: due date first, then priority, then creation.
- The user declares work space; Diurna fills it. Diurna doesn't make a new ghost block per task.
- Diurna never places part of a todo. Long todos get a warning to split them, and todos nest to any depth so they can be split until every piece is small enough.
- Suggestions are live and become links only when accepted.
- Events inside a block don't reduce its capacity, for now.

## What exists, and what is missing

- **Already there:**
  - Todos link to one occurrence of an item (`todos.block_id`, `block_date`), and the UI offers it for `core/block`.
  - Recurring blocks link per occurrence.
  - Scoped edits, detach and restore move links (`scoped.rs` `retarget_todos`); skipping an occurrence or deleting an item unlinks its todos.
  - The panel's "Todos for this block" has add, done, Remove, Edit, Delete and "Move from inbox…".
  - The sidebar has Carried over (with a manual "Move to inbox"), Inbox and Scheduled.
  - Quick-add `block`/`task` makes `core/block` items, with repeats.
  - The "Task blocks" stat.
- **Missing, and what M5 adds:**

| Gap | M5 |
| --- | --- |
| A block can't be declared open work space | `core/block` plan flag `open` ("Open for todos"), series-level or per day (D23) |
| No capacity | Todo `estimate_min`; free time = remaining length − linked remaining estimates |
| Nothing fills blocks | The live fill: tentative assignments, accepted one by one or all at once |
| Todos can't be broken down | Nested todos of any depth (technical cap 32), with due date, priority and estimate on every level |
| Nothing nudges toward smaller todos | A "Too long" warning over a threshold (default 1h 30m) with "Split…" |
| Carried-over todos are stuck | They go back in the pool and the fill offers them a new block |
| No deadline awareness | `due` and `priority`, inherited down the tree; a not-fit notice with "Add work time" |
| A block on the grid doesn't show its todos | Done/total and free time on the box and in the panel; a week stat |
| No data for better estimates later | `done_at` (Future: estimation helper) |

- **Never:** placing part of a todo. A todo is placed whole or not at all.
- **Not in M5:**
  - drag-to-create blocks (D53 has the pieces);
  - time slots inside a block;
  - the estimation helper (Future).

## Core or plugin

- **The fill is core.** Todos and their links are core (D58). The 0.2 contract can't express it:
  - no edit kind links a todo to an occurrence;
  - todos aren't in plugin contexts;
  - proposals only create items;
  - plugins can't draw rows in a block's section.

  A plugin version needs 0.3: a link edit, a `core/tasks` system collection, and block section slots.
- **The policy is a pure function** (`diurna_core::tasks::fill`), so a 0.3 `core` planner or the CLI can call it unchanged.
- **`open` is an ordinary plan field of `core/block`** (the `core` plugin). The per-day override and undo come from D23 and D31.

## Settled decisions

- **Words.** Code keeps `todo`; the UI keeps "todo", "Inbox", "Carried over" and "Scheduled". Quick-add `task` still means a task block (D11).
- **Trees.**
  - Any todo may have children (an adjacency list, `parent_id`).
  - Depth is unlimited by intent, with a technical cap of 32 levels. SQLite triggers can't use `WITH RECURSIVE`, so the trigger's cycle guard walks a fixed 32 steps up the tree, and the store keeps depth within the cap so that walk is always enough.
  - Every node may have a due date, a priority and an estimate. Siblings are in creation order.
  - `set_todo_parent` moves a node with its subtree. It refuses a move that would make a cycle or go deeper than 32 levels.
- **Effective values** are computed in the store, so the UI and a CLI agree.
  - Effective due is the earliest of the node's own due date and its ancestors'.
  - Effective priority is the node's own if set, otherwise inherited. `NULL` means inherit; a root with `NULL` is normal.
- **A parent's estimate.**
  - The stored value stays as the original guess.
  - Its *parts* are the sum of the estimates of the open leaves below it. The row shows "Guess 3h · Parts 3h 45m".
  - When the parts reach 1.25 × the guess, a neutral note says "Splitting found 25% more work than your guess".
  - When some leaves have no estimate, the row says "n parts have no estimate".
- **Completion.**
  - Completing a node completes its open descendants, all with the same `done_at`.
  - Reopening a node reopens its done ancestors and clears their `done_at`, so a done node never has open descendants.
  - Completing the last open child doesn't complete the parent.
  - Each of these is one undo step.
- **Delete** removes the whole subtree (cascade), in one step.
- **Links.**
  - A node with open children can't be newly linked (`HasOpenChildren`). Existing links stay.
  - A linked node *covers* its subtree: descendants go with that block and aren't filled. A descendant's own link wins for itself.
- **The pool.** Open leaves (no open children) that aren't covered by a link to an occurrence today or later. That means unlinked todos plus carried-over ones.
- **What the fill places.** Pool leaves that have an estimate; todos without one are never placed. Always whole.
- **Order.** By effective due ascending (overdue counts as today, none comes last), then effective priority (high, normal, low), then creation order.
- **Targets.** Open `core/block` occurrences from today to 14 days ahead (`FILL_HORIZON_DAYS`) that haven't ended.
  - Remaining length is the planned span, or for a block in progress, the span from `now` to its end.
  - Capacity is remaining length minus the *remaining estimate* of the open nodes linked to that occurrence. A linked leaf counts its own estimate. A linked parent counts the parts it covers if any have estimates, otherwise its guess.
  - Events inside a block are ignored.
- **Live and tentative.**
  - The plan is recomputed on every read. Nothing is linked until the user accepts: ✓ for one, or "Plan all" as one undo step.
  - The fill never moves an accepted link.
  - × ("Not in this block") records a row in `todo_fill_skips`, and the next plan moves on.
- **Late work.** Pass 1 places todos only in blocks on or before their effective due date. Pass 2 puts what is left that has a due date into the first block after it, marked late.
- **Not placed.** The reasons are:
  - `too_big`: larger than every target's full remaining length (also shown as a warning chip);
  - `no_space_before_due`;
  - `no_space`.

  The sidebar notice offers "Add work time", which prefills quick-add with `block Work <due weekday, or tomorrow> +todos `.
- **Too long.**
  - An open leaf whose estimate exceeds the setting **Split todos longer than** gets the warning chip "Too long — split into subtasks" and a **Split…** button. The default is 90 minutes; the range is 15 minutes to 8 hours, or Off.
  - Split… opens the editor for a new first child, which is created on save.
  - The fill still places such a leaf when it fits. The estimate is the user's, and refusing would leave the hardest work unscheduled. The warning stays until the leaf is split or its estimate lowered.
  - Parents never show it; their parts are what get judged.

### Why 90 minutes

- **Focus sessions.**
  - Kleitman's basic rest-activity cycle (about 90 minutes) is the usual source of the "90-minute work block". The evidence for it while awake is mixed, so treat it as a convention, not a law.
  - Ericsson, Krampe and Tesch-Römer (1993) found that experts practise deliberately in sessions of about an hour with breaks, and only a few hours a day.
  - Together these put one unit of concentrated work at about 60–90 minutes.
- **Underestimation grows with size.**
  - The planning fallacy (Buehler, Griffin and Ross, 1994): people underestimate how long tasks take.
  - Kruger and Evans (2004): *unpacking* a task into its parts raises estimates and cuts the underestimate.
  - So splitting helps wherever the line is, and a line at one focus session catches the tasks where the error is largest.
- **Practice rules.**
  - The project-management 8/80 rule (work packages between 8 and 80 hours) says the same at a larger scale: break work down until each piece fits one unit of effort.
  - GTD's "next action" says it without a number.
  - Scaled to a day, the unit is one session.
- **Fit with the calendar.** `core/block` defaults to 90 minutes, so a leaf under the threshold fits a default block.
- **Why not 25 minutes (Pomodoro).** That would flag most ordinary todos and turn a nudge into noise, which is why the threshold is a setting.

## Data model: migration 7

> **Superseded by D63:** migration 8 replaced the 32-ancestor cycle-guard triggers below with flat mutual-parent triggers, because macOS's system SQLite could not parse the deep ones. The store enforces longer cycles and the depth cap.

Migration 7 is the frozen file `0007_tasks.sql`, written by the undo generator.

```sql
ALTER TABLE todos ADD COLUMN due TEXT CHECK (due IS NULL OR due GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]');
-- NULL inherits (normal at the root); 0 low, 1 normal, 2 high
ALTER TABLE todos ADD COLUMN priority INTEGER CHECK (priority IS NULL OR priority IN (0, 1, 2));
ALTER TABLE todos ADD COLUMN estimate_min INTEGER CHECK (estimate_min IS NULL OR estimate_min BETWEEN 1 AND 1440);
-- Epoch ms when it was completed; NULL when open (and for todos completed before M5).
ALTER TABLE todos ADD COLUMN done_at INTEGER CHECK ((done = 0) = (done_at IS NULL) OR (done = 1 AND done_at IS NULL));
ALTER TABLE todos ADD COLUMN parent_id TEXT REFERENCES todos(id) ON DELETE CASCADE CHECK (parent_id IS NULL OR parent_id <> id);
CREATE INDEX todos_parent ON todos(parent_id);
-- Acyclic: walk 32 ancestors up from the new parent (generated, nested scalar subqueries;
-- triggers can't use WITH). RAISE if NEW.id is among them, and on INSERT also if the
-- 32nd ancestor exists (the depth cap). The store checks subtree height on moves.
CREATE TRIGGER todos_acyclic_insert BEFORE INSERT ON todos WHEN NEW.parent_id IS NOT NULL ...;
CREATE TRIGGER todos_acyclic_update BEFORE UPDATE OF parent_id ON todos WHEN NEW.parent_id IS NOT NULL ...;
CREATE TABLE todo_fill_skips (
    todo_id TEXT NOT NULL REFERENCES todos(id) ON DELETE CASCADE,
    item_id TEXT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    date    TEXT NOT NULL CHECK (date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    PRIMARY KEY (todo_id, item_id, date)
) WITHOUT ROWID;
DROP TRIGGER undo_todos_insert; DROP TRIGGER undo_todos_delete; DROP TRIGGER undo_todos_update;
-- regenerated undo_todos_* (11 columns) and new undo_todo_fill_skips_*
```

- **Generator.** It gains `TODOS_V7`, `FILL_SKIPS`, `ancestor_walk_sql(32)` and `tasks_migration_sql()`. A test checks that the frozen file equals its output.
- **Undo replay.**
  - Each inverse statement restores an earlier acyclic state, so the walk passes.
  - Children replayed before their parent pass too, because the missing parent ends the walk and foreign keys are deferred (D10).
- **Existing rows** become root todos with no due date, inherited (normal) priority, no estimate and no `done_at`.
- **Unchanged triggers:** the search triggers, `todos_assign_position` and `todos_unattach_deleted_block`.

## Store API (`crates/diurna-store/src/todos.rs`, new `fill.rs`; every rule lives here, CLI-ready)

The store has no clock: callers pass `now_ms` and `today`.

- **Types.**
  - `Priority { Low, Normal, High }` with `FromStr` and `Display`.
  - `TaskFields { text, due, priority: Option<Priority>, estimate_min }`.
  - `NewTask { fields, parent_id, link }`.
  - `Todo` gains `parent_id`, `due`, `priority`, `estimate_min` and `done_at`.
  - `TodoNode { todo, children, effective_due, effective_priority, parts_min: Option<u32>, unestimated_parts: u32, covered_by: Option<TodoLink> }`.
- **Writes.** Each is one undo step.
  - `add_task(&NewTask)`, labelled "Add todo".
  - `update_task(id, &TaskFields)`, labelled "Edit todo".
  - `set_todo_parent(id, Option<parent>)`, labelled "Move todo". It returns `TodoCycle` or `TodoTooDeep` when it refuses.
  - `set_todo_done(id, done, now_ms)` and `toggle_todo(id, now_ms)` cascade down on completion and up on reopening.
  - `link_todo` refuses a node with open children (`HasOpenChildren`).
  - `delete_todo` cascades.
  - `clear_done_todos` deletes done root trees. Done nodes under open roots stay.
  - The old `add_todo`, `add_todo_to_block` and `set_todo_text` stay as wrappers.
- **Reads.** All todos are read in one query and the trees are built in Rust.
  - `todo_tree(id)`.
  - `todo_groups(today)` gives one entry per root tree:
    - Carried over, if any open node in it is linked to a past day and not covered by a later link;
    - otherwise Inbox, if any open leaf is in the pool;
    - otherwise Scheduled, ordered by the tree's earliest link.

    Pool trees come in fill order.
  - `tasks(TaskFilter::{All, Open, Unscheduled { today }, Leaves})`.
- **Fill.**
  - `fill_plan(today, now) -> FillPlan { assignments: [Assignment { todo_id, item_id, date, minutes, late }], unplaced: [(todo_id, Reason)], blocks: [BlockLoad] }`. It writes nothing.
  - `apply_fill(today, now, &[Assignment]) -> Applied { linked, skipped }`. It rechecks the assignments against the current plan and applies them as one step, labelled "Plan todos into blocks".
  - `skip_fill(todo_id, item_id, date)`.
  - `block_loads(from, to, now)`.
- **Search.** A todo hit carries `path` (the ancestors' texts) and the nearest link, its own or the covering one.

## Fill algorithm (`diurna_core::tasks::fill`, pure)

Inputs:
- `units: [Unit { id, estimate_min, due (effective), priority (effective), position }]`;
- `targets: [Target { item_id, date, start, remaining_min, capacity_min }]`, in date and start order;
- `skips`;
- `today`.

Steps:
1. **Order the units** by effective due (overdue counts as today, none as the end of time), then priority descending, then position.
2. **Pass 1.** Place each unit in the first target where:
   - (unit, target) is not skipped;
   - `target.date <= due`;
   - `capacity_min >= estimate`.

   Then lower that target's capacity by the estimate.
3. **Pass 2.** Place each unit that is left and has a due date in the first target after its due date that has enough capacity, with `late = true`.
4. **Unplaced.** The reason is `too_big` if the estimate exceeds every target's `remaining_min`. Otherwise it is `no_space_before_due` when the due date is within the horizon, and `no_space` when it isn't.
5. **Result.** Deterministic, and nothing is ever split.

`diurna_core::tasks::too_long(estimate, threshold) -> bool` is the shared threshold rule.

## Tauri commands and DTOs

- **New commands:**
  - `add_task(fields, parent_id, link)`
  - `update_task(id, fields)`
  - `set_todo_parent(id, parent_id)`
  - `add_task_line(text, link)`
  - `fill_plan()`
  - `apply_fill(assignments)`
  - `skip_fill(todo_id, item_id, date)`
  - `block_loads(from, to)`
  - `todo_settings()` and `set_todo_split_threshold(minutes | null)`. The threshold is stored in `app_settings` under the key `todo_split_threshold`, with no undo (D33). Null means Off; absent means 90.
- **The clock.** The app layer passes the clock's `now_ms` to the done writes; the IPC arguments are unchanged.
- **DTO changes.**
  - `TodoDto` gains `parent_id`, `due`, `priority` (`"low"|"normal"|"high"|null`), `estimate_min` and `done_at`.
  - In trees it also has `children`, `effective_due`, `effective_priority`, `parts_min`, `unestimated_parts` and `covered_by`.
  - The todo search hit gains `path`.
- **Quick-add `+todos`.** On a block it sets `open` in the same step. The `core-overhead` validator refuses a preset named `todos`.
- **Contract and demo.** The fixture, the TS client and `demo/demoApi.ts` follow. The demo fill is a TS twin checked against a shared `fill_cases.json`.

## `core` manifest

`core/block` gains the plan field `open` (flag, "Open for todos"). No hooks are added and there is no version bump.

## UI changes per component

- **`TodoTree`** (new; used by the sidebar and `BlockTodos`).
  - Rows indent per level up to 6 levels. Deeper rows stop indenting and show a small depth number.
  - Disclosure ▸/▾ with `aria-expanded`, as `role="tree"`.
  - Keys: ←/→ collapse and expand; Alt+→ indents under the previous sibling; Alt+← outdents to the parent's level (`set_todo_parent`).
  - "+ subtask" per row.
  - Collapse state is kept per surface (sidebar, panel) in `localStorage` and pruned of unknown ids on load. The default is expanded.
- **`TodoRow`.**
  - Chips:
    - the effective due date ("Thu", "(from Write report)" when inherited; danger tone when overdue or late);
    - priority (muted when inherited);
    - the estimate;
    - on parents, "Guess 3h · Parts 3h 45m", plus the 25% note and "n parts have no estimate";
    - children done/total;
    - "No estimate — won't be planned" on pool leaves.
  - **Too long:** a warning chip "Too long — split into subtasks" with **Split…**.
  - **Too big:** a warning chip "Bigger than every open block".
- **`TaskEditor`.**
  - Fields: text, due, priority (Segmented, with "Inherit" on child nodes) and estimate.
  - It saves with one `update_task`; Escape cancels.
  - A "new child" mode serves Split… and "+ subtask".
- **`TodoSections`.**
  - Pool trees show their tentative block on the leaf: "→ Deep work, Tue 9am" with ✓ and ×, or a late or not-placed note.
  - "Plan all (n)" on Inbox, with a toast and ⌘Z.
  - The not-fit notice with "Add work time".
  - Empty hint: "Give a todo an estimate and turn on Open for todos in a block."
- **`BlockTodos`.**
  - Header: "2 of 5 done · 45m free".
  - The switch "Fill this block with todos" (series-level `open`).
  - The linked nodes as trees. A filled leaf shows its path as a muted breadcrumb ("Write report › Draft").
  - Dashed "Proposed" rows with ✓ and ×.
  - "Move from inbox…" lists the linkable pool nodes (no open children) in fill order, with their path and estimate.
- **Settings → General, "Todos":** "Split todos longer than", with a minutes duration control and Off.
- **Grid box:** the second line adds `2/5` and, on open blocks with tentative rows, `+2` (from `block_loads`).
- **`WeekStats`:** "Todos in blocks 4 / 9".
- **Search:** hits show the path. Opening one expands its ancestors and focuses the row, or opens the nearest block.
- **State.**
  - `state/todos.ts`: `update`, `addChild`, `move`, `addLine`, `fill`, `applyFill`, `skip`, `threshold`.
  - `state/blockLoads.ts` (new).
  - Panel writes go through the detail queue.
- **Shots** are regenerated with an open recurring "Deep work" block, a three-level tree, a "Too long" chip, tentative rows and the not-fit notice.

## Undo and search

- **One undo step each:**
  - every write;
  - completing (down) or reopening (up);
  - a move;
  - a cascade delete;
  - `apply_fill` and `skip_fill`;
  - a quick-add with `+todos`.
- **Not undo steps:**
  - the threshold setting (D33);
  - tentative rows, which are never stored.
- **Undo triggers** are regenerated for `todos` and generated for `todo_fill_skips`.
- **Search.** Nodes at any depth are indexed by the existing trigger, and hits carry their path.

## CLI readiness (the CLI is a later milestone)

- **Store calls.** The CLI's commands map onto store calls:
  - `task add [--parent]` → `add_task`;
  - `task move` → `set_todo_parent`;
  - `task list [--tree]` → `tasks(filter)`;
  - `task done` → `set_todo_done`;
  - `task plan [--apply]` → `fill_plan` and `apply_fill`.

  `update_task` is there for editing.
- **Shared rules.** `diurna_core::tasks::{parse_task_line, parse_due, too_long}` and `Priority: FromStr`.
- **The threshold** lives in `app_settings`, so a CLI reads the same value.
- **No plugin host involved.** The app's outside-write detection only reloads the todo lists, the plan and the block loads.

## Risks

- **Deep trees in a 248 px sidebar.** Indentation stops after 6 levels, and collapse keeps trees short.
- **The 32-level cap** is a technical limit, not a design choice. The trigger only prevents cycles while the store keeps depth ≤ 32, and a test pins that.
- **Advice, not truth.** Capacity ignores events inside a block, and estimates are guesses. The parts sum and `done_at` are there to improve this later.
- **"Clear" deletes done trees**, including the history the estimation helper would use. Revisit this with that helper (archive instead of delete).
- **"This and later"** can't change `open` (D31).
- **`+todos`** takes the preset name `todos`.
- **Migration 7** runs on a database in daily use. It only adds columns and one table, and a test checks the frozen file.

## Tests

- **Store:**
  - `migrate_6_to_7_keeps_todos_as_root_todos`
  - `undo_tasks_migration_file_is_frozen_generator_output`
  - `todos_task_fields_round_trip`
  - `todos_task_fields_rejected_out_of_range`
  - `todos_update_task_is_one_undo_step`
  - `todos_tree_any_depth_up_to_cap`
  - `todos_move_refuses_cycle_and_too_deep`
  - `todos_trigger_refuses_cycle_without_store`
  - `todos_complete_cascades_down_reopen_cascades_up`
  - `todos_done_at_set_and_cleared`
  - `todos_delete_subtree_and_undo_restores`
  - `todos_effective_due_and_priority`
  - `todos_parts_sum_and_unestimated`
  - `todos_link_refuses_node_with_open_children`
  - `todos_link_covers_subtree`
  - `todos_groups_place_trees`
  - `todos_tasks_filter_unscheduled_and_leaves`
  - `search_hit_carries_path_and_nearest_link`
  - `fill_plan_targets_open_blocks_per_day`
  - `fill_plan_units_are_uncovered_estimated_leaves`
  - `fill_plan_capacity_counts_remaining_estimates`
  - `fill_plan_in_progress_block_uses_now`
  - `fill_plan_offers_carried_leaves`
  - `fill_plan_series_override_closes_one_day`
  - `apply_fill_links_in_one_step_and_skips_stale`
  - `skip_fill_moves_todo_on_and_undo_restores`
  - `block_loads_counts_done_and_free`
- **Core:**
  - `tasks_fill_orders_by_due_priority_position`
  - `tasks_fill_respects_capacity_and_never_splits`
  - `tasks_fill_on_time_before_late`
  - `tasks_fill_overdue_first`
  - `tasks_fill_skips`
  - `tasks_fill_unplaced_reasons`
  - `tasks_fill_is_deterministic`
  - `tasks_fill_cases_json`
  - `tasks_too_long_threshold`
  - `task_line_due_words`
  - `task_line_priority_and_estimate`
  - `task_line_keeps_unknown_words_in_text`
- **Built-in:**
  - `core_block_declares_open_flag`
  - `overhead_validator_refuses_todos_preset`
- **App:**
  - `api_todo_add_task_with_fields_and_parent`
  - `api_todo_update_task_replaces_fields`
  - `api_todo_move_and_cycle_refused`
  - `api_todo_done_uses_clock_for_done_at`
  - `api_todo_split_threshold_setting`
  - `api_fill_plan_and_apply_one_undo_step`
  - `api_fill_skip_offers_next_block`
  - `api_fill_after_skip_day_reoffers`
  - `api_block_loads_range`
  - `api_tools_quick_add_plus_todos_opens_block`
  - `api_todo_add_task_line`
  - the IPC contract entries
- **UI (vitest):**
  - **Trees:** indentation and the depth number after 6 levels; collapse remembered per surface; ←/→ and Alt+←/→.
  - **Chips:** chips including inherited due date and priority; parts versus guess and the 25% note; the "Too long" chip and Split… opening a child editor; the too-big chip.
  - **Editing:** the editor saves once, and "Inherit" priority.
  - **Fill:** tentative ✓ and × in the sidebar and the panel; "Plan all" is one call; the notice prefills quick-add; the fill switch writes series-level.
  - **Block load:** the box shows `2/5` and `+2`; the week stat.
  - **Settings:** the threshold setting with Off.
  - **Demo and quick-add:** the demo fill matches `fill_cases.json`; the `+todos` summary.
