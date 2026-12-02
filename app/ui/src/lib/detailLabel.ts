import type { Item } from "./api";
import { type DateString, longDayLabel } from "./dates";
import { repeatLabel } from "./quickSummary";

/**
 * Line under the title in the detail panel: the day and how the item repeats,
 * e.g. `Tuesday, October 13 · one-off` or `Tuesday, October 13 · repeats weekdays`.
 */
export function detailSubtitle(item: Pick<Item, "recur">, date: DateString): string {
  const repeat = item.recur ? `repeats ${repeatLabel(item.recur)}` : "one-off";
  return `${longDayLabel(date)} · ${repeat}`;
}

/** Key of one occurrence, shared by the selection and the grids' `selectedKey`. */
export function occurrenceKey(itemId: string, date: DateString): string {
  return `${itemId}@${date}`;
}
