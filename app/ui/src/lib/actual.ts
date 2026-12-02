/**
 * Pure rules for the actual of an occurrence in the detail panel: how typed
 * times become a span (the prototype's `as`/`ae` handler), and the numbers and
 * sentences that compare the actual with the plan (`renderPanelStats` and the
 * plan/actual grid of design screen 2b).
 *
 * All spans are in minutes from midnight of the occurrence's date, like the
 * stored plan, so they can be compared directly.
 */
import type { Span } from "./api";
import { type DateString, MINUTES_PER_DAY, type Minutes } from "./dates";
import { formatTime, formatTimeRange } from "./time";
import { formatDuration } from "./timeInput";

/** A start or length that differs from the plan by less than this many minutes counts as on time (prototype: 3). */
export const ON_TIME_MINUTES = 3;

/**
 * The actual start for a typed clock time: of the same time yesterday, today
 * and tomorrow, the one closest to the planned start. A plan at 0:30 and a
 * typed 23:50 therefore means the evening before. On a tie the earlier wins.
 */
export function snapActualStart(typed: Minutes, plannedStart: Minutes): Minutes {
  const candidates = [typed - MINUTES_PER_DAY, typed, typed + MINUTES_PER_DAY];
  return candidates.reduce((best, c) =>
    Math.abs(c - plannedStart) < Math.abs(best - plannedStart) ? c : best,
  );
}

/**
 * The actual end for a typed clock time: moved forward by whole days until it
 * is after `start`, then back until it is at most one day later.
 */
export function wrapActualEnd(typed: Minutes, start: Minutes): Minutes {
  let end = typed;
  while (end <= start) end += MINUTES_PER_DAY;
  while (end - start > MINUTES_PER_DAY) end -= MINUTES_PER_DAY;
  return end;
}

/** The span that typed start and end times (minutes from midnight, 0 to 1439) stand for. */
export function resolveActual(startTyped: Minutes, endTyped: Minutes, plannedStart: Minutes): Span {
  const start = snapActualStart(startTyped, plannedStart);
  return { start, end: wrapActualEnd(endTyped, start) };
}

/** Length of a span in minutes. */
export function spanLength(span: Span): Minutes {
  return span.end - span.start;
}

/**
 * A difference as written in the grid: `+10m`, `−5m` (a real minus sign, as
 * the prototype), `+1h 5m`, or `0m` for none. Fractions are rounded.
 */
export function formatDelta(minutes: Minutes): string {
  const rounded = Math.round(minutes);
  if (rounded === 0) return "0m";
  return `${rounded > 0 ? "+" : "−"}${formatDuration(Math.abs(rounded))}`;
}

/**
 * One row of the plan/actual grid. Core time is one row (`Time`); plugin
 * fields add rows of the same shape in M2.
 */
export interface GridRow {
  /** What the row is about, such as `Time`. */
  label: string;
  /** The planned value, written out. */
  plan: string;
  /** The actual value, or `null` when nothing is logged. */
  actual: string | null;
  /** The difference to the plan (`+10m`), or `null` if there is none to show. */
  diff: string | null;
  /** What `diff` measures, for assistive technology (`from the planned start`); `null` with no `diff`. */
  diffNote: string | null;
}

/**
 * The rows of the core plan/actual grid, as in design screen 2b: one `Time`
 * row with the planned range, the actual range (a running one ends at `now`)
 * and the start's difference to the plan. How long it ran is left to the
 * summary lines ({@link statLines}).
 */
export function gridRows(plan: Span, actual: Span | null, running: boolean, date?: DateString): GridRow[] {
  const planned = formatTimeRange(plan.start, plan.end, date);
  if (!actual) return [{ label: "Time", plan: planned, actual: null, diff: null, diffNote: null }];
  return [
    {
      label: "Time",
      plan: planned,
      actual: running
        ? `${formatTime(actual.start, date)}–now`
        : formatTimeRange(actual.start, actual.end, date),
      diff: formatDelta(actual.start - plan.start),
      diffNote: "from the planned start",
    },
  ];
}

/**
 * The lines under the panel's fields (prototype `renderPanelStats`, without
 * the overhead and sleep parts). `Planned 1h 30m`; with an actual
 * `Actual 1h 40m. Started 10m late, ran 10m long.` (differences under
 * {@link ON_TIME_MINUTES} read `Started on time` and `ran as planned`); for a
 * running timer `Actual so far 25m`.
 */
export function statLines(plan: Span, actual: Span | null, running: boolean): string[] {
  const planLength = spanLength(plan);
  const lines = [
    `Planned ${formatDuration(planLength)}${plan.end > MINUTES_PER_DAY ? ", ends the next day" : ""}`,
  ];
  if (!actual) return lines;
  const length = spanLength(actual);
  if (running) return [...lines, `Actual so far ${formatDuration(length)}`];
  const startDiff = Math.round(actual.start - plan.start);
  const lengthDiff = Math.round(length - planLength);
  const started =
    Math.abs(startDiff) < ON_TIME_MINUTES
      ? "Started on time"
      : `Started ${formatDuration(Math.abs(startDiff))} ${startDiff > 0 ? "late" : "early"}`;
  const ran =
    Math.abs(lengthDiff) < ON_TIME_MINUTES
      ? "ran as planned"
      : `ran ${formatDuration(Math.abs(lengthDiff))} ${lengthDiff > 0 ? "long" : "short"}`;
  return [...lines, `Actual ${formatDuration(length)}. ${started}, ${ran}.`];
}
