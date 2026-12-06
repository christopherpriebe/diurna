/**
 * The todo commands of the demo api: add (with due date, priority, estimate
 * and a parent), edit, move within the tree, complete, delete, link to a block
 * and unlink, plus the sidebar's grouped lists (built by `todoLists`). Each
 * change records an undo step first, and a refused change records none.
 *
 * The rules follow the real store: completing a todo completes its open
 * descendants and reopening one reopens its done ancestors (so a done todo
 * never has an open descendant); deleting removes the subtree; a move that
 * would make a cycle or nest deeper than 32 levels is `invalid`; a todo with
 * open children cannot be newly linked; a link to a day the block does not
 * occur on is `not_an_occurrence`; Clear removes done root trees only.
 *
 * @module
 */
import { type Api, ApiError, type Priority, type TaskFields, type TaskLink, type Todo } from "../lib/api";
import { type DateString, parseDate } from "../lib/dates";
import { MAX_SPLIT_THRESHOLD_MIN, MIN_SPLIT_THRESHOLD_MIN } from "../lib/splitThreshold";
import type { DemoContext } from "./context";
import { occurs } from "./occurrences";
import { parseTaskLine } from "./taskLine";
import { todoGroups } from "./todoLists";
import { TODO_DEPTH_CAP, byId, depthOf, heightOf, subtreeIds } from "./todoTree";

type TodoApi = Pick<
  Api,
  | "addTodo" | "addTodoToBlock" | "addTask" | "addTaskLine" | "updateTask" | "setTodoParent" | "listTodos" | "setTodoText"
  | "setTodoDone" | "toggleTodo" | "deleteTodo" | "clearDoneTodos" | "linkTodo" | "unlinkTodo"
  | "todosForOccurrence" | "todoGroups" | "todoSettings" | "setTodoSplitThreshold"
>;

const PRIORITIES: readonly Priority[] = ["low", "normal", "high"];
const DEEPER_THAN_CAP = `todos nest at most ${TODO_DEPTH_CAP} levels deep`;

/** `date` if it is a real calendar date, else an `invalid` error. */
export function checkDate(date: DateString): DateString {
  try {
    parseDate(date);
  } catch {
    throw new ApiError("invalid", `bad date ${date}`);
  }
  return date;
}

/** The fields checked and cleaned as the store does: trimmed text, a real date, a known priority, an estimate of 1 to 1440 minutes. */
function cleanFields(fields: TaskFields): TaskFields {
  const text = fields.text.trim();
  if (text === "") throw new ApiError("invalid", "a todo needs some text");
  if (fields.due !== null) checkDate(fields.due);
  if (fields.priority !== null && !PRIORITIES.includes(fields.priority)) {
    throw new ApiError("invalid", `unknown priority ${String(fields.priority)}`);
  }
  const { estimate_min: estimate } = fields;
  if (estimate !== null && (!Number.isInteger(estimate) || estimate < 1 || estimate > 1440)) {
    throw new ApiError("invalid", `estimate ${estimate} is outside 1 to 1440 minutes`);
  }
  return { text, due: fields.due, priority: fields.priority, estimate_min: estimate };
}

