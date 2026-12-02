/**
 * Pure rules of the calendar view: which days a mode shows around a selected
 * date, how prev / next step, the titles and the range to load.
 *
 * Modes follow the prototype: the *selected date* is the anchor. Day shows it,
 * week shows its Monday-to-Sunday week, month shows its month as whole weeks.
 */
import {
  type DateString,
  addDays,
  addMonths,
  daysInMonth,
  formatDayTitle,
  formatMonthTitle,
  formatWeekRange,
  monthStart,
  weekDays,
  weekStart,
  weekdayIndex,
} from "./dates";

/** How much of the calendar is shown. */
export type ViewMode = "day" | "week" | "month";

/** All modes, in the order of the view switch. */
export const VIEW_MODES: readonly ViewMode[] = ["day", "week", "month"];

/** Direction of a prev / next step: back (`-1`) or forward (`1`). */
export type Step = -1 | 1;

/** The weeks of a month view. */
export interface MonthGridRange {
  /** The Monday the grid starts on. */
  start: DateString;
  /** Number of week rows, 4 to 6. */
  rows: number;
  /** Every date of the grid, `rows * 7` of them, Monday first. */
  days: DateString[];
}

/** The Monday-start weeks that cover the month containing `date`. */
export function monthGrid(date: DateString): MonthGridRange {
  const first = monthStart(date);
  const start = weekStart(first);
  const rows = Math.ceil((weekdayIndex(first) + daysInMonth(first)) / 7);
  return { start, rows, days: Array.from({ length: rows * 7 }, (_, i) => addDays(start, i)) };
}

/**
 * The dates a mode shows for the selected date `sel`: one for day, seven for
 * week, the whole grid (including the neighbouring months' days) for month.
 */
export function visibleDays(mode: ViewMode, sel: DateString): DateString[] {
  if (mode === "day") return [sel];
  if (mode === "week") return weekDays(weekStart(sel));
  return monthGrid(sel).days;
}

/**
 * The selected date after stepping one day, week or month. A month step keeps
 * the day of month, clamped to the target month's length.
 */
export function stepDate(mode: ViewMode, sel: DateString, direction: Step): DateString {
  if (mode === "month") return addMonths(sel, direction);
  return addDays(sel, direction * (mode === "day" ? 1 : 7));
}

/** The toolbar title of the visible range: `Tue, Oct 13, 2026`, `Oct 12 – 18, 2026` or `October 2026`. */
export function rangeTitle(mode: ViewMode, sel: DateString): string {
  if (mode === "day") return formatDayTitle(sel);
  if (mode === "week") return formatWeekRange(sel);
  return formatMonthTitle(sel);
}

/** Inclusive date range to request from the backend. */
export interface QueryRange {
  /** First date. */
  from: DateString;
  /** Last date, on or after `from`. */
  to: DateString;
}

/**
 * The range to load for a mode. Day and week add one day after the last
 * visible one: it supplies the early-morning items (before 1:00) that the last
 * column shows at its bottom. Month loads exactly its grid. The store itself
 * adds the lookback day before `from`.
 */
export function queryRange(mode: ViewMode, sel: DateString): QueryRange {
  const days = visibleDays(mode, sel);
  const first = days[0] ?? sel;
  const last = days[days.length - 1] ?? sel;
  return { from: first, to: mode === "month" ? last : addDays(last, 1) };
}

/**
 * The range to read the calendar's occurrences for: {@link queryRange}, except
 * that the day view reads its whole week (as the week view does), so stepping
 * from day to day inside a week needs no read and the sidebar's week stats are
 * covered by it. The window the plugins are told about stays
 * {@link queryRange}: the day (and the day after) (D81).
 */
export function dataRange(mode: ViewMode, sel: DateString): QueryRange {
  return queryRange(mode === "day" ? "week" : mode, sel);
}

/** Whether `loaded` (if any) holds every day of the week starting `week`, a Monday. */
export function coversWeek(loaded: QueryRange | null, week: DateString): boolean {
  return loaded !== null && loaded.from <= week && loaded.to >= addDays(week, 6);
}

/** Whether two query ranges are the same, to avoid reloading when only the selection moved inside one. */
export function sameRange(a: QueryRange, b: QueryRange): boolean {
  return a.from === b.from && a.to === b.to;
}

/**
 * The mode actually shown for the mode the user `chosen`: a narrow window shows
 * the day view in place of the week (the month stays).
 */
export function effectiveMode(chosen: ViewMode, narrow: boolean): ViewMode {
  return narrow && chosen === "week" ? "day" : chosen;
}

/** Capitalised name of a mode, `Day`, `Week` or `Month`. */
export function modeLabel(mode: ViewMode): string {
  return mode.charAt(0).toUpperCase() + mode.slice(1);
}
