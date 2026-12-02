import { describe, expect, it } from "vitest";
import { createDemoApi } from "./demoApi";
import { demoSlash } from "./slash";
import { seedState } from "./store";

describe("the demo's slash commands", () => {
  it("are built from the manifests of the plugins that run: built-ins first, then each plugin's types", async () => {
    const api = createDemoApi();
    const commands = await api.slashCommands();
    // The Geometry Dash plugin starts paused, so it has no commands.
    expect(commands.map((c) => c.name)).toEqual(["event", "block", "todo", "sleep", "run"]);
    expect(commands[1]).toMatchObject({ aliases: ["task"], kind: "type", type_id: "core/block", plugin: null, label: "Task block", description: "New Task block" });
    expect(commands[2]).toMatchObject({ kind: "todo", type_id: null, label: "Todo", description: "Add a todo: due fri !high 45m" });
    expect(commands[3]).toMatchObject({
      aliases: ["night", "core-sleep/night"],
      type_id: "core-sleep/night",
      plugin: "core-sleep",
      label: "Sleep",
      description: "New Sleep · Sleep",
      color: "#5A48C4",
    });
    expect(commands[4]).toMatchObject({ type_id: "demo-running/run", plugin: "demo-running", description: "New Run · Running" });
  });

  it("follow the plugins: healed ones appear, switched-off ones go", async () => {
    const api = createDemoApi();
    await api.reEnablePlugin("demo-geometry");
    const gd = (await api.slashCommands()).find((c) => c.name === "gd");
    expect(gd).toMatchObject({ aliases: ["practice", "demo-geometry/practice", "level"], label: "GD session", plugin: "demo-geometry" });
    await api.setPluginEnabled("core-sleep", false);
    expect((await api.slashCommands()).map((c) => c.name)).not.toContain("sleep");
    // The built-ins never vanish.
    expect((await api.slashCommands()).slice(0, 3).map((c) => c.name)).toEqual(["event", "block", "todo"]);
  });

  it("make /sleep an unknown command once its plugin is off", async () => {
    const api = createDemoApi();
    await api.setPluginEnabled("core-sleep", false);
    const [reading] = await api.parseReadings("/sleep 11pm", "2026-10-14");
    expect(reading).toMatchObject({ type_id: "core/event", warnings: ["No command /sleep; added as an event"] });
  });
});

describe("the demo's slash table", () => {
  it("marks /sleep as an entry whose plugin parses, and the other built-ins as not", () => {
    const { table } = demoSlash(seedState());
    expect(table.entries.map((e) => [e.name, e.parse])).toEqual([["event", false], ["block", false], ["todo", false], ["sleep", true], ["run", false]]);
  });
});

