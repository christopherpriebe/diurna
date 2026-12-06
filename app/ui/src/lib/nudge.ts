/**
 * What the keyboard's move and resize do to an item's planned times (D92): a
 * step of 15 minutes, a start that never leaves its day, a duration that never
 * drops below a quarter of an hour. Pure; `Detail.moveBy` and `Detail.resizeBy`
 * apply them, and a drag on the grid (D101, `lib/itemDrag`) is limited by the
 * same functions and announced with the same words.
 *
 * @module
 */
import { type DateString, MINUTES_PER_DAY, type Minutes, formatDayShort, weekdayShort } from "./dates";
import { formatTime, formatTimeRange } from "./time";
import { formatDuration } from "./timeInput";

/** How far one key press moves or resizes, in minutes. */
export const STEP: Minutes = 15;

/** The shortest an item gets by shortening it with the keys. */
export const MIN_DURATION: Minutes = 15;

/** The longest planned duration, as the store limits it (one day). */
export const MAX_DURATION: Minutes = MINUTES_PER_DAY;

/** The latest planned end, as the store limits it: the end of the day after the item's own. */
const MAX_END: Minutes = 2 * MINUTES_PER_DAY;

/**
 * The start after moving an item that starts at `start` and lasts `duration`
 * by `delta` minutes. The start stays on its side of midnight: a start in the
 * item's own day stays within `0` to `1439`, and an early-morning start filed
 * under the day before (`1440` and later, D52) stays from `1440` on, so a move
 * never takes an item to another day. The end never passes the store's limit
 * (the end of the next day). Returns `start` itself when nothing can move.
 */
export function nudgedStart(start: Minutes, duration: Minutes, delta: Minutes): Minutes {
  const dayStart = start >= MINUTES_PER_DAY ? MINUTES_PER_DAY : 0;
  const latest = Math.min(dayStart + MINUTES_PER_DAY - 1, MAX_END - duration);
  return delta < 0 ? Math.max(start + delta, dayStart) : Math.min(start + delta, Math.max(latest, start));
}

/**
 * The duration after changing the end of an item that starts at `start` and
 * lasts `duration` by `delta` minutes: never under {@link MIN_DURATION} (an
 * item already shorter is not grown by shortening it), never over a day, and
 * the end never past the store's limit. The end may cross midnight, as the
 * panel's End field lets it. Returns `duration` itself when nothing can change.
 */
export function resizedDuration(start: Minutes, duration: Minutes, delta: Minutes): Minutes {
  if (delta < 0) return duration > MIN_DURATION ? Math.max(duration + delta, MIN_DURATION) : duration;
  const longest = Math.min(MAX_DURATION, MAX_END - start);
  return Math.min(duration + delta, Math.max(longest, duration));
}

/**
 * What a toast says after a move: `Moved Deep work to 9:15am`, and with `day` (the move changed the day)
 * `Moved Deep work to Thu 9:15am`. With `far` (a move of a week or more, which a weekday alone does not place) the day
 * is named by its date: `Moved Deep work to Thu, Oct 22 9:15am` (D123). The keys (D92) and a drag on the grid (D101)
 * say it alike.
 */
export function movedMessage(title: string, start: Minutes, day?: DateString, far = false): string {
  const where = day === undefined ? "" : `${far ? formatDayShort(day) : weekdayShort(day)} `;
  return `Moved ${title} to ${where}${formatTime(start)}`;
}

/** What a toast says after a resize: `Resized Deep work to 2h 15m`. The keys (D92) and a drag on the grid (D101) say it alike. */
export function resizedMessage(title: string, duration: Minutes): string {
  return `Resized ${title} to ${formatDuration(duration)}`;
}

/**
 * What a toast says after a resize from the top edge, where the start moved and the length alone would not say where
 * the item is now: `Resized Deep work to 9:15–11am`. With `ownDate` a range that leaves the item's day names the day,
 * as the grid's boxes do.
 */
export function resizedToMessage(title: string, start: Minutes, end: Minutes, ownDate?: DateString): string {
  return `Resized ${title} to ${formatTimeRange(start, end, ownDate)}`;
}
