import { describe, expect, it } from "vitest";
import { nowPlacement, planEnded } from "./now";
import { DEFAULT_WINDOW, DESIGN_WINDOW } from "./window";
import { MON, TUE, WED, occ } from "../../test/layoutFixtures";

const H = DEFAULT_WINDOW.hourPx; // 36

describe("nowPlacement", () => {
  const days = [MON, TUE, WED];

  it("finds today's column and the y of the minute", () => {
    expect(nowPlacement(days, { date: TUE, minutes: 860 })).toEqual({
      date: TUE,
      minute: 860,
      y: (860 / 60) * H,
    });
  });

  it("is null for a day outside the week", () => {
    expect(nowPlacement(days, { date: "2026-10-20", minutes: 860 })).toBeNull();
  });

  it("is null in the small hours on the design window, which starts at 6:00", () => {
    expect(nowPlacement(days, { date: TUE, minutes: 200 }, DESIGN_WINDOW)).toBeNull();
  });

  it("finds the small hours on the app's window, in the column of the day itself", () => {
    expect(nowPlacement(days, { date: TUE, minutes: 200 })).toMatchObject({ date: TUE, minute: 200, y: 120 });
  });

  it("is in the column of the day itself just after midnight, not at the bottom of the previous one", () => {
    expect(nowPlacement(days, { date: TUE, minutes: 30 })).toMatchObject({ date: TUE, minute: 30, y: 18 });
  });

  it("falls at the bottom of the previous column just after midnight on the design window", () => {
    expect(nowPlacement(days, { date: TUE, minutes: 30 }, DESIGN_WINDOW)).toMatchObject({ date: MON, minute: 1470 });
  });

  it("falls at the bottom of the previous column when the day itself is not shown", () => {
    expect(nowPlacement([MON, TUE], { date: WED, minutes: 30 })).toMatchObject({ date: TUE, minute: 1470 });
  });
});

describe("planEnded", () => {
  it("compares the plan's end with now across days", () => {
    const now = { date: TUE, minutes: 600 };
    expect(planEnded(occ("a", TUE, [540, 600]), now)).toBe(true);
    expect(planEnded(occ("a", TUE, [540, 601]), now)).toBe(false);
    expect(planEnded(occ("a", MON, [1380, 1500]), now)).toBe(true);
    expect(planEnded(occ("a", MON, [1380, 2100]), now)).toBe(false);
    expect(planEnded(occ("a", WED, [0, 10]), now)).toBe(false);
  });
});
