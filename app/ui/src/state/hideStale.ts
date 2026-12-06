/**
 * Which plugins' stale proposals the user chose to hide ("Hide stale
 * proposals" under a degraded plugin in Settings). A UI preference of this
 * viewer, kept in `localStorage` so it survives a restart; where storage is
 * unavailable it lasts for the session.
 *
 * @module
 */
import { type Accessor, createSignal } from "solid-js";

/** The `localStorage` key of the hidden plugin ids (a JSON array). */
export const HIDE_STALE_KEY = "diurna.hideStale";

/** The slice of `Storage` used here. */
export type KeyValueStore = Pick<Storage, "getItem" | "setItem">;

/** The hidden plugins and the switch. */
export interface HideStale {
  /** The ids of the plugins whose stale ghosts are hidden. */
  hidden: Accessor<ReadonlySet<string>>;
  /** Flip it for one plugin. */
  toggle: (plugin: string) => void;
}

/** The browser's storage (shared with the other view preferences), or `null` where it is not available (access can throw). */
export function browserStorage(): KeyValueStore | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}

/** The ids stored under {@link HIDE_STALE_KEY}; anything unreadable counts as none. */
function load(store: KeyValueStore | null): Set<string> {
  try {
    const parsed: unknown = JSON.parse(store?.getItem(HIDE_STALE_KEY) ?? "[]");
    return new Set(Array.isArray(parsed) ? parsed.filter((id): id is string => typeof id === "string") : []);
  } catch {
    return new Set();
  }
}

/** Create the switch over `store` (the browser's `localStorage` by default). Call it inside a reactive owner. */
export function createHideStale(store: KeyValueStore | null = browserStorage()): HideStale {
  const [hidden, setHidden] = createSignal<ReadonlySet<string>>(load(store));
  return {
    hidden,
    toggle: (plugin) => {
      const next = new Set(hidden());
      if (!next.delete(plugin)) next.add(plugin);
      setHidden(next);
      try {
        store?.setItem(HIDE_STALE_KEY, JSON.stringify([...next]));
      } catch {
        // Storage is full or blocked: the choice holds for this session.
      }
    },
  };
}
