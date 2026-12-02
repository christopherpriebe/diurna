import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { type Api, ApiError, type FieldValue, type Item } from "../lib/api";
import { tick } from "../test/async";
import { createFakeApi } from "../test/fakeApi";
import { makeItem } from "../test/fixtures";
import { createDetail } from "./detail";

const gym = makeItem("gym", { recur: "weekly", date: "2026-10-06" });
const one = makeItem("one");
const distance: FieldValue = { number: 8 };

/** An open panel on `item` over an api whose `setPluginField` is `write`. */
async function withPanel(
  item: Item,
  write: Api["setPluginField"],
  run: (detail: ReturnType<typeof createDetail>) => Promise<void>,
  fields: Api["pluginFields"] = async () => [],
) {
  const api = createFakeApi({ items: [item], overrides: { setPluginField: write, pluginFields: fields } });
  await createRoot(async (dispose) => {
    const detail = createDetail(api, { select: vi.fn() }, { reload: vi.fn() });
    detail.open(item.id, "2026-10-13");
    await tick();
    await run(detail);
    dispose();
  });
}

describe("detail.setPluginField", () => {
  it("writes a one-off's value on its own day", async () => {
    const write = vi.fn(async () => {});
    await withPanel(one, write, async (detail) => {
      expect(await detail.setPluginField("running", "distance", "plan", distance)).toEqual({ ok: true });
    });
    expect(write).toHaveBeenCalledWith({ item_id: "one", date: "2026-10-13", plugin: "running", key: "distance", phase: "plan" }, distance);
  });

  it("writes a repeating item's plan value for this day, or for the series with scope all", async () => {
    const write = vi.fn<Api["setPluginField"]>(async () => {});
    await withPanel(gym, write, async (detail) => {
      await detail.setPluginField("running", "distance", "plan", distance);
      detail.setScope("all");
      await detail.setPluginField("running", "distance", "plan", distance);
    });
    expect(write.mock.calls.map(([slot]) => slot.date)).toEqual(["2026-10-13", null]);
  });

  it("keeps an actual-phase value on the day whatever the scope", async () => {
    const write = vi.fn(async () => {});
    await withPanel(gym, write, async (detail) => {
      detail.setScope("all");
      await detail.setPluginField("running", "distance", "actual", distance);
    });
    expect(write).toHaveBeenCalledWith({ item_id: "gym", date: "2026-10-13", plugin: "running", key: "distance", phase: "actual" }, distance);
  });

  it("refuses a plan value for This and later without calling the api", async () => {
    const write = vi.fn(async () => {});
    await withPanel(gym, write, async (detail) => {
      detail.setScope("future");
      expect(await detail.setPluginField("running", "distance", "plan", distance)).toEqual({ failed: true });
      expect(detail.error()).toMatch(/This day or All days/);
    });
    expect(write).not.toHaveBeenCalled();
  });

  it("hands a rejected value back for the field to show, leaving the panel's own error alone", async () => {
    const write = vi.fn(async () => {
      throw new ApiError("invalid", "distance must be at least 0");
    });
    await withPanel(one, write, async (detail) => {
      expect(await detail.setPluginField("running", "distance", "plan", { number: -1 })).toEqual({ invalid: "distance must be at least 0", problems: [] });
      expect(detail.error()).toBeNull();
    });
  });

  it("hands the problems of a refused table back with their row and column", async () => {
    const problems = [{ row: 1, column: "name", field: null, message: "Taken." }];
    const write = vi.fn(async () => {
      throw new ApiError("invalid", "climbs, row 2, name: Taken.", problems);
    });
    await withPanel(one, write, async (detail) => {
      expect(await detail.setPluginField("running", "climbs", "plan", { rows: [] })).toEqual({
        invalid: "climbs, row 2, name: Taken.",
        problems,
      });
    });
  });

  it("shows any other failure in the panel", async () => {
    const write = vi.fn(async () => {
      throw new ApiError("internal", "disk full");
    });
    await withPanel(one, write, async (detail) => {
      expect(await detail.setPluginField("running", "distance", "plan", distance)).toEqual({ failed: true });
      expect(detail.error()).toBe("disk full");
    });
  });

  it("reads the fields again after a write and with every load", async () => {
    const read = vi.fn(async () => [{ plugin: "running", plan: [{ key: "distance", value: distance }], actual: [] }]);
    await withPanel(one, async () => {}, async (detail) => {
      expect(detail.logged()?.fields).toHaveLength(1);
      const before = read.mock.calls.length;
      await detail.setPluginField("running", "distance", "plan", distance);
      expect(read.mock.calls.length).toBeGreaterThan(before);
    }, read);
  });

  it("still shows the panel when the fields cannot be read, and keeps the reason", async () => {
    await withPanel(one, async () => {}, async (detail) => {
      expect(detail.logged()).toEqual({ actual: null, note: "", dayNote: "", fields: [], seriesFields: [], fieldsError: "nope" });
    }, async () => {
      throw new ApiError("internal", "nope");
    });
  });
});

