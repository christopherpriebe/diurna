import { describe, expect, it } from "vitest";
import type { Plugin, Proposal } from "./api";
import { EMPTY_PLUGIN_STATE, type PluginState } from "./pluginState";
import {
  compareProposals,
  formatFieldValue,
  ghostInfos,
  ghostProposals,
  isStale,
  overheadSummary,
  proposalFields,
  rangeWords,
  stepFocus,
  stripSummary,
  visibleGhosts,
} from "./proposals";

const proposal = (key: string, date: string, start: number, extra: Partial<Proposal> = {}): Proposal => ({
  plugin: "running",
  key,
  context_id: `proposal:running:${key}`,
  type_id: "running/run",
  title: `Run ${key}`,
  date,
  planned: { start, end: start + 45 },
  plan: [],
  reason: "because",
  mode: "ghost",
  stale: false,
  ...extra,
});

const plugin = (extra: Partial<Plugin> = {}): Plugin => ({
  id: "running",
  name: "Running",
  version: "0.1.0",
  builtin: false,
  provides: {
    item_types: [
      {
        id: "running/run",
        label: "Run",
        color: "#000",
        layer: "block",
        default_minutes: 45,
        fields: [
          { key: "pace", label: "Pace", kind: { duration: { unit: null, min: null, max: null } }, phase: "plan" },
          { key: "distance", label: "Distance", kind: { number: { unit: "km", min: null, max: null } }, phase: "plan" },
          { key: "effort", label: "Effort", kind: { text: { multiline: false } }, phase: "actual" },
        ],
      },
    ],
    extensions: [],
    collections: [], commands: [], settings: [],
  },
  hooks: [],
  reads: [],
  reads_collections: [],
  permissions: [],
  enabled: true,
  health: { state: "healthy", error: null, consecutive_failures: 0 },
  call_micros: null,
  ...extra,
});

const state = (extra: Partial<PluginState> = {}): PluginState => ({ ...EMPTY_PLUGIN_STATE, plugins: [plugin()], ...extra });

describe("visibleGhosts and stepFocus", () => {
  const sun = proposal("b", "2026-10-18", 600);
  const sat2 = proposal("a2", "2026-10-17", 900);
  const sat1 = proposal("a1", "2026-10-17", 540);
  const standing = proposal("s", "2026-10-17", 100, { mode: "standing" });
  const later = proposal("z", "2026-10-26", 100);
  const list = visibleGhosts([sun, standing, sat2, later, sat1], ["2026-10-17", "2026-10-18"]);

  it("keeps the ghosts of the shown days in time order", () => {
    expect(list.map((p) => p.key)).toEqual(["a1", "a2", "b"]);
    expect([sat2, sat1].sort(compareProposals).map((p) => p.key)).toEqual(["a1", "a2"]);
  });

  it("leaves out ghosts of a background type", () => {
    const night = proposal("n", "2026-10-17", 0, { type_id: "core-sleep/night" });
    expect(visibleGhosts([night, sat1], ["2026-10-17"], (t) => t === "core-sleep/night").map((p) => p.key)).toEqual(["a1"]);
  });

  it("steps forward and wraps, starting at the first", () => {
    expect(stepFocus(list, null, 1)?.key).toBe("a1");
    expect(stepFocus(list, sat1, 1)?.key).toBe("a2");
    expect(stepFocus(list, sun, 1)?.key).toBe("a1");
  });

  it("steps back and wraps, starting at the last", () => {
    expect(stepFocus(list, null, -1)?.key).toBe("b");
    expect(stepFocus(list, sat1, -1)?.key).toBe("b");
    expect(stepFocus(list, sun, -1)?.key).toBe("a2");
  });

  it("starts over when the focused proposal is gone, and has nowhere to go without ghosts", () => {
    expect(stepFocus(list, later, 1)?.key).toBe("a1");
    expect(stepFocus([], null, 1)).toBeNull();
  });
});

describe("stale", () => {
  it("is the proposal's own flag or a stale plugin", () => {
    const stale = { stale: [{ plugin: "running", hooks: ["plan" as const], error: null }] };
    expect(isStale(proposal("a", "2026-10-17", 0), { stale: [] })).toBe(false);
    expect(isStale(proposal("a", "2026-10-17", 0, { stale: true }), { stale: [] })).toBe(true);
    expect(isStale(proposal("a", "2026-10-17", 0), stale)).toBe(true);
  });

  it("is not stale when only the plugin's checks or summaries are", () => {
    const checks = { stale: [{ plugin: "running", hooks: ["check" as const, "summarize" as const], error: null }] };
    expect(isStale(proposal("a", "2026-10-17", 0), checks)).toBe(false);
  });

  it("is noted on the ghost with the plugin's health", () => {
    const paused = plugin({ health: { state: "paused", error: null, consecutive_failures: 3 } });
    const p = proposal("a", "2026-10-17", 0, { stale: true });
    const infos = ghostInfos([p], state({ plugins: [paused] }));
    expect(infos.get("proposal:running:a@2026-10-17")).toMatchObject({ stale: true, note: "Stale · plugin paused", pluginName: "Running" });
    expect(ghostInfos([p], state()).get("proposal:running:a@2026-10-17")?.note).toBe("Stale");
    expect(ghostInfos([proposal("b", "2026-10-17", 0)], state()).get("proposal:running:b@2026-10-17")?.note).toBeNull();
  });
});

