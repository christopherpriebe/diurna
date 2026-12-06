import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import { ApiError, type InstalledPlugin, type UnloadedList, type UnloadedPlugin } from "../lib/api";
import { makePlugin } from "../test/fixtures";
import { createPluginLogs } from "./pluginLogs";
import { createPluginManage, installedMessage } from "./pluginManage";

const installed = (replaced: string | null, version = "0.2.0"): InstalledPlugin => ({
  plugin: makePlugin("running", "Running", { version }),
  replaced,
});

/** A manager over fakes, with the hooks recorded. */
function manage(api: Partial<Parameters<typeof createPluginManage>[0]> = {}) {
  const hooks = { refresh: vi.fn(async () => {}), onInstalled: vi.fn(), onUninstalled: vi.fn() };
  const fake = {
    installPlugin: vi.fn(async () => installed(null)),
    uninstallPlugin: vi.fn(async () => {}),
    setPluginEnabled: vi.fn(async () => {}),
    unloadedPlugins: vi.fn(async () => ({ folder: "/plugins", files: [] })),
    ...api,
  };
  return { ...createRoot(() => createPluginManage(fake, hooks)), hooks, fake };
}

describe("installedMessage", () => {
  it("says whether the plugin is new, replaced or the same version again", () => {
    expect(installedMessage(installed(null))).toBe("Installed Running 0.2.0.");
    expect(installedMessage(installed("0.1.0"))).toBe("Replaced Running 0.1.0 with 0.2.0.");
    expect(installedMessage(installed("0.2.0"))).toBe("Reinstalled Running 0.2.0.");
  });
});

/** A file that did not load. */
const broken = (file: string): UnloadedPlugin => ({ file, kind: "broken", id: null, reason: "not a valid plugin" });

describe("reading the files that did not load", () => {
  it("keeps the answer to the latest request when an older one arrives after it", async () => {
    const answers: ((value: UnloadedList) => void)[] = [];
    const m = manage({ unloadedPlugins: vi.fn(() => new Promise<UnloadedList>((resolve) => answers.push(resolve))) });
    const first = m.reloadUnloaded();
    const second = m.reloadUnloaded();
    answers[1]?.({ folder: "/new", files: [broken("new.wasm")] });
    await second;
    answers[0]?.({ folder: "/old", files: [] });
    await first;
    expect(m.folder()).toBe("/new");
    expect(m.unloaded().map((u) => u.file)).toEqual(["new.wasm"]);
  });

  it("a failed read keeps the list that was held, and an older failure does not cancel a newer answer", async () => {
    let call = 0;
    const m = manage({
      unloadedPlugins: vi.fn(async () => {
        if (++call === 1) throw new Error("busy");
        return { folder: "/plugins", files: [broken("a.wasm")] };
      }),
    });
    await m.reloadUnloaded();
    expect(m.unloaded()).toEqual([]);
    await m.reloadUnloaded();
    expect(m.unloaded().map((u) => u.file)).toEqual(["a.wasm"]);
  });
});

describe("installing", () => {
  it("sends the trimmed path, reads the state again, selects the plugin and clears the field", async () => {
    const m = manage();
    m.setPath("  /tmp/running.wasm ");
    await m.install();
    expect(m.fake.installPlugin).toHaveBeenCalledWith("/tmp/running.wasm");
    expect(m.hooks.refresh).toHaveBeenCalledTimes(1);
    expect(m.fake.unloadedPlugins).toHaveBeenCalledTimes(1);
    expect(m.hooks.onInstalled).toHaveBeenCalledWith("running");
    expect(m.installed()).toBe("Installed Running 0.2.0.");
    expect(m.path()).toBe("");
    expect(m.installError()).toBeNull();
  });

  it("does nothing for an empty path", async () => {
    const m = manage();
    m.setPath("   ");
    await m.install();
    expect(m.fake.installPlugin).not.toHaveBeenCalled();
  });

  it("keeps the path and shows the reason when the backend refuses the file", async () => {
    const m = manage({
      installPlugin: vi.fn(async () => {
        throw new ApiError("invalid", "not a valid plugin: not a valid WASM component");
      }),
    });
    m.setPath("/tmp/junk.wasm");
    await m.install();
    expect(m.installError()).toBe("not a valid plugin: not a valid WASM component");
    expect(m.path()).toBe("/tmp/junk.wasm");
    expect(m.hooks.onInstalled).not.toHaveBeenCalled();
    expect(m.installing()).toBe(false);
  });
});

