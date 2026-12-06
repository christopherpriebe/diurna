/**
 * What dragging an item box on the time grid does to its planned times
 * (D101): the pointer's movement turned into minutes at the grid's scale,
 * snapped to the quarter hour, then limited by the same rules as the keyboard's
 * move and resize (`nudgedStart`, `resizedDuration`, D92): a start never leaves
 * its day, a duration never drops below 15 minutes, the end never passes the
 * store's limit. A drag on an empty slot of a column selects a range to create (D103, {@link draggedSlot}) with the same
 * snap and the same minimum. Pure arithmetic on pixels and minutes; `state/itemDrag` reads
 * the pointer and the DOM.
 *
 * @module
 */
import { type DateString, MINUTES_PER_DAY, type Minutes } from "./dates";
import { MAX_DURATION, MIN_DURATION, STEP, nudgedStart, resizedDuration } from "./nudge";

/** How far a press must travel, in pixels, before it is a drag and not a click. */
export const DRAG_THRESHOLD_PX = 4;

/** What a drag does: move the item, change its end (`resize`, the bottom handle) or change its start (`resize-start`, the top one). */
export type DragKind = "move" | "resize" | "resize-start";

/** The planned span of the item being dragged: start (minutes from its own date's midnight) and length. */
export interface DragPlan {
  /** Planned start. */
  start: Minutes;
  /** Planned duration. */
  duration: Minutes;
}

/** What a drag would do to the item at the current pointer position. */
export interface DragOutcome {
  /** The planned start after the drag (the item's own when only its end or day changes). */
  start: Minutes;
  /** The planned duration after the drag. */
  duration: Minutes;
  /** Days from the item's own date to the day of the column the pointer is over; `0` for a resize. */
  dateShift: number;
  /** Whether anything differs from the item as it is; a drop that changes nothing sends nothing. */
  changed: boolean;
}

/** Whether a press that moved by `dx` and `dy` pixels has become a drag. */
export function pastThreshold(dx: number, dy: number): boolean {
  return Math.hypot(dx, dy) >= DRAG_THRESHOLD_PX;
}

/** `minutes` rounded to the nearest quarter of an hour (the grid's snap, the keys' step). */
export function snapToQuarter(minutes: Minutes): Minutes {
  return Math.round(minutes / STEP) * STEP;
}

/** The latest multiple of the step at or below `minutes`. */
function floorToQuarter(minutes: Minutes): Minutes {
  return Math.floor(minutes / STEP) * STEP;
}

/** The earliest multiple of the step at or above `minutes`. */
function ceilToQuarter(minutes: Minutes): Minutes {
  return Math.ceil(minutes / STEP) * STEP;
}

/** Pixels of vertical travel as minutes, at `hourPx` pixels per hour. */
function minutesOf(pixels: number, hourPx: number): Minutes {
  return (pixels / hourPx) * 60;
}

/** The drawn hours a drag is kept inside: the first and last minute of what the grid draws. */
export interface DragWindow {
  /** First drawn minute. */
  start: Minutes;
  /** Minute after the last drawn one. */
  end: Minutes;
}

/**
 * The start of an item that is dragged `dy` pixels down (up when negative) at `hourPx` pixels per hour: the dragged
 * start snapped to the quarter hour, then limited as the keyboard's move is ({@link nudgedStart}). Where the limit is
 * the last minute of the day the drag stops on the quarter before it, not on 23:59.
 *
 * A movement of less than half a step (7.5 minutes) keeps the start as it is, so that a drag that only goes sideways
 * does not tidy an off-quarter start (9:10) onto the grid (9:15); a larger one snaps as before (D101).
 *
 * With `win` (the hours the grid draws) the start also stays inside them: not before the first drawn minute and not
 * after the last drawn quarter hour, so the box is never dragged out of sight into the "earlier" and "later" markers.
 * An item that already starts outside them may stay where it is or move towards them.
 */
export function draggedStart(plan: DragPlan, dy: number, hourPx: number, win?: DragWindow): Minutes {
  if (Math.abs(minutesOf(dy, hourPx)) < STEP / 2) return plan.start;
  const wanted = snapToQuarter(plan.start + minutesOf(dy, hourPx));
  let limited = nudgedStart(plan.start, plan.duration, wanted - plan.start);
  if (limited < wanted) limited = Math.max(plan.start, floorToQuarter(limited));
  if (!win) return limited;
  const earliest = Math.min(win.start, plan.start);
  const latest = Math.max(win.end - STEP, plan.start);
  return Math.min(Math.max(limited, earliest), latest);
}

/**
 * The duration of an item whose end is dragged `dy` pixels down (up when negative) at `hourPx` pixels per hour: the
 * dragged end snapped to the quarter hour, then limited as the keyboard's resize is ({@link resizedDuration}): at
 * least 15 minutes, at most a day. With `win` the end also stays inside the drawn hours (an end already past them may
 * stay), so the handle never leaves the grid.
 */
export function draggedDuration(plan: DragPlan, dy: number, hourPx: number, win?: DragWindow): Minutes {
  const end = plan.start + plan.duration;
  const dragged = snapToQuarter(end + minutesOf(dy, hourPx));
  const wanted = win ? Math.min(dragged, Math.max(win.end, end)) : dragged;
  return resizedDuration(plan.start, plan.duration, wanted - end);
}

