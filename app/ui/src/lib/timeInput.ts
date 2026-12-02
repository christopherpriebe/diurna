import type { Minutes } from "./dates";
import { MINUTES_PER_DAY } from "./dates";

/**
 * The `HH:MM` value of an `<input type="time">` for a minute count, wrapped
 * into one day (`1500` is `01:00`).
 */
export function toTimeInput(minutes: Minutes): string {
  const m = ((Math.round(minutes) % MINUTES_PER_DAY) + MINUTES_PER_DAY) % MINUTES_PER_DAY;
  const p2 = (n: number) => String(n).padStart(2, "0");
  return `${p2(Math.floor(m / 60))}:${p2(m % 60)}`;
}

/**
 * Minutes from midnight of an `<input type="time">` value (`HH:MM`, seconds
 * tolerated), or `null` for an empty or malformed one.
 */
export function fromTimeInput(value: string): Minutes | null {
  const m = /^(\d{1,2}):(\d{2})(?::\d{2}(?:\.\d+)?)?$/.exec(value.trim());
  if (!m) return null;
  const h = Number(m[1]);
  const min = Number(m[2]);
  return h < 24 && min < 60 ? h * 60 + min : null;
}

/**
 * Duration of an item that starts at `start` and whose end is typed as the
 * clock time `end`. An end at or before the start wraps to the next day, as
 * in the prototype (`22:00` to `01:00` is three hours, `9:00` to `9:00` a day).
 */
export function durationUntil(start: Minutes, end: Minutes): Minutes {
  const d = end - start;
  return d <= 0 ? d + MINUTES_PER_DAY : d;
}

/** A duration as `45m`, `2h` or `1h 30m`. */
export function formatDuration(minutes: Minutes): string {
  const total = Math.max(0, Math.round(minutes));
  const h = Math.floor(total / 60);
  const m = total % 60;
  if (h === 0) return `${m}m`;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}

/**
 * How long a time field that was empty when it got focus must stay untouched,
 * once it holds a whole valid time, before the actual in it is logged without
 * leaving the field (ms). It is above the browsers' typeahead window for the
 * second digit of a segment, so a pause between digits does not log a
 * half-typed time. A field that already held a time is only committed when it
 * is left or Enter is pressed.
 */
export const COMMIT_SETTLE_MS = 1500;
