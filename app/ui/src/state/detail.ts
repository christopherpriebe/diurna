/**
 * The item detail panel as the rest of the app sees it: the selection, the
 * stored item and what is logged for it, the scope of the next edit, and every
 * action on them. {@link createDetail} wires the pieces:
 *
 * - `detailPanel` holds the selection and load state (which occurrence is
 *   shown, the stored item, the logged actual and notes, scope, error, focus)
 *   and how to move it. Its overview describes the state model.
 * - `detailQueue` runs the actions one after another and settles their
 *   results on the panel, with the rules for a user who moves on mid-action.
 * - `detailNext` is what an action asks to show next and how that is settled
 *   against the stored item.
 * - `detailFields` holds the plugin-field actions (which day a value belongs to,
 *   how a refused value is told from a failed action).
 * - This module defines the other actions: for each, the api call and
 *   what to show afterwards. It also lets the rest of the app borrow the
 *   queue for something that must not overlap them ({@link Detail.exclusive},
 *   used by undo) and re-check the selection after the data changed
 *   underneath it ({@link Detail.refresh}).
 *
 * The input side of the same problem (what a field may overwrite or commit)
 * is described in `CommitInput`.
 *
 * @module
 */
import type { Accessor } from "solid-js";
import {
  type Api,
  type Assignment,
  type FieldValue,
  type Item,
  type ItemEdit,
  type Phase,
  type Proposal,
  type Rule,
  type Scope,
  type Span,
  type TaskFields,
  normalizeError,
} from "../lib/api";
import type { DateString, Minutes } from "../lib/dates";
import { resolveActual } from "../lib/actual";
import { previousNightSpan } from "../lib/nights";
import { durationUntil } from "../lib/timeInput";
import { appliedMessage } from "../lib/todoFill";
import { typeChangedMessage } from "../lib/typeChange";
import { BLOCK_OPEN_KEY, CORE_PLUGIN_ID } from "../lib/todos";
import { type FieldWrite, type PlanLevel, createFieldActions } from "./detailFields";
import { type Next, revalidate, stay } from "./detailNext";
import { type Logged, type OpenOptions, type Selection, createPanelState } from "./detailPanel";
import { createActionQueue } from "./detailQueue";
import type { RunningTimer } from "../lib/running";
import type { NightQuery, NightTarget, Nights } from "./nights";
import type { RangeData } from "./rangeData";
import type { Toasts } from "./toasts";
import type { ViewState } from "./view";

export type { Logged, OpenOptions, Selection } from "./detailPanel";
export { type FieldWrite, type PlanLevel, invalidMessage } from "./detailFields";

/** Which note {@link Detail.setNote} writes: the item's (or series') own, or the one for the selected day of a series. */
export type NoteKind = "item" | "day";

