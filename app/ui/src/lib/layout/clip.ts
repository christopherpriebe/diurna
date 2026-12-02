/**
 * Clipping spans to the window and shifting them between day columns.
 */
import type { Span } from "../api";
import { MINUTES_PER_DAY, type Minutes } from "../dates";
import { DEFAULT_WINDOW, type GridWindow, minuteToY } from "./window";

/** A span clipped to the window and placed in pixels. */
export interface Box {
  /** Clipped start, minutes in column coordinates. */
  start: Minutes;
  /** Clipped end, minutes in column coordinates. */
  end: Minutes;
  /** Top edge in pixels. */
  top: number;
  /** Height in pixels: exact, or at least the `minHeight` given to {@link clipSpan}. */
  height: number;
  /** The span continues above the window. */
  cutTop: boolean;
  /** The span continues below the window. */
  cutBottom: boolean;
}

/**
 * Clip `span` (already in column coordinates) to the window.
 *
 * The box height is exact unless `minHeight` is given: the clickable plan box
 * passes {@link MIN_BOX_PX}, the ink fill of an actual passes nothing, so the
 * fill is drawn exactly where {@link textLayout} reasons about it. A zero-length
 * span inside the window yields a box of height `minHeight` (0 for a fill, which
 * then draws nothing). Returns `null` for an inverted span or one with no part
 * inside the window.
 */
export function clipSpan(span: Span, win: GridWindow = DEFAULT_WINDOW, minHeight = 0): Box | null {
  if (span.end < span.start) return null;
  if (span.end === span.start) {
    if (span.start < win.start || span.start >= win.end) return null;
  } else if (span.end <= win.start || span.start >= win.end) {
    return null;
  }
  const start = Math.max(span.start, win.start);
  const end = Math.min(span.end, win.end);
  const top = minuteToY(start, win);
  return {
    start,
    end,
    top,
    height: Math.max(minuteToY(end, win) - top, minHeight),
    cutTop: span.start < win.start,
    cutBottom: span.end > win.end,
  };
}

/** A span moved by whole days: from the occurrence's clock to another column's. */
export function shiftSpan(span: Span, days: number): Span {
  return { start: span.start + days * MINUTES_PER_DAY, end: span.end + days * MINUTES_PER_DAY };
}
