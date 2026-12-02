import { describe, expect, it } from "vitest";
import cases from "../../../../crates/diurna-sdk/tests/field_check_cases.json";
import { expectKnownKeys, expectUniqueNames } from "../test/caseKeys";
import type { FieldDef, FieldKind, FieldValue } from "./api";
import { valueProblem } from "./fieldInput";

/** The most cases that may run on one side only. */
const MOST_SCOPED = 3;

/** One case of the shared file `FieldDef::check` runs too (`crates/diurna-sdk/tests/field_check_cases.rs`). */
interface Case {
  name: string;
  kind: FieldKind;
  value: FieldValue;
  expected: "ok" | "error";
  /** The `FieldError` variant of an error case; only the Rust runner checks it. */
  rule?: string;
  scope?: "ui_only" | "host_only";
  reason?: string;
}

const file = cases as unknown as { cases: Case[] };

/** A field of `kind` as the manifest would list it. */
const defOf = (kind: FieldKind): FieldDef => ({ key: "f", label: "F", kind, phase: "plan" });

describe("field_check_cases_json_matches: valueProblem matches field_check_cases.json", () => {
  it("has the cases, few of them one-sided and each with a reason", () => {
    expect(file.cases.length).toBeGreaterThan(50);
    expectUniqueNames(file.cases);
    for (const c of file.cases) expectKnownKeys(c, ["name", "note", "kind", "value", "expected", "rule", "scope", "reason"], c.name);
    const scoped = file.cases.filter((c) => c.scope !== undefined);
    expect(scoped.length).toBeLessThanOrEqual(MOST_SCOPED);
    for (const c of scoped) expect(c.reason, c.name).toMatch(/\S/);
  });

  it.each(file.cases.filter((c) => c.scope !== "host_only").map((c) => [c.name, c] as const))("%s", (_name, c) => {
    const problem = valueProblem(defOf(c.kind), c.value);
    expect(problem === null ? "ok" : "error").toBe(c.expected);
  });

  it("refuses a number that is not finite, which JSON cannot carry", () => {
    const def = defOf({ number: {} } as FieldKind);
    for (const n of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY]) {
      expect(valueProblem(def, { number: n })).not.toBeNull();
    }
  });
});
