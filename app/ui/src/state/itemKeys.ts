/**
 * The keyboard actions on the item the panel shows (D92): start or stop its
 * timer, delete it, move it by a quarter of an hour or to another day and resize it by a quarter of an hour. Each one
 * goes through the same actions of the detail panel as its buttons and fields
 * (so through the panel's action queue, with the same reload afterwards); with
 * no item open they do nothing. `lib/shortcuts` decides the keys and `App`
 * connects them to these.
 *
 * @module
 */
import { type Accessor, createSignal } from "solid-js";
import { type DateString, daysBetween } from "../lib/dates";
import { STEP } from "../lib/nudge";
import { timerOn } from "../lib/running";
import type { Detail } from "./detail";

/** The slice of {@link Detail} the keys use. */
export type ItemKeysDetail = Pick<
  Detail,
  "selection" | "item" | "startTimer" | "stopTimer" | "lastNightTimer" | "remove" | "moveBy" | "moveDays" | "resizeBy"
>;

/** The keyboard actions on the selected item. */
export interface ItemKeys {
  /**
   * `S`: stop the timer if one runs on the selected occurrence, else start one, as the panel's Start now and Stop do.
   * Start now is offered for yesterday, today and tomorrow only, and the key follows: elsewhere it does nothing.
   */
  toggleTimer: () => void;
  /**
   * Delete / Backspace: a one-off is deleted at once (with Undo); a series asks the panel's question first
   * ("Delete the whole series, every day of it?"), which the panel shows when {@link ItemKeys.deleteAsk} changes.
   */
  remove: () => void;
  /** Alt+↑ / Alt+↓: move the start 15 minutes earlier (`-1`) or later (`1`), for this occurrence only. */
  nudge: (direction: -1 | 1) => void;
  /** Alt+← / Alt+→: move this occurrence to the previous (`-1`) or next (`1`) day, at the same time, for this occurrence only (D117). */
  moveDay: (direction: -1 | 1) => void;
  /** Alt+⇧+↑ / Alt+⇧+↓: move the end 15 minutes earlier (`-1`) or later (`1`), for this occurrence only. */
  resize: (direction: -1 | 1) => void;
  /** Counts the delete keys that were pressed on a series, for the panel's footer to open its confirmation. */
  deleteAsk: Accessor<number>;
}

/** Create the keyboard actions over `detail`; `today` is the current date (it decides where Start now is offered). */
export function createItemKeys(detail: ItemKeysDetail, today: Accessor<DateString>): ItemKeys {
  const [deleteAsk, setDeleteAsk] = createSignal(0);
  // Both the occurrence and its stored item must be shown: the actions run on what the panel holds.
  const shown = () => {
    const sel = detail.selection();
    const item = detail.item();
    return sel && item ? { sel, item } : null;
  };
  return {
    toggleTimer: () => {
      const target = shown();
      if (!target) return;
      if (timerOn(target.item, target.sel.date)) void detail.stopTimer();
      else if (Math.abs(daysBetween(today(), target.sel.date)) <= 1 && !detail.lastNightTimer()) void detail.startTimer();
    },
    remove: () => {
      const target = shown();
      if (!target) return;
      if (target.item.recur !== null) setDeleteAsk((n) => n + 1);
      else void detail.remove();
    },
    nudge: (direction) => {
      if (shown()) void detail.moveBy(direction * STEP);
    },
    moveDay: (direction) => {
      if (shown()) void detail.moveDays(direction);
    },
    resize: (direction) => {
      if (shown()) void detail.resizeBy(direction * STEP);
    },
    deleteAsk,
  };
}
