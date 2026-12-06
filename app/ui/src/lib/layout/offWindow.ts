/**
 * Occurrences that have no box in their own day column because the whole of
 * their plan and actual lies outside the visible window (D17).
 */
import type { Occurrence } from "../api";
import { type DateString, type Minutes, daysBetween } from "../dates";
import { clipSpan, shiftSpan } from "./clip";
import type { GridWindow } from "./window";

/** An occurrence of the column's date that is not drawn there, with the edge it lies beyond. */
export interface HiddenItem {
  /**
   * `occurrenceKey` of the occurrence: unique within the column and equal to
   * the `key` of a drawn item of it, which `layoutWeek` relies on.
   */
  key: string;
  /** The undrawn occurrence, with its spans in its own date's minutes. */
  occurrence: Occurrence;
  /** The occurrence is of an earlier date and runs into this column before the window (last night's spill, D52). */
  carried: boolean;
}

/** Which edge of the window an undrawn occurrence lies beyond. */
export type WindowEdge = "earlier" | "later";

/** The earliest start of the plan and the actual, in the occurrence's own minutes. */
export function firstStart(occ: Occurrence): Minutes {
  return occ.actual ? Math.min(occ.planned.start, occ.actual.start) : occ.planned.start;
}

/**
 * Where an occurrence lies when none of it is inside `win` on its own date:
 * `"earlier"` (before the window start), `"later"` (at or after the window end)
 * or `null` when its plan or actual is drawn. A plan before the window with an
 * actual after it counts as earlier: the item is reached from its earliest part.
 */
export function windowEdge(occ: Occurrence, win: GridWindow): WindowEdge | null {
  const spans = occ.actual ? [occ.planned, occ.actual] : [occ.planned];
  if (spans.some((span) => clipSpan(span, win) !== null)) return null;
  return firstStart(occ) < win.start ? "earlier" : "later";
}

/**
 * Whether a night (a background-layer occurrence, which is drawn as a band
 * and so is never offered by {@link windowEdge}) has part of its plan or actual
 * on the day of the column `date` yet none of it inside `win`: its hours there
 * are before the window start (the spill of last night, or a night filed in
 * the early morning of its own date). The window's first hours are the only
 * ones a column does not draw, so the part is always `earlier`.
 */
export function nightHiddenEarlier(date: DateString, night: Occurrence, win: GridWindow): boolean {
  const shift = daysBetween(date, night.date);
  const spans = (night.actual ? [night.planned, night.actual] : [night.planned]).map((s) => shiftSpan(s, shift));
  if (spans.some((span) => clipSpan(span, win) !== null)) return false;
  return spans.some((span) => span.end > 0 && span.start < win.start);
}

/**
 * Whether a night (a band, never offered by {@link windowEdge}) of the column's
 * own `date` has nothing inside `win` and starts at or after the window end:
 * a day that ends before bedtime (D94, "Day ends at") draws no part of that
 * night in its own column, so it is offered as `later` there. The night's
 * hours on the next date are offered by that column as `earlier` where its
 * window starts after them; a shown column that draws the night takes it off
 * both lists (`layoutWeek`).
 */
export function nightHiddenLater(date: DateString, night: Occurrence, win: GridWindow): boolean {
  if (night.date !== date) return false;
  const spans = night.actual ? [night.planned, night.actual] : [night.planned];
  if (spans.some((span) => clipSpan(span, win) !== null)) return false;
  return spans.some((span) => span.start >= win.end);
}

/**
 * Order hidden items in the column's time: last night's spill first (it began
 * before the column), then by planned start (the time their label shows),
 * then by key.
 */
export function compareHidden(a: HiddenItem, b: HiddenItem): number {
  if (a.carried !== b.carried) return a.carried ? -1 : 1;
  return a.occurrence.planned.start - b.occurrence.planned.start || a.key.localeCompare(b.key);
}
