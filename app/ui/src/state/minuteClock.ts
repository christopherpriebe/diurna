/**
 * A signal for "now" that moves once a minute. Everything that shows the time
 * of day (the now line, a running timer's fill, "today" at midnight) reads it
 * instead of keeping a timer of its own. The app has one (see
 * {@link MinuteClockContext}).
 *
 * @module
 */
import { type Accessor, createContext, createSignal, onCleanup, useContext } from "solid-js";
import type { Clock } from "../lib/dates";

/** Length of a minute, which is how far apart the ticks are aimed. */
const TICK_MS = 60_000;

/**
 * A signal that follows `clock` once a minute, on the minute boundary of
 * `clock` itself (so an injected test clock stays in step).
 *
 * Every tick aims the next one at the next boundary, so a tick that comes late
 * (a machine that slept, a throttled background window) does not push the
 * following ones off the minute. The clock also ticks at once, and re-aims, when
 * the window gets the focus and when the document becomes visible: what wakes
 * the machine or brings the window back finds the time right, not up to a minute
 * old. The timer and the listeners go when the calling owner is disposed.
 */
export function createMinuteClock(clock: Clock): Accessor<Date> {
  const [now, setNow] = createSignal(clock());
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** Aim the one pending timer at the next minute boundary of `clock`. */
  const aim = () => {
    clearTimeout(timer);
    const at = clock();
    timer = setTimeout(tick, TICK_MS - (at.getSeconds() * 1000 + at.getMilliseconds()));
  };
  const tick = () => {
    setNow(clock());
    aim();
  };
  const onVisibility = () => {
    if (document.visibilityState === "visible") tick();
  };
  document.addEventListener("visibilitychange", onVisibility);
  window.addEventListener("focus", tick);
  onCleanup(() => {
    clearTimeout(timer);
    document.removeEventListener("visibilitychange", onVisibility);
    window.removeEventListener("focus", tick);
  });
  aim();
  return now;
}

/**
 * The app's one minute clock, for the components inside it. `App` provides it;
 * outside it (a component rendered on its own) there is none and {@link useNow}
 * makes its own.
 */
export const MinuteClockContext = createContext<Accessor<Date>>();

/**
 * The minute clock of the app when there is one (so that the app has a single
 * timer and one set of listeners), else a new {@link createMinuteClock} on
 * `clock`, owned by the caller.
 */
export function useNow(clock: Clock): Accessor<Date> {
  return useContext(MinuteClockContext) ?? createMinuteClock(clock);
}
