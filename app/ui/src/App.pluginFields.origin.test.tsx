import { screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { ApiError, type FieldDef } from "./lib/api";
import { commitField, openItem } from "./test/detailPanel";
import { makeItemType, makePlugin } from "./test/fixtures";
import { DAY, openRun, setup, weekly, weeklyOccurrence, weeklySeries } from "./test/pluginPanel";

const seriesRun = weeklySeries;
const distance = (n: number, actual?: number) => [
  {
    plugin: "running",
    plan: [{ key: "distance", value: { number: n } }],
    actual: actual === undefined ? [] : [{ key: "distance", value: { number: actual } }],
  },
];

describe("where a plugin field's value comes from (D23)", () => {
  it("marks a plan value this day has of its own, and Use series value clears the day's value", async () => {
    const { clear } = setup({ ...seriesRun, data: distance(6), overrides: { [DAY]: distance(9) } });
    const aside = await openRun(/^Weekly run/);
    expect(within(aside).getByLabelText("Distance, plan")).toHaveValue("9");
    expect(within(aside).getByText(/This day only/)).toBeInTheDocument();
    await userEvent.click(within(aside).getByRole("button", { name: "Use series value for Distance" }));
    await waitFor(() => expect(clear).toHaveBeenCalledWith({ item_id: "run2", date: DAY, plugin: "running", key: "distance", phase: "plan" }));
    await waitFor(() => expect(within(aside).getByLabelText("Distance, plan")).toHaveValue("6"));
    expect(within(aside).queryByText(/This day only/)).toBeNull();
  });

  it("does not mark the series value, an actual, or a one-off", async () => {
    setup({ ...seriesRun, data: distance(6) });
    const aside = await openRun(/^Weekly run/);
    expect(within(aside).queryByText(/This day only/)).toBeNull();
  });

  it("offers to clear a day's value that has no series value behind it", async () => {
    const { clear } = setup({ ...seriesRun, data: [], overrides: { [DAY]: distance(9) } });
    const aside = await openRun(/^Weekly run/);
    await userEvent.click(within(aside).getByRole("button", { name: "Clear this day's value of Distance" }));
    await waitFor(() => expect(clear).toHaveBeenCalledWith({ item_id: "run2", date: DAY, plugin: "running", key: "distance", phase: "plan" }));
    await waitFor(() => expect(within(aside).getByLabelText("Distance, plan")).toHaveValue(""));
  });

  it("says that All days will not change a day's own value, and still writes the series", async () => {
    const { write } = setup({ ...seriesRun, data: distance(6), overrides: { [DAY]: distance(9) } });
    const aside = await openRun(/^Weekly run/);
    expect(within(aside).queryByText(/All days will not change it/)).toBeNull();
    await userEvent.click(within(aside).getByRole("radio", { name: "All days" }));
    expect(within(aside).getByText(/All days will not change it/)).toBeInTheDocument();
    commitField(within(aside).getByLabelText("Distance, plan"), "12");
    await waitFor(() => expect(write).toHaveBeenLastCalledWith({ item_id: "run2", date: null, plugin: "running", key: "distance", phase: "plan" }, { number: 12 }));
    // The day still has its own value, which is what the cell shows.
    await waitFor(() => expect(within(aside).getByLabelText("Distance, plan")).toHaveValue("9"));
  });

  it("clears the value in the current scope when the field is emptied", async () => {
    const { clear } = setup({ ...seriesRun, data: distance(6, 5), overrides: { [DAY]: distance(9) } });
    const aside = await openRun(/^Weekly run/);
    commitField(within(aside).getByLabelText("Distance, plan"), "");
    await waitFor(() => expect(clear).toHaveBeenLastCalledWith({ item_id: "run2", date: DAY, plugin: "running", key: "distance", phase: "plan" }));
    await userEvent.click(within(aside).getByRole("radio", { name: "All days" }));
    commitField(within(aside).getByLabelText("Distance, plan"), "");
    await waitFor(() => expect(clear).toHaveBeenLastCalledWith({ item_id: "run2", date: null, plugin: "running", key: "distance", phase: "plan" }));
    // An actual belongs to the day whatever the scope.
    commitField(within(aside).getByLabelText("Distance, actual"), "");
    await waitFor(() => expect(clear).toHaveBeenLastCalledWith({ item_id: "run2", date: DAY, plugin: "running", key: "distance", phase: "actual" }));
  });

  it("does not clear a series value from This day: it says so and puts the value back, with no write", async () => {
    const { clear } = setup({ ...seriesRun, data: distance(6) });
    const aside = await openRun(/^Weekly run/);
    commitField(within(aside).getByLabelText("Distance, plan"), "");
    expect(await within(aside).findByText("This is the series value; choose All days to clear it.")).toBeInTheDocument();
    expect(within(aside).getByLabelText("Distance, plan")).toHaveValue("6");
    expect(clear).not.toHaveBeenCalled();
    // All days does clear the series value.
    await userEvent.click(within(aside).getByRole("radio", { name: "All days" }));
    commitField(within(aside).getByLabelText("Distance, plan"), "");
    await waitFor(() => expect(clear).toHaveBeenCalledWith({ item_id: "run2", date: null, plugin: "running", key: "distance", phase: "plan" }));
    await waitFor(() => expect(within(aside).getByLabelText("Distance, plan")).toHaveValue(""));
  });

  it("does not clear in All days when there is no series value, only the day's own", async () => {
    const { clear } = setup({ ...seriesRun, data: [], overrides: { [DAY]: distance(9) } });
    const aside = await openRun(/^Weekly run/);
    await userEvent.click(within(aside).getByRole("radio", { name: "All days" }));
    commitField(within(aside).getByLabelText("Distance, plan"), "");
    expect(await within(aside).findByText(/There is no series value to clear/)).toBeInTheDocument();
    expect(within(aside).getByLabelText("Distance, plan")).toHaveValue("9");
    expect(clear).not.toHaveBeenCalled();
  });

  it("clears a one-off's value on its own day, and an empty cell stays a no-op", async () => {
    const { clear } = setup();
    const aside = await openRun();
    commitField(within(aside).getByLabelText("Pace, plan"), "");
    commitField(within(aside).getByLabelText("Distance, plan"), "");
    await waitFor(() => expect(clear).toHaveBeenCalledTimes(1));
    expect(clear).toHaveBeenCalledWith({ item_id: "run1", date: DAY, plugin: "running", key: "distance", phase: "plan" });
  });
});

/** A plugin with a page type that has a flag, a day, a text and a choice field. */
const def = (key: string, kind: FieldDef["kind"], label: string): FieldDef => ({ key, label, kind, phase: "plan" });
const notes = makePlugin("notes", "Notes", {
  provides: {
    item_types: [
      makeItemType("notes/page", {
        label: "Page",
        fields: [
          def("urgent", "flag", "Urgent"),
          def("due", "day", "Due"),
          def("topic", { text: { multiline: false } }, "Topic"),
          def("mood", { choice: ["calm", "tense"] }, "Mood"),
        ],
      }),
    ],
    extensions: [],
    collections: [], commands: [], settings: [],
  },
});
const page = { ...weekly, id: "page1", type_id: "notes/page", title: "Page", recur: null, date: DAY };
const pageOccurrence = { ...weeklyOccurrence, item_id: "page1", title: "Page", type_id: "notes/page", recurring: false };

describe("plugin field kinds on the wire", () => {
  const openPage = async (options = {}) => {
    const api = setup({ item: page, occurrence: pageOccurrence, plugins: [notes], data: [], ...options });
    const aside = await openItem(/^Page/);
    await within(aside).findByLabelText("Urgent, plan");
    return { ...api, aside };
  };

  it("sends a flag, a day and a text tagged by kind", async () => {
    const { write, aside } = await openPage();
    await userEvent.click(within(aside).getByLabelText("Urgent, plan"));
    await waitFor(() => expect(write).toHaveBeenLastCalledWith({ item_id: "page1", date: DAY, plugin: "notes", key: "urgent", phase: "plan" }, { flag: true }));
    commitField(within(aside).getByLabelText("Due, plan"), "2026-10-20");
    await waitFor(() => expect(write).toHaveBeenLastCalledWith({ item_id: "page1", date: DAY, plugin: "notes", key: "due", phase: "plan" }, { day: "2026-10-20" }));
    commitField(within(aside).getByLabelText("Topic, plan"), "  Budget  ");
    await waitFor(() => expect(write).toHaveBeenLastCalledWith({ item_id: "page1", date: DAY, plugin: "notes", key: "topic", phase: "plan" }, { text: "Budget" }));
    await waitFor(() => expect(within(aside).getByLabelText("Urgent, plan")).toBeChecked());
  });

  it("shows an unset flag as a dash, not as No", async () => {
    const { aside } = await openPage();
    const row = within(aside).getByLabelText("Urgent, plan").closest(".pa-cell") as HTMLElement;
    expect(row).toHaveTextContent("—");
    expect(row).not.toHaveTextContent("No");
  });

  it("puts the checkbox and the select back to the stored value when the write is refused", async () => {
    const { aside } = await openPage({
      write: async () => {
        throw new ApiError("invalid", "not now");
      },
    });
    const flag = within(aside).getByLabelText("Urgent, plan") as HTMLInputElement;
    await userEvent.click(flag);
    expect(await within(aside).findByText("not now")).toBeInTheDocument();
    await waitFor(() => expect(flag.checked).toBe(false));
    await userEvent.click(within(aside).getByRole("radio", { name: "tense" }));
    await within(aside).findAllByText("not now");
    expect(within(aside).getByRole("radio", { name: "tense" })).not.toBeChecked();
    expect(within(aside).queryByRole("radio", { checked: true })).toBeNull();
  });

  it("puts the controls back after a failure that is not a refused value too", async () => {
    const { aside } = await openPage({
      write: async () => {
        throw new ApiError("internal", "disk full");
      },
    });
    const flag = within(aside).getByLabelText("Urgent, plan") as HTMLInputElement;
    await userEvent.click(flag);
    expect(await screen.findByText("disk full")).toBeInTheDocument();
    await waitFor(() => expect(flag.checked).toBe(false));
  });

  it("ties an error to its control with aria-describedby", async () => {
    const { aside } = await openPage();
    commitField(within(aside).getByLabelText("Topic, plan"), "x".repeat(4097));
    const alert = await within(aside).findByRole("alert");
    expect(within(aside).getByLabelText("Topic, plan")).toHaveAttribute("aria-describedby", alert.id);
  });

  it("refuses a text longer than the limit before sending it", async () => {
    const { aside, write } = await openPage();
    commitField(within(aside).getByLabelText("Topic, plan"), "x".repeat(4097));
    expect(await within(aside).findByRole("alert")).toHaveTextContent("at most 4096 bytes");
    expect(write).not.toHaveBeenCalled();
  });
});
