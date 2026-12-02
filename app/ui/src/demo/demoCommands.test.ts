import { describe, expect, it } from "vitest";
import { ApiError } from "../lib/api";
import { createDemoApi } from "./demoApi";

const LEVELS = "demo-geometry/levels";
const count = async (api = createDemoApi()) => (await api.listCollectionEntries(LEVELS)).length;

describe("the demo's plugin commands", () => {
  it("lists the commands on the plugin that provides them, as plugins/geometry-dash does", async () => {
    const gd = (await createDemoApi().listPlugins()).find((p) => p.id === "demo-geometry");
    expect(gd?.provides.commands).toEqual([
      { id: "set_current_level", label: "Make this the current level", keywords: ["level", "current", "practice"], target: "item" },
    ]);
  });

  const friday = { item_id: "fri-gd", date: "2026-10-16" };

  it("refuses a paused plugin like the backend, and works once it is retried", async () => {
    const api = createDemoApi();
    await expect(api.previewCommand("demo-geometry", "set_current_level", friday)).rejects.toMatchObject({ code: "invalid" });
    await expect(api.previewCommand("demo-geometry", "nope", null)).rejects.toMatchObject({ code: "not_found" });
    await expect(api.previewCommand("ghost", "set_current_level", null)).rejects.toBeInstanceOf(ApiError);
    await api.reEnablePlugin("demo-geometry");
    // The session's last level is the one of its last run.
    const seen = await api.previewCommand("demo-geometry", "set_current_level", friday);
    expect(seen.summary).toBe("Make Sonic Wave the current level");
    // A session needs to be selected.
    await expect(api.previewCommand("demo-geometry", "set_current_level", null)).rejects.toMatchObject({ code: "invalid" });
  });

  it("runs as one undo step labelled with the command, and asks again when the data changed", async () => {
    const api = createDemoApi();
    await api.reEnablePlugin("demo-geometry");
    const seen = await api.previewCommand("demo-geometry", "set_current_level", friday);
    const done = await api.runCommand("demo-geometry", "set_current_level", friday, seen.token);
    expect(done).toMatchObject({ summary: seen.summary, edits: 1, rerun: false });
    expect((await api.pluginSettings("demo-geometry")).find((f) => f.key === "current_level")?.value).toEqual({ ref: "lvl-sonic-wave" });
    expect(await api.nextUndoLabel()).toBe("Make this the current level");

    const again = await api.previewCommand("demo-geometry", "set_current_level", friday);
    await api.putCollectionEntry(LEVELS, null, [{ key: "name", value: { text: "Mine" } }]);
    const rerun = await api.runCommand("demo-geometry", "set_current_level", friday, again.token);
    expect(rerun.rerun).toBe(true);

    await api.undo();
    await api.undo();
    await api.undo();
    expect((await api.pluginSettings("demo-geometry")).find((f) => f.key === "current_level")).toBeUndefined();
    expect(await count(api)).toBe(3);
  });
});

describe("the demo's plugin parser", () => {
  it("is asked only for its slash names and only while the plugin runs", async () => {
    const api = createDemoApi();
    const titles = async (text: string) => (await api.parseReadings(text, "2026-10-14")).map((r) => r.title);
    // Paused: the plugin has no commands, so its names are unknown and the line is an event.
    expect(await titles("/level Bloodbath")).toEqual(["/level Bloodbath"]);
    expect((await api.slashCommands()).map((c) => c.name)).not.toContain("gd");
    await api.reEnablePlugin("demo-geometry");
    expect((await api.slashCommands()).find((c) => c.name === "gd")?.aliases).toEqual(["practice", "demo-geometry/practice", "level"]);
    // Plain text never asks a plugin, whatever the words.
    expect(await titles("gym 6pm")).toEqual(["Gym"]);
    expect(await titles("level Bloodbath")).toEqual(["Level Bloodbath"]);
    // The keyword and the type's names ask it; the core's own reading of the line follows.
    expect(await titles("/gd Bloodbath")).toEqual(["Practise Bloodbath", "Bloodbath"]);
    const readings = await api.parseReadings("/level Bloodbath 6pm", "2026-10-14");
    expect(readings[0]).toMatchObject({
      title: "Practise Bloodbath",
      plugin: "demo-geometry",
      summary: "GD session: Bloodbath",
      plan: [{ key: "level", value: { ref: "lvl-bloodbath" } }],
      start_min: 18 * 60,
    });
    expect(readings[1]).toMatchObject({ type_id: "demo-geometry/practice", title: "Bloodbath" });
    expect(readings[1]?.plugin ?? null).toBeNull();
  });

  it("creates the item with the plan fields of an accepted reading", async () => {
    const api = createDemoApi();
    await api.reEnablePlugin("demo-geometry");
    const [chosen] = await api.parseReadings("/level Sonic Wave", "2026-10-14");
    const { id } = await api.quickAdd(chosen as NonNullable<typeof chosen>);
    const fields = await api.pluginFields(id, "2026-10-14");
    expect(fields).toEqual([{ plugin: "demo-geometry", plan: [{ key: "level", value: { ref: "lvl-sonic-wave" } }], actual: [] }]);
  });

  it("takes the level from the words the core left, not from dates and times", async () => {
    const api = createDemoApi();
    await api.reEnablePlugin("demo-geometry");
    const [chosen] = await api.parseReadings("/level Bloodbath tue 6pm 45m", "2026-10-14");
    expect(chosen).toMatchObject({ plugin: "demo-geometry", plan: [{ key: "level", value: { ref: "lvl-bloodbath" } }], date: "2026-10-20" });
  });

  it("refuses a reading of a type the plugin does not have, or a field it does not declare", async () => {
    const api = createDemoApi();
    await api.reEnablePlugin("demo-geometry");
    const [chosen] = await api.parseReadings("/level Bloodbath", "2026-10-14");
    const reading = chosen as NonNullable<typeof chosen>;
    await expect(api.quickAdd({ ...reading, type_id: "core/event" })).rejects.toMatchObject({ code: "invalid" });
    await expect(api.quickAdd({ ...reading, plan: [{ key: "colour", value: { text: "red" } }] })).rejects.toMatchObject({ code: "invalid" });
    await expect(api.quickAdd({ ...reading, plugin: "ghost" })).rejects.toBeInstanceOf(ApiError);
    expect(await api.nextUndoLabel()).toBeNull();
  });
});
