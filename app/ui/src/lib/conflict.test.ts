import { describe, expect, it } from "vitest";
import { conflictSpans, inFrame, mergeSpans, overlapMinutes, sleepSpan, totalMinutes, actualApart, occupiedWithActual } from "./conflict";

describe("overlapMinutes", () => {
  it("counts shared minutes and treats touching spans as apart", () => {
    expect(overlapMinutes({ start: 0, end: 60 }, { start: 30, end: 90 })).toBe(30);
    expect(overlapMinutes({ start: 0, end: 60 }, { start: 60, end: 90 })).toBe(0);
    expect(overlapMinutes({ start: 0, end: 60 }, { start: 100, end: 120 })).toBe(0);
  });
});

describe("mergeSpans", () => {
  it("sorts, merges overlapping and touching spans and drops empty ones", () => {
    expect(
      mergeSpans([
        { start: 50, end: 80 },
        { start: 0, end: 30 },
        { start: 30, end: 40 },
        { start: 70, end: 90 },
        { start: 200, end: 200 },
      ]),
    ).toEqual([
      { start: 0, end: 40 },
      { start: 50, end: 90 },
    ]);
  });
});

describe("conflictSpans", () => {
  const night = { start: 1410, end: 1860 }; // 11:30pm to 7am

  it("is the part of the occupied span inside the night, overhead included", () => {
    // Concert 9:30pm to 11:30pm with 40 minutes of commuting after it: 1290..1450.
    expect(conflictSpans({ start: 1290, end: 1450 }, [night])).toEqual([{ start: 1410, end: 1450 }]);
    expect(totalMinutes(conflictSpans({ start: 1290, end: 1450 }, [night]))).toBe(40);
  });

  it("is empty when the occupied span ends where sleep begins", () => {
    expect(conflictSpans({ start: 1300, end: 1410 }, [night])).toEqual([]);
  });

  it("is the part before the wake time for a span that starts in the previous night (same frame)", () => {
    // A run at 7:00am with 10 minutes of warm-up, after a night that ends 7:00am: the warm-up is in sleep.
    const last = { start: -30, end: 420 };
    expect(conflictSpans({ start: 410, end: 520 }, [last])).toEqual([{ start: 410, end: 420 }]);
  });

  it("gives two spans for an occupied span that crosses the wake time and the next bedtime", () => {
    const previous = { start: -30, end: 420 };
    expect(conflictSpans({ start: 0, end: 1500 }, [night, previous])).toEqual([
      { start: 0, end: 420 },
      { start: 1410, end: 1500 },
    ]);
  });

  it("merges overlapping nights, so a minute is counted once", () => {
    const early = { start: -30, end: 420 };
    expect(conflictSpans({ start: 300, end: 345 }, [early, night])).toEqual([{ start: 300, end: 345 }]);
    expect(conflictSpans({ start: 1500, end: 1600 }, [night, { start: 1440, end: 1700 }])).toEqual([
      { start: 1500, end: 1600 },
    ]);
  });
});

describe("inFrame", () => {
  it("moves a span of another date into the frame of a date", () => {
    expect(inFrame({ start: 1410, end: 1860 }, "2026-10-12", "2026-10-13")).toEqual({ start: -30, end: 420 });
    expect(inFrame({ start: 60, end: 120 }, "2026-10-14", "2026-10-13")).toEqual({ start: 1500, end: 1560 });
    expect(inFrame({ start: 5, end: 6 }, "2026-10-13", "2026-10-13")).toEqual({ start: 5, end: 6 });
  });
});

describe("occupiedWithActual", () => {
  const plan = { start: 540, end: 600 };
  const span = (start: number, end: number) => ({ start, end });
  it("joins an actual that overlaps or touches the plan, attachments kept", () => {
    expect(occupiedWithActual(plan, [], null)).toEqual(plan);
    expect(occupiedWithActual(plan, [], span(570, 660))).toEqual(span(540, 660));
    expect(occupiedWithActual(plan, [], span(600, 660))).toEqual(span(540, 660));
    expect(occupiedWithActual(plan, [span(510, 540)], span(570, 660))).toEqual(span(510, 660));
    // A night planned 23:00 to 08:00 and logged 02:00 to 10:00.
    expect(occupiedWithActual(span(1380, 1920), [], span(1560, 2040))).toEqual(span(1380, 2040));
  });

  it("replaces the plan with an actual apart from it, one minute is apart", () => {
    expect(actualApart(plan, span(600, 660))).toBe(false);
    expect(actualApart(plan, span(601, 660))).toBe(true);
    expect(actualApart(plan, span(480, 539))).toBe(true);
    expect(actualApart(plan, null)).toBe(false);
    expect(occupiedWithActual(plan, [], span(601, 660))).toEqual(span(601, 660));
    // The attachments are the ones moved with the actual.
    expect(occupiedWithActual(plan, [span(871, 900)], span(900, 960))).toEqual(span(871, 960));
  });
});

describe("sleepSpan", () => {
  it("is the logged span of a night, else its plan", () => {
    const planned = { start: 1380, end: 1920 };
    expect(sleepSpan({ planned })).toBe(planned);
    expect(sleepSpan({ planned, actual: { start: 1560, end: 2040 } })).toEqual({ start: 1560, end: 2040 });
  });
});
