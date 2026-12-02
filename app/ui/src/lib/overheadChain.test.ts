import { describe, expect, it } from "vitest";
import type { Attachment, ItemOccupancy } from "./api";
import { occupiedText, otherAttachments, stepsDiffer } from "./overheadChain";

const attach = (plugin: string, start: number, end: number): Attachment => ({
  plugin,
  extension: `${plugin}/x`,
  label: `${plugin} ${start}`,
  span: { start, end },
  stale: false,
});

const occupancy = (attachments: Attachment[]): ItemOccupancy => ({
  context_id: "c",
  item_id: "i",
  occurrence_date: "2026-05-04",
  proposal: null,
  date: "2026-05-04",
  planned: { start: 600, end: 660 },
  actual: null,
  occupied: { start: 540, end: 700 },
  attachments,
});

describe("otherAttachments", () => {
  it("leaves out the owner's and sorts the rest around the plan", () => {
    const o = occupancy([attach("a", 660, 700), attach("owner", 570, 600), attach("b", 540, 600), attach("c", 610, 620)]);
    const out = otherAttachments(o, "owner");
    expect(out.before.map((a) => a.plugin)).toEqual(["b"]);
    expect(out.during.map((a) => a.plugin)).toEqual(["c"]);
    expect(out.after.map((a) => a.plugin)).toEqual(["a"]);
  });

  it("is empty until the plugins have computed the occupancy", () => {
    expect(otherAttachments(undefined, "owner")).toEqual({ before: [], during: [], after: [] });
  });
});

describe("occupiedText", () => {
  it("says what is occupied and, if the nights are known, whether it cuts into sleep", () => {
    expect(occupiedText({ start: 440, end: 510 }, undefined)).toMatch(/^Occupied .*1h 10m\.$/);
    expect(occupiedText({ start: 440, end: 510 }, 0)).toMatch(/Clear of sleep\.$/);
    expect(occupiedText({ start: 440, end: 510 }, 25)).toMatch(/Cuts into sleep by 25m\.$/);
  });
});

describe("stepsDiffer", () => {
  it("compares steps and their order", () => {
    const a = { label: "A", minutes: 5 };
    const b = { label: "B", minutes: 5 };
    expect(stepsDiffer([a, b], [a, b])).toBe(false);
    expect(stepsDiffer([a, b], [b, a])).toBe(true);
  });
});
