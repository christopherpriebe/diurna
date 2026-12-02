import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import pkg from "../package.json";
import { ApiError } from "./lib/api";
import { HIDE_STALE_KEY } from "./state/hideStale";
import { createFakeApi, emptyPluginsUpdate } from "./test/fakeApi";
import { renderApp } from "./test/renderApp";
import { makePlugin } from "./test/fixtures";
import { pausedPlugin, renderSettings, staleGhost } from "./test/settingsApp";

beforeEach(() => localStorage.clear());
afterEach(() => localStorage.clear());

const running = makePlugin("running", "Running", { version: "0.3.1", call_micros: 4_000 });
const partial = makePlugin("life", "Life in weeks", {
  health: { state: "degraded", error: "check() trapped", consecutive_failures: 1 },
});
const sleep = makePlugin("core-sleep", "Sleep", { builtin: true, call_micros: 3_100 });
const overhead = makePlugin("core-overhead", "Overhead", { builtin: true, call_micros: 300 });

describe("the Settings screen", () => {
  it("opens from the toolbar and from the comma key, and Escape returns to the calendar", async () => {
    const user = userEvent.setup();
    renderApp({ api: createFakeApi() });
    await user.click(await screen.findByRole("button", { name: "Settings" }));
    expect(screen.getByRole("heading", { name: "Plugins" })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "This week" })).not.toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("region", { name: "This week" })).toBeInTheDocument();
    await user.keyboard(",");
    expect(await screen.findByRole("navigation", { name: "Settings sections" })).toBeInTheDocument();
    await user.keyboard(",");
    expect(await screen.findByRole("region", { name: "This week" })).toBeInTheDocument();
    fireEvent.keyDown(document.body, { key: ",", metaKey: true });
    expect(await screen.findByRole("navigation", { name: "Settings sections" })).toBeInTheDocument();
  });

  it("does not pass calendar shortcuts through while it is open", async () => {
    const { user } = await renderSettings({ plugins: [running] });
    await user.keyboard("m");
    expect(screen.queryByRole("region", { name: "Month view" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Plugins" })).toBeInTheDocument();
  });

  it("has the five sections, the version line and a place for the ones built later", async () => {
    const { user } = await renderSettings({ plugins: [running] });
    const nav = screen.getByRole("navigation", { name: "Settings sections" });
    const labels = within(nav).getAllByRole("button").map((b) => b.textContent);
    expect(labels).toEqual(["General", "Calendar", "Keyboard", "Plugins", "Data and backup", "← Back to calendar"]);
    expect(within(nav).getByRole("button", { name: "Plugins" })).toHaveAttribute("aria-current", "page");
    expect(within(nav).getByText(`Diurna ${pkg.version.split(".").slice(0, 2).join(".")} · plugin API 0.2`)).toBeInTheDocument();
    await user.click(within(nav).getByRole("button", { name: "Calendar" }));
    expect(screen.getByRole("heading", { name: "Calendar" })).toBeInTheDocument();
    expect(screen.getByText("Coming in a later update.")).toBeInTheDocument();
    await user.click(within(nav).getByRole("button", { name: /Back to calendar/ }));
    expect(await screen.findByRole("region", { name: "This week" })).toBeInTheDocument();
  });
});

describe("the plugin list", () => {
  it("shows name, id, version and wasm, what it provides and the call time; built-ins under their own heading", async () => {
    const withType = makePlugin("running", "Running", {
      version: "0.3.1",
      call_micros: 4_000,
      provides: {
        item_types: [{ id: "running/run", label: "Run", color: "#000", layer: "block", default_minutes: 45, fields: [] }],
        extensions: [],
        collections: [], commands: [], settings: [],
      },
    });
    await renderSettings({ plugins: [sleep, withType, overhead] });
    const installed = screen.getByRole("list", { name: "Installed plugins" });
    const row = within(installed).getByRole("button", { name: /Running/ });
    expect(within(row).getByText("running 0.3.1 · wasm")).toBeInTheDocument();
    expect(within(row).getByText("Item type")).toBeInTheDocument();
    expect(within(row).getByText("4 ms")).toBeInTheDocument();
    const builtin = screen.getByRole("list", { name: "Built-in plugins" });
    expect(screen.getByText("Built in")).toBeInTheDocument();
    const rows = within(builtin).getAllByRole("button");
    expect(rows.map((r) => r.textContent)).toEqual([expect.stringContaining("Sleep"), expect.stringContaining("Overhead")]);
    expect(within(rows[0] as HTMLElement).getByText("3 ms")).toBeInTheDocument();
    expect(within(rows[1] as HTMLElement).getByText("<1 ms")).toBeInTheDocument();
  });

  it("badges a paused plugin Degraded and a failing one Partial, in place of the call time", async () => {
    await renderSettings({ plugins: [pausedPlugin, partial, running, sleep] });
    const installed = screen.getByRole("list", { name: "Installed plugins" });
    expect(within(within(installed).getByRole("button", { name: /Geometry Dash/ })).getByText("Degraded")).toHaveClass("badge-danger");
    const life = within(installed).getByRole("button", { name: /Life in weeks/ });
    expect(within(life).getByText("Partial")).toHaveClass("badge-warning");
    expect(within(life).queryByText(/ms$/)).not.toBeInTheDocument();
    expect(screen.getByRole("img", { name: "2 plugins need attention" })).toBeInTheDocument();
  });

  it("moves the selection with the arrow keys, Home and End, across both lists", async () => {
    const { user } = await renderSettings({ plugins: [running, partial, sleep, overhead] });
    const detail = () => screen.getByRole("complementary");
    expect(detail()).toHaveAccessibleName("Running details");
    screen.getByRole("button", { name: /Running/ }).focus();
    await user.keyboard("{ArrowDown}");
    expect(detail()).toHaveAccessibleName("Life in weeks details");
    expect(screen.getByRole("button", { name: /Life in weeks/ })).toHaveFocus();
    await user.keyboard("{ArrowDown}");
    expect(detail()).toHaveAccessibleName("Sleep details");
    expect(screen.getByRole("button", { name: /Sleep/ })).toHaveFocus();
    await user.keyboard("{End}");
    expect(detail()).toHaveAccessibleName("Overhead details");
    await user.keyboard("{ArrowDown}");
    expect(detail()).toHaveAccessibleName("Running details");
    await user.keyboard("{ArrowUp}");
    expect(detail()).toHaveAccessibleName("Overhead details");
    await user.keyboard("{Home}");
    expect(detail()).toHaveAccessibleName("Running details");
    // Only the selected row is a tab stop.
    expect(screen.getByRole("button", { name: /Running/ })).toHaveAttribute("tabindex", "0");
    expect(screen.getByRole("button", { name: /Sleep/ })).toHaveAttribute("tabindex", "-1");
  });

  it("selects a row by click", async () => {
    const { user } = await renderSettings({ plugins: [running, sleep] });
    await user.click(screen.getByRole("button", { name: /Sleep/ }));
    expect(screen.getByRole("complementary")).toHaveAccessibleName("Sleep details");
    expect(screen.getByRole("button", { name: /Sleep/ })).toHaveAttribute("aria-pressed", "true");
  });
});

describe("a degraded plugin", () => {
  it("explains what happened, shows the last error and says the data is safe", async () => {
    await renderSettings({ plugins: [pausedPlugin, running], proposals: [staleGhost("geometry-dash", "a"), staleGhost("geometry-dash", "b")] });
    const notice = screen.getByRole("group", { name: "Geometry Dash problem" });
    expect(within(notice).getByRole("heading", { name: "Paused after 3 failures in a row" })).toBeInTheDocument();
    expect(within(notice).getByText(/Its last 2 proposals stay on the calendar marked stale/)).toBeInTheDocument();
    expect(within(notice).getByText(/Your items and logged data are untouched/)).toBeInTheDocument();
    expect(within(notice).getByLabelText("Last error")).toHaveTextContent("plan() out of fuel after 50 ms");
    expect(notice).not.toHaveClass("st-notice-warning");
    expect(within(notice).getByRole("button", { name: "Full log" })).toBeEnabled();
    expect(screen.queryByRole("group", { name: "Running problem" })).not.toBeInTheDocument();
  });

  it("tones the notice of a failing (Partial) plugin as a warning, and offers no hiding without stale proposals", async () => {
    await renderSettings({ plugins: [partial, pausedPlugin] });
    const notice = screen.getByRole("group", { name: "Life in weeks problem" });
    expect(notice).toHaveClass("st-notice-warning");
    expect(within(notice).getByRole("heading", { name: "Last call failed (1 failure in a row)" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /stale proposals/ })).not.toBeInTheDocument();
  });

  it("says the proposals are hidden once they are", async () => {
    localStorage.setItem(HIDE_STALE_KEY, '["geometry-dash"]');
    await renderSettings({ plugins: [pausedPlugin], proposals: [staleGhost("geometry-dash", "a")] });
    const notice = screen.getByRole("group", { name: "Geometry Dash problem" });
    expect(within(notice).getByText(/Its last proposal is hidden from the calendar/)).toBeInTheDocument();
    expect(within(notice).queryByText(/marked stale/)).not.toBeInTheDocument();
  });

  it("retries: re-enables the plugin, reads the state again and the notice goes away", async () => {
    let healed = false;
    const { user, reEnable, pluginState } = await renderSettings({
      plugins: () => [healed ? { ...pausedPlugin, health: { state: "healthy", error: null, consecutive_failures: 0 } } : pausedPlugin],
      overrides: {
        reEnablePlugin: async (id) => {
          healed = true;
          await reEnable(id);
        },
      },
    });
    const reads = pluginState.mock.calls.length;
    await user.click(screen.getByRole("button", { name: "Retry now" }));
    expect(reEnable).toHaveBeenCalledWith("geometry-dash");
    await waitFor(() => expect(screen.queryByRole("group", { name: "Geometry Dash problem" })).not.toBeInTheDocument());
    expect(pluginState.mock.calls.length).toBeGreaterThan(reads);
    expect(within(screen.getByRole("list", { name: "Installed plugins" })).queryByText("Degraded")).not.toBeInTheDocument();
  });

  it("says when the retry could not be made", async () => {
    const { user } = await renderSettings({
      plugins: [pausedPlugin],
      overrides: {
        reEnablePlugin: async () => {
          throw new ApiError("internal", "the host is busy");
        },
      },
    });
    await user.click(screen.getByRole("button", { name: "Retry now" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not retry: the host is busy");
    expect(screen.getByRole("button", { name: "Retry now" })).toBeEnabled();
  });

  it("hides the plugin's stale proposals from the calendar and remembers it", async () => {
    const { user } = await renderSettings({ plugins: [pausedPlugin], proposals: [staleGhost("geometry-dash", "a")] });
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("region", { name: "Proposals" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Practice a, .*stale/ })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Settings" }));
    const toggle = await screen.findByRole("button", { name: "Hide stale proposals" });
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    await user.click(toggle);
    expect(screen.getByRole("button", { name: "Show stale proposals" })).toHaveAttribute("aria-pressed", "true");
    expect(localStorage.getItem(HIDE_STALE_KEY)).toBe('["geometry-dash"]');
    await user.keyboard("{Escape}");
    await screen.findByRole("region", { name: "This week" });
    expect(screen.queryByRole("region", { name: "Proposals" })).not.toBeInTheDocument();
    // Not drawn on the grid, and G has nothing to step to.
    expect(screen.queryByRole("button", { name: /^Practice a/ })).not.toBeInTheDocument();
    await user.keyboard("g");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    // And back.
    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(await screen.findByRole("button", { name: "Show stale proposals" }));
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("region", { name: "Proposals" })).toBeInTheDocument();
  });

  it("starts with the proposals hidden when the choice was stored", async () => {
    localStorage.setItem(HIDE_STALE_KEY, '["geometry-dash"]');
    const user = userEvent.setup();
    const api = createFakeApi({
      overrides: {
        pluginState: async () => ({
          ...emptyPluginsUpdate({ revision: 1, plugins: [pausedPlugin] }),
          proposals: { added: [staleGhost("geometry-dash", "a")], updated: [], removed: [] },
        }),
      },
    });
    renderApp({ api });
    await user.click(await screen.findByRole("button", { name: "Settings" }));
    expect(await screen.findByRole("button", { name: "Show stale proposals" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await screen.findByRole("region", { name: "This week" });
    expect(screen.queryByRole("region", { name: "Proposals" })).not.toBeInTheDocument();
  });

  it("counts only paused plugins as degraded in the sidebar footer", async () => {
    const api = createFakeApi({
      overrides: { pluginState: async () => emptyPluginsUpdate({ revision: 1, plugins: [partial, running] }) },
    });
    renderApp({ api });
    await screen.findByText(/Saved locally · 2 plugins/);
    expect(screen.queryByText(/degraded/)).not.toBeInTheDocument();
  });

  it("flags the degraded plugin in the sidebar footer", async () => {
    const api = createFakeApi({
      overrides: {
        pluginState: async () => emptyPluginsUpdate({ revision: 1, plugins: [pausedPlugin, running] }),
      },
    });
    renderApp({ api });
    expect(await screen.findByText("· 1 degraded")).toBeInTheDocument();
  });
});
