/**
 * The view preferences of the time grid (D94): the zoom level and the visible
 * hours. They belong to this machine and window, not to the calendar, so they
 * are kept in `localStorage` like the hidden stale proposals (`hideStale`) and
 * are read when the app state is created, before the first render: the grid
 * opens at the saved scale without a jump. Where storage is unavailable they
 * last for the session.
 *
 * @module
 */
import { type Accessor, createMemo, createSignal } from "solid-js";
import {
  DEFAULT_PREFS,
  DEFAULT_ZOOM,
  type GridPrefs,
  type VisibleHours,
  ZOOM_LEVELS,
  gridWindow,
  parsePrefs,
  stepZoom,
  stringifyPrefs,
  withEnd,
  withStart,
} from "../lib/gridView";
import type { GridWindow } from "../lib/layout";
import { type KeyValueStore, browserStorage } from "./hideStale";

/** The `localStorage` key of the preferences (JSON). */
export const GRID_VIEW_KEY = "diurna.gridView";

/** The grid's zoom and visible hours. */
export interface GridView {
  /** The window the day and week grids draw: the visible hours at the zoom level's scale. */
  window: Accessor<GridWindow>;
  /** The zoom level, an index of `ZOOM_LEVELS`. */
  zoom: Accessor<number>;
  /** Whether there is a taller level. */
  canZoomIn: Accessor<boolean>;
  /** Whether there is a smaller level. */
  canZoomOut: Accessor<boolean>;
  /** One level taller; nothing at the last. */
  zoomIn: () => void;
  /** One level smaller; nothing at the first. */
  zoomOut: () => void;
  /** Back to the default level. */
  resetZoom: () => void;
  /** The visible hours. */
  hours: Accessor<VisibleHours>;
  /** Set the first drawn hour; the end moves later if the span would get too short. */
  setStart: (hour: number) => void;
  /** Set the end hour (the hour after the last drawn one); the start moves earlier if the span would get too short. */
  setEnd: (hour: number) => void;
}

/** The preferences kept in `store`; the defaults for nothing or something unreadable. */
function load(store: KeyValueStore | null): GridPrefs {
  try {
    return parsePrefs(store?.getItem(GRID_VIEW_KEY) ?? null);
  } catch {
    return DEFAULT_PREFS;
  }
}

/** Create the grid view over `store` (the browser's `localStorage` by default). Call it inside a reactive owner. */
export function createGridView(store: KeyValueStore | null = browserStorage()): GridView {
  const initial = load(store);
  const [zoom, setZoom] = createSignal(initial.zoom);
  const [hours, setHours] = createSignal(initial.hours);
  const save = () => {
    try {
      store?.setItem(GRID_VIEW_KEY, stringifyPrefs({ zoom: zoom(), hours: hours() }));
    } catch {
      // Storage is full or blocked: the choice holds for this session.
    }
  };
  const changeZoom = (next: number) => {
    if (next === zoom()) return;
    setZoom(next);
    save();
  };
  const changeHours = (next: VisibleHours) => {
    const now = hours();
    if (next.start === now.start && next.end === now.end) return;
    setHours(next);
    save();
  };
  return {
    window: createMemo(() => gridWindow(zoom(), hours())),
    zoom,
    canZoomIn: () => zoom() < ZOOM_LEVELS.length - 1,
    canZoomOut: () => zoom() > 0,
    zoomIn: () => changeZoom(stepZoom(zoom(), 1)),
    zoomOut: () => changeZoom(stepZoom(zoom(), -1)),
    resetZoom: () => changeZoom(DEFAULT_ZOOM),
    hours,
    setStart: (hour) => changeHours(withStart(hours(), hour)),
    setEnd: (hour) => changeHours(withEnd(hours(), hour)),
  };
}
