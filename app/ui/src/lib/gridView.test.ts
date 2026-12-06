import { describe, expect, it } from "vitest";
import {
  DEFAULT_HOURS,
  DEFAULT_PREFS,
  DEFAULT_ZOOM,
  MIN_SPAN_HOURS,
  ZOOM_LEVELS,
  gridWindow,
  hourLabel,
  parsePrefs,
  stepZoom,
  withEnd,
  withStart,
} from "./gridView";
import { DEFAULT_WINDOW } from "./layout";

describe("zoom_levels", () => {
  it("has the 36px grid as its default level, between a compact and a taller one", () => {
    const px = ZOOM_LEVELS.map((l) => l.hourPx);
    expect(px).toEqual([...px].sort((a, b) => a - b));
    expect(ZOOM_LEVELS[DEFAULT_ZOOM]?.hourPx).toBe(36);
    expect(DEFAULT_ZOOM).toBeGreaterThan(0);
    expect(DEFAULT_ZOOM).toBeLessThan(ZOOM_LEVELS.length - 1);
  });

  it("steps one level and stops at both ends", () => {
    const last = ZOOM_LEVELS.length - 1;
    expect(stepZoom(DEFAULT_ZOOM, 1)).toBe(DEFAULT_ZOOM + 1);
    expect(stepZoom(DEFAULT_ZOOM, -1)).toBe(DEFAULT_ZOOM - 1);
    expect(stepZoom(last, 1)).toBe(last);
    expect(stepZoom(0, -1)).toBe(0);
  });
});

describe("visible_hours", () => {
  it("default to the whole day plus the first hour of the next, which is the grid's own default window", () => {
    expect(gridWindow(DEFAULT_ZOOM, DEFAULT_HOURS)).toEqual(DEFAULT_WINDOW);
  });

  it("turn into a window in minutes at the level's scale", () => {
    expect(gridWindow(0, { start: 7, end: 22 })).toEqual({ start: 420, end: 1320, hourPx: ZOOM_LEVELS[0]?.hourPx });
  });

  it("push the end out when a later start would leave less than the minimum span", () => {
    expect(withStart({ start: 7, end: 12 }, 10)).toEqual({ start: 10, end: 10 + MIN_SPAN_HOURS });
    expect(withStart(DEFAULT_HOURS, 8)).toEqual({ start: 8, end: 25 });
  });

  it("pull the start back when an earlier end would leave less than the minimum span", () => {
    expect(withEnd({ start: 9, end: 20 }, 11)).toEqual({ start: 11 - MIN_SPAN_HOURS, end: 11 });
    expect(withEnd({ start: 0, end: 25 }, 22)).toEqual({ start: 0, end: 22 });
  });

  it("keep both inside the day plus its first hour", () => {
    expect(withStart(DEFAULT_HOURS, -3).start).toBe(0);
    expect(withStart(DEFAULT_HOURS, 30)).toEqual({ start: 25 - MIN_SPAN_HOURS, end: 25 });
    expect(withEnd(DEFAULT_HOURS, 99).end).toBe(25);
    expect(withEnd(DEFAULT_HOURS, 0)).toEqual({ start: 0, end: MIN_SPAN_HOURS });
  });

  it("are labelled as clock times, the hours after midnight with their day", () => {
    expect(hourLabel(0)).toBe("12am");
    expect(hourLabel(7)).toBe("7am");
    expect(hourLabel(22)).toBe("10pm");
    expect(hourLabel(24)).toBe("12am (next day)");
    expect(hourLabel(25)).toBe("1am (next day)");
  });
});

describe("stored_preferences", () => {
  it("read back what was saved", () => {
    const prefs = { zoom: 2, hours: { start: 6, end: 23 } };
    expect(parsePrefs(JSON.stringify({ zoom: "tall", startHour: 6, endHour: 23 }))).toEqual(prefs);
  });

  it("fall back to the defaults for nothing, junk or the wrong shapes", () => {
    expect(parsePrefs(null)).toEqual(DEFAULT_PREFS);
    expect(parsePrefs("not json")).toEqual(DEFAULT_PREFS);
    expect(parsePrefs("[]")).toEqual(DEFAULT_PREFS);
    expect(parsePrefs(JSON.stringify({ zoom: "huge", startHour: "x", endHour: null }))).toEqual(DEFAULT_PREFS);
  });

  it("repair hours that are out of range or too close together", () => {
    expect(parsePrefs(JSON.stringify({ startHour: 12, endHour: 13 })).hours).toEqual({ start: 12, end: 12 + MIN_SPAN_HOURS });
    expect(parsePrefs(JSON.stringify({ startHour: -4, endHour: 80 })).hours).toEqual({ start: 0, end: 25 });
  });
});
