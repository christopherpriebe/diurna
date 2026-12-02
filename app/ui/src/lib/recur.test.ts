import { describe, expect, it } from "vitest";
import { occursOn } from "./recur";

// 2026-10-10 is a Saturday.
const weekly = { date: "2026-10-10", recur: "weekly", until: null } as const;
const weekdays = { date: "2026-10-10", recur: "weekdays", until: null } as const;

describe("occursOn", () => {
  it("matches a one-off on its date only", () => {
    const oneOff = { date: "2026-10-13", recur: null, until: null };
    expect(occursOn(oneOff, "2026-10-13")).toBe(true);
    expect(occursOn(oneOff, "2026-10-14")).toBe(false);
  });

  it("applies the daily, weekdays and weekly rules from the start day", () => {
    expect(occursOn({ ...weekly, recur: "daily" }, "2026-10-11")).toBe(true);
    expect(occursOn({ ...weekly, recur: "daily" }, "2026-10-09")).toBe(false);
    expect(occursOn(weekdays, "2026-10-11")).toBe(false);
    expect(occursOn(weekdays, "2026-10-12")).toBe(true);
    expect(occursOn(weekly, "2026-10-17")).toBe(true);
    expect(occursOn(weekly, "2026-10-18")).toBe(false);
  });

  it("stops after the until date, inclusive", () => {
    const item = { ...weekly, recur: "daily", until: "2026-10-12" } as const;
    expect(occursOn(item, "2026-10-12")).toBe(true);
    expect(occursOn(item, "2026-10-13")).toBe(false);
  });
});
