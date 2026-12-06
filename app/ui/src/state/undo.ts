/**
 * Undo (⌘Z): ask the backend to revert the latest change, bring the screen up
 * to date and say what happened in a toast.
 *
 * ## Ordering
 *
 * The backend undoes the latest *recorded* change, so an action still in
 * flight would be skipped: undo first waits for the sidebar's todo writes
 * (`todosIdle`), then runs as an exclusive step of the detail panel's action
 * queue (`exclusive`). That puts it after every panel action queued before it
 * and holds back those queued meanwhile, so none starts between the revert
 * and the panel's refresh. A second call while one runs is ignored.
 *
 * ## After the revert
 *
 * The visible range and the todo lists reload (`reloadCalendar`), a toast
 * names what was undone, and the panel checks its selection against the
 * stored data (`refreshPanel`): the revert may have changed, moved or removed
 * the item it shows.
 *
 * ## The Undo button of a toast
 *
 * A toast that announces a change offers "Undo" ({@link Undo.announce}).
 * Undo reverts the latest recorded step and the step labels are generic
 * ("Edit item"), so the toast names its change by the step *id*: the result
 * of the change carries it (`undo_step`, null if the change recorded no step,
 * and then there is no button), and the button calls `undo_step(id)`, which
 * the backend refuses (`undo_superseded`, D87) when a later change has been
 * recorded since. The refusal says so in a neutral
 * toast and changes nothing; the button never reverts something else than
 * the change it was shown for. A success goes through the same ordering and
 * the same follow-up as ⌘Z, and takes the Undo button off every toast.
 *
 * ## A change from the command line
 *
 * When the step an undo reverts is the one the last `data:changed` event named
 * as the newest (`outsideStep`), the toast says "Undid: <label> (from the
 * command line)" (D106). Nothing else is different: the command line's step
 * is undone like any other, from the app's one history.
 *
 * @module
 */
import { type Api, normalizeError } from "../lib/api";
import type { OccurrenceRef, Toasts } from "./toasts";

/** Said when the Undo button of a toast is refused because a later change was recorded since (D87). */
export const LATER_CHANGE_MESSAGE = "Can't undo that from here: a later change came first. ⌘Z undoes step by step.";

/** What undo needs from the rest of the app. */
export interface UndoTargets {
  /** Reload the visible range and the todo lists; with a promise, it settles when the calendar's data has landed. */
  reloadCalendar: () => Promise<unknown> | void;
  /** Resolves once the sidebar's todo writes in flight have landed. */
  todosIdle: () => Promise<void>;
  /**
   * Run a task alone on the panel's action queue: after the actions queued
   * before it, and with later ones held back until it is done. Undo runs in
   * it, so it reverts the result of the actions before it and not the step
   * before, and no panel action starts between the revert and the refresh.
   */
  exclusive: <T>(task: () => Promise<T>) => Promise<T>;
  /** Check the panel's selection against the stored data (an undo can change, move or remove its item). */
  refreshPanel: () => Promise<void>;
  /**
   * The newest undo step when the last change from outside (the command line) arrived, or `null` (D106). An undo that
   * reverts exactly that step says it was the command line's change. Optional: without it nothing is annotated.
   */
  outsideStep?: () => number | null;
  /**
   * Told the id of each undo step the app itself made or reverted, so that the command line's step can be told from them (D106).
   * Optional: without it every step an event names counts as the command line's.
   */
  ownStep?: (id: number) => void;
  /** Where the outcome is announced; `show` takes the Undo action of {@link Undo.announce}, and an undo takes the actions off the toasts still up. */
  toasts: Pick<Toasts, "show" | "clearActions">;
}

/** The undo action. */
export interface Undo {
  /**
   * Revert the latest change. Success reloads the calendar and the panel and
   * shows "Undid: <label>"; nothing to undo shows "Nothing to undo"; a
   * failure (a step that cannot be replayed is discarded by the backend)
   * shows an error toast and leaves the screen as it is. Calls do not
   * overlap: one made while an undo is running is ignored (a held key is
   * stopped earlier, in `useShortcuts`, which drops auto-repeat).
   */
  run: () => Promise<void>;
  /**
   * Show `message` for a change that recorded the undo step `step` (the
   * `undo_step` of its result), with an "Undo" button that reverts exactly
   * that step (see the module overview). `restores` is the occurrence the undo brings back: after a keyboard press of the
   * button, focus goes to its box once the reloaded calendar shows it (D109).
   */
  announce: (message: string, step: number, restores?: OccurrenceRef) => void;
}

/**
 * Create the undo action over `api`; `targets` connects it to the rest of the
 * app (see the module overview for the order in which they are used).
 */
export function createUndo(api: Api, targets: UndoTargets): Undo {
  let running = false;
  /** The latest reload of the calendar after a revert, which the Undo button's promise waits for. */
  let landed: Promise<unknown> | void;

  /** Bring the screen up to date after a revert and say what was undone. */
  const afterRevert = async (undone: { id: number; label: string }): Promise<void> => {
    landed = targets.reloadCalendar();
    // Every Undo button on screen is out of date now: the step each named is gone or no longer the newest.
    targets.toasts.clearActions();
    // The step the command line made last (D106): the one who undoes it should know it was not their own.
    const outside = undone.id === targets.outsideStep?.();
    targets.ownStep?.(undone.id);
    targets.toasts.show(outside ? `Undid: ${undone.label} (from the command line)` : `Undid: ${undone.label}`);
    await targets.refreshPanel();
  };

  /** Ask the backend to revert and bring the screen up to date. Rejects when the backend refuses. */
  const revert = async (): Promise<void> => {
    const undone = await api.undo();
    if (!undone) return targets.toasts.show("Nothing to undo");
    await afterRevert(undone);
  };

  /**
   * Run `revertNow` the way every undo runs: not while another is running, after the sidebar's todo writes, as an exclusive step of the panel's queue.
   * A failure is shown as a toast: a step refused as superseded in the neutral tone, anything else as an error.
   */
  const attempt = async (revertNow: () => Promise<void>): Promise<void> => {
    if (running) return;
    running = true;
    try {
      await targets.todosIdle();
      await targets.exclusive(revertNow);
    } catch (e) {
      const error = normalizeError(e);
      if (error.code === "undo_superseded") return targets.toasts.show(LATER_CHANGE_MESSAGE);
      // The message of an undo_failed already says what could not be undone.
      const message = error.code === "undo_failed" ? error.message : `Could not undo: ${error.message}`;
      targets.toasts.show(message, "danger");
    } finally {
      running = false;
    }
  };

  return {
    run: () => attempt(revert),
    announce: (message, step, restores) => {
      targets.ownStep?.(step);
      targets.toasts.show(message, "neutral", {
        label: "Undo",
        restores,
        run: () => {
          // A press during another undo is not lost: the toast stays for another press.
          if (running) return false;
          // The promise settles when the revert is done and the calendar has reloaded, so the toast can place the focus it leaves.
          return attempt(async () => {
            const undone = await api.undoStep(step);
            await afterRevert(undone);
          }).then(() => landed);
        },
      });
    },
  };
}
