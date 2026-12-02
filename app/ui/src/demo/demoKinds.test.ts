import { describe, expect, it } from "vitest";
import { ApiError, type RowValue } from "../lib/api";
import { createDemo, createDemoApi } from "./demoApi";

/** The error a demo call rejects with. */
async function refused(call: Promise<unknown>): Promise<ApiError> {
  const error = await call.then(
    () => null,
    (e: unknown) => e,
  );
  if (!(error instanceof ApiError)) throw new Error("the call was not refused");
  return error;
}

describe("the demo api, contract 0.2 parity", () => {
  it("lists the hooks each plugin declares", async () => {
    const plugins = await createDemoApi().listPlugins();
    const hooks = Object.fromEntries(plugins.map((p) => [p.id, p.hooks]));
    expect(hooks["core-sleep"]).toEqual(["plan", "check", "summarize", "parse"]);
    expect(hooks["core-overhead"]).toEqual(["timing", "validate"]);
    expect(hooks.core).toEqual([]);
  });

  it("refuses a value of another kind than the setting declares", async () => {
    const api = createDemoApi();
    const error = await refused(api.setPluginSetting("demo-geometry", "window_start", { text: "6pm" }));
    expect(error.code).toBe("invalid");
    expect(error.message).toContain("expected a time value, found text");
  });

  it("stores a choices setting in declared order and a time as given", async () => {
    const api = createDemoApi();
    await api.setPluginSetting("demo-geometry", "practice_days", { choices: ["Fri", "Mon"] });
    await api.setPluginSetting("demo-geometry", "window_end", { time: 1440 });
    expect(await api.pluginSettings("demo-geometry")).toEqual([
      { key: "practice_days", value: { choices: ["Mon", "Fri"] } },
      { key: "window_end", value: { time: 1440 } },
    ]);
    expect((await refused(api.setPluginSetting("demo-geometry", "window_end", { time: 1500 }))).code).toBe("invalid");
    expect((await refused(api.setPluginSetting("demo-geometry", "practice_days", { choices: ["someday"] }))).message).toContain("must be some of");
  });

  it("returns the problems of a refused table with their row and column", async () => {
    const api = createDemoApi();
    const write = (rows: RowValue[]) => api.setPluginField({ item_id: "fri-gd", date: "2026-10-16", plugin: "demo-geometry", key: "runs", phase: "actual" }, { rows });
    const rows: RowValue[] = [
      { level: { ref: "lvl-bloodbath" }, start: { number: 0 }, end: { number: 52 } },
      { start: { number: 0 }, end: { number: 10 } },
      { level: { ref: "lvl-deadlocked" }, start: { number: 60 }, end: { number: 40 } },
      { level: { ref: "lvl-sonic-wave" }, start: { number: 10 } },
    ];
    const missing = await refused(write(rows.slice(0, 2)));
    expect(missing.problems).toEqual([{ row: 1, column: "level", field: null, message: "Required." }]);
    expect(missing.message).toContain("runs, row 2, level: Required.");
    // The plugin's own validator speaks after the host's checks pass: a run that ends before it starts, a start with no end.
    const validator = await refused(write([rows[0] ?? {}, rows[2] ?? {}, rows[3] ?? {}]));
    expect(validator.problems).toEqual([
      { row: 1, column: "end", field: null, message: "A run can't end before it starts." },
      { row: 2, column: "end", field: null, message: "Fill in where the run ended, or clear From for time with no run." },
    ]);
    // Time with no run is a row.
    const timeOnly: RowValue = { level: { ref: "lvl-sonic-wave" }, played: { duration: 900 } };
    await write([rows[0] ?? {}, timeOnly]);
    const [data] = await api.pluginFields("fri-gd", "2026-10-16");
    expect(data?.actual.find((f) => f.key === "runs")?.value).toEqual({ rows: [rows[0], timeOnly] });
  });

  it("resets a setting to its declared default, as one undoable step", async () => {
    const api = createDemoApi();
    await api.setPluginSetting("demo-geometry", "window_start", { time: 1000 });
    await api.clearPluginSetting("demo-geometry", "window_start");
    expect(await api.pluginSettings("demo-geometry")).toEqual([]);
    expect(await api.undo()).toMatchObject({ label: expect.stringContaining("Reset") });
    expect(await api.pluginSettings("demo-geometry")).toEqual([{ key: "window_start", value: { time: 1000 } }]);
  });

  it("carries a plugin warning when the sleep target is under six hours", async () => {
    const demo = createDemo();
    expect((await demo.api.pluginState()).plugin_warnings).toEqual([]);
    await demo.api.setPluginSetting("core-sleep", "target", { duration: 5 * 3600 });
    const update = await demo.api.pluginState();
    expect(update.plugin_warnings).toEqual([{ plugin: "core-sleep", severity: "info", message: "The sleep target is under 6 hours.", stale: false }]);
  });

  it("carries a day warning for a day booked for more than eight hours", async () => {
    const api = createDemoApi();
    await api.setVisibleWindow("2026-10-12", "2026-10-19");
    const before = (await api.pluginState()).day_warnings;
    await api.createItem({ type_id: "core/event", title: "Offsite", date: "2026-10-16", start_min: 420, dur_min: 600 });
    const after = (await api.pluginState()).day_warnings;
    const added = after.filter((w) => !before.some((b) => b.day === w.day));
    expect(added).toEqual([
      expect.objectContaining({ plugin: "core-sleep", day: "2026-10-16", severity: "warn", message: expect.stringContaining("Booked for") }),
    ]);
  });
});

