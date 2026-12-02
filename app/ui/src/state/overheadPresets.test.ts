import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { type Api, ApiError, type FieldValue } from "../lib/api";
import { presetsFromSettings, presetsValue } from "../lib/presets";
import { createFakeApi } from "../test/fakeApi";
import { createPresets } from "./overheadPresets";

const gymPreset = { name: "gym", before: [{ label: "Pack bag", minutes: 10 }], after: [] };
/** The old text form (D27), which is no longer read (D70). */
const text = JSON.stringify([gymPreset]);
/** The rows form. */
const gymRows = presetsValue([gymPreset]);

async function setup(settings: () => Promise<{ key: string; value: FieldValue }[]>, set = vi.fn<Api["setPluginSetting"]>(async () => {})) {
  const api = createFakeApi({ overrides: { pluginSettings: settings, setPluginSetting: set } });
  return { presets: createRoot(() => createPresets(api)), set };
}

describe("createPresets", () => {
  it("reads the presets of the core-overhead setting from its rows", async () => {
    const { presets } = await setup(async () => [{ key: "presets", value: gymRows }]);
    await presets.refresh();
    expect(presets.list()).toEqual([gymPreset]);
  });

  it("offers none for the old text, text that is not presets, or when the plugin cannot answer", async () => {
    const old = await setup(async () => [{ key: "presets", value: { text } }]);
    await old.presets.refresh();
    expect(old.presets.list()).toEqual([]);
    const bad = await setup(async () => [{ key: "presets", value: { text: "[{" } }]);
    await bad.presets.refresh();
    expect(bad.presets.list()).toEqual([]);
    const missing = await setup(async () => {
      throw new ApiError("not_found", "no plugin");
    });
    await missing.presets.refresh();
    expect(missing.presets.list()).toEqual([]);
  });

  it("saves the chain as a preset through the setting and reads it back", async () => {
    let stored: FieldValue = gymRows;
    const { presets, set } = await setup(
      async () => [{ key: "presets", value: stored }],
      vi.fn<Api["setPluginSetting"]>(async (_plugin, _key, value) => {
        stored = value;
      }),
    );
    await presets.refresh();
    expect(await presets.save(" run ", [{ label: "Warm-up", minutes: 10 }], [{ label: "Shower", minutes: 15 }])).toBeNull();
    expect(set).toHaveBeenCalledWith("core-overhead", "presets", stored);
    expect(presetsFromSettings([{ key: "presets", value: stored }]).map((p) => p.name)).toEqual(["gym", "run"]);
    expect(presets.list().map((p) => p.name)).toEqual(["gym", "run"]);
    // The same name replaces the preset in its place.
    await presets.save("gym", [], []);
    expect(presets.list().map((p) => [p.name, p.before.length])).toEqual([["gym", 0], ["run", 1]]);
  });

  it("normalises the name like the prototype: lower case, spaces to dashes, so it works as a +token", async () => {
    let stored: FieldValue = { rows: [] };
    const { presets } = await setup(
      async () => [{ key: "presets", value: stored }],
      vi.fn<Api["setPluginSetting"]>(async (_plugin, _key, value) => {
        stored = value;
      }),
    );
    expect(await presets.save("  Long   Run Prep ", [{ label: "Warm-up", minutes: 10 }], [])).toBeNull();
    expect(presets.list().map((p) => p.name)).toEqual(["long-run-prep"]);
    // The same name typed another way replaces it.
    await presets.save("LONG RUN prep", [], []);
    expect(presets.list().map((p) => [p.name, p.before.length])).toEqual([["long-run-prep", 0]]);
  });

  it("refuses a blank name without writing, and returns the backend's refusal", async () => {
    const { presets, set } = await setup(async () => []);
    expect(await presets.save("  ", [], [])).toBe("Name the preset.");
    expect(set).not.toHaveBeenCalled();
    set.mockRejectedValueOnce(new ApiError("invalid", "the presets are not valid: nope"));
    expect(await presets.save("x", [], [])).toBe("the presets are not valid: nope");
  });

  it("adds to what is stored when it saves, not to what was read earlier", async () => {
    let stored: FieldValue = gymRows;
    const { presets, set } = await setup(
      async () => [{ key: "presets", value: stored }],
      vi.fn<Api["setPluginSetting"]>(async (_p, _k, value) => {
        stored = value;
      }),
    );
    await presets.refresh();
    // Another window saved a preset meanwhile.
    stored = presetsValue([gymPreset, { name: "walk", before: [], after: [] }]);
    expect(await presets.save("run", [], [])).toBeNull();
    expect(set).toHaveBeenCalledTimes(1);
    expect(presetsFromSettings([{ key: "presets", value: stored }]).map((p) => p.name)).toEqual(["gym", "walk", "run"]);
  });

  it("saves rows over an old text value, which is no longer read", async () => {
    const { presets, set } = await setup(async () => [{ key: "presets", value: { text } }]);
    expect(await presets.save("run", [], [])).toBeNull();
    const written = set.mock.calls[0]?.[2];
    expect(written && "rows" in written ? presetsFromSettings([{ key: "presets", value: written }]).map((p) => p.name) : null).toEqual(["run"]);
  });

  it("writes nothing when the stored presets cannot be read", async () => {
    let down = false;
    const { presets, set } = await setup(async () => {
      if (down) throw new ApiError("internal", "gone");
      return [{ key: "presets", value: gymRows }];
    });
    await presets.refresh();
    down = true;
    expect(await presets.save("run", [], [])).toMatch(/could not be read, so nothing was saved: gone/);
    expect(set).not.toHaveBeenCalled();
  });
});
