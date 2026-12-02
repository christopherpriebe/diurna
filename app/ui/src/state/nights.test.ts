import { describe, expect, it } from "vitest";
import type { Occurrence, Proposal } from "../lib/api";
import type { RunningTimer } from "../lib/running";
import { makeOccurrence } from "../test/fixtures";
import { standingNight } from "../test/nights";
import { createNights } from "./nights";

const SLEEP = "core-sleep/night";
const OTHER = "other-plugin/rest";
const night = (id: string, date: string, extra: Partial<Occurrence> = {}) =>
  makeOccurrence(id, date, [1380, 1860], { type_id: SLEEP, title: "Sleep", ...extra });

const tonight = { date: "2026-10-13", plannedStart: 1380, typeId: SLEEP, hasActual: false };

interface Setup {
  proposals?: Proposal[];
  hour?: number;
  running?: RunningTimer | null;
}

function setup(stored: Occurrence[], { proposals = [standingNight("2026-10-12")], hour = 2, running = null }: Setup = {}) {
  return createNights({
    today: () => "2026-10-13",
    now: () => new Date(2026, 9, 13, hour, 0),
    occurrences: () => stored,
    proposals: () => proposals,
    running: () => running,
    isBackground: (t) => t === SLEEP || t === OTHER,
  });
}

describe("createNights", () => {
  it("sends an early-morning start on tonight's night to last night's open stored night", () => {
    const nights = setup([night("n12", "2026-10-12")], { proposals: [] });
    expect(nights.previous(tonight, 120)).toMatchObject({ kind: "stored", itemId: "n12", date: "2026-10-12" });
  });

  it("falls back to last night's standing proposal", () => {
    expect(setup([]).previous(tonight, 120)).toMatchObject({ kind: "proposal", date: "2026-10-12" });
  });

  it("does not, once last night has an actual", () => {
    const logged = night("n12", "2026-10-12", { actual: { start: 1400, end: 1860 } });
    expect(setup([logged]).previous(tonight, 120)).toBeNull();
  });

  it("does not, while last night's timer runs", () => {
    const running = { itemId: "n12", date: "2026-10-12", sinceMs: 0 };
    expect(setup([night("n12", "2026-10-12")], { running }).previous(tonight, null)).toBeNull();
  });

  it("does not when the shown night has an actual of its own: that edit is about this night", () => {
    expect(setup([night("n12", "2026-10-12")]).previous({ ...tonight, hasActual: true }, 120)).toBeNull();
  });

  it("does not when the default start is already past: an early time typed in the afternoon is today's", () => {
    expect(setup([], { hour: 14 }).previous(tonight, 690)).toBeNull();
  });

  it("does not for an evening start, another type, or a night that is not tonight's", () => {
    const nights = setup([]);
    expect(nights.previous(tonight, 1400)).toBeNull();
    expect(nights.previous({ ...tonight, typeId: "core/event" }, 120)).toBeNull();
    expect(nights.previous({ ...tonight, date: "2026-10-14" }, 120)).toBeNull();
  });

  it("finds no night when last night has neither a stored item nor a proposal", () => {
    expect(setup([], { proposals: [] }).previous(tonight, 120)).toBeNull();
  });

  it("reads the clock for a timer (typed is null)", () => {
    expect(setup([]).previous(tonight, null)).not.toBeNull();
    expect(setup([], { hour: 14 }).previous(tonight, null)).toBeNull();
  });

  it("only takes a previous night of the same type", () => {
    const rest = night("r12", "2026-10-12", { type_id: OTHER });
    expect(setup([rest], { proposals: [] }).previous(tonight, 120)).toBeNull();
    const standingRest = { ...standingNight("2026-10-12"), type_id: OTHER };
    expect(setup([], { proposals: [standingRest] }).previous(tonight, 120)).toBeNull();
    // With the right type beside it, that one is taken.
    expect(setup([rest, night("n12", "2026-10-12")], { proposals: [] }).previous(tonight, 120)).toMatchObject({ itemId: "n12" });
  });
});

describe("createNights timing", () => {
  const running = { itemId: "n12", date: "2026-10-12", sinceMs: new Date(2026, 9, 12, 23, 30).getTime() };

  it("finds last night's timer when Start now would be pressed on tonight's night", () => {
    expect(setup([night("n12", "2026-10-12")], { running }).timing(tonight)).toEqual(running);
  });

  it("finds none for another type's timer, a night with an actual, or in the afternoon", () => {
    const rest = night("n12", "2026-10-12", { type_id: OTHER });
    expect(setup([rest], { running }).timing(tonight)).toBeNull();
    expect(setup([night("n12", "2026-10-12")], { running }).timing({ ...tonight, hasActual: true })).toBeNull();
    expect(setup([night("n12", "2026-10-12")], { running, hour: 14 }).timing(tonight)).toBeNull();
    expect(setup([night("n12", "2026-10-12")]).timing(tonight)).toBeNull();
  });
});

describe("createNights afterNow", () => {
  it("says that a logged early start on tonight's night is after now while last night is open", () => {
    expect(setup([]).afterNow(tonight, 1560)).toBe("This is 2am Wed, after now. Clear it to log it on last night.");
  });

  it("is silent when last night is logged, the start is not after now, or it is not early", () => {
    const logged = night("n12", "2026-10-12", { actual: { start: 1400, end: 1860 } });
    expect(setup([logged]).afterNow(tonight, 1560)).toBeNull();
    expect(setup([], { hour: 3 }).afterNow(tonight, 150)).toBeNull();
    expect(setup([]).afterNow(tonight, 1400)).toBeNull();
  });
});

describe("createNights note", () => {
  it("says which night a start would be logged on", () => {
    expect(setup([]).note(tonight, 120)).toBe("Logs to the night of Mon 12");
  });

  it("says when last night is logged that an early start would be after now", () => {
    const logged = night("n12", "2026-10-12", { actual: { start: 1400, end: 1860 } });
    expect(setup([logged], { proposals: [] }).note(tonight, 120)).toBe("Last night is logged; this would be 2am Wed");
  });

  it("says that last night is being timed when its timer runs", () => {
    const running = { itemId: "n12", date: "2026-10-12", sinceMs: new Date(2026, 9, 12, 23, 30).getTime() };
    expect(setup([night("n12", "2026-10-12")], { proposals: [], running }).note(tonight, 120)).toBe(
      "Last night is being timed; this would be 2am Wed",
    );
  });

  it("is silent when the start the form would log is not after now", () => {
    const logged = night("n12", "2026-10-12", { actual: { start: 1400, end: 1860 } });
    expect(setup([logged], { proposals: [], hour: 14 }).note(tonight, 690)).toBeNull();
  });

  it("is silent for an evening start, a night with an actual, or when there is no last night", () => {
    const nights = setup([]);
    expect(nights.note(tonight, 1400)).toBeNull();
    expect(nights.note({ ...tonight, hasActual: true }, 120)).toBeNull();
    expect(setup([], { proposals: [] }).note(tonight, 120)).toBeNull();
  });
});
