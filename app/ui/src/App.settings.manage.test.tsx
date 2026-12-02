import { screen, waitFor, within } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError, type InstalledPlugin, type LogLine, type Plugin } from "./lib/api";
import { makePlugin } from "./test/fixtures";
import { pausedPlugin, renderSettings } from "./test/settingsApp";

beforeEach(() => localStorage.clear());

const running = makePlugin("running", "Running", { version: "0.3.1", call_micros: 4_000 });
const sleep = makePlugin("core-sleep", "Sleep", { builtin: true });
const at = new Date(2026, 9, 14, 14, 20, 5).getTime();

const failure = (seq: number, message: string, paused = false): LogLine => ({
  seq,
  level: paused ? "error" : "warn",
  message,
  at_ms: at + seq * 1000,
  hook: "plan",
  paused,
});

describe("Install from file", () => {
  it("opens a form, sends the path, and shows the new plugin selected with what happened", async () => {
    let list: Plugin[] = [sleep];
    const installed: InstalledPlugin = { plugin: running, replaced: null };
    const installPlugin = vi.fn(async (_path: string) => {
      list = [running, sleep];
      return installed;
    });
    const { user } = await renderSettings({ plugins: () => list, overrides: { installPlugin } });
    expect(screen.queryByRole("form", { name: "Install a plugin" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Install from file…" }));
    const form = screen.getByRole("form", { name: "Install a plugin" });
    const install = within(form).getByRole("button", { name: "Install" });
    expect(install).toBeDisabled();
    await user.type(within(form).getByLabelText("Plugin file"), "/Users/me/running.wasm");
    await user.click(install);

    expect(installPlugin).toHaveBeenCalledWith("/Users/me/running.wasm");
    expect(await screen.findByRole("status")).toHaveTextContent("Installed Running 0.3.1.");
    expect(await screen.findByRole("button", { name: /Running/ })).toBeInTheDocument();
    expect(screen.getByRole("complementary")).toHaveAccessibleName("Running details");
    expect(within(form).getByLabelText("Plugin file")).toHaveValue("");
  });

  it("shows why a file was refused and keeps what was typed", async () => {
    const installPlugin = vi.fn(async () => {
      throw new ApiError("invalid", "not a valid plugin: the plugin imports interfaces plugins may not use: wasi:filesystem/types");
    });
    const { user } = await renderSettings({ plugins: [sleep], overrides: { installPlugin } });
    await user.click(screen.getByRole("button", { name: "Install from file…" }));
    await user.type(screen.getByLabelText("Plugin file"), "/tmp/bad.wasm{Enter}");
    expect(await screen.findByRole("alert")).toHaveTextContent(/wasi:filesystem/);
    expect(screen.getByLabelText("Plugin file")).toHaveValue("/tmp/bad.wasm");
    expect(screen.getByLabelText("Plugin file")).toHaveAttribute("aria-invalid", "true");
  });
});

describe("the switches", () => {
  it("puts one on every row, built-ins included, named after the plugin", async () => {
    await renderSettings({ plugins: [running, sleep] });
    const names = screen.getAllByRole("switch").map((s) => s.getAttribute("aria-label"));
    expect(names).toEqual(["Run Running", "Run Sleep"]);
  });

  it("is a primary button in the header that opens the path field", async () => {
    const { user } = await renderSettings({ plugins: [running] });
    const button = screen.getByRole("button", { name: "Install from file…" });
    expect(button).toHaveClass("btn-primary");
    await user.click(button);
    expect(screen.getByLabelText("Plugin file")).toBeInTheDocument();
  });
});

describe("switching a plugin off", () => {
  it("turns the switch into a request, then shows the Off badge and no notice", async () => {
    let off = false;
    const setPluginEnabled = vi.fn(async (_id: string, enabled: boolean) => {
      off = !enabled;
    });
    const { user } = await renderSettings({
      plugins: () => [
        {
          ...pausedPlugin,
          enabled: !off,
          provides: {
            item_types: [{ id: "geometry-dash/practice", label: "Practice", color: "#000", layer: "block", default_minutes: 30, fields: [] }],
            extensions: [],
            collections: [], commands: [],
            settings: [],
          },
        },
        sleep,
      ],
      overrides: { setPluginEnabled },
    });
    expect(screen.getByRole("group", { name: "Geometry Dash problem" })).toBeInTheDocument();
    const toggle = screen.getByRole("switch", { name: "Run Geometry Dash" });
    expect(toggle).toBeChecked();
    expect(within(toggle.closest(".st-rowline") as HTMLElement).getByText("On")).toBeInTheDocument();

    await user.click(toggle);
    expect(setPluginEnabled).toHaveBeenCalledWith("geometry-dash", false);
    const row = await screen.findByRole("button", { name: /Geometry Dash/ });
    await waitFor(() => expect(within(row.closest(".st-rowline") as HTMLElement).getByText("Off")).toBeInTheDocument());
    // The switch says Off beside the row; the badge is in the detail panel, not twice in the row.
    expect(row.querySelector(".badge")).toBeNull();
    expect(within(screen.getByRole("complementary")).getByText("Off")).toHaveClass("badge");
    expect(screen.queryByRole("group", { name: "Geometry Dash problem" })).not.toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Run Geometry Dash" })).not.toBeChecked();
    expect(screen.getByRole("switch", { name: "Run Sleep" })).toBeChecked();
    // Its item types stay available, and the panel says so.
    expect(screen.getByText(/its item types stay available/)).toBeInTheDocument();
    // A plugin that is off needs no attention.
    expect(screen.queryByRole("img", { name: /need attention/ })).not.toBeInTheDocument();
  });

  it("keeps the focus on the switch while the change is in flight, and ignores another flip", async () => {
    let finish = () => {};
    const setPluginEnabled = vi.fn(
      (_id: string, _enabled: boolean) =>
        new Promise<void>((resolve) => {
          finish = resolve;
        }),
    );
    const { user } = await renderSettings({ plugins: [running, sleep], overrides: { setPluginEnabled } });
    const toggle = screen.getByRole("switch", { name: "Run Running" });
    await user.click(toggle);
    expect(toggle).toHaveFocus();
    expect(toggle).toHaveAttribute("aria-disabled", "true");
    expect(toggle).not.toBeDisabled();
    await user.click(screen.getByRole("switch", { name: "Run Sleep" }));
    expect(setPluginEnabled).toHaveBeenCalledTimes(1);
    finish();
    await waitFor(() => expect(toggle).not.toHaveAttribute("aria-disabled"));
  });

  it("says why a switch failed", async () => {
    const setPluginEnabled = vi.fn(async () => {
      throw new ApiError("not_found", "no plugin `running` is registered");
    });
    const { user } = await renderSettings({ plugins: [running], overrides: { setPluginEnabled } });
    await user.click(screen.getByRole("switch", { name: "Run Running" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not switch Running off: no plugin `running` is registered");
    expect(screen.getByRole("switch", { name: "Run Running" })).toBeChecked();
  });
});

describe("Uninstall", () => {
  it("asks first, then removes the plugin and the detail moves on", async () => {
    let list: Plugin[] = [running, sleep];
    const uninstallPlugin = vi.fn(async (_id: string) => {
      list = [sleep];
    });
    const { user } = await renderSettings({ plugins: () => list, overrides: { uninstallPlugin } });

    await user.click(screen.getByRole("button", { name: "Uninstall" }));
    const confirm = screen.getByRole("group", { name: "Uninstall Running" });
    expect(uninstallPlugin).not.toHaveBeenCalled();
    expect(within(confirm).getByText(/Your items and the data it stored stay/)).toBeInTheDocument();
    await user.click(within(confirm).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("group", { name: "Uninstall Running" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Uninstall" }));
    await user.click(within(screen.getByRole("group", { name: "Uninstall Running" })).getByRole("button", { name: "Uninstall Running" }));
    expect(uninstallPlugin).toHaveBeenCalledWith("running");
    await waitFor(() => expect(screen.queryByRole("button", { name: /Running/ })).not.toBeInTheDocument());
    expect(screen.getByRole("complementary")).toHaveAccessibleName("Sleep details");
  });
});

describe("the uninstall question", () => {
  it("takes the focus, is closed by Escape without leaving Settings, and gives the focus back", async () => {
    const { user } = await renderSettings({ plugins: [running, sleep] });
    const trigger = screen.getByRole("button", { name: "Uninstall" });
    await user.click(trigger);
    expect(screen.getByRole("button", { name: "Uninstall Running" })).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("group", { name: "Uninstall Running" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Plugins" })).toBeInTheDocument();
    expect(trigger).toHaveFocus();

    await user.click(trigger);
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(trigger).toHaveFocus();
  });
});

describe("the log", () => {
  const lines = [failure(1, "out of fuel (1)"), failure(2, "out of fuel (2)"), failure(3, "out of fuel (3)"), failure(4, "out of fuel (4)", true)];

  it("shows the latest three lines in the notice of a degraded plugin", async () => {
    await renderSettings({ plugins: [pausedPlugin, sleep], overrides: { pluginLogs: async () => lines } });
    const notice = screen.getByRole("group", { name: "Geometry Dash problem" });
    const recent = await within(notice).findByRole("list", { name: "Recent log" });
    const items = within(recent).getAllByRole("listitem").map((li) => li.textContent);
    expect(items).toEqual(["14:20:07 plan: out of fuel (2)", "14:20:08 plan: out of fuel (3)", "14:20:09 plan: out of fuel (4) · paused"]);
    expect(within(notice).queryByLabelText("Last error")).not.toBeInTheDocument();
  });

  it("falls back to the last error while the log has nothing", async () => {
    await renderSettings({ plugins: [pausedPlugin, sleep] });
    expect(within(screen.getByRole("group", { name: "Geometry Dash problem" })).getByLabelText("Last error")).toBeInTheDocument();
  });

  it("opens the whole log from Full log, and from View log of any plugin", async () => {
    const pluginLogs = vi.fn(async (id: string) => (id === "geometry-dash" ? lines : [{ ...failure(9, "tick"), hook: null, level: "info" as const }]));
    const { user } = await renderSettings({ plugins: [running, pausedPlugin, sleep], overrides: { pluginLogs } });
    await user.click(within(screen.getByRole("group", { name: "Geometry Dash problem" })).getByRole("button", { name: "Full log" }));

    expect(screen.getByRole("complementary")).toHaveAccessibleName("Geometry Dash details");
    const full = await screen.findByRole("list", { name: "Log lines" });
    expect(within(full).getAllByRole("listitem")).toHaveLength(4);
    await user.click(screen.getByRole("button", { name: "Hide log" }));
    expect(screen.queryByRole("list", { name: "Log lines" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Sleep/ }));
    await user.click(screen.getByRole("button", { name: "View log" }));
    expect(await screen.findByRole("list", { name: "Log lines" })).toHaveTextContent("14:20:14 info tick");
  });

  it("says when a plugin has logged nothing, and when the log could not be read", async () => {
    const { user } = await renderSettings({ plugins: [running] });
    await user.click(screen.getByRole("button", { name: "View log" }));
    expect(await screen.findByText("Nothing logged yet.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Hide log" }));
  });

  it("shows the reason when the log cannot be read", async () => {
    const pluginLogs = vi.fn(async () => {
      throw new ApiError("internal", "the host is busy");
    });
    const { user } = await renderSettings({ plugins: [running], overrides: { pluginLogs } });
    await user.click(screen.getByRole("button", { name: "View log" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not read the log: the host is busy");
  });
});

describe("files that did not load", () => {
  it("lists a broken file and a duplicate with their reasons, apart from the plugins", async () => {
    await renderSettings({
      plugins: [running, sleep],
      overrides: {
        unloadedPlugins: async () => ({
          folder: "/plugins",
          files: [
            { file: "junk.wasm", kind: "broken", id: null, reason: "not a valid WASM component: unexpected end-of-file" },
            { file: "a-copy.wasm", kind: "duplicate", id: "running", reason: "It provides `running` like running.wasm, which is loaded instead." },
          ],
        }),
      },
    });
    expect(await screen.findByText("/plugins")).toBeInTheDocument();
    expect(screen.getByText(/Delete the file from/)).toBeInTheDocument();
    const list = await screen.findByRole("list", { name: "Plugin files that did not load" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows).toHaveLength(2);
    expect(within(rows[0] as HTMLElement).getByText("junk.wasm")).toBeInTheDocument();
    expect(within(rows[0] as HTMLElement).getByText(/unexpected end-of-file/)).toBeInTheDocument();
    expect(within(rows[0] as HTMLElement).getByText("Broken")).toHaveClass("badge-danger");
    expect(within(rows[1] as HTMLElement).getByText("Duplicate")).toHaveClass("badge-warning");
    expect(within(rows[1] as HTMLElement).getByText(/running.wasm, which is loaded instead/)).toBeInTheDocument();
    // They are not plugins: not in the installed list, not selectable.
    expect(within(screen.getByRole("list", { name: "Installed plugins" })).queryByText("junk.wasm")).not.toBeInTheDocument();
  });

  it("shows no heading when everything loaded", async () => {
    await renderSettings({ plugins: [running] });
    expect(screen.queryByText("Not loaded")).not.toBeInTheDocument();
  });
});
