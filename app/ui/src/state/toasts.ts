/**
 * Short-lived messages at the bottom right ("Undid: Add item"), shown by
 * `ToastRegion`. Each neutral toast dismisses itself after {@link TOAST_MS}
 * (held while the pointer or focus is on the toasts); a failure (`danger`) stays
 * until it is dismissed with its close button; at most
 * {@link MAX_TOASTS} are on screen, and showing a message that is already up
 * replaces it instead of stacking a copy. `createUndo` is the first
 * user; any action that wants to say what it did can use {@link Toasts.show}.
 *
 * @module
 */
import { type Accessor, createSignal, onCleanup } from "solid-js";

/** How long a toast stays, in milliseconds. */
export const TOAST_MS = 4000;

/** How a toast looks: the plain ink edge, or the danger edge for a failure. */
export type ToastTone = "neutral" | "danger";

/** One message on screen. */
export interface Toast {
  /** Unique among the toasts shown so far. */
  id: number;
  /** How it looks and how it is announced (see `ToastRegion`). */
  tone: ToastTone;
  /** The text shown. */
  message: string;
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
   * timer starts over); beyond {@link MAX_TOASTS} the oldest goes.
   */
  show: (message: string, tone?: ToastTone) => void;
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
  const [list, setList] = createSignal<Toast[]>([]);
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
    setList((all) => all.filter((t) => !ids.includes(t.id)));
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
    show: (message, tone = "neutral") => {
      const same = list().filter((t) => t.message === message).map((t) => t.id);
      const others = list().filter((t) => t.message !== message);
      const overflow = others.slice(0, Math.max(0, others.length + 1 - MAX_TOASTS)).map((t) => t.id);
      remove([...same, ...overflow]);
      const id = nextId++;
      setList((all) => [...all, { id, tone, message }]);
      if (tone === "danger") return;
      countdowns.set(id, { due: 0, left: TOAST_MS });
      run(id, TOAST_MS);
    },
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
