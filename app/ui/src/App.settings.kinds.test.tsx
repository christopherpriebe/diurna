import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";
import { ApiError, type FieldDef } from "./lib/api";
import { makePlugin } from "./test/fixtures";
import { renderSettings, setting } from "./test/settingsApp";

const withDefault = (def: FieldDef, value: NonNullable<FieldDef["default"]>, extra: Partial<FieldDef> = {}): FieldDef => ({ ...def, default: value, ...extra });

const sleep = makePlugin("core-sleep", "Sleep", {
  builtin: true,
  hooks: ["plan", "check", "summarize"],
  provides: {
    item_types: [],
    extensions: [],
    collections: [], commands: [], settings: [
      withDefault(setting("bedtime", "Bedtime", "time"), { time: 1380 }),
      withDefault(setting("target", "Target", { duration: { unit: null, min: 1800, max: 43200, precision: "minutes" } }), { duration: 27000 }),
      withDefault(setting("days", "Wake days", { choices: ["mon", "tue", "wed"] }), { choices: ["mon", "wed"] }),
      withDefault(setting("pace", "Pace", { duration: { unit: "/km", min: null, max: null, precision: "seconds" } }), { duration: 340 }),
      withDefault(setting("alarm", "Alarm", "flag"), { flag: true }),
      { ...setting("focus", "Focus", { text: { multiline: true } }), placeholder: "What matters this week", help: "Shown at the top of the week." },
      setting("shoes", "Shoes", { text: { multiline: false } }),
    ],
  },
});

const stored = {
  "core-sleep": [
    { key: "bedtime", value: { time: 1440 } },
    { key: "target", value: { duration: 28800 } },
  ],
};

describe("settings of contract 0.2 kinds", () => {
  it("shows a time as HH:MM, 24:00 included, and a duration by its precision", async () => {
    await renderSettings({ plugins: [sleep], stored });
    const form = screen.getByRole("region", { name: "Settings" });
    expect(await within(form).findByLabelText("Bedtime")).toHaveValue("24:00");
    expect(within(form).getByLabelText("Target")).toHaveValue("8h");
  });

  it("writes a typed time, a minutes-precision duration and a pace with its unit", async () => {
    const { user, write } = await renderSettings({ plugins: [sleep], stored });
    const form = screen.getByRole("region", { name: "Settings" });
    const bedtime = await within(form).findByLabelText("Bedtime");
    await user.clear(bedtime);
    await user.type(bedtime, "23:30{Enter}");
    expect(write).toHaveBeenLastCalledWith("core-sleep", "bedtime", { time: 1410 });
    await user.clear(within(form).getByLabelText("Target"));
    await user.type(within(form).getByLabelText("Target"), "7h 30m{Enter}");
    expect(write).toHaveBeenLastCalledWith("core-sleep", "target", { duration: 27000 });
    await user.type(within(form).getByLabelText("Pace"), "5:32 /km{Enter}");
    expect(write).toHaveBeenLastCalledWith("core-sleep", "pace", { duration: 332 });
    expect(within(form).getByText("/km")).toBeInTheDocument();
  });

  it("checks a time against 0:00 to 24:00 and a duration against its bounds", async () => {
    const { user, write } = await renderSettings({ plugins: [sleep], stored });
    const form = screen.getByRole("region", { name: "Settings" });
    const bedtime = await within(form).findByLabelText("Bedtime");
    await user.clear(bedtime);
    await user.type(bedtime, "25:00{Enter}");
    expect(await within(form).findByText("Bedtime: use a time like 23:00.")).toBeInTheDocument();
    await user.clear(within(form).getByLabelText("Target"));
    await user.type(within(form).getByLabelText("Target"), "20m{Enter}");
    expect(await within(form).findByText("Target must be at least 30m.")).toBeInTheDocument();
    expect(write).not.toHaveBeenCalled();
  });

  it("offers choices as chips written in declared order", async () => {
    const { user, write } = await renderSettings({ plugins: [sleep], stored });
    const form = screen.getByRole("region", { name: "Settings" });
    const days = await within(form).findByRole("group", { name: "Wake days" });
    // The default is shown while nothing is stored.
    expect(within(days).getByRole("button", { name: "mon" })).toHaveAttribute("aria-pressed", "true");
    expect(within(days).getByRole("button", { name: "tue" })).toHaveAttribute("aria-pressed", "false");
    await user.click(within(days).getByRole("button", { name: "tue" }));
    expect(write).toHaveBeenLastCalledWith("core-sleep", "days", { choices: ["mon", "tue", "wed"] });
  });

  it("uses a text area for multi-line text, with the manifest's placeholder and help", async () => {
    const { user, write } = await renderSettings({ plugins: [sleep], stored });
    const form = screen.getByRole("region", { name: "Settings" });
    const focus = await within(form).findByLabelText("Focus");
    expect(focus.tagName).toBe("TEXTAREA");
    expect(focus).toHaveAttribute("placeholder", "What matters this week");
    expect(focus).toHaveAccessibleDescription(expect.stringContaining("Shown at the top of the week."));
    await user.type(focus, "one{Enter}two");
    await user.tab();
    expect(write).toHaveBeenLastCalledWith("core-sleep", "focus", { text: "one\ntwo" });
  });
});

