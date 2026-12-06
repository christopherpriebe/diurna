/**
 * An {@link Api} double with a memory for todos, so tests can drive the
 * sidebar and the panel's "Todos for this block" section and watch the lists
 * follow. The groups' trees are built by the demo's `todoForest`, which
 * places whole trees the way the real store does (a tree with an open leaf on
 * a past block is carried over, one with a leaf still to place is in the
 * inbox, and so on) and derives the effective values; the double does not
 * have a placement of its own. The fill proposes nothing until a test gives
 * it a plan ({@link TodoApiOptions.plan}, {@link TodoApi.setPlan}); the double
 * does not run the fill. `addTask`, `updateTask` and `setTodoParent`
 * store their fields without the store's validation or cascades.
 */
import type { Api, BlockLoad, FillPlan, Item, Occurrence, Todo, TodoGroups } from "../lib/api";
import type { DateString, Minutes } from "../lib/dates";
import { parseTaskLine } from "../demo/taskLine";
import { todoForest } from "../demo/todoTree";
import { recordCalls } from "./callLog";
import { type FakeApi, createFakeApi } from "./fakeApi";
import { emptyFillPlan, emptyGroups, makeTodo } from "./todoFixtures";

export { makeTodo };

/** Options for {@link createTodoApi}. */
export interface TodoApiOptions {
  /** The todos to start with, oldest first. */
  todos?: Todo[];
  /** The stored items; a todo's block title and start come from here. */
  items?: Item[];
  /** The planned occurrences. */
  occurrences?: Occurrence[];
  /** The day the backend counts as today; defaults to Wednesday 14 October 2026. */
  today?: DateString;
  /** Minutes after midnight the backend counts as now, for which blocks of today have ended; 14:20, like the app's test clock, when left out. */
  now?: Minutes;
  /** The stored "Split todos longer than" in minutes, `null` for off; 90 when left out. */
  splitThreshold?: number | null;
  /** The fill plan `fillPlan` answers with; empty when left out. */
  plan?: FillPlan;
  /** The loads `blockLoads` answers with (whatever the range); none when left out. */
  blockLoads?: BlockLoad[];
  /** Commands to replace, for example to hold one in flight or make it fail. */
  overrides?: Partial<Api>;
}

/** What {@link createTodoApi} returns: the api and a window on what it remembers. */
export interface TodoApi {
  /** The api to give the app. */
  api: FakeApi;
  /** The stored todos, oldest first. */
  todos: () => Todo[];
  /** Replaces the plan `fillPlan` answers with from now on. */
  setPlan: (plan: FillPlan) => void;
  /** Replaces the loads `blockLoads` answers with from now on. */
  setBlockLoads: (loads: BlockLoad[]) => void;
  /** The arguments of every call of `command` so far, in order. */
  calls: (command: keyof Api) => unknown[][];
}

/** 14:20, the time of the app's test clock (`wednesdayClock`). */
const DEFAULT_NOW: Minutes = 14 * 60 + 20;

/**
 * Create the todo api double. Every todo command acts on the stored todos and
 * is recorded (see {@link TodoApi.calls}); `todoGroups` is computed from them.
 */
export function createTodoApi(options: TodoApiOptions = {}): TodoApi {
  const today = options.today ?? "2026-10-14";
  let splitThreshold = options.splitThreshold === undefined ? 90 : options.splitThreshold;
  const store: Todo[] = (options.todos ?? []).map((t) => ({ ...t }));
  let plan = options.plan ?? emptyFillPlan();
  let loads = options.blockLoads ?? [];
  let counter = 0;

  const find = (id: string): Todo => {
    const todo = store.find((t) => t.id === id);
    if (!todo) throw new Error(`fake api: no todo ${id}`);
    return todo;
  };
  const groups = (): TodoGroups => {
    const forest = todoForest({ items: options.items ?? [], todos: store }, today, options.now ?? DEFAULT_NOW);
    return emptyGroups({
      open_count: store.filter((t) => !t.done).length,
      done_count: forest.doneCount,
      carried_trees: forest.carried,
      inbox_trees: forest.inbox,
      scheduled_trees: forest.scheduled,
      done_recent_trees: forest.doneRecent,
    });
  };
  const add = (text: string, link: Todo["link"], extra: Partial<Todo> = {}): string => {
    const id = `new-${++counter}`;
    store.push(makeTodo(id, { text, link, ...extra }));
    return id;
  };

  const commands: Partial<Api> = {
    todoGroups: async () => structuredClone(groups()),
    todoSettings: async () => ({ split_threshold_min: splitThreshold }),
    setTodoSplitThreshold: async (minutes) => void (splitThreshold = minutes),
    todosForOccurrence: async (itemId, date) =>
      structuredClone(store.filter((t) => t.link?.item_id === itemId && t.link.date === date)),
    fillPlan: async () => structuredClone(plan),
    // Links what it is given, like the store would for a plan that is still current.
    applyFill: async (assignments) => {
      for (const a of assignments) find(a.todo_id).link = { item_id: a.item_id, date: a.date };
      return { linked: structuredClone(assignments), skipped: [], undo_step: null };
    },
    skipFill: async () => {},
    blockLoads: async () => structuredClone(loads),
    addTodo: async (text) => add(text, null),
    addTodoToBlock: async (text, itemId, date) => add(text, { item_id: itemId, date }),
    addTaskLine: async (text, parentId, link) => {
      const { fields, warnings } = parseTaskLine(text, today);
      return { id: add(fields.text, link, { ...fields, parent_id: parentId }), warnings, undo_step: null };
    },
    addTask: async (fields, parentId, link) => add(fields.text, link, { ...fields, parent_id: parentId }),
    updateTask: async (id, fields) => void Object.assign(find(id), fields),
    setTodoParent: async (id, parentId) => void (find(id).parent_id = parentId),
    setTodoDone: async (id, done) => void (find(id).done = done),
    unlinkTodo: async (id) => void (find(id).link = null),
    setTodoText: async (id, text) => void (find(id).text = text),
    deleteTodo: async (id) => void store.splice(store.indexOf(find(id)), 1),
    linkTodo: async (id, itemId, date) => void (find(id).link = { item_id: itemId, date }),
    clearDoneTodos: async () => {
      const kept = store.filter((t) => !t.done);
      const removed = store.length - kept.length;
      store.splice(0, store.length, ...kept);
      return removed;
    },
    ...options.overrides,
  };
  const { commands: recorded, calls } = recordCalls(commands);
  const api = createFakeApi({ items: options.items, occurrences: options.occurrences, overrides: recorded });
  return {
    api,
    todos: () => store,
    calls,
    setPlan: (next) => void (plan = next),
    setBlockLoads: (next) => void (loads = next),
  };
}
