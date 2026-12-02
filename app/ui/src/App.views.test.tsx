import { fireEvent, screen, waitFor, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { tick } from "./test/async";
import { ApiError } from "./lib/api";
import { createFakeApi } from "./test/fakeApi";
import { deepWork, makeOccurrence } from "./test/fixtures";
import { mockNarrow, restoreMatchMedia } from "./test/narrow";
import { renderApp } from "./test/renderApp";

const heading = () => screen.getByRole("heading", { level: 1 }).textContent;
/** The month cell of a date. */
const dayCell = (date: string) => {
  const el = document.querySelector<HTMLElement>(`[role="cell"][data-date="${date}"]`);
  if (!el) throw new Error(`no month cell for ${date}`);
  return el;
};
const press = (key: string) => fireEvent.keyDown(document.body, { key });

afterEach(() => {
  restoreMatchMedia();
  vi.restoreAllMocks();
});

describe("navigation", () => {
  it("steps weeks with the buttons and loads each week", async () => {
    const api = createFakeApi();
    renderApp({ api });
    await userEvent.click(screen.getByRole("button", { name: "Next week" }));
    expect(heading()).toBe("Oct 19 – 25, 2026");
    await userEvent.click(screen.getByRole("button", { name: "Previous week" }));
    await userEvent.click(screen.getByRole("button", { name: "Previous week" }));
    expect(heading()).toBe("Oct 5 – 11, 2026");
    await waitFor(() => expect(api.occurrenceCalls.at(-1)).toEqual({ from: "2026-10-05", to: "2026-10-12" }));
    expect(screen.getByRole("group", { name: "Monday, October 5" })).toBeInTheDocument();
  });

  it("returns to the current week with Today", async () => {
    renderApp();
    await userEvent.click(screen.getByRole("button", { name: "Next week" }));
    await userEvent.click(screen.getByRole("button", { name: "Today" }));
    expect(heading()).toBe("Oct 12 – 18, 2026");
  });

  it("does not reload when only the selection moves inside the range", async () => {
    const api = createFakeApi();
    renderApp({ api });
    await waitFor(() => expect(api.occurrenceCalls).toHaveLength(1));
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await waitFor(() => expect(api.occurrenceCalls).toHaveLength(2));
    await userEvent.click(dayCell("2026-10-22"));
    expect(dayCell("2026-10-22")).toHaveTextContent("Selected");
    await tick();
    expect(api.occurrenceCalls).toHaveLength(2);
  });
});

describe("view modes", () => {
  it("titles and steps each mode", async () => {
    const api = createFakeApi();
    renderApp({ api });
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();

    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    expect(heading()).toBe("Wed, Oct 14, 2026");
    expect(screen.getByRole("region", { name: "Day" })).toBeInTheDocument();
    expect(screen.getAllByRole("group")).toHaveLength(1);
    // The day view's data is the selected week (so ←/→ inside it reads nothing); some read covers the day.
    await waitFor(() =>
      expect(api.occurrenceCalls.some((c) => c.from <= "2026-10-14" && c.to >= "2026-10-15")).toBe(true),
    );
    await userEvent.click(screen.getByRole("button", { name: "Next day" }));
    expect(heading()).toBe("Thu, Oct 15, 2026");

    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    expect(heading()).toBe("October 2026");
    expect(screen.getByRole("table", { name: "Month" })).toBeInTheDocument();
    await waitFor(() => expect(api.occurrenceCalls.at(-1)).toEqual({ from: "2026-09-28", to: "2026-11-01" }));
    await userEvent.click(screen.getByRole("button", { name: "Next month" }));
    expect(heading()).toBe("November 2026");
    expect(screen.getAllByRole("cell")).toHaveLength(42);
  });

  it("keeps the selected date across switches", async () => {
    renderApp();
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await userEvent.click(dayCell("2026-10-22"));
    await userEvent.click(screen.getByRole("radio", { name: "Week" }));
    expect(heading()).toBe("Oct 19 – 25, 2026");
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    expect(heading()).toBe("Thu, Oct 22, 2026");
  });

  it("opens a day from the month's number button", async () => {
    renderApp();
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await userEvent.click(screen.getByRole("button", { name: "Open Tuesday, October 27" }));
    expect(heading()).toBe("Tue, Oct 27, 2026");
    expect(screen.getByRole("radio", { name: "Day" })).toBeChecked();
  });

  it("opens a day from an N more button", async () => {
    const many = [1, 2, 3, 4].map((n) => makeOccurrence(`i${n}`, "2026-10-13", [n * 60, n * 60 + 30]));
    renderApp({ api: createFakeApi({ occurrences: many }) });
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await userEvent.click(await screen.findByRole("button", { name: "1 more on Tuesday, October 13" }));
    expect(heading()).toBe("Tue, Oct 13, 2026");
  });

  it("shows loaded items in the month and the day view", async () => {
    renderApp({ api: createFakeApi({ occurrences: [deepWork] }) });
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    expect(await screen.findByRole("button", { name: "Deep work, Tue 9–11am, planned" })).toHaveTextContent("9am Deep work");
    await userEvent.click(screen.getByRole("button", { name: "Open Tuesday, October 13" }));
    const col = screen.getByRole("group", { name: "Tuesday, October 13" });
    expect(await within(col).findByRole("button", { name: "Deep work, Tue 9–11am, planned" })).toBeInTheDocument();
  });

  it("names the failed range in the error strip", async () => {
    const api = createFakeApi({ occurrencesError: new ApiError("internal", "locked") });
    renderApp({ api });
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not load this month: locked");
  });

  it("rolls from January 31 to February", async () => {
    renderApp({ clock: () => new Date(2027, 0, 31, 9, 0) });
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    expect(heading()).toBe("January 2027");
    await userEvent.click(screen.getByRole("button", { name: "Next month" }));
    expect(heading()).toBe("February 2027");
    await userEvent.click(screen.getByRole("button", { name: "Previous month" }));
    expect(heading()).toBe("January 2027");
  });

  it("scrolls the grid to now on mount and on Today, and keeps its place when switching views or stepping", async () => {
    // A scroll container that keeps what is set, as a browser does: the grid stores what it reads back.
    const real = Object.getOwnPropertyDescriptor(Element.prototype, "scrollTop");
    const scrollSet = vi.fn();
    vi.spyOn(HTMLElement.prototype, "scrollTop", "set").mockImplementation(function (this: HTMLElement, value: number) {
      scrollSet(value);
      real?.set?.call(this, value);
    });
    renderApp();
    expect(scrollSet).toHaveBeenCalledTimes(1); // on mount
    expect(scrollSet).toHaveBeenLastCalledWith(426); // 2:20pm: 516px, minus 2.5 hours
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    expect(scrollSet).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    // A new grid opens where the last one was (D53): it is placed once, on the remembered position.
    expect(scrollSet).toHaveBeenCalledTimes(2);
    expect(scrollSet).toHaveBeenLastCalledWith(426);
    await userEvent.click(screen.getByRole("button", { name: "Next day" }));
    expect(scrollSet).toHaveBeenCalledTimes(2); // stepping does not scroll
    await userEvent.click(screen.getByRole("button", { name: "Today" }));
    expect(scrollSet).toHaveBeenCalledTimes(3);
    expect(scrollSet).toHaveBeenLastCalledWith(426);
  });
});

describe("scroll_position_survives_week_change", () => {
  const area = () => document.querySelector<HTMLElement>(".wk-scroll") as HTMLElement;

  it("keeps where the user scrolled to through week steps, a view switch and a reload", async () => {
    renderApp();
    area().scrollTop = 123;
    fireEvent.scroll(area());
    await userEvent.click(screen.getByRole("button", { name: "Next week" }));
    expect(area().scrollTop).toBe(123);
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    expect(area().scrollTop).toBe(123); // a new grid, opened where the last one was
    area().scrollTop = 500;
    fireEvent.scroll(area());
    await userEvent.click(screen.getByRole("radio", { name: "Month" }));
    await userEvent.click(screen.getByRole("radio", { name: "Week" }));
    expect(area().scrollTop).toBe(500);
  });
});

describe("keyboard shortcuts", () => {
  it("switches modes with d, w and m", () => {
    renderApp();
    press("d");
    expect(screen.getByRole("radio", { name: "Day" })).toBeChecked();
    press("m");
    expect(screen.getByRole("radio", { name: "Month" })).toBeChecked();
    press("w");
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
  });

  it("steps with the arrows and returns with t", () => {
    renderApp();
    press("ArrowRight");
    press("ArrowRight");
    expect(heading()).toBe("Oct 26 – Nov 1, 2026");
    press("ArrowLeft");
    expect(heading()).toBe("Oct 19 – 25, 2026");
    press("t");
    expect(heading()).toBe("Oct 12 – 18, 2026");
  });

  it("focuses the quick-add line with / and n", () => {
    renderApp();
    const input = screen.getByRole("combobox", { name: "Quick add" });
    press("/");
    expect(input).toHaveFocus();
    input.blur();
    press("n");
    expect(input).toHaveFocus();
  });

  it("does not type the shortcut key into the quick-add line", async () => {
    renderApp();
    await userEvent.keyboard("/");
    const input = screen.getByRole("combobox", { name: "Quick add" });
    expect(input).toHaveFocus();
    expect(input).toHaveValue("");
  });

  it("ignores shortcuts while typing in a field", async () => {
    renderApp();
    const input = screen.getByRole("combobox", { name: "Quick add" });
    await userEvent.click(input);
    await userEvent.keyboard("mdt{ArrowRight}");
    expect(input).toHaveValue("mdt");
    expect(heading()).toBe("Oct 12 – 18, 2026");
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
  });

  it("leaves a field on Escape, after which shortcuts work again", async () => {
    renderApp();
    const input = screen.getByRole("combobox", { name: "Quick add" });
    await userEvent.click(input);
    await userEvent.keyboard("{Escape}");
    expect(input).not.toHaveFocus();
    await userEvent.keyboard("m");
    expect(screen.getByRole("radio", { name: "Month" })).toBeChecked();
  });

  it("ignores shortcuts with modifiers", () => {
    renderApp();
    fireEvent.keyDown(document.body, { key: "m", metaKey: true });
    fireEvent.keyDown(document.body, { key: "ArrowRight", ctrlKey: true });
    expect(heading()).toBe("Oct 12 – 18, 2026");
  });

  it("accepts f and ⌘K for search without breaking anything yet", () => {
    renderApp();
    press("f");
    fireEvent.keyDown(document.body, { key: "k", metaKey: true });
    fireEvent.click(screen.getByRole("button", { name: "Search" }));
    expect(heading()).toBe("Oct 12 – 18, 2026");
  });

  it("does not step the view when an arrow moves the view switch", async () => {
    renderApp();
    screen.getByRole("radio", { name: "Week" }).focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("radio", { name: "Month" })).toBeChecked();
    expect(heading()).toBe("October 2026");
  });
});

