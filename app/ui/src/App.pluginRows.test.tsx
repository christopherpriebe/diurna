import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ApiError } from "./lib/api";
import { openItem } from "./test/detailPanel";
import { climbing, climbingWith, climbs, routes, session, sessionOccurrence, stored, warning } from "./test/climbing";
import { DAY, setup } from "./test/pluginPanel";

async function openSession(extra: Parameters<typeof setup>[0] = {}) {
  const harness = setup({ item: session, occurrence: sessionOccurrence, plugins: [climbing], data: [], overrides: { [DAY]: stored([{ grade: { text: "V4" }, status: { choice: "sent" } }]) }, ...extra });
  const aside = await openItem(/^Wall session/);
  await within(aside).findByRole("region", { name: "Climbs" });
  return { ...harness, aside };
}

describe("a rows field in the detail panel", () => {
  it("is a section of its own with the table, not a row of the plan/actual grid", async () => {
    const { aside } = await openSession();
    const grid = within(aside).getByRole("table", { name: "Plan and actual" });
    expect(grid.querySelector('[data-field="climbing/climbs"]')).toBeNull();
    expect(within(grid).getByLabelText("Wall height, plan")).toBeInTheDocument();
    expect(within(aside).getByLabelText("Climbs row 1 Grade")).toHaveValue("V4");
    expect(within(aside).getByLabelText("Climbs row 1 Status")).toHaveValue("sent");
  });

  it("writes the whole table as one field value and shows what is stored", async () => {
    const { aside, write } = await openSession();
    await userEvent.click(within(aside).getByRole("button", { name: "Add row" }));
    await userEvent.type(within(aside).getByLabelText("Climbs row 2 Grade"), "V5{Enter}");
    await waitFor(() => expect(write).toHaveBeenCalledTimes(1));
    expect(write).toHaveBeenCalledWith({ item_id: "s1", date: DAY, plugin: "climbing", key: "climbs", phase: "plan" }, {
      rows: [
        { grade: { text: "V4" }, status: { choice: "sent" } },
        { grade: { text: "V5" }, status: { choice: "sent" } },
      ],
    });
  });

  it("clears the field when the table is emptied", async () => {
    const { aside, clear } = await openSession();
    await userEvent.click(within(aside).getByRole("button", { name: "Remove row 1" }));
    await waitFor(() => expect(clear).toHaveBeenCalledWith({ item_id: "s1", date: DAY, plugin: "climbing", key: "climbs", phase: "plan" }));
    expect(await within(aside).findByText("No rows yet.")).toBeInTheDocument();
  });

  it("shows the problems the plugin's validator returned under the cell they name", async () => {
    const { aside } = await openSession({
      write: async () => {
        throw new ApiError("invalid", "climbs, row 2, grade: no such grade", [{ row: 1, column: "grade", field: null, message: "No such grade." }]);
      },
    });
    await userEvent.click(within(aside).getByRole("button", { name: "Add row" }));
    await userEvent.type(within(aside).getByLabelText("Climbs row 2 Grade"), "V99{Enter}");
    const message = await within(aside).findByText("No such grade.");
    expect(message.closest("tbody")).toContainElement(within(aside).getByLabelText("Climbs row 2 Grade"));
    expect(within(aside).getByLabelText("Climbs row 2 Grade")).toHaveAccessibleDescription(expect.stringContaining("No such grade."));
    // The field's own value did not change.
    expect(within(aside).getByLabelText("Climbs row 1 Grade")).toHaveValue("V4");
  });

  it("shows a warning that points at a row under that row, and at a plain field under the field", async () => {
    const { aside } = await openSession({
      warnings: [
        warning({ key: "climbs", row: 0 }, "V4 is a project grade here."),
        warning({ key: "height", row: null }, "Taller than the gym wall."),
        warning(null, "A long session."),
      ],
    });
    const row = await within(aside).findByText("V4 is a project grade here.");
    expect(row.closest("tbody")).toHaveAttribute("data-row", "1");
    const height = within(aside).getByText("Taller than the gym wall.");
    expect(height.closest("tr")).toHaveAttribute("data-field", "climbing/height");
    // Only the warning about the item as a whole is in the list.
    const list = within(aside).getByRole("list", { name: "Warnings" });
    expect(within(list).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["A long session."]);
  });

  it("lists a warning about a field the panel does not draw with the item's warnings", async () => {
    const { aside } = await openSession({ warnings: [warning({ key: "elsewhere", row: null }, "Odd field.")] });
    const list = await within(aside).findByRole("list", { name: "Warnings" });
    expect(within(list).getByText("Odd field.")).toBeInTheDocument();
  });

  it("shows a text stored where rows are now declared read-only, with Clear", async () => {
    const harness = setup({
      item: session,
      occurrence: sessionOccurrence,
      plugins: [climbing],
      data: [],
      overrides: { [DAY]: [{ plugin: "climbing", plan: [{ key: "climbs", value: { text: "V4 x3, V5" } }], actual: [] }] },
    });
    const aside = await openItem(/^Wall session/);
    expect(await within(aside).findByText("Old format")).toBeInTheDocument();
    expect(within(aside).getByText("V4 x3, V5")).toBeInTheDocument();
    expect(within(aside).queryByLabelText("Climbs row 1 Grade")).toBeNull();
    await userEvent.click(within(aside).getByRole("button", { name: "Clear Climbs" }));
    await waitFor(() => expect(harness.clear).toHaveBeenCalledWith({ item_id: "s1", date: DAY, plugin: "climbing", key: "climbs", phase: "plan" }));
    expect(await within(aside).findByText("No rows yet.")).toBeInTheDocument();
    expect(screen.queryByText("Old format")).toBeNull();
  });
});