/**
 * The start and duration of an item whose start is dragged `dy` pixels down (up when negative) at `hourPx` pixels per
 * hour while its end stays where it is: the dragged start snapped to the quarter hour, then limited. Going up it stops
 * at midnight ({@link nudgedStart}'s day floor: an early-morning start filed under the evening before stays from 24:00
 * on) and where the item would be a day long ({@link MAX_DURATION}); going down it stops 15 minutes
 * ({@link MIN_DURATION}) before the end, on a quarter hour, and an item already shorter is not grown. As for a move, a
 * movement of less than half a step keeps an off-quarter start. With `win` the start also stays inside the drawn hours
 * (not before the first drawn minute, not after the last drawn quarter hour); a start already outside may stay or move
 * towards them.
 */
export function draggedTopEdge(plan: DragPlan, dy: number, hourPx: number, win?: DragWindow): DragPlan {
  const end = plan.start + plan.duration;
  if (Math.abs(minutesOf(dy, hourPx)) < STEP / 2) return plan;
  const wanted = snapToQuarter(plan.start + minutesOf(dy, hourPx));
  let start = wanted;
  if (wanted < plan.start) {
    const dayStart = plan.start >= MINUTES_PER_DAY ? MINUTES_PER_DAY : 0;
    const earliest = Math.max(dayStart, ceilToQuarter(end - MAX_DURATION), win ? Math.min(win.start, plan.start) : dayStart);
    start = Math.min(Math.max(wanted, earliest), plan.start);
  } else {
    const shortest = Math.max(plan.start, floorToQuarter(end - MIN_DURATION));
    const latest = win ? Math.min(shortest, Math.max(win.end - STEP, plan.start)) : shortest;
    start = Math.min(wanted, latest);
  }
  return { start, duration: end - start };
}

/**
 * What dragging `plan` by `dy` pixels does: a move changes the start (and the day, by `dateShift`), a resize from the
 * bottom the duration only, a resize from the top the start and the duration with the end fixed. `win` keeps the result inside the drawn hours (see {@link draggedStart}).
 */
export function dragOutcome(
  kind: DragKind,
  plan: DragPlan,
  dy: number,
  hourPx: number,
  dateShift: number,
  win?: DragWindow,
): DragOutcome {
  if (kind === "resize-start") {
    const edge = draggedTopEdge(plan, dy, hourPx, win);
    return { ...edge, dateShift: 0, changed: edge.start !== plan.start };
  }
  if (kind === "resize") {
    const duration = draggedDuration(plan, dy, hourPx, win);
    return { start: plan.start, duration, dateShift: 0, changed: duration !== plan.duration };
  }
  const start = draggedStart(plan, dy, hourPx, win);
  return { start, duration: plan.duration, dateShift, changed: start !== plan.start || dateShift !== 0 };
}

/** A range of one day column, in minutes from that date's midnight (1440 and more are the next day's first hour, D53). */
export interface SlotRange {
  /** First minute, a multiple of 15. */
  start: Minutes;
  /** Minute after the last one, a multiple of 15, at least 15 after `start`. */
  end: Minutes;
}

/** A range of a given day: what a drag on an empty slot selects (D103). */
export interface SlotSelection extends SlotRange {
  /** The date of the column. */
  date: DateString;
}

/**
 * The range selected by a press at minute `anchor` of a column and a pointer that has since moved `dy` pixels down (up
 * when negative) at `hourPx` pixels per hour (scrolling included): both points snapped to the nearest quarter hour as a
 * drag of an item snaps ({@link snapToQuarter}), the start the lower of the two, never under {@link MIN_DURATION} (the
 * range grows away from the press), never over a day ({@link MAX_DURATION}, cut at the pointer's end) and inside the
 * drawn hours `win`.
 */
export function draggedSlot(anchor: Minutes, dy: number, hourPx: number, win: DragWindow): SlotRange {
  const clamp = (minute: Minutes) => Math.min(Math.max(minute, win.start), win.end);
  const pressed = clamp(anchor);
  const pointer = clamp(anchor + minutesOf(dy, hourPx));
  const down = pointer >= pressed;
  let start = snapToQuarter(Math.min(pressed, pointer));
  let end = snapToQuarter(Math.max(pressed, pointer));
  if (end - start < MIN_DURATION) {
    if (down) end = start + MIN_DURATION;
    else start = end - MIN_DURATION;
  }
  if (end > win.end) [start, end] = [win.end - MIN_DURATION, win.end];
  if (start < win.start) [start, end] = [win.start, win.start + MIN_DURATION];
  if (end - start > MAX_DURATION) {
    if (down) end = start + MAX_DURATION;
    else start = end - MAX_DURATION;
  }
  return { start, end };
}

/** The horizontal extent of one day column on screen. */
export interface ColumnSpan {
  /** Left edge, in client pixels. */
  left: number;
  /** Right edge, in client pixels. */
  right: number;
}

/**
 * The index of the column under a pointer at client `x`: the one that contains it, the first or last for a pointer
 * beyond them, and `fallback` (the column the drag started in) when no column has a width to read.
 */
export function columnIndexAt(columns: readonly ColumnSpan[], x: number, fallback: number): number {
  const first = columns[0];
  const last = columns[columns.length - 1];
  if (!first || !last || columns.every((c) => c.right <= c.left)) return fallback;
  const inside = columns.findIndex((c) => x >= c.left && x < c.right);
  if (inside >= 0) return inside;
  return x < first.left ? 0 : columns.length - 1;
}
