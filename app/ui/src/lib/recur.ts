import type { Item, Rule } from "./api";
import { type DateString, weekdayIndex } from "./dates";

/** The part of an item that decides on which days it occurs. */
export type Recurrence = Pick<Item, "date" | "recur" | "until">;

/** The choices of the repeat select; an empty value means "Never". */
export const REPEAT_OPTIONS: readonly { value: Rule | ""; label: string }[] = [
  { value: "", label: "Never" },
  { value: "daily", label: "Every day" },
  { value: "weekdays", label: "Weekdays" },
  { value: "weekly", label: "Weekly" },
];

/**
 * Whether `item` has an occurrence on `date` by its rule and range. Skipped
 * and detached days are not known here, so this is the rule only (the
 * prototype's `occursOn`). A one-off occurs on its own date.
 */
export function occursOn(item: Recurrence, date: DateString): boolean {
  if (!item.recur) return date === item.date;
  if (date < item.date) return false;
  if (item.until !== null && date > item.until) return false;
  switch (item.recur) {
    case "daily":
      return true;
    case "weekdays":
      return weekdayIndex(date) < 5;
    case "weekly":
      return weekdayIndex(date) === weekdayIndex(item.date);
  }
}
