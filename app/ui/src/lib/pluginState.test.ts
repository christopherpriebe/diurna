import { describe, expect, it } from "vitest";
import type { ItemOccupancy, Occupancy, Plugin, PluginsUpdate, Proposal, Warning } from "./api";
import { EMPTY_PLUGIN_STATE, applyResult, applyUpdate, backgroundTypes, dayWarningsFor, occupancyFor, pluginWarningsFor, warningsFor } from "./pluginState";

function warning(plugin: string, message: string, extra: Partial<Warning> = {}): Warning {
  return {
    plugin,
    field: null,
    severity: "conflict",
    message,
    stale: false,
    context_id: "a@2026-10-13",
    item_id: "a",
    occurrence_date: "2026-10-13",
    proposal: null,
    ...extra,
  };
}

function entry(itemId: string | null, date: string, extra: Partial<ItemOccupancy> = {}): ItemOccupancy {
  return {
    context_id: itemId ?? "proposal:p:k",
    item_id: itemId,
    occurrence_date: null,
    proposal: null,
    date,
    planned: { start: 480, end: 600 },
    actual: null,
    occupied: { start: 480, end: 600 },
    attachments: [],
    ...extra,
  };
}

function update(revision: number, extra: Partial<PluginsUpdate> = {}): PluginsUpdate {
  return {
    revision,
    proposals: { added: [], updated: [], removed: [] },
    planned: [],
    checked: [],
    warnings: [],
    day_warnings: [],
    plugin_warnings: [],
    stats: [],
    stale: [],
    stale_timing: [],
    occupancy: null,
    plugins: [],
    ...extra,
  };
}

describe("applyUpdate", () => {
  it("forgets the warnings and stats of a plugin that is no longer listed", () => {
    const plugin = (id: string) => ({ id }) as Plugin;
    const before = applyUpdate(
      EMPTY_PLUGIN_STATE,
      update(1, {
        plugins: [plugin("a"), plugin("b")],
        checked: ["a", "b"],
        warnings: [warning("a", "from a"), warning("b", "from b")],
        planned: ["a", "b"],
        stats: [{ plugin: "a", stats: [], stale: false }],
      }),
    ).state;
    const after = applyUpdate(before, update(2, { plugins: [plugin("b")] })).state;
    expect(after.warnings.map((w) => w.plugin)).toEqual(["b"]);
    expect(after.stats).toEqual([]);
    // An update that lists no plugins says nothing about who is gone.
    expect(applyUpdate(before, update(2)).state.warnings).toHaveLength(2);
  });

  it("drops an update older than the applied revision and says so", () => {
    const first = applyUpdate(EMPTY_PLUGIN_STATE, update(5, { checked: ["s"], warnings: [warning("s", "new")] }));
    const late = applyUpdate(first.state, update(4, { checked: ["s"], warnings: [] }));
    expect(late.dropped).toBe(true);
    expect(late.state).toBe(first.state);
  });

  it("applies an update of the same revision (a catch-up read of the same state)", () => {
    const first = applyUpdate(EMPTY_PLUGIN_STATE, update(5));
    expect(applyUpdate(first.state, update(5)).dropped).toBe(false);
  });

  it("replaces the warnings of checked plugins, also when none are listed, and keeps the others'", () => {
    const start = applyUpdate(
      EMPTY_PLUGIN_STATE,
      update(1, { checked: ["s", "o"], warnings: [warning("s", "sleep"), warning("o", "overhead")] }),
    ).state;
    const next = applyUpdate(start, update(2, { checked: ["s"], warnings: [] })).state;
    expect(next.warnings.map((w) => w.message)).toEqual(["overhead"]);
  });

  it("replaces the stats of planned plugins only", () => {
    const stat = (plugin: string, value: string) => ({ plugin, stats: [{ label: "x", value }], stale: false });
    const start = applyUpdate(EMPTY_PLUGIN_STATE, update(1, { planned: ["a", "b"], stats: [stat("a", "1"), stat("b", "1")] })).state;
    const next = applyUpdate(start, update(2, { planned: ["a"], stats: [stat("a", "2")] })).state;
    expect(next.stats.map((s) => `${s.plugin}${s.stats[0]?.value}`)).toEqual(["b1", "a2"]);
  });

  it("replaces the stale lists and the plugin list", () => {
    const start = applyUpdate(
      EMPTY_PLUGIN_STATE,
      update(1, { stale: [{ plugin: "s", hooks: ["check"], error: null }], stale_timing: [{ plugin: "o", extension: "o/e", error: null }] }),
    ).state;
    const next = applyUpdate(start, update(2)).state;
    expect(next.stale).toEqual([]);
    expect(next.staleTiming).toEqual([]);
  });

  it("keeps the occupancy when a run read no window", () => {
    const occupancy: Occupancy = { from: "2026-10-12", to: "2026-10-19", items: [entry("a", "2026-10-13")] };
    const start = applyUpdate(EMPTY_PLUGIN_STATE, update(1, { occupancy })).state;
    expect(applyUpdate(start, update(2, { occupancy: null })).state.occupancy).toBe(occupancy);
    const newer: Occupancy = { from: "2026-10-19", to: "2026-10-26", items: [] };
    expect(applyUpdate(start, update(3, { occupancy: newer })).state.occupancy).toBe(newer);
  });
});

