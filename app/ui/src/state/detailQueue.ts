/**
 * The action queue of the item detail panel: runs the panel's actions one
 * after another and settles each result on the panel (see `detailPanel`).
 *
 * ## Ordering and moving on
 *
 * - `queue` is the tail of a promise chain. Each action reads the selection
 *   and item when its turn comes, not when it was called, so it sees what the
 *   earlier actions left behind (a detached copy, a split series).
 * - An action remembers the panel's `generation` from when it was called. If
 *   it has changed by the time the action runs or finishes, the user has
 *   moved on: the action no longer touches the selection, scope or error (one
 *   that already changed something still reloads the range).
 * - The recording actions (actual, timer, notes) are queued with `keep`:
 *   dropping them would lose what the user entered, so if the user moved on
 *   first they run on the occurrence and item captured when they were called.
 *   If an earlier action re-selected that occurrence in between, they follow
 *   it (see {@link createReselections}).
 * - {@link ActionQueue.exclusive} puts a task of another kind into the same
 *   line (undo): it waits for the actions before it and holds back those
 *   after it, but belongs to no selection, so moving on does not drop it.
 *
 * @module
 */
import { type Api, type Item, normalizeError } from "../lib/api";
import { occurrenceKey } from "../lib/detailLabel";
import { type Next, resolveNext } from "./detailNext";
import { type PanelState, type Selection, sameOccurrence } from "./detailPanel";
import type { RangeData } from "./rangeData";

/**
 * One action: calls the api for the occurrence and item it is given, and says
 * what to show next (`null` closes the panel). Rejects when the api refuses.
 */
export type Step = (sel: Selection, current: Item) => Promise<Next | null>;

/** The panel state the queue reads and settles results on. */
export type QueuePanel = Pick<
  PanelState,
  "selection" | "item" | "generation" | "setError" | "load" | "settle" | "settleGone" | "settleUnread"
>;

/** The queue of panel actions. */
export interface ActionQueue {
  /**
   * Queue `step` behind the earlier actions. It runs on the selection and
   * item as they are then, unless the generation changed first, which drops
   * it. Resolves to whether the api call went through.
   *
   * With `keep` the action is something the user already did, such as a note
   * typed or a timer started, which must not be lost because they moved on:
   * if the generation changed first, it runs on the occurrence and item that
   * were shown when it was called, and its result only reloads the range. An
   * error it ends in is shown even then, since nothing else would tell.
   */
  perform: (step: Step, keep?: boolean) => Promise<boolean>;
  /**
   * Queue `task` behind the earlier actions and hold back the later ones
   * until it has finished: for something that must not overlap any panel
   * action, such as an undo. Resolves to what `task` returns (or rejects with
   * its error; the queue goes on either way). Unlike an action it is not
   * tied to the selection, so moving on does not drop it.
   */
  exclusive: <T>(task: () => Promise<T>) => Promise<T>;
}

/** The occurrence and item an action was called for, kept for a `keep` action. */
interface Captured {
  sel: Selection;
  current: Item;
}

/**
 * Where earlier actions took the panel from an occurrence: a This-day edit
 * detaches a copy, a series split or a duplicate shows another item, a
 * restore goes back. A `keep` action queued for the old occurrence follows
 * these, whether or not the user has moved on since.
 */
export interface Reselections {
  /** Note that an action took the panel from `from` to `to`. */
  remember: (from: Selection, to: Selection) => void;
  /** Where `sel` ended up after the actions that re-selected it (`sel` itself if none did). */
  follow: (sel: Selection) => Selection;
  /** Forget everything; the queue is idle, so no step is left that could follow. */
  clear: () => void;
}

/** Create an empty {@link Reselections}. */
export function createReselections(): Reselections {
  const moved = new Map<string, Selection>();
  const keyOf = (sel: Selection) => occurrenceKey(sel.itemId, sel.date);
  const follow = (sel: Selection): Selection => {
    const next = moved.get(keyOf(sel));
    return next ? follow(next) : sel;
  };
  return {
    remember(from, to) {
      if (sameOccurrence(from, to)) return;
      // `to` is where the panel is now, so it has no way on yet: an older step away from it
      // (a restore undoing a detach) must not leave a cycle behind.
      moved.delete(keyOf(to));
      moved.set(keyOf(from), { itemId: to.itemId, date: to.date });
    },
    follow,
    clear: () => moved.clear(),
  };
}

