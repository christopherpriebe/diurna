/**
 * What the proposal card's edit form makes of the times typed into it (pure):
 * the start and length of the edited plan, and the hint for a start that falls
 * on another day than the proposal's.
 *
 * @module
 */
import { wrapActualEnd } from "./actual";
import { type DateString, MINUTES_PER_DAY, type Minutes, addDays, parseDate, weekdayShort } from "./dates";

/** Noon: a night's bedtime typed before it is after midnight. */
const NOON = 720;

/**
 * The start and length that two typed clock times (`fromTimeInput`, minutes
 * from midnight) stand for in an edit of a proposal planned at `planned`.
 *
 * The start stays on the proposal's own day: the typed time in the frame the
 * plan is in (`floor(planned.start / 1440)` days after its date, normally
 * none), so moving a 7:00 run to 20:00 gives 1200 and a 21:00 one to 8:00 gives
 * 480, never another day. A `background` proposal (a night of sleep) follows
 * D26: a bedtime typed before noon is after midnight (`1440 + typed`), so
 * 23:30 to 00:15 gives 1455 and an untouched form gives the plan back. The end
 * is the first typed time after the start, so the length is at most a day.
 */
export function resolveTimes(
  startTyped: Minutes,
  endTyped: Minutes,
  planned: { start: Minutes; end: Minutes },
  background = false,
): { start: Minutes; dur: Minutes } {
  const frame = Math.floor(planned.start / MINUTES_PER_DAY) * MINUTES_PER_DAY;
  const start = background ? (startTyped < NOON ? MINUTES_PER_DAY + startTyped : startTyped) : frame + startTyped;
  return { start, dur: wrapActualEnd(endTyped, start) - start };
}

/**
 * Where a resolved start falls when it is not on the proposal's date, for the
 * edit form's hint: `Sat 17, after midnight`; `null` when it is on the date.
 */
export function startDayNote(date: DateString, start: Minutes): string | null {
  const offset = Math.floor(start / MINUTES_PER_DAY);
  if (offset === 0) return null;
  const day = addDays(date, offset);
  return `${weekdayShort(day)} ${parseDate(day).day}, ${offset > 0 ? "after" : "before"} midnight`;
}
