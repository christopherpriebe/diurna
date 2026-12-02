import { describe, expect, it } from "vitest";
import cases from "../../../../crates/diurna-core/tests/task_line_cases.json";
import { expectKnownKeys, expectUniqueNames } from "../test/caseKeys";
import { parseDue, parseTaskLine } from "./taskLine";

/** The shared case file `diurna_core::tasks::parse_task_line` runs too (`tests/task_line_cases.rs`). */
interface Case {
  name: string;
  line: string;
  expected: { text: string; due: string | null; priority: string | null; estimate_min: number | null; warnings: string[] };
}

const file = cases as unknown as { today: string; cases: Case[] };

describe("the demo task-line reader matches task_line_cases.json", () => {
  it("has the cases", () => {
    expect(file.cases.length).toBeGreaterThan(30);
    expectUniqueNames(file.cases);
    for (const c of file.cases) expectKnownKeys(c, ["name", "note", "line", "expected"], c.name);
  });

  it.each(file.cases.map((c) => [c.name, c] as const))("%s", (_name, c) => {
    const { fields, warnings } = parseTaskLine(c.line, file.today);
    const { warnings: want, ...expected } = c.expected;
    expect(fields).toEqual(expected);
    expect(warnings).toEqual(want);
  });
});

describe("parseDue", () => {
  it("reads one due word", () => {
    expect(parseDue("fri", file.today)).toBe("2026-10-23");
    expect(parseDue("10/22", file.today)).toBe("2026-10-22");
    expect(parseDue("Fri.", file.today)).toBe("2026-10-23");
    expect(parseDue("soon", file.today)).toBeNull();
    expect(parseDue("13/45", file.today)).toBeNull();
  });
});
