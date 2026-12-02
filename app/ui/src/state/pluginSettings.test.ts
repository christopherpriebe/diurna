import { createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { tick } from "../test/async";
import { createPluginSettings } from "./pluginSettings";

describe("createPluginSettings", () => {
  it("reads the settings again only for another plugin, not when the selected plugin object is replaced", async () => {
    const pluginSettings = vi.fn(async (id: string) => [{ key: "k", value: { text: id } }]);
    const api = { pluginSettings, setPluginSetting: vi.fn(), clearPluginSetting: vi.fn() };
    await createRoot(async (dispose) => {
      const [version, setVersion] = createSignal(0);
      const [id, setId] = createSignal("a");
      // Like the selection of the Settings screen: it notifies on every plugin update, though the id is the same.
      const settings = createPluginSettings(api, () => (version(), { id: id(), version: "1.0.0" }));
      await tick();
      expect(settings.valueOf("k")).toEqual({ text: "a" });
      setVersion(1);
      await tick();
      expect(pluginSettings).toHaveBeenCalledTimes(1);
      expect(settings.valueOf("k")).toEqual({ text: "a" });
      setId("b");
      await tick();
      expect(pluginSettings).toHaveBeenCalledTimes(2);
      expect(settings.valueOf("k")).toEqual({ text: "b" });
      dispose();
    });
  });

  it("reads them again for a new version of the selected plugin", async () => {
    const pluginSettings = vi.fn(async (id: string) => [{ key: "k", value: { text: id } }]);
    const api = { pluginSettings, setPluginSetting: vi.fn(), clearPluginSetting: vi.fn() };
    await createRoot(async (dispose) => {
      const [version, setVersion] = createSignal("1.0.0");
      const settings = createPluginSettings(api, () => ({ id: "a", version: version() }));
      await tick();
      expect(pluginSettings).toHaveBeenCalledTimes(1);
      setVersion("1.1.0");
      await tick();
      expect(pluginSettings).toHaveBeenCalledTimes(2);
      expect(settings.valueOf("k")).toEqual({ text: "a" });
      dispose();
    });
  });
});
