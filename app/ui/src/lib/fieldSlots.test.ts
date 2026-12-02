import { describe, expect, it } from "vitest";
import type { FieldDef, Plugin, PluginData, Warning } from "./api";
import { applicableFields, clearBlocker, fieldRow, gridFields, isOverheadChain, itemWarnings, orderSlots, originOf, otherStepLists, valueOf, warningsAbout } from "./fieldSlots";

const km: FieldDef["kind"] = { number: { unit: "km", min: 0, max: 100 } };
const def = (key: string, kind: FieldDef["kind"], phase: FieldDef["phase"], label = key): FieldDef => ({ key, label, kind, phase });

const running = {
  id: "running",
  name: "Running",
  provides: {
    item_types: [
      {
        id: "running/run",
        fields: [
          def("effort", { number: { unit: null, min: 1, max: 10 } }, "actual", "Effort"),
          def("kind", { choice: ["easy", "tempo"] }, "plan", "Type"),
          def("distance", km, "both", "Distance"),
        ],
      },
      { id: "running/other", fields: [def("other", { text: { multiline: false } }, "plan")] },
    ],
    extensions: [],
    settings: [],
  },
} as unknown as Plugin;

const overhead = {
  id: "core-overhead",
  name: "Overhead",
  provides: {
    item_types: [],
    extensions: [
      { id: "core-overhead/steps", applies_to: ["*"], fields: [def("before", "segments", "plan"), def("after", "segments", "plan")] },
      { id: "core-overhead/pace", applies_to: ["running/run"], fields: [def("rpe", { text: { multiline: false } }, "both", "RPE")] },
    ],
    settings: [],
  },
} as unknown as Plugin;

const data: PluginData[] = [
  { plugin: "running", plan: [{ key: "distance", value: { number: 6 } }], actual: [{ key: "distance", value: { number: 6.2 } }] },
];

describe("applicableFields", () => {
  it("lists the type's own fields and the fields of every extension whose applies_to matches", () => {
    const keys = (typeId: string) => applicableFields([running, overhead], typeId).map((s) => `${s.plugin}/${s.def.key}`);
    expect(keys("running/run")).toEqual([
      "running/effort",
      "running/kind",
      "running/distance",
      "core-overhead/before",
      "core-overhead/after",
      "core-overhead/rpe",
    ]);
    // `*` reaches every type; an extension naming another type does not; a type's fields stay with the type.
    expect(keys("core/event")).toEqual(["core-overhead/before", "core-overhead/after"]);
    expect(keys("running/other")).toEqual(["running/other", "core-overhead/before", "core-overhead/after"]);
  });

  it("names the declaring plugin and extension, and has nothing without plugins", () => {
    const [first] = applicableFields([overhead], "core/event");
    expect(first).toMatchObject({ plugin: "core-overhead", pluginName: "Overhead", extension: "core-overhead/steps" });
    expect(applicableFields([], "core/event")).toEqual([]);
  });

  it("keeps the step lists out of the grid", () => {
    const slots = applicableFields([running, overhead], "running/run");
    expect(gridFields(slots).map((s) => s.def.key)).toEqual(["effort", "kind", "distance", "rpe"]);
  });
});

describe("fieldRow and orderSlots", () => {
  const rows = orderSlots(gridFields(applicableFields([running, overhead], "running/run"))).map((slot) => fieldRow(slot, data));

  it("groups fields with both phases first, then plan-only, then actual-only", () => {
    expect(rows.map((r) => [r.slot.def.key, r.hasPlan, r.hasActual])).toEqual([
      ["distance", true, true],
      ["rpe", true, true],
      ["kind", true, false],
      ["effort", false, true],
    ]);
  });

  it("fills the cells from the stored values and leaves the others empty", () => {
    const distance = rows[0];
    expect(distance).toMatchObject({ plan: { number: 6 }, actual: { number: 6.2 } });
    expect(rows[2]).toMatchObject({ plan: null, actual: null });
    expect(valueOf(data, "running", "plan", "distance")).toEqual({ number: 6 });
    expect(valueOf(data, "running", "plan", "missing")).toBeNull();
    expect(valueOf(data, "nobody", "plan", "distance")).toBeNull();
  });

  it("writes the difference only where both phases have a number or duration", () => {
    expect(rows[0]?.diff).toBe("+3%");
    expect(rows[1]?.diff).toBeNull();
    expect(rows[3]?.diff).toBeNull();
  });
});

