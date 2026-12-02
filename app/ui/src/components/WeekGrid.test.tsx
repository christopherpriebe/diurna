import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import userEvent from "@testing-library/user-event";
import { createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Occurrence } from "../lib/api";
import { weekDays } from "../lib/dates";
import { DESIGN_WINDOW, type GridWindow } from "../lib/layout";
import { type RunningTimer } from "../lib/running";
import { makeOccurrence as occ } from "../test/fixtures";
import { WeekGrid } from "./WeekGrid";

const DAYS = weekDays("2026-10-12");
const WED_NOW = new Date(2026, 9, 14, 14, 20, 0); // Wednesday 2:20pm

const OCCURRENCES: Occurrence[] = [
  occ("Deep work", "2026-10-13", [540, 660], { actual: { start: 545, end: 665 } }),
  occ("Standup", "2026-10-13", [600, 630]),
  occ("Review", "2026-10-13", [610, 700]),
  occ("Sleep", "2026-10-12", [1410, 1860]),
  occ("Gym", "2026-10-15", [1080, 1140]),
];

/** A two-hour call, tall enough for the second line. */
const LONG_CALL: Occurrence[] = [occ("Call", "2026-10-14", [840, 960])];
const RUNNING_OCCURRENCES: Occurrence[] = [occ("Call", "2026-10-14", [840, 900])];
/** A timer on the Wednesday call, started at 2:05pm. */
const CALL_TIMER: RunningTimer = { itemId: "Call", date: "2026-10-14", sinceMs: new Date(2026, 9, 14, 14, 5).getTime() };

function column(name: string): HTMLElement {
  return screen.getByRole("group", { name });
}

function renderGridIn(
  overrides: {
    clock?: () => Date;
    occurrences?: Occurrence[];
    onSelect?: () => void;
    selectedKey?: string | null;
    window?: GridWindow;
    running?: RunningTimer | null;
    selected?: string;
    onSelectDay?: (date: string) => void;
  } = {},
) {
  return render(() => (
    <WeekGrid
      days={DAYS}
      selected={overrides.selected ?? "2026-10-14"}
      onSelectDay={overrides.onSelectDay ?? (() => {})}
      occurrences={overrides.occurrences ?? OCCURRENCES}
      clock={overrides.clock ?? (() => WED_NOW)}
      onSelect={overrides.onSelect ?? (() => {})}
      window={overrides.window}
      selectedKey={overrides.selectedKey}
      running={overrides.running}
    />
  ));
}

const renderGrid = renderGridIn;

describe("<WeekGrid/> running timer", () => {
  it("fills only the running occurrence with the striped fill, from its start to now", () => {
    const { container } = renderGrid({
      occurrences: [...RUNNING_OCCURRENCES, occ("Gym", "2026-10-14", [1080, 1140], { actual: { start: 1080, end: 1140 } })],
      running: CALL_TIMER,
    });
    expect(container.querySelectorAll(".wk-fill")).toHaveLength(2);
    const running = container.querySelectorAll(".wk-fill--running");
    expect(running).toHaveLength(1);
    expect(column("Wednesday, October 14").contains(running[0] ?? null)).toBe(true);
  });

  it("stripes the box of a running occurrence whose plan is outside the window", () => {
    const { container } = renderGrid({
      occurrences: [occ("Call", "2026-10-14", [300, 330])], // planned 5:00, before the design window's 6:00
      running: CALL_TIMER,
      window: DESIGN_WINDOW,
    });
    const box = container.querySelector(".wk-item");
    expect(box).toHaveClass("wk-item--actual-only", "wk-item--running");
  });

  it("draws a plain fill for a logged actual and none when no timer runs", () => {
    const { container } = renderGrid();
    expect(container.querySelector(".wk-fill")).not.toBeNull();
    expect(container.querySelector(".wk-fill--running")).toBeNull();
  });
});

