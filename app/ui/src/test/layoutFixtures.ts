import type { Occurrence } from "../lib/api";
import { makeOccurrence } from "./fixtures";

/** Monday of the week the layout tests draw. */
export const MON = "2026-10-12";
export const TUE = "2026-10-13";
export const WED = "2026-10-14";

/** An occurrence with a planned span in minutes and an optional actual. */
export function occ(
  id: string,
  date: string,
  planned: [number, number],
  actual?: [number, number],
  title = id,
): Occurrence {
  return makeOccurrence(id, date, planned, {
    title,
    actual: actual ? { start: actual[0], end: actual[1] } : null,
  });
}
