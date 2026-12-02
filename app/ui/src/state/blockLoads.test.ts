import { batch, createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { ApiError, type BlockLoad } from "../lib/api";
import { deferred, tick } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import { makeBlockLoad } from "../test/todoFixtures";
import { createBlockLoads } from "./blockLoads";

const range = { from: "2026-10-12", to: "2026-10-19" };
/** A view showing `range` with the Wednesday of that week selected. */
const view = { range: () => range, selected: () => "2026-10-14" };

describe("createBlockLoads", () => {
  it("looks a load up by block and date", async () => {
    const load = makeBlockLoad("dw", "2026-10-13", { linked_open: 3, linked_done: 2 });
    const api = createFakeApi({ overrides: { blockLoads: async () => [load] } });
    await createRoot(async (dispose) => {
      const loads = createBlockLoads(api, view, () => 1);
      await tick();
      expect(loads.get("dw", "2026-10-13")).toEqual(load);
      expect(loads.get("dw", "2026-10-14")).toBeUndefined();
      expect(loads.between("2026-10-13", "2026-10-13")).toEqual([load]);
      expect(loads.between("2026-10-14", "2026-10-18")).toEqual([]);
      dispose();
    });
  });

  it("asks for the whole selected week when the view shows one day", async () => {
    const calls: [string, string][] = [];
    const api = createFakeApi({
      overrides: {
        blockLoads: async (from, to) => {
          calls.push([from, to]);
          return [];
        },
      },
    });
    await createRoot(async (dispose) => {
      createBlockLoads(api, { range: () => ({ from: "2026-10-14", to: "2026-10-15" }), selected: () => "2026-10-14" }, () => 1);
      await tick();
      expect(calls).toEqual([["2026-10-12", "2026-10-18"]]);
      dispose();
    });
  });

  it("reads again when the todos loaded, and waits for the first todo load", async () => {
    let calls = 0;
    const api = createFakeApi({
      overrides: {
        blockLoads: async () => {
          calls += 1;
          return [];
        },
      },
    });
    await createRoot(async (dispose) => {
      const [todoLoads, setTodoLoads] = createSignal(0);
      createBlockLoads(api, view, todoLoads);
      await tick();
      expect(calls).toBe(0); // startup: the first todo load is still to come
      setTodoLoads(1);
      await tick();
      expect(calls).toBe(1);
      setTodoLoads(2);
      await tick();
      expect(calls).toBe(2);
      dispose();
    });
  });

  it("reads again when the range changes, not when the selection moves inside the widened range", async () => {
    const calls: [string, string][] = [];
    const api = createFakeApi({
      overrides: {
        blockLoads: async (from, to) => {
          calls.push([from, to]);
          return [];
        },
      },
    });
    await createRoot(async (dispose) => {
      const [selected, setSelected] = createSignal("2026-10-14");
      const [shown, setShown] = createSignal({ from: "2026-10-14", to: "2026-10-15" });
      const loads = createBlockLoads(api, { range: shown, selected }, () => 1);
      await tick();
      expect(calls).toEqual([["2026-10-12", "2026-10-18"]]);
      expect(loads.loadedRange()).toEqual({ from: "2026-10-12", to: "2026-10-18" });
      // Another day of the same week: the widened range is the same week.
      batch(() => {
        setSelected("2026-10-16");
        setShown({ from: "2026-10-16", to: "2026-10-17" });
      });
      await tick();
      expect(calls).toHaveLength(1);
      // The next week: a new range.
      batch(() => {
        setSelected("2026-10-20");
        setShown({ from: "2026-10-20", to: "2026-10-21" });
      });
      await tick();
      expect(calls).toEqual([
        ["2026-10-12", "2026-10-18"],
        ["2026-10-19", "2026-10-25"],
      ]);
      expect(loads.loadedRange()).toEqual({ from: "2026-10-19", to: "2026-10-25" });
      dispose();
    });
  });

  it("drops an answer that arrives after a newer read began", async () => {
    const pending: ReturnType<typeof deferred<BlockLoad[]>>[] = [];
    const api = createFakeApi({
      overrides: {
        blockLoads: () => {
          const next = deferred<BlockLoad[]>();
          pending.push(next);
          return next.promise;
        },
      },
    });
    await createRoot(async (dispose) => {
      const [todoLoads, setTodoLoads] = createSignal(1);
      const loads = createBlockLoads(api, view, todoLoads);
      await tick();
      setTodoLoads(2);
      await tick();
      expect(pending).toHaveLength(2);
      pending[1]?.resolve([makeBlockLoad("dw", "2026-10-13", { linked_done: 4 })]);
      await tick();
      pending[0]?.resolve([makeBlockLoad("dw", "2026-10-13", { linked_done: 1 })]);
      await tick();
      expect(loads.get("dw", "2026-10-13")?.linked_done).toBe(4);
      dispose();
    });
  });

  it("keeps the loads on screen when a read fails, and says nothing", async () => {
    let fail = false;
    const api = createFakeApi({
      overrides: {
        blockLoads: async () => {
          if (fail) throw new ApiError("internal", "boom");
          return [makeBlockLoad("dw", "2026-10-13", { linked_done: 1 })];
        },
      },
    });
    await createRoot(async (dispose) => {
      const [todoLoads, setTodoLoads] = createSignal(1);
      const loads = createBlockLoads(api, view, todoLoads);
      await tick();
      fail = true;
      setTodoLoads(2);
      await tick();
      expect(loads.get("dw", "2026-10-13")?.linked_done).toBe(1);
      expect(loads.failed()).toBe(true);
      fail = false;
      setTodoLoads(3);
      await tick();
      expect(loads.failed()).toBe(false);
      dispose();
    });
  });
});
