import { waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { climbing, stored, weeklySession, weeklySessionOccurrence } from "./test/climbing";
import { openItem } from "./test/detailPanel";
import { DAY, setup } from "./test/pluginPanel";

const V4 = { grade: { text: "V4" }, status: { choice: "sent" } };
const V5 = { grade: { text: "V5" }, status: { choice: "sent" } };
const old = (text: string) => [{ plugin: "climbing", plan: [{ key: "climbs", value: { text } }], actual: [] }];

async function openWeekly(options: Parameters<typeof setup>[0]) {
  const harness = setup({ item: weeklySession, occurrence: weeklySessionOccurrence, plugins: [climbing], ...options });
  const aside = await openItem(/^Weekly wall/);
  await within(aside).findByRole("region", { name: "Climbs" });
  return { ...harness, aside };
}

describe("a rows field of a repeating item (D23)", () => {
  it("says a table is this day's own and Use series value brings the series' back", async () => {
    const { aside, clear } = await openWeekly({ data: stored([V4]), overrides: { [DAY]: stored([V5]) } });
    expect(within(aside).getByLabelText("Climbs row 1 Grade")).toHaveValue("V5");
    expect(within(aside).getByText(/This day only/)).toBeInTheDocument();
    await userEvent.click(within(aside).getByRole("button", { name: "Use series value for Climbs" }));
    await waitFor(() => expect(clear).toHaveBeenCalledWith({ item_id: "s2", date: DAY, plugin: "climbing", key: "climbs", phase: "plan" }));
    await waitFor(() => expect(within(aside).getByLabelText("Climbs row 1 Grade")).toHaveValue("V4"));
  });

  it("does not mark the series' own table", async () => {
    const { aside } = await openWeekly({ data: stored([V4]) });
    expect(within(aside).queryByText(/This day only/)).toBeNull();
  });

  it("writes an empty table as this day's value when emptying would only clear what the series has", async () => {
    const { aside, write, clear } = await openWeekly({ data: stored([V4]) });
    await userEvent.click(within(aside).getByRole("button", { name: "Remove row 1" }));
    await waitFor(() => expect(write).toHaveBeenCalledWith({ item_id: "s2", date: DAY, plugin: "climbing", key: "climbs", phase: "plan" }, { rows: [] }));
    expect(clear).not.toHaveBeenCalled();
    expect(await within(aside).findByText("No rows yet.")).toBeInTheDocument();
  });

  it("writes an empty table for the day when the day's own table is emptied and the series has one", async () => {
    const { aside, write, clear } = await openWeekly({ data: stored([V4]), overrides: { [DAY]: stored([V5]) } });
    await userEvent.click(within(aside).getByRole("button", { name: "Remove row 1" }));
    await waitFor(() => expect(write).toHaveBeenCalledWith({ item_id: "s2", date: DAY, plugin: "climbing", key: "climbs", phase: "plan" }, { rows: [] }));
    expect(clear).not.toHaveBeenCalled();
  });

  it("clears the day's own table when the series has none", async () => {
    const { aside, clear } = await openWeekly({ data: [], overrides: { [DAY]: stored([V5]) } });
    await userEvent.click(within(aside).getByRole("button", { name: "Remove row 1" }));
    await waitFor(() => expect(clear).toHaveBeenCalledWith({ item_id: "s2", date: DAY, plugin: "climbing", key: "climbs", phase: "plan" }));
  });

  it("clears the series' table from All days, and says so when the series has none", async () => {
    const first = await openWeekly({ data: stored([V4]) });
    await userEvent.click(within(first.aside).getByRole("radio", { name: "All days" }));
    await userEvent.click(within(first.aside).getByRole("button", { name: "Remove row 1" }));
    await waitFor(() => expect(first.clear).toHaveBeenCalledWith({ item_id: "s2", date: null, plugin: "climbing", key: "climbs", phase: "plan" }));
  });

  it("refuses to empty from All days when there is no series table, and keeps the day's", async () => {
    const { aside, clear } = await openWeekly({ data: [], overrides: { [DAY]: stored([V5]) } });
    await userEvent.click(within(aside).getByRole("radio", { name: "All days" }));
    expect(within(aside).getByText(/All days will not change it/)).toBeInTheDocument();
    await userEvent.click(within(aside).getByRole("button", { name: "Remove row 1" }));
    expect(await within(aside).findByText("There is no series value to clear; this day has its own.")).toBeInTheDocument();
    expect(clear).not.toHaveBeenCalled();
  });

  it("writes edits to the series from All days, which a day's own table hides", async () => {
    const { aside, write } = await openWeekly({ data: stored([V4]), overrides: { [DAY]: stored([V5]) } });
    await userEvent.click(within(aside).getByRole("radio", { name: "All days" }));
    await userEvent.click(within(aside).getByRole("button", { name: "Add row" }));
    await userEvent.type(within(aside).getByLabelText("Climbs row 2 Grade"), "V6{Enter}");
    await waitFor(() => expect(write).toHaveBeenCalledWith({ item_id: "s2", date: null, plugin: "climbing", key: "climbs", phase: "plan" }, { rows: [V5, { grade: { text: "V6" }, status: { choice: "sent" } }] }));
  });

  it("does not clear an old-format series value from This day: it says so and clears nothing", async () => {
    const { aside, clear } = await openWeekly({ data: old("V4 x3") });
    await userEvent.click(within(aside).getByRole("button", { name: "Clear Climbs" }));
    expect(await within(aside).findByText("This is the series value; choose All days to clear it.")).toBeInTheDocument();
    expect(clear).not.toHaveBeenCalled();
    expect(within(aside).getByText("Old format")).toBeInTheDocument();
  });

  it("clears an old-format series value from All days", async () => {
    const { aside, clear } = await openWeekly({ data: old("V4 x3") });
    await userEvent.click(within(aside).getByRole("radio", { name: "All days" }));
    await userEvent.click(within(aside).getByRole("button", { name: "Clear Climbs" }));
    await waitFor(() => expect(clear).toHaveBeenCalledWith({ item_id: "s2", date: null, plugin: "climbing", key: "climbs", phase: "plan" }));
  });

  it("clears an old-format value that is this day's own, from either scope", async () => {
    const { aside, clear } = await openWeekly({ data: stored([V4]), overrides: { [DAY]: old("V5 x2") } });
    await userEvent.click(within(aside).getByRole("radio", { name: "All days" }));
    await userEvent.click(within(aside).getByRole("button", { name: "Clear Climbs" }));
    await waitFor(() => expect(clear).toHaveBeenCalledWith({ item_id: "s2", date: DAY, plugin: "climbing", key: "climbs", phase: "plan" }));
  });
});
