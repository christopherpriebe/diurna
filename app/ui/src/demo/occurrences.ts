/**
 * Expanding the stored items of the demo state into occurrences, the way the
 * real store does: a series gives one per matching day, skipped days drop
 * out, and the answer covers the requested range plus one day of lookback.
 *
 * @module
 */
import type { Item, Occurrence } from "../lib/api";
import { type DateString, addDays, dayNumber } from "../lib/dates";
import { occursOn } from "../lib/recur";
import { compareText } from "./compare";
import { type DemoState, key } from "./store";

/** The occurrence of `item` on `date`; the actual is the logged one. */
function occurrenceOf(state: DemoState, item: Item, date: DateString): Occurrence {
  return {
    item_id: item.id,
    date,
    title: item.title,
    type_id: item.type_id,
    planned: { start: item.start_min, end: item.start_min + item.dur_min },
    recurring: item.recur !== null,
    actual: state.actuals[key(item.id, date)] ?? null,
    detached_from: item.detached_from,
  };
}

/** Whether `item` occurs on `date`: by its rule and range, and the day was not skipped. */
export function occurs(state: DemoState, item: Item, date: DateString): boolean {
  return occursOn(item, date) && !state.skips.includes(key(item.id, date));
}

/** Every occurrence dated `from - 1 ..= to`, ordered by date, start and item id (the store's order). */
export function expand(state: DemoState, from: DateString, to: DateString): Occurrence[] {
  const out: Occurrence[] = [];
  const first = dayNumber(from) - 1; // the lookback day, for items that run past midnight
  const last = dayNumber(to);
  if (first + 1 > last) return []; // like the core's `expand_overlapping`: an empty range has no lookback day either
  for (const item of state.items) {
    for (let n = first; n <= last; n++) {
      const date = addDays("1970-01-01", n);
      if (occurs(state, item, date)) out.push(occurrenceOf(state, item, date));
    }
  }
  return out.sort((a, b) => compareText(a.date, b.date) || a.planned.start - b.planned.start || compareText(a.item_id, b.item_id));
}