/** The selection and every action of the item detail panel. */
export interface Detail {
  /** The occurrence shown in the panel, or `null` when the panel is closed. */
  selection: Accessor<Selection | null>;
  /** `id@date` of the selection, for the grids to highlight, or `null`. */
  selectedKey: Accessor<string | null>;
  /** The stored item (or series) of the selection; `null` while it loads. */
  item: Accessor<Item | null>;
  /** The actual and notes of the selection; `null` while they load. */
  logged: Accessor<Logged | null>;
  /** Which occurrences of a series the next edit reaches; resets to `this` on a new selection. */
  scope: Accessor<Scope>;
  /** Choose the scope of the next edits. */
  setScope: (scope: Scope) => void;
  /** Message of the latest failed action, or `null`. */
  error: Accessor<string | null>;
  /** Whether focus should move into the panel; the panel clears it with {@link Detail.focusHandled} once it has. */
  focusPending: Accessor<boolean>;
  /** Called by the panel after it moved focus. */
  focusHandled: () => void;
  /** Open an occurrence (a click on an item, or a new quick-add); resets the scope if it differs from the current one. */
  open: (itemId: string, date: DateString, options?: OpenOptions) => void;
  /** Close the panel and give focus back to the item it was opened from. */
  close: () => void;
  /**
   * Run `task` alone on the panel's action queue: after the actions queued
   * before it have finished, with the ones queued meanwhile held back until it
   * has. Resolves to what `task` returns, or rejects with its error. It does
   * not matter which occurrence is shown; moving on does not drop it.
   */
  exclusive: <T>(task: () => Promise<T>) => Promise<T>;
  /**
   * Check the selection against the stored data after something else changed
   * it (an undo), and show what is there now: the item read again; a one-off
   * on its own (possibly different) day, which the view follows; a series on
   * the selected day if that is still an occurrence, else on its first real
   * one; the panel closes, with focus on the calendar, if the item is gone or
   * has no occurrence. A closed panel stays closed, and a user who moved on
   * meanwhile is left where they went.
   */
  refresh: () => Promise<void>;
  /** Rename. Resolves to whether the api accepted it. */
  rename: (title: string) => Promise<boolean>;
  /**
   * Convert the occurrence to another item type with the chosen scope (D65).
   * `label` is the new type's name and `night` whether it is a night (a
   * background-layer type), for the toast that says what happened ("Changed to
   * Sleep · filed under Mon 12 · 2 todos back in the pool"). The panel then
   * shows the item the backend returned, on its date.
   */
  setType: (typeId: string, label: string, night: boolean) => Promise<boolean>;
  /** Move to another day: the series start with scope `all`, else this occurrence. */
  setDate: (date: DateString) => Promise<boolean>;
  /** Change the planned start (minutes from midnight); the duration stays. */
  setStart: (minutes: number) => Promise<boolean>;
  /** Change the end, given as minutes from midnight; an end at or before the start wraps to the next day. */
  setEnd: (minutes: number) => Promise<boolean>;
  /** Change the repeat rule; `null` ends the series as a one-off on this day. */
  setRepeat: (rule: Rule | null) => Promise<boolean>;
  /** Set or clear (`null`) the last day of the series. */
  setUntil: (date: DateString | null) => Promise<boolean>;
  /** Skip this day of a series. */
  skip: () => Promise<boolean>;
  /** Undo the changes of a detached copy, back into its series. */
  restore: () => Promise<boolean>;
  /** Copy this occurrence to another day as a one-off and show the copy. */
  duplicate: (target: DateString) => Promise<boolean>;
  /** Delete the item, or the whole series. */
  remove: () => Promise<boolean>;
  /**
   * Log what happened from two typed clock times (minutes from midnight): the
   * start snaps to the day closest to the planned start and the end wraps
   * forward (see `resolveActual`). Stops a timer running on this occurrence.
   */
  setActual: (start: number, end: number) => Promise<boolean>;
  /**
   * What to tell the user about a start typed now (a clock time in minutes
   * from midnight) for the shown night (D52): that it logs last night ("Logs
   * to the night of Mon 12"), or that last night is logged and this would be
   * after now. `null` when there is nothing to say (also for a night that
   * already has an actual: that edit is about this night).
   */
  startNote: (start: Minutes) => string | null;
  /** Remove the logged actual of this occurrence. */
  clearActual: () => Promise<boolean>;
  /**
   * Last night's running timer when Start now on the shown night (tonight's, in
   * the small hours) would stop it and split one night over two dates (D52), else
   * `null`. Start now then does nothing; the panel offers last night instead.
   */
  lastNightTimer: () => RunningTimer | null;
  /** The note for the actual the shown night has when it is an early start after now and last night is open (D52), or `null`. */
  afterNowNote: () => string | null;
  /**
   * Start the timer on this occurrence; the backend stops any other timer.
   * Started on tonight's night in the small hours it runs on last night when
   * that has no actual (D52), and the panel shows last night.
   */
  startTimer: () => Promise<boolean>;
  /** Stop the timer and log its actual. */
  stopTimer: () => Promise<boolean>;
  /**
   * Save a note; a blank body removes it. `day` is the note of the selected
   * day of a repeating item; on an item that does not repeat (for example the
   * copy a This-day edit detached, which took over the day's note) it is the
   * item note.
   */
  setNote: (kind: NoteKind, body: string) => Promise<boolean>;
  /**
   * Write a plugin field of this occurrence. An actual-phase value belongs to
   * the day; a plan-phase value of a repeating item goes to the series with
   * scope `all` and to this day otherwise (a one-off writes on its own day,
   * D23). Scope `future` has no meaning for a field (it would have to split
   * the series), so it is refused. See {@link FieldWrite} for the answer.
   */
  setPluginField: (plugin: string, key: string, phase: Phase, value: FieldValue) => Promise<FieldWrite>;
  /**
   * Remove a plugin field value: in the current scope (as {@link Detail.setPluginField}
   * writes), or with `from: "day"` this day's own value of a repeating item,
   * which brings the series value back.
   */
  clearPluginField: (plugin: string, key: string, phase: Phase, from?: "scope" | "day") => Promise<FieldWrite>;
  /** Add a todo linked to this occurrence ("Add a todo to this block"). A blank text is ignored (resolves to `false`). */
  addBlockTodo: (text: string) => Promise<boolean>;
  /** Link an existing todo (from the inbox) to this occurrence. */
  assignTodo: (todoId: string) => Promise<boolean>;
  /**
   * Accept a proposal of this occurrence (✓): link the todo, if the backend's
   * fresh plan still proposes it. A stale one is left alone and a toast says
   * so ("That block no longer has room"). Resolves to whether the call worked.
   */
  acceptTodoFill: (assignment: Assignment) => Promise<boolean>;
  /** Answer "Not in this block" for a proposal of this occurrence: the fill offers the todo another block. */
  skipTodoFill: (todoId: string) => Promise<boolean>;
  /**
   * Switch "Fill this block with todos" (the `open` plan field of `core/block`).
   * `at: "series"` writes the series' value of a repeating item (a one-off
   * has only its own); `"day"` the shown day's own value. Resolves to how the
   * write went (a refused one carries the reason, see `invalidMessage`).
   */
  setBlockOpen: (open: boolean, at: PlanLevel) => Promise<FieldWrite>;
  /** Drop this day's own `open` value of a repeating item, so the series' value counts again. Resolves like {@link Detail.setBlockOpen}. */
  clearBlockOpenDay: () => Promise<FieldWrite>;
  /** Mark a todo done or open again. */
  setTodoDone: (todoId: string, done: boolean) => Promise<boolean>;
  /** Detach a todo from its block, back to the inbox ("Remove"). */
  unlinkTodo: (todoId: string) => Promise<boolean>;
  /** Replace a todo's text, due date, priority and estimate with one call. A blank text is ignored (resolves to `false`). */
  updateTodo: (todoId: string, fields: TaskFields) => Promise<boolean>;
  /** Add a subtask under a todo. A blank text is ignored (resolves to `false`). */
  addTodoChild: (parentId: string, fields: TaskFields) => Promise<boolean>;
  /** Move a todo with its subtree under another (`null`: to the root); indent and outdent. */
  moveTodo: (todoId: string, parentId: string | null) => Promise<boolean>;
  /** Delete a todo (an undoable step). */
  deleteTodo: (todoId: string) => Promise<boolean>;
}

