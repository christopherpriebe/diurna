/**
 * Overhead and conflicts in a day column: the attachments an extension put
 * before and after an item, and the parts of the item's occupied time that lie
 * in sleep. Both come from the occupancy the plugins computed (never from
 * field values) and are shifted into the column's coordinates like the plan.
 */
import type { Attachment, ItemOccupancy, Occurrence, Span } from "../api";
import { actualApart, conflictSpans, inFrame, occupiedWithActual, sleepSpan, totalMinutes } from "../conflict";
import { type Box, clipSpan, shiftSpan } from "./clip";
import type { GridWindow } from "./window";

/** The shortest stretch of hatch that carries its label (the design's 11px). */
export const OVERHEAD_LABEL_PX = 11;

/** One attachment drawn as a hatched box. */
export interface PlacedAttachment {
  attachment: Attachment;
  box: Box;
  /** Where the label goes: the part of the box the item's own box (plan and actual) does not cover, in pixels from the grid's top; `null` when that is shorter than {@link OVERHEAD_LABEL_PX}. */
  label: { top: number; height: number } | null;
}

/** The vertical extent (pixels) the item's plan and actual boxes cover together. */
export interface Covered {
  top: number;
  bottom: number;
}

/** The red hatch over the minutes of an item that cut into sleep. */
export interface PlacedConflicts {
  /** One box per conflicting stretch inside the column. */
  boxes: Box[];
  /** Minutes in conflict over the whole item (also the part outside the window). */
  minutes: number;
}

/** No conflicts. */
export const NO_CONFLICTS: PlacedConflicts = { boxes: [], minutes: 0 };

/**
 * The larger stretch of `box` outside `covered` (above or below it), as a label
 * area, or `null` when neither is tall enough. An actual that overruns the plan
 * covers the overhead after it, so the label moves to what is left in view.
 */
export function labelArea(box: Box, covered: Covered | null): PlacedAttachment["label"] {
  const bottom = box.top + box.height;
  const parts = covered
    ? [
        { top: box.top, bottom: Math.min(bottom, covered.top) },
        { top: Math.max(box.top, covered.bottom), bottom },
      ]
    : [{ top: box.top, bottom }];
  const best = parts.reduce((a, b) => (b.bottom - b.top > a.bottom - a.top ? b : a));
  const height = best.bottom - best.top;
  return height >= OVERHEAD_LABEL_PX ? { top: best.top, height } : null;
}

/** The attachments of `entry` that land inside the window, shifted by `shift` days; `covered` is what the item's own boxes hide. */
export function placeAttachments(
  entry: ItemOccupancy | undefined,
  shift: number,
  win: GridWindow,
  covered: Covered | null = null,
): PlacedAttachment[] {
  if (!entry) return [];
  const out: PlacedAttachment[] = [];
  for (const attachment of entry.attachments) {
    const box = clipSpan(shiftSpan(attachment.span, shift), win);
    if (box && box.height > 0) out.push({ attachment, box, label: labelArea(box, covered) });
  }
  return out;
}

/** The attachment shifted by `by` minutes. */
function moved(a: Attachment, by: number): Attachment {
  return by === 0 ? a : { ...a, span: { start: a.span.start + by, end: a.span.end + by } };
}

/**
 * `attachments`, placed against the plan `old`, moved to follow `to` (a new
 * plan, or the actual of an occurrence done apart from its plan): those
 * ending at or before the old start follow the start, those starting at or
 * after the old end follow the end, the others (overlapping the old plan) are
 * dropped, as the backend does (D24).
 */
export function followAttachments(old: Span, to: Span, attachments: readonly Attachment[]): Attachment[] {
  const byStart = to.start - old.start;
  const byEnd = to.end - old.end;
  return attachments.flatMap((a) => {
    if (a.span.end <= old.start) return [moved(a, byStart)];
    if (a.span.start >= old.end) return [moved(a, byEnd)];
    return []; // overlaps the old plan: there is no telling where it belongs now (the backend drops it too)
  });
}

/**
 * The attachments of `entry` placed against its own plan. When the entry was
 * computed with an actual apart from the plan, its attachments sit around that
 * actual (the host moved them, D61); they are moved back first, so a later move
 * to a new plan or a new actual starts from where they were put and is not
 * applied on top of the first.
 */
function attachmentsAtPlan(entry: ItemOccupancy): readonly Attachment[] {
  const { planned, actual } = entry;
  return actualApart(planned, actual) ? followAttachments(actual, planned, entry.attachments) : entry.attachments;
}

/**
 * The entry adjusted to the item's current plan, for an item that was moved or
 * resized since the plugins computed it, until the next update brings the real
 * answer. This is what the backend does for stale attachments (D24): those
 * ending at or before the old start follow the start delta, those starting at
 * or after the old end follow the end delta, the others (overlapping the old
 * plan) are dropped; `occupied` is the hull of the new plan and the adjusted
 * attachments. An entry whose actual replaced the plan has its attachments
 * around that actual; they are moved back to its plan first. An item whose plan is the one the entry was computed for is
 * returned as it is, whatever its attachments look like.
 */
export function followPlan(entry: ItemOccupancy, planned: Span): ItemOccupancy {
  const old = entry.planned;
  if (old.start === planned.start && old.end === planned.end) return entry;
  const attachments = followAttachments(old, planned, attachmentsAtPlan(entry));
  return {
    ...entry,
    planned,
    // Worked out for the plan alone: it does not count an actual (occupiedSpan adds it).
    actual: null,
    occupied: {
      start: Math.min(planned.start, ...attachments.map((a) => a.span.start)),
      end: Math.max(planned.end, ...attachments.map((a) => a.span.end)),
    },
    attachments,
  };
}

/**
 * The time an occurrence occupies, in its own date's minutes: the plugins'
 * answer, else just the plan, with what was logged counted (see
 * {@link occupiedWithActual}). An entry the host computed with this very
 * actual is trusted as it is; otherwise (the actual was just logged, changed
 * or cleared, or the plan moved) it is worked out here from the entry's
 * attachments, so the grid agrees before the next update arrives.
 */
export function occupiedSpan(occurrence: Occurrence, entry: ItemOccupancy | undefined): Span {
  const { planned, actual } = occurrence;
  if (entry && sameSpan(entry.actual, actual)) return entry.occupied;
  const attached = entry ? attachmentsAtPlan(entry) : [];
  const placed = actualApart(planned, actual) ? followAttachments(planned, actual, attached) : attached;
  return occupiedWithActual(planned, placed.map((a) => a.span), actual);
}

function sameSpan(a: Span | null, b: Span | null): boolean {
  return a === b || (a !== null && b !== null && a.start === b.start && a.end === b.end);
}

/**
 * The conflicts of `occurrence` with the sleep of `nights` (the logged span of
 * a night that has one, else its plan)
 * (background-layer occurrences), as boxes in the column `shift` days away
 * from the occurrence's date.
 */
export function placeConflicts(
  occurrence: Occurrence,
  entry: ItemOccupancy | undefined,
  nights: readonly Occurrence[],
  shift: number,
  win: GridWindow,
): PlacedConflicts {
  const occupied = occupiedSpan(occurrence, entry);
  const spans = conflictSpans(
    occupied,
    nights.map((n) => inFrame(sleepSpan(n), n.date, occurrence.date)),
  );
  if (spans.length === 0) return NO_CONFLICTS;
  const boxes = spans
    .map((s) => clipSpan(shiftSpan(s, shift), win))
    .filter((b): b is Box => b !== null && b.height > 0);
  return { boxes, minutes: totalMinutes(spans) };
}
