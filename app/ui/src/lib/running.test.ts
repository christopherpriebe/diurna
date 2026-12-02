import { describe, expect, it } from "vitest";
import { makeItem, makeOccurrence } from "../test/fixtures";
import {
  type RunningTimer,
  elapsedMinutes,
  localMidnightMs,
  minutesSince,
  runningSpan,
  timerOf,
  timerOn,
  withRunning,
} from "./running";

const at = (h: number, m: number, s = 0) => new Date(2026, 9, 13, h, m, s).getTime();
const TIMER: RunningTimer = { itemId: "dw", date: "2026-10-13", sinceMs: at(14, 5) };

describe("timerOf", () => {
  it("reads the timer of an item", () => {
    const item = makeItem("dw", { running: { date: "2026-10-13", since_ms: 123 } });
    expect(timerOf(item)).toEqual({ itemId: "dw", date: "2026-10-13", sinceMs: 123 });
  });

  it("is null without an item or a timer", () => {
    expect(timerOf(null)).toBeNull();
    expect(timerOf(makeItem("dw"))).toBeNull();
  });
});

describe("timerOn", () => {
  const item = makeItem("gym", { recur: "weekly", running: { date: "2026-10-13", since_ms: 123 } });

  it("is the timer on the day it measures only", () => {
    expect(timerOn(item, "2026-10-13")).toEqual({ itemId: "gym", date: "2026-10-13", sinceMs: 123 });
    expect(timerOn(item, "2026-10-20")).toBeNull();
  });

  it("is null without an item or a timer", () => {
    expect(timerOn(null, "2026-10-13")).toBeNull();
    expect(timerOn(makeItem("gym"), "2026-10-13")).toBeNull();
  });
});

describe("minutesSince", () => {
  it("counts from local midnight of the date", () => {
    expect(localMidnightMs("2026-10-13")).toBe(new Date(2026, 9, 13).getTime());
    expect(minutesSince("2026-10-13", at(14, 5))).toBe(845);
    expect(minutesSince("2026-10-13", at(0, 30, 30))).toBe(30.5);
  });

  it("goes past 1440 for the next day and below 0 for the day before", () => {
    expect(minutesSince("2026-10-12", at(1, 0))).toBe(1500);
    expect(minutesSince("2026-10-14", at(23, 0))).toBe(-60);
  });

  it("is elapsed time on a day the clock goes back, like the backend", () => {
    // 25 Oct 2026: 03:00 CEST becomes 02:00 CET, so 10:00 is eleven hours after midnight.
    const tenAm = new Date(2026, 9, 25, 10, 0).getTime();
    expect(minutesSince("2026-10-25", tenAm)).toBe(660);
  });

  it("is elapsed time on a day the clock goes forward, like the backend", () => {
    // 28 Mar 2027: 02:00 CET becomes 03:00 CEST, so 10:00 is nine hours after midnight, not ten.
    const tenAm = new Date(2027, 2, 28, 10, 0).getTime();
    expect(minutesSince("2027-03-28", tenAm)).toBe(540);
  });
});

describe("elapsedMinutes", () => {
  it("rounds to whole minutes and never goes below zero", () => {
    expect(elapsedMinutes(TIMER, at(14, 30))).toBe(25);
    expect(elapsedMinutes(TIMER, at(14, 30, 40))).toBe(26);
    expect(elapsedMinutes(TIMER, at(14, 0))).toBe(0);
  });
});

describe("runningSpan", () => {
  it("runs from the start to now", () => {
    expect(runningSpan(TIMER, at(14, 30))).toEqual({ start: 845, end: 870 });
  });

  it("is at least a minute long", () => {
    expect(runningSpan(TIMER, at(14, 5, 10))).toEqual({ start: 845, end: 846 });
  });
});

describe("withRunning", () => {
  const dw = makeOccurrence("dw", "2026-10-13", [840, 900]);
  const other = makeOccurrence("gym", "2026-10-13", [540, 600], { actual: { start: 545, end: 600 } });
  const nextDay = makeOccurrence("dw", "2026-10-14", [840, 900]);

  it("gives the running occurrence a live actual and leaves the rest", () => {
    const out = withRunning([dw, other, nextDay], TIMER, at(14, 30));
    expect(out[0]?.actual).toEqual({ start: 845, end: 870 });
    expect(out[1]).toBe(other);
    expect(out[2]).toBe(nextDay);
  });

  it("returns the same list when nothing runs", () => {
    const list = [dw];
    expect(withRunning(list, null, at(14, 30))).toBe(list);
  });
});