describe("/sleep in the demo reads the sleep settings", () => {
  const sleep = (api: ReturnType<typeof createDemoApi>, line: string, day = "2026-10-14") => api.parseReadings(line, day);

  it("starts at 23:00 for 8 hours when no setting is stored, and says so", async () => {
    const api = createDemoApi();
    const readings = await sleep(api, "/sleep");
    // The plugin's reading comes first (0.9 beats the core's 0.5), the core's after it.
    expect(readings[0]).toMatchObject({
      type_id: "core-sleep/night", plugin: "core-sleep", title: "Sleep", date: "2026-10-14", start_min: 1380, dur_min: 480, summary: "Bedtime 11pm, 8h target",
    });
    expect(readings[1]).toMatchObject({ type_id: "core-sleep/night", start_min: 1380 });
    expect(readings[1]?.plugin).toBeUndefined();
  });

  it("follows a changed bedtime and target", async () => {
    const api = createDemoApi();
    await api.setPluginSetting("core-sleep", "bedtime", { time: 22 * 60 + 30 });
    await api.setPluginSetting("core-sleep", "target", { duration: 7.5 * 3600 });
    expect((await sleep(api, "/sleep"))[0]).toMatchObject({ start_min: 1350, dur_min: 450, summary: "Bedtime 10:30pm, 7h 30m target" });
    // A bedtime after midnight is the one at the end of the night's date.
    await api.setPluginSetting("core-sleep", "bedtime", { time: 30 });
    expect((await sleep(api, "/sleep"))[0]).toMatchObject({ date: "2026-10-14", start_min: 1470, summary: "Bedtime 12:30am, 7h 30m target" });
    // Clearing the settings goes back to 23:00 and 8 hours.
    await api.clearPluginSetting("core-sleep", "bedtime");
    await api.clearPluginSetting("core-sleep", "target");
    expect((await sleep(api, "/sleep"))[0]).toMatchObject({ start_min: 1380, dur_min: 480 });
  });

  it("uses the weekend bedtime for a night that starts on a Friday or Saturday", async () => {
    const api = createDemoApi();
    await api.setPluginSetting("core-sleep", "weekend-bedtime", { time: 24 * 60 + 0 });
    // Wed 14th: the ordinary bedtime. Fri 16th and Sat 17th: the weekend one (midnight, 1440). Sun 18th: ordinary again.
    expect((await sleep(api, "/sleep", "2026-10-14"))[0]).toMatchObject({ start_min: 1380 });
    expect((await sleep(api, "/sleep", "2026-10-16"))[0]).toMatchObject({ date: "2026-10-16", start_min: 1440, summary: "Bedtime 12am, 8h target" });
    expect((await sleep(api, "/sleep", "2026-10-17"))[0]).toMatchObject({ start_min: 1440 });
    expect((await sleep(api, "/sleep", "2026-10-18"))[0]).toMatchObject({ start_min: 1380 });
    // A day typed with the command is the night's date.
    expect((await sleep(api, "/sleep fri", "2026-10-14"))[0]).toMatchObject({ date: "2026-10-16", start_min: 1440 });
  });

  it("keeps a typed length instead of the target, and words in the title", async () => {
    const api = createDemoApi();
    await api.setPluginSetting("core-sleep", "bedtime", { time: 22 * 60 });
    expect((await sleep(api, "/sleep 6h"))[0]).toMatchObject({ start_min: 1320, dur_min: 360, summary: "Bedtime 10pm, 6h" });
    expect((await sleep(api, "/sleep 90m early night"))[0]).toMatchObject({ title: "Early night", dur_min: 90, summary: "Bedtime 10pm, 1h 30m" });
  });

  it("adds nothing when a time is typed, so the core's reading stands", async () => {
    const api = createDemoApi();
    await api.setPluginSetting("core-sleep", "bedtime", { time: 22 * 60 });
    for (const line of ["/sleep 11pm", "/sleep 11pm 7am", "/sleep 10pm-6am", "/sleep 2am"]) {
      const readings = await sleep(api, line);
      expect(readings, line).toHaveLength(1);
      expect(readings[0]?.plugin, line).toBeUndefined();
    }
    expect((await sleep(api, "/sleep 11pm 6h"))[0]).toMatchObject({ start_min: 1380, dur_min: 360 });
  });

  it("is not asked once the plugin is off", async () => {
    const api = createDemoApi();
    await api.setPluginEnabled("core-sleep", false);
    expect((await sleep(api, "/sleep")).every((r) => r.plugin === undefined)).toBe(true);
  });

  it("adds the plugin's reading as a night at the bedtime", async () => {
    const api = createDemoApi();
    await api.setPluginSetting("core-sleep", "bedtime", { time: 22 * 60 });
    const [reading] = await sleep(api, "/sleep 7h", "2026-10-20");
    if (!reading) throw new Error("no reading");
    const { id } = await api.quickAdd(reading);
    expect(await api.getItem(id)).toMatchObject({ type_id: "core-sleep/night", date: "2026-10-20", start_min: 1320, dur_min: 420 });
  });
});