describe("detail.clearPluginField", () => {
  const clearing = async (item: Item, run: (detail: ReturnType<typeof createDetail>) => Promise<void>) => {
    const clear = vi.fn<Api["clearPluginField"]>(async () => {});
    const api = createFakeApi({ items: [item], overrides: { clearPluginField: clear, pluginFields: async () => [] } });
    await createRoot(async (dispose) => {
      const detail = createDetail(api, { select: vi.fn() }, { reload: vi.fn() });
      detail.open(item.id, "2026-10-13");
      await tick();
      await run(detail);
      dispose();
    });
    return clear;
  };

  it("clears a one-off's value on its own day", async () => {
    const clear = await clearing(one, async (d) => expect(await d.clearPluginField("running", "distance", "plan")).toEqual({ ok: true }));
    expect(clear).toHaveBeenCalledWith({ item_id: "one", date: "2026-10-13", plugin: "running", key: "distance", phase: "plan" });
  });

  it("clears in the scope: this day, the series with All days, and always the day for an actual", async () => {
    const clear = await clearing(gym, async (d) => {
      await d.clearPluginField("running", "distance", "plan");
      d.setScope("all");
      await d.clearPluginField("running", "distance", "plan");
      await d.clearPluginField("running", "distance", "actual");
      // Use series value: this day's own value, whatever the scope.
      await d.clearPluginField("running", "distance", "plan", "day");
    });
    expect(clear.mock.calls.map(([slot]) => [slot.date, slot.phase])).toEqual([
      ["2026-10-13", "plan"],
      [null, "plan"],
      ["2026-10-13", "actual"],
      ["2026-10-13", "plan"],
    ]);
  });

  it("refuses to clear for This and later, but still clears a day's own value", async () => {
    const clear = await clearing(gym, async (d) => {
      d.setScope("future");
      expect(await d.clearPluginField("running", "distance", "plan")).toEqual({ failed: true });
      expect(await d.clearPluginField("running", "distance", "plan", "day")).toEqual({ ok: true });
    });
    expect(clear).toHaveBeenCalledTimes(1);
  });

  it("reads the series-level values of a repeating item beside the merged ones, and none for a one-off", async () => {
    const read = vi.fn<Api["pluginFields"]>(async () => []);
    await withPanel(gym, async () => {}, async (d) => {
      expect(d.logged()?.seriesFields).toEqual([]);
    }, read);
    expect(read.mock.calls.map((c) => c[1])).toEqual(["2026-10-13", null]);
    const readOne = vi.fn<Api["pluginFields"]>(async () => []);
    await withPanel(one, async () => {}, async () => {}, readOne);
    expect(readOne.mock.calls.map((c) => c[1])).toEqual(["2026-10-13"]);
  });
});