const proposal = (key: string, extra: Partial<Proposal> = {}): Proposal => ({
  plugin: "core-sleep",
  key,
  context_id: `proposal:core-sleep:${key}`,
  type_id: "core-sleep/night",
  title: "Sleep",
  date: "2026-10-14",
  planned: { start: 1410, end: 1860 },
  plan: [],
  reason: "",
  mode: "standing",
  stale: false,
  ...extra,
});

describe("proposals", () => {
  const diff = (extra: Partial<PluginsUpdate["proposals"]>) => ({ added: [], updated: [], removed: [], ...extra });

  it("applies the diff of an event to the held proposals by plugin and key", () => {
    const start = applyUpdate(EMPTY_PLUGIN_STATE, update(1, { proposals: diff({ added: [proposal("a"), proposal("b")] }) })).state;
    const next = applyUpdate(
      start,
      update(2, { proposals: diff({ added: [proposal("c")], updated: [proposal("a", { stale: true })], removed: [{ plugin: "core-sleep", key: "b" }] }) }),
    ).state;
    expect(next.proposals.map((p) => [p.key, p.stale])).toEqual([["a", true], ["c", false]]);
  });

  it("replaces the held proposals with a full read of the state", () => {
    const start = applyUpdate(EMPTY_PLUGIN_STATE, update(1, { proposals: diff({ added: [proposal("a")] }) })).state;
    const read = applyUpdate(start, update(2, { proposals: diff({ added: [proposal("z")] }) }), true).state;
    expect(read.proposals.map((p) => p.key)).toEqual(["z"]);
  });
});

describe("occupancyFor", () => {
  const occupancy: Occupancy = {
    from: "2026-10-12",
    to: "2026-10-19",
    items: [
      entry("a", "2026-10-13"),
      entry("series", "2026-10-14", { occurrence_date: "2026-10-14" }),
      entry(null, "2026-10-14"),
    ],
  };

  it("keys stored items by occurrence and proposals by their context id", () => {
    const map = occupancyFor(occupancy, { from: "2026-10-12", to: "2026-10-19" });
    expect([...map.keys()]).toEqual(["a@2026-10-13", "series@2026-10-14", "proposal:p:k@2026-10-14"]);
  });

  it("is empty when the occupancy's window does not cover the window on screen", () => {
    expect(occupancyFor(occupancy, { from: "2026-10-19", to: "2026-10-26" }).size).toBe(0);
    expect(occupancyFor(occupancy, { from: "2026-10-11", to: "2026-10-19" }).size).toBe(0);
    expect(occupancyFor(null, { from: "2026-10-12", to: "2026-10-19" }).size).toBe(0);
  });

  it("serves a window inside the one it was computed for", () => {
    expect(occupancyFor(occupancy, { from: "2026-10-14", to: "2026-10-15" }).size).toBe(3);
  });
});

