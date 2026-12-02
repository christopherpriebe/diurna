import { describe, expect, it } from "vitest";
import { daysInMonth, weekdayIndex } from "./dates";
import {
  coversWeek,
  effectiveMode,
  modeLabel,
  monthGrid,
  dataRange,
  queryRange,
  rangeTitle,
  sameRange,
  stepDate,
  visibleDays,
} from "./view";

describe("monthGrid", () => {
  it("covers October 2026 in five Monday-start weeks", () => {
    const g = monthGrid("2026-10-13");
    expect(g.start).toBe("2026-09-28");
    expect(g.rows).toBe(5);
    expect(g.days).toHaveLength(35);
    expect(g.days[0]).toBe("2026-09-28");
    expect(g.days[34]).toBe("2026-11-01");
  });

  it("uses four rows for a February that starts on Monday", () => {
    const g = monthGrid("2027-02-10"); // 1 Feb 2027 is a Monday, 28 days
    expect(g.rows).toBe(4);
    expect(g.days[0]).toBe("2027-02-01");
    expect(g.days[27]).toBe("2027-02-28");
  });

  it("uses six rows when the month spills over", () => {
    const g = monthGrid("2026-11-30"); // 1 Nov 2026 is a Sunday: 6 + 30 days
    expect(g.rows).toBe(6);
    expect(g.start).toBe("2026-10-26");
    expect(g.days[41]).toBe("2026-12-06");
  });

  it("gives the same grid for every day of the month", () => {
    expect(monthGrid("2026-10-01")).toEqual(monthGrid("2026-10-31"));
  });

  it("always starts on a Monday and contains exactly the month's days", () => {
    for (let m = 1; m <= 12; m++) {
      const prefix = `2026-${String(m).padStart(2, "0")}`;
      const g = monthGrid(`${prefix}-15`);
      expect(weekdayIndex(g.start)).toBe(0);
      expect(g.rows).toBeGreaterThanOrEqual(4);
      expect(g.rows).toBeLessThanOrEqual(6);
      expect(g.days).toHaveLength(g.rows * 7);
      expect(g.days.filter((d) => d.startsWith(prefix))).toHaveLength(daysInMonth(`${prefix}-15`));
      // The month's days are contiguous inside the grid: first to last, nothing of another month between.
      const first = g.days.indexOf(`${prefix}-01`);
      const last = g.days.indexOf(`${prefix}-${String(daysInMonth(`${prefix}-15`)).padStart(2, "0")}`);
      expect(first).toBeGreaterThanOrEqual(0);
      expect(last - first).toBe(daysInMonth(`${prefix}-15`) - 1);
    }
  });
});

describe("visibleDays", () => {
  it("shows the selected date in day mode", () => {
    expect(visibleDays("day", "2026-10-13")).toEqual(["2026-10-13"]);
  });
  it("shows the Monday-first week in week mode", () => {
    const days = visibleDays("week", "2026-10-18"); // a Sunday
    expect(days[0]).toBe("2026-10-12");
    expect(days[6]).toBe("2026-10-18");
    expect(days).toHaveLength(7);
  });
  it("shows the month grid in month mode", () => {
    expect(visibleDays("month", "2026-10-13")).toEqual(monthGrid("2026-10-13").days);
  });
});

describe("stepDate", () => {
  it("steps a day or a week", () => {
    expect(stepDate("day", "2026-10-31", 1)).toBe("2026-11-01");
    expect(stepDate("day", "2027-01-01", -1)).toBe("2026-12-31");
    expect(stepDate("week", "2026-10-13", 1)).toBe("2026-10-20");
    expect(stepDate("week", "2026-10-13", -1)).toBe("2026-10-06");
  });
  it("steps a month keeping the day and clamping to a shorter month", () => {
    expect(stepDate("month", "2026-10-13", 1)).toBe("2026-11-13");
    expect(stepDate("month", "2026-01-31", 1)).toBe("2026-02-28");
    expect(stepDate("month", "2028-01-31", 1)).toBe("2028-02-29");
    expect(stepDate("month", "2026-03-31", -1)).toBe("2026-02-28");
  });
  it("crosses year ends", () => {
    expect(stepDate("month", "2026-12-15", 1)).toBe("2027-01-15");
    expect(stepDate("month", "2027-01-15", -1)).toBe("2026-12-15");
    expect(stepDate("week", "2026-12-30", 1)).toBe("2027-01-06");
  });
  it("is not thrown off by daylight saving changes", () => {
    expect(stepDate("day", "2026-10-25", 1)).toBe("2026-10-26");
    expect(stepDate("week", "2026-10-20", 1)).toBe("2026-10-27");
  });
});

