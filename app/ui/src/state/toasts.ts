/**
 * Short-lived messages at the bottom right ("Undid: Add item"), shown by
 * `ToastRegion`. Each neutral toast dismisses itself after {@link TOAST_MS}
 * (held while the pointer or focus is on the toasts); a failure (`danger`) stays
 * until it is dismissed with its close button; at most
 * {@link MAX_TOASTS} are on screen, and showing a message that is already up
 * replaces it instead of stacking a copy. `createUndo` is the first
 * user; any action that wants to say what it did can use {@link Toasts.show}.
 * A toast can carry one {@link ToastAction} (an "Undo" button); only the
 * newest toast that has one keeps it.
 *
 * @module
 */
import { type Accessor, batch, onCleanup } from "solid-js";
import { createStore } from "solid-js/store";
import type { DateString } from "../lib/dates";

/** How long a toast stays, in milliseconds. */
export const TOAST_MS = 4000;

/** How a toast looks: the plain ink edge, or the danger edge for a failure. */
export type ToastTone = "neutral" | "danger";

/** One occurrence on the grid, named by its item and date. */
export interface OccurrenceRef {
  /** The item (the series id for an occurrence of a series). */
  itemId: string;
  /** The occurrence's date. */
  date: DateString;
}

/** A button on a toast that does something about what it says (such as "Undo"). */
export interface ToastAction {
  /** The button's text; its accessible name starts with it and adds the toast's message (D109). */
  label: string;
  /**
   * Called when the button is pressed; the toast is dismissed right after, unless this returns `false` (the action could
   * not start, so the button stays to be pressed again). It may return a promise for work that goes on (an undo and the
   * reload after it): the toast closes at once, and the focus it leaves is placed when the promise settles (see `restores`).
   */
  run: () => boolean | void | Promise<unknown>;
  /**
   * The occurrence the action brings back or changes (an Undo of a deletion or a move): when the keyboard user's press
   * closes the last toast, focus goes to this occurrence's box once it is on the grid (D109).
   */
  restores?: OccurrenceRef;
}

/** One message on screen. */
export interface Toast {
  /** Unique among the toasts shown so far. */
  id: number;
  /** How it looks and how it is announced (see `ToastRegion`). */
  tone: ToastTone;
  /** The text shown. */
  message: string;
  /** A button next to the message; absent on most toasts. */
  action?: ToastAction;
}

/**
 * Where a change says what it did: `show` for any message, and `announce`
 * (when the app provides it) for a message about a change that recorded the
 * undo step `step`, which offers Undo for exactly that step. A sink without
 * `announce` (a test's `{ show }`) shows a plain toast.
 */
export interface ChangeToasts extends Pick<Toasts, "show"> {
  /** Show `message` as a toast with an Undo button that reverts the undo step `step`; `restores` is the occurrence the undo brings back, where focus goes after it. */
  announce?: (message: string, step: number, restores?: OccurrenceRef) => void;
  /** Take the Undo button off every toast: a change that records an undo step without a word supersedes them (D87). */
  clearActions?: () => void;
  /** How many messages (of any kind) have been said so far; a caller compares it before and after a step to learn whether the step said something. */
  spoken?: () => number;
}

/**
 * Tell the user what a change just did. `undoStep` is the step the change's
 * result says it recorded (`undo_step`): with one, and where the app offers
 * it (see {@link ChangeToasts}), the toast gets an Undo for that step; with
 * `null` (the change recorded none) it is a plain toast.
 */
export function announceChange(
  toasts: ChangeToasts | undefined,
  message: string,
  undoStep: number | null | undefined,
  restores?: OccurrenceRef,
): void {
  if (toasts?.announce && undoStep !== null && undoStep !== undefined) {
    if (restores) toasts.announce(message, undoStep, restores);
    else toasts.announce(message, undoStep);
  } else toasts?.show(message);
}

/** The most toasts on screen at once; a newer one pushes the oldest out. */
export const MAX_TOASTS = 3;