describe("narrow window", () => {
  it("shows the day view in place of the week, with Day and Month in the switch", () => {
    mockNarrow(true);
    renderApp();
    expect(screen.getByRole("region", { name: "Day" })).toBeInTheDocument();
    expect(heading()).toBe("Wed, Oct 14, 2026");
    expect(screen.getAllByRole("radio").map((r) => r.getAttribute("aria-checked"))).toEqual(["true", "false"]);
    expect(screen.queryByRole("radio", { name: "Week" })).toBeNull();
    expect(screen.getByRole("button", { name: "Next day" })).toBeInTheDocument();
  });

  it("keeps the month view available and opens a tapped day in the day view", async () => {
    mockNarrow(true);
    renderApp();
    press("m");
    expect(screen.getByRole("table", { name: "Month" })).toBeInTheDocument();
    await userEvent.click(dayCell("2026-10-22"));
    expect(heading()).toBe("Thu, Oct 22, 2026");
    expect(screen.getByRole("region", { name: "Day" })).toBeInTheDocument();
  });

  it("ignores the week shortcut's mode while narrow, and restores it when wide", () => {
    const setNarrow = mockNarrow(true);
    renderApp();
    press("w");
    expect(screen.getByRole("region", { name: "Day" })).toBeInTheDocument();
    setNarrow(false);
    expect(screen.getByRole("region", { name: "Week" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Week" })).toBeChecked();
  });

  it("switches to the day view when the window shrinks, but stays in the month view", () => {
    const setNarrow = mockNarrow(false);
    renderApp();
    expect(screen.getByRole("region", { name: "Week" })).toBeInTheDocument();
    setNarrow(true);
    expect(screen.getByRole("region", { name: "Day" })).toBeInTheDocument();
    press("m");
    setNarrow(false);
    setNarrow(true);
    expect(screen.getByRole("table", { name: "Month" })).toBeInTheDocument();
  });
});

describe("day headers", () => {
  const head = (name: RegExp) => screen.getByRole("button", { name });

  it("select a day in the week view, and quick-add then parses against it", async () => {
    const parseReadings = vi.fn(async () => []);
    renderApp({ api: createFakeApi({ overrides: { parseReadings } }) });
    await userEvent.click(head(/^Thu 15/));
    expect(head(/^Thu 15/)).toHaveAttribute("aria-current", "date");
    expect(heading()).toBe("Oct 12 – 18, 2026");
    await userEvent.type(screen.getByRole("combobox", { name: "Quick add" }), "gym");
    await waitFor(() => expect(parseReadings).toHaveBeenCalled());
    expect(parseReadings).toHaveBeenLastCalledWith("gym", "2026-10-15");
  });

  it("form a seven-day strip in the day view that changes the column and the title", async () => {
    renderApp();
    await userEvent.click(screen.getByRole("radio", { name: "Day" }));
    const strip = () => [...document.querySelectorAll<HTMLElement>("button.wk-head")];
    expect(strip().map((b) => b.dataset.date)).toEqual([
      "2026-10-12",
      "2026-10-13",
      "2026-10-14",
      "2026-10-15",
      "2026-10-16",
      "2026-10-17",
      "2026-10-18",
    ]);
    expect(screen.getAllByRole("group")).toHaveLength(1);
    expect(heading()).toBe("Wed, Oct 14, 2026");
    expect(head(/^Wed 14/)).toHaveAttribute("aria-current", "date");

    await userEvent.click(head(/^Sat 17/));
    expect(heading()).toBe("Sat, Oct 17, 2026");
    expect(document.querySelector(".wk-col")).toHaveAttribute("data-date", "2026-10-17");
    expect(head(/^Sat 17/)).toHaveAttribute("aria-current", "date");
    expect(head(/^Wed 14/)).not.toHaveAttribute("aria-current");
    expect(strip()).toHaveLength(7);
  });

  it("keeps keyboard focus on a header when ArrowRight changes the week", async () => {
    renderApp();
    head(/^Tue 13/).focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(heading()).toBe("Oct 19 – 25, 2026");
    expect(document.activeElement).toHaveClass("wk-head");
    expect(document.activeElement).toHaveAttribute("data-date", "2026-10-20");
  });
});
