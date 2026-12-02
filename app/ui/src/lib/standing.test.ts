import { describe, expect, it } from "vitest";
import type { Proposal } from "./api";
import { isProposalId, proposalOccurrence, proposalOccurrences } from "./standing";
import { makeOccurrence } from "../test/fixtures";

const SLEEP = "core-sleep/night";
const isBackground = (t: string) => t === SLEEP;

const proposal = (key: string, extra: Partial<Proposal> = {}): Proposal => ({
  plugin: "p",
  key,
  context_id: `proposal:p:${key}`,
  type_id: "p/run",
  title: key,
  date: "2026-10-17",
  planned: { start: 540, end: 600 },
  plan: [],
  reason: "",
  mode: "ghost",
  stale: false,
  ...extra,
});

describe("proposalOccurrences", () => {
  it("turns ghosts and standing proposals of other types into occurrences under their context ids", () => {
    const list = proposalOccurrences([proposal("a"), proposal("b", { mode: "standing" })], isBackground, []);
    expect(list.map((o) => o.item_id)).toEqual(["proposal:p:a", "proposal:p:b"]);
    expect(list.every((o) => isProposalId(o.item_id))).toBe(true);
    expect(proposalOccurrence(proposal("a"))).toMatchObject({ title: "a", planned: { start: 540, end: 600 }, actual: null });
  });

  it("keeps standing nights unless a stored night covers them, and never draws a ghost night", () => {
    const night = proposal("n", { type_id: SLEEP, mode: "standing", planned: { start: 1410, end: 1860 } });
    const covered = makeOccurrence("real", "2026-10-17", [1420, 1850], { type_id: SLEEP });
    expect(proposalOccurrences([night], isBackground, []).map((o) => o.item_id)).toEqual(["proposal:p:n"]);
    expect(proposalOccurrences([night], isBackground, [covered])).toEqual([]);
    expect(proposalOccurrences([{ ...night, mode: "ghost" }], isBackground, [])).toEqual([]);
  });
});
