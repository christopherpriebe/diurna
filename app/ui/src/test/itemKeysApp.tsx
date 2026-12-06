/**
 * An api for the app-level tests of the item's keys and what they do to focus (D92, D109): it remembers the items the keys
 * change, so the grid and the panel read the result back.
 */
import { vi } from "vitest";
import type { Api, Item, Occurrence } from "../lib/api";
import { DW, GYM, gymOccurrence } from "./detailPanel";
import { createFakeApi } from "./fakeApi";
import { makeOccurrence } from "./fixtures";
import { renderApp } from "./renderApp";

/** The occurrence a stored one-off item draws. */
export const occurrenceOf = (item: Item): Occurrence =>
  makeOccurrence(item.id, item.date, [item.start_min, item.start_min + item.dur_min], { title: item.title, recurring: item.recur !== null });

/**
 * An api that remembers the items the keys change: `editOccurrence` writes the edit into the stored item (a This-day edit of a
 * series makes a one-off copy), each change gets the next undo step, and the grid and the panel read the result back.
 */
export function setup(options: { items?: Item[]; step?: (n: number) => number | null; overrides?: Partial<Api> | ((items: Item[]) => Partial<Api>) } = {}) {
  const items = (options.items ?? [DW, GYM]).map((i) => ({ ...i }));
  let step = 0;
  const nextStep = () => (options.step ? options.step(++step) : ++step);
  const editOccurrence = vi.fn(
    async (id: string, _date: string, _scope: string, edit: { start_min?: number | null; dur_min?: number | null }, newDate?: string | null) => {
      const item = items.find((i) => i.id === id) as Item;
      const target = item.recur ? { ...item, id: `${id}-copy`, recur: null, date: _date, detached_from: { series_id: id, date: _date } } : item;
      if (target !== item) items.push(target);
      if (edit.start_min != null) target.start_min = edit.start_min;
      if (edit.dur_min != null) target.dur_min = edit.dur_min;
      if (newDate) target.date = newDate;
      return { item_id: target.id, undo_step: nextStep() };
    },
  );
  const deleteItem = vi.fn(async (id: string) => {
    items.splice(items.findIndex((i) => i.id === id), 1);
    return { undo_step: nextStep() };
  });
  const undoStep = vi.fn(async () => ({ id: 1, label: "Edit item" }));
  const api = createFakeApi({
    items,
    overrides: {
      occurrences: async () => items.map((i) => (i.id === "gym" ? gymOccurrence : occurrenceOf(i))),
      getItem: async (id) => {
        const found = items.find((i) => i.id === id);
        return found ? { ...found } : null; // a copy, as the real api sends one
      },
      editOccurrence,
      deleteItem,
      undoStep,
      ...(typeof options.overrides === "function" ? options.overrides(items) : options.overrides),
    },
  });
  return { ...renderApp({ api }), api, items, editOccurrence, deleteItem, undoStep };
}