describe("<WeekGrid/> running timer label", () => {
  it("reads the plan range and the elapsed time on the second line, and in the name", () => {
    renderGrid({ occurrences: LONG_CALL, running: CALL_TIMER });
    const box = screen.getByRole("button", { name: /^Call/ });
    // Started 2:05pm, now 2:20pm.
    expect(box.querySelector(".wk-sub")).toHaveTextContent("2–4pm · live 15m");
    expect(box).toHaveAccessibleName(expect.stringContaining("live 15m"));
  });

  it("counts across midnight: started 23:30 the day before, 00:45 now", () => {
    const timer: RunningTimer = {
      itemId: "Call",
      date: "2026-10-13",
      sinceMs: new Date(2026, 9, 13, 23, 30).getTime(),
    };
    renderGrid({
      occurrences: [occ("Call", "2026-10-13", [1380, 1500])],
      running: timer,
      clock: () => new Date(2026, 9, 14, 0, 45),
    });
    // The tail shows in Wednesday's column too (the whole day is drawn): the first is the head, in the column of its own date.
    const [head, tail] = screen.getAllByRole("button", { name: /^Call/ });
    expect(head?.querySelector(".wk-sub")).toHaveTextContent("live 1h 15m");
    expect(tail).toHaveAccessibleName(expect.stringContaining("live 1h 15m")); // one row tall: no second line
  });

  it("formats hours and minutes like the design, and follows the clock", () => {
    const later = new Date(2026, 9, 14, 15, 20, 0);
    renderGrid({ occurrences: LONG_CALL, running: CALL_TIMER, clock: () => later });
    expect(screen.getByRole("button", { name: /^Call/ }).querySelector(".wk-sub")).toHaveTextContent(
      "2–4pm · live 1h 15m",
    );
  });

  it("leaves other items on the plain range", () => {
    renderGrid({
      occurrences: [...LONG_CALL, occ("Gym", "2026-10-14", [1080, 1140])],
      running: CALL_TIMER,
    });
    const gym = screen.getByRole("button", { name: /^Gym/ });
    expect(gym.querySelector(".wk-sub")).toHaveTextContent("6–7pm");
    expect(gym.getAttribute("aria-label")).not.toContain("live");
  });
});

describe("<WeekGrid/> day headers", () => {
  it("are buttons named by their text and the long date, in order, today marked", () => {
    const { container } = renderGrid();
    const names = [...container.querySelectorAll(".wk-head")].map((b) => b.getAttribute("aria-label"));
    expect(names).toEqual([
      "Mon 12, Monday, October 12",
      "Tue 13, Tuesday, October 13",
      "Wed 14, Wednesday, October 14, today",
      "Thu 15, Thursday, October 15",
      "Fri 16, Friday, October 16",
      "Sat 17, Saturday, October 17",
      "Sun 18, Sunday, October 18",
    ]);
  });

  it("select their date on click and on keyboard activation", async () => {
    const onSelectDay = vi.fn();
    renderGrid({ onSelectDay });
    await userEvent.click(screen.getByRole("button", { name: /^Thu 15/ }));
    expect(onSelectDay).toHaveBeenLastCalledWith("2026-10-15");
    screen.getByRole("button", { name: /^Fri 16/ }).focus();
    await userEvent.keyboard("{Enter}");
    expect(onSelectDay).toHaveBeenLastCalledWith("2026-10-16");
    await userEvent.keyboard(" ");
    expect(onSelectDay).toHaveBeenCalledTimes(3);
    await userEvent.tab();
    expect(screen.getByRole("button", { name: /^Sat 17/ })).toHaveFocus();
  });

  it("mark only the selected day current, and today by name and fill", () => {
    renderGrid({ selected: "2026-10-15" });
    const thu = screen.getByRole("button", { name: /^Thu 15/ });
    expect(thu).toHaveAttribute("aria-current", "date");
    expect(thu).toHaveClass("wk-head--selected");
    expect(thu).not.toHaveAttribute("aria-pressed");
    const wed = screen.getByRole("button", { name: /^Wed 14/ });
    expect(wed).not.toHaveAttribute("aria-current");
    expect(wed).toHaveClass("wk-head--today");
    expect(wed).toHaveAccessibleName(expect.stringMatching(/, today$/));
    expect(document.querySelectorAll(".wk-head[aria-current]")).toHaveLength(1);
  });

  it("show a header strip of other days over a single column", () => {
    const { container } = render(() => (
      <WeekGrid
        days={["2026-10-15"]}
        headerDays={DAYS}
        selected="2026-10-15"
        onSelectDay={() => {}}
        occurrences={OCCURRENCES}
        clock={() => WED_NOW}
        label="Day"
        onSelect={() => {}}
      />
    ));
    expect(container.querySelectorAll(".wk-head")).toHaveLength(7);
    expect(screen.getAllByRole("group")).toHaveLength(1);
    expect(container.querySelector(".wk-head--selected")).toHaveAttribute("data-date", "2026-10-15");
  });

  it("keeps the same button element when the week changes, so focus stays", () => {
    const [days, setDays] = createSignal(DAYS);
    render(() => (
      <WeekGrid
        days={days()}
        selected="2026-10-14"
        onSelectDay={() => {}}
        occurrences={[]}
        clock={() => WED_NOW}
        onSelect={() => {}}
      />
    ));
    const tue = screen.getByRole("button", { name: /^Tue 13/ });
    tue.focus();
    setDays(weekDays("2026-10-19"));
    expect(tue).toHaveFocus();
    expect(tue).toHaveAttribute("data-date", "2026-10-20");
  });
});

