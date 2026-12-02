import { fireEvent, screen, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { tick } from "./test/async";
import { createFakeApi } from "./test/fakeApi";
import { makeOccurrence } from "./test/fixtures";
import { renderApp } from "./test/renderApp";

const press = (key: string) => fireEvent.keyDown(document.body, { key });
const heading = () => screen.getByRole("heading", { level: 1 }).textContent;

/** The labels of the items the day column draws (a button per item), in the order they are drawn. */
const dayItems = () =>
  within(screen.getByRole("group"))
    .queryAllByRole("button")
    .map((b) => b.getAttribute("aria-label") ?? "")
    .filter((label) => /planned|logged|actual/.test(label));

/** The week of Mon 12 to Sun 18 October 2026 (the clock is Wed 14), with what lies around it. */
const STORED = [
  makeOccurrence("sun-late", "2026-10-11", [1380, 1560]), // 23:00 to 02:00: crosses midnight into Monday
  makeOccurrence("mon", "2026-10-12", [540, 600]),
  makeOccurrence("tue", "2026-10-13", [540, 600]),
  makeOccurrence("wed", "2026-10-14", [540, 600]),
  makeOccurrence("thu", "2026-10-15", [540, 600]),
  makeOccurrence("sun", "2026-10-18", [540, 600]),
  makeOccurrence("next-mon", "2026-10-19", [540, 600]),
];

/** Render the app on a fake api that records the reads of the running timer too, and switch to the day view (Wed 14). */
async function inDayView(occurrences = STORED) {
  const runningItem = vi.fn(async () => null);
  const setVisibleWindow = vi.fn(async () => {});
  const api = createFakeApi({ occurrences, overrides: { runningItem, setVisibleWindow } });
  renderApp({ api });
  await userEvent.click(screen.getByRole("radio", { name: "Day" }));
  await screen.findByRole("heading", { level: 1, name: "Wed, Oct 14, 2026" });
  await tick();
  return { api, runningItem, setVisibleWindow };
}

describe("stepping through the day view", () => {
  it("reads nothing when switching from the week to the day and when stepping inside the week", async () => {
    const { api, runningItem } = await inDayView();
    // The week view already loaded the week the day belongs to.
    expect(api.occurrenceCalls).toEqual([{ from: "2026-10-12", to: "2026-10-19" }]);
    const timerReads = runningItem.mock.calls.length;

    for (const key of ["ArrowLeft", "ArrowLeft", "ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight", "ArrowRight"]) {
      press(key);
      await tick();
    }
    expect(heading()).toBe("Sun, Oct 18, 2026");
    expect(api.occurrenceCalls).toHaveLength(1);
    expect(runningItem).toHaveBeenCalledTimes(timerReads);
  });

  it("reads once when a step crosses into another week, and not again for the stats", async () => {
    const { api } = await inDayView();
    for (let i = 0; i < 4; i++) press("ArrowRight"); // Wed to Sun
    await tick();
    expect(api.occurrenceCalls).toHaveLength(1);

    press("ArrowRight");
    await tick();
    expect(heading()).toBe("Mon, Oct 19, 2026");
    expect(api.occurrenceCalls.slice(1)).toEqual([{ from: "2026-10-19", to: "2026-10-26" }]);

    // And back: the week before is read once more (nothing is kept from it), by the one read.
    press("ArrowLeft");
    await tick();
    expect(heading()).toBe("Sun, Oct 18, 2026");
    expect(api.occurrenceCalls.slice(2)).toEqual([{ from: "2026-10-12", to: "2026-10-19" }]);
  });

  it("shows only the selected day's items after each step", async () => {
    await inDayView();
    expect(dayItems()).toEqual(["wed, Wed 9–10am, planned"]);
    press("ArrowRight");
    await tick();
    expect(dayItems()).toEqual(["thu, Thu 9–10am, planned"]);
    press("ArrowRight");
    await tick();
    expect(dayItems()).toEqual([]); // Fri
    press("ArrowLeft");
    press("ArrowLeft");
    press("ArrowLeft");
    await tick();
    expect(heading()).toBe("Tue, Oct 13, 2026");
    expect(dayItems()).toEqual(["tue, Tue 9–10am, planned"]);
  });

  it("shows a span that crosses midnight into the first day of the week, and the first hour of the day after", async () => {
    await inDayView([...STORED, makeOccurrence("early", "2026-10-13", [30, 60])]);
    for (let i = 0; i < 2; i++) press("ArrowLeft"); // Wed to Mon
    await tick();
    expect(heading()).toBe("Mon, Oct 12, 2026");
    // The lookback day (Sun 11) is read for the Monday that opens the week.
    expect(dayItems()).toEqual([
      "sun-late, Sun 11pm–2am (Mon), planned, continued",
      "mon, Mon 9–10am, planned",
      "early, Tue 12:30–1am, planned",
    ]);
  });

  it("shows the first hour of the Monday after the week on its Sunday", async () => {
    await inDayView([...STORED, makeOccurrence("next-mon", "2026-10-19", [30, 60])]);
    for (let i = 0; i < 4; i++) press("ArrowRight"); // Wed to Sun
    await tick();
    expect(heading()).toBe("Sun, Oct 18, 2026");
    expect(dayItems()).toContain("next-mon, Mon 12:30–1am, planned");
  });

  it("keeps the plugins' visible window on the selected day (and the day after)", async () => {
    const { setVisibleWindow } = await inDayView();
    expect(setVisibleWindow).toHaveBeenLastCalledWith("2026-10-14", "2026-10-15");
    press("ArrowRight");
    await tick();
    expect(setVisibleWindow).toHaveBeenLastCalledWith("2026-10-15", "2026-10-16");
  });

  it("keeps the week's stats the same on every day of the week and moves them with the week", async () => {
    const blocks = [
      makeOccurrence("b1", "2026-10-12", [540, 660], { type_id: "core/block" }),
      makeOccurrence("b2", "2026-10-16", [540, 600], { type_id: "core/block" }),
      makeOccurrence("b3", "2026-10-19", [540, 600], { type_id: "core/block" }),
    ];
    await inDayView(blocks);
    const taskBlocks = async (name: string) => {
      const region = await screen.findByRole("region", { name });
      return within(region).getByText("Task blocks").nextElementSibling?.textContent?.split(".")[0];
    };
    expect(await taskBlocks("This week")).toBe("0m / 3h");
    for (let i = 0; i < 3; i++) {
      press("ArrowRight"); // Thu, Fri, Sat
      await tick();
      expect(await taskBlocks("This week")).toBe("0m / 3h");
    }
    for (let i = 0; i < 5; i++) press("ArrowLeft"); // Sat to Mon
    await tick();
    expect(heading()).toBe("Mon, Oct 12, 2026");
    expect(await taskBlocks("This week")).toBe("0m / 3h");
    for (let i = 0; i < 7; i++) press("ArrowRight");
    await tick();
    expect(heading()).toBe("Mon, Oct 19, 2026");
    expect(await taskBlocks("Week of Oct 19")).toBe("0m / 1h");
  });
});
