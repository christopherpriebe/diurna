import { waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ApiError } from "./lib/api";
import { presetsFromRows, presetsValue } from "./lib/presets";
import { tick } from "./test/async";
import { commitField } from "./test/detailPanel";
import { openRun, overheadSection as section, setup, steps } from "./test/pluginPanel";

const stored = [
  { name: "gym", before: [{ label: "Pack bag", minutes: 10 }], after: [{ label: "Shower", minutes: 20 }, { label: "Commute", minutes: 20 }] },
  { name: "walk", before: [], after: [{ label: "Walk", minutes: 15 }] },
];
/** The presets setting as the plugin stores it (rows). */
const presets = presetsValue(stored);


describe("overhead in the detail panel", () => {
  it("labels the chain with the owning plugin and shows the steps around the item", async () => {
    setup();
    const aside = await openRun();
    const overhead = section(aside);
    expect(within(overhead).getByText("core-overhead")).toBeInTheDocument();
    expect(within(overhead).getByLabelText("Before step 1 label")).toHaveValue("Warm-up");
    expect(within(overhead).getByLabelText("Before step 2 minutes")).toHaveValue("5");
    expect(within(overhead).getByLabelText("After step 1 label")).toHaveValue("Shower");
    expect(within(overhead).getByText("Easy run")).toBeInTheDocument();
    // The span the plugins computed for the whole chain.
    expect(within(overhead).getByText(/Occupied 7–8:50am, 1h 50m\./)).toBeInTheDocument();
  });

  it("lists what other plugins attached, with the plugin that did", async () => {
    setup({
      attachments: [
        { plugin: "travel", label: "Drive", start: 420, end: 450 },
        { plugin: "travel", label: "Drive home", start: 495, end: 525 },
      ],
    });
    const overhead = section(await openRun());
    await within(overhead).findByText("Drive");
    expect(within(overhead).getByText("Drive home")).toBeInTheDocument();
    expect(within(overhead).getAllByText(/· travel/)).toHaveLength(2);
  });

  it("writes an edited minutes value or label as the whole list of the before or after field", async () => {
    const { write } = setup();
    const overhead = section(await openRun());
    commitField(within(overhead).getByLabelText("Before step 2 minutes"), "12");
    await waitFor(() =>
      expect(write).toHaveBeenLastCalledWith({ item_id: "run1", date: "2026-10-13", plugin: "core-overhead", key: "before", phase: "plan" }, steps(["Warm-up", 10], ["Stretch", 12])),
    );
    commitField(within(overhead).getByLabelText("After step 1 label"), "Wash");
    await waitFor(() =>
      expect(write).toHaveBeenLastCalledWith({ item_id: "run1", date: "2026-10-13", plugin: "core-overhead", key: "after", phase: "plan" }, steps(["Wash", 15])),
    );
    await waitFor(() => expect(within(overhead).getByLabelText("After step 1 label")).toHaveValue("Wash"));
  });

  it("adds, moves and removes steps", async () => {
    const { write } = setup();
    const overhead = section(await openRun());
    await userEvent.click(within(overhead).getByRole("button", { name: "Add a step after" }));
    await waitFor(() =>
      expect(write).toHaveBeenLastCalledWith({ item_id: "run1", date: "2026-10-13", plugin: "core-overhead", key: "after", phase: "plan" }, steps(["Shower", 15], ["Step", 10])),
    );
    await within(overhead).findByLabelText("After step 2 label");
    await userEvent.click(within(overhead).getByRole("button", { name: "Move before step 2 up" }));
    await waitFor(() =>
      expect(write).toHaveBeenLastCalledWith({ item_id: "run1", date: "2026-10-13", plugin: "core-overhead", key: "before", phase: "plan" }, steps(["Stretch", 5], ["Warm-up", 10])),
    );
    await userEvent.click(within(overhead).getByRole("button", { name: "Remove before step 1" }));
    await waitFor(() =>
      expect(write).toHaveBeenLastCalledWith({ item_id: "run1", date: "2026-10-13", plugin: "core-overhead", key: "before", phase: "plan" }, steps(["Warm-up", 10])),
    );
    expect(within(overhead).getByRole("button", { name: "Move before step 1 up" })).toBeDisabled();
  });

  it("refuses minutes that are not a whole number and an emptied label without writing", async () => {
    const { write } = setup();
    const overhead = section(await openRun());
    commitField(within(overhead).getByLabelText("Before step 1 minutes"), "ten");
    expect(await within(overhead).findByText("Minutes must be a whole number.")).toBeInTheDocument();
    commitField(within(overhead).getByLabelText("Before step 1 label"), "  ");
    expect(await within(overhead).findByText("Give the step a name.")).toBeInTheDocument();
    expect(write).not.toHaveBeenCalled();
  });

  it("shows the backend's refusal of a list", async () => {
    setup({
      write: async () => {
        throw new ApiError("invalid", "too many steps");
      },
    });
    const overhead = section(await openRun());
    await userEvent.click(within(overhead).getByRole("button", { name: "Add a step before" }));
    expect(await within(overhead).findByText("too many steps")).toBeInTheDocument();
  });

  it("applies a preset by replacing both lists", async () => {
    const { write } = setup({ presets });
    const overhead = section(await openRun());
    const pick = await within(overhead).findByRole("combobox", { name: "Apply preset" });
    expect(within(pick).getAllByRole("option").map((o) => o.textContent)).toEqual([
      "Apply a preset…",
      "gym (10m before, 40m after)",
      "walk (0m before, 15m after)",
    ]);
    await userEvent.selectOptions(pick, "gym");
    await waitFor(() => expect(write).toHaveBeenCalledTimes(2));
    expect(write).toHaveBeenNthCalledWith(1, { item_id: "run1", date: "2026-10-13", plugin: "core-overhead", key: "before", phase: "plan" }, steps(["Pack bag", 10]));
    expect(write).toHaveBeenNthCalledWith(2, { item_id: "run1", date: "2026-10-13", plugin: "core-overhead", key: "after", phase: "plan" }, steps(["Shower", 20], ["Commute", 20]));
    await waitFor(() => expect(within(overhead).getByLabelText("Before step 1 label")).toHaveValue("Pack bag"));
    expect(within(overhead).queryByLabelText("Before step 2 label")).toBeNull();
  });

  it("offers no presets when the setting is empty, invalid or an old text value", async () => {
    for (const text of [undefined, "", "not json", `[{"name":"x","pre":[]}]`, JSON.stringify(stored), { rows: [] }]) {
      const { setting, unmount } = setup({ presets: text });
      const overhead = section(await openRun());
      expect(await within(overhead).findByRole("textbox", { name: "Preset name" })).toBeInTheDocument();
      // Let the presets fetch settle, so the absence below is not just "not loaded yet".
      await tick();
      expect(within(overhead).queryByRole("combobox", { name: "Apply preset" })).toBeNull();
      expect(setting).not.toHaveBeenCalled();
      unmount();
    }
  });

  it("writes rows over an old text value when the first preset is saved", async () => {
    const { setting } = setup({ presets: JSON.stringify(stored) });
    const overhead = section(await openRun());
    await userEvent.type(await within(overhead).findByRole("textbox", { name: "Preset name" }), "run");
    await userEvent.click(within(overhead).getByRole("button", { name: "Save as preset" }));
    await waitFor(() => expect(setting).toHaveBeenCalledTimes(1));
    const [plugin, key, value] = setting.mock.calls[0] ?? [];
    expect([plugin, key]).toEqual(["core-overhead", "presets"]);
    expect(presetsFromRows(value && "rows" in value ? value.rows : []).map((p) => p.name)).toEqual(["run"]);
  });

  it("saves the current chain as a preset through the setting, and offers it afterwards", async () => {
    const { setting } = setup({ presets });
    const overhead = section(await openRun());
    await within(overhead).findByRole("combobox", { name: "Apply preset" });
    await userEvent.type(within(overhead).getByRole("textbox", { name: "Preset name" }), "run");
    await userEvent.click(within(overhead).getByRole("button", { name: "Save as preset" }));
    await waitFor(() => expect(setting).toHaveBeenCalledTimes(1));
    const [plugin, key, value] = setting.mock.calls[0] ?? [];
    expect([plugin, key]).toEqual(["core-overhead", "presets"]);
    const saved = presetsFromRows(value && "rows" in value ? value.rows : []);
    expect(saved.map((p) => p.name)).toEqual(["gym", "walk", "run"]);
    expect(saved[2]).toEqual({
      name: "run",
      before: [{ label: "Warm-up", minutes: 10 }, { label: "Stretch", minutes: 5 }],
      after: [{ label: "Shower", minutes: 15 }],
    });
    expect(await within(overhead).findByRole("option", { name: "run (15m before, 15m after)" })).toBeInTheDocument();
    expect(within(overhead).getByRole("textbox", { name: "Preset name" })).toHaveValue("");
  });

  it("asks for a name and shows the setting's refusal", async () => {
    const { setting } = setup({
      presets,
      setting: async () => {
        throw new ApiError("invalid", "the presets are not valid: nope");
      },
    });
    const overhead = section(await openRun());
    await userEvent.click(within(overhead).getByRole("button", { name: "Save as preset" }));
    expect(await within(overhead).findByText("Name the preset.")).toBeInTheDocument();
    expect(setting).not.toHaveBeenCalled();
    await userEvent.type(within(overhead).getByRole("textbox", { name: "Preset name" }), "x");
    await userEvent.click(within(overhead).getByRole("button", { name: "Save as preset" }));
    expect(await within(overhead).findByText("the presets are not valid: nope")).toBeInTheDocument();
  });
});