describe("declared defaults and Reset to default", () => {
  it("shows the declared default of every setting that has one", async () => {
    await renderSettings({ plugins: [sleep], stored });
    const form = screen.getByRole("region", { name: "Settings" });
    expect(await within(form).findByText("Default: 23:00")).toBeInTheDocument();
    expect(within(form).getByText("Default: 7h 30m")).toBeInTheDocument();
    expect(within(form).getByText("Default: mon, wed")).toBeInTheDocument();
    expect(within(form).getByText("Default: 5:40 /km")).toBeInTheDocument();
    expect(within(form).getByText("Default: Yes")).toBeInTheDocument();
    // A setting with no declared default says nothing of one.
    expect(within(form).queryByText(/Default:.*Shoes/)).toBeNull();
  });

  it("shows an unset setting as its default: a flag checked, the default as the placeholder", async () => {
    await renderSettings({ plugins: [sleep], stored: {} });
    const form = screen.getByRole("region", { name: "Settings" });
    expect(await within(form).findByLabelText("Alarm")).toBeChecked();
    expect(within(form).getByLabelText("Bedtime")).toHaveValue("");
    expect(within(form).getByLabelText("Bedtime")).toHaveAttribute("placeholder", "23:00");
    expect(within(form).getByLabelText("Shoes")).toHaveAttribute("placeholder", "Plugin default");
  });

  it("offers Reset to default only for a stored setting and calls clear_plugin_setting", async () => {
    const clear = vi.fn(async (_plugin: string, _key: string) => {});
    const { user } = await renderSettings({ plugins: [sleep], stored, overrides: { clearPluginSetting: clear } });
    const form = screen.getByRole("region", { name: "Settings" });
    await within(form).findByLabelText("Bedtime");
    expect(within(form).queryByRole("button", { name: "Reset Wake days to default" })).toBeNull();
    expect(within(form).queryByRole("button", { name: "Reset Shoes to default" })).toBeNull();
    await user.click(within(form).getByRole("button", { name: "Reset Bedtime to default" }));
    expect(clear).toHaveBeenCalledWith("core-sleep", "bedtime");
    // The stored value is gone: the field is empty again and there is nothing left to reset.
    await vi.waitFor(() => expect(within(form).getByLabelText("Bedtime")).toHaveValue(""));
    expect(within(form).queryByRole("button", { name: "Reset Bedtime to default" })).toBeNull();
  });

  it("keeps the stored value and says why when the reset fails", async () => {
    const clear = vi.fn(async () => {
      throw new ApiError("internal", "disk full");
    });
    const { user } = await renderSettings({ plugins: [sleep], stored, overrides: { clearPluginSetting: clear } });
    const form = screen.getByRole("region", { name: "Settings" });
    await within(form).findByLabelText("Bedtime");
    await user.click(within(form).getByRole("button", { name: "Reset Bedtime to default" }));
    expect(await within(form).findByText("Could not reset: disk full")).toBeInTheDocument();
    expect(within(form).getByLabelText("Bedtime")).toHaveValue("24:00");
  });
});

