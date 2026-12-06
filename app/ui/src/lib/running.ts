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
import { formatDuration } from "./timeInput";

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

/** What the toolbar's pill says about the running timer. */
export interface RunningPill {
  /** The item the timer runs on. */
  itemId: string;
  /** The occurrence date the timer measures. */
  date: DateString;
  /** The item's title. */
  title: string;
  /** Whole minutes the timer has run. */
  elapsed: Minutes;
  /** Whole minutes past the planned end, or `null` while the timer is within the plan (and for an item with no planned duration). */
  over: Minutes | null;
}

/**
 * The pill for `timer` on `item` at `nowMs`. The planned end is the item's
 * start plus its duration, counted from the first instant of the timer's
 * date like the timer itself, so a night that ends the next morning is over
 * only once that morning's end has passed. The timer is over the plan from
 * one whole minute after the planned end.
 */
export function runningPill(item: Item, timer: RunningTimer, nowMs: number): RunningPill {
  const past = item.dur_min > 0 ? Math.round(minutesSince(timer.date, nowMs) - (item.start_min + item.dur_min)) : 0;
  return {
    itemId: timer.itemId,
    date: timer.date,
    title: item.title,
    elapsed: elapsedMinutes(timer, nowMs),
    over: past >= 1 ? past : null,
  };
}

/** `15` as "15 minutes", `65` as "1 hour 5 minutes": a duration for a screen reader. */
function spoken(minutes: Minutes): string {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  const parts = [];
  if (h > 0) parts.push(`${h} ${h === 1 ? "hour" : "hours"}`);
  if (m > 0 || h === 0) parts.push(`${m} ${m === 1 ? "minute" : "minutes"}`);
  return parts.join(" ");
}

/** The pill's accessible name: "Running: Essay draft, 18 minutes", with ", 12 minutes over plan" when it is over. */
export function pillLabel(pill: RunningPill): string {
  const over = pill.over === null ? "" : `, ${spoken(pill.over)} over plan`;
  return `Running: ${pill.title}, ${spoken(pill.elapsed)}${over}`;
}

/** What a toast says when a timer started: "Started timer: Essay draft" (D109; the pill and the panel change silently, which a screen reader would not notice). */
export function timerStartedMessage(title: string): string {
  return `Started timer: ${title}`;
}

/**
 * What a toast says when a timer stopped: "Stopped Essay draft at 18m", the time it ran. Without the span the stop logged
 * (the timer was already stopped elsewhere) it is only "Stopped Essay draft".
 */
export function timerStoppedMessage(title: string, actual: Span | null): string {
  return actual ? `Stopped ${title} at ${formatDuration(Math.max(0, Math.round(actual.end - actual.start)))}` : `Stopped ${title}`;
}
