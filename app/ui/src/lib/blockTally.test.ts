import { describe, expect, it } from "vitest";
import { tallyLabel, tallyOf, tallyText, tallyTotals } from "./blockTally";

describe("tallyOf", () => {
  it("counts done and open leaves as the total", () => {
    expect(tallyOf({ linked_done: 2, linked_open: 3 }, 0)).toEqual({ done: 2, total: 5, proposed: 0 });
  });

  it("has nothing to say without links or proposals", () => {
    expect(tallyOf({ linked_done: 0, linked_open: 0 }, 0)).toBeNull();
    expect(tallyOf(undefined, 0)).toBeNull();
  });

  it("keeps proposals without a load", () => {
    expect(tallyOf(undefined, 2)).toEqual({ done: 0, total: 0, proposed: 2 });
  });
});

describe("tally words", () => {
  it("writes the compact form", () => {
    expect(tallyText({ done: 2, total: 5, proposed: 2 })).toBe("2/5 +2");
    expect(tallyText({ done: 0, total: 3, proposed: 0 })).toBe("0/3");
    expect(tallyText({ done: 0, total: 0, proposed: 1 })).toBe("+1");
  });

  it("writes the accessible form", () => {
    expect(tallyLabel({ done: 2, total: 5, proposed: 2 })).toBe("2 of 5 todos done, 2 proposed");
    expect(tallyLabel({ done: 1, total: 1, proposed: 0 })).toBe("1 of 1 todo done");
    expect(tallyLabel({ done: 0, total: 0, proposed: 3 })).toBe("3 proposed");
  });

  it("sums done and linked leaves", () => {
    expect(tallyTotals([{ linked_done: 1, linked_open: 2 }, { linked_done: 3, linked_open: 3 }])).toEqual({ done: 4, linked: 9 });
  });
});
