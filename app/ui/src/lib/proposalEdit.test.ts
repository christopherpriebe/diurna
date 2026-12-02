import { describe, expect, it } from "vitest";
import { resolveTimes, startDayNote } from "./proposalEdit";

describe("resolveTimes", () => {
  const plan = (start: number, end: number) => ({ start, end });

  it("keeps a daytime proposal on its own day, whatever the distance of the move", () => {
    expect(resolveTimes(1200, 1260, plan(420, 480))).toEqual({ start: 1200, dur: 60 }); // 7:00 to 20:00
    expect(resolveTimes(480, 540, plan(1260, 1320))).toEqual({ start: 480, dur: 60 }); // 21:00 to 8:00
    expect(resolveTimes(1320, 1380, plan(600, 660))).toEqual({ start: 1320, dur: 60 }); // 10:00 to 22:00, a 12 hour move
  });

  it("wraps the end past the start only", () => {
    expect(resolveTimes(1320, 360, plan(1320, 1380))).toEqual({ start: 1320, dur: 480 }); // 22:00 to 6:00 next morning
  });

  it("gives the plan back for an untouched form", () => {
    expect(resolveTimes(540, 600, plan(540, 600))).toEqual({ start: 540, dur: 60 });
    expect(resolveTimes(1410, 420, plan(1410, 1860), true)).toEqual({ start: 1410, dur: 450 });
    expect(resolveTimes(0, 480, plan(1440, 1920), true)).toEqual({ start: 1440, dur: 480 });
  });

  it("follows D26 for a night: a bedtime before noon is after midnight", () => {
    expect(resolveTimes(1410, 15, plan(1410, 1860), true)).toEqual({ start: 1410, dur: 45 });
    expect(resolveTimes(15, 480, plan(1440, 1920), true)).toEqual({ start: 1455, dur: 465 });
    expect(resolveTimes(1350, 420, plan(1440, 1920), true).start).toBe(1350);
  });

  it("uses the frame of a non-night proposal planned past midnight", () => {
    expect(resolveTimes(30, 90, plan(1470, 1530))).toEqual({ start: 1470, dur: 60 });
  });
});

describe("startDayNote", () => {
  it("names the day a start past midnight falls on, and is silent on the date itself", () => {
    expect(startDayNote("2026-10-16", 1455)).toBe("Sat 17, after midnight");
    expect(startDayNote("2026-10-16", 1410)).toBeNull();
  });
});