describe("switching a plugin off", () => {
  it("sends the choice and reads the state again", async () => {
    const m = manage();
    await m.setEnabled("running", false);
    expect(m.fake.setPluginEnabled).toHaveBeenCalledWith("running", false);
    expect(m.hooks.refresh).toHaveBeenCalled();
    expect(m.toggleError()).toBeNull();
  });

  it("keeps the failure with its plugin", async () => {
    const m = manage({
      setPluginEnabled: vi.fn(async () => {
        throw new ApiError("not_found", "no plugin `x` is registered");
      }),
    });
    await m.setEnabled("x", true);
    expect(m.toggleError()).toEqual({ plugin: "x", message: "no plugin `x` is registered" });
    expect(m.toggling()).toBeNull();
  });
});

describe("uninstalling", () => {
  it("waits for the confirmation, and cancelling sends nothing", async () => {
    const m = manage();
    m.askUninstall("running");
    expect(m.confirming()).toBe("running");
    expect(m.fake.uninstallPlugin).not.toHaveBeenCalled();
    m.cancelUninstall();
    expect(m.confirming()).toBeNull();
    await m.confirmUninstall();
    expect(m.fake.uninstallPlugin).not.toHaveBeenCalled();
  });

  it("removes the plugin once confirmed and reads the state again", async () => {
    const m = manage();
    m.askUninstall("running");
    await m.confirmUninstall();
    expect(m.fake.uninstallPlugin).toHaveBeenCalledWith("running");
    expect(m.hooks.refresh).toHaveBeenCalled();
    expect(m.hooks.onUninstalled).toHaveBeenCalledWith("running");
    expect(m.confirming()).toBeNull();
  });

  it("keeps the question open and shows why when the backend refuses", async () => {
    const m = manage({
      uninstallPlugin: vi.fn(async () => {
        throw new ApiError("internal", "could not remove /plugins/running.wasm: permission denied");
      }),
    });
    m.askUninstall("running");
    await m.confirmUninstall();
    expect(m.uninstallError()?.message).toContain("permission denied");
    expect(m.confirming()).toBe("running");
    expect(m.hooks.onUninstalled).not.toHaveBeenCalled();
  });
});

describe("the plugin logs", () => {
  const line = (seq: number, message: string) => ({ seq, level: "info" as const, message, at_ms: null, hook: null, paused: false });

  it("reads the lines of the plugins asked for and keeps them when a later read fails", async () => {
    let fail = false;
    const logs = createRoot(() =>
      createPluginLogs({
        pluginLogs: vi.fn(async (plugin: string) => {
          if (fail) throw new ApiError("internal", "boom");
          return [line(1, `${plugin} says hi`)];
        }),
      }),
    );
    await logs.refresh(["a", "b"]);
    expect(logs.lines("a")[0]?.message).toBe("a says hi");
    expect(logs.lines("c")).toEqual([]);
    fail = true;
    await logs.refresh(["a"]);
    expect(logs.lines("a")[0]?.message).toBe("a says hi");
  });

  it("opens the full log of one plugin, says why it cannot read it, and closes it", async () => {
    const logs = createRoot(() =>
      createPluginLogs({
        pluginLogs: vi.fn(async () => {
          throw new ApiError("not_found", "no plugin `a` is registered");
        }),
      }),
    );
    await logs.show("a");
    expect(logs.open()).toBe("a");
    expect(logs.error()).toBe("no plugin `a` is registered");
    expect(logs.loading()).toBe(false);
    logs.hide();
    expect(logs.open()).toBeNull();
    expect(logs.error()).toBeNull();
  });
});
