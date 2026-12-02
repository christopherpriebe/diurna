/**
 * Where an item's occupied time cuts into sleep: pure interval geometry for
 * the red hatch of the week grid (design: "minutes that cut into sleep get a
 * red hatch exactly over the conflicting span"). The sleep plugin's rule has
 * the last word on warnings; this only says which minutes to paint.
 */
import type { Span } from "./api";
import { daysBetween, type DateString, MINUTES_PER_DAY } from "./dates";

/** Minutes two spans share; 0 when they only touch or are apart. */
export function overlapMinutes(a: Span, b: Span): number {
  return Math.max(0, Math.min(a.end, b.end) - Math.max(a.start, b.start));
}

/** Sort `spans` and merge those that overlap or touch, so no minute is counted twice. Empty spans are dropped. */
export function mergeSpans(spans: readonly Span[]): Span[] {
  const sorted = spans.filter((s) => s.end > s.start).sort((a, b) => a.start - b.start || a.end - b.end);
  const out: Span[] = [];
  for (const s of sorted) {
    const last = out[out.length - 1];
    if (last && s.start <= last.end) last.end = Math.max(last.end, s.end);
    else out.push({ start: s.start, end: s.end });
  }
  return out;
}

/**
 * The parts of `occupied` (plan plus overhead) that lie inside any of
 * `nights`, ascending and merged. All spans are in one frame: the caller
 * shifts each night into the occupied span's frame (see {@link inFrame}).
 */
export function conflictSpans(occupied: Span, nights: readonly Span[]): Span[] {
  const hits: Span[] = [];
  for (const night of nights) {
    const start = Math.max(occupied.start, night.start);
    const end = Math.min(occupied.end, night.end);
    if (end > start) hits.push({ start, end });
  }
  return mergeSpans(hits);
}

/** Total minutes of a list of (merged) spans. */
export function totalMinutes(spans: readonly Span[]): number {
  return spans.reduce((sum, s) => sum + (s.end - s.start), 0);
}

/** A span of the date `from` expressed in the minutes of the date `into`. */
export function inFrame(span: Span, from: DateString, into: DateString): Span {
  const shift = daysBetween(into, from) * MINUTES_PER_DAY;
  return { start: span.start + shift, end: span.end + shift };
}

/** Whether a logged `actual` lies apart from the `planned` span: not empty, and neither overlapping nor touching it (a minute of gap is apart). */
export function actualApart(planned: Span, actual: Span | null | undefined): actual is Span {
  return !!actual && actual.end > actual.start && !(actual.start <= planned.end && planned.start <= actual.end);
}

/** The smallest span containing all non-empty `spans`. */
function hullOf(first: Span, spans: readonly Span[]): Span {
  return spans
    .filter((s) => s.end > s.start)
    .reduce((acc, s) => ({ start: Math.min(acc.start, s.start), end: Math.max(acc.end, s.end) }), first);
}

/**
 * The time an occurrence occupies once its logged `actual` counts, as the
 * host computes it (`occupied_with_actual`): the hull of the plan and the
 * attachments, joined by an actual that overlaps or touches the plan; for an
 * actual apart from the plan, the hull of the actual and the attachments
 * (which the caller has moved with it, see `followAttachments`).
 */
export function occupiedWithActual(planned: Span, attachments: readonly Span[], actual: Span | null | undefined): Span {
  if (!actual || actual.end <= actual.start) return hullOf(planned, attachments);
  if (actualApart(planned, actual)) return hullOf(actual, attachments);
  return hullOf(hullOf(planned, attachments), [actual]);
}

/** The span a night really blocks: what was logged, else the plan. */
export function sleepSpan(night: { planned: Span; actual?: Span | null }): Span {
  return night.actual ?? night.planned;
}