describe("<WeekGrid/>", () => {
  it("has a column and header per day, Monday first", () => {
    const { container } = renderGrid();
    const heads = [...container.querySelectorAll(".wk-head")].map((h) => h.textContent);
    expect(heads).toEqual(["Mon12", "Tue13", "Wed14", "Thu15", "Fri16", "Sat17", "Sun18"]);
    expect(screen.getAllByRole("group")).toHaveLength(7);
    expect(column("Monday, October 12")).toHaveAttribute("data-date", "2026-10-12");
  });

  it("emphasises today's header only", () => {
    const { container } = renderGrid();
    const today = container.querySelectorAll(".wk-head--today");
    expect(today).toHaveLength(1);
    expect(today[0]).toHaveAttribute("data-date", "2026-10-14");
    expect(today[0]).toHaveAccessibleName("Wed 14, Wednesday, October 14, today");
    // The initial selection is today as well; no other header is current.
    expect(container.querySelectorAll(".wk-head[aria-current]")).toHaveLength(1);
  });

  it("highlights the item whose id@date is the selected key", () => {
    renderGrid({ selectedKey: "Gym@2026-10-15" });
    const selected = screen.getByRole("button", { name: /^Gym/ });
    expect(selected).toHaveClass("wk-item--selected");
    expect(selected).toHaveAttribute("aria-current", "true");
    expect(document.querySelectorAll(".wk-item--selected")).toHaveLength(1);
    expect(screen.getByRole("button", { name: /^Standup/ })).not.toHaveAttribute("aria-current");
  });

  it("labels the hours in the gutter", () => {
    const { container } = renderGrid();
    const hours = [...container.querySelectorAll(".wk-hour")].map((h) => h.textContent);
    expect(hours[0]).toBe("1am");
    expect(hours).toContain("7am");
    expect(hours).toContain("12pm");
    expect(hours.at(-1)).toBe("12am");
    expect(hours).toHaveLength(24); // 1am to 12am, the whole day (D53)
  });

  it("renders items in their day's column with accessible names", () => {
    renderGrid();
    const tue = within(column("Tuesday, October 13"));
    expect(
      tue.getByRole("button", { name: "Deep work, Tue 9–11am, planned, actual 9:05–11:05am" }),
    ).toBeInTheDocument();
    expect(tue.getByRole("button", { name: "Standup, Tue 10–10:30am, planned" })).toBeInTheDocument();
    expect(
      within(column("Thursday, October 15")).getByRole("button", { name: "Gym, Thu 6–7pm, planned" }),
    ).toBeInTheDocument();
    expect(within(column("Wednesday, October 14")).queryAllByRole("button")).toHaveLength(0);
  });

  it("shows the title and the time range inside the box", () => {
    renderGrid();
    const gym = screen.getByRole("button", { name: /^Gym/ });
    expect(gym).toHaveTextContent("Gym");
    expect(gym).toHaveTextContent("6–7pm");
  });

  it("positions a box from its minutes: 36px per hour from midnight", () => {
    renderGrid();
    const gym = screen.getByRole("button", { name: /^Gym/ });
    expect(gym.style.top).toBe("648px"); // 1080 / 60 * 36
    expect(gym.style.height).toBe("36px");
  });

  it("draws the ink fill of an actual next to the outline", () => {
    const { container } = renderGrid();
    const tue = column("Tuesday, October 13");
    const fills = tue.querySelectorAll<HTMLElement>(".wk-fill");
    expect(fills).toHaveLength(1);
    expect(fills[0]?.style.top).toBe("327px"); // 545 / 60 * 36
    expect(fills[0]?.style.height).toBe("72px");
    expect(container.querySelectorAll(".wk-fill")).toHaveLength(1);
  });

  it("puts overlapping items into lanes", () => {
    renderGrid();
    const standup = screen.getByRole("button", { name: /^Standup/ });
    const review = screen.getByRole("button", { name: /^Review/ });
    // Deep work, Standup and Review all overlap: three lanes.
    const deep = screen.getByRole("button", { name: /^Deep work/ });
    expect(deep.style.left).toBe("calc(0% + 4px)");
    expect(standup.style.left).toBe("calc(33.3333% + 4px)");
    expect(review.style.left).toBe("calc(66.6667% + 4px)");
    expect(review.style.width).toBe("calc(33.3333% - 8px)");
  });

  it("splits an item that crosses midnight over two columns", () => {
    renderGrid();
    const head = within(column("Monday, October 12")).getByRole("button", {
      name: "Sleep, Mon 11:30pm–7am (Tue), planned",
    });
    expect(head.style.top).toBe("846px");
    expect(head).toHaveClass("wk-cut-bottom");
    const tail = within(column("Tuesday, October 13")).getByRole("button", {
      name: "Sleep, Mon 11:30pm–7am (Tue), planned, continued",
    });
    expect(tail.style.top).toBe("0px");
    expect(tail.style.height).toBe("252px"); // until 7am
    expect(tail).toHaveClass("wk-cut-top");
  });

  it("does not draw the previous week's lookback item as a day of its own", () => {
    renderGrid({ occurrences: [occ("Late", "2026-10-11", [1320, 1440])] });
    expect(screen.queryAllByRole("button").filter((b) => !b.classList.contains("wk-head"))).toHaveLength(0);
  });

  // The off-window markers are for what lies beyond the drawn hours (D17, D53): on the design window (6:00 to 1:00) that is the small hours.
  describe("items outside the drawn hours", () => {
    const renderGrid = (overrides: Parameters<typeof renderGridIn>[0] = {}) =>
      renderGridIn({ window: DESIGN_WINDOW, ...overrides });
    const EARLY: Occurrence[] = [
      occ("Early flight", "2026-10-13", [300, 345]),
      occ("Wake-up call", "2026-10-13", [240, 240]),
    ];

    it("draws no box, but a marker in the strip above the grid that selects the item on click and Enter", async () => {
      const onSelect = vi.fn();
      renderGrid({ occurrences: [occ("Night owl", "2026-10-13", [120, 240])], onSelect });
      expect(screen.queryByRole("button", { name: /^Night owl/ })).toBeNull();
      const marker = screen.getByRole("button", { name: /^1 earlier/ });
      expect(marker).toHaveAttribute("data-date", "2026-10-13");
      expect(marker).toHaveTextContent("↑ 1 earlier");
      await userEvent.click(marker);
      expect(onSelect).toHaveBeenLastCalledWith("Night owl", "2026-10-13");
      onSelect.mockClear();
      marker.focus();
      await userEvent.keyboard("{Enter}");
      expect(onSelect).toHaveBeenLastCalledWith("Night owl", "2026-10-13");
      onSelect.mockClear();
      await userEvent.keyboard(" ");
      expect(onSelect).toHaveBeenLastCalledWith("Night owl", "2026-10-13");
    });

    it("names the hidden items in time order and selects the first", async () => {
      const onSelect = vi.fn();
      renderGrid({ occurrences: EARLY, onSelect });
      const marker = screen.getByTestId("edge-earlier");
      expect(marker).toHaveAccessibleName("2 earlier: Wake-up call 4am, Early flight 5–5:45am");
      expect(marker).toHaveTextContent("↑ 2 earlier");
      await userEvent.click(marker);
      expect(onSelect).toHaveBeenCalledTimes(1);
      expect(onSelect).toHaveBeenLastCalledWith("Wake-up call", "2026-10-13");
    });

    it("shows a marker only for the day that has hidden items, outside the scrolling grid", () => {
      const { container } = renderGrid({ occurrences: EARLY });
      expect(screen.getAllByTestId("edge-earlier")).toHaveLength(1);
      expect(screen.getByTestId("edge-earlier")).toHaveAttribute("data-date", "2026-10-13");
      // Described by its day's header (the long date is the header's name; jsdom's
      // accessible-description computation ignores that aria-label, so check the link).
      const describedBy = screen.getByTestId("edge-earlier").getAttribute("aria-describedby");
      const header = describedBy ? document.getElementById(describedBy) : null;
      expect(header).toHaveClass("wk-head");
      expect(header).toHaveAttribute("data-date", "2026-10-13");
      expect(header).toHaveAttribute("aria-label", "Tue 13, Tuesday, October 13");
      expect(container.querySelector(".wk-scroll")?.contains(screen.getByTestId("edge-earlier"))).toBe(false);
      expect(screen.queryByTestId("edge-later")).toBeNull();
    });

    it("does not list an item the previous column already draws at its bottom", () => {
      renderGrid({ occurrences: [occ("Night call", "2026-10-13", [30, 90])] });
      expect(screen.queryByTestId("edge-earlier")).toBeNull();
      expect(within(column("Monday, October 12")).getByRole("button", { name: /^Night call/ })).toBeInTheDocument();
    });

    it("lists it in the day view, where the previous column is not shown", () => {
      render(() => (
        <WeekGrid
          days={["2026-10-13"]}
          selected="2026-10-13"
          onSelectDay={() => {}}
          occurrences={[occ("Night call", "2026-10-13", [30, 90])]}
          clock={() => WED_NOW}
          window={DESIGN_WINDOW}
          label="Day"
          onSelect={() => {}}
        />
      ));
      expect(screen.getByTestId("edge-earlier")).toHaveAccessibleName(/^1 earlier: Night call/);
    });

    it("marks items beyond the end of the window as later", async () => {
      const onSelect = vi.fn();
      renderGrid({ occurrences: [occ("After hours", "2026-10-13", [1500, 1560])], onSelect });
      const marker = screen.getByTestId("edge-later");
      expect(marker).toHaveTextContent("↓ 1 later");
      await userEvent.click(marker);
      expect(onSelect).toHaveBeenLastCalledWith("After hours", "2026-10-13");
    });

    it("draws the small hours as boxes on the app's whole-day window, with no marker", () => {
      renderGridIn({ occurrences: EARLY });
      expect(screen.queryByTestId("edge-earlier")).toBeNull();
      const boxes = within(column("Tuesday, October 13")).getAllByRole("button");
      expect(boxes.map((b) => b.style.top)).toEqual(["144px", "180px"]); // 4am and 5am
    });

    it("has no marker when everything is drawn", () => {
      renderGrid();
      expect(screen.queryByTestId("edge-earlier")).toBeNull();
      expect(screen.queryByTestId("edge-later")).toBeNull();
    });

    it("works in the day view", async () => {
      const onSelect = vi.fn();
      render(() => (
        <WeekGrid
          days={["2026-10-13"]}
          selected="2026-10-13"
          onSelectDay={() => {}}
          occurrences={[occ("Night owl", "2026-10-13", [120, 240])]}
          clock={() => WED_NOW}
          window={DESIGN_WINDOW}
          label="Day"
          onSelect={onSelect}
        />
      ));
      const marker = screen.getByRole("button", { name: /^1 earlier: Night owl/ });
      await userEvent.click(marker);
      expect(onSelect).toHaveBeenLastCalledWith("Night owl", "2026-10-13");
      onSelect.mockClear();
      marker.focus();
      await userEvent.keyboard("{Enter}");
      expect(onSelect).toHaveBeenLastCalledWith("Night owl", "2026-10-13");
    });
  });

  it("mutes a plan that ended with no actual, not one that is logged or still ahead", () => {
    renderGrid();
    expect(screen.getByRole("button", { name: /^Standup/ })).toHaveClass("wk-item--missed");
    expect(screen.getByRole("button", { name: /^Deep work/ })).not.toHaveClass("wk-item--missed");
    expect(screen.getByRole("button", { name: /^Gym/ })).not.toHaveClass("wk-item--missed");
  });

  it("sets title and time on one row, below the fill, when two lines cannot sit clear of it", () => {
    // A one-hour plan (36px) with the first 20 minutes logged: the fill covers 0-12px.
    renderGrid({
      occurrences: [occ("Short log", "2026-10-13", [540, 600], { actual: { start: 540, end: 560 } })],
    });
    const item = screen.getByRole("button", { name: /^Short log/ });
    expect(item).toHaveClass("wk-item--compact");
    expect(item).not.toHaveClass("wk-item--inverted");
    expect(parseFloat(item.style.getPropertyValue("--wk-pad-top"))).toBeGreaterThanOrEqual(12);
    expect(item).toHaveTextContent("9am"); // start time beside the title
  });

  it("draws the ink fill at its exact height, and none for a zero-length actual", () => {
    renderGrid({
      occurrences: [
        occ("Blip", "2026-10-13", [540, 660], { actual: { start: 560, end: 562 } }),
        occ("Nothing", "2026-10-14", [540, 660], { actual: { start: 560, end: 560 } }),
      ],
    });
    const fill = column("Tuesday, October 13").querySelector<HTMLElement>(".wk-fill");
    expect(parseFloat(fill?.style.height ?? "")).toBeCloseTo(1.2); // 2 minutes at 36px/hour
    expect(column("Wednesday, October 14").querySelector(".wk-fill")).toBeNull();
    expect(screen.getByRole("button", { name: /^Nothing/ })).toBeInTheDocument();
  });

  it("calls onSelect with the item id and occurrence date", () => {
    const onSelect = vi.fn();
    renderGrid({ onSelect });
    fireEvent.click(within(column("Tuesday, October 13")).getByRole("button", { name: /^Standup/ }));
    expect(onSelect).toHaveBeenCalledWith("Standup", "2026-10-13");
    onSelect.mockClear();
    // The tail in Tuesday's column selects the occurrence of Monday.
    fireEvent.click(screen.getByRole("button", { name: /continued$/ }));
    expect(onSelect).toHaveBeenCalledWith("Sleep", "2026-10-12");
  });

  it("makes items focusable and activates them with Enter and Space", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    renderGrid({ onSelect });
    for (let i = 0; i < DAYS.length; i++) await user.tab(); // the seven day headers come first
    await user.tab(); // then the items; the first in DOM order is Monday's Sleep
    const first = document.activeElement as HTMLElement;
    expect(first).toHaveAccessibleName(/^Sleep/);
    await user.keyboard("{Enter}");
    expect(onSelect).toHaveBeenLastCalledWith("Sleep", "2026-10-12");
    onSelect.mockClear();
    const gym = screen.getByRole("button", { name: /^Gym/ });
    gym.focus();
    expect(gym).toHaveFocus();
    await user.keyboard(" ");
    expect(onSelect).toHaveBeenCalledWith("Gym", "2026-10-15");
  });

  describe("now line", () => {
    it("is drawn on today's column only", () => {
      const { container } = renderGrid();
      const lines = container.querySelectorAll<HTMLElement>("[data-testid='now-line']");
      expect(lines).toHaveLength(1);
      expect(column("Wednesday, October 14").contains(lines[0] ?? null)).toBe(true);
      // 14:20 = 860 min: 860 / 60 * 36 = 516, minus half the 2px line.
      expect(lines[0]?.style.top).toBe("515px");
    });

    it("labels the time in the gutter", () => {
      const { container } = renderGrid();
      expect(container.querySelector(".wk-now-label")).toHaveTextContent("2:20");
    });

    it("is absent when the shown week is not the current one", () => {
      const { container } = renderGrid({ clock: () => new Date(2026, 9, 22, 10, 0) });
      expect(container.querySelector("[data-testid='now-line']")).toBeNull();
      expect(container.querySelector(".wk-now-label")).toBeNull();
      expect(container.querySelector(".wk-head--today")).toBeNull();
    });

    it("is absent in the small hours on the design window, which starts at 6:00", () => {
      const { container } = renderGrid({ clock: () => new Date(2026, 9, 14, 3, 0), window: DESIGN_WINDOW });
      expect(container.querySelector("[data-testid='now-line']")).toBeNull();
    });

    it("is drawn in the small hours on the whole-day window", () => {
      const { container } = renderGrid({ clock: () => new Date(2026, 9, 14, 3, 0) });
      const line = container.querySelector<HTMLElement>("[data-testid='now-line']");
      expect(column("Wednesday, October 14").contains(line)).toBe(true);
      expect(line?.style.top).toBe("107px"); // 180 min: 108 minus 1
    });

    it("sits at the top of today's column just after midnight, not at the bottom of the previous one", () => {
      const { container } = renderGrid({ clock: () => new Date(2026, 9, 14, 0, 30) });
      expect(container.querySelectorAll("[data-testid='now-line']")).toHaveLength(1);
      const line = container.querySelector<HTMLElement>("[data-testid='now-line']");
      expect(column("Wednesday, October 14").contains(line)).toBe(true);
      expect(line?.style.top).toBe("17px"); // minute 30
      // Today is still Wednesday.
      expect(container.querySelector(".wk-head--today")).toHaveAttribute("data-date", "2026-10-14");
    });

    describe("ticking", () => {
      beforeEach(() => vi.useFakeTimers());
      afterEach(() => vi.useRealTimers());

      it("moves every minute with the injected clock", () => {
        let now = new Date(2026, 9, 14, 14, 20, 0);
        const { container } = renderGrid({ clock: () => now });
        const line = () => container.querySelector<HTMLElement>("[data-testid='now-line']");
        expect(line()?.style.top).toBe("515px");
        now = new Date(2026, 9, 14, 14, 50, 0);
        vi.advanceTimersByTime(59_000);
        expect(line()?.style.top).toBe("515px");
        vi.advanceTimersByTime(1_000);
        expect(line()?.style.top).toBe("533px"); // 890 min
        expect(container.querySelector(".wk-now-label")).toHaveTextContent("2:50");
      });

      it("aligns the first tick to the minute boundary, then ticks every minute", () => {
        let now = new Date(2026, 9, 14, 14, 20, 30);
        const { container } = renderGrid({ clock: () => now });
        const label = () => container.querySelector(".wk-now-label")?.textContent;
        expect(label()).toBe("2:20"); // the label floors: 14:20:30 is still 2:20
        now = new Date(2026, 9, 14, 14, 21, 0);
        vi.advanceTimersByTime(29_000);
        expect(label()).toBe("2:20"); // no tick yet
        vi.advanceTimersByTime(1_000); // 14:21:00 reached: first tick
        expect(label()).toBe("2:21");
        const top = container.querySelector<HTMLElement>("[data-testid='now-line']")?.style.top;
        expect(parseFloat(top ?? "")).toBeCloseTo(((14 * 60 + 21) / 60) * 36 - 1);
        now = new Date(2026, 9, 14, 14, 22, 0);
        vi.advanceTimersByTime(60_000);
        expect(label()).toBe("2:22");
      });

      it("stops both the aligning timeout and the interval on unmount", () => {
        const clock = vi.fn(() => new Date(2026, 9, 14, 14, 20, 30));
        const early = renderGrid({ clock });
        const afterMount = clock.mock.calls.length;
        early.unmount(); // before the first aligned tick
        vi.advanceTimersByTime(200_000);
        expect(clock.mock.calls.length).toBe(afterMount);
        const late = renderGrid({ clock });
        vi.advanceTimersByTime(30_000); // aligned tick fired, interval running
        const afterTick = clock.mock.calls.length;
        late.unmount();
        vi.advanceTimersByTime(200_000);
        expect(clock.mock.calls.length).toBe(afterTick);
      });

      it("moves the line to the next day's column at midnight", () => {
        let now = new Date(2026, 9, 14, 23, 59, 0);
        const { container } = renderGrid({ clock: () => now });
        expect(container.querySelector(".wk-head--today")).toHaveAttribute("data-date", "2026-10-14");
        now = new Date(2026, 9, 15, 6, 0, 0);
        vi.advanceTimersByTime(60_000);
        expect(container.querySelector(".wk-head--today")).toHaveAttribute("data-date", "2026-10-15");
        const line = container.querySelector("[data-testid='now-line']");
        expect(column("Thursday, October 15").contains(line)).toBe(true);
      });

      it("grows the striped fill of a running timer each minute", () => {
        let now = new Date(2026, 9, 14, 14, 20, 0);
        const { container } = renderGrid({
          clock: () => now,
          occurrences: RUNNING_OCCURRENCES,
          running: CALL_TIMER,
        });
        const fill = () => container.querySelector<HTMLElement>(".wk-fill--running");
        expect(fill()?.style.height).toBe("9px"); // 14:05 to 14:20
        expect(fill()?.style.top).toBe(`${(845 / 60) * 36}px`);
        now = new Date(2026, 9, 14, 14, 50, 0);
        vi.advanceTimersByTime(60_000);
        expect(fill()?.style.height).toBe("27px");
      });

      it.each([
        ["without a timer", null],
        ["with a running timer", CALL_TIMER],
      ])("keeps keyboard focus on an item through the minute tick %s", (_name, running) => {
        let now = new Date(2026, 9, 14, 14, 20, 0);
        const { container } = renderGrid({ clock: () => now, occurrences: RUNNING_OCCURRENCES, running });
        const button = container.querySelector<HTMLElement>(".wk-item");
        button?.focus();
        expect(button).toHaveFocus();
        now = new Date(2026, 9, 14, 14, 21, 0);
        vi.advanceTimersByTime(60_000);
        expect(container.querySelector(".wk-item")).toBe(button);
        expect(button).toHaveFocus();
        now = new Date(2026, 9, 14, 14, 22, 0);
        vi.advanceTimersByTime(60_000);
        expect(button).toHaveFocus();
      });

      it("stops ticking when unmounted", () => {
        const clock = vi.fn(() => WED_NOW);
        const { unmount } = renderGrid({ clock });
        const calls = clock.mock.calls.length;
        unmount();
        vi.advanceTimersByTime(180_000);
        expect(clock.mock.calls.length).toBe(calls);
      });
    });
  });

  describe("initial scroll", () => {
    const scrollSet = vi.fn();
    beforeEach(() => {
      scrollSet.mockClear();
      vi.spyOn(HTMLElement.prototype, "scrollTop", "set").mockImplementation(scrollSet);
    });
    afterEach(() => vi.restoreAllMocks());

    it("brings now into view in the current week", () => {
      renderGrid(); // 2:20pm: y = 516, minus 2.5 hours (90px)
      expect(scrollSet).toHaveBeenCalledWith(426);
    });

    it("scrolls to 6am when the week does not contain now", () => {
      renderGrid({ clock: () => new Date(2026, 9, 29, 10, 0) });
      expect(scrollSet).toHaveBeenCalledTimes(1);
      expect(scrollSet).toHaveBeenCalledWith(216);
    });
  });

  describe("as a day view", () => {
    it("shows one column and header, named by the label", () => {
      const { container } = render(() => (
        <WeekGrid
          days={["2026-10-14"]}
          selected="2026-10-14"
          onSelectDay={() => {}}
          occurrences={OCCURRENCES}
          clock={() => WED_NOW}
          label="Day"
          onSelect={() => {}}
        />
      ));
      expect(screen.getByRole("region", { name: "Day" })).toBeInTheDocument();
      expect(screen.getAllByRole("group")).toHaveLength(1);
      expect([...container.querySelectorAll(".wk-head")].map((h) => h.textContent)).toEqual(["Wed14"]);
      expect(screen.getAllByTestId("now-line")).toHaveLength(1);
    });
  });

  describe("scroll requests", () => {
    const scrollSet = vi.fn();
    beforeEach(() => {
      scrollSet.mockClear();
      vi.spyOn(HTMLElement.prototype, "scrollTop", "set").mockImplementation(scrollSet);
    });
    afterEach(() => vi.restoreAllMocks());

    it("scrolls an occurrence's start to 80px below the top when the target changes, and not on mount", () => {
      const [target, setTarget] = createSignal<{ id: number; minute: number } | null>({ id: 1, minute: 600 });
      render(() => (
        <WeekGrid
          days={DAYS}
          selected="2026-10-14"
          onSelectDay={() => {}}
          occurrences={[]}
          clock={() => WED_NOW}
          scrollTarget={target()}
          onSelect={() => {}}
        />
      ));
      expect(scrollSet).toHaveBeenCalledTimes(1); // now, on mount
      setTarget({ id: 2, minute: 600 }); // 10am: y = 360, minus 80
      expect(scrollSet).toHaveBeenLastCalledWith(280);
      setTarget({ id: 3, minute: 30 }); // near the top: never negative
      expect(scrollSet).toHaveBeenLastCalledWith(0);
      setTarget(null);
      expect(scrollSet).toHaveBeenCalledTimes(3);
    });

    it("scrolls to now again when the request number changes", () => {
      const [request, setRequest] = createSignal(0);
      render(() => (
        <WeekGrid
          days={DAYS}
          selected="2026-10-14"
          onSelectDay={() => {}}
          occurrences={[]}
          clock={() => WED_NOW}
          scrollRequest={request()}
          onSelect={() => {}}
        />
      ));
      expect(scrollSet).toHaveBeenCalledTimes(1); // on mount
      setRequest(1);
      expect(scrollSet).toHaveBeenCalledTimes(2);
      expect(scrollSet).toHaveBeenLastCalledWith(426);
    });
  });
});

