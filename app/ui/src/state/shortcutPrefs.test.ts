import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import { SHORTCUTS_KEY, createShortcutPrefs } from "./shortcutPrefs";

/** A `Storage` stand-in over a map. */
function memory(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v), data };
}

describe("createShortcutPrefs", () => {
  it("has the single keys on until they are turned off", () => {
    createRoot((dispose) => {
      expect(createShortcutPrefs(memory()).singleKeys()).toBe(true);
      dispose();
    });
  });

  it("keeps the choice under a diurna key and reads it back in the next session", () => {
    createRoot((dispose) => {
      const store = memory();
      const prefs = createShortcutPrefs(store);
      prefs.setSingleKeys(false);
      expect(prefs.singleKeys()).toBe(false);
      expect(SHORTCUTS_KEY).toBe("diurna.shortcuts");
      expect(JSON.parse(store.data.get(SHORTCUTS_KEY) ?? "null")).toEqual({ singleKeys: false });
      expect(createShortcutPrefs(store).singleKeys()).toBe(false);
      prefs.setSingleKeys(true);
      expect(createShortcutPrefs(store).singleKeys()).toBe(true);
      dispose();
    });
  });

  it.each(["not json", "[]", "null", '{"singleKeys":"no"}', "{}"])("counts %s as the default", (raw) => {
    createRoot((dispose) => {
      expect(createShortcutPrefs(memory({ [SHORTCUTS_KEY]: raw })).singleKeys()).toBe(true);
      dispose();
    });
  });

  it("holds the choice for the session when storage refuses", () => {
    createRoot((dispose) => {
      const prefs = createShortcutPrefs({
        getItem: () => null,
        setItem: () => {
          throw new Error("full");
        },
      });
      prefs.setSingleKeys(false);
      expect(prefs.singleKeys()).toBe(false);
      dispose();
    });
  });

  it("works without storage", () => {
    createRoot((dispose) => {
      const prefs = createShortcutPrefs(null);
      prefs.setSingleKeys(false);
      expect(prefs.singleKeys()).toBe(false);
      dispose();
    });
  });
});
