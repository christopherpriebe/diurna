/**
 * Standing proposals of background-layer types (the sleep plugin's future
 * nights) drawn like real plans (D22, architecture doc "Proposal modes"): the
 * week grid turns each one into an occurrence-shaped night so it gets a band
 * and counts in the conflict geometry like a stored night does.
 */
import type { Occurrence, Proposal } from "./api";
import { overlapMinutes, inFrame } from "./conflict";

/** Prefix of the ids {@link standingNights} gives to the occurrences it makes (`proposal:<plugin>:<key>`, as in plugin contexts). */
export const PROPOSAL_PREFIX = "proposal:";

/** Whether an item id is a proposal's context id (`proposal:<plugin>:<key>`), not a stored item. */
export function isProposalId(itemId: string): boolean {
  return itemId.startsWith(PROPOSAL_PREFIX);
}

/** Whether an occurrence was made from a standing proposal and is not stored. */
export function isStandingNight(occurrence: Occurrence): boolean {
  return isProposalId(occurrence.item_id);
}

/** The occurrence the grid draws for a proposal: its context id is the item id, so the layout, the occupancy and the selection all key it as they key a stored item. */
export function proposalOccurrence(p: Proposal): Occurrence {
  return {
    item_id: p.context_id,
    date: p.date,
    title: p.title,
    type_id: p.type_id,
    planned: p.planned,
    recurring: false,
    actual: null,
    detached_from: null,
  };
}

/**
 * Every proposal the grid draws as an occurrence beside `stored`: the standing
 * nights ({@link standingNights}), and the ghosts and standing proposals of
 * the other types (the standing ones drawn like a plan, D22).
 */
export function proposalOccurrences(
  proposals: readonly Proposal[],
  isBackground: (typeId: string) => boolean,
  stored: readonly Occurrence[],
): Occurrence[] {
  // A ghost night is not drawn: a band is a plan, and a suggestion for one has no place to be dashed.
  const others = proposals.filter((p) => !isBackground(p.type_id));
  return [...standingNights(proposals, isBackground, stored), ...others.map(proposalOccurrence)];
}

/**
 * The standing proposals of background-layer types as occurrences, ready to be
 * laid out beside `stored`. A proposal is left out when a stored night of a
 * background type already covers it: their planned spans overlap in the
 * proposal's frame (D26: a real night covers a date when it overlaps that
 * date's would-be night), so a night that was logged or moved is not drawn twice.
 */
export function standingNights(
  proposals: readonly Proposal[],
  isBackground: (typeId: string) => boolean,
  stored: readonly Occurrence[],
): Occurrence[] {
  const real = stored.filter((o) => isBackground(o.type_id));
  return proposals
    .filter((p) => p.mode === "standing" && isBackground(p.type_id))
    .filter((p) => !real.some((o) => overlapMinutes(inFrame(o.planned, o.date, p.date), p.planned) > 0))
    .map(proposalOccurrence);
}
