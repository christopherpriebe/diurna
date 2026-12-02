/**
 * The window of a day column and the scale of the week grid. The scale comes
 * from the Ink direction of `docs/design/DiurnaWeek.dc.html` (`H = 36`). The
 * column covers the whole day plus the hour past midnight (D53); the design's
 * own window is what the grid is scrolled to when it opens.
 */
import type { Minutes } from "../dates";

/** The slice of a day a column draws and the scale of the grid. */
export interface GridWindow {
  /** First drawn minute (0 = midnight). */
  start: Minutes;
  /** Minute after the last drawn one (1500 = 1:00 the next day). */
  end: Minutes;
  /** Pixels per hour. */
  hourPx: number;
}

/**
 * What a column draws: the whole day, 0:00 to 1:00 the next day, at 36px per
 * hour (D53). The last hour is the next day's first hour, as the Ink design
 * draws it; the grid scrolls over the rest.
 */
export const DEFAULT_WINDOW: GridWindow = { start: 0, end: 1500, hourPx: 36 };

/** The Ink design's window, 6:00 to 1:00 the next day: the part the grid is scrolled to when it opens. */
export const DESIGN_WINDOW: GridWindow = { start: 360, end: 1500, hourPx: 36 };

/** The minute at the top of the grid when it opens and "now" is not in view: the start of {@link DESIGN_WINDOW}. */
export const HOME_MINUTE = DESIGN_WINDOW.start;

/** A box never gets shorter than this, so very short items stay clickable. */
export const MIN_BOX_PX = 14;

/** Total pixel height of the grid for `win`. */
export function gridHeight(win: GridWindow = DEFAULT_WINDOW): number {
  return ((win.end - win.start) / 60) * win.hourPx;
}

/** Pixel offset from the top of the grid of a minute in column coordinates. */
export function minuteToY(minute: Minutes, win: GridWindow = DEFAULT_WINDOW): number {
  return ((minute - win.start) / 60) * win.hourPx;
}

/**
 * The minute in column coordinates at a pixel offset from the top of the grid
 * (the inverse of {@link minuteToY}), clamped to the window. For turning a
 * pointer position into a time, scroll offset included.
 */
export function yToMinute(y: number, win: GridWindow = DEFAULT_WINDOW): Minutes {
  const minute = win.start + (y / win.hourPx) * 60;
  return Math.min(Math.max(minute, win.start), win.end);
}
