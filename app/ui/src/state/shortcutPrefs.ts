/**
 * The keyboard preference of this machine: whether the single-character
 * shortcuts (`s`, `n`, `f`, `=`, Delete, ...) act on their own (D109). Off
 * leaves only the combinations with ⌘, Ctrl or Alt, which meets WCAG 2.1.4
 * (Character Key Shortcuts) for people who use speech input or press keys by
 * accident. Kept in `localStorage` like the grid view (`gridView`, D94) and
 * read when the app state is created; where storage is unavailable the choice
 * lasts for the session.
 *
 * @module
 */
import { type Accessor, createSignal } from "solid-js";
import { type KeyValueStore, browserStorage } from "./hideStale";

/** The `localStorage` key of the preference (JSON, `{ "singleKeys": boolean }`). */
export const SHORTCUTS_KEY = "diurna.shortcuts";

/** The keyboard preferences. */
export interface ShortcutPrefs {
  /** Whether the single-character shortcuts work (default `true`). */
  singleKeys: Accessor<boolean>;
  /** Turn them on or off. */
  setSingleKeys: (on: boolean) => void;
}

/** Whether the single keys are on in the stored text: anything missing or of the wrong shape counts as on. */
function load(store: KeyValueStore | null): boolean {
  try {
    const value: unknown = JSON.parse(store?.getItem(SHORTCUTS_KEY) ?? "null");
    if (typeof value !== "object" || value === null || Array.isArray(value)) return true;
    const on = (value as Record<string, unknown>).singleKeys;
    return typeof on === "boolean" ? on : true;
  } catch {
    return true;
  }
}

/** Create the preferences over `store` (the browser's `localStorage` by default). Call it inside a reactive owner. */
export function createShortcutPrefs(store: KeyValueStore | null = browserStorage()): ShortcutPrefs {
  const [singleKeys, setSingleKeys] = createSignal(load(store));
  return {
    singleKeys,
    setSingleKeys: (on) => {
      setSingleKeys(on);
      try {
        store?.setItem(SHORTCUTS_KEY, JSON.stringify({ singleKeys: on }));
      } catch {
        // Storage is full or blocked: the choice holds for this session.
      }
    },
  };
}
