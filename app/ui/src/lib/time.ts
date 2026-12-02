import type { DateString, Minutes } from "./dates";
import { MINUTES_PER_DAY, addDays, weekdayShort } from "./dates";

/**
 * Days after the item's own date that a minute count falls on: 0 for the
 * date itself (0 to 1439), 1 for 1440 to 2879, -1 for a time before midnight.
 */
export function dayOffset(minutes: Minutes): number {
  return Math.floor(Math.round(minutes) / MINUTES_PER_DAY);
}

/** The weekday (`Tue`) `offset` days after `date` when that is not `date` itself, else `null`. */
function weekdayAfter(date: DateString, offset: number): string | null {
  return offset === 0 ? null : weekdayShort(addDays(date, offset));
}

/** The weekday (`Tue`) a minute count of `date` falls on when that is not `date` itself, else `null`. */
export function otherDay(minutes: Minutes, date: DateString): string | null {
  return weekdayAfter(date, dayOffset(minutes));
}

/** ` (Tue)`: a weekday as a suffix, or nothing for `null`. */
function dayTag(day: string | null): string {
  return day === null ? "" : ` (${day})`;
}

/**
 * Clock time of a minute count, wrapped into one day: `7am`, `7:50am`, `12pm`.
 * Fractions are rounded to the nearest minute. With `ownDate` (the date the
 * minutes count from) a time on another day carries that day: `2am (Wed)`.
 */
export function formatTime(minutes: Minutes, ownDate?: DateString): string {
  const m = ((Math.round(minutes) % MINUTES_PER_DAY) + MINUTES_PER_DAY) % MINUTES_PER_DAY;
  const h24 = Math.floor(m / 60);
  const mm = m % 60;
  const suffix = h24 < 12 ? "am" : "pm";
  const h = h24 % 12 || 12;
  const tag = ownDate === undefined ? "" : dayTag(otherDay(minutes, ownDate));
  return `${h}${mm ? `:${String(mm).padStart(2, "0")}` : ""}${suffix}${tag}`;
}

/**
 * Time range as in the design: the first am/pm is dropped when both ends share
 * it, so `7–7:50am`, `11am–1pm`, `11pm–12:30am`. With `ownDate` a range that
 * leaves the date names the day: `11pm–7am (Tue)` when only the end does,
 * `2–10am (Tue)` when both are on the same other day, and each end with its
 * own day when they differ.
 */
export function formatTimeRange(start: Minutes, end: Minutes, ownDate?: DateString): string {
  const a = formatTime(start);
  const b = formatTime(end);
  const sameHalf = a.slice(-2) === b.slice(-2);
  const plain = `${sameHalf ? a.slice(0, -2) : a}–${b}`;
  if (ownDate === undefined) return plain;
  // An end exactly at midnight closes the day before; it is not on the next one.
  const [from, to] = [dayOffset(start), dayOffset(end > start ? end - 1 : end)];
  const endTag = dayTag(weekdayAfter(ownDate, to));
  if (from === to) return `${plain}${endTag}`;
  return `${a}${dayTag(weekdayAfter(ownDate, from))}–${b}${endTag}`;
}

/** A time of day as 24-hour `HH:MM`; the end of the day is `24:00`. Not {@link formatTime}, which writes the 12-hour form of a calendar. */
export function formatClock24(minutes: Minutes): string {
  const total = Math.max(0, Math.round(minutes));
  return `${String(Math.floor(total / 60)).padStart(2, "0")}:${String(total % 60).padStart(2, "0")}`;
}

/**
 * Minutes from midnight for a typed time of day: `7:30`, `07:30`, `22`
 * (hours), `730`, `7pm`, `7:30 am`, and `24:00` for the end of the day. `null`
 * if it is none of these. The reading of a plugin `time` field; the quick-add
 * line has its own, stricter grammar (`demo/quickLine`).
 */
export function parseClock(text: string): Minutes | null {
  const t = text.trim().toLowerCase();
  const clock = /^(\d{1,2})(?::([0-5]\d))?\s*(am|pm)?$/.exec(t);
  const compact = /^(\d{1,2})([0-5]\d)$/.exec(t);
  const match = clock ?? compact;
  if (!match) return null;
  let hours = Number(match[1]);
  const minutes = Number(match[2] ?? 0);
  const meridiem = clock ? match[3] : undefined;
  if (meridiem) {
    if (hours < 1 || hours > 12) return null;
    hours = (hours % 12) + (meridiem === "pm" ? 12 : 0);
  }
  if (hours === 24) return minutes === 0 && !meridiem ? 1440 : null;
  return hours > 23 ? null : hours * 60 + minutes;
}