describe("rangeTitle", () => {
  it("formats each mode", () => {
    expect(rangeTitle("day", "2026-10-13")).toBe("Tue, Oct 13, 2026");
    expect(rangeTitle("week", "2026-10-13")).toBe("Oct 12 – 18, 2026");
    expect(rangeTitle("month", "2026-10-13")).toBe("October 2026");
  });
});

describe("queryRange", () => {
  it("adds the next day for day and week", () => {
    expect(queryRange("day", "2026-10-13")).toEqual({ from: "2026-10-13", to: "2026-10-14" });
    expect(queryRange("week", "2026-10-13")).toEqual({ from: "2026-10-12", to: "2026-10-19" });
  });
  it("loads exactly the grid for a month", () => {
    expect(queryRange("month", "2026-10-13")).toEqual({ from: "2026-09-28", to: "2026-11-01" });
  });
  it("compares ranges", () => {
    expect(sameRange(queryRange("week", "2026-10-13"), queryRange("week", "2026-10-15"))).toBe(true);
    expect(sameRange(queryRange("week", "2026-10-13"), queryRange("week", "2026-10-20"))).toBe(false);
  });
  it("tells whether a range holds a whole week", () => {
    expect(coversWeek({ from: "2026-10-12", to: "2026-10-19" }, "2026-10-12")).toBe(true);
    expect(coversWeek({ from: "2026-10-12", to: "2026-10-17" }, "2026-10-12")).toBe(false);
    expect(coversWeek({ from: "2026-10-13", to: "2026-10-25" }, "2026-10-12")).toBe(false);
    expect(coversWeek(null, "2026-10-12")).toBe(false);
  });
});

describe("dataRange", () => {
  it("loads the whole week for the day view, so a step inside the week needs no read", () => {
    expect(dataRange("day", "2026-10-13")).toEqual({ from: "2026-10-12", to: "2026-10-19" });
    expect(dataRange("day", "2026-10-18")).toEqual({ from: "2026-10-12", to: "2026-10-19" });
    expect(dataRange("day", "2026-10-19")).toEqual({ from: "2026-10-19", to: "2026-10-26" });
  });
  it("is the query range for the week and the month", () => {
    expect(dataRange("week", "2026-10-13")).toEqual(queryRange("week", "2026-10-13"));
    expect(dataRange("month", "2026-10-13")).toEqual(queryRange("month", "2026-10-13"));
  });
  it("covers the week of every date it is given for, and the day after the visible window", () => {
    for (const sel of ["2026-10-12", "2026-10-15", "2026-10-18"]) {
      expect(coversWeek(dataRange("day", sel), "2026-10-12")).toBe(true);
      expect(dataRange("day", sel).to >= queryRange("day", sel).to).toBe(true);
    }
  });
});

describe("effectiveMode", () => {
  it("turns week into day when narrow, as the prototype does", () => {
    expect(effectiveMode("week", true)).toBe("day");
    expect(effectiveMode("week", false)).toBe("week");
  });
  it("leaves day and month alone when narrow", () => {
    expect(effectiveMode("month", true)).toBe("month");
    expect(effectiveMode("day", true)).toBe("day");
    expect(effectiveMode("month", false)).toBe("month");
  });
  it("labels modes", () => {
    expect(modeLabel("week")).toBe("Week");
  });
});
