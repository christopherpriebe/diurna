/**
 * Todo trees for the demo state, derived the way the real store derives them
 * (`todo_tree.rs`): effective due date and priority, the covering link,
 * parts, and the placement of each root tree in Carried over, Inbox or
 * Scheduled. A link stops covering a todo once the occurrence it points at
 * has ended (a past day, or earlier today): that todo is carried over and in
 * the pool again. Everything here is a pure read over {@link DemoState}.
 *
 * The per-todo values ({@link DerivedTodo}) are exposed on the forest, so the
 * fill (`fillPlan.ts`) reads the same facts as the sidebar and the two cannot
 * disagree about what is in the pool. Like the store, a link whose block is
 * gone still counts as covering (only the display of the link, and the order of
 * Scheduled trees, need the block), and a todo whose parent does not exist is
 * treated as a root.
 *
 * @module
 */
import type { CoveringLink, Priority, Todo, TodoNode } from "../lib/api";
import type { DateString } from "../lib/dates";
import { type Moment, PRIORITY_RANK, blockEnded } from "../lib/todos";
import type { DemoState } from "./store";

/** The part of the demo state the trees are read from: tests build one without the rest. */
export type TreeState = Pick<DemoState, "items" | "todos">;

/** The deepest tree the store allows. */
export const TODO_DEPTH_CAP = 32;

/** How many finished root trees the Done list shows. */
const RECENT_DONE = 5;

/** The block a link points at, as a {@link CoveringLink}; `null` when the block is gone. */
function coveringOf(state: TreeState, todo: Todo): CoveringLink | null {
  const item = state.items.find((i) => i.id === todo.link?.item_id);
  if (!item || !todo.link) return null;
  return {
    item_id: item.id,
    date: todo.link.date,
    block_title: item.title,
    block_start_min: item.start_min,
    block_end_min: item.start_min + item.dur_min,
  };
}

/**
 * Whether the nearest link `cover` has ended at `at`. Like the store, a link
 * whose block is gone cannot be told apart by its end, so it has ended once
 * its day is past.
 */
function linkEnded(state: TreeState, cover: Todo, at: Moment): boolean {
  const link = cover.link;
  if (!link) return false;
  const covering = coveringOf(state, cover);
  return covering ? blockEnded(covering, at) : link.date < at.today;
}

/** The todo with `id`, if any; `null` (the parent of a root) has none. */
export function byId(state: TreeState, id: string | null): Todo | undefined {
  return id === null ? undefined : state.todos.find((t) => t.id === id);
}

/** `todo`'s own link, or else the closest linked ancestor's, with its block. */
export function coveringLink(state: TreeState, todo: Todo): CoveringLink | null {
  for (let at: Todo | undefined = todo; at; at = byId(state, at.parent_id)) {
    if (at.link) return coveringOf(state, at);
  }
  return null;
}

/** The texts of `todo`'s ancestors, root first. */
export function todoPath(state: TreeState, todo: Todo): string[] {
  const path: string[] = [];
  for (let at = byId(state, todo.parent_id); at; at = byId(state, at.parent_id)) path.unshift(at.text);
  return path;
}

/** The ids of `id` and every todo below it. */
export function subtreeIds(state: TreeState, id: string): Set<string> {
  const ids = new Set([id]);
  // Parents are not always created before their children (a move), so repeat until nothing is added.
  for (let grew = true; grew; ) {
    grew = false;
    for (const t of state.todos) {
      if (t.parent_id !== null && ids.has(t.parent_id) && !ids.has(t.id)) {
        ids.add(t.id);
        grew = true;
      }
    }
  }
  return ids;
}

/** How many todos are on the way from the root down to `id`, both ends included; 0 if it does not exist. */
export function depthOf(state: TreeState, id: string): number {
  let depth = 0;
  for (let at = byId(state, id); at; at = byId(state, at.parent_id)) depth++;
  return depth;
}

/** How many levels the tree below `id` has, `id` itself counting as one. */
export function heightOf(state: TreeState, id: string): number {
  const below = state.todos.filter((t) => t.parent_id === id);
  return 1 + Math.max(0, ...below.map((t) => heightOf(state, t.id)));
}

/** A fill-order key; lower sorts first. */
type FillKey = [noDue: boolean, due: DateString, negPriority: number, position: number];

const compareKeys = (a: FillKey, b: FillKey): number =>
  Number(a[0]) - Number(b[0]) || a[1].localeCompare(b[1]) || a[2] - b[2] || a[3] - b[3];

