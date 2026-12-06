/**
 * What dragging an item chip across the month view's cells does (D123): the cell under the pointer is the day the
 * item moves to, at the same time. Pure; `state/monthDrag` reads the pointer and the DOM, and the drop is the week
 * grid's (D101, D102).
 *
 * @module
 */
import { type DateString, daysBetween } from "./dates";
import type { DragOutcome, DragPlan } from "./itemDrag";

/** A month cell and its box on the screen, in client pixels. */
export interface CellRect {
  /** The cell's date. */
  date: DateString;
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/**
 * The date of the cell the point (`x`, `y`) is in, or `null` outside every cell. A border shared by two cells belongs
 * to the one on its right or below it, so a point is never in two cells.
 */
export function cellDateAt(cells: readonly CellRect[], x: number, y: number): DateString | null {
  const hit = cells.find((c) => x >= c.left && x < c.right && y >= c.top && y < c.bottom);
  return hit?.date ?? null;
}

/**
 * What dropping an item that was in the cell `fromCell` on the cell `toCell` does: the days between them, with the
 * start and length untouched (also an item filed under the evening before, whose start is 1440 or later). Nothing
 * changes on the same cell or outside the cells (`toCell` is `null`).
 */
export function monthDropOutcome(plan: DragPlan, fromCell: DateString, toCell: DateString | null): DragOutcome {
  const dateShift = toCell === null ? 0 : daysBetween(fromCell, toCell);
  return { start: plan.start, duration: plan.duration, dateShift, changed: dateShift !== 0 };
}
