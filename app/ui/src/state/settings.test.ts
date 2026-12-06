import { createRoot, createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { EMPTY_PLUGIN_STATE, type PluginState } from "../lib/pluginState";
import { createFakeApi } from "../test/fakeApi";
import { tick } from "../test/async";
import { createHideStale } from "./hideStale";
import { createSettings } from "./settings";

describe("createSettings", () => {
  it("reads the files that did not load again when an update arrives while the screen is open (the folder loads after start)", async () => {
    const unloadedPlugins = vi.fn(async () => ({ folder: "/plugins", files: [] }));
    const api = { ...createFakeApi(), unloadedPlugins };
    await createRoot(async (dispose) => {
      const [state, setState] = createSignal<PluginState>(EMPTY_PLUGIN_STATE);
      const plugins = { state, refresh: vi.fn(async () => {}), staleGhosts: () => 0, pluginWarnings: () => [] };
      const settings = createSettings(
        api,
        plugins,
        createHideStale(null),
        {} as never,
        {} as never,
      );
      await tick();
      // An update while the screen is closed costs nothing.
      setState({ ...state(), revision: 1 });
      await tick();
      expect(unloadedPlugins).not.toHaveBeenCalled();

      settings.show();
      await tick();
      expect(unloadedPlugins).toHaveBeenCalledTimes(1);

      setState({ ...state(), revision: 2 });
      await tick();
      expect(unloadedPlugins).toHaveBeenCalledTimes(2);
      dispose();
    });
  });
});
