import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";
import { ApiError } from "./lib/api";
import { makePlugin } from "./test/fixtures";
import { renderSettings, setting } from "./test/settingsApp";

const running = makePlugin("running", "Running", {
  version: "0.3.1",
  provides: {
    item_types: [
      {
        id: "running/run",
        label: "Run",
        color: "#000",
        layer: "block",
        default_minutes: 45,
        fields: [
          { key: "pace", label: "Pace", kind: { duration: { unit: null, min: null, max: null } }, phase: "both" },
          { key: "distance", label: "Distance", kind: { text: { multiline: false } }, phase: "plan" },
        ],
      },
    ],
    extensions: [{ id: "running/load", applies_to: ["*"], fields: [setting("load", "Load", { text: { multiline: false } })] }],
    collections: [], commands: [], settings: [
      setting("increase", "Weekly increase", { number: { unit: "%", min: 0, max: 30 } }),
      setting("long-day", "Long-run day", { choice: ["Saturday", "Sunday"] }),
      setting("strides", "Strides after easy runs", "flag"),
      setting("easy-pace", "Easy pace", { duration: { unit: null, min: null, max: null } }),
      setting("goal-race", "Goal race", "day"),
      setting("shoes", "Shoes", { text: { multiline: false } }),
      setting("warmup", "Warm-up", "segments"),
    ],
  },
  reads: ["core-sleep/night"],
  permissions: ["net:strava.com"],
  call_micros: 4_000,
});

const stored = {
  running: [
    { key: "increase", value: { number: 10 } },
    { key: "long-day", value: { choice: "Sunday" } },
    { key: "strides", value: { flag: true } },
    { key: "easy-pace", value: { duration: 340 } },
    { key: "goal-race", value: { day: "2027-03-21" } },
    { key: "shoes", value: { text: "Pegasus" } },
    { key: "warmup", value: { segments: [{ label: "Jog", minutes: 5 }] } },
  ],
};

