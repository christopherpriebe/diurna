import { describe, expect, it } from "vitest";
import type { Plugin, QuickReading } from "./api";
import { type KindLabels, kindLabel, kindLabels, quickDetails, quickSummary, repeatLabel } from "./quickSummary";
import { BUILTIN_COMMANDS, SLEEP_COMMAND } from "../test/slashFixtures";
import { makePlugin } from "../test/fixtures";

/** The labels of the registry the app holds: the built-in types and sleep. */
const LABELS: KindLabels = kindLabels([], [...BUILTIN_COMMANDS, SLEEP_COMMAND]);

const reading = (extra: Partial<QuickReading> = {}): QuickReading => ({
  type_id: "core/event",
  title: "Gym",
  date: "2026-10-13",
  start_min: 18 * 60,
  dur_min: 60,
  ...extra,
});

describe("kindLabel", () => {
  it("takes the labels from the registry", () => {
    expect(kindLabel("core/event", LABELS)).toBe("Event");
    expect(kindLabel("core/block", LABELS)).toBe("Task block");
    expect(kindLabel("core-sleep/night", LABELS)).toBe("Sleep");
  });

  it("derives a label for a type the registry does not know", () => {
    expect(kindLabel("running/long_run")).toBe("Long run");
    expect(kindLabel("plain")).toBe("Plain");
    expect(kindLabel("core/block")).toBe("Block");
  });
});

describe("kindLabels", () => {
  const manifest = (label: string): Plugin =>
    makePlugin("running", "Running", { provides: { item_types: [{ id: "running/run", label, color: "#000", layer: "block", default_minutes: 45, fields: [] }], extensions: [], collections: [], commands: [], settings: [] } });

  it("reads the plugin manifests and the slash commands, the manifests first", () => {
    const labels = kindLabels([manifest("Run")], [...BUILTIN_COMMANDS, { ...SLEEP_COMMAND, label: "Night" }, { ...SLEEP_COMMAND, type_id: "running/run", label: "Jog" }]);
    expect(labels.get("running/run")).toBe("Run");
    expect(labels.get("core-sleep/night")).toBe("Night");
    expect(labels.get("core/block")).toBe("Task block");
  });

  it("does not take a label from /todo", () => {
    expect([...kindLabels([], BUILTIN_COMMANDS).values()]).toEqual(["Event", "Task block"]);
  });
});

describe("repeatLabel", () => {
  it("words each rule", () => {
    expect(repeatLabel("daily")).toBe("every day");
    expect(repeatLabel("weekdays")).toBe("weekdays");
    expect(repeatLabel("weekly")).toBe("weekly");
  });
});

