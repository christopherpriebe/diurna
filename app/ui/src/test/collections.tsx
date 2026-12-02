/**
 * Fixtures for the tests of collections: a plugin that owns `gd/levels`, a fake
 * backend that keeps its entries in memory, and a provider around the real
 * {@link createCollections} state.
 */
import type { JSX } from "solid-js";
import { vi } from "vitest";
import { type Api, type CollectionDef, type Entry, type Field, type Plugin, ApiError } from "../lib/api";
import { CollectionsContext, createCollections } from "../state/collections";
import { makePlugin } from "./fixtures";

/** `gd/levels`: a name (the title), a level ID (unique) and a difficulty. */
export const LEVELS: CollectionDef = {
  id: "gd/levels",
  label: "Levels",
  title: "name",
  unique: ["level_id"],
  max_entries: 5,
  fields: [
    { key: "name", label: "Name", kind: { text: { multiline: false } }, phase: "both" },
    { key: "level_id", label: "Level ID", kind: { number: { unit: null, min: 1, max: null, step: 1 } }, phase: "both" },
    { key: "difficulty", label: "Difficulty", kind: { choice: ["easy", "hard", "insane"] }, phase: "both" },
  ],
};

/** The plugin that owns {@link LEVELS}. */
export const GD: Plugin = makePlugin("gd", "Geometry Dash", {
  provides: { item_types: [], extensions: [], settings: [], collections: [LEVELS], commands: [] },
});

/** An entry with a name and, optionally, a level ID. */
export function level(key: string, name: string, id?: number): Entry {
  return { key, fields: [{ key: "name", value: { text: name } }, ...(id === undefined ? [] : [{ key: "level_id", value: { number: id } }])] };
}

/** The collection methods of the api, over an in-memory list; the calls are spies. */
export function fakeCollectionsApi(initial: Entry[]) {
  let entries = [...initial];
  let counter = 0;
  const list = vi.fn(async (_collection: string) => structuredClone(entries));
  const put = vi.fn(async (_collection: string, key: string | null, fields: Field[]): Promise<Entry> => {
    const id = fields.find((f) => f.key === "level_id")?.value;
    const taken = entries.find((e) => e.key !== key && id && e.fields.some((f) => f.key === "level_id" && JSON.stringify(f.value) === JSON.stringify(id)));
    if (taken) throw new ApiError("invalid", "level_id: Another entry already has this Level ID.", [{ row: null, column: null, field: "level_id", message: "Another entry already has this Level ID." }]);
    const entry = { key: key ?? `k${++counter}`, fields };
    entries = key && entries.some((e) => e.key === key) ? entries.map((e) => (e.key === key ? entry : e)) : [...entries, entry];
    return entry;
  });
  const remove = vi.fn(async (_collection: string, key: string) => {
    entries = entries.filter((e) => e.key !== key);
  });
  const move = vi.fn(async (_collection: string, key: string, to: number) => {
    const from = entries.findIndex((e) => e.key === key);
    const [moved] = entries.splice(from, 1);
    if (moved) entries.splice(Math.min(to, entries.length), 0, moved);
  });
  const api: Pick<Api, "listCollectionEntries" | "putCollectionEntry" | "deleteCollectionEntry" | "moveCollectionEntry"> = {
    listCollectionEntries: list,
    putCollectionEntry: put,
    deleteCollectionEntry: remove,
    moveCollectionEntry: move,
  };
  return { api, list, put, remove, move, entries: () => entries };
}

/** Renders `children` with the collections of `plugins` backed by `api`. Call it inside `render`. */
export function WithCollections(props: { api: ReturnType<typeof fakeCollectionsApi>["api"]; plugins?: Plugin[]; children: JSX.Element }): JSX.Element {
  const collections = createCollections(props.api, () => props.plugins ?? [GD]);
  return <CollectionsContext.Provider value={collections}>{props.children}</CollectionsContext.Provider>;
}