describe("stripSummary", () => {
  it("counts per plugin with the type's noun", () => {
    const two = [proposal("a", "2026-10-17", 0), proposal("b", "2026-10-18", 0)];
    expect(stripSummary(two, state()).entries).toEqual([{ plugin: "running", name: "Running", count: 2, noun: "runs" }]);
    expect(stripSummary(two.slice(0, 1), state()).entries[0]?.noun).toBe("run");
  });

  it("falls back to proposals for mixed types and unknown plugins", () => {
    const mixed = [proposal("a", "2026-10-17", 0), proposal("b", "2026-10-18", 0, { type_id: "running/other" })];
    expect(stripSummary(mixed, state()).entries[0]?.noun).toBe("proposals");
    expect(stripSummary(mixed.slice(0, 1), EMPTY_PLUGIN_STATE).entries[0]).toMatchObject({ name: "running", noun: "proposal" });
  });

  it("flags stale proposals with the paused plugin", () => {
    const paused = plugin({ health: { state: "paused", error: null, consecutive_failures: 3 } });
    const ghosts = [proposal("a", "2026-10-17", 0, { stale: true }), proposal("b", "2026-10-18", 0)];
    expect(stripSummary(ghosts, state({ plugins: [paused] })).stale).toEqual([{ plugin: "running", count: 1, health: "paused" }]);
    expect(stripSummary(ghosts.slice(1), state()).stale).toEqual([]);
  });
});

describe("rangeWords", () => {
  it("names the week, today or another day", () => {
    expect(rangeWords("week", "2026-10-16", "2026-10-14")).toBe("this week");
    expect(rangeWords("day", "2026-10-14", "2026-10-14")).toBe("today");
    expect(rangeWords("day", "2026-10-16", "2026-10-14")).toBe("on Fri 16");
  });
});

describe("overheadSummary", () => {
  const entry = (attachments: { label: string; start: number; end: number }[]) =>
    ({
      attachments: attachments.map((a) => ({ plugin: "o", extension: "o/e", label: a.label, span: { start: a.start, end: a.end }, stale: false })),
    }) as never;

  it("gives when to leave and the chain in time order", () => {
    const summary = overheadSummary(entry([{ label: "Shower", start: 630, end: 645 }, { label: "Warm-up", start: 530, end: 540 }]), { start: 540 });
    expect(summary).toEqual({ leave: 530, chain: "Warm-up 10m, Shower 15m" });
  });

  it("has no leave time without overhead before the plan, and nothing without overhead", () => {
    expect(overheadSummary(entry([{ label: "Shower", start: 630, end: 645 }]), { start: 540 }).leave).toBeNull();
    expect(overheadSummary(undefined, { start: 540 })).toEqual({ leave: null, chain: null });
  });
});

describe("proposalFields", () => {
  it("labels the plan values with the field definitions, in their order, unknown keys last", () => {
    const p = proposal("a", "2026-10-17", 0, {
      plan: [
        { key: "mystery", value: { flag: true } },
        { key: "distance", value: { number: 14 } },
        { key: "pace", value: { duration: 370 } },
      ],
    });
    expect(proposalFields(p, plugin())).toEqual([
      { key: "pace", label: "Pace", value: "6:10" },
      { key: "distance", label: "Distance", value: "14 km" },
      { key: "mystery", label: "mystery", value: "Yes" },
    ]);
  });

  it("writes each kind of value", () => {
    expect(formatFieldValue({ duration: 5400 })).toBe("1h 30m");
    expect(formatFieldValue({ text: "hi" })).toBe("hi");
    expect(formatFieldValue({ choice: "long" })).toBe("long");
    expect(formatFieldValue({ day: "2026-10-17" })).toBe("2026-10-17");
    expect(formatFieldValue({ segments: [{ label: "Warm-up", minutes: 10 }, { label: "Shower", minutes: 15 }] })).toBe("Warm-up 10m, Shower 15m");
    expect(formatFieldValue({ number: 3 })).toBe("3");
  });
});

describe("ghostProposals (the ones the grid draws, whatever the day)", () => {
  it("keeps ghosts, and drops standing proposals and those of a background type", () => {
    const ghost = proposal("a", "2026-10-17", 540);
    const standing = proposal("b", "2026-10-17", 540, { mode: "standing" });
    const night = proposal("c", "2026-10-17", 540, { type_id: "core-sleep/night" });
    expect(ghostProposals([ghost, standing, night], (t) => t === "core-sleep/night")).toEqual([ghost]);
    expect(ghostProposals([ghost, standing, night])).toEqual([ghost, night]);
  });
});
