/**
 * The entries of the plugin collections the screen shows: the editor in
 * Settings → Plugins and the `ref` pickers in the detail panel and the row
 * editor. A collection is loaded the first time something asks for its
 * entries and read again after every write of its own and after an undo
 * (`refresh`), so an open picker never offers an entry that is gone.
 *
 * The backend checks every put (the collection's field definitions, `unique`,
 * the plugin's validator); a refusal comes back as a message with `problems`
 * that name the field of each, for the form to show beside the field.
 *
 * @module
 */
import { createContext, createSignal, untrack, useContext } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import type { Accessor } from "solid-js";
import { type Api, type CollectionDef, type Entry, type Field, type Plugin, type Problem, normalizeError } from "../lib/api";

/** What came of putting an entry: it was stored, or refused (or failed) with a message and the problems the backend named. */
export type PutResult = { ok: Entry } | { invalid: string; problems: readonly Problem[] };

/** The collections of the installed plugins and their entries. */
export interface Collections {
  /** The definition of the collection `id` in the manifest of an installed plugin, else `undefined`. */
  def: (id: string) => CollectionDef | undefined;
  /** The plugin that owns the collection `id`. */
  owner: (id: string) => Plugin | undefined;
  /** The entries of the collection `id` in the user's order; `undefined` until they are loaded (reading them starts the load). */
  entries: (id: string) => readonly Entry[] | undefined;
  /** Why the entries of `id` could not be loaded, else `null`. */
  loadError: (id: string) => string | null;
  /** Add an entry (`key` null) or replace the entry `key`. */
  put: (id: string, key: string | null, fields: Field[]) => Promise<PutResult>;
  /** Delete an entry. Resolves to the message of a failure, else `null`. */
  remove: (id: string, key: string) => Promise<string | null>;
  /** Move an entry to place `to`. Resolves to the message of a failure, else `null`. */
  move: (id: string, key: string, to: number) => Promise<string | null>;
  /** Read every loaded collection again (after an undo, which may have reverted a write). */
  refresh: () => Promise<void>;
}

/** Create the collections state over the plugins' list. Call it inside a reactive owner. */
export function createCollections(
  api: Pick<Api, "listCollectionEntries" | "putCollectionEntry" | "deleteCollectionEntry" | "moveCollectionEntry">,
  plugins: Accessor<readonly Plugin[]>,
): Collections {
  const [entries, setEntries] = createStore<Record<string, Entry[]>>({});
  const [errors, setErrors] = createSignal<Record<string, string>>({});
  const requested = new Set<string>();
  /** The newest read started for each collection: an answer that is not for it is older than what is shown and dropped. */
  const reads = new Map<string, number>();

  const owner = (id: string) => plugins().find((p) => (p.provides.collections ?? []).some((c) => c.id === id));
  const def = (id: string) => owner(id)?.provides.collections.find((c) => c.id === id);

  /**
   * Read the entries of `id`; a failure is remembered (and the entries kept), a success clears it. Only the latest read
   * for each id is applied, so a slow answer cannot overwrite a newer one (a write followed by an undo reads twice).
   */
  const load = async (id: string): Promise<void> => {
    requested.add(id);
    const read = (reads.get(id) ?? 0) + 1;
    reads.set(id, read);
    try {
      const answer = await api.listCollectionEntries(id);
      if (reads.get(id) !== read) return;
      setEntries(id, reconcile(answer, { key: "key" }));
      setErrors((held) => (id in held ? Object.fromEntries(Object.entries(held).filter(([k]) => k !== id)) : held));
    } catch (error) {
      if (reads.get(id) !== read) return;
      setErrors((held) => ({ ...held, [id]: normalizeError(error).message }));
    }
  };

  return {
    def,
    owner,
    entries: (id) => {
      if (!requested.has(id)) untrack(() => void load(id));
      return entries[id];
    },
    loadError: (id) => errors()[id] ?? null,
    put: async (id, key, fields) => {
      try {
        const stored = await api.putCollectionEntry(id, key, fields);
        await load(id);
        return { ok: stored };
      } catch (error) {
        const e = normalizeError(error);
        return e.code === "invalid"
          ? { invalid: e.message, problems: e.problems }
          : { invalid: `Could not save: ${e.message}`, problems: [] };
      }
    },
    remove: async (id, key) => {
      try {
        await api.deleteCollectionEntry(id, key);
      } catch (error) {
        return `Could not delete: ${normalizeError(error).message}`;
      }
      await load(id);
      return null;
    },
    move: async (id, key, to) => {
      try {
        await api.moveCollectionEntry(id, key, to);
      } catch (error) {
        return `Could not move: ${normalizeError(error).message}`;
      }
      await load(id);
      return null;
    },
    refresh: async () => {
      await Promise.all([...requested].map(load));
    },
  };
}

/** What a component sees when no provider is above it: no collections at all. */
const NONE: Collections = {
  def: () => undefined,
  owner: () => undefined,
  entries: () => undefined,
  loadError: () => null,
  put: async () => ({ invalid: "No collections are available.", problems: [] }),
  remove: async () => "No collections are available.",
  move: async () => "No collections are available.",
  refresh: async () => {},
};

/** Provides the {@link Collections} to the pickers and editors below it. */
export const CollectionsContext = createContext<Collections>(NONE);

/** The collections of the app (empty outside a provider, so a picker in a test without one shows nothing to pick). */
export const useCollections = (): Collections => useContext(CollectionsContext);
