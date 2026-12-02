import { describe, expect, it } from "vitest";
import {
  formatDelta,
  gridRows,
  resolveActual,
  snapActualStart,
  statLines,
  wrapActualEnd,
} from "./actual";

const PLAN = { start: 540, end: 630 }; // 9:00 to 10:30

describe("snapActualStart", () => {
  it("keeps a time on the planned day", () => {
    expect(snapActualStart(545, 540)).toBe(545);
  });

  it("takes the evening before for a plan just after midnight", () => {
    expect(snapActualStart(23 * 60 + 50, 30)).toBe(-10);
  });

  it("takes the next morning for a plan late in the evening", () => {
    expect(snapActualStart(10, 23 * 60 + 30)).toBe(1450);
  });

  it("picks the earlier day on an exact tie", () => {
    expect(snapActualStart(720, 0)).toBe(-720);
  });
});

describe("wrapActualEnd", () => {
  it("keeps an end after the start", () => {
    expect(wrapActualEnd(640, 545)).toBe(640);
  });

  it("moves an end at or before the start to the next day", () => {
    expect(wrapActualEnd(60, 23 * 60)).toBe(1500);
    expect(wrapActualEnd(545, 545)).toBe(545 + 1440);
  });

  it("pulls an end from a negative start forward only as far as needed", () => {
    expect(wrapActualEnd(30, -10)).toBe(30);
    expect(wrapActualEnd(0, -10)).toBe(0);
  });

  it("brings an end more than a day after the start back", () => {
    expect(wrapActualEnd(600 + 1440 * 2, 540)).toBe(600);
  });
});

describe("resolveActual", () => {
  it("combines both rules", () => {
    expect(resolveActual(23 * 60 + 50, 30, 20)).toEqual({ start: -10, end: 30 });
    expect(resolveActual(23 * 60, 60, 23 * 60)).toEqual({ start: 1380, end: 1500 });
  });
});

describe("formatDelta", () => {
  it("signs differences and names none", () => {
    expect(formatDelta(10)).toBe("+10m");
    expect(formatDelta(-5)).toBe("−5m");
    expect(formatDelta(65)).toBe("+1h 5m");
    expect(formatDelta(0)).toBe("0m");
    expect(formatDelta(0.4)).toBe("0m");
  });
});

describe("gridRows", () => {
  it("has one Time row, with the plan range only when nothing is logged", () => {
    expect(gridRows(PLAN, null, false)).toEqual([
      { label: "Time", plan: "9–10:30am", actual: null, diff: null, diffNote: null },
    ]);
  });

  it("writes the actual range and how far the start was off", () => {
    expect(gridRows(PLAN, { start: 550, end: 650 }, false)).toEqual([
      { label: "Time", plan: "9–10:30am", actual: "9:10–10:50am", diff: "+10m", diffNote: "from the planned start" },
    ]);
    expect(gridRows(PLAN, { start: 535, end: 600 }, false)[0]).toMatchObject({
      actual: "8:55–10am",
      diff: "−5m",
    });
  });

  it("ends a running actual at now", () => {
    expect(gridRows(PLAN, { start: 545, end: 570 }, true)[0]).toMatchObject({
      actual: "9:05am–now",
      diff: "+5m",
    });
  });
});

describe("statLines", () => {
  it("states the plan, and that it ends the next day", () => {
    expect(statLines(PLAN, null, false)).toEqual(["Planned 1h 30m"]);
    expect(statLines({ start: 1380, end: 1500 }, null, false)).toEqual(["Planned 2h, ends the next day"]);
  });

  it("compares a logged actual with the plan", () => {
    expect(statLines(PLAN, { start: 550, end: 650 }, false)).toEqual([
      "Planned 1h 30m",
      "Actual 1h 40m. Started 10m late, ran 10m long.",
    ]);
    expect(statLines(PLAN, { start: 530, end: 600 }, false)[1]).toBe(
      "Actual 1h 10m. Started 10m early, ran 20m short.",
    );
  });

  it("calls a difference under 3 minutes on time and as planned", () => {
    expect(statLines(PLAN, { start: 542, end: 632 }, false)[1]).toBe(
      "Actual 1h 30m. Started on time, ran as planned.",
    );
    expect(statLines(PLAN, { start: 543, end: 636 }, false)[1]).toBe(
      "Actual 1h 33m. Started 3m late, ran 3m long.",
    );
  });

  it("reports a running timer by its time so far", () => {
    expect(statLines(PLAN, { start: 545, end: 570 }, true)).toEqual(["Planned 1h 30m", "Actual so far 25m"]);
  });
});