/** What the panel needs of the night rule (D52). */
export interface DetailNights extends Pick<Nights, "previous" | "note" | "timing" | "afterNow"> {
  /**
   * Accept a standing proposal, with `actual` logged in the same step.
   * Resolves to the id of the item it became, or `null` when it failed.
   */
  acceptGhost: (proposal: Proposal, actual: Span | null) => Promise<string | null>;
}

/**
 * The selection of the detail panel and the actions on it. Every action calls
 * the matching api command (edits with the chosen scope), reloads the visible
 * range, and keeps the selection on the item the command returned: a
 * `this`-scope edit of a series detaches a new item, so the id changes. The
 * stored item is read again after each action so the panel shows what the
 * backend holds. A failed action leaves the selection alone and sets
 * {@link Detail.error}.
 *
 * Actions run one after another, in the order given, on the selection they
 * were called for. Opening another occurrence or closing the panel drops the
 * edits still waiting, and the results of one already running only reload
 * the range (see `detailQueue`). Recording actions (actual, timer, notes) are
 * not dropped: they still run, on the occurrence they were called for (or the
 * one an earlier action re-selected it to), and only reload the range. The
 * todo actions of the "Todos for this block" section are recording actions
 * too: they write to the occurrence the user typed them for, so they wait
 * their turn behind the edits that may re-select it. `toasts` says what
 * accepting a proposal did.
 */
