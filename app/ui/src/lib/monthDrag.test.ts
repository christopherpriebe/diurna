import { describe, expect, it } from "vitest";
import { type CellRect, cellDateAt, monthDropOutcome } from "./monthDrag";

/** Two rows of three 100 x 80 cells, the first at client (0, 0): the 12th to the 14th, then the 19th to the 21st of Oct 2026. */
const CELLS: CellRect[] = [
  ...["2026-10-12", "2026-10-13", "2026-10-14"].map((date, i) => ({ date, left: i * 100, top: 0, right: i * 100 + 100, bottom: 80 })),
  ...["2026-10-19", "2026-10-20", "2026-10-21"].map((date, i) => ({ date, left: i * 100, top: 80, right: i * 100 + 100, bottom: 160 })),
];

describe("cellDateAt", () => {
  it("finds the cell a point is inside", () => {
    expect(cellDateAt(CELLS, 150, 40)).toBe("2026-10-13");
    expect(cellDateAt(CELLS, 250, 100)).toBe("2026-10-21");
  });

  it("gives a shared border to the cell on its right or below it, and the grid's far edges to nothing", () => {
    expect(cellDateAt(CELLS, 100, 40)).toBe("2026-10-13");
    expect(cellDateAt(CELLS, 50, 80)).toBe("2026-10-19");
    expect(cellDateAt(CELLS, 0, 0)).toBe("2026-10-12");
    expect(cellDateAt(CELLS, 300, 40)).toBeNull();
    expect(cellDateAt(CELLS, 50, 160)).toBeNull();
  });

  it("is null outside every cell", () => {
    expect(cellDateAt(CELLS, -1, 40)).toBeNull();
    expect(cellDateAt(CELLS, 150, -5)).toBeNull();
    expect(cellDateAt([], 10, 10)).toBeNull();
  });
});

describe("monthDropOutcome", () => {
  const plan = { start: 960, duration: 60 };

  it("is the days between the two cells, across rows too, with the start and length as they were", () => {
    expect(monthDropOutcome(plan, "2026-10-14", "2026-10-22")).toEqual({ start: 960, duration: 60, dateShift: 8, changed: true });
    expect(monthDropOutcome(plan, "2026-10-14", "2026-10-13")).toEqual({ start: 960, duration: 60, dateShift: -1, changed: true });
  });

  it("changes nothing on the same cell or outside the cells", () => {
    expect(monthDropOutcome(plan, "2026-10-14", "2026-10-14")).toEqual({ start: 960, duration: 60, dateShift: 0, changed: false });
    expect(monthDropOutcome(plan, "2026-10-14", null)).toEqual({ start: 960, duration: 60, dateShift: 0, changed: false });
  });

  it("keeps the start of an item filed under the evening before (1440 and later)", () => {
    expect(monthDropOutcome({ start: 1500, duration: 90 }, "2026-10-14", "2026-10-15")).toEqual({
      start: 1500,
      duration: 90,
      dateShift: 1,
      changed: true,
    });
  });
});
