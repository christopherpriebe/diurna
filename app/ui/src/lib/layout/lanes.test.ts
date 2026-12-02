import { describe, expect, it } from "vitest";
import { assignLanes } from "./lanes";

describe("assignLanes", () => {
  it("gives a lone item the full width", () => {
    expect(assignLanes([{ start: 0, end: 10 }])).toEqual([{ lane: 0, lanes: 1 }]);
  });

  it("splits two overlapping items", () => {
    expect(
      assignLanes([
        { start: 540, end: 660 },
        { start: 600, end: 720 },
      ]),
    ).toEqual([
      { lane: 0, lanes: 2 },
      { lane: 1, lanes: 2 },
    ]);
  });

  it("splits three mutually overlapping items", () => {
    const res = assignLanes([
      { start: 540, end: 720 },
      { start: 560, end: 700 },
      { start: 580, end: 640 },
    ]);
    expect(res.map((r) => r.lane)).toEqual([0, 1, 2]);
    expect(res.every((r) => r.lanes === 3)).toBe(true);
  });

  it("reuses a freed lane inside a cluster", () => {
    // A overlaps B and C; B and C do not overlap each other, so two lanes suffice.
    const res = assignLanes([
      { start: 540, end: 720 }, // A
      { start: 540, end: 600 }, // B
      { start: 620, end: 700 }, // C
    ]);
    expect(res).toEqual([
      { lane: 0, lanes: 2 },
      { lane: 1, lanes: 2 },
      { lane: 1, lanes: 2 },
    ]);
  });

  it("keeps separate clusters independent", () => {
    const res = assignLanes([
      { start: 540, end: 600 },
      { start: 570, end: 630 },
      { start: 700, end: 760 },
    ]);
    expect(res.map((r) => r.lanes)).toEqual([2, 2, 1]);
  });

  it("does not treat touching items as overlapping", () => {
    const res = assignLanes([
      { start: 540, end: 600 },
      { start: 600, end: 660 },
    ]);
    expect(res).toEqual([
      { lane: 0, lanes: 1 },
      { lane: 0, lanes: 1 },
    ]);
  });

  it("returns results in input order regardless of start order", () => {
    const res = assignLanes([
      { start: 600, end: 700 },
      { start: 540, end: 660 },
    ]);
    expect(res).toEqual([
      { lane: 1, lanes: 2 },
      { lane: 0, lanes: 2 },
    ]);
  });

  it("puts the longer of two items with the same start first", () => {
    const res = assignLanes([
      { start: 540, end: 570 },
      { start: 540, end: 660 },
    ]);
    expect(res.map((r) => r.lane)).toEqual([1, 0]);
  });
});
