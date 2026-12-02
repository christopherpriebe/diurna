/**
 * How full a task block's box is, as the grid says it (D59): the todos done of
 * the todos linked (`2/5`, leaves, see `BlockLoad`) and the number of tentative
 * rows the current fill plan has for it (`+2`). Pure; the loads come from
 * `state/blockLoads` and the proposals from `state/todos`.
 */
import type { BlockLoad } from "./api";

/** The todo figures of one block occurrence. */
export interface BlockTally {
  /** Done leaves it covers. */
  done: number;
  /** Leaves it covers, done or open. */
  total: number;
  /** Tentative rows the fill plan has for it; nothing is linked yet. */
  proposed: number;
}

/**
 * The figures of an occurrence from its load (`undefined` when there is
 * none) and its number of proposals; `null` when there is nothing to say
 * (nothing linked and nothing proposed).
 */
export function tallyOf(load: Pick<BlockLoad, "linked_open" | "linked_done"> | undefined, proposed: number): BlockTally | null {
  const done = load?.linked_done ?? 0;
  const total = done + (load?.linked_open ?? 0);
  return total === 0 && proposed === 0 ? null : { done, total, proposed };
}

/** The second line's addition: `2/5`, `+2` or `2/5 +2`. */
export function tallyText(tally: BlockTally): string {
  const parts: string[] = [];
  if (tally.total > 0) parts.push(`${tally.done}/${tally.total}`);
  if (tally.proposed > 0) parts.push(`+${tally.proposed}`);
  return parts.join(" ");
}

/** The same in words for the box's accessible name: `2 of 5 todos done, 2 proposed`. */
export function tallyLabel(tally: BlockTally): string {
  const parts: string[] = [];
  if (tally.total > 0) parts.push(`${tally.done} of ${tally.total} ${tally.total === 1 ? "todo" : "todos"} done`);
  if (tally.proposed > 0) parts.push(`${tally.proposed} proposed`);
  return parts.join(", ");
}

/** The todos done and linked in `loads`, summed (for the week's "Todos in blocks 4 / 9"). */
export function tallyTotals(loads: readonly Pick<BlockLoad, "linked_open" | "linked_done">[]): { done: number; linked: number } {
  const done = loads.reduce((sum, l) => sum + l.linked_done, 0);
  return { done, linked: done + loads.reduce((sum, l) => sum + l.linked_open, 0) };
}