export function createDetail(
  api: Api,
  view: Pick<ViewState, "select">,
  data: Pick<RangeData, "reload">,
  nights?: DetailNights,
  toasts?: Pick<Toasts, "show">,
): Detail {
  const panel = createPanelState(api, view, data);
  const { perform, exclusive } = createActionQueue(api, panel, data);

  /** An edit of the selected occurrence with the scope chosen now. */
  const edit = (change: (current: Item) => ItemEdit) => {
    const sc = panel.scope();
    return perform(async (sel, current) => {
      const id = await api.editOccurrence(sel.itemId, sel.date, sc, change(current));
      return { itemId: id, date: sel.date, missing: "close" };
    });
  };

  const fields = createFieldActions(api, panel.scope, perform);

  /** The night rule's view of the occurrence `sel` (item `current`), which it only acts on when it is a night (D52). */
  const query = (sel: Selection, current: Item): NightQuery => ({
    date: sel.date,
    typeId: current.type_id,
    plannedStart: current.start_min,
    hasActual: panel.logged()?.actual != null,
  });

  /** {@link query} of the shown occurrence, or `null` when none is shown. */
  const shownNight = (): NightQuery | null => {
    const sel = panel.selection();
    const current = panel.item();
    return sel && current ? query(sel, current) : null;
  };

  /** The night before the shown one that a start at `typed` (`null`: now) belongs to, if any. */
  const previousNight = (sel: Selection, current: Item, typed: Minutes | null): NightTarget | null =>
    nights?.previous(query(sel, current), typed) ?? null;

  /**
   * The id of the item that last night, `target`, is: a stored night as it is,
   * a standing proposal once accepted (with `actual` logged in the same step).
   * `null` when accepting it failed.
   */
  const lastNightItem = async (target: NightTarget, actual: Span | null): Promise<string | null> =>
    target.kind === "stored" ? target.itemId : (await nights?.acceptGhost(target.proposal, actual)) || null;

  /** Where the panel goes once last night was acted on: it shows that night. */
  const showLastNight = (itemId: string, date: DateString): Next => ({ itemId, date, missing: "close", resetScope: true });

  return {
    selection: panel.selection,
    selectedKey: panel.selectedKey,
    item: panel.item,
    logged: panel.logged,
    scope: panel.scope,
    setScope: panel.setScope,
    error: panel.error,
    focusPending: panel.focusPending,
    focusHandled: panel.focusHandled,
    open: panel.open,
    close: panel.close,
    exclusive,
    refresh: async () => {
      const sel = panel.selection();
      if (!sel) return;
      const generation = panel.generation();
      try {
        const loaded = await api.getItem(sel.itemId);
        const target = loaded ? await revalidate(api, loaded, sel.date) : { item: null, date: sel.date };
        if (generation !== panel.generation()) return;
        if (target.item && target.date === sel.date) await panel.load(sel);
        else await panel.settle(sel, target, true);
      } catch (e) {
        if (generation === panel.generation()) panel.setError(normalizeError(e).message);
      }
    },
    rename: (title) => edit(() => ({ title })),
    setType: (typeId, label, night) => {
      const sc = panel.scope();
      return perform(async (sel) => {
        const done = await api.setItemType(sel.itemId, sel.date, sc, typeId);
        toasts?.show(typeChangedMessage(label, night, done));
        return { itemId: done.item_id, date: done.date, missing: "close" };
      });
    },
    setStart: (minutes) => edit(() => ({ start_min: minutes })),
    setEnd: (minutes) => edit((current) => ({ dur_min: durationUntil(current.start_min, minutes) })),
    setDate: (date) => {
      const sc = panel.scope();
      return perform(async (sel, current) => {
        if (current.recur && sc === "all") {
          await api.setSeriesStart(sel.itemId, date);
          return { itemId: sel.itemId, date: sel.date, missing: "first" };
        }
        const id = await api.moveOccurrence(sel.itemId, sel.date, date);
        return { itemId: id, date, missing: "close" };
      });
    },
    setRepeat: (rule) =>
      perform(async (sel) => {
        await api.setRecur(sel.itemId, sel.date, rule);
        return { itemId: sel.itemId, date: sel.date, missing: "first-or-keep" };
      }),
    setUntil: (date) =>
      perform(async (sel) => {
        await api.setUntil(sel.itemId, date);
        return { itemId: sel.itemId, date: sel.date, missing: "close" };
      }),
    skip: () =>
      perform(async (sel) => {
        await api.skip(sel.itemId, sel.date);
        return null;
      }),
    restore: () =>
      perform(async (sel) => {
        const ref = await api.restore(sel.itemId);
        return { itemId: ref.series_id, date: ref.date, missing: "close", resetScope: true };
      }),
    duplicate: (target) =>
      perform(async (sel) => {
        const id = await api.duplicate(sel.itemId, sel.date, target);
        return { itemId: id, date: target, missing: "close", resetScope: true };
      }),
    remove: () =>
      perform(async (sel) => {
        await api.deleteItem(sel.itemId);
        return null;
      }),
    setActual: (start, end) =>
      perform(async (sel, current) => {
        const target = previousNight(sel, current, start);
        if (target) {
          // The start is known to be the morning after last night's date: no nearest-frame snapping.
          const span = previousNightSpan(start, end);
          const itemId = await lastNightItem(target, span);
          if (itemId === null) return stay(sel);
          // An accepted proposal already carries the actual; a stored night gets it now.
          if (target.kind === "stored") await api.setActual(itemId, target.date, span.start, span.end);
          return showLastNight(itemId, target.date);
        }
        const span = resolveActual(start, end, current.start_min);
        await api.setActual(sel.itemId, sel.date, span.start, span.end);
        return stay(sel);
      }, true),
    startNote: (start) => {
      const night = shownNight();
      return night ? (nights?.note(night, start) ?? null) : null;
    },
    clearActual: () =>
      perform(async (sel) => {
        await api.clearActual(sel.itemId, sel.date);
        return stay(sel);
      }, true),
    lastNightTimer: () => {
      const night = shownNight();
      return night ? (nights?.timing(night) ?? null) : null;
    },
    afterNowNote: () => {
      const night = shownNight();
      const actual = panel.logged()?.actual;
      return night && actual ? (nights?.afterNow(night, actual.start) ?? null) : null;
    },
    startTimer: () =>
      perform(async (sel, current) => {
        // Last night is being timed: a second timer would stop it and split the night. Nothing to start.
        if (nights?.timing(query(sel, current))) return stay(sel);
        const target = previousNight(sel, current, null);
        if (target) {
          const itemId = await lastNightItem(target, null);
          if (itemId === null) return stay(sel);
          await api.startTimer(itemId, target.date);
          return showLastNight(itemId, target.date);
        }
        await api.startTimer(sel.itemId, sel.date);
        return stay(sel);
      }, true),
    stopTimer: () =>
      perform(async (sel) => {
        await api.stopTimer(sel.itemId);
        return stay(sel);
      }, true),
    setNote: (kind, body) =>
      perform(async (sel, current) => {
        // A day note of an item that does not repeat is its item note: the copy a This-day edit detached took over the day's note.
        const day = kind === "day" && current.recur ? sel.date : null;
        if (body.trim() === "") await api.clearNote(sel.itemId, day);
        else await api.setNote(sel.itemId, day, body);
        return stay(sel);
      }, true),
    setPluginField: fields.setPluginField,
    clearPluginField: fields.clearPluginField,
    addBlockTodo: (text) => {
      const trimmed = text.trim();
      if (trimmed === "") return Promise.resolve(false);
      return perform(async (sel) => {
        const added = await api.addTaskLine(trimmed, null, { item_id: sel.itemId, date: sel.date });
        if (added.warnings.length > 0) toasts?.show(added.warnings.join(" · "));
        return stay(sel);
      }, true);
    },
    assignTodo: (todoId) =>
      perform(async (sel) => {
        await api.linkTodo(todoId, sel.itemId, sel.date);
        return stay(sel);
      }, true),
    acceptTodoFill: (assignment) =>
      perform(async (sel) => {
        // The backend checks the proposal against a fresh plan: a stale one is skipped, not linked.
        const applied = await api.applyFill([{ ...assignment }]);
        const message = appliedMessage(applied, 1);
        if (message) toasts?.show(message);
        return stay(sel);
      }, true),
    skipTodoFill: (todoId) =>
      perform(async (sel) => {
        await api.skipFill(todoId, sel.itemId, sel.date);
        return stay(sel);
      }, true),
    setBlockOpen: (open, at) => fields.setPlanField(CORE_PLUGIN_ID, BLOCK_OPEN_KEY, { flag: open }, at),
    clearBlockOpenDay: () => fields.clearPluginField(CORE_PLUGIN_ID, BLOCK_OPEN_KEY, "plan", "day"),
    setTodoDone: (todoId, done) =>
      perform(async (sel) => {
        await api.setTodoDone(todoId, done);
        return stay(sel);
      }, true),
    unlinkTodo: (todoId) =>
      perform(async (sel) => {
        await api.unlinkTodo(todoId);
        return stay(sel);
      }, true),
    updateTodo: (todoId, fields) => {
      const clean = { ...fields, text: fields.text.trim() };
      if (clean.text === "") return Promise.resolve(false);
      return perform(async (sel) => {
        await api.updateTask(todoId, clean);
        return stay(sel);
      }, true);
    },
    addTodoChild: (parentId, fields) => {
      const clean = { ...fields, text: fields.text.trim() };
      if (clean.text === "") return Promise.resolve(false);
      return perform(async (sel) => {
        await api.addTask(clean, parentId, null);
        return stay(sel);
      }, true);
    },
    moveTodo: (todoId, parentId) =>
      perform(async (sel) => {
        await api.setTodoParent(todoId, parentId);
        return stay(sel);
      }, true),
    deleteTodo: (todoId) =>
      perform(async (sel) => {
        await api.deleteTodo(todoId);
        return stay(sel);
      }, true),
  };
}
