import { describe, expect, it } from "vitest";
import cases from "../../../../crates/diurna-builtin/tests/sleep_parse_cases.json";
import { expectKnownKeys, expectUniqueNames } from "../test/caseKeys";
import type { Field } from "../lib/api";
import { bedtimeReading } from "./pluginParsers";
import { readItem } from "./quickLine";

const NIGHT_TYPE_ID = "core-sleep/night";

/** One case of the shared file the sleep plugin's `parse` hook runs too (`tests/sleep_parse_cases.rs`). */
interface Case {
  name: string;
  line: string;
  settings?: { bedtime?: number; weekend_bedtime?: number; target?: number };
  expected: { title: string; date: string; start: number; dur: number; summary: string } | null;
}

const file = cases as unknown as { today: string; now_min: number; cases: Case[] };

/** The settings as the host passes them: only the ones set. */
function fields(settings: NonNullable<Case["settings"]>): Field[] {
  const out: Field[] = [];
  if (settings.bedtime !== undefined) out.push({ key: "bedtime", value: { time: settings.bedtime } });
  if (settings.weekend_bedtime !== undefined) out.push({ key: "weekend-bedtime", value: { time: settings.weekend_bedtime } });
  if (settings.target !== undefined) out.push({ key: "target", value: { duration: settings.target * 60 } });
  return out;
}

describe("sleep_parse_cases_json_matches: the demo's sleep reading matches sleep_parse_cases.json", () => {
  it("has the cases", () => {
    expect(file.cases.length).toBeGreaterThan(15);
    expectUniqueNames(file.cases);
    for (const c of file.cases) expectKnownKeys(c, ["name", "note", "line", "settings", "expected"], c.name);
  });

  it.each(file.cases.map((c) => [c.name, c] as const))("%s", (_name, c) => {
    const night = { typeId: NIGHT_TYPE_ID, label: "Sleep", defaultMinutes: 480, night: true, color: "", pluginName: "" };
    const rest = c.line.split(/\s+(.*)/su)[1] ?? "";
    const core = readItem(rest, { today: file.today, now: file.now_min, selected: file.today, presets: [], type: night, commands: [] });
    const got = bedtimeReading(fields(c.settings ?? {}), NIGHT_TYPE_ID, rest, core);
    if (c.expected === null) {
      expect(got).toEqual([]);
      return;
    }
    expect(got).toHaveLength(1);
    const reading = got[0]?.reading;
    expect({ title: reading?.title, date: reading?.date, start: reading?.start_min, dur: reading?.dur_min, summary: reading?.summary }).toEqual(c.expected);
    expect(reading?.type_id).toBe(NIGHT_TYPE_ID);
    expect(got[0]?.score).toBeGreaterThan(0.5);
  });
});
