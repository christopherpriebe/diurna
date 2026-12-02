import { describe, expect, it } from "vitest";
import cases from "../../../../crates/diurna-core/tests/fill_cases.json";
import { type FillAssignment, type FillNotPlaced, type FillSkip, type FillTarget, type FillUnit, fill } from "./fill";

/** The shared case file `diurna_core::tasks::fill` runs too (`tests/tasks_fill.rs`), read by its path from the repository root. */
interface Case {
  name: string;
  units: FillUnit[];
  targets: FillTarget[];
  skips: FillSkip[];
  expected: { assignments: FillAssignment[]; unplaced: FillNotPlaced[] };
}

const file = cases as unknown as { today: string; cases: Case[] };

describe("the demo fill matches fill_cases.json", () => {
  it("has the cases", () => {
    expect(file.cases.length).toBeGreaterThan(30);
    expect(new Set(file.cases.map((c) => c.name)).size).toBe(file.cases.length);
  });

  it.each(file.cases.map((c) => [c.name, c] as const))("%s", (_name, c) => {
    const units = structuredClone(c.units);
    const targets = structuredClone(c.targets);
    const result = fill(units, targets, c.skips, file.today);
    expect(result.assignments).toEqual(c.expected.assignments);
    expect(result.unplaced).toEqual(c.expected.unplaced);
    // The inputs are left as they were.
    expect(units).toEqual(c.units);
    expect(targets).toEqual(c.targets);
  });
});
