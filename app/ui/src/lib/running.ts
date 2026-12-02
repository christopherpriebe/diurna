/**
 * The running timer as the interface shows it: where it started, how long it
 * has run, and the live span that the grid draws for it.
 *
 * A timer is stored as an instant (`since_ms`) plus the occurrence date it
 * measures. The backend turns the instant into minutes as the time elapsed
 * since the first instant of that local date, when the timer stops (see
 * `Clock::midnight_ms`); the functions here count the same way, so the live
 * figures match the actual that Stop logs, also on a daylight-saving day.
 */
import type { Item, Occurrence, Span } from "./api";
import { type DateString, type Minutes, parseDate } from "./dates";

/** Milliseconds in a minute. */
const MS_PER_MINUTE = 60_000;

/** A timer on one occurrence of an item. */
export interface RunningTimer {
  /** The item the timer runs on. */
  itemId: string;
  /** The occurrence date the timer measures. */
  date: DateString;
  /** Start instant, epoch milliseconds. */
  sinceMs: number;
}

/** The timer running on `item`, or `null` when `item` is `null` or has none. */
export function timerOf(item: Item | null): RunningTimer | null {
  if (!item?.running) return null;
  return { itemId: item.id, date: item.running.date, sinceMs: item.running.since_ms };
}

/**
 * The timer running on `item` if it measures `date`, else `null`: a repeating
 * item times one occurrence, and the others show no timer.
 */
export function timerOn(item: Item | null, date: DateString): RunningTimer | null {
  const timer = timerOf(item);
  return timer && timer.date === date ? timer : null;
}

/** Epoch milliseconds of the first instant of the local `date`. */
export function localMidnightMs(date: DateString): number {
  const { year, month, day } = parseDate(date);
  // `Date` treats 0 to 99 as 1900 to 1999; set the year apart so any year works.
  const midnight = new Date(2000, month - 1, day);
  midnight.setFullYear(year);
  return midnight.getTime();
}

/** Minutes from the first instant of the local `date` to the instant `ms` (fractional, negative before it). */
export function minutesSince(date: DateString, ms: number): Minutes {
  return (ms - localMidnightMs(date)) / MS_PER_MINUTE;
}

/** Whole minutes the timer has run at `nowMs`. */
export function elapsedMinutes(timer: RunningTimer, nowMs: number): Minutes {
  return Math.max(0, Math.round((nowMs - timer.sinceMs) / MS_PER_MINUTE));
}

/**
 * The span a running timer has covered so far, in minutes from midnight of
 * its date: from the start (rounded to the minute) to `nowMs`, and at least
 * one minute long.
 */
export function runningSpan(timer: RunningTimer, nowMs: number): Span {
  const start = Math.round(minutesSince(timer.date, timer.sinceMs));
  return { start, end: Math.max(start + 1, minutesSince(timer.date, nowMs)) };
}

/**
 * `occurrences` with the running occurrence's `actual` replaced by the live
 * span up to `nowMs`, the prototype's `o.as`/`o.ae` of a running item. The
 * list is returned as it is when no timer runs or none of them matches.
 */
export function withRunning(
  occurrences: readonly Occurrence[],
  timer: RunningTimer | null,
  nowMs: number,
): readonly Occurrence[] {
  if (!timer) return occurrences;
  const live = runningSpan(timer, nowMs);
  return occurrences.map((o) =>
    o.item_id === timer.itemId && o.date === timer.date ? { ...o, actual: live } : o,
  );
}