describe("the demo's Friday practice", () => {
  it("is a Geometry Dash practice with its level and focus planned and a table of runs logged, the levels refs to the level list", async () => {
    const api = createDemoApi();
    const [data] = await api.pluginFields("fri-gd", "2026-10-16");
    expect(data?.plugin).toBe("demo-geometry");
    const runs = data?.actual.find((f) => f.key === "runs")?.value;
    const rows = runs && "rows" in runs ? runs.rows : [];
    expect(rows).toHaveLength(4);
    expect(rows.map((r) => r.level)).toEqual([{ ref: "lvl-bloodbath" }, { ref: "lvl-bloodbath" }, { ref: "lvl-deadlocked" }, { ref: "lvl-sonic-wave" }]);
    expect(data?.plan.map((f) => f.key)).toEqual(["level", "focus"]);
    expect(data?.plan[0]?.value).toEqual({ ref: "lvl-bloodbath" });
    expect(data?.actual.map((f) => f.key)).toEqual(["runs"]);
  });

  // The shape of plugins/geometry-dash since M4-04c: a level list, refs to it, no `target`, `focus_level` or `difficulty`.
  it("declares what plugins/geometry-dash declares: the fields, the table's columns, the settings and the level list", async () => {
    const gd = (await createDemoApi().listPlugins()).find((p) => p.id === "demo-geometry");
    const fields = gd?.provides.item_types[0]?.fields ?? [];
    expect(fields.map((f) => [f.key, f.phase])).toEqual([["level", "plan"], ["focus", "plan"], ["runs", "actual"]]);
    expect(fields[0]?.kind).toEqual({ ref: "demo-geometry/levels" });
    const kind = fields[2]?.kind;
    const columns = kind && typeof kind === "object" && "rows" in kind ? kind.rows.columns.map((c) => [c.key, c.required]) : [];
    expect(columns).toEqual([["level", true], ["start", false], ["end", false], ["played", false]]);
    expect(kind && typeof kind === "object" && "rows" in kind ? kind.rows.columns[0]?.kind : null).toEqual({ ref: "demo-geometry/levels" });
    expect(gd?.provides.collections[0]?.fields.map((f) => f.key)).toEqual(["name", "level_id", "notes"]);
    expect(gd?.provides.settings.map((s) => s.key)).toEqual([
      "practice_days", "sessions_per_week", "session_minutes", "current_level", "window_start", "window_end", "wind_down_minutes", "max_in_a_row",
    ]);
    expect(gd?.provides.settings.find((s) => s.key === "current_level")?.kind).toEqual({ ref: "demo-geometry/levels" });
    expect(gd?.provides.settings.filter((s) => s.default === undefined || s.default === null).map((s) => s.key)).toEqual([
      "practice_days", "current_level", "window_start", "window_end",
    ]);
    expect(gd?.hooks).toEqual(["plan", "check", "summarize", "parse", "command", "validate"]);
    expect(gd?.version).toBe("0.2.0");
  });

  it("warns in the sample week about the two full days, Thursday and Saturday", async () => {
    const warnings = (await createDemoApi().pluginState()).day_warnings;
    expect(warnings.map((w) => w.day)).toEqual(["2026-10-15", "2026-10-17"]);
  });
});
