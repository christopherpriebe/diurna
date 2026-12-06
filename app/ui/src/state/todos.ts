/**
 * The todo lists of the sidebar: loaded from the backend, reloaded after
 * everything that can change them, plus the actions the sidebar offers.
 *
 * ## When the lists reload
 *
 * - Once at start, and when the day changes (the split between carried over
 *   and scheduled follows the backend's "today"; `today` only tells us when
 *   to ask again).
 * - When the minute clock passes the end of a block a todo is linked to: the
 *   todo is missed from then on (carried over, back in the pool). The lists
 *   say as of when they were read ({@link Todos.asOf}), so rows judge "missed"
 *   without reading the clock themselves and redraw only when a load changes it.
 * - After each action here, whether it worked or not, so a refused change
 *   shows the stored state again.
 * - When the app calls {@link Todos.reload}: after any calendar change that
 *   can move or unlink a todo (a detail-panel action, a quick-add, a skip or
 *   a delete). `App` hooks it into the range reload for this.
 *
 * ## The fill plan
 *
 * The fill (D59) is recomputed by the backend on every read, so the plan is
 * read together with the lists and reloads whenever they do: a todo or
 * calendar change can move every proposal. Nothing in it is stored. A row
 * asks {@link Todos.assignmentFor} and {@link Todos.unplacedFor} for its
 * todo; the plan is a store merged by key like the lists, so a row only
 * redraws when its own proposal changed. {@link Todos.accept} and
 * {@link Todos.applyFill} link the given proposals (one undo step); the
 * backend checks them against a fresh plan and leaves out those that no
 * longer fit, which the toast says. {@link Todos.skip} answers "Not in this
 * block"; each reads the lists and the plan again, and counts in
 * {@link Todos.idle}.
 *
 * The plan is read apart from the lists: when only the plan cannot be read,
 * the lists still update and the plan on screen stays (the error is
 * reported). The plan also depends on the time: a block that ends is gone
 * from it. So the lists and plan are read again when the minute clock passes
 * the end of one of today's blocks in the plan, and when the window gets
 * focus again.
 *
 * The "Split todos longer than" threshold is read together with the lists, so
 * the "Too long" chips and the lists change in the same step. Changing it
 * ({@link Todos.setThreshold}) shows at once and is saved in the backend (an
 * app setting, not an undo step); a refused save puts the stored value back.
 * Afterwards only the settings are read again, numbered like the lists.
 *
 * Reloads are numbered and only the latest shows its answer, so a slow
 * answer can never replace a newer one. An answer is merged into the lists
 * already shown instead of replacing them, so rows that did not change keep
 * their elements and the focus in them. The merge goes by todo id at every
 * level of the trees: every node gets a top-level `id` first (see
 * `keyGroups`), since otherwise they would be matched by position and a row
 * would be reused for another todo. {@link Todos.loads} counts the
 * loads that finished (for better or worse); views that depend on the
 * lists, like the panel's "Todos for this block", read again when it changes.
 *
 * Todos written from the item detail panel (add to a block, assign, done,
 * edit, add a subtask, move, delete, remove) are not done here: they run through the panel's
 * action queue (see `detail`), which reloads this state afterwards. The
 * actions here (the sidebar's) run on their own, so {@link Todos.idle} lets
 * undo wait for them.
 *
 * @module
 */
import { type Accessor, batch, createEffect, createMemo, createSignal, on, onCleanup, untrack } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import {
  type Api,
  type Assignment,
  type BlockLoad,
  type FillPlan,
  type NotPlaced,
  type TaskFields,
  type UnplacedReason,
  normalizeError,
} from "../lib/api";
import { type DateString, type Minutes, dateOf, minutesOf } from "../lib/dates";
import { occurrenceKey } from "../lib/detailLabel";
import { DEFAULT_SPLIT_THRESHOLD_MIN } from "../lib/splitThreshold";
import { appliedMessage } from "../lib/todoFill";
import { type Moment, type TodoLists, keyGroups } from "../lib/todos";
import { allTodoIds, ancestorIds, blockEndsBetween } from "../lib/todoTree";
import { type ChangeToasts, announceChange } from "./toasts";
import { type TodoCollapse, createTodoCollapse } from "./todoCollapse";

/**
 * The plan as the state keeps it: the backend's lists, and the same data
 * indexed so a row finds its own entry without searching.
 */
interface PlanState {
  assignments: Assignment[];
  unplaced: NotPlaced[];
  byTodo: Record<string, Assignment>;
  reasons: Record<string, UnplacedReason>;
  blocks: Record<string, BlockLoad>;
}

const EMPTY_PLAN: PlanState = { assignments: [], unplaced: [], byTodo: {}, reasons: {}, blocks: {} };