describe("quickSummary", () => {
  it("joins title, kind, day, time range", () => {
    expect(quickSummary(reading(), [], LABELS)).toBe("Gym · Event · Tue 13 · 6–7pm");
  });

  it("keeps both am/pm when the range crosses noon", () => {
    expect(quickSummary(reading({ title: "Essay", type_id: "core/block", start_min: 540, dur_min: 180 }), [], LABELS)).toBe(
      "Essay · Task block · Tue 13 · 9am–12pm",
    );
  });

  it("appends the repeat label", () => {
    expect(
      quickSummary(reading({ title: "Sleep", type_id: "core-sleep/night", start_min: 1410, dur_min: 450, recur: "daily" }), [], LABELS),
    ).toBe("Sleep · Tue 13 · 11:30pm–7am (Wed) · every day");
    expect(quickSummary(reading({ recur: "weekdays" }), [], LABELS)).toMatch(/ · weekdays$/);
    expect(quickSummary(reading({ recur: "weekly" }), [], LABELS)).toMatch(/ · weekly$/);
  });

  it("says when the repeat ends, right after the repeat", () => {
    expect(quickSummary(reading({ recur: "weekdays", until: "2026-10-23" }), [], LABELS)).toMatch(/ · weekdays until Fri 23$/);
    expect(quickDetails(reading({ recur: "daily", until: "2026-12-05", preset: "gym" }), [], LABELS)).toMatch(/ · every day until Sat 5 · with gym overhead$/);
    expect(quickSummary(reading({ recur: "weekly", until: null }), [], LABELS)).toMatch(/ · weekly$/);
  });

  it("omits the repeat for a null rule", () => {
    expect(quickSummary(reading({ recur: null }), [], LABELS)).not.toMatch(/weekly|daily|weekdays/);
  });

  it("ends a block made with +todos with 'open for todos', after the preset", () => {
    const block = { type_id: "core/block", title: "Work", start_min: 540, dur_min: 90 };
    expect(quickSummary(reading({ ...block, open: true }), [], LABELS)).toBe("Work · Task block · Tue 13 · 9–10:30am · open for todos");
    expect(quickSummary(reading({ ...block, open: false }), [], LABELS)).not.toMatch(/open/);
    expect(quickSummary(reading(block), [], LABELS)).not.toMatch(/open/);
    const gym = { name: "gym", before: [{ label: "Pack", minutes: 10 }], after: [{ label: "Shower", minutes: 15 }] };
    expect(quickSummary(reading({ ...block, preset: "gym", open: true }), [gym], LABELS)).toMatch(/ · \+25m · open for todos$/);
  });

  it("shows the preset's total overhead as +Nm, after the repeat", () => {
    const gym = { name: "gym", before: [{ label: "Pack", minutes: 10 }], after: [{ label: "Shower", minutes: 15 }] };
    expect(quickSummary(reading({ preset: "gym" }), [gym], LABELS)).toBe("Gym · Event · Tue 13 · 6–7pm · +25m");
    expect(quickSummary(reading({ preset: "gym", recur: "weekly" }), [gym])).toMatch(/ · weekly · \+25m$/);
    const long = { name: "long", before: [{ label: "Prep", minutes: 65 }], after: [] };
    expect(quickSummary(reading({ preset: "long" }), [long])).toMatch(/ · \+1h 5m$/);
    expect(quickSummary(reading({ preset: null }), [gym])).not.toMatch(/\+|overhead/);
  });

  it("falls back to the preset's name when it is not in the list", () => {
    expect(quickSummary(reading({ preset: "gym" }), [], LABELS)).toBe("Gym · Event · Tue 13 · 6–7pm · with gym overhead");
    expect(quickSummary(reading({ preset: "gym" }), [{ name: "run", before: [], after: [] }], LABELS)).toMatch(/with gym overhead$/);
  });
});

describe("quickSummary of other readings", () => {
  it("lets a plugin's own summary stand in for the title and the type", () => {
    const sample = reading({ plugin: "sample", type_id: "sample/task", summary: "Sample task: Review" });
    expect(quickSummary(sample, [], LABELS)).toBe("Sample task: Review · Tue 13 · 6–7pm");
  });

  it("says a night called after its type once", () => {
    const night = reading({ title: "Sleep", type_id: "core-sleep/night", start_min: 1410, dur_min: 450 });
    expect(quickSummary(night, [], LABELS)).toBe("Sleep · Tue 13 · 11:30pm–7am (Wed)");
    expect(quickSummary({ ...night, title: "Late one" }, [], LABELS)).toBe("Late one · Sleep · Tue 13 · 11:30pm–7am (Wed)");
  });

  it("shows the fields of a /todo reading", () => {
    const todo = reading({ type_id: "", title: "Draft report due fri !high 45m", todo: { text: "Draft report", due: "2026-10-16", priority: "high", estimate_min: 45 } });
    expect(quickSummary(todo, [], LABELS)).toBe("Todo · Draft report · due Fri 16 · high priority · 45m");
    const bare = reading({ type_id: "", title: "Call mum", todo: { text: "Call mum", due: null, priority: null, estimate_min: null } });
    expect(quickSummary(bare, [], LABELS)).toBe("Todo · Call mum");
    expect(quickSummary({ ...bare, todo: { ...bare.todo!, priority: "normal" } }, [], LABELS)).toBe("Todo · Call mum");
  });
});

describe("quickDetails", () => {
  it("is the summary without the type, which the chip shows", () => {
    expect(quickDetails(reading(), [], LABELS)).toBe("Gym · Tue 13 · 6–7pm");
    const night = reading({ title: "Sleep", type_id: "core-sleep/night", start_min: 1410, dur_min: 450 });
    expect(quickDetails(night, [], LABELS)).toBe("Tue 13 · 11:30pm–7am (Wed)");
  });

  it("keeps a plugin's summary and a todo's fields", () => {
    expect(quickDetails(reading({ plugin: "sample", summary: "Sample task: Review" }), [], LABELS)).toBe("Sample task: Review · Tue 13 · 6–7pm");
    const todo = reading({ type_id: "", todo: { text: "Call mum", due: "2026-10-16", priority: null, estimate_min: null } });
    expect(quickDetails(todo, [], LABELS)).toBe("Call mum · due Fri 16");
  });
});
