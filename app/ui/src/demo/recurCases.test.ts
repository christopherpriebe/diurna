import { describe, expect, it } from "vitest";
import cases from "../../../../crates/diurna-core/tests/recur_cases.json";
import { expectKnownKeys, expectUniqueNames } from "../test/caseKeys";
import type { Item, Rule } from "../lib/api";
import { expand } from "./occurrences";
import { type DemoState, key } from "./store";

/** One case of the shared file `Recurrence::expand` runs too (`crates/diurna-core/tests/recur_cases.rs`). */
interface Case {
  name: string;
  rule: Rule;
  start: string;
  until?: string;
  skips: string[];
  from: string;
  to: string;
  expected: { expand: string[]; expand_overlapping: string[] };
}

const file = cases as unknown as { cases: Case[] };

describe("recur_cases_json_matches: the demo's occurrence expansion matches recur_cases.json", () => {
  it("has the cases", () => {
    expect(file.cases.length).toBeGreaterThan(20);
    expectUniqueNames(file.cases);
    for (const c of file.cases) expectKnownKeys(c, ["name", "note", "rule", "start", "until", "skips", "from", "to", "expected"], c.name);
  });

  it.each(file.cases.map((c) => [c.name, c] as const))("%s", (_name, c) => {
    const item = { id: "s", type_id: "core/event", title: "s", date: c.start, start_min: 540, dur_min: 60, recur: c.rule, until: c.until ?? null, detached_from: null } as unknown as Item;
    const state = { items: [item], skips: c.skips.map((d) => key("s", d)), actuals: {} } as unknown as DemoState;
    const dates = expand(state, c.from, c.to).map((o) => o.date);
    // The demo only has the overlapping query; the exact one is the same without the day before `from`.
    expect(dates).toEqual(c.expected.expand_overlapping);
    expect(dates.filter((d) => d >= c.from)).toEqual(c.expected.expand);
  });
});
