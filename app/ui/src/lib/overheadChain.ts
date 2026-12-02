/**
 * Pure helpers of the "Overhead" section of the detail panel: how the
 * attachments of other plugins fall around the plan, the line that says what
 * is occupied, and whether two step lists differ.
 */
import type { Attachment, ItemOccupancy, Segment } from "./api";
import type { DateString } from "./dates";
import { formatTimeRange } from "./time";
import { formatDuration } from "./timeInput";

/** The attachments of plugins other than the chain's owner, in time order, by where they start against the plan. */
export interface OtherAttachments {
  /** Start before the planned span. */
  before: Attachment[];
  /** Start inside the planned span. */
  during: Attachment[];
  /** Start at or after the planned span's end. */
  after: Attachment[];
}

/**
 * Splits the attachments of every plugin but `owner` into those that start
 * before the plan, inside it and after it, each ordered by start then end.
 * All three are empty while the plugins have not computed `occupancy`.
 */
export function otherAttachments(occupancy: ItemOccupancy | undefined, owner: string): OtherAttachments {
  const others = (occupancy?.attachments ?? [])
    .filter((a) => a.plugin !== owner)
    .sort((a, b) => a.span.start - b.span.start || a.span.end - b.span.end);
  const plan = occupancy?.planned;
  if (!plan) return { before: [], during: [], after: [] };
  return {
    before: others.filter((a) => a.span.start < plan.start),
    during: others.filter((a) => a.span.start >= plan.start && a.span.start < plan.end),
    after: others.filter((a) => a.span.start >= plan.end),
  };
}

/**
 * The occupied line: `Occupied 7:20–8:30am, 1h 10m. Clear of sleep.`
 * `cut` is the minutes the span cuts into sleep (0 if clear); `null` or
 * `undefined` leaves the sleep sentence out because the nights are not known.
 */
export function occupiedText(occupied: { start: number; end: number }, cut: number | null | undefined, date?: DateString): string {
  const base = `Occupied ${formatTimeRange(occupied.start, occupied.end, date)}, ${formatDuration(occupied.end - occupied.start)}.`;
  if (cut === null || cut === undefined) return base;
  return cut > 0 ? `${base} Cuts into sleep by ${formatDuration(cut)}.` : `${base} Clear of sleep.`;
}

/** Whether two step lists differ (same steps in the same order are equal). */
export const stepsDiffer = (a: readonly Segment[], b: readonly Segment[]): boolean => JSON.stringify(a) !== JSON.stringify(b);