describe("the overhead chain is told by plugin and extension", () => {
  const travel = {
    id: "travel",
    name: "Travel",
    provides: {
      item_types: [],
      extensions: [{ id: "travel/legs", applies_to: ["*"], fields: [def("before", "segments", "plan"), def("stops", "segments", "plan")] }],
      settings: [],
    },
  } as unknown as Plugin;
  const slots = applicableFields([overhead, travel], "core/event");

  it("takes only the steps extension of core-overhead as the chain, whatever the keys", () => {
    expect(slots.filter(isOverheadChain).map((s) => `${s.plugin}/${s.def.key}`)).toEqual(["core-overhead/before", "core-overhead/after"]);
    expect(otherStepLists(slots).map((s) => `${s.plugin}/${s.def.key}`)).toEqual(["travel/before", "travel/stops"]);
  });
});

describe("where a plan value comes from", () => {
  const distance = applicableFields([running], "running/run").find((s) => s.def.key === "distance");
  const series: PluginData[] = [{ plugin: "running", plan: [{ key: "distance", value: { number: 6 } }], actual: [] }];
  const merged = (n: number): PluginData[] => [{ plugin: "running", plan: [{ key: "distance", value: { number: n } }], actual: [] }];

  it("tells a day's own value from the series' and from none", () => {
    expect(originOf({ number: 6 }, { number: 6 })).toBe("series");
    expect(originOf({ number: 9 }, { number: 6 })).toBe("day");
    expect(originOf({ number: 9 }, null)).toBe("day");
    expect(originOf(null, { number: 6 })).toBeNull();
  });

  it("marks a row only for a repeating item (series values given) with a plan phase", () => {
    if (!distance) throw new Error("no distance field");
    expect(fieldRow(distance, merged(9), series)).toMatchObject({ planOrigin: "day", seriesPlan: { number: 6 } });
    expect(fieldRow(distance, merged(6), series)).toMatchObject({ planOrigin: "series" });
    expect(fieldRow(distance, merged(9))).toMatchObject({ planOrigin: null });
    const effort = applicableFields([running], "running/run").find((s) => s.def.key === "effort");
    if (!effort) throw new Error("no effort field");
    expect(fieldRow(effort, merged(9), series).planOrigin).toBeNull();
  });
});

describe("clearBlocker", () => {
  const distance = applicableFields([running], "running/run").find((s) => s.def.key === "distance");
  const plan = (n: number): PluginData[] => [{ plugin: "running", plan: [{ key: "distance", value: { number: n } }], actual: [] }];
  const row = (merged: PluginData[], series: PluginData[] | null) => {
    if (!distance) throw new Error("no distance field");
    return fieldRow(distance, merged, series);
  };

  it("lets a one-off and an actual clear what they show", () => {
    expect(clearBlocker(row(plan(9), null), "plan", false)).toBeNull();
    expect(clearBlocker(row(plan(9), plan(6)), "actual", false)).toBeNull();
  });

  it("clears a repeating item's plan value only where it is stored", () => {
    expect(clearBlocker(row(plan(9), plan(6)), "plan", false)).toBeNull();
    expect(clearBlocker(row(plan(6), plan(6)), "plan", false)).toMatch(/series value/);
    expect(clearBlocker(row(plan(6), plan(6)), "plan", true)).toBeNull();
    expect(clearBlocker(row(plan(9), []), "plan", true)).toMatch(/no series value/);
  });
});

describe("warnings that point at a field", () => {
  const warning = (plugin: string, field: Warning["field"], message: string): Warning => ({
    plugin,
    field,
    severity: "warn",
    message,
    stale: false,
    context_id: "i",
    item_id: "i",
    occurrence_date: null,
    proposal: null,
  });
  const slotFor = (plugin: string, key: string) => ({ plugin, pluginName: plugin, def: def(key, "flag", "both"), extension: null });
  const warnings = [
    warning("run", null, "about the item"),
    warning("run", { key: "distance", row: null }, "about distance"),
    warning("run", { key: "climbs", row: 2 }, "about a row"),
    warning("other", { key: "distance", row: null }, "another plugin's distance"),
  ];

  it("finds the warnings about one plugin's field, whatever the row", () => {
    expect(warningsAbout(warnings, slotFor("run", "distance")).map((w) => w.message)).toEqual(["about distance"]);
    expect(warningsAbout(warnings, slotFor("run", "climbs")).map((w) => w.message)).toEqual(["about a row"]);
  });

  it("lists for the item what no shown field carries", () => {
    const shown = [slotFor("run", "distance")];
    expect(itemWarnings(warnings, shown).map((w) => w.message)).toEqual(["about the item", "about a row", "another plugin's distance"]);
    expect(itemWarnings(warnings, [])).toHaveLength(4);
  });
});
