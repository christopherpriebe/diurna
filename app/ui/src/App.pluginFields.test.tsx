import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { fireEvent } from "@solidjs/testing-library";
import { ApiError } from "./lib/api";
import { ASIDE, commitField, openItem, panel } from "./test/detailPanel";
import { createFakeApi, emptyPluginsUpdate } from "./test/fakeApi";
import { makeItem, makeOccurrence } from "./test/fixtures";
import { openRun, overheadPlugin, runningPlugin, setup, weekly, weeklyOccurrence } from "./test/pluginPanel";
import { renderApp } from "./test/renderApp";

describe("plugin fields in the detail panel", () => {
  it("lays the fields out by phase: both in both columns, plan-only and actual-only in theirs", async () => {
    setup();
    const aside = await openRun();
    const grid = within(aside).getByRole("table", { name: "Plan and actual" });
    const fieldRows = within(grid)
      .getAllByRole("row")
      .filter((r) => r.hasAttribute("data-field"))
      .map((r) => [r.getAttribute("data-field"), within(r).queryAllByRole("textbox").length + within(r).queryAllByRole("radiogroup").length]);
    expect(fieldRows).toEqual([
      ["running/distance", 2],
      ["running/pace", 2],
      ["running/kind", 1],
      ["running/effort", 1],
    ]);
    expect(within(grid).getByLabelText("Distance, plan")).toHaveValue("6");
    expect(within(grid).getByLabelText("Distance, actual")).toHaveValue("6.2");
    expect(within(grid).queryByLabelText("Type, actual")).toBeNull();
    expect(within(grid).queryByLabelText("Effort, plan")).toBeNull();
    // A choice is a segmented control and a 1-10 number a scale; unset, nothing is checked.
    expect(within(within(grid).getByRole("radiogroup", { name: "Type, plan" })).queryAllByRole("radio", { checked: true })).toHaveLength(0);
    expect(within(within(grid).getByRole("radiogroup", { name: "Effort, actual" })).getAllByRole("radio")).toHaveLength(10);
    // A plan-only or actual-only field's cell takes both columns.
    expect(grid.querySelector('[data-field="running/kind"] td')).toHaveAttribute("colspan", "2");
    expect(grid.querySelectorAll('[data-field="running/kind"] td')).toHaveLength(1);
    // Empty fields are editable cells.
    expect(within(grid).getByLabelText("Pace, plan")).toHaveValue("");
    // The difference is written into the actual cell.
    expect(within(grid).getByText("+3%")).toBeInTheDocument();
    expect(within(aside).getByText(/Fields from Running/)).toBeInTheDocument();
  });

  it("writes an edited plan cell with the plan phase on the item's own day, and shows the stored value", async () => {
    const { write } = setup();
    const aside = await openRun();
    commitField(within(aside).getByLabelText("Distance, plan"), "8");
    await waitFor(() => expect(write).toHaveBeenCalledWith({ item_id: "run1", date: "2026-10-13", plugin: "running", key: "distance", phase: "plan" }, { number: 8 }));
    await waitFor(() => expect(within(aside).getByText("+3%")).toBeInTheDocument());
    // The difference follows the new plan: 6.2 against 8 is 22% less.
    await waitFor(() => expect(within(aside).getByText("−23%")).toBeInTheDocument());
  });

  it("writes an actual cell with the actual phase, a choice from its select, and a duration", async () => {
    const { write } = setup();
    const aside = await openRun();
    await userEvent.click(within(within(aside).getByRole("radiogroup", { name: "Effort, actual" })).getByRole("radio", { name: "7" }));
    await waitFor(() => expect(write).toHaveBeenCalledWith({ item_id: "run1", date: "2026-10-13", plugin: "running", key: "effort", phase: "actual" }, { number: 7 }));
    await userEvent.click(within(aside).getByRole("radio", { name: "tempo" }));
    await waitFor(() => expect(write).toHaveBeenCalledWith({ item_id: "run1", date: "2026-10-13", plugin: "running", key: "kind", phase: "plan" }, { choice: "tempo" }));
    commitField(within(aside).getByLabelText("Pace, plan"), "5:40");
    await waitFor(() => expect(write).toHaveBeenCalledWith({ item_id: "run1", date: "2026-10-13", plugin: "running", key: "pace", phase: "plan" }, { duration: 340 }));
    await waitFor(() => expect(within(aside).getByLabelText("Pace, plan")).toHaveValue("5:40"));
  });

  it("refuses a value outside the bounds before sending it, and says why under the cell", async () => {
    const { write } = setup();
    const aside = await openRun();
    commitField(within(aside).getByLabelText("Distance, plan"), "101");
    expect(await within(aside).findByRole("alert")).toHaveTextContent("Distance must be at most 100 km.");
    commitField(within(aside).getByLabelText("Pace, plan"), "fast");
    await waitFor(() => expect(within(aside).getAllByRole("alert")).toHaveLength(2));
    expect(write).not.toHaveBeenCalled();
  });

  it("shows the backend's refusal under the cell and not in the panel's error line", async () => {
    setup({
      write: async () => {
        throw new ApiError("invalid", "distance may not exceed the plan");
      },
    });
    const aside = await openRun();
    commitField(within(aside).getByLabelText("Distance, actual"), "9");
    const cell = (await within(aside).findByText("distance may not exceed the plan")).closest(".pa-field");
    expect(cell).toContainElement(within(aside).getByLabelText("Distance, actual"));
    expect(within(aside).queryByText("distance may not exceed the plan", { selector: ".dp-error" })).toBeNull();
    // The field shows the stored value again.
    await waitFor(() => expect(within(aside).getByLabelText("Distance, actual")).toHaveValue("6.2"));
  });

  it("writes a series value with scope All days, and not at all for This and later", async () => {
    const { write } = setup({ item: weekly, occurrence: weeklyOccurrence });
    const aside = await openRun(/^Weekly run/);
    commitField(within(aside).getByLabelText("Distance, plan"), "7");
    await waitFor(() => expect(write).toHaveBeenLastCalledWith({ item_id: "run2", date: "2026-10-13", plugin: "running", key: "distance", phase: "plan" }, { number: 7 }));
    await userEvent.click(within(aside).getByRole("radio", { name: "All days" }));
    commitField(within(aside).getByLabelText("Distance, plan"), "9");
    await waitFor(() => expect(write).toHaveBeenLastCalledWith({ item_id: "run2", date: null, plugin: "running", key: "distance", phase: "plan" }, { number: 9 }));
    // The actual belongs to the day even for the whole series.
    commitField(within(aside).getByLabelText("Distance, actual"), "9.5");
    await waitFor(() => expect(write).toHaveBeenLastCalledWith({ item_id: "run2", date: "2026-10-13", plugin: "running", key: "distance", phase: "actual" }, { number: 9.5 }));

    await userEvent.click(within(aside).getByRole("radio", { name: "This and later" }));
    expect(within(aside).getByLabelText("Distance, plan")).toBeDisabled();
    expect(within(aside).getByLabelText("Distance, actual")).toBeEnabled();
    expect(within(aside).getByLabelText("Distance, plan").closest(".pa-cell")).toHaveAttribute("title", expect.stringMatching(/This day or All days/));
    expect(within(aside).getByLabelText("Before step 1 label")).toBeDisabled();
  });

  it("is undone like any edit: the panel reads the stored values again", async () => {
    const { write } = setup({
      undo: async (fields) => {
        fields.put("2026-10-13", "running", "plan", "distance", { number: 6 });
        return { id: 1, label: 'Changed distance of "Easy run"' };
      },
    });
    const aside = await openRun();
    commitField(within(aside).getByLabelText("Distance, plan"), "8");
    await waitFor(() => expect(within(aside).getByLabelText("Distance, plan")).toHaveValue("8"));
    expect(write).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(document.body, { key: "z", ctrlKey: true });
    expect(await screen.findByText(/Undid: Changed distance/)).toBeInTheDocument();
    await waitFor(() => expect(within(aside).getByLabelText("Distance, plan")).toHaveValue("6"));
  });

  it("adds no rows for an item whose type has no fields", async () => {
    const event = makeItem("ev", { title: "Lunch" });
    renderApp({
      api: createFakeApi({
        items: [event],
        occurrences: [makeOccurrence("ev", "2026-10-13", [540, 600], { title: "Lunch" })],
        overrides: {
          pluginState: async () => emptyPluginsUpdate({ revision: 1, plugins: [runningPlugin] }),
        },
      }),
    });
    const aside = await openItem(/^Lunch/);
    expect(within(aside).queryAllByRole("row").filter((r) => r.hasAttribute("data-field"))).toEqual([]);
    expect(within(aside).queryByRole("region", { name: /Overhead/ })).toBeNull();
    expect(panel()).not.toBeNull();
    expect(screen.getByRole("complementary", ASIDE)).toBe(aside);
  });

  it("keeps the rest of the panel and says why when the plugin fields cannot be read", async () => {
    const event = makeItem("ev", { title: "Lunch" });
    renderApp({
      api: createFakeApi({
        items: [event],
        occurrences: [makeOccurrence("ev", "2026-10-13", [540, 600], { title: "Lunch" })],
        overrides: {
          pluginFields: async () => {
            throw new ApiError("internal", "disk is full");
          },
          pluginState: async () => emptyPluginsUpdate({ revision: 1, plugins: [runningPlugin, overheadPlugin] }),
        },
      }),
    });
    const aside = await openItem(/^Lunch/);
    expect(await within(aside).findByText("Plugin fields could not be read: disk is full")).toBeInTheDocument();
    expect(within(aside).getByDisplayValue("Lunch")).toBeInTheDocument();
  });
});
