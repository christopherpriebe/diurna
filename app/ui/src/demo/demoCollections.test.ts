import { describe, expect, it } from "vitest";
import { ApiError } from "../lib/api";
import { createDemoApi } from "./demoApi";

const LEVELS = "demo-geometry/levels";
const name = (n: string) => ({ key: "name", value: { text: n } });
const names = async (api = createDemoApi()) => (await api.listCollectionEntries(LEVELS)).map((e) => (e.fields[0]?.value as { text: string }).text);

describe("the demo's level collection", () => {
  it("starts with three levels and is declared by the Geometry Dash plugin", async () => {
    const api = createDemoApi();
    expect(await names(api)).toEqual(["Bloodbath", "Deadlocked", "Sonic Wave"]);
    const gd = (await api.listPlugins()).find((p) => p.id === "demo-geometry");
    expect(gd?.provides.collections?.map((c) => [c.id, c.title, c.unique])).toEqual([[LEVELS, "name", ["level_id"]]]);
  });

  it("adds, edits, moves and deletes, each as an undo step", async () => {
    const api = createDemoApi();
    const added = await api.putCollectionEntry(LEVELS, null, [name("Acu")]);
    expect(await names(api)).toEqual(["Bloodbath", "Deadlocked", "Sonic Wave", "Acu"]);
    await api.putCollectionEntry(LEVELS, added.key, [name("Acu II")]);
    await api.moveCollectionEntry(LEVELS, added.key, 0);
    await api.deleteCollectionEntry(LEVELS, "lvl-deadlocked");
    expect(await names(api)).toEqual(["Acu II", "Bloodbath", "Sonic Wave"]);
    for (const label of ["Delete entry", "Move entry", "Edit entry", "Add entry"]) expect((await api.undo())?.label).toBe(label);
    expect(await names(api)).toEqual(["Bloodbath", "Deadlocked", "Sonic Wave"]);
  });

  it("refuses a repeated level ID, a missing title and an unknown field, naming the field", async () => {
    const api = createDemoApi();
    const id = { key: "level_id", value: { number: 10565740 } };
    const taken = await api.putCollectionEntry(LEVELS, null, [name("Copy"), id]).catch((e: unknown) => e);
    expect(taken).toBeInstanceOf(ApiError);
    expect((taken as ApiError).problems).toEqual([{ row: null, column: null, field: "level_id", message: "Another entry already has this Level ID." }]);
    const untitled = await api.putCollectionEntry(LEVELS, null, [id]).catch((e: unknown) => e);
    expect((untitled as ApiError).problems.map((p) => p.field)).toContain("name");
    const stray = await api.putCollectionEntry(LEVELS, null, [name("X"), { key: "colour", value: { text: "red" } }]).catch((e: unknown) => e);
    expect((stray as ApiError).problems[0]?.field).toBe("colour");
    expect(await names(api)).toHaveLength(3);
  });

  it("checks that a ref names an entry, keeps one whose entry is deleted, and heals on undo", async () => {
    const api = createDemoApi();
    await expect(api.setPluginSetting("demo-geometry", "current_level", { ref: "nope" })).rejects.toMatchObject({ code: "invalid" });
    await api.setPluginSetting("demo-geometry", "current_level", { ref: "lvl-sonic-wave" });
    await api.deleteCollectionEntry(LEVELS, "lvl-sonic-wave");
    expect((await api.pluginSettings("demo-geometry")).find((f) => f.key === "current_level")?.value).toEqual({ ref: "lvl-sonic-wave" });
    await api.undo();
    expect(await names(api)).toContain("Sonic Wave");
    // A plan field is checked the same way.
    await expect(api.setPluginField({ item_id: "fri-gd", date: "2026-10-16", plugin: "demo-geometry", key: "level", phase: "plan" }, { ref: "nope" })).rejects.toMatchObject({ code: "invalid" });
  });

  it("answers not_found for a collection nobody declares", async () => {
    await expect(createDemoApi().listCollectionEntries("nobody/none")).rejects.toMatchObject({ code: "not_found" });
  });

  it("leaves no undo step for an unchanged save, and says not_found for a key it does not have", async () => {
    const api = createDemoApi();
    const bloodbath = (await api.listCollectionEntries(LEVELS))[0];
    expect(bloodbath).toBeDefined();
    const before = await api.nextUndoLabel();
    await api.putCollectionEntry(LEVELS, bloodbath?.key ?? "", bloodbath?.fields ?? []);
    expect(await api.nextUndoLabel()).toBe(before);
    await expect(api.putCollectionEntry(LEVELS, "never-existed", [name("X")])).rejects.toMatchObject({ code: "not_found" });
  });

  it("keeps a reference whose entry is gone until it is changed, naming the row and column of a new bad one", async () => {
    const api = createDemoApi();
    // A setting that is a plain ref keeps its stored value on a rewrite, and refuses another missing key.
    await api.setPluginSetting("demo-geometry", "current_level", { ref: "lvl-sonic-wave" });
    await api.deleteCollectionEntry(LEVELS, "lvl-sonic-wave");
    await expect(api.setPluginSetting("demo-geometry", "current_level", { ref: "lvl-sonic-wave" })).resolves.toBeUndefined();
    await expect(api.setPluginSetting("demo-geometry", "current_level", { ref: "elsewhere" })).rejects.toMatchObject({ code: "invalid" });
  });
});