describe("the settings form of the selected plugin", () => {
  it("generates a control per kind from the manifest, filled from the stored values", async () => {
    await renderSettings({ plugins: [running], stored });
    const form = screen.getByRole("region", { name: "Settings" });
    expect(await within(form).findByLabelText("Weekly increase")).toHaveValue("10");
    expect(within(form).getByText("0–30 %")).toBeInTheDocument();
    expect(within(form).getByLabelText("Long-run day")).toHaveValue("Sunday");
    expect(within(form).getByLabelText("Strides after easy runs")).toBeChecked();
    expect(within(form).getByLabelText("Easy pace")).toHaveValue("5:40");
    expect(within(form).getByLabelText("Goal race")).toHaveValue("2027-03-21");
    expect(within(form).getByLabelText("Goal race")).toHaveAttribute("type", "date");
    expect(within(form).getByLabelText("Shoes")).toHaveValue("Pegasus");
    expect(within(form).getByLabelText("Warm-up step 1 label")).toHaveValue("Jog");
  });

  it("leaves a setting that was never set empty, a choice on the plugin's default", async () => {
    await renderSettings({ plugins: [running], stored: {} });
    const form = screen.getByRole("region", { name: "Settings" });
    expect(await within(form).findByLabelText("Weekly increase")).toHaveValue("");
    expect(within(form).getByLabelText("Weekly increase")).toHaveAttribute("placeholder", "Plugin default");
    expect(within(form).getByLabelText("Long-run day")).toHaveDisplayValue("Plugin default");
    expect(within(form).getByLabelText("Strides after easy runs")).not.toBeChecked();
  });

  it("writes a number, a choice, a flag, a duration, a day, a text and a step list through set_plugin_setting", async () => {
    const { user, write } = await renderSettings({ plugins: [running], stored: {} });
    const form = screen.getByRole("region", { name: "Settings" });
    const increase = await within(form).findByLabelText("Weekly increase");
    await user.type(increase, "12,5{Enter}");
    expect(write).toHaveBeenLastCalledWith("running", "increase", { number: 12.5 });
    await user.selectOptions(within(form).getByLabelText("Long-run day"), "Sunday");
    expect(write).toHaveBeenLastCalledWith("running", "long-day", { choice: "Sunday" });
    await user.click(within(form).getByLabelText("Strides after easy runs"));
    expect(write).toHaveBeenLastCalledWith("running", "strides", { flag: true });
    await user.type(within(form).getByLabelText("Easy pace"), "5:40{Enter}");
    expect(write).toHaveBeenLastCalledWith("running", "easy-pace", { duration: 340 });
    await user.type(within(form).getByLabelText("Goal race"), "2027-03-21");
    await user.tab();
    expect(write).toHaveBeenLastCalledWith("running", "goal-race", { day: "2027-03-21" });
    await user.type(within(form).getByLabelText("Shoes"), "Pegasus{Enter}");
    expect(write).toHaveBeenLastCalledWith("running", "shoes", { text: "Pegasus" });
    await user.click(within(form).getByRole("button", { name: /Add a step/ }));
    expect(write).toHaveBeenLastCalledWith("running", "warmup", { segments: [{ label: "Step", minutes: 10 }] });
  });

  it("refuses a value outside the manifest's bounds or of the wrong shape before sending it", async () => {
    const { user, write } = await renderSettings({ plugins: [running], stored });
    const form = screen.getByRole("region", { name: "Settings" });
    const increase = await within(form).findByLabelText("Weekly increase");
    await user.clear(increase);
    await user.type(increase, "50{Enter}");
    expect(await within(form).findByText("Weekly increase must be at most 30 %.")).toBeInTheDocument();
    expect(increase).toHaveAccessibleDescription(expect.stringContaining("Weekly increase must be at most 30 %."));
    await user.clear(within(form).getByLabelText("Easy pace"));
    await user.type(within(form).getByLabelText("Easy pace"), "fast{Enter}");
    expect(await within(form).findByText(/Easy pace: use minutes/)).toBeInTheDocument();
    expect(write).not.toHaveBeenCalled();
  });

  it("shows the backend's message beside the setting and keeps the stored value", async () => {
    const refuse = vi.fn(async () => {
      throw new ApiError("invalid", "Goal race is in the past");
    });
    const { user } = await renderSettings({ plugins: [running], stored, overrides: { setPluginSetting: refuse } });
    const form = screen.getByRole("region", { name: "Settings" });
    const race = await within(form).findByLabelText("Goal race");
    await user.clear(race);
    await user.type(race, "2020-01-01");
    await user.tab();
    expect(await within(form).findByText("Goal race is in the past")).toBeInTheDocument();
    expect(race).toHaveValue("2027-03-21");
    // A select and a checkbox go back to the stored value too.
    await user.selectOptions(within(form).getByLabelText("Long-run day"), "Saturday");
    expect(within(form).getByLabelText("Long-run day")).toHaveValue("Sunday");
    await user.click(within(form).getByLabelText("Strides after easy runs"));
    expect(within(form).getByLabelText("Strides after easy runs")).toBeChecked();
    // Every attempt reached the backend and was refused; none was kept.
    expect(refuse).toHaveBeenCalledTimes(3);
  });

  it("reports a failed write that is not a refusal as such", async () => {
    const { user } = await renderSettings({
      plugins: [running],
      stored,
      overrides: {
        setPluginSetting: async () => {
          throw new ApiError("internal", "disk full");
        },
      },
    });
    const form = screen.getByRole("region", { name: "Settings" });
    const shoes = await within(form).findByLabelText("Shoes");
    await user.clear(shoes);
    await user.type(shoes, "Vaporfly{Enter}");
    expect(await within(form).findByText("Could not save: disk full")).toBeInTheDocument();
  });

  it("edits the overhead presets in the row editor, with the plugin's refusal under the cell", async () => {
    const overhead = makePlugin("core-overhead", "Overhead", {
      builtin: true,
      provides: {
        item_types: [],
        extensions: [],
        collections: [], commands: [], settings: [
          {
            ...setting("presets", "Presets", { text: { multiline: false } }),
            kind: {
              rows: {
                columns: [
                  { key: "name", label: "Name", kind: { text: { multiline: false } }, required: true },
                  { key: "before", label: "Before", kind: "segments", required: false },
                  { key: "after", label: "After", kind: "segments", required: false },
                ],
                max_rows: null,
                unique: ["name"],
              },
            },
          },
        ],
      },
    });
    const refuse = vi.fn(async () => {
      throw new ApiError("invalid", "presets, row 2, name: taken", [{ row: 1, column: "name", field: null, message: "There is already a preset called \"GYM\"." }]);
    });
    const { user } = await renderSettings({
      plugins: [overhead],
      stored: { "core-overhead": [{ key: "presets", value: { rows: [{ name: { text: "gym" } }] } }] },
      overrides: { setPluginSetting: refuse },
    });
    expect(await screen.findByLabelText("Presets row 1 Name")).toHaveValue("gym");
    expect(screen.queryByRole("textbox", { name: "Presets" })).toBeNull();
    await user.click(screen.getByRole("button", { name: /Add row/ }));
    await user.type(screen.getByLabelText("Presets row 2 Name"), "GYM{Enter}");
    expect(await screen.findByText('There is already a preset called "GYM".')).toBeInTheDocument();
    expect(refuse).toHaveBeenCalledWith("core-overhead", "presets", { rows: [{ name: { text: "gym" } }, { name: { text: "GYM" } }] });
  });

  it("shows presets still stored as text read-only with a Clear button", async () => {
    const overhead = makePlugin("core-overhead", "Overhead", {
      builtin: true,
      provides: {
        item_types: [],
        extensions: [],
        collections: [], commands: [], settings: [
          {
            ...setting("presets", "Presets", { text: { multiline: false } }),
            kind: { rows: { columns: [{ key: "name", label: "Name", kind: { text: { multiline: false } }, required: true }], max_rows: null, unique: ["name"] } },
          },
        ],
      },
    });
    await renderSettings({
      plugins: [overhead],
      stored: { "core-overhead": [{ key: "presets", value: { text: '[{"name":"gym"}]' } }] },
    });
    expect(await screen.findByText(/Old format/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Clear Presets" })).toBeInTheDocument();
  });

  it("describes what the plugin provides, reads and may do, and its last run", async () => {
    await renderSettings({ plugins: [running] });
    const provides = screen.getByRole("region", { name: "Provides" });
    expect(within(provides).getByText("running/run")).toBeInTheDocument();
    expect(within(provides).getByText(/pace, distance/)).toBeInTheDocument();
    expect(within(provides).getByText("running/load")).toBeInTheDocument();
    expect(within(provides).getByText(/on every type/)).toBeInTheDocument();
    expect(within(provides).getByText("core-sleep/night")).toBeInTheDocument();
    expect(within(provides).getByText("net:strava.com")).toBeInTheDocument();
    // The host grants no permission yet: what a plugin names is only requested.
    expect(within(provides).getByText(/requested, not granted/)).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "Last run" })).getByText("Latest call 4 ms")).toBeInTheDocument();
  });

  it("says None when it reads and may do nothing, and has no settings block without settings", async () => {
    await renderSettings({ plugins: [makePlugin("quiet", "Quiet")] });
    const provides = screen.getByRole("region", { name: "Provides" });
    expect(within(provides).getByText("Nothing")).toBeInTheDocument();
    // No item type and no permissions.
    expect(within(provides).getAllByText("None")).toHaveLength(2);
    expect(within(provides).queryByText(/requested, not granted/)).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Settings" })).not.toBeInTheDocument();
  });

  it("offers View log, and Uninstall for an installed plugin but not for a built-in one, which says why", async () => {
    const builtin = makePlugin("core-sleep", "Sleep", { builtin: true });
    const { user } = await renderSettings({ plugins: [running, builtin] });
    expect(screen.getByRole("button", { name: "Uninstall" })).not.toHaveAttribute("aria-disabled");
    expect(screen.getByRole("button", { name: "View log" })).not.toHaveAttribute("aria-disabled");
    await user.click(screen.getByRole("button", { name: /Sleep/ }));
    const uninstall = screen.getByRole("button", { name: "Uninstall" });
    expect(uninstall).toHaveAttribute("aria-disabled", "true");
    expect(uninstall).toHaveAccessibleDescription("Uninstall: built-in plugins can't be uninstalled.");
    expect(screen.getByRole("button", { name: "View log" })).not.toHaveAttribute("aria-disabled");
  });

  it("loads the settings of the plugin that is selected, not of the one before", async () => {
    const other = makePlugin("other", "Other", { provides: { item_types: [], extensions: [], collections: [], commands: [], settings: [setting("shoes", "Shoes", { text: { multiline: false } })] } });
    const { user } = await renderSettings({
      plugins: [running, other],
      stored: { ...stored, other: [{ key: "shoes", value: { text: "Cloud" } }] },
    });
    await user.click(screen.getByRole("button", { name: /Other/ }));
    expect(await screen.findByDisplayValue("Cloud")).toBeInTheDocument();
  });
});
