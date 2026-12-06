/**
 * Substring search over the demo state: item titles, notes and todo texts,
 * mirroring `Store::search` in `crates/diurna-store/src/search/`.
 *
 * - Case-insensitive; ranges count Unicode scalar values.
 * - A one-off gives one hit on its date. A series whose title or series note
 *   matches gives one hit at its next occurrence from today (within 400 days,
 *   else its most recent one); each matching day note of a series gives a hit
 *   of its own on that day, if the series still occurs then.
 * - Items come first: those on or after today by date, then the earlier ones
 *   newest first, ties by start time and item id. Todos follow in creation
 *   order. At most {@link SEARCH_LIMIT} hits are returned with the total, as the app does (D128).
 * - Simplification: case folding is JavaScript's `toLowerCase`, not Rust's
 *   per-character fold.
 *
 * @module
 */
import type { Item, ItemHit, SearchHit, SearchPage, Snippet, TextRange, TodoHit } from "../lib/api";
import { type DateString, addDays, dayNumber } from "../lib/dates";
import { occurs } from "./occurrences";
import { type DemoState, key } from "./store";
import { coveringLink, todoPath } from "./todoTree";

/** Characters of context kept before a match in a note excerpt (the store's `SNIPPET_BEFORE`). */
const SNIPPET_BEFORE = 30;

/** Characters of context kept after a match in a note excerpt (the store's `SNIPPET_AFTER`). */
const SNIPPET_AFTER = 60;

/** How many hits a search returns (the api's `SEARCH_LIMIT`, D128); the rest are only counted. */
export const SEARCH_LIMIT = 200;

/** How far a series is searched for its next occurrence, in days. */
const HORIZON_DAYS = 400;

/** Where `needle` (already lower-cased) occurs in `text`, in scalar offsets, or `null`. */
function findRange(text: string, needle: string): TextRange | null {
  const at = text.toLowerCase().indexOf(needle);
  if (at < 0) return null;
  const start = [...text.slice(0, at)].length;
  return { start, end: start + [...text.slice(at, at + needle.length)].length };
}

/** An excerpt of `note` around the first match of `needle`, or `null` if there is none. */
function snippet(note: string, needle: string): Snippet | null {
  const collapsed = note.replace(/\s+/g, " ");
  const range = findRange(collapsed, needle);
  if (!range) return null;
  const chars = [...collapsed];
  const from = Math.max(0, range.start - SNIPPET_BEFORE);
  const to = Math.min(chars.length, range.end + SNIPPET_AFTER);
  const lead = from > 0 ? 1 : 0;
  return {
    text: (lead ? "…" : "") + chars.slice(from, to).join("") + (to < chars.length ? "…" : ""),
    highlight: { start: range.start - from + lead, end: range.end - from + lead },
  };
}

/** The first day of a series on or after `today` within the horizon, else its latest one before (skipped days do not count). */
function seriesDate(state: DemoState, item: Item, today: DateString): { date: DateString; upcoming: boolean } | null {
  for (let i = 0; i <= HORIZON_DAYS; i++) {
    const date = addDays(today, i);
    if (occurs(state, item, date)) return { date, upcoming: true };
  }
  for (let i = 0; i <= HORIZON_DAYS; i++) {
    const date = addDays(today, -i);
    if (occurs(state, item, date)) return { date, upcoming: false };
  }
  return null;
}

/** The hits of one item: one for a one-off, or for a series one at its next day and one per matching day note. */
function itemHits(state: DemoState, item: Item, needle: string, today: DateString): ItemHit[] {
  const titleMatch = findRange(item.title, needle);
  const hit = (date: DateString, kind: ItemHit["kind"], note: Snippet | null): ItemHit => ({
    item_id: item.id,
    type_id: item.type_id,
    title: item.title,
    date,
    start_min: item.start_min,
    dur_min: item.dur_min,
    kind,
    title_match: titleMatch,
    note,
    has_actual: key(item.id, date) in state.actuals,
  });
  const ownText = state.notes[key(item.id, null)];
  const own = ownText === undefined ? null : snippet(ownText, needle);
  if (!item.recur) return titleMatch || own ? [hit(item.date, { type: "one_off" }, own)] : [];

  const hits: ItemHit[] = [];
  if (titleMatch || own) {
    const next = seriesDate(state, item, today);
    if (next) hits.push(hit(next.date, { type: "series", rule: item.recur, upcoming: next.upcoming }, own));
  }
  const prefix = `${item.id}@`;
  const days = Object.keys(state.notes)
    .filter((k) => k.length > prefix.length && k.startsWith(prefix))
    .map((k) => k.slice(prefix.length))
    .sort();
  for (const date of days) {
    const note = snippet(state.notes[key(item.id, date)] ?? "", needle);
    if (note && occurs(state, item, date)) {
      hits.push(hit(date, { type: "day_note" }, note));
    }
  }
  return hits;
}

/** The store's order of item hits: upcoming soonest first, then past newest first, then start time. */
function sortKey(hit: ItemHit, today: DateString): [number, number, number] {
  const days = dayNumber(hit.date);
  const upcoming = hit.date >= today;
  return [upcoming ? 0 : 1, upcoming ? days : -days, hit.start_min];
}

/** The first {@link SEARCH_LIMIT} items and todos matching `query`, in the store's order, and how many match in all. */
export function search(state: DemoState, query: string, today: DateString): SearchPage {
  const needle = query.trim().toLowerCase();
  if (!needle) return { hits: [], total: 0 };
  const items = [...state.items]
    .sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0))
    .flatMap((item) => itemHits(state, item, needle, today));
  // Array.prototype.sort is stable, so equal keys keep the item id order.
  items.sort((a, b) => {
    const [ua, da, sa] = sortKey(a, today);
    const [ub, db, sb] = sortKey(b, today);
    return ua - ub || da - db || sa - sb;
  });
  const todos: TodoHit[] = [];
  for (const todo of state.todos) {
    const range = findRange(todo.text, needle);
    if (!range) continue;
    const block = state.items.find((i) => i.id === todo.link?.item_id);
    todos.push({
      todo,
      text_match: range,
      block_title: block?.title ?? null,
      block_start_min: block?.start_min ?? null,
      path: todoPath(state, todo),
      covered_by: coveringLink(state, todo),
    });
  }
  const hits: SearchHit[] = [
    ...items.map((hit): SearchHit => ({ type: "item", ...hit })),
    ...todos.map((hit): SearchHit => ({ type: "todo", ...hit })),
  ];
  return structuredClone({ hits: hits.slice(0, SEARCH_LIMIT), total: hits.length });
}
