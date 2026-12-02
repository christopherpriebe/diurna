import { screen, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { commitField, field, openItem, shows } from "./test/detailPanel";
import { createFakeApi, emptyPluginsUpdate } from "./test/fakeApi";
import { makeItem, makeOccurrence, makePlugin } from "./test/fixtures";
import { createLoggedApi } from "./test/loggedApi";
import { renderApp } from "./test/renderApp";

describe("week stats in the sidebar", () => {
  const stat = (plugin: string, label: string, value: string, stale = false) => ({
    plugin,
    stats: [{ label, value }],
    stale,
  });

  it("shows the plugins' stats as they worded them, above the task block time", async () => {
    const api = createFakeApi({
      occurrences: [
        makeOccurrence("b1", "2026-10-13", [540, 840], { type_id: "core/block", actual: { start: 540, end: 855 } }),
        makeOccurrence("b2", "2026-10-15", [540, 780], { type_id: "core/block" }),
      ],
      overrides: {
        pluginState: async () =>
          emptyPluginsUpdate({
            revision: 1,
            planned: ["core-sleep", "demo-running"],
            plugins: [makePlugin("core-sleep", "Sleep"), makePlugin("demo-running", "Running")],
            stats: [stat("demo-running", "Running", "6 / 27 km"), stat("core-sleep", "Sleep, avg", "6h 58m / 7h 30m")],
          }),
      },
    });
    renderApp({ api });
    const stats = await screen.findByRole("region", { name: "This week" });
    expect(await within(stats).findByText("6h 58m / 7h 30m")).toBeInTheDocument();
    expect(within(stats).getByText("6 / 27 km")).toBeInTheDocument();
    expect(within(stats).getByText("5h 15m / 9h")).toBeInTheDocument();
    const labels = within(stats).getAllByRole("term").map((t) => t.textContent);
    expect(labels).toEqual(["Sleep, avg", "Running", "Task blocks"]);
    expect(within(stats).getByText(/5h 15m done of 9h planned/)).toBeInTheDocument();
    expect(within(stats).getByText("Planned time")).toBeInTheDocument();
    expect(within(stats).getByText("What actually happened")).toBeInTheDocument();
    const key = within(stats).getByRole("list", { name: "Key" });
    expect(within(key).getByText("Overhead (commute, shower…)")).toBeInTheDocument();
    expect(key.querySelectorAll(".sb-sw")).toHaveLength(3);
    expect(key.querySelector(".sb-sw-overhead")).toHaveAttribute("aria-hidden", "true");
  });

  it("says a plugin's stat is its last known value when the plugin could not update it", async () => {
    const api = createFakeApi({
      overrides: {
        pluginState: async () =>
          emptyPluginsUpdate({
            revision: 1,
            planned: ["core-sleep"],
            plugins: [makePlugin("core-sleep", "Sleep")],
            stats: [stat("core-sleep", "Sleep, avg", "— / 8h", true)],
          }),
      },
    });
    renderApp({ api });
    const stats = await screen.findByRole("region", { name: "This week" });
    expect(await within(stats).findByText(/Last known value; Sleep could not update it/)).toBeInTheDocument();
  });

  it("has no sleep row without a sleep plugin, and says when no block is planned", async () => {
    renderApp();
    const stats = await screen.findByRole("region", { name: "This week" });
    expect(within(stats).getByText("none planned")).toBeInTheDocument();
    expect(within(stats).queryByText("Sleep, avg")).toBeNull();
  });

  it("shows the plugins' rows for any week, since they summarise the range on screen", async () => {
    const api = createFakeApi({
      occurrences: [makeOccurrence("b1", "2026-10-21", [540, 600], { type_id: "core/block" })],
      overrides: {
        pluginState: async () =>
          emptyPluginsUpdate({
            revision: 1,
            planned: ["core-sleep"],
            plugins: [makePlugin("core-sleep", "Sleep")],
            stats: [stat("core-sleep", "Sleep, avg", "6h 58m / 7h 30m")],
          }),
      },
    });
    renderApp({ api });
    const current = await screen.findByRole("region", { name: "This week" });
    expect(await within(current).findByText("6h 58m / 7h 30m")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Next week" }));
    const next = await screen.findByRole("region", { name: "Week of Oct 19" });
    expect(await within(next).findByText("0m / 1h")).toBeInTheDocument();
    expect(within(next).getByText("Sleep, avg")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Today" }));
    expect(await screen.findByText("6h 58m / 7h 30m")).toBeInTheDocument();
  });

  it("puts the plugins' rows under the range they summarise in the day and month views, apart from the week's task blocks", async () => {
    const api = createFakeApi({
      occurrences: [makeOccurrence("b1", "2026-10-13", [540, 600], { type_id: "core/block" })],
      overrides: {
        pluginState: async () =>
          emptyPluginsUpdate({
            revision: 1,
            planned: ["core-sleep"],
            plugins: [makePlugin("core-sleep", "Sleep")],
            stats: [stat("core-sleep", "Sleep, avg, today", "7h / 8h")],
          }),
      },
    });
    renderApp({ api });
    // The week view: one block, "This week".
    const week = await screen.findByRole("region", { name: "This week" });
    expect(await within(week).findByText("Sleep, avg, today")).toBeInTheDocument();
    // The day view: the plugins' rows have their own heading, the week keeps the task blocks.
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    const day = await screen.findByRole("region", { name: "Today" });
    // The heading says "Today", so the label does not repeat it.
    expect(within(day).getByText("Sleep, avg")).toBeInTheDocument();
    expect(within(day).queryByText("Task blocks")).toBeNull();
    const thisWeek = screen.getByRole("region", { name: "This week" });
    expect(within(thisWeek).getByText("Task blocks")).toBeInTheDocument();
    expect(within(thisWeek).queryByText("Sleep, avg")).toBeNull();
    // The month view.
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    const month = await screen.findByRole("region", { name: "This month" });
    // "today" is not the phrase of the month: that label is left as the plugin worded it.
    expect(within(month).getByText("Sleep, avg, today")).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "This week" })).getByText("Task blocks")).toBeInTheDocument();
  });

  it("drops the range phrase from the labels under a range heading", async () => {
    const api = createFakeApi({
      overrides: {
        pluginState: async () =>
          emptyPluginsUpdate({
            revision: 1,
            planned: ["core-sleep"],
            plugins: [makePlugin("core-sleep", "Sleep")],
            stats: [stat("core-sleep", "Sleep, avg, this month", "7h / 8h"), stat("core-sleep", "Current level", "Bloodbath, this month")],
          }),
      },
    });
    renderApp({ api });
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    const month = await screen.findByRole("region", { name: "This month" });
    expect(within(month).getByText("Sleep, avg")).toBeInTheDocument();
    expect(within(month).queryByText("Sleep, avg, this month")).toBeNull();
    // Only a trailing phrase goes; a value is never touched.
    expect(within(month).getByText("Bloodbath, this month")).toBeInTheDocument();
  });

  it("counts the plugins in the footer", async () => {
    const api = createFakeApi({
      overrides: {
        pluginState: async () =>
          emptyPluginsUpdate({ revision: 1, plugins: [makePlugin("core-sleep", "Sleep"), makePlugin("demo-running", "Running")] }),
      },
    });
    renderApp({ api });
    expect(await screen.findByText("Saved locally · 2 plugins")).toBeInTheDocument();
  });

  it("follows the selected week, named once it is not the current one", async () => {
    const api = createFakeApi({
      occurrences: [makeOccurrence("b1", "2026-10-21", [540, 600], { type_id: "core/block" })],
    });
    renderApp({ api });
    await screen.findByRole("region", { name: "This week" });
    await userEvent.click(screen.getByRole("button", { name: "Next week" }));
    const stats = await screen.findByRole("region", { name: "Week of Oct 19" });
    expect(await within(stats).findByText("0m / 1h")).toBeInTheDocument();
  });

  it("reads the whole week in the day view", async () => {
    const api = createFakeApi({
      occurrences: [makeOccurrence("b1", "2026-10-16", [540, 600], { type_id: "core/block" })],
    });
    renderApp({ api });
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    const stats = await screen.findByRole("region", { name: "This week" });
    expect(await within(stats).findByText("0m / 1h")).toBeInTheDocument();
    expect(api.occurrenceCalls.some((c) => c.from <= "2026-10-12" && c.to >= "2026-10-18")).toBe(true);
  });

  it("follows an actual typed in the panel", async () => {
    const block = makeItem("blk", { type_id: "core/block", title: "Deep work", dur_min: 120 });
    const logged = createLoggedApi({
      items: [block],
      occurrences: [makeOccurrence("blk", "2026-10-13", [540, 660], { type_id: "core/block", title: "Deep work" })],
    });
    renderApp({ api: logged.api });
    const stats = await screen.findByRole("region", { name: "This week" });
    await within(stats).findByText("0m / 2h");
    await openItem(/^Deep work/);
    await shows("Deep work");
    commitField(field("Actual start"), "09:00");
    commitField(field("Actual end"), "10:30");
    expect(await within(stats).findByText("1h 30m / 2h")).toBeInTheDocument();
  });
});
