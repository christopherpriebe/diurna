import { describe, expect, it, vi } from "vitest";
import { DATA_EVENT, listenDataChanged, listenPluginsUpdate, PLUGINS_EVENT } from "./events";
import type { DataChanged, PluginsUpdate } from "./types";

const UPDATE: PluginsUpdate = {
  revision: 3,
  proposals: { added: [], updated: [], removed: [] },
  planned: ["core-sleep"],
  checked: ["core-sleep"],
  warnings: [],
  day_warnings: [],
  plugin_warnings: [],
  stats: [],
  stale: [],
  stale_timing: [],
  occupancy: null,
  plugins: [],
};

describe("listenPluginsUpdate", () => {
  it("subscribes to the plugins:update event and passes the payload on", async () => {
    const unlisten = vi.fn();
    const subscribe = vi.fn().mockResolvedValue(unlisten);
    const handler = vi.fn();

    const stop = await listenPluginsUpdate(handler, subscribe);
    expect(subscribe).toHaveBeenCalledWith(PLUGINS_EVENT, expect.any(Function));
    expect(PLUGINS_EVENT).toBe("plugins:update");

    const callback = subscribe.mock.calls[0]?.[1] as (e: { payload: PluginsUpdate }) => void;
    callback({ payload: UPDATE });
    expect(handler).toHaveBeenCalledWith(UPDATE);

    stop();
    expect(unlisten).toHaveBeenCalledOnce();
  });
});

describe("listenDataChanged", () => {
  it("subscribes to the data:changed event and passes the payload on", async () => {
    const unlisten = vi.fn();
    const subscribe = vi.fn().mockResolvedValue(unlisten);
    const handler = vi.fn();

    const stop = await listenDataChanged(handler, subscribe);
    expect(subscribe).toHaveBeenCalledWith(DATA_EVENT, expect.any(Function));
    expect(DATA_EVENT).toBe("data:changed");

    const callback = subscribe.mock.calls[0]?.[1] as (e: { payload: DataChanged }) => void;
    callback({ payload: { newest_step: 42 } });
    expect(handler).toHaveBeenCalledWith({ newest_step: 42 });
    callback({ payload: { newest_step: null } });
    expect(handler).toHaveBeenLastCalledWith({ newest_step: null });

    stop();
    expect(unlisten).toHaveBeenCalledOnce();
  });
});