/** What a subtree adds to the placement of its root tree. */
interface PlacementFacts {
  /** An open leaf's nearest link is to an occurrence that has ended. */
  carried: boolean;
  /** The best leaf still to place, by fill order. */
  poolBest: FillKey | null;
  /** The earliest slot an open leaf's nearest link is to: its day, then the start of its block. */
  earliestSlot: Slot | null;
}

/** A place on the calendar: a day and a start, in minutes from midnight. */
type Slot = [date: DateString, startMin: number];

const compareSlots = (a: Slot, b: Slot): number => a[0].localeCompare(b[0]) || a[1] - b[1];

const noFacts = (): PlacementFacts => ({ carried: false, poolBest: null, earliestSlot: null });

function mergeFacts(into: PlacementFacts, from: PlacementFacts): void {
  into.carried ||= from.carried;
  if (from.poolBest && (!into.poolBest || compareKeys(from.poolBest, into.poolBest) < 0)) into.poolBest = from.poolBest;
  if (from.earliestSlot && (!into.earliestSlot || compareSlots(from.earliestSlot, into.earliestSlot) < 0)) {
    into.earliestSlot = from.earliestSlot;
  }
}

/** One todo with the values that depend on the tree around it. */
export interface DerivedTodo {
  todo: Todo;
  /** Creation order (the position in the state's list). */
  index: number;
  /** The earliest of its own due date and its ancestors'. */
  due: DateString | null;
  /** Its own priority, else the nearest ancestor's, else normal. */
  priority: Priority;
  /** The todo whose link places this one: itself if linked, else the closest linked ancestor. */
  cover: Todo | null;
  /** Open, with no open children (a parent whose children are all done counts). */
  openLeaf: boolean;
  /** In the pool: an open leaf that no link to an occurrence that has not ended covers. */
  inPool: boolean;
  /** Its children, in creation order. */
  children: DerivedTodo[];
}

/** A built subtree with what its parent and the placement need. */
interface Built {
  node: TodoNode;
  derived: DerivedTodo;
  allDone: boolean;
  /** The latest `done_at` of any todo in the tree, if one has one. */
  lastDone: number | null;
  size: number;
  placement: PlacementFacts;
}

/** The todo trees of `state` as of `today` and `now` (minutes after its midnight), in the store's placement. */
export interface TodoForest {
  /** Trees with an open leaf linked to an occurrence that has ended. */
  carried: TodoNode[];
  /** Trees with a leaf still to place and nothing carried over, in fill order. */
  inbox: TodoNode[];
  /** Trees whose open leaves are all linked to an occurrence that has not ended, earliest open leaf's day and block start first. */
  scheduled: TodoNode[];
  /** The five done root trees finished most recently (latest `done_at` in the tree), in creation order. */
  doneRecent: TodoNode[];
  /** How many todos are in done root trees. */
  doneCount: number;
  /** The derived values of every todo by id, in creation order. */
  derived: ReadonlyMap<string, DerivedTodo>;
}

/** The latest of the given times, or `null` if there is none. */
function latest(...times: (number | null)[]): number | null {
  return times.reduce<number | null>((best, t) => (t !== null && (best === null || t > best) ? t : best), null);
}

/**
 * The {@link RECENT_DONE} done root trees finished last, in creation order. A tree is as recent as the
 * latest `done_at` in it, a tree with none comes after every tree with one, and ties go to the later position.
 */
function recentDone(done: { node: TodoNode; lastDone: number | null; position: number }[]): TodoNode[] {
  const rank = (a: { lastDone: number | null; position: number }, b: typeof a): number =>
    Number(a.lastDone === null) - Number(b.lastDone === null) || (b.lastDone ?? 0) - (a.lastDone ?? 0) || b.position - a.position;
  return [...done]
    .sort(rank)
    .slice(0, RECENT_DONE)
    .sort((a, b) => a.position - b.position)
    .map((e) => e.node);
}

