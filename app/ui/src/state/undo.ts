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
 * @module
 */
import { type Api, normalizeError } from "../lib/api";
import type { Toasts } from "./toasts";

/** What undo needs from the rest of the app. */
export interface UndoTargets {
  /** Reload the visible range and the todo lists. */
  reloadCalendar: () => void;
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
  /** Where the outcome is announced. */
  toasts: Pick<Toasts, "show">;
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
}

/**
 * Create the undo action over `api`; `targets` connects it to the rest of the
 * app (see the module overview for the order in which they are used).
 */
export function createUndo(api: Api, targets: UndoTargets): Undo {
  let running = false;

  /** Ask the backend to revert and bring the screen up to date. Rejects when the backend refuses. */
  const revert = async (): Promise<void> => {
    const undone = await api.undo();
    if (!undone) return targets.toasts.show("Nothing to undo");
    targets.reloadCalendar();
    targets.toasts.show(`Undid: ${undone.label}`);
    await targets.refreshPanel();
  };

  return {
    run: async () => {
      if (running) return;
      running = true;
      try {
        await targets.todosIdle();
        await targets.exclusive(revert);
      } catch (e) {
        const error = normalizeError(e);
        // The message of an undo_failed already says what could not be undone.
        const message = error.code === "undo_failed" ? error.message : `Could not undo: ${error.message}`;
        targets.toasts.show(message, "danger");
      } finally {
        running = false;
      }
    },
  };
}
