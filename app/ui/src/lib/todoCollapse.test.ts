import { describe, expect, it } from "vitest";
import { collapseKey, readCollapsed, writeCollapsed } from "./todoCollapse";

const memory = (initial: Record<string, string> = {}) => {
  const data = { ...initial };
  return { data, getItem: (k: string) => data[k] ?? null, setItem: (k: string, v: string) => void (data[k] = v) };
};

describe("collapsed todos in storage", () => {
  it("keeps one list per surface", () => {
    const storage = memory();
    writeCollapsed(storage, "sidebar", new Set(["a", "b"]));
    writeCollapsed(storage, "panel", new Set(["c"]));
    expect([...readCollapsed(storage, "sidebar")]).toEqual(["a", "b"]);
    expect([...readCollapsed(storage, "panel")]).toEqual(["c"]);
    expect(collapseKey("sidebar")).not.toBe(collapseKey("panel"));
  });

  it("reads nothing from missing, broken or foreign data", () => {
    expect(readCollapsed(null, "sidebar").size).toBe(0);
    expect(readCollapsed(memory(), "sidebar").size).toBe(0);
    expect(readCollapsed(memory({ [collapseKey("sidebar")]: "{" }), "sidebar").size).toBe(0);
    expect(readCollapsed(memory({ [collapseKey("sidebar")]: '{"a":1}' }), "sidebar").size).toBe(0);
    expect([...readCollapsed(memory({ [collapseKey("sidebar")]: '["a",3,null,"b"]' }), "sidebar")]).toEqual(["a", "b"]);
  });

  it("swallows a storage that throws", () => {
    const broken = {
      getItem: () => {
        throw new Error("no");
      },
      setItem: () => {
        throw new Error("full");
      },
    };
    expect(readCollapsed(broken, "sidebar").size).toBe(0);
    expect(() => writeCollapsed(broken, "sidebar", new Set(["a"]))).not.toThrow();
  });
});
