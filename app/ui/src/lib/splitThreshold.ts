/**
 * The "Split todos longer than" rule, the same as `diurna_core::tasks`: a todo
 * is too long when its estimate is greater than the threshold; the threshold
 * is 90 minutes until chosen, can be 15 to 480 minutes, and can be off
 * (`null`, which nothing exceeds).
 *
 * @module
 */
import { parseDurationFor } from "./fieldInput";
import { formatDuration } from "./timeInput";

/** The threshold until one is chosen, in minutes: one focus session, and the length of a default block. */
export const DEFAULT_SPLIT_THRESHOLD_MIN = 90;

/** The smallest threshold, in minutes. */
export const MIN_SPLIT_THRESHOLD_MIN = 15;

/** The largest threshold, in minutes (8 hours). */
export const MAX_SPLIT_THRESHOLD_MIN = 480;

/** Whether an estimate of `estimateMin` minutes is over `thresholdMin` (never when the threshold is off). */
export function tooLong(estimateMin: number, thresholdMin: number | null): boolean {
  return thresholdMin !== null && estimateMin > thresholdMin;
}

/**
 * Minutes for a typed threshold (`90`, `90m`, `1h 30m`, `1:30`), or an error
 * message when it is not a whole number of minutes in the allowed range.
 */
export function parseSplitThreshold(text: string): { minutes: number } | { error: string } {
  const seconds = parseDurationFor(text, { unit: null, precision: "minutes" });
  if (seconds === null || seconds % 60 !== 0) return { error: "Write it as 90m, 1h 30m or a number of minutes." };
  const minutes = seconds / 60;
  if (minutes < MIN_SPLIT_THRESHOLD_MIN || minutes > MAX_SPLIT_THRESHOLD_MIN) {
    return { error: `The threshold must be between ${formatDuration(MIN_SPLIT_THRESHOLD_MIN)} and ${formatDuration(MAX_SPLIT_THRESHOLD_MIN)}.` };
  }
  return { minutes };
}