/** `plan` indexed for lookups. */
function indexPlan(plan: FillPlan): PlanState {
  return {
    assignments: plan.assignments,
    unplaced: plan.unplaced,
    byTodo: Object.fromEntries(plan.assignments.map((a) => [a.todo_id, a])),
    reasons: Object.fromEntries(plan.unplaced.map((u) => [u.todo_id, u.reason])),
    blocks: Object.fromEntries(plan.blocks.map((b) => [occurrenceKey(b.item_id, b.date), b])),
  };
}

/** The sidebar's todo lists and the actions on them. */
export interface Todos {
  /** The latest lists that loaded, or `null` before the first one. Kept while a reload runs or fails. */
  groups: Accessor<TodoLists | null>;
  /**
   * The moment the latest lists were read at: the day and the minutes after
   * its midnight (rounded up, like the backend's clock). A todo whose block
   * ended by then is missed, as the lists place it.
   */
  asOf: Accessor<Moment>;
  /**
   * "Split todos longer than" in minutes, or `null` when it is off. An open
   * leaf with a longer estimate is "Too long". 90 until the backend says
   * otherwise.
   */
  threshold: Accessor<number | null>;
  /** Why the latest {@link Todos.setThreshold} could not be saved, or `null`. */
  thresholdError: Accessor<string | null>;
  /** Change the threshold (15 to 480 minutes, or `null` for off): shown at once, then saved. Resolves to whether it was saved. */
  setThreshold: (minutes: number | null) => Promise<boolean>;
  /** Which todos of the sidebar are collapsed (remembered in `localStorage`). */
  collapse: TodoCollapse;
  /** Expand the ancestors of todo `id` in the sidebar, so its row is shown. */
  reveal: (id: string) => void;
  /** Number of open todos (for the narrow window's Todos button). */
  openCount: Accessor<number>;
  /** Message of the latest failed action, load or plan read, or `null`. */
  error: Accessor<string | null>;
  /** Counts the finished loads (the first and every reload); changes after each, even a failed one. Compare `RangeData.reloads`, which counts requests. */
  loads: Accessor<number>;
  /** Read the lists again. */
  reload: () => void;
  /** Resolves once the actions in flight have finished writing (at once if none is); actions started meanwhile are waited for too. */
  idle: () => Promise<void>;
  /**
   * Add an inbox todo from a typed line (`Write report due fri !high 1h30`: due date, priority and estimate
   * are read out of it). A blank text is ignored. Words the line could not use are shown as a toast.
   * Resolves to whether the todo was added.
   */
  add: (text: string) => Promise<boolean>;
  /** Mark a todo done or open again. */
  setDone: (id: string, done: boolean) => Promise<boolean>;
  /** The block the fill proposes for todo `id`, or `undefined`. Tentative: nothing is linked until it is accepted. */
  assignmentFor: (id: string) => Assignment | undefined;
  /** Why the fill left todo `id` out (it has an estimate but no block took it), or `undefined`. */
  unplacedFor: (id: string) => UnplacedReason | undefined;
  /** Every proposal, most urgent todo first. */
  assignments: Accessor<readonly Assignment[]>;
  /** The todos that got no block, most urgent first. */
  unplaced: Accessor<readonly NotPlaced[]>;
  /** The open block the plan looked at on `date` (its title and start), or `undefined` for a block that is closed, over, or beyond the horizon. */
  blockFor: (itemId: string, date: DateString) => BlockLoad | undefined;
  /** Whether the plan looked at any open block (in the horizon, not over). Without one nothing can be proposed. */
  hasBlocks: Accessor<boolean>;
  /** The proposals for one occurrence, most urgent first. */
  proposedFor: (itemId: string, date: DateString) => Assignment[];
  /** How many proposals one occurrence has: a lookup in a map built once per plan, for the grid's many boxes. */
  proposedCount: (itemId: string, date: DateString) => number;
  /**
   * Link the proposals given (one call, one undo step) and say so in a toast
   * ("Planned 3 todos into blocks", plus "· 1 no longer fit" for proposals the
   * plan has since dropped). Nothing is called for an empty list (resolves to
   * `false`).
   */
  applyFill: (assignments: readonly Assignment[]) => Promise<boolean>;
  /** Accept one proposal: link the todo to its block, if the plan still has it ({@link Todos.applyFill} with one proposal). */
  accept: (assignment: Assignment) => Promise<boolean>;
  /** Answer "Not in this block": the fill moves the todo on to the next block. */
  skip: (todoId: string, itemId: string, date: DateString) => Promise<boolean>;
  /** Detach a todo from its block ("Move to inbox"). */
  unlink: (id: string) => Promise<boolean>;
  /** Replace a todo's text, due date, priority and estimate with one call. A blank text is ignored (resolves to `false`). */
  update: (id: string, fields: TaskFields) => Promise<boolean>;
  /** Add a subtask under `parentId`. A blank text is ignored (resolves to `false`). */
  addChild: (parentId: string, fields: TaskFields) => Promise<boolean>;
  /**
   * Move a todo with its subtree under `parentId`, or to the root when `null`
   * (indent and outdent). Resolves to whether it was moved, once the lists
   * have been read again, so the caller can put focus on the moved row.
   */
  move: (id: string, parentId: string | null) => Promise<boolean>;
  /** Delete a todo (an undoable step). */
  remove: (id: string) => Promise<boolean>;
  /** Delete the done todos. */
  clearDone: () => Promise<boolean>;
}