describe("a rows setting", () => {
  const presets: FieldDef = {
    key: "presets",
    label: "Presets",
    phase: "both",
    kind: {
      rows: {
        columns: [
          { key: "name", label: "Name", kind: { text: { multiline: false } }, required: true },
          { key: "before", label: "Before", kind: "segments", required: false },
        ],
        max_rows: null,
        unique: ["name"],
      },
    },
  };
  const gym = makePlugin("gym", "Gym", { provides: { item_types: [], extensions: [], collections: [], commands: [], settings: [presets] } });
  const rows = { rows: [{ name: { text: "Gym" } }, { name: { text: "Run" } }] };

  it("is edited with the row editor and written whole", async () => {
    const { user, write } = await renderSettings({ plugins: [gym], stored: { gym: [{ key: "presets", value: rows }] } });
    expect(await screen.findByLabelText("Presets row 1 Name")).toHaveValue("Gym");
    await user.click(screen.getByRole("button", { name: "Add row" }));
    await user.type(screen.getByLabelText("Presets row 3 Name"), "Swim{Enter}");
    expect(write).toHaveBeenCalledTimes(1);
    expect(write).toHaveBeenCalledWith("gym", "presets", { rows: [...rows.rows, { name: { text: "Swim" } }] });
  });

  it("shows the validator's problems under their cells", async () => {
    const refuse = vi.fn(async () => {
      throw new ApiError("invalid", "presets, row 3, name: taken", [{ row: 2, column: "name", field: null, message: "That name is taken." }]);
    });
    const { user } = await renderSettings({ plugins: [gym], stored: { gym: [{ key: "presets", value: rows }] }, overrides: { setPluginSetting: refuse } });
    await screen.findByLabelText("Presets row 1 Name");
    await user.click(screen.getByRole("button", { name: "Add row" }));
    await user.type(screen.getByLabelText("Presets row 3 Name"), "Gym2{Enter}");
    const message = await screen.findByText("That name is taken.");
    expect(message.closest("tbody")).toContainElement(screen.getByLabelText("Presets row 3 Name"));
  });

  it("writes an empty table, not a reset, when the last row of a setting with a declared default is removed", async () => {
    const clear = vi.fn(async (_plugin: string, _key: string) => {});
    const withDefault = makePlugin("gym", "Gym", {
      provides: { item_types: [], extensions: [], collections: [], commands: [], settings: [{ ...presets, default: { rows: [{ name: { text: "Default routine" } }] } }] },
    });
    const { user, write } = await renderSettings({
      plugins: [withDefault],
      stored: { gym: [{ key: "presets", value: { rows: [{ name: { text: "Gym" } }] } }] },
      overrides: { clearPluginSetting: clear },
    });
    await screen.findByLabelText("Presets row 1 Name");
    await user.click(screen.getByRole("button", { name: "Remove row 1" }));
    expect(write).toHaveBeenCalledWith("gym", "presets", { rows: [] });
    expect(clear).not.toHaveBeenCalled();
    // The default is declared, so Reset to default is offered for the table too, and brings it back.
    await user.click(await screen.findByRole("button", { name: "Reset Presets to default" }));
    expect(clear).toHaveBeenCalledWith("gym", "presets");
    expect(screen.getByText("Default: 1 row")).toBeInTheDocument();
  });

  it("clears the setting when the last row is removed", async () => {
    const clear = vi.fn(async (_plugin: string, _key: string) => {});
    const { user } = await renderSettings({
      plugins: [gym],
      stored: { gym: [{ key: "presets", value: { rows: [{ name: { text: "Gym" } }] } }] },
      overrides: { clearPluginSetting: clear },
    });
    await screen.findByLabelText("Presets row 1 Name");
    await user.click(screen.getByRole("button", { name: "Remove row 1" }));
    expect(clear).toHaveBeenCalledWith("gym", "presets");
  });

  it("shows a text stored under the old format read-only, with Clear", async () => {
    const clear = vi.fn(async (_plugin: string, _key: string) => {});
    const { user } = await renderSettings({
      plugins: [gym],
      stored: { gym: [{ key: "presets", value: { text: '[{"name":"gym"}]' } }] },
      overrides: { clearPluginSetting: clear },
    });
    expect(await screen.findByText("Old format")).toBeInTheDocument();
    expect(screen.getByText('[{"name":"gym"}]')).toBeInTheDocument();
    expect(screen.queryByRole("table")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Clear Presets" }));
    expect(clear).toHaveBeenCalledWith("gym", "presets");
    expect(await screen.findByText("No rows yet.")).toBeInTheDocument();
  });
});

describe("clearing a setting that declares no default", () => {
  it("offers Clear instead of Reset to default", async () => {
    const clear = vi.fn(async (_plugin: string, _key: string) => {});
    const { user } = await renderSettings({
      plugins: [sleep],
      stored: { "core-sleep": [{ key: "shoes", value: { text: "Pegasus" } }] },
      overrides: { clearPluginSetting: clear },
    });
    const button = await screen.findByRole("button", { name: "Clear Shoes" });
    expect(button).toHaveTextContent("Clear");
    await user.click(button);
    expect(clear).toHaveBeenCalledWith("core-sleep", "shoes");
  });
});

describe("labels of the controls that have no single input", () => {
  it("does not label chips or a table with a <label for> that points at nothing", async () => {
    const gym = makePlugin("gym", "Gym", {
      provides: {
        item_types: [],
        extensions: [],
        collections: [], commands: [], settings: [
          setting("days", "Days", { choices: ["mon", "tue"] }),
          setting("steps", "Steps", "segments"),
          setting("name", "Name", { text: { multiline: false } }),
          setting("table", "Table", { rows: { columns: [{ key: "a", label: "A", kind: "flag", required: false }], max_rows: null, unique: [] } }),
        ],
      },
    });
    await renderSettings({ plugins: [gym] });
    await screen.findByRole("group", { name: "Days" });
    for (const label of document.querySelectorAll<HTMLLabelElement>("label[for]")) {
      expect(document.getElementById(label.htmlFor), label.textContent ?? "").not.toBeNull();
    }
    expect(screen.getByText("Table")).toBeInTheDocument();
    expect(screen.getByLabelText("Name")).toBeInTheDocument();
  });
});

describe("what a plugin provides, from its declared hooks", () => {
  it("lists the hooks it implements", async () => {
    await renderSettings({ plugins: [sleep] });
    const provides = screen.getByRole("region", { name: "Provides" });
    expect(within(provides).getByText("Planner · Rules · Stats")).toBeInTheDocument();
  });

  it("says so when it implements none", async () => {
    await renderSettings({ plugins: [makePlugin("quiet", "Quiet")] });
    expect(within(screen.getByRole("region", { name: "Provides" })).getByText("No hooks")).toBeInTheDocument();
  });

  it("summarises the hooks in the plugin's row", async () => {
    await renderSettings({ plugins: [sleep] });
    // Once in the plugin's row and once in its detail.
    expect(screen.getAllByText("Planner · Rules · Stats")).toHaveLength(2);
  });
});

describe("warnings about a plugin", () => {
  it("shows the warnings of its rules about the plugin in its block", async () => {
    const { user } = await renderSettings({
      plugins: [sleep, makePlugin("quiet", "Quiet")],
      pluginWarnings: [
        { plugin: "core-sleep", severity: "warn", message: "Target is below 6 hours.", stale: false },
        { plugin: "quiet", severity: "info", message: "Not about sleep.", stale: false },
      ],
    });
    await user.click(screen.getByRole("button", { name: /Sleep/ }));
    const warnings = await screen.findByRole("list", { name: "Warnings about Sleep" });
    expect(within(warnings).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["Target is below 6 hours."]);
    expect(screen.queryByText("Not about sleep.")).toBeNull();
  });
});

describe("a plugins:update while a setting is being edited", () => {
  const presets: FieldDef = {
    key: "presets",
    label: "Presets",
    phase: "both",
    kind: { rows: { columns: [{ key: "name", label: "Name", kind: { text: { multiline: false } }, required: true }], max_rows: null, unique: [] } },
  };
  const gym = makePlugin("gym", "Gym", { provides: { item_types: [], extensions: [], collections: [], commands: [], settings: [presets, setting("shoes", "Shoes", { text: { multiline: false } })] } });

  it("keeps an unsaved row, the text being typed and the focus", async () => {
    const { user, emit } = await renderSettings({ plugins: [gym], stored: { gym: [{ key: "presets", value: { rows: [{ name: { text: "Gym" } }] } }] } });
    await screen.findByLabelText("Presets row 1 Name");
    await user.click(screen.getByRole("button", { name: "Add row" }));
    const typed = screen.getByLabelText("Presets row 2 Name");
    await user.type(typed, "Sw");
    emit();
    await vi.waitFor(() => expect(screen.getByLabelText("Presets row 2 Name")).toBe(typed));
    expect(typed).toHaveFocus();
    expect(typed).toHaveValue("Sw");
    // Another setting's half-typed text survives too.
    const shoes = screen.getByLabelText("Shoes");
    await user.type(shoes, "Peg");
    emit();
    await Promise.resolve();
    expect(screen.getByLabelText("Shoes")).toBe(shoes);
    expect(shoes).toHaveFocus();
    expect(shoes).toHaveValue("Peg");
  });
});

describe("a plugins:update that reorders or drops settings while one is being edited", () => {
  const presets: FieldDef = {
    key: "presets",
    label: "Presets",
    phase: "both",
    kind: { rows: { columns: [{ key: "name", label: "Name", kind: { text: { multiline: false } }, required: true }], max_rows: null, unique: [] } },
  };
  const shoes = setting("shoes", "Shoes", { text: { multiline: false } });
  const gym = (settings: FieldDef[], version = "0.1.0") => makePlugin("gym", "Gym", { version, provides: { item_types: [], extensions: [], collections: [], commands: [], settings } });
  const stored = { gym: [{ key: "presets", value: { rows: [{ name: { text: "Gym" } }] } }] };

  it("keeps the draft with its own setting when the order changes", async () => {
    let settings = [presets, shoes];
    const { user, emit } = await renderSettings({ plugins: () => [gym(settings)], stored });
    await screen.findByLabelText("Presets row 1 Name");
    await user.click(screen.getByRole("button", { name: "Add row" }));
    const typed = screen.getByLabelText("Presets row 2 Name");
    await user.type(typed, "Sw");
    settings = [shoes, presets];
    emit();
    await Promise.resolve();
    expect(screen.getByLabelText("Presets row 2 Name")).toBe(typed);
    expect(typed).toHaveValue("Sw");
    expect(screen.getByLabelText("Shoes")).toHaveValue("");
  });

  it("removes the control of a setting that disappears and writes nothing to another setting", async () => {
    let settings = [presets, shoes];
    const { user, emit, write } = await renderSettings({ plugins: () => [gym(settings)], stored });
    await user.type(await screen.findByLabelText("Shoes"), "Peg");
    settings = [presets];
    emit();
    await vi.waitFor(() => expect(screen.queryByLabelText("Shoes")).toBeNull());
    expect(write).not.toHaveBeenCalled();
    expect(screen.getByLabelText("Presets row 1 Name")).toHaveValue("Gym");
  });

  it("builds fresh controls for a new version of the plugin", async () => {
    let version = "0.1.0";
    const { user, emit } = await renderSettings({ plugins: () => [gym([presets, shoes], version)], stored });
    const typed = await screen.findByLabelText("Shoes");
    await user.type(typed, "Peg");
    version = "0.2.0";
    emit();
    await vi.waitFor(() => expect(screen.getByLabelText("Shoes")).not.toBe(typed));
    expect(screen.getByLabelText("Shoes")).toHaveValue("");
  });
});