/**
 * Create the queue for `panel`. Every action calls its api step, reloads the
 * visible range through `data` and settles the panel on the item the step
 * named; a refused step shows the error and reads the stored item again.
 */
export function createActionQueue(api: Api, panel: QueuePanel, data: Pick<RangeData, "reload">): ActionQueue {
  const reselections = createReselections();
  let queue: Promise<unknown> = Promise.resolve();
  /** Tasks queued or running; the reselections are forgotten when it drops to zero. */
  let pending = 0;

  /** Run `task` once the earlier ones have finished, whether they worked or not. */
  const enqueue = <T>(task: () => Promise<T>): Promise<T> => {
    pending++;
    const result = queue.then(task);
    queue = result.catch(() => undefined);
    void queue.then(() => {
      if (--pending === 0) reselections.clear();
    });
    return result;
  };

  const perform = (step: Step, keep = false): Promise<boolean> => {
    const gen = panel.generation();
    const captured = keep ? shownNow() : null;
    return enqueue(() => runAction(gen, step, captured));
  };

  /** The occurrence and item as the panel shows them now, if it shows both. */
  const shownNow = (): Captured | null => {
    const sel = panel.selection();
    const current = panel.item();
    return sel && current ? { sel, current } : null;
  };

  /**
   * Where a `keep` action runs once the user has moved on: the occurrence it
   * was called for, or the one an earlier action re-selected it to (`null` if
   * that item is gone). Rejects when the item cannot be read.
   */
  const capturedTarget = async (captured: Captured): Promise<Captured | null> => {
    const sel = reselections.follow(captured.sel);
    if (sameOccurrence(sel, captured.sel)) return captured;
    const current = await api.getItem(sel.itemId);
    return current ? { sel, current } : null;
  };

  const runAction = async (gen: number, step: Step, captured: Captured | null): Promise<boolean> => {
    const moved = gen !== panel.generation();
    if (moved && !captured) return false;
    let run: Captured | null;
    if (moved && captured) {
      try {
        run = await capturedTarget(captured);
      } catch (e) {
        panel.setError(normalizeError(e).message);
        return false;
      }
    } else {
      run = shownNow();
    }
    if (!run) return false;
    const { sel, current } = run;
    if (!moved) panel.setError(null);
    let next: Next | null;
    try {
      next = await step(sel, current);
    } catch (e) {
      // The api refused, so nothing changed: show the stored values again.
      if (gen !== panel.generation()) {
        if (captured) panel.setError(normalizeError(e).message);
        return false;
      }
      panel.setError(normalizeError(e).message);
      await panel.load(sel);
      return false;
    }
    try {
      await showResult(gen, sel, next);
    } catch (e) {
      // The change was made even though showing it failed.
      data.reload();
      if (gen !== panel.generation()) return true;
      panel.setError(normalizeError(e).message);
      if (next) {
        const shown = { itemId: next.itemId, date: next.date };
        reselections.remember(sel, shown);
        await panel.settleUnread(sel, shown, next.resetScope === true);
      } else {
        await panel.load(sel);
      }
    }
    return true;
  };

  /** Reload the range and settle the panel on what the finished action says to show. */
  const showResult = async (gen: number, sel: Selection, next: Next | null): Promise<void> => {
    if (gen !== panel.generation()) {
      data.reload(); // the user moved on; the change still shows in the range
      if (next) reselections.remember(sel, next);
      return;
    }
    if (!next) {
      panel.settleGone();
      return;
    }
    const resolved = await resolveNext(api, next);
    if (gen !== panel.generation()) {
      data.reload();
      reselections.remember(sel, next);
      return;
    }
    if (resolved.item) reselections.remember(sel, { itemId: resolved.item.id, date: resolved.date });
    await panel.settle(sel, resolved, next.resetScope === true, next.hadFocus);
  };

  return { perform, exclusive: enqueue };
}
