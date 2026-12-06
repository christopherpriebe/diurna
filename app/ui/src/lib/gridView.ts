/**
 * The view preferences of the time grid (D94): how tall an hour is (zoom) and
 * which hours a day column draws. Pure helpers; `state/gridView` keeps the
 * choice and `localStorage` remembers it.
 *
 * @module
 */
import type { GridWindow } from "./layout";
import { formatTime } from "./time";

/** One step of the zoom: its name and the pixels it gives an hour. */
export interface ZoomLevel {
  /** Stored name of the level. */
  id: string;
  /** What the level is called. */
  label: string;
  /** Pixels per hour of the grid. */
  hourPx: number;
}

/** The zoom levels, from the smallest hour to the tallest. The Ink design's 36px is {@link DEFAULT_ZOOM}. */
export const ZOOM_LEVELS: readonly ZoomLevel[] = [
  { id: "compact", label: "Compact", hourPx: 28 },
  { id: "normal", label: "Normal", hourPx: 36 },
  { id: "tall", label: "Tall", hourPx: 48 },
  { id: "taller", label: "Taller", hourPx: 64 },
];

/** Index in {@link ZOOM_LEVELS} of the level the grid starts at: the design's 36px per hour. */
export const DEFAULT_ZOOM = 1;

/** The level `delta` steps from `index`, held inside the list: zooming stops at both ends. */
export function stepZoom(index: number, delta: number): number {
  return Math.min(ZOOM_LEVELS.length - 1, Math.max(0, index + delta));
}

/** The hours a day column draws, as whole hours from midnight of its day; `end` counts past midnight (25 is 1:00 the next day). */
export interface VisibleHours {
  /** First drawn hour, 0 to `LAST_HOUR - MIN_SPAN_HOURS`. */
  start: number;
  /** Hour after the last drawn one, `MIN_SPAN_HOURS` to {@link LAST_HOUR}. */
  end: number;
}

/** The latest hour a column can end at: 1:00 the next day, the hour the grid draws after midnight (D53). */
export const LAST_HOUR = 25;

/** The fewest hours a column draws, so the grid never collapses to a sliver. */
export const MIN_SPAN_HOURS = 4;

/** The whole day plus the first hour of the next: what the grid drew before there was a choice. */
export const DEFAULT_HOURS: VisibleHours = { start: 0, end: LAST_HOUR };

const clamp = (n: number, low: number, high: number) => Math.min(high, Math.max(low, Math.round(n)));

/** `hours` with the first drawn hour set to `start`, the end pushed later if the span would get too short. */
export function withStart(hours: VisibleHours, start: number): VisibleHours {
  const s = clamp(start, 0, LAST_HOUR - MIN_SPAN_HOURS);
  return { start: s, end: Math.max(hours.end, s + MIN_SPAN_HOURS) };
}

/** `hours` with the end set to `end`, the start pulled earlier if the span would get too short. */
export function withEnd(hours: VisibleHours, end: number): VisibleHours {
  const e = clamp(end, MIN_SPAN_HOURS, LAST_HOUR);
  return { start: Math.min(hours.start, e - MIN_SPAN_HOURS), end: e };
}

/** The grid window for a zoom level (an index of {@link ZOOM_LEVELS}) and the visible hours. */
export function gridWindow(zoom: number, hours: VisibleHours): GridWindow {
  const level = ZOOM_LEVELS[clamp(zoom, 0, ZOOM_LEVELS.length - 1)] as ZoomLevel;
  return { start: hours.start * 60, end: hours.end * 60, hourPx: level.hourPx };
}

/** An hour as a clock time for the hour selects: `7am`, `10pm`, and the hours after midnight with their day (`1am (next day)`). */
export function hourLabel(hour: number): string {
  return hour >= 24 ? `${formatTime(hour * 60)} (next day)` : formatTime(hour * 60);
}

/** The view preferences. */
export interface GridPrefs {
  /** Index in {@link ZOOM_LEVELS}. */
  zoom: number;
  /** The drawn hours. */
  hours: VisibleHours;
}

/** The preferences before anything was chosen. */
export const DEFAULT_PREFS: GridPrefs = { zoom: DEFAULT_ZOOM, hours: DEFAULT_HOURS };

/**
 * The preferences in a stored JSON text (`{ zoom, startHour, endHour }`):
 * anything missing or of the wrong shape counts as its default, and hours out
 * of range are brought back inside it.
 */
export function parsePrefs(raw: string | null): GridPrefs {
  let value: unknown;
  try {
    value = JSON.parse(raw ?? "null");
  } catch {
    return DEFAULT_PREFS;
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) return DEFAULT_PREFS;
  const stored = value as Record<string, unknown>;
  const zoom = ZOOM_LEVELS.findIndex((level) => level.id === stored.zoom);
  const hour = (key: string, fallback: number) => (typeof stored[key] === "number" && Number.isFinite(stored[key]) ? (stored[key] as number) : fallback);
  const hours = withStart(withEnd(DEFAULT_HOURS, hour("endHour", DEFAULT_HOURS.end)), hour("startHour", DEFAULT_HOURS.start));
  return { zoom: zoom < 0 ? DEFAULT_ZOOM : zoom, hours };
}

/** The JSON text {@link parsePrefs} reads back. */
export function stringifyPrefs(prefs: GridPrefs): string {
  return JSON.stringify({ zoom: ZOOM_LEVELS[prefs.zoom]?.id, startHour: prefs.hours.start, endHour: prefs.hours.end });
}
