/**
 * What happens when an item box is dropped on the time grid (D101): one call
 * to the backend for the whole drag, then the change is announced and the
 * screen follows it. Moving and resizing (from the bottom edge, or from the top edge with start and duration in the one call) take the same path as the keyboard's
 * nudge (D92): the scope is `this`, so an occurrence of a series becomes a
 * one-off copy; the planned times change and an actual stays as logged; the
 * toast offers Undo for exactly the step the change recorded (D87).
 *
 * A move to another day is the same one call with the new date (D102), so it
 * is one undo step and its toast has Undo too. A drag of an item chip across the month view's cells (D123) is the
 * same drop; a move of a week or more names the date in the toast.
 *
 * @module
 */
import { type Api, normalizeError } from "../lib/api";
import { type DateString, addDays } from "../lib/dates";
import { focusReplacement, occurrenceHasFocus } from "../lib/focus";
import type { DragKind, DragOutcome, DragPlan } from "../lib/itemDrag";
import { movedMessage, resizedMessage, resizedToMessage } from "../lib/nudge";
import type { Detail } from "./detail";
import { type ChangeToasts, announceChange } from "./toasts";

/** From this many days away a move's toast names the date and not only the weekday (D123). */
const FAR_MOVE_DAYS = 7;

/** An item box dropped somewhere new: what it was, what it is now. */
export interface GridDrop {
  /** The dragged item (the series id for an occurrence of a series). */
  itemId: string;
  /** The date of the occurrence that was dragged. */
  date: DateString;
  /** Its title, for the toast. */
  title: string;
  /** Moved, or resized from the bottom edge (the end) or the top edge (the start). */
  kind: DragKind;
  /** The planned span before the drag. */
  plan: DragPlan;
  /** What the drag made of it; only called with a change. */
  outcome: DragOutcome;
}

/** What the drop needs from the rest of the app. */
export interface GridEditTargets {
  /** The panel: its queue (the drop waits for its actions and holds back later ones), its selection, and how to show an occurrence. */
  detail: Pick<Detail, "exclusive" | "selection" | "open">;
  /** Reload the calendar (and the todo lists a move of a task block can change); with a promise, it settles when the data has landed. */
  reload: () => Promise<unknown> | void;
  /** Where the outcome is said; with `announce` a change gets an Undo button. */
  toasts: ChangeToasts;
}

/**
 * Create the drop handler. It runs as an exclusive step of the panel's queue, so it does not overlap the panel's
 * own actions or an undo. Afterwards the calendar reloads, and a panel that is still showing the dragged occurrence
 * follows it (to the copy a series occurrence became, or to the new day); a panel the user has since pointed at
 * something else is left alone. A refusal shows as a toast and the calendar reloads, so the box goes back to what is
 * stored. Resolves to whether the change was made, once the reloaded calendar has landed: the grid keeps its preview
 * until then, so the box does not show its old place for a moment. If the dragged box had focus, focus follows the
 * occurrence to the box that replaces it (D109). The wait for the reload is outside the panel's
 * queue, which a slow load must not hold up.
 */
export function createGridEdit(api: Api, targets: GridEditTargets): (drop: GridDrop) => Promise<boolean> {
  const { detail, reload, toasts } = targets;

  /** Make the change and announce it; returns the item that now holds the occurrence. */
  const apply = async (drop: GridDrop, newDate: DateString): Promise<string> => {
    const { outcome, plan } = drop;
    // What an Undo of the drop brings back: the occurrence where it was dragged from.
    const restores = { itemId: drop.itemId, date: drop.date };
    if (drop.kind === "resize-start") {
      // The start and the length that keeps the end where it was: one call, one undo step.
      const edit = { start_min: outcome.start, dur_min: outcome.duration };
      const done = await api.editOccurrence(drop.itemId, drop.date, "this", edit);
      const message = resizedToMessage(drop.title, outcome.start, outcome.start + outcome.duration, drop.date);
      announceChange(toasts, message, done.undo_step, restores);
      return done.item_id;
    }
    if (drop.kind === "resize") {
      const done = await api.editOccurrence(drop.itemId, drop.date, "this", { dur_min: outcome.duration });
      announceChange(toasts, resizedMessage(drop.title, outcome.duration), done.undo_step, restores);
      return done.item_id;
    }
    // Moving, with the new start if it changed, is one call and so one undo step (D102).
    const edit = outcome.start !== plan.start ? { start_min: outcome.start } : {};
    if (outcome.dateShift === 0) {
      const done = await api.editOccurrence(drop.itemId, drop.date, "this", edit);
      announceChange(toasts, movedMessage(drop.title, outcome.start), done.undo_step, restores);
      return done.item_id;
    }
    const done = await api.editOccurrence(drop.itemId, drop.date, "this", edit, newDate);
    announceChange(toasts, movedMessage(drop.title, outcome.start, newDate, Math.abs(outcome.dateShift) >= FAR_MOVE_DAYS), done.undo_step, restores);
    return done.item_id;
  };

  return async (drop) => {
    const reloaded: { landed?: Promise<unknown> | void; now?: { itemId: string; date: DateString } } = {};
    // The pressed box has focus (a click focuses a button); a series occurrence becomes a copy with a new id, and a move changes the day, so the box goes.
    const hadFocus = occurrenceHasFocus(drop.itemId, drop.date);
    const made = await detail.exclusive(async () => {
      const newDate = addDays(drop.date, drop.outcome.dateShift);
      try {
        const itemId = await apply(drop, newDate);
        reloaded.now = { itemId, date: newDate };
        reloaded.landed = reload();
        // The panel may have been pointed at something else while the call was on its way: only a panel still on the
        // dragged occurrence follows it.
        const shown = detail.selection();
        if (shown?.itemId === drop.itemId && shown.date === drop.date) detail.open(itemId, newDate, { focus: false });
        return true;
      } catch (e) {
        // Nothing was done (the call is one step): show what is stored.
        toasts.show(normalizeError(e).message, "danger");
        reloaded.landed = reload();
        return false;
      }
    });
    await reloaded.landed;
    // The replacement box is on the grid now: focus follows the occurrence unless the user moved it on meanwhile (D109).
    if (made && hadFocus && reloaded.now) focusReplacement(reloaded.now.itemId, reloaded.now.date);
    return made;
  };
}