describe("<WeekGrid/> the first hour of the next day, drawn twice", () => {
  const CALL = [occ("Night call", "2026-10-14", [30, 90])]; // 0:30 on Wednesday: top of Wednesday, bottom of Tuesday

  // A hidden element has no accessible name, so the copies are found by their data.
  const copies = () => [...document.querySelectorAll<HTMLElement>('[data-item-id="Night call"]')];

  it("is one announced, tabbable copy in the week view: the one in the column of its own date", () => {
    renderGrid({ occurrences: CALL });
    expect(copies()).toHaveLength(2);
    expect(screen.getAllByRole("button", { name: /^Night call/ })).toHaveLength(1);
    const [bottom, own] = copies() as [HTMLElement, HTMLElement];
    expect(bottom.closest(".wk-col")).toHaveAttribute("data-date", "2026-10-13");
    expect(bottom).toHaveAttribute("aria-hidden", "true");
    expect(bottom).toHaveAttribute("tabindex", "-1");
    expect(own.closest(".wk-col")).toHaveAttribute("data-date", "2026-10-14");
    expect(own).not.toHaveAttribute("aria-hidden");
    expect(own).not.toHaveAttribute("tabindex");
  });

  it("keeps the copy at the bottom reachable in the day view of the day before", () => {
    render(() => (
      <WeekGrid
        days={["2026-10-13"]}
        selected="2026-10-13"
        onSelectDay={() => {}}
        occurrences={CALL}
        clock={() => WED_NOW}
        label="Day"
        onSelect={() => {}}
      />
    ));
    const only = screen.getByRole("button", { name: /^Night call/ });
    expect(only).not.toHaveAttribute("aria-hidden");
    expect(only).not.toHaveAttribute("tabindex");
  });

  it("keeps the copy at the bottom of Sunday reachable when next Monday's column is not shown", () => {
    renderGrid({ occurrences: [occ("Night call", "2026-10-19", [30, 90])] });
    const only = screen.getByRole("button", { name: /^Night call/ });
    expect(only.closest(".wk-col")).toHaveAttribute("data-date", "2026-10-18");
    expect(only).not.toHaveAttribute("aria-hidden");
    expect(only).not.toHaveAttribute("tabindex");
  });
});