/** The toasts on screen and how to add one. A neutral toast goes away by itself; a danger toast stays until it is dismissed. */
export interface Toasts {
  /** The toasts shown, oldest first. */
  list: Accessor<Toast[]>;
  /**
   * Show a message. A neutral toast goes away by itself after {@link TOAST_MS};
   * a `danger` toast stays until {@link Toasts.dismiss}. A toast with the same
   * message is replaced (so repeating an action does not stack copies, and the
   * timer starts over); beyond {@link MAX_TOASTS} the oldest goes. With an
   * `action` the toast gets a button for it, and the older toasts lose theirs:
   * an Undo always reverts the latest change, so only the newest toast may offer it.
   */
  show: (message: string, tone?: ToastTone, action?: ToastAction) => void;
  /** Take the action off every toast (after an undo, which makes every Undo button out of date). */
  clearActions: () => void;
  /** Remove a toast now (its close button); unknown ids are ignored. */
  dismiss: (id: number) => void;
  /**
   * Hold the timers of all toasts while the pointer is over them or one has
   * focus, so a message can be read or acted on; they run on with the time
   * they had left when it is `false` again. A toast shown meanwhile starts
   * its timer on release.
   */
  setPaused: (paused: boolean) => void;
}

/** The timer of a self-dismissing toast: running (`timer` set) or held with `left` milliseconds to go. */
interface Countdown {
  timer?: ReturnType<typeof setTimeout>;
  /** When the running timer fires, in `Date.now()` milliseconds. */
  due: number;
  /** What was left when it was held. */
  left: number;
}

/** Create the toast state. Call it inside a reactive owner: disposal cancels the timers. */
export function createToasts(): Toasts {
  // A store, so that a toast keeps its object (and `ToastRegion` its DOM) when another toast comes or the actions go: only the
  // one property that changed is written. Rebuilding the older toasts would have a screen reader announce them again, alert
  // again for a danger toast and drop keyboard focus from a close button (D109).
  const [state, setState] = createStore<{ list: Toast[] }>({ list: [] });
  const list = () => state.list;
  const countdowns = new Map<number, Countdown>();
  let paused = false;
  let nextId = 1;
  onCleanup(() => {
    for (const { timer } of countdowns.values()) clearTimeout(timer);
    countdowns.clear();
  });

  const remove = (ids: number[]) => {
    for (const id of ids) {
      clearTimeout(countdowns.get(id)?.timer);
      countdowns.delete(id);
    }
    setState("list", (all) => all.filter((t) => !ids.includes(t.id)));
  };
  /** Run the countdown of `id` for `ms` more milliseconds, unless the toasts are held. */
  const run = (id: number, ms: number) => {
    const countdown = countdowns.get(id);
    if (!countdown) return;
    if (paused) {
      countdown.left = ms;
      return;
    }
    countdown.due = Date.now() + ms;
    countdown.timer = setTimeout(() => remove([id]), ms);
  };
  return {
    list,
    show: (message, tone = "neutral", action) => {
      const same = list().filter((t) => t.message === message).map((t) => t.id);
      const others = list().filter((t) => t.message !== message);
      const overflow = others.slice(0, Math.max(0, others.length + 1 - MAX_TOASTS)).map((t) => t.id);
      const id = nextId++;
      const toast: Toast = action ? { id, tone, message, action } : { id, tone, message };
      // One batch, so that whoever watches the list sees the old toast replaced by the new one, not gone and then back (D109).
      batch(() => {
        remove([...same, ...overflow]);
        // Only the newest action stays: what an older one would revert is no longer the latest change.
        if (action) setState("list", (t) => t.action !== undefined, "action", undefined);
        setState("list", (all) => [...all, toast]);
      });
      if (tone === "danger") return;
      countdowns.set(id, { due: 0, left: TOAST_MS });
      run(id, TOAST_MS);
    },
    clearActions: () => setState("list", (t) => t.action !== undefined, "action", undefined),
    dismiss: (id) => remove([id]),
    setPaused: (hold) => {
      if (hold === paused) return;
      paused = hold;
      for (const [id, countdown] of countdowns) {
        if (hold) {
          clearTimeout(countdown.timer);
          countdown.timer = undefined;
          countdown.left = Math.max(0, countdown.due - Date.now());
        } else {
          run(id, countdown.left);
        }
      }
    },
  };
}