describe("warningsFor", () => {
  const all = [
    warning("s", "info", { severity: "info" }),
    warning("s", "conflict"),
    warning("s", "other day", { occurrence_date: "2026-10-14" }),
    warning("s", "one-off", { occurrence_date: null }),
    warning("s", "other item", { item_id: "b" }),
  ];

  it("picks the warnings of the item and the occurrence, worst first", () => {
    expect(warningsFor(all, "a", "2026-10-13").map((w) => w.message)).toEqual(["conflict", "one-off", "info"]);
  });
});

describe("backgroundTypes", () => {
  it("collects the item types on the background layer", () => {
    const plugin = (id: string, layers: ("block" | "background")[]): Plugin =>
      ({
        id,
        provides: {
          item_types: layers.map((layer, i) => ({ id: `${id}/t${i}`, layer })),
          extensions: [],
          settings: [],
        },
      }) as unknown as Plugin;
    expect([...backgroundTypes([plugin("core", ["block"]), plugin("sleep", ["background", "block"])])]).toEqual(["sleep/t0"]);
  });
});

describe("applyResult", () => {
  const ghost: Proposal = {
    plugin: "run",
    key: "r1",
    context_id: "proposal:run:r1",
    type_id: "run/run",
    title: "Run",
    date: "2026-10-17",
    planned: { start: 540, end: 600 },
    plan: [],
    reason: "",
    mode: "ghost",
    stale: false,
  };
  const diff = { added: [], updated: [], removed: [{ plugin: "run", key: "r1" }] };
  const held = applyUpdate(EMPTY_PLUGIN_STATE, update(5, { proposals: { added: [ghost], updated: [], removed: [] } })).state;

  it("removes the proposal and moves the revision up", () => {
    const next = applyResult(held, diff, 6);
    expect(next.proposals).toEqual([]);
    expect(next.revision).toBe(6);
  });

  it("ignores a result older than the state, which an event already moved past", () => {
    expect(applyResult(held, diff, 4)).toBe(held);
  });

  it("applies a result of the same revision", () => {
    expect(applyResult(held, diff, 5).proposals).toEqual([]);
  });
});

describe("day and plugin warnings", () => {
  const day = (plugin: string, d: string, message: string, severity: "info" | "warn" | "conflict" = "warn") => ({
    plugin,
    day: d,
    severity,
    message,
    stale: false,
  });
  const own = (plugin: string, message: string, severity: "info" | "warn" | "conflict" = "warn") => ({ plugin, severity, message, stale: false });

  it("replaces them for the plugins that were checked and keeps the others'", () => {
    const first = applyUpdate(
      EMPTY_PLUGIN_STATE,
      update(1, {
        checked: ["a", "b"],
        day_warnings: [day("a", "2026-10-13", "a-day"), day("b", "2026-10-13", "b-day")],
        plugin_warnings: [own("a", "a-own"), own("b", "b-own")],
      }),
    );
    const second = applyUpdate(first.state, update(2, { checked: ["a"], day_warnings: [day("a", "2026-10-14", "a-new")] }));
    expect(second.state.dayWarnings.map((w) => w.message)).toEqual(["b-day", "a-new"]);
    expect(second.state.pluginWarnings.map((w) => w.message)).toEqual(["b-own"]);
  });

  it("forgets those of a plugin that is gone", () => {
    const first = applyUpdate(
      EMPTY_PLUGIN_STATE,
      update(1, { plugins: [{ id: "a" } as Plugin, { id: "b" } as Plugin], checked: ["a", "b"], day_warnings: [day("a", "2026-10-13", "x")], plugin_warnings: [own("a", "y")] }),
    );
    const second = applyUpdate(first.state, update(2, { plugins: [{ id: "b" } as Plugin] }));
    expect(second.state.dayWarnings).toEqual([]);
    expect(second.state.pluginWarnings).toEqual([]);
  });

  it("picks one day's or one plugin's warnings, worst first", () => {
    const days = [day("a", "2026-10-13", "mild", "info"), day("a", "2026-10-14", "other"), day("b", "2026-10-13", "bad", "conflict")];
    expect(dayWarningsFor(days, "2026-10-13").map((w) => w.message)).toEqual(["bad", "mild"]);
    const plugins = [own("a", "mild", "info"), own("b", "elsewhere"), own("a", "bad", "conflict")];
    expect(pluginWarningsFor(plugins, "a").map((w) => w.message)).toEqual(["bad", "mild"]);
  });
});
