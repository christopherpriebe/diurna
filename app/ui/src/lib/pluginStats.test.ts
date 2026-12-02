import { describe, expect, it } from "vitest";
import { makePlugin } from "../test/fixtures";
import type { PluginStats } from "./api";
import { pluginStatRows, rangePhrase, withoutRange } from "./pluginStats";
import type { StatRow } from "./weekStats";

const plugins = [makePlugin("core-sleep", "Sleep"), makePlugin("demo-running", "Running")];
const stats = (id: string, lines: [string, string][], stale = false): PluginStats => ({
  plugin: id,
  stats: lines.map(([label, value]) => ({ label, value })),
  stale,
});

describe("pluginStatRows", () => {
  it("writes each line as the plugin worded it, in the order of the plugin list", () => {
    const rows = pluginStatRows(
      [stats("demo-running", [["Running", "6 / 27 km"]]), stats("core-sleep", [["Sleep, avg", "6h 58m / 7h 30m"]])],
      plugins,
    );
    expect(rows.map((r) => [r.label, r.value, r.source])).toEqual([
      ["Sleep, avg", "6h 58m / 7h 30m", "Sleep"],
      ["Running", "6 / 27 km", "Running"],
    ]);
    expect(rows[0]?.note).toBeNull();
  });

  it("keeps a plugin's several lines together and puts unlisted plugins last", () => {
    const rows = pluginStatRows(
      [stats("other", [["X", "1"]]), stats("core-sleep", [["A", "1"], ["B", "2"]])],
      plugins,
    );
    expect(rows.map((r) => r.label)).toEqual(["A", "B", "X"]);
    expect(rows[2]?.source).toBe("other");
  });

  it("marks the last good lines of a plugin whose summary failed", () => {
    const [row] = pluginStatRows([stats("core-sleep", [["Sleep, avg", "— / 8h"]], true)], plugins);
    expect(row).toMatchObject({ stale: true, note: "Last known value; Sleep could not update it" });
  });

  it("has no rows without stats", () => {
    expect(pluginStatRows([], plugins)).toEqual([]);
  });
});

describe("rangePhrase and withoutRange", () => {
  const today = "2026-10-14";

  it("says the range as the SDK's View::phrase does", () => {
    expect(rangePhrase("day", today, today)).toBe("today");
    expect(rangePhrase("day", "2026-10-22", today)).toBe("on Thu 22 Oct");
    expect(rangePhrase("week", "2026-10-16", today)).toBe("this week");
    expect(rangePhrase("week", "2026-10-21", today)).toBe("in the week of 19 Oct");
    expect(rangePhrase("month", "2026-10-31", today)).toBe("this month");
    expect(rangePhrase("month", "2026-11-03", today)).toBe("in Nov 2026");
  });

  it("drops a trailing phrase from a label and leaves the others", () => {
    const row = (label: string): StatRow => ({ label, value: "x", note: null, source: "Sleep" });
    const rows = [row("Sleep, avg, this month"), row("Running, today"), row("Level: Bloodbath")];
    expect(withoutRange(rows, "this month").map((r) => r.label)).toEqual(["Sleep, avg", "Running, today", "Level: Bloodbath"]);
  });
});
