import { describe, expect, it } from "vitest";
import type { RowValue } from "./api";
import {
  MAX_PRESETS,
  MAX_PRESETS_BYTES,
  presetLabel,
  presetRows,
  presetsFromRows,
  presetsFromSettings,
  presetsProblem,
  presetsValue,
  upsertPreset,
} from "./presets";

const gym = { name: "gym", before: [{ label: "Pack bag", minutes: 10 }], after: [{ label: "Shower", minutes: 20 }] };

describe("presets as rows", () => {
  const rows: RowValue[] = [
    { name: { text: "gym" }, before: { segments: [{ label: "Pack bag", minutes: 10 }] }, after: { segments: [{ label: "Shower", minutes: 20 }] } },
    { name: { text: "walk" }, before: { segments: [{ label: "Walk", minutes: 15 }] } },
  ];

  it("reads the rows of the setting, an empty cell being no steps", () => {
    expect(presetsFromRows(rows)).toEqual([gym, { name: "walk", before: [{ label: "Walk", minutes: 15 }], after: [] }]);
  });

  it("skips a row without a name and a cell of the wrong kind, and lets the last of one name win", () => {
    expect(
      presetsFromRows([
        { before: { segments: [{ label: "A", minutes: 1 }] } },
        { name: { text: "  " } },
        { name: { text: "a" }, before: { text: "oops" } },
        { name: { text: "b" } },
        { name: { text: "a" }, after: { segments: [{ label: "B", minutes: 2 }] } },
      ]),
    ).toEqual([
      { name: "a", before: [], after: [{ label: "B", minutes: 2 }] },
      { name: "b", before: [], after: [] },
    ]);
  });

  it("writes the rows the plugin declares: name first, empty sides left out", () => {
    expect(presetRows([gym, { name: "walk", before: [], after: [{ label: "Walk", minutes: 15 }] }])).toEqual([
      rows[0],
      { name: { text: "walk" }, after: { segments: [{ label: "Walk", minutes: 15 }] } },
    ]);
    expect(Object.keys(presetRows([gym])[0] ?? {})).toEqual(["name", "before", "after"]);
    expect(presetsValue([gym])).toEqual({ rows: [rows[0]] });
    expect(presetsValue([])).toEqual({ rows: [] });
  });

  it("round-trips through rows", () => {
    const walk = { name: "walk", before: [], after: [] };
    expect(presetsFromRows(presetRows([gym, walk]))).toEqual([gym, walk]);
  });
});

describe("presetsFromSettings", () => {
  it("reads the rows of the stored setting", () => {
    expect(presetsFromSettings([{ key: "presets", value: presetsValue([gym]) }])).toEqual([gym]);
  });

  it("no longer reads the old text of decision D27 (D70)", () => {
    expect(presetsFromSettings([{ key: "presets", value: { text: JSON.stringify([gym]) } }])).toEqual([]);
  });

  it("reads nothing from another kind of value or no setting", () => {
    expect(presetsFromSettings([{ key: "presets", value: { number: 1 } }])).toEqual([]);
    expect(presetsFromSettings([{ key: "other", value: presetsValue([gym]) }])).toEqual([]);
    expect(presetsFromSettings([])).toEqual([]);
  });
});

describe("upsertPreset and presetsProblem", () => {
  it("replaces a preset of the same name in place and appends a new one", () => {
    const walk = { name: "walk", before: [], after: [] };
    const changed = { ...gym, after: [] };
    expect(upsertPreset([gym, walk], changed)).toEqual([changed, walk]);
    expect(upsertPreset([gym], walk)).toEqual([gym, walk]);
    // A stored preset with capitals is replaced by the normalised save instead of being shadowed by a duplicate.
    expect(upsertPreset([{ ...gym, name: "Gym" }, walk], changed)).toEqual([changed, walk]);
    // With both "Gym" and "gym" stored, both go and the new one takes the first one's place.
    expect(upsertPreset([walk, { ...gym, name: "Gym" }, gym], changed)).toEqual([walk, changed]);
  });

  it("accepts what the setting takes and refuses what it would not", () => {
    expect(presetsProblem([gym])).toBeNull();
    expect(presetsProblem([])).toBeNull();
    expect(presetsProblem([{ ...gym, before: [{ label: "a", minutes: 2000 }] }])).toBe("A step takes at most 1440 minutes.");
    const many = Array.from({ length: MAX_PRESETS + 1 }, (_, i) => ({ name: `preset ${i}`, before: [], after: [] }));
    expect(presetsProblem(many)).toBe(`At most ${MAX_PRESETS} presets.`);
    const label = "a long step label ".repeat(200);
    const big = Array.from({ length: 30 }, (_, i) => ({ name: `preset number ${i}`, before: [{ label, minutes: 10 }], after: [] }));
    expect(JSON.stringify(presetRows(big)).length).toBeGreaterThan(MAX_PRESETS_BYTES);
    expect(presetsProblem(big)).toMatch(/more than 65536 bytes/);
  });

  it("labels a preset with its totals", () => {
    expect(presetLabel(gym)).toBe("gym (10m before, 20m after)");
  });
});