/** The todo commands over `ctx`. */
export function todoCommands(ctx: DemoContext): TodoApi {
  const { state } = ctx;
  /** The todo with `id`, or a `not_found` error. */
  const find = (id: string): Todo => {
    const todo = state.todos.find((t) => t.id === id);
    if (!todo) throw new ApiError("not_found", `no todo ${id}`);
    return todo;
  };
  /** Reopens `todo` (if done) and every done ancestor, clearing their `done_at`. */
  const reopenWithAncestors = (todo: Todo): void => {
    for (let at: Todo | undefined = todo; at; at = byId(state, at.parent_id)) {
      if (at.done) {
        at.done = false;
        at.done_at = null;
      }
    }
  };
  /** Completes `todo` and its open descendants with the clock's time; ones already done keep theirs. */
  const completeWithSubtree = (todo: Todo): void => {
    const now = ctx.clock().getTime();
    const ids = subtreeIds(state, todo.id);
    for (const t of state.todos) {
      if (ids.has(t.id) && !t.done) {
        t.done = true;
        t.done_at = now;
      }
    }
  };
  /** Checks a link as the store does (a real date, an item that exists and occurs that day). */
  const checkLink = ({ item_id: itemId, date }: TaskLink): TaskLink => {
    checkDate(date);
    const item = ctx.item(itemId);
    if (!occurs(state, item, date)) throw new ApiError("not_an_occurrence", `no occurrence of ${itemId} on ${date}`);
    return { item_id: item.id, date };
  };
  /** Complete or reopen `todo` (with its subtree or ancestors) as one undo step. */
  const changeDone = (todo: Todo, done: boolean): void => {
    ctx.record(`${done ? "Completed" : "Reopened"} todo "${todo.text}"`);
    if (done) completeWithSubtree(todo);
    else reopenWithAncestors(todo);
  };
  /** Store a new open todo; returns its id. */
  const add = (fields: TaskFields, parentId: string | null, link: TaskLink | null): string => {
    const clean = cleanFields(fields);
    const parent = parentId === null ? null : find(parentId);
    if (parent && depthOf(state, parent.id) >= TODO_DEPTH_CAP) {
      throw new ApiError("invalid", DEEPER_THAN_CAP);
    }
    const checked = link && checkLink(link);
    ctx.record(`Added todo "${clean.text}"`);
    if (parent) reopenWithAncestors(parent);
    const id = ctx.newId("todo");
    state.todos.push({
      id,
      text: clean.text,
      done: false,
      link: checked,
      parent_id: parentId,
      due: clean.due,
      priority: clean.priority,
      estimate_min: clean.estimate_min,
      done_at: null,
    });
    return id;
  };
  const plain = (text: string): TaskFields => ({ text, due: null, priority: null, estimate_min: null });
  return {
    addTodo: async (text) => add(plain(text), null, null),
    addTodoToBlock: async (text, itemId, date) => add(plain(text), null, { item_id: itemId, date }),
    addTask: async (fields, parentId, link) => add(fields, parentId, link),
    addTaskLine: async (text, parentId, link) => {
      const { fields, warnings } = parseTaskLine(text, ctx.today());
      return { id: add(fields, parentId, link), warnings, undo_step: null };
    },
    updateTask: async (id, fields) => {
      const todo = find(id);
      const clean = cleanFields(fields);
      ctx.record(`Edited todo "${todo.text}"`);
      Object.assign(todo, clean);
    },
    setTodoParent: async (id, parentId) => {
      const todo = find(id);
      if (todo.parent_id === parentId) return;
      const parent = parentId === null ? null : find(parentId);
      if (parent) {
        if (subtreeIds(state, id).has(parent.id)) throw new ApiError("invalid", `moving todo ${id} there would make a cycle`);
        if (depthOf(state, parent.id) + heightOf(state, id) > TODO_DEPTH_CAP) {
          throw new ApiError("invalid", DEEPER_THAN_CAP);
        }
      }
      ctx.record(`Moved todo "${todo.text}"`);
      if (parent && !todo.done) reopenWithAncestors(parent);
      todo.parent_id = parentId;
    },
    listTodos: async () => structuredClone(state.todos),
    setTodoText: async (id, text) => {
      const todo = find(id);
      const trimmed = text.trim();
      if (trimmed === "") throw new ApiError("invalid", "a todo needs some text");
      ctx.record(`Renamed todo "${todo.text}"`);
      todo.text = trimmed;
    },
    setTodoDone: async (id, done) => {
      const todo = find(id);
      if (done === todo.done) return; // nothing to change, nothing to undo
      changeDone(todo, done);
    },
    toggleTodo: async (id) => {
      const todo = find(id);
      changeDone(todo, !todo.done);
      return todo.done;
    },
    deleteTodo: async (id) => {
      const todo = find(id);
      ctx.record(`Deleted todo "${todo.text}"`);
      const gone = subtreeIds(state, id);
      state.todos = state.todos.filter((t) => !gone.has(t.id));
    },
    clearDoneTodos: async () => {
      const gone = new Set<string>();
      for (const root of state.todos.filter((t) => t.parent_id === null && t.done)) {
        const tree = subtreeIds(state, root.id);
        // A done root with an open descendant cannot arise here; it is kept rather than losing open work.
        if (state.todos.every((t) => !tree.has(t.id) || t.done)) tree.forEach((tid) => gone.add(tid));
      }
      if (gone.size > 0) ctx.record("Cleared done todos");
      state.todos = state.todos.filter((t) => !gone.has(t.id));
      return gone.size;
    },
    linkTodo: async (id, itemId, date) => {
      const todo = find(id);
      const link = checkLink({ item_id: itemId, date });
      if (state.todos.some((t) => t.parent_id === id && !t.done)) {
        throw new ApiError("invalid", `todo ${id} has open subtasks; link them instead`);
      }
      ctx.record(`Linked todo "${todo.text}"`);
      todo.link = link;
    },
    unlinkTodo: async (id) => {
      const todo = find(id);
      ctx.record(`Unlinked todo "${todo.text}"`);
      todo.link = null;
    },
    todosForOccurrence: async (itemId, date) =>
      structuredClone(state.todos.filter((t) => t.link?.item_id === itemId && t.link.date === date)),
    todoGroups: async () => {
      const { today, now } = ctx.moment();
      return todoGroups(state, today, now);
    },
    todoSettings: async () => ({ split_threshold_min: state.splitThreshold }),
    // An app setting: no undo step.
    setTodoSplitThreshold: async (minutes) => {
      if (minutes !== null && (!Number.isInteger(minutes) || minutes < MIN_SPLIT_THRESHOLD_MIN || minutes > MAX_SPLIT_THRESHOLD_MIN)) {
        throw new ApiError("invalid", `the split threshold must be ${MIN_SPLIT_THRESHOLD_MIN} to ${MAX_SPLIT_THRESHOLD_MIN} minutes or off, not ${minutes}`);
      }
      state.splitThreshold = minutes;
    },
  };
}
