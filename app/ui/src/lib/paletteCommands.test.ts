import { describe, expect, it } from "vitest";
import { commandDef as cmd, pluginWithCommands as plugin } from "../test/paletteFixtures";
import { commandSegments, matchCommands, offeredCommands } from "./paletteCommands";

const GD = plugin("gd", "Geometry Dash", [
  cmd("upgrade", "Migrate level runs", "none", ["upgrade", "data"]),
  cmd("current", "Make this the current level", "item", ["level", "practice"]),
]);
const RUNNING = plugin("running", "Running", [cmd("week", "Plan next week's runs", "day", ["plan", "week"]), cmd("tag", "Add tag", "none")]);

const NONE = { selection: null, day: "2026-10-14" } as const;
const SELECTED = { selection: { itemId: "run1", date: "2026-10-13" }, day: "2026-10-14" } as const;

describe("offeredCommands", () => {
  it("lists the commands with their plugin's name and the target each takes", () => {
    const list = offeredCommands([GD, RUNNING], SELECTED);
    expect(list.map((c) => [c.pluginName, c.label, c.target])).toEqual([
      ["Geometry Dash", "Migrate level runs", null],
      ["Geometry Dash", "Make this the current level", { item_id: "run1", date: "2026-10-13" }],
      ["Running", "Plan next week's runs", { date: "2026-10-14" }],
      ["Running", "Add tag", null],
    ]);
  });

  it("offers a command on an item only when an occurrence is selected", () => {
    const labels = (ctx: typeof NONE | typeof SELECTED) => offeredCommands([GD], ctx).map((c) => c.id);
    expect(labels(NONE)).toEqual(["upgrade"]);
    expect(labels(SELECTED)).toEqual(["upgrade", "current"]);
  });

  it("gives a command on a day the day in view", () => {
    expect(offeredCommands([RUNNING], NONE).find((c) => c.id === "week")?.target).toEqual({ date: "2026-10-14" });
  });

  it("leaves out the commands of a plugin that is off or paused", () => {
    const off = { ...RUNNING, enabled: false };
    const paused = { ...GD, health: { state: "paused" as const, error: "out of fuel", consecutive_failures: 3 } };
    expect(offeredCommands([off, paused], SELECTED)).toEqual([]);
    const degraded = { ...GD, health: { state: "degraded" as const, error: "x", consecutive_failures: 1 } };
    expect(offeredCommands([degraded], SELECTED)).not.toHaveLength(0);
  });
});

describe("matchCommands", () => {
  const all = offeredCommands([GD, RUNNING], SELECTED);

  it("lists every command for an empty query except the reserved upgrade command, which only a search finds", () => {
    expect(matchCommands(all, "  ").map((c) => c.id)).toEqual(["current", "week", "tag"]);
    expect(matchCommands(all, "upgrade").map((c) => c.id)).toEqual(["upgrade"]);
  });

  it("matches the label anywhere and the keywords at the start of a word, case-insensitively and by every word", () => {
    expect(matchCommands(all, "CURRENT").map((c) => c.id)).toEqual(["current"]);
    expect(matchCommands(all, "urrent").map((c) => c.id)).toEqual(["current"]); // inside a label word
    expect(matchCommands(all, "practice").map((c) => c.id)).toEqual(["current"]);
    expect(matchCommands(all, "prac").map((c) => c.id)).toEqual(["current"]);
    expect(matchCommands(all, "next runs").map((c) => c.id)).toEqual(["week"]);
    expect(matchCommands(all, "next level")).toEqual([]);
  });

  it("does not find a keyword from the inside of a word, or from one character", () => {
    const tag = plugin("t", "Tags", [cmd("tag", "Add tag", "none", ["uneasy", "labels"])]);
    const list = offeredCommands([tag], NONE);
    expect(matchCommands(list, "easy")).toEqual([]); // "uneasy" does not start with it
    expect(matchCommands(list, "ea")).toEqual([]);
    expect(matchCommands(list, "un").map((c) => c.id)).toEqual(["tag"]);
    expect(matchCommands(list, "l")).toEqual([]); // a keyword needs two characters
    expect(matchCommands(list, "la").map((c) => c.id)).toEqual(["tag"]);
  });

  it("finds nothing from one character, not even in a label, so that Enter on a letter opens a hit", () => {
    const list = offeredCommands([plugin("t", "Tags", [cmd("tag", "Add tag", "none", ["labels"])])], NONE);
    expect(matchCommands(list, "a")).toEqual([]);
    expect(matchCommands(list, " a ")).toEqual([]);
    expect(matchCommands(list, "ad").map((c) => c.id)).toEqual(["tag"]);
    expect(matchCommands(list, "a t").map((c) => c.id)).toEqual(["tag"]); // two words: each may be short
  });

  it("does not find a command by its plugin's name", () => {
    expect(matchCommands(all, "geometry")).toEqual([]);
    expect(matchCommands(all, "running")).toEqual([]);
    // "run" is in the label of the one command that says "runs"; the plugin's name adds the rest of them no more.
    expect(matchCommands(all, "run").map((c) => c.id)).toEqual(["upgrade", "week"]);
  });

  it("puts a match in the label before one that only a keyword found", () => {
    expect(matchCommands(all, "plan").map((c) => c.id)).toEqual(["week"]);
    expect(matchCommands(all, "level").map((c) => c.id)).toEqual(["upgrade", "current"]);
    const mixed = offeredCommands([plugin("m", "M", [cmd("k", "Other", "none", ["week"]), cmd("l", "Next week", "none")])], NONE);
    expect(matchCommands(mixed, "week").map((c) => c.id)).toEqual(["l", "k"]);
  });
});

describe("commandSegments", () => {
  it("marks every word of the query where it is in the label", () => {
    expect(commandSegments("Plan next week's runs", "next runs")).toEqual([
      { text: "Plan ", match: false },
      { text: "next", match: true },
      { text: " week's ", match: false },
      { text: "runs", match: true },
    ]);
  });

  it("merges words that touch or overlap, and marks each place a word is", () => {
    expect(commandSegments("Run a run", "run ru")).toEqual([
      { text: "Run", match: true },
      { text: " a ", match: false },
      { text: "run", match: true },
    ]);
  });

  it("marks nothing when the label does not contain the query", () => {
    expect(commandSegments("Add tag", "sample")).toEqual([{ text: "Add tag", match: false }]);
    expect(commandSegments("Add tag", "")).toEqual([{ text: "Add tag", match: false }]);
  });

  it("is not thrown off by characters whose lower case is longer, or outside the Basic Multilingual Plane", () => {
    // "İ".toLowerCase() is two code units long: an index into the lower-cased text would be off by one.
    expect(commandSegments("İstanbul run", "run")).toEqual([
      { text: "İstanbul ", match: false },
      { text: "run", match: true },
    ]);
    expect(commandSegments("🏃 run", "run")).toEqual([
      { text: "🏃 ", match: false },
      { text: "run", match: true },
    ]);
  });
});
