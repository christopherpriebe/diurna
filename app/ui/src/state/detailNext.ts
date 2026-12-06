/**
 * What a finished detail-panel action asks the panel to show next, and how
 * that request is settled against the stored item: the part of the action
 * pipeline that talks to the api and touches no panel state.
 *
 * `Next` is what an action's api step returns, `resolveNext` reads the item it
 * names and picks a day it really occurs on, and `stay` is the answer of an
 * action that leaves the selection where it is. See `detailQueue` for how
 * results are applied and `detail` for the actions themselves.
 *
 * @module
 */
import type { Api, Item } from "../lib/api";
import { type DateString, addDays } from "../lib/dates";
import { occursOn } from "../lib/recur";
import type { Selection } from "./detailPanel";

/** Length of one query when looking for a series' first real occurrence. */
const SCAN_WINDOW_DAYS = 35;

/** How far past a series' start to look for its first real occurrence (the prototype's `findOcc` looks 400 days). */
const SCAN_LIMIT_DAYS = 400;

/** What an action asks to show next. */
export interface Next extends Selection {
  /**
   * What to do if the item has no occurrence on `date` after the action:
   * `first` shows its first real occurrence (the series start moved) and
   * closes the panel if there is none, `first-or-keep` does the same but
   * stays on `date` if there is none (the rule changed), `close` closes the
   * panel (the series now ends before `date`).
   */
  missing: "first" | "first-or-keep" | "close";
  /** Whether the scope goes back to `this` (a different occurrence is now shown). */
  resetScope?: boolean;
  /**
   * Whether the occurrence's box had keyboard focus before the action started. The action's own write can make the grid
   * draw its boxes again before the panel settles (a plugin refresh), which loses focus, so a move that knows it had
   * focus says so here instead of leaving the panel to look. Left out, the panel looks when it settles (D109).
   */
  hadFocus?: boolean;
}

/** The result of an action that changes what is recorded for the occurrence but not which one is shown. */
export function stay(sel: Selection): Next {
  return { itemId: sel.itemId, date: sel.date, missing: "close" };
}

/** The settled answer to a {@link Next}: the stored item and the day to show it on. */
export interface Resolved {
  /** The stored item, or `null` when the panel should close (it is gone, or has no day to show). */
  item: Item | null;
  /** The day to show. */
  date: DateString;
}

/** Read the item of `next` and settle on a day it occurs on (`item` is `null` when the panel should close). */
export async function resolveNext(api: Api, next: Next): Promise<Resolved> {
  const loaded = await api.getItem(next.itemId);
  if (!loaded) return { item: null, date: next.date };
  if (occursOn(loaded, next.date)) return { item: loaded, date: next.date };
  const first = next.missing === "close" ? null : await firstRealOccurrence(api, loaded);
  if (first) return { item: loaded, date: first };
  return { item: next.missing === "first-or-keep" ? loaded : null, date: next.date };
}

/**
 * Settle where the panel should be after something else (an undo) changed the
 * stored item `loaded`, which was shown on `date`. A one-off is on its own
 * date. A series keeps `date` if the backend still lists an occurrence there
 * (not skipped, not replaced by a detached copy), else the panel moves to its
 * first real occurrence; `item` is `null` when there is none.
 */
export async function revalidate(api: Api, loaded: Item, date: DateString): Promise<Resolved> {
  if (!loaded.recur) return { item: loaded, date: loaded.date };
  const listed = await api.occurrences(date, date);
  if (listed.some((o) => o.item_id === loaded.id && o.date === date)) return { item: loaded, date };
  const first = await firstRealOccurrence(api, loaded);
  return first ? { item: loaded, date: first } : { item: null, date };
}

/**
 * The first day on or after the item's date that the backend lists it on
 * (skipped and detached days are not), looking window by window up to its
 * end date or {@link SCAN_LIMIT_DAYS}.
 */
async function firstRealOccurrence(api: Api, loaded: Item): Promise<DateString | null> {
  const horizon = addDays(loaded.date, SCAN_LIMIT_DAYS);
  const last = loaded.until !== null && loaded.until < horizon ? loaded.until : horizon;
  for (let from = loaded.date; from <= last; from = addDays(from, SCAN_WINDOW_DAYS + 1)) {
    const to = addDays(from, SCAN_WINDOW_DAYS);
    const list = await api.occurrences(from, to < last ? to : last);
    const days = list.filter((o) => o.item_id === loaded.id && o.date >= from).map((o) => o.date);
    const earliest = days.sort()[0];
    if (earliest) return earliest;
  }
  return null;
}
