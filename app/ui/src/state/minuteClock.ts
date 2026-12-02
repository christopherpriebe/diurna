/**
 * A signal for "now" that moves once a minute. Everything that shows the time
 * of day (the now line, a running timer's fill, "today" at midnight) reads it
 * instead of keeping a timer of its own.
 *
 * @module
 */
import { type Accessor, createSignal, onCleanup } from "solid-js";
import type { Clock } from "../lib/dates";

/** Time between refreshes of the clock signal. */
const TICK_MS = 60_000;

/**
 * A signal that follows `clock` once a minute, on the minute boundary of
 * `clock` itself (so an injected test clock stays in step). The timers are
 * cleared when the calling owner is disposed.
 */
export function createMinuteClock(clock: Clock): Accessor<Date> {
  const [now, setNow] = createSignal(clock());
  const tick = () => setNow(clock());
  let interval: ReturnType<typeof setInterval> | undefined;
  const first = clock();
  const untilNextMinute = TICK_MS - (first.getSeconds() * 1000 + first.getMilliseconds());
  const aligned = setTimeout(() => {
    tick();
    interval = setInterval(tick, TICK_MS);
  }, untilNextMinute);
  onCleanup(() => {
    clearTimeout(aligned);
    clearInterval(interval);
  });
  return now;
}
