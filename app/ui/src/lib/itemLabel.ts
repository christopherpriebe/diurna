import type { Occurrence } from "./api";
import { type BlockTally, tallyLabel } from "./blockTally";
import { weekdayShort } from "./dates";
import { formatTimeRange } from "./time";

/**
 * Accessible name of an occurrence's box, e.g. `Deep work, Tue 9–11am, planned`
 * or `Deep work, Tue 9–11am, planned, actual 9:05–11:20am`. A tail drawn in a
 * later column than the item's own day ends in `, continued`. A running item
 * (`elapsed` given, e.g. `1h 15m`) ends in `, live 1h 15m`. A block with todos
 * (`tally`) says so after the times: `, 2 of 5 todos done, 2 proposed`.
 */
export function itemLabel(
  occurrence: Occurrence,
  carried = false,
  elapsed: string | null = null,
  tally: BlockTally | null = null,
): string {
  const { title, date, planned, actual } = occurrence;
  const parts = [
    title,
    `${weekdayShort(date)} ${formatTimeRange(planned.start, planned.end, date)}`,
    "planned",
  ];
  if (actual) parts.push(`actual ${formatTimeRange(actual.start, actual.end, date)}`);
  if (tally) parts.push(tallyLabel(tally));
  if (carried) parts.push("continued");
  if (elapsed) parts.push(`live ${elapsed}`);
  return parts.join(", ");
}
