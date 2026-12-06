/**
 * Scrolling the time grid (D53): where it opens, what a selection brings into
 * view and how fast a drag near an edge scrolls. Pure arithmetic on pixels;
 * the component reads and writes `scrollTop`.
 */
import { occurrenceKey } from "../detailLabel";
import type { DateString, Minutes } from "../dates";
import type { ColumnLayout } from "./column";
import { DEFAULT_WINDOW, type GridWindow, HOME_MINUTE, minuteToY } from "./window";

/** Hours above "now" that stay visible when the grid opens on it (2.5, as the prototype does). */
export const HOURS_ABOVE_NOW = 2.5;

/** Pixels kept above an occurrence's start when the grid scrolls to it (the prototype's 80). */
export const OCCURRENCE_MARGIN_PX = 80;

/** Pixels kept between a revealed box and the edge of the viewport. */
export const REVEAL_MARGIN_PX = 24;

/** Distance from the top or bottom edge of the viewport inside which a drag scrolls. */
export const EDGE_ZONE_PX = 40;

/** The most pixels a drag scrolls per frame, reached at the very edge (or beyond it). */
export const EDGE_MAX_STEP_PX = 18;

/** A vertical extent in the grid's pixels. */
export interface PixelSpan {
  /** Top edge. */
  top: number;
  /** Bottom edge. */
  bottom: number;
}

/** The scroll container as the arithmetic sees it. */
export interface Viewport {
  /** Pixels scrolled from the top of the grid. */
  scrollTop: number;
  /** Visible height; 0 while there is no layout (jsdom, a hidden element). */
  height: number;
}

/**
 * Where the grid was scrolled to last, kept outside the grid so it survives
 * the grid being rebuilt (a switch between the week and day view). A plain
 * holder, not a signal: it is written on every scroll and nothing reacts to it.
 */
export interface ScrollMemory {
  /** The last `scrollTop`, or `null` before the grid has ever been placed. */
  top: number | null;
  /** The selection key (`id@date`) the grid last brought into view, so a grid that is rebuilt for the same selection does not do it again. */
  revealed?: string | null;
}

/**
 * Where the grid opens: the current time with {@link HOURS_ABOVE_NOW} hours
 * of context above it when `nowMinute` (in column coordinates) is in view,
 * else the top of the design's window, 6:00. Never negative.
 */
export function initialScrollTop(nowMinute: Minutes | null, win: GridWindow = DEFAULT_WINDOW): number {
  const target = nowMinute === null ? minuteToY(HOME_MINUTE, win) : minuteToY(nowMinute, win) - HOURS_ABOVE_NOW * win.hourPx;
  return Math.max(0, target);
}

/**
 * The `scrollTop` that brings `span` fully into view, scrolling as little as
 * possible and leaving a `margin` to the viewport edge; `null` when it is
 * fully in view already (however close to the edge), or when the viewport has
 * no height (nothing is laid out). A span taller than the viewport is aligned
 * on its top.
 */
export function revealScrollTop(span: PixelSpan, view: Viewport, margin = REVEAL_MARGIN_PX): number | null {
  if (view.height <= 0 || inView(span, view)) return null;
  const roomy = span.bottom - span.top + 2 * margin <= view.height;
  if (span.top < view.scrollTop || !roomy) return Math.max(0, span.top - margin);
  return span.bottom + margin - view.height;
}

/** Whether `span` lies fully inside the viewport. */
function inView(span: PixelSpan, view: Viewport): boolean {
  return span.top >= view.scrollTop && span.bottom <= view.scrollTop + view.height;
}

/**
 * The `scrollTop` that brings an occurrence into view: `null` when any of its
 * boxes (it may be drawn in two columns) is fully in view, else the minimal
 * scroll to the box of its own date.
 */
export function revealOccurrenceScrollTop(
  placement: OccurrenceSpans,
  view: Viewport,
  margin = REVEAL_MARGIN_PX,
): number | null {
  if (view.height <= 0 || placement.all.some((span) => inView(span, view))) return null;
  return revealScrollTop(placement.own, view, margin);
}