/**
 * Create the todo lists. `today` is the current date; the lists load again
 * when it changes. `now` is the minute clock: the plan loads again when it
 * passes the end of one of today's blocks.
 */
export function createTodos(
  api: Api,
  today: Accessor<DateString>,
  toasts?: ChangeToasts,
  now?: Accessor<Date>,
): Todos {
  // A store, reconciled on each load, so rows that did not change keep their elements (and the focus in them).
  const [state, setState] = createStore<{ groups: TodoLists | null }>({ groups: null });
  const [plan, setPlan] = createStore<PlanState>(structuredClone(EMPTY_PLAN));
  const [loadError, setLoadError] = createSignal<string | null>(null);
  const [planError, setPlanError] = createSignal<string | null>(null);
  const [actionError, setActionError] = createSignal<string | null>(null);
  const [loads, setLoads] = createSignal(0);
  /** The moment the request that produced the lists was made at, from one reading of the clock. */
  const momentNow = (): Moment => {
    const instant = now ? untrack(now) : undefined;
    return instant
      ? { today: dateOf(instant), now: Math.ceil(minutesOf(instant)) }
      : { today: untrack(today), now: 0 as Minutes };
  };
  const [asOf, setAsOf] = createSignal<Moment>(momentNow(), { equals: (a, b) => a.today === b.today && a.now === b.now });
  const proposedCounts = createMemo(() => {
    const counts = new Map<string, number>();
    for (const a of plan.assignments) {
      const key = occurrenceKey(a.item_id, a.date);
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    return counts;
  });
  const [threshold, setThresholdSignal] = createSignal<number | null>(DEFAULT_SPLIT_THRESHOLD_MIN);
  const [thresholdError, setThresholdError] = createSignal<string | null>(null);
  /** Counts the threshold changes, so only the latest one's failure puts a value back. */
  let thresholdChanges = 0;
  const collapse = createTodoCollapse("sidebar");
  let latest = 0;
  /** Numbers the reads of the settings, like `latest` does for the lists. */
  let latestSettings = 0;
  /** The latest read; it never rejects. */
  let reading: Promise<void> = Promise.resolve();

  /** Start reading the settings; `null` when they cannot be read, so the threshold in effect stands. */
  const readSettings = () => api.todoSettings().catch(() => null);

  /** Read the settings alone (the lists did not change); the newest read wins. */
  const refreshSettings = async () => {
    const request = ++latestSettings;
    const settings = await readSettings();
    if (settings && request === latestSettings) setThresholdSignal(settings.split_threshold_min);
  };

  /** Start reading the plan; a failure is an answer of its own, so it cannot throw the lists away with it. */
  const readPlan = (): Promise<{ plan: FillPlan } | { error: string }> =>
    api.fillPlan().then(
      (plan) => ({ plan }),
      (e: unknown) => ({ error: normalizeError(e).message }),
    );

  const reload = () => {
    const request = ++latest;
    const settingsRequest = ++latestSettings;
    const at = momentNow();
    reading = Promise.all([api.todoGroups(), readSettings(), readPlan()])
      .then(([loaded, settings, fill]) => {
        if (request !== latest) return;
        const keyed = keyGroups(loaded);
        batch(() => {
          setState("groups", reconcile(keyed, { key: "id" }));
          setAsOf(at);
          if ("plan" in fill) setPlan(reconcile(indexPlan(fill.plan), { key: "todo_id" })); // else the plan on screen stays
          if (settings && settingsRequest === latestSettings) setThresholdSignal(settings.split_threshold_min);
        });
        collapse.prune(allTodoIds(keyed));
        setLoadError(null);
        setPlanError("error" in fill ? fill.error : null);
      })
      .catch((e: unknown) => {
        if (request === latest) setLoadError(normalizeError(e).message);
      })
      .finally(() => {
        if (request === latest) setLoads((n) => n + 1);
      });
  };
  createEffect(on(today, reload));

  // The plan follows the time of day: a block that has ended is not in it any more.
  if (now) {
    let seen = untrack(now);
    createEffect(
      on(
        now,
        (current) => {
          const before = seen;
          seen = current;
          const day = dateOf(current);
          if (dateOf(before) !== day) return; // a new day reloads through `today`
          const [from, to] = [minutesOf(before), minutesOf(current)];
          const planBlockEnded = Object.values(plan.blocks).some((b) => b.date === day && b.end_min > from && b.end_min <= to);
          // A todo's block need not be open (so not in the plan): its end moves the todo to Carried over all the same.
          if (planBlockEnded || (state.groups && blockEndsBetween(state.groups, day, from, to))) reload();
        },
        { defer: true },
      ),
    );
  }
  // Time passed while the window was in the background.
  if (typeof window !== "undefined") {
    window.addEventListener("focus", reload);
    onCleanup(() => window.removeEventListener("focus", reload));
  }

  const trimmed = (fields: TaskFields): TaskFields => ({ ...fields, text: fields.text.trim() });

  /** The actions that have not finished; they never reject. */
  const inFlight = new Set<Promise<boolean>>();

  /** Run an api call, show its error, and read the lists again either way. */
  const attempt = (call: () => Promise<unknown>): Promise<boolean> => {
    const action = (async () => {
      let ok = true;
      setActionError(null);
      try {
        await call();
      } catch (e) {
        ok = false;
        setActionError(normalizeError(e).message);
      }
      reload();
      return ok;
    })();
    inFlight.add(action);
    void action.then(() => inFlight.delete(action));
    return action;
  };

  const applyFill = async (assignments: readonly Assignment[]): Promise<boolean> => {
    if (assignments.length === 0) return false;
    return await attempt(async () => {
      // Plain copies: the proposals of the plan are store proxies.
      const applied = await api.applyFill(assignments.map((a) => ({ ...a })));
      const message = appliedMessage(applied, assignments.length);
      // Linking is a recorded step; proposals the plan no longer had record none (`undo_step` is null).
      if (message) announceChange(toasts, message, applied.undo_step);
    });
  };

  return {
    groups: () => state.groups,
    asOf,
    threshold,
    thresholdError,
    setThreshold: async (minutes) => {
      const change = ++thresholdChanges;
      const before = threshold();
      setThresholdSignal(minutes);
      setThresholdError(null);
      let saved = true;
      try {
        await api.setTodoSplitThreshold(minutes);
      } catch (e) {
        saved = false;
        if (change === thresholdChanges) {
          setThresholdSignal(before);
          setThresholdError(`Could not save the split threshold: ${normalizeError(e).message}`);
        }
      }
      // A read that began before the write may carry the old value: the newest read wins.
      void refreshSettings();
      return saved;
    },
    collapse,
    reveal: (id) => {
      if (state.groups) collapse.expandAll(ancestorIds(state.groups, id));
    },
    openCount: () => state.groups?.open_count ?? 0,
    error: () => actionError() ?? loadError() ?? planError(),
    loads,
    reload,
    idle: async () => {
      while (inFlight.size > 0) await Promise.all(inFlight);
    },
    add: async (text) => {
      const trimmed = text.trim();
      if (trimmed === "") return false;
      return await attempt(async () => {
        const added = await api.addTaskLine(trimmed, null, null);
        if (added.warnings.length > 0) toasts?.show(added.warnings.join(" · "));
      });
    },
    setDone: (id, done) => attempt(() => api.setTodoDone(id, done)),
    assignmentFor: (id) => plan.byTodo[id],
    unplacedFor: (id) => plan.reasons[id],
    assignments: () => plan.assignments,
    unplaced: () => plan.unplaced,
    blockFor: (itemId, date) => plan.blocks[occurrenceKey(itemId, date)],
    hasBlocks: () => Object.keys(plan.blocks).length > 0,
    proposedFor: (itemId, date) => plan.assignments.filter((a) => a.item_id === itemId && a.date === date),
    proposedCount: (itemId, date) => proposedCounts().get(occurrenceKey(itemId, date)) ?? 0,
    applyFill,
    accept: (a) => applyFill([a]),
    skip: (todoId, itemId, date) => attempt(() => api.skipFill(todoId, itemId, date)),
    unlink: (id) => attempt(() => api.unlinkTodo(id)),
    update: async (id, fields) => {
      const clean = trimmed(fields);
      return clean.text !== "" && (await attempt(() => api.updateTask(id, clean)));
    },
    addChild: async (parentId, fields) => {
      const clean = trimmed(fields);
      if (clean.text === "") return false;
      return await attempt(() => api.addTask(clean, parentId, null));
    },
    move: async (id, parentId) => {
      const moved = await attempt(() => api.setTodoParent(id, parentId));
      await reading;
      return moved;
    },
    remove: (id) => attempt(() => api.deleteTodo(id)),
    clearDone: () => attempt(() => api.clearDoneTodos()),
  };
}