/** Builds and places every root tree of `state`. */
export function todoForest(state: TreeState, today: DateString, now: number): TodoForest {
  const at: Moment = { today, now };
  const children = new Map<string | null, Todo[]>();
  const position = new Map(state.todos.map((t, i) => [t.id, i]));
  for (const t of state.todos) {
    // A parent that does not exist cannot happen in the store; such a todo is a root.
    const parent = t.parent_id !== null && position.has(t.parent_id) ? t.parent_id : null;
    children.set(parent, [...(children.get(parent) ?? []), t]);
  }
  const derivedList: DerivedTodo[] = [];

  const build = (todo: Todo, inherited: { due: DateString | null; priority: Priority; cover: Todo | null }): Built => {
    const due = todo.due !== null && inherited.due !== null ? (todo.due < inherited.due ? todo.due : inherited.due) : (todo.due ?? inherited.due);
    const priority = todo.priority ?? inherited.priority;
    const cover = todo.link ? todo : inherited.cover;
    const kids = (children.get(todo.id) ?? []).map((c) => build(c, { due, priority, cover }));

    const openKids = kids.filter((k) => !k.node.todo.done);
    const openLeaf = !todo.done && openKids.length === 0;
    let parts = 0;
    let estimated = false;
    let unestimated = 0;
    const placement = noFacts();
    for (const k of kids) mergeFacts(placement, k.placement);
    for (const k of openKids) {
      if (k.derived.openLeaf) {
        if (k.node.todo.estimate_min === null) unestimated++;
        else {
          parts += k.node.todo.estimate_min;
          estimated = true;
        }
      } else {
        unestimated += k.node.unestimated_parts;
        if (k.node.parts_min !== null) {
          parts += k.node.parts_min;
          estimated = true;
        }
      }
    }
    // The pool: an open leaf that no link to an occurrence that has not ended covers.
    const ended = cover !== null && linkEnded(state, cover, at);
    const inPool = openLeaf && (cover === null || ended);
    if (openLeaf) {
      const covering = cover ? coveringOf(state, cover) : null;
      placement.carried ||= ended;
      if (covering) {
        const slot: Slot = [covering.date, covering.block_start_min];
        if (!placement.earliestSlot || compareSlots(slot, placement.earliestSlot) < 0) placement.earliestSlot = slot;
      }
      if (inPool) {
        // Overdue counts as today; an undated leaf sorts after every dated one (its date key is unused).
        const date = due === null ? "" : due > today ? due : today;
        const key: FillKey = [due === null, date, -PRIORITY_RANK[priority], position.get(todo.id) ?? 0];
        if (!placement.poolBest || compareKeys(key, placement.poolBest) < 0) placement.poolBest = key;
      }
    }
    const derived: DerivedTodo = {
      todo,
      index: position.get(todo.id) ?? 0,
      due,
      priority,
      cover,
      openLeaf,
      inPool,
      children: kids.map((k) => k.derived),
    };
    derivedList.push(derived);
    return {
      node: {
        todo,
        children: kids.map((k) => k.node),
        effective_due: due,
        effective_priority: priority,
        parts_min: estimated ? parts : null,
        unestimated_parts: unestimated,
        covered_by: cover ? coveringOf(state, cover) : null,
      },
      derived,
      allDone: todo.done && kids.every((k) => k.allDone),
      lastDone: latest(todo.done_at, ...kids.map((k) => k.lastDone)),
      size: 1 + kids.reduce((n, k) => n + k.size, 0),
      placement,
    };
  };

  const carried: TodoNode[] = [];
  const inbox: { key: FillKey; node: TodoNode }[] = [];
  const scheduled: { key: [noSlot: boolean, slot: Slot, position: number]; node: TodoNode }[] = [];
  const done: { node: TodoNode; lastDone: number | null; position: number }[] = [];
  let doneCount = 0;
  for (const root of children.get(null) ?? []) {
    const built = build(root, { due: null, priority: "normal", cover: null });
    if (built.allDone) {
      doneCount += built.size;
      done.push({ node: built.node, lastDone: built.lastDone, position: position.get(root.id) ?? 0 });
    } else if (built.placement.carried) carried.push(built.node);
    else if (built.placement.poolBest) inbox.push({ key: built.placement.poolBest, node: built.node });
    else {
      const slot = built.placement.earliestSlot;
      scheduled.push({ key: [slot === null, slot ?? ["", 0], position.get(root.id) ?? 0], node: built.node });
    }
  }
  inbox.sort((a, b) => compareKeys(a.key, b.key));
  scheduled.sort((a, b) => Number(a.key[0]) - Number(b.key[0]) || compareSlots(a.key[1], b.key[1]) || a.key[2] - b.key[2]);
  return {
    carried,
    inbox: inbox.map((e) => e.node),
    scheduled: scheduled.map((e) => e.node),
    doneRecent: recentDone(done),
    doneCount,
    derived: new Map(derivedList.sort((a, b) => a.index - b.index).map((d) => [d.todo.id, d])),
  };
}