/**
 * The `scrollTop` that puts a minute `margin` pixels below the top, for an
 * explicit "go there" (a search hit, a todo's block); `null` when the minute
 * is well in view already (not within `margin` of the bottom either), so that
 * going to something on screen does not move it. Without a viewport height it
 * always scrolls.
 */
export function scrollToMinuteTop(
  minute: Minutes,
  view: Viewport,
  win: GridWindow = DEFAULT_WINDOW,
  margin = OCCURRENCE_MARGIN_PX,
): number | null {
  const y = minuteToY(minute, win);
  if (view.height > 0 && y >= view.scrollTop && y <= view.scrollTop + view.height - margin) return null;
  return Math.max(0, y - margin);
}

/**
 * How many pixels to scroll this frame for a drag whose pointer is at
 * `pointerY` over a scroll container spanning `top` to `bottom` (all in client
 * pixels): negative near the top edge, positive near the bottom, 0 elsewhere.
 * The speed grows linearly from 0 at the edge of the zone to
 * {@link EDGE_MAX_STEP_PX} at the container's edge, and stays there beyond it.
 */
export function edgeScrollDelta(pointerY: number, top: number, bottom: number, zone = EDGE_ZONE_PX): number {
  if (bottom - top <= 2 * zone) return 0;
  const speed = (depth: number) => Math.min(1, Math.max(0, depth / zone)) * EDGE_MAX_STEP_PX;
  if (pointerY < top + zone) return -Math.round(speed(top + zone - pointerY));
  if (pointerY > bottom - zone) return Math.round(speed(pointerY - (bottom - zone)));
  return 0;
}

/** Every box an occurrence is drawn in, in pixels of the grid. */
export interface OccurrenceSpans {
  /** The box in the column of the occurrence's own date, else the first one. */
  own: PixelSpan;
  /** All the boxes, in column order: an item of the first hour after midnight is also drawn at the bottom of the previous column, a night in each column it runs through. */
  all: PixelSpan[];
}

/**
 * Where an occurrence is drawn: every box in the columns, and the one in the
 * column of its own date. `null` when no shown column draws it.
 */
export function locateOccurrence(
  columns: readonly ColumnLayout[],
  itemId: string,
  date: DateString,
): OccurrenceSpans | null {
  const key = occurrenceKey(itemId, date);
  const all: PixelSpan[] = [];
  let own: PixelSpan | null = null;
  for (const column of columns) {
    const item = column.items.find((i) => i.key === key);
    const placed = (item && (item.plan ?? item.actual)) ?? column.bands.find((b) => b.key === key)?.plan;
    if (!placed) continue;
    const span = { top: placed.top, bottom: placed.top + placed.height };
    all.push(span);
    if (column.date === date) own = span;
  }
  const first = all[0];
  return first ? { own: own ?? first, all } : null;
}

/** The occurrence a selection key (`id@date`) stands for, split back into its parts. */
export function splitOccurrenceKey(key: string): { itemId: string; date: DateString } | null {
  const at = key.lastIndexOf("@");
  return at > 0 ? { itemId: key.slice(0, at), date: key.slice(at + 1) } : null;
}

/**
 * The minute to keep where it is when the grid's scale or first hour changes:
 * the first of `candidates` (in order of importance: the selected item, the now
 * line) that is inside the viewport of `win`, else the minute at the top of
 * the viewport. Without a viewport height only the top counts.
 */
export function anchorMinute(view: Viewport, win: GridWindow, candidates: readonly (Minutes | null)[]): Minutes {
  if (view.height > 0) {
    for (const minute of candidates) {
      if (minute === null) continue;
      const y = minuteToY(minute, win);
      if (y >= view.scrollTop && y <= view.scrollTop + view.height) return minute;
    }
  }
  return win.start + (view.scrollTop / win.hourPx) * 60;
}

/**
 * The `scrollTop` under the window `to` that leaves `minute` at the same
 * distance from the top of the viewport as it had under `from` (zoom keeps the
 * hour you are looking at). Never negative.
 */
export function anchoredScrollTop(minute: Minutes, view: Viewport, from: GridWindow, to: GridWindow): number {
  const offset = minuteToY(minute, from) - view.scrollTop;
  return Math.max(0, minuteToY(minute, to) - offset);
}
