import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { ApiError, type Occurrence } from "../lib/api";
import { createFakeApi } from "../test/fakeApi";
import { makeItem, makeOccurrence } from "../test/fixtures";
import { createRangeData } from "./rangeData";

const tick = () => new Promise((r) => setTimeout(r, 0));

const occurrence = (id: string): Occurrence => makeOccurrence(id, "2026-10-13", [540, 600]);

const range = (from: string) => ({ from, to: "2099-01-01" });

describe("createRangeData", () => {
  it("loads, keeps the data across a failing reload, and recovers", async () => {
    let mode: "ok" | "fail" = "ok";
    const api = createFakeApi({
      overrides: {
        occurrences: async () => {
          if (mode === "fail") throw new ApiError("internal", "boom");
          return [occurrence("a")];
        },
      },
    });
    await createRoot(async (dispose) => {
      const data = createRangeData(api, () => range("2026-10-12"));
      await tick();
      expect(data.loading()).toBe(false);
      expect(data.occurrences()).toHaveLength(1);
      expect(data.error()).toBeNull();

      mode = "fail";
      data.reload();
      await tick();
      expect(data.error()?.message).toBe("boom");
      expect(data.occurrences()).toHaveLength(1);

      mode = "ok";
      data.reload();
      await tick();
      expect(data.error()).toBeNull();
      dispose();
    });
  });

  it("requests the given range", async () => {
    const api = createFakeApi();
    await createRoot(async (dispose) => {
      createRangeData(api, () => ({ from: "2026-10-12", to: "2026-10-19" }));
      await tick();
      expect(api.occurrenceCalls).toEqual([{ from: "2026-10-12", to: "2026-10-19" }]);
      dispose();
    });
  });

  it("reloads when the range changes and ignores an answer that arrives late", async () => {
    const resolvers: Record<string, (list: Occurrence[]) => void> = {};
    const api = createFakeApi({
      overrides: {
        occurrences: (from) => new Promise((resolve) => (resolvers[from] = resolve)),
      },
    });
    await createRoot(async (dispose) => {
      const [start, setStart] = createSignal(range("2026-10-12"));
      const data = createRangeData(api, start);
      await tick();
      setStart(range("2026-10-19"));
      await tick();
      resolvers["2026-10-19"]?.([occurrence("new")]);
      await tick();
      resolvers["2026-10-12"]?.([occurrence("old")]);
      await tick();
      expect(data.occurrences().map((o) => o.item_id)).toEqual(["new"]);
      expect(data.loading()).toBe(false);
      dispose();
    });
  });
  it("follows the running timer with each load", async () => {
    let timer: ReturnType<typeof makeItem> | null = makeItem("a", {
      running: { date: "2026-10-13", since_ms: 5 },
    });
    const api = createFakeApi({
      overrides: { occurrences: async () => [occurrence("a")], runningItem: async () => timer },
    });
    await createRoot(async (dispose) => {
      const data = createRangeData(api, () => range("2026-10-12"));
      await tick();
      expect(data.running()).toEqual({ itemId: "a", date: "2026-10-13", sinceMs: 5 });
      timer = null;
      data.reload();
      await tick();
      expect(data.running()).toBeNull();
      dispose();
    });
  });

  it("loads the calendar even when the running timer cannot be read, and keeps the last known one", async () => {
    let fail = false;
    const api = createFakeApi({
      overrides: {
        occurrences: async () => [occurrence(fail ? "new" : "old")],
        runningItem: async () => {
          if (fail) throw new ApiError("internal", "no timer");
          return makeItem("a", { running: { date: "2026-10-13", since_ms: 9 } });
        },
      },
    });
    await createRoot(async (dispose) => {
      const data = createRangeData(api, () => range("2026-10-12"));
      await tick();
      fail = true;
      data.reload();
      await tick();
      expect(data.error()).toBeNull();
      expect(data.occurrences().map((o) => o.item_id)).toEqual(["new"]);
      expect(data.running()).toEqual({ itemId: "a", date: "2026-10-13", sinceMs: 9 });
      dispose();
    });
  });

  it("tells which range its occurrences are for, and counts only reloads", async () => {
    const api = createFakeApi({ overrides: { occurrences: async () => [occurrence("a")] } });
    await createRoot(async (dispose) => {
      const [from, setFrom] = createSignal("2026-10-12");
      const data = createRangeData(api, () => range(from()));
      expect(data.loadedRange()).toBeNull();
      await tick();
      expect(data.loadedRange()).toEqual({ from: "2026-10-12", to: "2099-01-01" });
      expect(data.reloads()).toBe(0);

      setFrom("2026-10-19"); // a new range is not a reload
      expect(data.loadedRange()?.from).toBe("2026-10-12"); // still the old one until it has loaded
      await tick();
      expect(data.loadedRange()?.from).toBe("2026-10-19");
      expect(data.reloads()).toBe(0);

      data.reload();
      expect(data.reloads()).toBe(1);
      dispose();
    });
  });
});
