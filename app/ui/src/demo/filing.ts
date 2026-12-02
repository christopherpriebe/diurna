/**
 * Filing a night under the date it starts on, in the demo (D52). The backend
 * does this in `api/nights.rs`; the demo shares the rule of `lib/nights` and
 * reads the item type's layer from the demo manifests, so it cannot drift.
 *
 * @module
 */
import type { DateString, Minutes } from "../lib/dates";
import { fileNightOf } from "../lib/nights";
import { isBackgroundType } from "./pluginManifests";

/** What filing needs of an item or a quick-add reading. */
interface Fileable {
  type_id: string;
  date: DateString;
  start_min: Minutes;
  recur?: string | null;
}

/**
 * `item` with its date and start moved to where its night is filed: a
 * background-layer item that starts before noon goes under the previous date,
 * past midnight (not one that repeats on Weekdays). Any other item is returned
 * as it is, and filing twice changes nothing.
 */
export function fileIfNight<T extends Fileable>(item: T): T {
  if (!isBackgroundType(item.type_id)) return item;
  const { date, start } = fileNightOf(item.date, item.start_min, item.recur);
  return { ...item, date, start_min: start };
}
