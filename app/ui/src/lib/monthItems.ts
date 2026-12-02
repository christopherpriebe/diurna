/**
 * What the month view lists: which occurrences it shows, how they group by day
 * and how many fit in a cell.
 */
import type { Occurrence } from "./api";
import type { DateString, Minutes } from "./dates";

/** Says whether an item type is drawn on the background layer (a night of sleep); the plugin list decides, see `backgroundTypes`. */
export type IsBackground = (typeId: string) => boolean;

/** The predicate when no plugin list is known: nothing is background. */
const NONE: IsBackground = () => false;

/** How many items a month cell lists before it says "N more". */
const CELL_LIMIT = 3;

/** How many items a month cell lists in a narrow window, where items are only dots. */
const CELL_LIMIT_NARROW = 8;

/** How many items a month cell lists before it says "N more"; more fit when `narrow`. */
export function cellLimit(narrow: boolean): number {
  return narrow ? CELL_LIMIT_NARROW : CELL_LIMIT;
}

/**
 * Group the month view's items by the date they start on. Background-layer
 * items (nights of sleep, see {@link loggedSleep}) are dropped, occurrences
 * outside `dates` (such as the store's lookback day) are ignored, and each
 * day's items are sorted by planned start (then title).
 */
export function itemsByDate(
  occurrences: readonly Occurrence[],
  dates: readonly DateString[],
  isBackground: IsBackground = NONE,
): Map<DateString, Occurrence[]> {
  const out = new Map<DateString, Occurrence[]>(dates.map((d) => [d, []]));
  for (const o of occurrences) {
    if (isBackground(o.type_id)) continue;
    out.get(o.date)?.push(o);
  }
  for (const list of out.values()) {
    list.sort((a, b) => a.planned.start - b.planned.start || a.title.localeCompare(b.title));
  }
  return out;
}

/**
 * The sleep logged for each night (prototype `msl`): the length of the actual
 * of the background-layer occurrence filed under a date (the longest, if
 * several are, so the answer does not depend on their order). A night with no
 * actual has no entry; a logged night of 0 minutes does.
 */
export function loggedSleep(
  occurrences: readonly Occurrence[],
  dates: readonly DateString[],
  isBackground: IsBackground,
): Map<DateString, Minutes> {
  const shown = new Set(dates);
  const out = new Map<DateString, Minutes>();
  for (const o of occurrences) {
    if (!isBackground(o.type_id) || !o.actual || !shown.has(o.date)) continue;
    out.set(o.date, Math.max(out.get(o.date) ?? 0, o.actual.end - o.actual.start));
  }
  return out;
}
