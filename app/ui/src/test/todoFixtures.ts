/**
 * Builders for todo wire types in tests, so a test spells out only the fields
 * it cares about and does not break when a field is added.
 */
import type { BlockLoad, FillPlan, Item, Todo, TodoGroups } from "../lib/api";
import { todoForest } from "../demo/todoTree";
import { type KeyedNode, type Moment, keyNode } from "../lib/todos";

/** Today in the todo tests: a Wednesday, in the week of Oct 12 to 18. */
export const TODAY = "2026-10-14";

/** The start of {@link TODAY}: no block of the day has ended yet. */
export const MIDNIGHT: Moment = { today: TODAY, now: 0 };

/** A todo for tests: open, unlinked, a root, with no due date, priority or estimate unless `extra` says otherwise. */
export function makeTodo(id: string, extra: Partial<Todo> = {}): Todo {
  return {
    id,
    text: id,
    done: false,
    link: null,
    parent_id: null,
    due: null,
    priority: null,
    estimate_min: null,
    done_at: null,
    ...extra,
  };
}

/** Todo groups with every list empty unless `extra` says otherwise. */
export function emptyGroups(extra: Partial<TodoGroups> = {}): TodoGroups {
  return {
    open_count: 0,
    done_count: 0,
    carried_trees: [],
    inbox_trees: [],
    scheduled_trees: [],
    done_recent_trees: [],
    ...extra,
  };
}

/** A fill plan with nothing proposed, left out or looked at unless `extra` says otherwise. */
export function emptyFillPlan(extra: Partial<FillPlan> = {}): FillPlan {
  return { assignments: [], unplaced: [], blocks: [], ...extra };
}

/** The load of one open block with nothing linked to it, a day and start spelt out and 90 minutes long, unless `extra` says otherwise. */
export function makeBlockLoad(itemId: string, date: string, extra: Partial<BlockLoad> = {}): BlockLoad {
  return {
    item_id: itemId,
    title: itemId,
    date,
    start_min: 540,
    end_min: 630,
    open: true,
    linked_open: 0,
    linked_done: 0,
    planned_min: 90,
    remaining_min: 90,
    assigned_min: 0,
    free_min: 90,
    ...extra,
  };
}

/** A node for `todo` alone: no children, the values the todo has itself, and no covering link, unless `extra` says otherwise. */
export function makeNode(todo: Todo, extra: Partial<KeyedNode> = {}): KeyedNode {
  return {
    id: todo.id,
    todo,
    children: [],
    effective_due: todo.due,
    effective_priority: todo.priority ?? "normal",
    parts_min: null,
    unestimated_parts: 0,
    covered_by: null,
    ...extra,
  };
}

/**
 * The root trees of `todos` (oldest first, as the store lists them), built by
 * the demo's `todoForest` with the same placement and derived values as the
 * real store. `items` give the blocks that links point at. Roots keep their
 * order of creation, whatever section they would be in.
 */
export function treesOf(todos: Todo[], today = "2026-10-14", items: Item[] = [], now = 14 * 60 + 20): KeyedNode[] {
  const forest = todoForest({ items, todos }, today, now);
  const nodes = [...forest.carried, ...forest.inbox, ...forest.scheduled, ...forest.doneRecent];
  const order = new Map(todos.map((t, i) => [t.id, i]));
  return nodes.sort((a, b) => (order.get(a.todo.id) ?? 0) - (order.get(b.todo.id) ?? 0)).map(keyNode);
}
