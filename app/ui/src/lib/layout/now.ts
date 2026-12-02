/**
 * The now line and the muting of plans that have ended.
 */
import type { Occurrence } from "../api";
import { type DateString, MINUTES_PER_DAY, type Minutes, daysBetween, minutesFromNow } from "../dates";
import { DEFAULT_WINDOW, type GridWindow, minuteToY } from "./window";

/** A point in time on the calendar: a date and minutes since its midnight. */
export interface Stamp {
  /** The calendar day. */
  date: DateString;
  /** Minutes since the midnight that starts `date`. */
  minutes: Minutes;
}

/**
 * Where the now line goes: the column whose window contains `now`, with the
 * minute in that column's coordinates. Today's column when it is shown (a
 * window that starts at midnight always contains now); otherwise, between
 * midnight and the end of the window, the previous day's column. `null` when
 * `now` is outside every column (or not in the shown week).
 */
export function nowPlacement(
  days: readonly DateString[],
  now: Stamp,
  win: GridWindow = DEFAULT_WINDOW,
): { date: DateString; minute: Minutes; y: number } | null {
  // The column of the day itself first: the hour past midnight is drawn twice, and the line belongs to the day it is on.
  const ordered = days.includes(now.date) ? [now.date, ...days.filter((d) => d !== now.date)] : days;
  for (const date of ordered) {
    const minute = now.minutes + daysBetween(date, now.date) * MINUTES_PER_DAY;
    if (minute >= win.start && minute < win.end) {
      return { date, minute, y: minuteToY(minute, win) };
    }
  }
  return null;
}

/** Whether the occurrence's plan ended before `now` (used to mute unlogged past items). */
export function planEnded(occurrence: Occurrence, now: Stamp): boolean {
  return minutesFromNow(occurrence.date, occurrence.planned.end, now.date) <= now.minutes;
}
