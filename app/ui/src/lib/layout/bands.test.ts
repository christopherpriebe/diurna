import { describe, expect, it } from "vitest";
import { makeOccurrence } from "../../test/fixtures";
import { bedColumnShift, placeBand } from "./bands";
import { DEFAULT_WINDOW } from "./window";

const night = (planned: [number, number], actual?: [number, number]) =>
  makeOccurrence("n", "2026-10-16", planned, {
    type_id: "core-sleep/night",
    actual: actual ? { start: actual[0], end: actual[1] } : null,
  });

describe("placeBand", () => {
  it("rules the bedtime and the wake time of a night inside one column", () => {
    const band = placeBand(night([1380, 1440]), 0, DEFAULT_WINDOW);
    expect(band).toMatchObject({ bedRule: true, wakeRule: true, continued: false, labelMinute: 1380 });
  });

  it("shows the bedtime at the bottom of the own column and the wake time in the next, for a night that starts at midnight", () => {
    // Filed under Friday at 1440..1920 (12am to 8am Saturday): Saturday's column draws it from its top.
    const own = placeBand(night([1440, 1920]), 0, DEFAULT_WINDOW);
    expect(own).toMatchObject({ bedRule: true, wakeRule: false, continued: false, labelMinute: 1440 });
    const next = placeBand(night([1440, 1920]), -1, DEFAULT_WINDOW);
    expect(next?.plan).toMatchObject({ start: 0, end: 480, top: 0, cutTop: false });
    expect(next).toMatchObject({ bedRule: false, wakeRule: true, continued: true, labelMinute: 480 });
  });

  it("continues a night from the evening before as well, with the whole-day window or the design's", () => {
    const next = placeBand(night([1380, 1860]), -1, DEFAULT_WINDOW);
    expect(next).toMatchObject({ bedRule: false, wakeRule: true, continued: true, labelMinute: 420 });
  });

  it("rules a logged night at the real bedtime and wake time, in the column they fall in", () => {
    const planned: [number, number] = [1380, 1920];
    const logged: [number, number] = [1560, 2040];
    // The own column ends at 1500: the real bedtime (1560) is not in it, so the plan keeps its rules there.
    const own = placeBand(night(planned, logged), 0, DEFAULT_WINDOW);
    expect(own).toMatchObject({ actual: null, logged: null, planMarks: false });
    // 2am to 10am are both in the next column: the wake time is the label.
    const next = placeBand(night(planned, logged), -1, DEFAULT_WINDOW);
    expect(next?.logged).toEqual({ bedRule: true, wakeRule: true, labelMinute: 600 });
    expect(next?.planMarks).toBe(false);
    expect(placeBand(night(planned), 0, DEFAULT_WINDOW)).toMatchObject({ logged: null, planMarks: true, bedRule: true });
  });

  it("names a bedtime in one column only, on both sides of midnight", () => {
    // [shift, bedRule, wakeRule] of the evening column and the next, for a night filed under Monday.
    const columns = (start: number) =>
      [0, -1].map((shift) => {
        const band = placeBand(night([start, start + 480]), shift, DEFAULT_WINDOW);
        return [band?.bedRule, band?.wakeRule, band?.labelled] as const;
      });
    expect(columns(1439)).toEqual([[true, false, true], [false, true, true]]);
    expect(columns(1440)).toEqual([[true, false, true], [false, true, true]]);
    expect(columns(1441)).toEqual([[true, false, true], [false, true, true]]);
  });

  it("gives a bedtime at exactly midnight to the evening column, for a night filed under the morning", () => {
    // 12am Tuesday as 0..480 dated Tuesday: Monday's last hour draws its first hour with the bed rule, Tuesday only the wake.
    const evening = placeBand(night([0, 480]), 1, DEFAULT_WINDOW);
    expect(evening).toMatchObject({ bedRule: true, wakeRule: false, labelled: true, labelMinute: 1440 });
    const morning = placeBand(night([0, 480]), 0, DEFAULT_WINDOW);
    expect(morning).toMatchObject({ bedRule: false, wakeRule: true, labelled: true, labelMinute: 480 });
  });

  it("draws the first hour of a night that starts later, in the column before, with no rule and no label", () => {
    // 12:30am dated Tuesday (30..510): its own column is the owner; the hour at Monday's bottom is a copy.
    const copy = placeBand(night([30, 510]), 1, DEFAULT_WINDOW);
    expect(copy).toMatchObject({ bedRule: false, wakeRule: false, labelled: false });
    expect(placeBand(night([30, 510]), 0, DEFAULT_WINDOW)).toMatchObject({ bedRule: true, wakeRule: true, labelMinute: 30 });
  });

  it("gives a bedtime past the evening column's window to the column it falls in", () => {
    // 2am Tuesday filed under Monday (1560..2040): the evening column has none of it.
    expect(placeBand(night([1560, 2040]), 0, DEFAULT_WINDOW)).toBeNull();
    expect(placeBand(night([1560, 2040]), -1, DEFAULT_WINDOW)).toMatchObject({ bedRule: true, wakeRule: true, labelMinute: 120 });
  });

  it("rules a real bedtime at exactly midnight in the evening column only", () => {
    const planned: [number, number] = [1380, 1860];
    const logged: [number, number] = [1440, 1920];
    const own = placeBand(night(planned, logged), 0, DEFAULT_WINDOW);
    expect(own?.logged).toEqual({ bedRule: true, wakeRule: false, labelMinute: 1440 });
    const next = placeBand(night(planned, logged), -1, DEFAULT_WINDOW);
    expect(next?.logged).toEqual({ bedRule: false, wakeRule: true, labelMinute: 480 });
  });

  it("draws a logged night where its plan is not, with the logged bed rule", () => {
    // Planned 2am to 10am Tuesday (1560..2040 under Monday), logged from 11pm: Monday has none of the plan but the logged fill.
    const own = placeBand(night([1560, 2040], [1380, 1860]), 0, DEFAULT_WINDOW);
    expect(own).not.toBeNull();
    expect(own?.actual).toMatchObject({ start: 1380, end: 1500 });
    expect(own?.logged).toEqual({ bedRule: true, wakeRule: false, labelMinute: 1380 });
    expect(own?.planMarks).toBe(false);
    // With no actual in the column either, there is no band.
    expect(placeBand(night([1560, 2040], [1380, 1860]), 2, DEFAULT_WINDOW)).toBeNull();
  });

  it("is continued only where the bedtime is not", () => {
    const flags = (planned: [number, number], shift: number) => placeBand(night(planned), shift, DEFAULT_WINDOW)?.continued;
    expect(flags([1380, 1860], 0)).toBe(false);
    expect(flags([1380, 1860], -1)).toBe(true);
    // Filed under the morning it starts on (0..480): its own column is the continuation, the column before has the bed.
    expect(flags([0, 480], 1)).toBe(false);
    expect(flags([0, 480], 0)).toBe(true);
    // A bedtime past the window (2am as 1560): the evening column draws none of it, the next has the bed.
    expect(flags([1560, 2040], -1)).toBe(false);
  });

  it("takes continued from the logged bedtime where only the logged box is drawn", () => {
    // Planned 2am Tuesday (1560..2040 under Monday), logged from 11pm: Monday has only the logged fill, which holds the bedtime.
    const planned: [number, number] = [1560, 2040];
    const logged: [number, number] = [1380, 1860];
    expect(placeBand(night(planned, logged), 0, DEFAULT_WINDOW)?.continued).toBe(false);
  });

  it("draws no logged rule in a copy of the first hour of a night logged after midnight", () => {
    // Logged 12:30am to 8:30am dated Tuesday (30..510): Monday's bottom hour shows the fill but no rule.
    const copy = placeBand(night([0, 480], [30, 510]), 1, DEFAULT_WINDOW);
    expect(copy?.actual).not.toBeNull();
    expect(copy?.logged).toBeNull();
  });
});

describe("bedColumnShift", () => {
  it("is the own column for a bedtime up to the end of the window, and midnight exactly", () => {
    expect([1, 1380, 1439, 1440, 1441, 1499].map((m) => bedColumnShift(m, DEFAULT_WINDOW))).toEqual([0, 0, 0, 0, 0, 0]);
  });

  it("is the column before for a night filed under the morning it starts on", () => {
    expect([0, -60].map((m) => bedColumnShift(m, DEFAULT_WINDOW))).toEqual([1, 1]);
  });

  it("is the column of the calendar day for a bedtime past the window", () => {
    expect([1500, 1560, 2879, 2880, 2881].map((m) => bedColumnShift(m, DEFAULT_WINDOW))).toEqual([-1, -1, -1, -1, -2]);
  });
});
