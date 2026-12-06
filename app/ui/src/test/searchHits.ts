/** Builders for search hits, shared by the tests of the search state, rows and palette. */
import type { ItemHit, SearchHit, SearchPage, TodoHit } from "../lib/api";
import { makeTodo } from "./todoFixtures";

/** An item hit on a one-off at 9:00 to 10:00 on Tuesday 13 October 2026, with the whole title matched; `extra` overrides any field. */
export function itemHit(id: string, extra: Partial<ItemHit> = {}): SearchHit {
  const title = extra.title ?? id;
  return {
    type: "item",
    item_id: id,
    type_id: "core/event",
    title,
    date: "2026-10-13",
    start_min: 540,
    dur_min: 60,
    kind: { type: "one_off" },
    title_match: { start: 0, end: [...title].length },
    note: null,
    has_actual: false,
    ...extra,
  };
}

/** A hit on an open inbox todo with the whole text matched; `extra` overrides any field. */
export function todoHit(id: string, extra: Partial<TodoHit> = {}): SearchHit {
  const text = extra.todo?.text ?? id;
  return {
    type: "todo",
    todo: makeTodo(id, { text }),
    path: [],
    covered_by: null,
    text_match: { start: 0, end: [...text].length },
    block_title: null,
    block_start_min: null,
    ...extra,
  };
}

/** The answer of the search api: `hits` and, unless `total` says some were left out (D128), their count as the total. */
export function page(hits: SearchHit[], total: number = hits.length): SearchPage {
  return { hits, total };
}
