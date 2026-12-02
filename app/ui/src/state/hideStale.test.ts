import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import { HIDE_STALE_KEY, createHideStale } from "./hideStale";

const memoryStore = (initial?: string) => {
  const data = new Map<string, string>(initial ? [[HIDE_STALE_KEY, initial]] : []);
  return { data, getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v) };
};

describe("createHideStale", () => {
  it("toggles a plugin and keeps the choice in storage", () => {
    const store = memoryStore();
    createRoot((dispose) => {
      const hide = createHideStale(store);
      hide.toggle("running");
      expect(hide.hidden().has("running")).toBe(true);
      expect(store.data.get(HIDE_STALE_KEY)).toBe('["running"]');
      hide.toggle("running");
      expect(hide.hidden().size).toBe(0);
      dispose();
    });
  });

  it("starts from what is stored and ignores garbage", () => {
    createRoot((dispose) => {
      expect([...createHideStale(memoryStore('["a",3]')).hidden()]).toEqual(["a"]);
      expect(createHideStale(memoryStore("{nope")).hidden().size).toBe(0);
      dispose();
    });
  });

  it("works without storage and when storage throws", () => {
    const broken = {
      getItem: () => {
        throw new Error("blocked");
      },
      setItem: () => {
        throw new Error("blocked");
      },
    };
    createRoot((dispose) => {
      for (const store of [null, broken]) {
        const hide = createHideStale(store);
        hide.toggle("x");
        expect(hide.hidden().has("x")).toBe(true);
      }
      dispose();
    });
  });
});
