/**
 * Pure rules for how todos are written down in the sidebar and the detail
 * panel: the label of the block a todo is linked to, and the lists of todo
 * trees as the interface keeps them.
 */
import type { CoveringLink, Priority, TodoGroups, TodoNode } from "./api";
import { type DateString, type Minutes, formatMonthDay, minutesFromNow, weekStart, weekdayShort } from "./dates";
import { formatTime } from "./time";

/** Type id of a task block, the only item type todos can be assigned to. */
export const BLOCK_TYPE_ID = "core/block";

/** Id of the built-in plugin that declares the task block, and so its `open` field. */
export const CORE_PLUGIN_ID = "core";

/** Key of the task block's plan flag "Open for todos" (D59): Diurna may fill the block with todos. */
export const BLOCK_OPEN_KEY = "open";

/** How urgent a priority is: higher is more urgent. */
export const PRIORITY_RANK: Readonly<Record<Priority, number>> = { low: 0, normal: 1, high: 2 };

/** The instant the pool and "missed" are judged at: a day and the minutes after its local midnight. */
export interface Moment {
  today: DateString;
  /** Minutes after local midnight of `today`. */
  now: Minutes;
}

/**
 * Whether the occurrence `link` points at has ended at `at`: its end is at or
 * before now. A block from a past day has ended; so has one that finished
 * earlier today. Its todos are missed (carried over) and go back to the pool.
 */
export function blockEnded(link: Pick<CoveringLink, "date" | "block_end_min">, at: Moment): boolean {
  return minutesFromNow(link.date, link.block_end_min, at.today) <= at.now;
}

/**
 * The block a todo is linked to, as the design writes it: the block's title,
 * the short weekday and the start time, e.g. `Essay draft, Wed 2pm`. A block
 * outside the week of `today` also gets its date (`Review, Thu Oct 22 9am`),
 * since the weekday alone would be ambiguous. Without `withTime` the start is
 * left out (`Deep work, Tue`, the design's "Missed in" line).
 */
export function blockLabel(
  title: string,
  date: DateString,
  startMin: Minutes,
  today: DateString,
  withTime = true,
): string {
  const day = weekStart(date) === weekStart(today) ? "" : ` ${formatMonthDay(date)}`;
  return `${title}, ${weekdayShort(date)}${day}${withTime ? ` ${formatTime(startMin)}` : ""}`;
}

/**
 * The label of the block `link` points at (see {@link blockLabel}); without
 * `withTime` the start is left out (`Deep work, Tue`).
 */
export function coveringLabel(link: CoveringLink, today: DateString, withTime = true): string {
  return blockLabel(link.block_title, link.date, link.block_start_min, today, withTime);
}

/** Text of the narrow window's Todos button: `Todos`, or `Todos (3)` with open todos. */
export function todosButtonLabel(openCount: number): string {
  return openCount > 0 ? `Todos (${openCount})` : "Todos";
}

/**
 * Whether `node` has parts that are still open. Such a todo is a parent for
 * the fill and the chips: its parts are judged, its own estimate is a guess.
 */
export function hasOpenParts(node: Pick<TodoNode, "children">): boolean {
  return node.children.some((c) => !c.todo.done);
}

/** A todo tree with the todo's id also at the top level of every node, so lists of them can be merged by key. */
export interface KeyedNode extends Omit<TodoNode, "children"> {
  /** The id of {@link TodoNode.todo}. */
  id: string;
  /** Its children in creation order, keyed the same way. */
  children: KeyedNode[];
}

/** The sidebar's lists as the interface keeps them: one tree per root, every node with an `id` at its top level. */
export interface TodoLists {
  /** Trees with an open leaf linked to a block that has ended (an earlier day, or earlier today). */
  carried: KeyedNode[];
  /** Trees with a leaf still to place and nothing carried over, in fill order. */
  inbox: KeyedNode[];
  /** Trees whose open leaves are all linked to a block that has not ended, earliest first. */
  scheduled: KeyedNode[];
  /** The recently completed root trees. */
  done_recent: KeyedNode[];
  /** Number of open todos at any depth. */
  open_count: number;
  /** Number of todos in the done root trees. */
  done_count: number;
}

/** `node` and its subtree with an `id` on every node (fresh objects; the input is not changed). */
export function keyNode(node: TodoNode): KeyedNode {
  return { ...node, id: node.todo.id, children: node.children.map(keyNode) };
}

/**
 * The backend's lists ready to be merged into the lists on screen by id: the
 * four tree lists with an `id` on every node, in the backend's order.
 */
export function keyGroups(groups: TodoGroups): TodoLists {
  return {
    carried: groups.carried_trees.map(keyNode),
    inbox: groups.inbox_trees.map(keyNode),
    scheduled: groups.scheduled_trees.map(keyNode),
    done_recent: groups.done_recent_trees.map(keyNode),
    open_count: groups.open_count,
    done_count: groups.done_count,
  };
}