describe("a plugins:update while a table is being edited", () => {
  it("keeps an unsaved row, the text being typed and the focus", async () => {
    const { aside, emit } = await openSession();
    await userEvent.click(within(aside).getByRole("button", { name: "Add row" }));
    const typed = within(aside).getByLabelText("Climbs row 2 Grade");
    await userEvent.type(typed, "V5");
    emit();
    await Promise.resolve();
    await waitFor(() => expect(within(aside).getByLabelText("Climbs row 2 Grade")).toBe(typed));
    expect(typed).toHaveFocus();
    expect(typed).toHaveValue("V5");
  });

  it("keeps the section, and so a refused table, when the field list is rebuilt", async () => {
    const { aside, emit } = await openSession({
      write: async () => {
        throw new ApiError("invalid", "no", [{ row: 1, column: "grade", field: null, message: "No such grade." }]);
      },
    });
    await userEvent.click(within(aside).getByRole("button", { name: "Add row" }));
    await userEvent.type(within(aside).getByLabelText("Climbs row 2 Grade"), "V99{Enter}");
    await within(aside).findByText("No such grade.");
    emit();
    await Promise.resolve();
    expect(within(aside).getByText("No such grade.")).toBeInTheDocument();
    expect(within(aside).getByLabelText("Climbs row 2 Grade")).toHaveValue("V99");
  });
});

describe("a plugins:update that reorders or drops fields while a table is being edited", () => {
  const start = async (fields: () => typeof climbs[]) => {
    const harness = setup({
      item: session,
      occurrence: sessionOccurrence,
      plugins: () => [climbingWith(fields())],
      data: [],
      overrides: { [DAY]: stored([{ grade: { text: "V4" }, status: { choice: "sent" } }]) },
    });
    const aside = await openItem(/^Wall session/);
    await within(aside).findByRole("region", { name: "Climbs" });
    return { ...harness, aside };
  };

  it("keeps the draft with its own field when the order changes", async () => {
    let order = [climbs, routes];
    const { aside, emit } = await start(() => order);
    const climbsRegion = () => within(aside).getByRole("region", { name: "Climbs" });
    await userEvent.click(within(climbsRegion()).getByRole("button", { name: "Add row" }));
    const typed = within(aside).getByLabelText("Climbs row 2 Grade");
    await userEvent.type(typed, "V5");
    order = [routes, climbs];
    emit();
    await Promise.resolve();
    expect(within(aside).getByLabelText("Climbs row 2 Grade")).toBe(typed);
    expect(typed).toHaveValue("V5");
    // The other table did not take it over.
    expect(within(within(aside).getByRole("region", { name: "Routes" })).getByText("No rows yet.")).toBeInTheDocument();
    expect(within(aside).queryByLabelText("Routes row 1 Grade")).toBeNull();
  });

  it("removes the section of a field that disappears and writes nothing to another field", async () => {
    let fields = [climbs, routes];
    const { aside, emit, write } = await start(() => fields);
    await userEvent.click(within(within(aside).getByRole("region", { name: "Routes" })).getByRole("button", { name: "Add row" }));
    await userEvent.type(within(aside).getByLabelText("Routes row 1 Grade"), "V9");
    fields = [climbs];
    emit();
    await waitFor(() => expect(within(aside).queryByRole("region", { name: "Routes" })).toBeNull());
    expect(write).not.toHaveBeenCalled();
    expect(within(aside).getByLabelText("Climbs row 1 Grade")).toHaveValue("V4");
    expect(within(aside).queryByLabelText("Routes row 1 Grade")).toBeNull();
  });
});
