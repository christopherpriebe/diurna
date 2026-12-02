import { describe, expect, it } from "vitest";
import type { Attachment, ItemOccupancy, Span } from "../api";
import type { Occurrence } from "../api";
import { followAttachments, followPlan, labelArea, occupiedSpan } from "./overhead";

const part = (label: string, start: number, end: number): Attachment => ({
  plugin: "core-overhead",
  extension: "core-overhead/steps",
  label,
  span: { start, end },
  stale: false,
});

/** An entry computed for a plan of 9:00 to 10:00 (540..600) with a 20 minute commute before and a 15 minute shower after. */
function entry(attachments: Attachment[] = [part("Commute", 520, 540), part("Shower", 600, 615)], planned: Span = { start: 540, end: 600 }): ItemOccupancy {
  const all = [planned, ...attachments.map((a) => a.span)];
  return {
    context_id: "a",
    item_id: "a",
    occurrence_date: null,
    proposal: null,
    date: "2026-10-13",
    planned,
    actual: null,
    occupied: { start: Math.min(...all.map((s) => s.start)), end: Math.max(...all.map((s) => s.end)) },
    attachments,
  };
}

const spans = (e: ItemOccupancy) => e.attachments.map((a) => [a.span.start, a.span.end]);

describe("followPlan", () => {
  it("returns the entry itself when the plan is the one it was computed for, even with gappy attachments", () => {
    const gappy = entry([part("Far before", 300, 320), part("Far after", 800, 900)]);
    expect(followPlan(gappy, { start: 540, end: 600 })).toBe(gappy);
  });

  it("moves everything with a moved item", () => {
    const moved = followPlan(entry(), { start: 660, end: 720 });
    expect(spans(moved)).toEqual([[640, 660], [720, 735]]);
    expect(moved.planned).toEqual({ start: 660, end: 720 });
    expect(moved.occupied).toEqual({ start: 640, end: 735 });
  });

  it("moves the before-attachments with a resized start and leaves the after ones", () => {
    // Starts 30 minutes earlier, ends as before.
    const resized = followPlan(entry(), { start: 510, end: 600 });
    expect(spans(resized)).toEqual([[490, 510], [600, 615]]);
    expect(resized.occupied).toEqual({ start: 490, end: 615 });
  });

  it("moves the after-attachments with a resized end and leaves the before ones", () => {
    const resized = followPlan(entry(), { start: 540, end: 630 });
    expect(spans(resized)).toEqual([[520, 540], [630, 645]]);
    expect(resized.occupied).toEqual({ start: 520, end: 645 });
  });

  it("follows start and end separately for a move and a resize at once", () => {
    // 10:00 to 11:30: start moved by 60, end by 90.
    const both = followPlan(entry(), { start: 600, end: 690 });
    expect(spans(both)).toEqual([[580, 600], [690, 705]]);
    expect(both.occupied).toEqual({ start: 580, end: 705 });
  });

  it("drops an attachment that overlaps the old plan, as the backend does", () => {
    const overlapping = entry([part("Briefing", 570, 620), part("Commute", 520, 540)]);
    const moved = followPlan(overlapping, { start: 660, end: 720 });
    expect(spans(moved)).toEqual([[640, 660]]);
    expect(moved.occupied).toEqual({ start: 640, end: 720 });
  });

  it("does not touch the entry without attachments but follows its plan", () => {
    const plain = entry([]);
    const moved = followPlan(plain, { start: 100, end: 160 });
    expect(moved.occupied).toEqual({ start: 100, end: 160 });
    expect(moved.attachments).toEqual([]);
  });
});

/** An entry the host computed with an actual of 14:00 to 15:00 apart from the 9:00 plan: commute and shower moved along with it. */
function entryWithReplacingActual(): ItemOccupancy {
  return {
    ...entry([part("Commute", 820, 840), part("Shower", 900, 915)]),
    actual: { start: 840, end: 900 },
    occupied: { start: 820, end: 915 },
  };
}

describe("an entry whose actual replaced the plan", () => {
  const occurrence = (planned: Span, actual: Span | null): Occurrence => ({
    item_id: "a",
    date: "2026-10-13",
    title: "a",
    type_id: "core/event",
    planned,
    recurring: false,
    actual,
    detached_from: null,
  });

  it("moves its attachments back to the plan before following a moved plan", () => {
    const moved = followPlan(entryWithReplacingActual(), { start: 660, end: 720 });
    expect(spans(moved)).toEqual([[640, 660], [720, 735]]);
    expect(moved.occupied).toEqual({ start: 640, end: 735 });
  });

  it("moves its attachments back to the plan before following a new actual", () => {
    const actual = { start: 1000, end: 1060 };
    expect(occupiedSpan(occurrence({ start: 540, end: 600 }, actual), entryWithReplacingActual())).toEqual({
      start: 980,
      end: 1075,
    });
  });

  it("puts the attachments back on the plan when the actual is cleared", () => {
    expect(occupiedSpan(occurrence({ start: 540, end: 600 }, null), entryWithReplacingActual())).toEqual({
      start: 520,
      end: 615,
    });
  });
});

describe("labelArea", () => {
  const box = { start: 0, end: 0, top: 100, height: 30, cutTop: false, cutBottom: false };

  it("uses the whole hatch when nothing covers it", () => {
    expect(labelArea(box, null)).toEqual({ top: 100, height: 30 });
  });

  it("uses the larger uncovered stretch and none shorter than 11px", () => {
    expect(labelArea(box, { top: 0, bottom: 112 })).toEqual({ top: 112, height: 18 });
    expect(labelArea(box, { top: 0, bottom: 125 })).toBeNull();
    expect(labelArea(box, { top: 120, bottom: 200 })).toEqual({ top: 100, height: 20 });
  });
});

describe("occupiedSpan with a logged actual", () => {
  const occurrence = (actual: Span | null): Occurrence => ({
    item_id: "a",
    date: "2026-10-13",
    title: "a",
    type_id: "core/event",
    planned: { start: 540, end: 600 },
    recurring: false,
    actual,
    detached_from: null,
  });

  it("trusts an entry the host computed with the same actual", () => {
    const actual = { start: 570, end: 660 };
    const computed = { ...entry(), actual, occupied: { start: 520, end: 660 } };
    expect(occupiedSpan(occurrence(actual), computed)).toEqual({ start: 520, end: 660 });
  });

  it("works a just-logged actual out of the entry's attachments until the host catches up", () => {
    // Joined: the commute stays, the actual runs on.
    expect(occupiedSpan(occurrence({ start: 570, end: 660 }), entry())).toEqual({ start: 520, end: 660 });
    expect(occupiedSpan(occurrence({ start: 600, end: 660 }), entry())).toEqual({ start: 520, end: 660 });
    // One minute apart: the plan is free, the commute (before) and shower (after) move with the actual.
    expect(occupiedSpan(occurrence({ start: 601, end: 700 }), entry())).toEqual({ start: 581, end: 715 });
    // Without any entry: the plan, and the actual.
    expect(occupiedSpan(occurrence({ start: 900, end: 960 }), undefined)).toEqual({ start: 900, end: 960 });
    expect(occupiedSpan(occurrence(null), undefined)).toEqual({ start: 540, end: 600 });
  });

  it("moves attachments the D24 way", () => {
    const moved = followAttachments({ start: 540, end: 600 }, { start: 840, end: 900 }, entry().attachments);
    expect(moved.map((a) => [a.span.start, a.span.end])).toEqual([[820, 840], [900, 915]]);
  });
});
