import { describe, expect, it } from "vitest";
import cases from "../../../../crates/diurna-core/tests/quick_cases.json";
import { expectKnownKeys, expectUniqueNames } from "../test/caseKeys";
import type { DemoQuickType } from "./slash";
import { namesTime, readItem } from "./quickLine";

/** One type of the shared case file, as the core's `QuickType::new` takes it. */
interface FileType {
  type_id: string;
  label: string;
  default_minutes: number;
  night: boolean;
}

/** One case of the shared file `diurna_core::quick::parse_argument` runs too (`tests/quick_cases.rs`). */
interface Case {
  name: string;
  type: string;
  line: string;
  now_min?: number;
  commands?: string[];
  expected: {
    type_id: string;
    title: string;
    date: string;
    start: number;
    dur: number;
    recur: string | null;
    /** Absent means no end date. */
    until?: string | null;
    preset: string | null;
    open: boolean;
    warnings: string[];
    /** Whether the line names a start time; absent means not checked. */
    timed?: boolean;
    /** The core's title words as typed; absent means not checked. The demo reader does not return them, so only the core checks this. */
    words?: string[];
  };
}

const file = cases as unknown as {
  context: { today: string; now_min: number; selected: string; presets: string[]; commands: string[] };
  types: Record<string, FileType>;
  cases: Case[];
};

/** The shared type as the demo parser knows it. */
const demoType = (t: FileType): DemoQuickType => ({ typeId: t.type_id, label: t.label, defaultMinutes: t.default_minutes, night: t.night, color: "", pluginName: "" });

describe("quick_cases_json_matches: the demo quick-add reader matches quick_cases.json", () => {
  it("has the cases", () => {
    expect(file.cases.length).toBeGreaterThan(50);
    expectUniqueNames(file.cases);
    for (const c of file.cases) expectKnownKeys(c, ["name", "note", "type", "line", "now_min", "commands", "expected"], c.name);
  });

  it.each(file.cases.map((c) => [c.name, c] as const))("%s", (_name, c) => {
    const type = file.types[c.type];
    if (!type) throw new Error(`unknown type ${c.type}`);
    const got = readItem(c.line, {
      today: file.context.today,
      now: c.now_min ?? file.context.now_min,
      selected: file.context.selected,
      presets: file.context.presets,
      type: demoType(type),
      commands: c.commands ?? file.context.commands,
    });
    const { timed, words: _words, ...want } = c.expected;
    expect({
      type_id: got.type_id,
      title: got.title,
      date: got.date,
      start: got.start_min,
      dur: got.dur_min,
      recur: got.recur ?? null,
      until: got.until ?? null,
      preset: got.preset ?? null,
      open: got.open ?? false,
      warnings: got.warnings ?? [],
    }).toEqual({ ...want, until: want.until ?? null });
    if (timed !== undefined) expect(namesTime(c.line), "timed").toBe(timed);
  });
});
