import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Field } from "./lib/api";
import { openRun, setup } from "./test/pluginPanel";
import { createFakeApi } from "./test/fakeApi";
import { renderApp } from "./test/renderApp";
import { makePlugin } from "./test/fixtures";
import { renderSettings, setting } from "./test/settingsApp";

beforeEach(() => localStorage.clear());
afterEach(() => localStorage.clear());

const flagPlugin = makePlugin("running", "Running", {
  provides: {
    item_types: [],
    extensions: [],
    collections: [], commands: [], settings: [setting("strides", "Strides after easy runs", "flag"), setting("warmup", "Warm-up", "segments")],
  },
});

describe("Settings over the calendar", () => {
  it("keeps the calendar mounted but inert and hidden from assistive technology", async () => {
    const user = userEvent.setup();
    renderApp({ api: createFakeApi() });
    await screen.findByRole("region", { name: "This week" });
    const app = document.querySelector(".app");
    await user.keyboard(",");
    await screen.findByRole("navigation", { name: "Settings sections" });
    expect(document.querySelector(".app")).toBe(app);
    expect(app).toHaveAttribute("aria-hidden", "true");
    expect(app).toSatisfy((el: HTMLElement) => el.hasAttribute("inert") || (el as HTMLElement & { inert?: boolean }).inert === true);
    expect(screen.queryByRole("region", { name: "This week" })).not.toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(app).not.toHaveAttribute("aria-hidden");
    expect(await screen.findByRole("region", { name: "This week" })).toBeInTheDocument();
  });

  it("moves focus to the current section on open and back to the Settings button on close", async () => {
    const user = userEvent.setup();
    renderApp({ api: createFakeApi() });
    const button = await screen.findByRole("button", { name: "Settings" });
    await user.click(button);
    const nav = await screen.findByRole("navigation", { name: "Settings sections" });
    expect(within(nav).getByRole("button", { name: "Plugins" })).toHaveFocus();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(button).toHaveFocus());
    await user.keyboard(",");
    await screen.findByRole("navigation", { name: "Settings sections" });
    await user.click(screen.getByRole("button", { name: /Back to calendar/ }));
    await waitFor(() => expect(button).toHaveFocus());
  });

  it("commits a draft in a field cell when Settings opens, and the panel is as it was after closing", async () => {
    const { write } = setup();
    const aside = await openRun();
    const distance = within(aside).getByLabelText("Distance, plan");
    await userEvent.clear(distance);
    await userEvent.type(distance, "8");
    fireEvent.keyDown(distance, { key: ",", metaKey: true });
    await screen.findByRole("navigation", { name: "Settings sections" });
    await waitFor(() => expect(write).toHaveBeenCalledWith({ item_id: "run1", date: "2026-10-13", plugin: "running", key: "distance", phase: "plan" }, { number: 8 }));
    await userEvent.keyboard("{Escape}");
    await screen.findByRole("region", { name: "This week" });
    expect(within(aside).getByLabelText("Distance, plan")).toHaveValue("8");
  });

  it("closes an open search palette when Settings opens", async () => {
    const user = userEvent.setup();
    renderApp({ api: createFakeApi() });
    await screen.findByRole("region", { name: "This week" });
    await user.keyboard("{Meta>}k{/Meta}");
    await screen.findByRole("combobox", { name: "Search" });
    fireEvent.keyDown(screen.getByRole("combobox", { name: "Search" }), { key: ",", metaKey: true });
    await screen.findByRole("navigation", { name: "Settings sections" });
    expect(screen.queryByRole("combobox", { name: "Search" })).not.toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("region", { name: "This week" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Search" })).not.toBeInTheDocument();
  });
});

describe("undo in Settings", () => {
  it("reloads the form: a flag that was toggled shows the stored value again after ⌘Z", async () => {
    let stored: Field[] = [{ key: "strides", value: { flag: false } }];
    const { user } = await renderSettings({
      plugins: [flagPlugin],
      overrides: {
        pluginSettings: async () => structuredClone(stored),
        setPluginSetting: async (_p, key, value) => {
          stored = [{ key, value }];
        },
        undo: async () => {
          stored = [{ key: "strides", value: { flag: false } }];
          return { id: 1, label: "Changed the strides setting" };
        },
      },
    });
    const box = await screen.findByLabelText("Strides after easy runs");
    await user.click(box);
    await waitFor(() => expect(box).toBeChecked());
    await user.keyboard("{Meta>}z{/Meta}");
    await waitFor(() => expect(box).not.toBeChecked());
    expect(await screen.findByText("Undid: Changed the strides setting")).toBeInTheDocument();
  });
});

describe("a setting that was never set", () => {
  it("shows a flag as indeterminate with a Plugin default note, and writes true on the first click", async () => {
    const { user, write } = await renderSettings({ plugins: [flagPlugin], stored: {} });
    const box = (await screen.findByLabelText("Strides after easy runs")) as HTMLInputElement;
    expect(box.indeterminate).toBe(true);
    expect(box).toHaveAccessibleDescription("Plugin default");
    await user.click(box);
    expect(write).toHaveBeenCalledWith("running", "strides", { flag: true });
  });

  it("puts an unset flag back to indeterminate when the write is refused", async () => {
    const refuse = vi.fn(async () => {
      throw new Error("nope");
    });
    const { user } = await renderSettings({ plugins: [flagPlugin], stored: {}, overrides: { setPluginSetting: refuse } });
    const box = (await screen.findByLabelText("Strides after easy runs")) as HTMLInputElement;
    await user.click(box);
    await screen.findByRole("alert");
    expect(refuse).toHaveBeenCalled();
    expect(box.indeterminate).toBe(true);
    expect(box.checked).toBe(false);
  });

  it("shows a stored false as a plain unticked box", async () => {
    await renderSettings({ plugins: [flagPlugin], stored: { running: [{ key: "strides", value: { flag: false } }] } });
    const box = (await screen.findByLabelText("Strides after easy runs")) as HTMLInputElement;
    await waitFor(() => expect(box.indeterminate).toBe(false));
    expect(box).not.toBeChecked();
  });

  it("says Plugin default above an empty step list, and writes only when it is edited", async () => {
    const { user, write } = await renderSettings({ plugins: [flagPlugin], stored: {} });
    await screen.findByLabelText("Strides after easy runs");
    const section = screen.getByText("Warm-up").closest(".st-setting") as HTMLElement;
    expect(within(section).getByText("Plugin default")).toBeInTheDocument();
    expect(write).not.toHaveBeenCalled();
    await user.click(within(section).getByRole("button", { name: /Add a step/ }));
    expect(write).toHaveBeenCalledWith("running", "warmup", { segments: [{ label: "Step", minutes: 10 }] });
  });

  it("drops the note once the step list has a stored value", async () => {
    await renderSettings({ plugins: [flagPlugin], stored: { running: [{ key: "warmup", value: { segments: [] } }] } });
    await screen.findByLabelText("Strides after easy runs");
    const section = screen.getByText("Warm-up").closest(".st-setting") as HTMLElement;
    await waitFor(() => expect(within(section).queryByText("Plugin default")).not.toBeInTheDocument());
  });
});
