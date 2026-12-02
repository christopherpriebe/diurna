import type { QuickReading } from "./api";
import { type DateString, MINUTES_PER_DAY, type Minutes, daysBetween } from "./dates";
import { type Box, DEFAULT_WINDOW, type GridWindow, MIN_BOX_PX, clipSpan, shiftSpan } from "./layout";

/** The dashed preview of a quick-add reading inside one day column. */
export interface ColumnPreview {
  /** The part of the reading inside this column's window. */
  box: Box;
  /** Title of the reading. */
  title: string;
  /** Start of the reading, minutes from midnight of its own date. */
  start: Minutes;
  /** The reading's own date, which `start` counts from. */
  date: DateString;
}

/**
 * Where a reading's first occurrence is drawn: one entry per column of `days`
 * that shows part of it, keyed by date. Like an item, a reading that crosses
 * midnight shows again at the top of the next column. A repeat rule is not
 * expanded; only the first occurrence is previewed. A reading outside the
 * shown days or the window gives an empty map.
 */
export function layoutPreview(
  days: readonly DateString[],
  reading: QuickReading | null,
  win: GridWindow = DEFAULT_WINDOW,
): Map<DateString, ColumnPreview> {
  const out = new Map<DateString, ColumnPreview>();
  // A `/todo` reading is a todo, not a span of time: nothing to draw.
  if (!reading || reading.todo) return out;
  const own = { start: reading.start_min, end: reading.start_min + reading.dur_min };
  for (const date of days) {
    const shift = daysBetween(date, reading.date);
    const box = clipSpan(shiftSpan(own, shift), win, MIN_BOX_PX);
    if (box) out.set(date, { box, title: reading.title, start: reading.start_min, date: reading.date });
  }
  return out;
}

/**
 * Whether the first occurrence of a reading is on `day`: its own date, or a
 * later one its span runs into (a night filed under the previous date, D52, is
 * on the next day too).
 */
export function readingCoversDay(reading: QuickReading, day: DateString): boolean {
  const offset = daysBetween(reading.date, day);
  const lastOffset = Math.floor((reading.start_min + reading.dur_min - 1) / MINUTES_PER_DAY);
  return offset >= 0 && offset <= Math.max(0, lastOffset);
}
