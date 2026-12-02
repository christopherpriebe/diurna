import { describe, expect, it } from "vitest";
import { presetsFromSettings } from "../lib/presets";
import { tick } from "../test/async";
import { createDemo, createDemoApi } from "./demoApi";

describe("the demo's plugin fields", () => {
  it("seeds the sample runs with plan and actual values, and the logged nights with sleep quality", async () => {
    const api = createDemoApi();
    const data = await api.pluginFields("tue-run", "2026-10-13");
    expect(data.map((d) => d.plugin).sort()).toEqual(["core-overhead", "demo-running"]);
    expect(data.find((d) => d.plugin === "demo-running")).toEqual(
      {
        plugin: "demo-running",
        plan: [
          { key: "type", value: { choice: "easy" } },
          { key: "pace", value: { duration: 340 } },
          { key: "distance", value: { number: 6 } },
        ],
        actual: [
          { key: "pace", value: { duration: 332 } },
          { key: "distance", value: { number: 6.2 } },
          { key: "effort", value: { number: 4 } },
        ],
      },
    );
    const night = await api.pluginFields("night-mon", "2026-10-12");
    expect(night[0]?.actual).toEqual([
      { key: "quality", value: { choice: "good" } },
      { key: "wakeups", value: { number: 1 } },
    ]);
  });

  it("declares the run fields by phase, so the panel can lay them out", async () => {
    const api = createDemoApi();
    const running = (await api.listPlugins()).find((p) => p.id === "demo-running");
    const phases = (fields: readonly { key: string; phase: string }[] | undefined) => Object.fromEntries((fields ?? []).map((f) => [f.key, f.phase]));
    expect(phases(running?.provides.item_types[0]?.fields)).toEqual({ type: "plan", distance: "both", pace: "both", effort: "actual" });
    // Warm-up and cool-down are the prep extension's, in minutes, like the real plugin's.
    expect(phases(running?.provides.extensions[0]?.fields)).toEqual({ warmup: "plan", cooldown: "plan" });
  });

  it("follows the manifest of plugins/running: its settings, run type, prep extension and history request", async () => {
    const api = createDemoApi();
    const running = (await api.listPlugins()).find((p) => p.id === "demo-running");
    expect(running?.provides.settings.map((s) => s.key)).toEqual([
      "run_days",
      "long_run_day", "weekly_increase", "cutback_every", "goal_race", "warmup_minutes", "cooldown_minutes",
    ]);
    const kinds = Object.fromEntries((running?.provides.settings ?? []).map((s) => [s.key, s.kind]));
    expect(kinds.run_days).toEqual({ choices: ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] });
    expect(kinds.long_run_day).toEqual({ choice: ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] });
    expect(kinds.weekly_increase).toEqual({ number: { unit: "%", min: 0, max: 50, step: null } });
    expect(kinds.cutback_every).toEqual({ number: { unit: null, min: 0, max: 52, step: 1 } });
    expect(kinds.goal_race).toBe("day");
    expect(kinds.warmup_minutes).toEqual({ number: { unit: "min", min: 0, max: 120, step: 1 } });
    const labels = (running?.provides.settings ?? []).map((s) => s.label).join("|");
    expect(labels).not.toMatch(/Easy pace|Strides/);
    const run = running?.provides.item_types[0];
    expect(run?.fields.find((f) => f.key === "type")?.kind).toEqual({ choice: ["easy", "tempo", "intervals", "long"] });
    expect(running?.provides.extensions).toEqual([
      expect.objectContaining({
        id: "demo-running/prep",
        applies_to: ["demo-running/run"],
        fields: [
          expect.objectContaining({ key: "warmup", kind: { number: { unit: "min", min: 0, max: 120, step: 1 } } }),
          expect.objectContaining({ key: "cooldown", kind: { number: { unit: "min", min: 0, max: 120, step: 1 } } }),
        ],
      }),
    ]);
    expect(running?.reads).toEqual(["demo-running/run", "core-sleep/night", "core/event", "core/block"]);
  });

  it("offers a couple of overhead presets in the setting", async () => {
    const api = createDemoApi();
    const settings = await api.pluginSettings("core-overhead");
    expect(settings.find((f) => f.key === "presets")?.value).toHaveProperty("rows");
    expect(presetsFromSettings(settings).map((p) => p.name)).toEqual(["gym", "run"]);
  });

  it("reports the sleep and running stats of the week in the design's format", async () => {
    const api = createDemoApi();
    const { stats } = await api.pluginState();
    const lines = Object.fromEntries(stats.flatMap((s) => s.stats.map((l) => [l.label, l.value])));
    // Three logged nights (6h 55m, 6h 55m, 7h 25m...) against the planned 7h 30m / 8h nights.
    expect(lines["Sleep, avg"]).toMatch(/^\d+h( \d+m)? \/ \d+h( \d+m)?$/);
    expect(lines.Running).toBe("6.2 / 27 km");
  });

  it("refuses a value outside the manifest's bounds or options, and stores nothing", async () => {
    const api = createDemoApi();
    await expect(api.setPluginField({ item_id: "tue-run", date: "2026-10-13", plugin: "demo-running", key: "effort", phase: "actual" }, { number: 11 })).rejects.toMatchObject({
      code: "invalid",
    });
    await expect(api.setPluginField({ item_id: "tue-run", date: "2026-10-13", plugin: "demo-running", key: "type", phase: "plan" }, { choice: "sprint" })).rejects.toMatchObject({
      code: "invalid",
    });
    expect(await api.nextUndoLabel()).toBeNull();
  });

  it("refuses an actual on a series without a day, and stores nothing", async () => {
    const api = createDemoApi();
    const id = await api.createItem({
      type_id: "demo-running/run", title: "Jog", date: "2026-10-12", start_min: 420, dur_min: 30, recur: "weekly",
    });
    await api.setPluginField({ item_id: id, date: null, plugin: "demo-running", key: "distance", phase: "plan" }, { number: 5 });
    const label = await api.nextUndoLabel();
    await expect(api.setPluginField({ item_id: id, date: null, plugin: "demo-running", key: "distance", phase: "actual" }, { number: 5 })).rejects.toMatchObject({
      code: "invalid",
    });
    expect(await api.nextUndoLabel()).toBe(label);
    // A one-off keeps accepting it, and a series takes it on a day.
    await api.setPluginField({ item_id: "tue-run", date: null, plugin: "demo-running", key: "effort", phase: "actual" }, { number: 3 });
    await api.setPluginField({ item_id: id, date: "2026-10-19", plugin: "demo-running", key: "distance", phase: "actual" }, { number: 5 });
  });

  it("validates the presets setting", async () => {
    const api = createDemoApi();
    // The old text form no longer fits the setting.
    await expect(api.setPluginSetting("core-overhead", "presets", { text: "[]" })).rejects.toMatchObject({ code: "invalid" });
    // Names differ by more than case, and are not blank or padded.
    const rows = (...names: string[]) => ({ rows: names.map((name) => ({ name: { text: name } })) });
    for (const bad of [rows("gym", "GYM"), rows(" "), rows(" gym")]) {
      await expect(api.setPluginSetting("core-overhead", "presets", bad)).rejects.toMatchObject({ code: "invalid" });
    }
    await api.setPluginSetting("core-overhead", "presets", { rows: [] });
    expect((await api.pluginSettings("core-overhead"))[0]?.value).toEqual({ rows: [] });
  });

  it("moves the overhead with edited steps and undoes the write", async () => {
    const demo = createDemo();
    const { api } = demo;
    const steps = { segments: [{ label: "Warm-up", minutes: 25 }] };
    await api.setPluginField({ item_id: "tue-run", date: "2026-10-13", plugin: "core-overhead", key: "before", phase: "plan" }, steps);
    expect(await api.nextUndoLabel()).toMatch(/Changed before/);
    const entry = (await api.pluginState()).occupancy?.items.find((i) => i.item_id === "tue-run");
    expect(entry?.attachments[0]).toMatchObject({ label: "Warm-up", span: { start: 425, end: 450 } });
    await api.undo();
    const back = (await api.pluginState()).occupancy?.items.find((i) => i.item_id === "tue-run");
    expect(back?.attachments[0]).toMatchObject({ label: "Warm-up", span: { start: 440, end: 450 } });
    await tick();
  });

  it("keeps the plan fields of an accepted ghost run", async () => {
    const api = createDemoApi();
    const accepted = await api.acceptProposal("demo-running", "run:2026-10-16", null);
    const data = await api.pluginFields(accepted.item_id, "2026-10-16");
    expect(data[0]?.plan).toContainEqual({ key: "distance", value: { number: 8 } });
  });

  it("times a ghost run, and the run accepted from it, from its warm-up and cool-down fields (D39)", async () => {
    const demo = createDemo();
    const { api } = demo;
    const entryOf = async (match: (i: { item_id: string | null; proposal: { key: string } | null }) => boolean) =>
      (await api.pluginState()).occupancy?.items.find(match);
    const ghost = await entryOf((i) => i.proposal?.key === "run:2026-10-16");
    expect(ghost?.attachments).toEqual([
      expect.objectContaining({ plugin: "demo-running", extension: "demo-running/prep", label: "Warm-up", span: { start: 440, end: 450 } }),
      expect.objectContaining({ label: "Cool-down", span: { start: 500, end: 525 } }),
    ]);
    expect(ghost?.occupied).toEqual({ start: 440, end: 525 });
    const accepted = await api.acceptProposal("demo-running", "run:2026-10-16", null);
    const stored = await entryOf((i) => i.item_id === accepted.item_id);
    expect(stored?.attachments.map((a) => [a.label, a.span.start, a.span.end])).toEqual([["Warm-up", 440, 450], ["Cool-down", 500, 525]]);
  });

  it("keeps series-level values apart from a day's own and clears them one by one, undoably", async () => {
    const api = createDemoApi();
    const steps = { segments: [{ label: "Quick", minutes: 5 }] };
    await api.setPluginField({ item_id: "tue-run", date: "2026-10-13", plugin: "core-overhead", key: "before", phase: "plan" }, steps);
    const before = (data: Awaited<ReturnType<typeof api.pluginFields>>) =>
      data.find((d) => d.plugin === "core-overhead")?.plan.find((f) => f.key === "before")?.value;
    expect(before(await api.pluginFields("tue-run", "2026-10-13"))).toEqual(steps);
    // The one-off's write is its own day's, and the series-level read is the inherited base.
    await api.clearPluginField({ item_id: "tue-run", date: "2026-10-13", plugin: "core-overhead", key: "before", phase: "plan" });
    expect(before(await api.pluginFields("tue-run", "2026-10-13"))).toBeUndefined();
    expect(await api.nextUndoLabel()).toMatch(/Cleared before/);
    await api.undo();
    expect(before(await api.pluginFields("tue-run", "2026-10-13"))).toEqual(steps);
    // Clearing what is not stored leaves no undo step.
    const label = await api.nextUndoLabel();
    await api.clearPluginField({ item_id: "tue-run", date: "2026-10-13", plugin: "core-overhead", key: "after", phase: "actual" });
    expect(await api.nextUndoLabel()).toBe(label);
    await expect(api.clearPluginField({ item_id: "tue-run", date: null, plugin: "core-overhead", key: "nope", phase: "plan" })).rejects.toMatchObject({ code: "invalid" });
  });
});
