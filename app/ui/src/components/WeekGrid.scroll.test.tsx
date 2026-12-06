/**
 * Scrolling the whole-day grid (M4-08, D53). jsdom has no layout: the scroll
 * container's `clientHeight` is set by hand where a test needs a viewport, and
 * `scrollTop` is the value jsdom keeps.
 */
import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { createComponent, createSignal, mergeProps } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Occurrence } from "../lib/api";
import { weekDays } from "../lib/dates";
import { type ScrollMemory, gridHeight } from "../lib/layout";
import { makeOccurrence as occ } from "../test/fixtures";
import { WeekGrid, type WeekGridProps } from "./WeekGrid";

const WEEK = weekDays("2026-10-12");
const NEXT_WEEK = weekDays("2026-10-19");
const WED_NOW = new Date(2026, 9, 14, 14, 20, 0);
const ELSEWHERE = new Date(2026, 9, 29, 10, 0, 0);

const BASE_PROPS: WeekGridProps = {
  days: WEEK,
  selected: "2026-10-14",
  onSelectDay: () => {},
  occurrences: [],
  clock: () => WED_NOW,
  onSelect: () => {},
};

/**
 * Render the week of Wednesday 14 October with nothing in it and "now" at
 * 14:20. A prop that a test changes after the render is given as a getter
 * (`get occurrences() { return items(); }`), which keeps it reactive per prop.
 */
function renderGrid(overrides: Partial<WeekGridProps> = {}) {
  return render(() => createComponent(WeekGrid, mergeProps(BASE_PROPS, overrides)));
}

const scroller = (container: HTMLElement) => container.querySelector<HTMLElement>(".wk-scroll") as HTMLElement;

/** Give the scroll container a viewport of `height` pixels. */
function setViewport(el: HTMLElement, height: number) {
  Object.defineProperty(el, "clientHeight", { configurable: true, value: height });
}

afterEach(() => vi.restoreAllMocks());

describe("grid_covers_the_whole_day_and_scrolls", () => {
  const SMALL_HOURS = [occ("Flight", "2026-10-13", [180, 240]), occ("Late", "2026-10-13", [1380, 1410])];

  it("draws 0:00 to 1:00 the next day at the unchanged 36px per hour inside a scroll container", () => {
    const { container } = renderGrid({ occurrences: SMALL_HOURS });
    const grid = screen.getByRole("region", { name: "Week" });
    expect(gridHeight()).toBe(900);
    expect(grid.style.getPropertyValue("--wk-height")).toBe("900px");
    expect(grid.style.getPropertyValue("--wk-hour")).toBe("36px");
    expect(scroller(container)).toBeInTheDocument();
  });

  it("draws items of the small hours and the late evening as boxes, with no off-window marker", () => {
    renderGrid({ occurrences: SMALL_HOURS });
    const tue = within(screen.getByRole("group", { name: "Tuesday, October 13" }));
    expect(tue.getByRole("button", { name: /^Flight/ }).style.top).toBe("108px"); // 3:00
    expect(tue.getByRole("button", { name: /^Late/ }).style.top).toBe("828px"); // 23:00
    expect(screen.queryByTestId("edge-earlier")).toBeNull();
    expect(screen.queryByTestId("edge-later")).toBeNull();
  });

  it("scrolls the hour gutter with the columns and keeps the headers outside the scroll container", () => {
    const { container } = renderGrid();
    const area = scroller(container);
    expect(area.querySelector(".wk-gutter")).not.toBeNull();
    expect(area.querySelectorAll(".wk-col")).toHaveLength(7);
    expect(area.querySelector(".wk-head-row, .wk-head")).toBeNull();
    expect(container.querySelector(".wk-head-row")?.nextElementSibling).toBe(area);
    const hours = [...area.querySelectorAll(".wk-hour")].map((h) => h.textContent);
    expect(hours).toContain("1am");
    expect(hours.at(-1)).toBe("12am");
  });

  it("scrolls: the scroll container moves and the columns keep their layout", () => {
    const { container } = renderGrid({ occurrences: SMALL_HOURS });
    const before = [...container.querySelectorAll<HTMLElement>(".wk-item")].map((b) => b.style.top);
    const area = scroller(container);
    area.scrollTop = 300;
    fireEvent.scroll(area);
    expect(area.scrollTop).toBe(300);
    expect([...container.querySelectorAll<HTMLElement>(".wk-item")].map((b) => b.style.top)).toEqual(before);
  });

  it("does not lay out again or touch the boxes when it scrolls", () => {
    const { container } = renderGrid({ occurrences: SMALL_HOURS });
    const boxes = [...container.querySelectorAll(".wk-item")];
    const area = scroller(container);
    for (const top of [100, 400, 700]) {
      area.scrollTop = top;
      fireEvent.scroll(area);
    }
    expect([...container.querySelectorAll(".wk-item")]).toEqual(boxes);
    expect(container.querySelectorAll(".wk-item")[0]).toBe(boxes[0]);
  });
});

describe("grid_initial_scroll_shows_now_or_six", () => {
  it("opens with 2.5 hours of context above now when today is in view", () => {
    const { container } = renderGrid(); // 2:20pm: y = 516
    expect(scroller(container).scrollTop).toBe(426);
  });

  it("opens on 6:00, the top of the design's window, when the shown days do not contain now", () => {
    const { container } = renderGrid({ clock: () => ELSEWHERE });
    expect(scroller(container).scrollTop).toBe(216);
  });

  it("opens at the very top just after midnight, where now has no context above it", () => {
    const { container } = renderGrid({ clock: () => new Date(2026, 9, 14, 0, 30) });
    expect(scroller(container).scrollTop).toBe(0);
  });

  it("goes back to now on a scroll request, wherever the user scrolled to", () => {
    const [request, setRequest] = createSignal(0);
    const { container } = renderGrid({ get scrollRequest() { return request(); } });
    scroller(container).scrollTop = 20;
    setRequest(1);
    expect(scroller(container).scrollTop).toBe(426);
  });
});

describe("selecting_an_off_screen_item_scrolls_it_into_view", () => {
  const OCCURRENCES = [
    occ("Night run", "2026-10-15", [1380, 1440]), // 23:00: y 828..864
    occ("Early", "2026-10-15", [180, 240]), // 3:00: y 108..144
    occ("Noon", "2026-10-15", [720, 780]), // 12:00: y 432..468
    occ("Spill", "2026-10-15", [30, 60]), // 0:30 on the 15th: y 18..36, drawn at the bottom of the 14th too (y 882..900)
  ];

  function setup(clock = () => ELSEWHERE) {
    const [selected, setSelected] = createSignal<string | null>(null);
    const [items, setItems] = createSignal<Occurrence[]>(OCCURRENCES);
    const view = renderGrid({
      clock,
      get occurrences() { return items(); },
      get selectedKey() { return selected(); },
    });
    const area = scroller(view.container);
    setViewport(area, 600); // shows 216..816 at first
    return { area, select: (key: string | null) => setSelected(key), refresh: () => setItems([...OCCURRENCES]) };
  }

  it("scrolls down to an item below the visible area, keeping a margin under it", () => {
    const { area, select } = setup();
    expect(area.scrollTop).toBe(216);
    select("Night run@2026-10-15");
    expect(area.scrollTop).toBe(864 + 24 - 600);
  });

  it("scrolls up to an item above the visible area", () => {
    const { area, select } = setup();
    select("Early@2026-10-15");
    expect(area.scrollTop).toBe(108 - 24);
  });

  it("leaves the scroll position alone for an item that is on screen", () => {
    const { area, select } = setup();
    select("Noon@2026-10-15");
    expect(area.scrollTop).toBe(216);
  });

  it("leaves the scroll position alone when a copy of the item is on screen, wherever its own column is", () => {
    const { area, select } = setup();
    area.scrollTop = 600; // the copy in Wednesday's column (882..900) is in view, the one in Thursday's own column (18..36) is not
    select("Spill@2026-10-15");
    expect(area.scrollTop).toBe(600);
  });

  it("reveals the item in its own date's column when no copy is on screen", () => {
    const { area, select } = setup();
    area.scrollTop = 100; // shows 100..700: neither copy
    select("Spill@2026-10-15");
    expect(area.scrollTop).toBe(0);
  });

  it("scrolls once per selection, not again on a data refresh", () => {
    const { area, select, refresh } = setup();
    select("Early@2026-10-15");
    expect(area.scrollTop).toBe(84);
    area.scrollTop = 500; // the user scrolls away
    fireEvent.scroll(area);
    refresh(); // a new array of occurrences: the layout is redone, the selection is the same
    expect(area.scrollTop).toBe(500);
    select(null);
    select("Early@2026-10-15");
    expect(area.scrollTop).toBe(84);
  });

  it("does not reveal again in a grid that is rebuilt for the same selection (week to day view)", () => {
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
    const memory: ScrollMemory = { top: null };
    const mount = () =>
      renderGrid({ occurrences: OCCURRENCES, clock: () => ELSEWHERE, selectedKey: "Early@2026-10-15", scrollMemory: memory });
    const first = mount();
    const area = scroller(first.container);
    expect(area.scrollTop).toBe(84); // revealed on mount
    area.scrollTop = 500; // the user scrolls away
    fireEvent.scroll(area);
    first.unmount();
    expect(scroller(mount().container).scrollTop).toBe(500);
  });

  it("waits for the data: an item that is not drawn yet is revealed when it arrives", () => {
    const [items, setItems] = createSignal<Occurrence[]>([]);
    const { container } = renderGrid({ clock: () => ELSEWHERE, selectedKey: "Night run@2026-10-15", get occurrences() { return items(); } });
    const area = scroller(container);
    setViewport(area, 600);
    expect(area.scrollTop).toBe(216);
    setItems(OCCURRENCES);
    expect(area.scrollTop).toBe(288);
  });
});

describe("scroll_position_survives_week_change", () => {
  it("keeps the scroll position when the week changes", () => {
    const [days, setDays] = createSignal<readonly string[]>(WEEK);
    const { container } = renderGrid({ get days() { return days(); } });
    const area = scroller(container);
    area.scrollTop = 640;
    fireEvent.scroll(area);
    setDays(NEXT_WEEK);
    expect(scroller(container)).toBe(area);
    expect(area.scrollTop).toBe(640);
  });

  it("keeps it when the data refreshes or the selection changes", () => {
    const [items, setItems] = createSignal<Occurrence[]>([occ("Noon", "2026-10-14", [720, 780])]);
    const [selected, setSelected] = createSignal<string | null>(null);
    const { container } = renderGrid({
      get occurrences() { return items(); },
      get selectedKey() { return selected(); },
    });
    const area = scroller(container);
    setViewport(area, 700);
    area.scrollTop = 300;
    fireEvent.scroll(area);
    setItems([occ("Noon", "2026-10-14", [720, 780]), occ("Tea", "2026-10-14", [900, 930])]);
    setSelected("Noon@2026-10-14"); // 432..468 is on screen
    expect(area.scrollTop).toBe(300);
  });

  it("opens a rebuilt grid (week to day view) where the last one was", () => {
    const memory: ScrollMemory = { top: null };
    const first = renderGrid({ scrollMemory: memory });
    const area = scroller(first.container);
    area.scrollTop = 777;
    fireEvent.scroll(area);
    expect(memory.top).toBe(777);
    first.unmount();
    const second = renderGrid({ days: ["2026-10-14"], scrollMemory: memory });
    expect(scroller(second.container).scrollTop).toBe(777);
  });
});

describe("zooming_and_changing_the_hours_keeps_the_view_in_place", () => {
  const at = (hourPx: number, start = 0) => ({ start, end: 1500, hourPx });

  function setup(overrides: Partial<WeekGridProps> = {}) {
    const [win, setWin] = createSignal(at(36));
    const view = renderGrid({ clock: () => ELSEWHERE, get window() { return win(); }, ...overrides });
    const area = scroller(view.container);
    setViewport(area, 400);
    return { area, setWin, container: view.container };
  }

  it("keeps the hour at the top of the viewport at the top when the hours get taller", () => {
    const { area, setWin } = setup();
    area.scrollTop = 720; // 20:00 at the top
    fireEvent.scroll(area);
    setWin(at(48));
    expect(area.scrollTop).toBe(960);
  });

  it("keeps it when they get smaller, going by the position before the browser clamped it", () => {
    const { area, setWin } = setup();
    area.scrollTop = 720;
    fireEvent.scroll(area);
    setWin(at(28));
    expect(area.scrollTop).toBe(560);
  });

  it("keeps the now line where it is when it is in view", () => {
    const { area, setWin } = setup({ clock: () => WED_NOW });
    area.scrollTop = 400; // 2:20pm is at 516, 116px below the top
    fireEvent.scroll(area);
    setWin(at(72));
    expect(Math.round((14 * 60 + 20) * 1.2 - area.scrollTop)).toBe(116);
  });

  it("keeps the selected occurrence where it is when it is in view, ahead of now", () => {
    const [selected] = createSignal("lunch@2026-10-14");
    const { area, setWin } = setup({
      clock: () => WED_NOW,
      occurrences: [occ("lunch", "2026-10-14", [720, 780])],
      scrollMemory: { top: null, revealed: "lunch@2026-10-14" }, // revealed on arrival, as a browser with a viewport would have
      get selectedKey() { return selected(); },
    });
    area.scrollTop = 350; // lunch at 432 (82px below the top); now at 516 is in view too
    fireEvent.scroll(area);
    setWin(at(72));
    expect(Math.round(720 * 1.2 - area.scrollTop)).toBe(82);
  });

  it("follows a later first hour: the same hour stays at the same place, clamped at the top", () => {
    const { area, setWin } = setup();
    area.scrollTop = 720;
    fireEvent.scroll(area);
    setWin(at(36, 7 * 60));
    expect(area.scrollTop).toBe(720 - 7 * 36);
    setWin(at(36, 0));
    expect(area.scrollTop).toBe(720);
  });

  it("remembers the new position for a rebuilt grid", () => {
    const memory: ScrollMemory = { top: null };
    const { area, setWin } = setup({ scrollMemory: memory });
    area.scrollTop = 720;
    fireEvent.scroll(area);
    setWin(at(48));
    expect(memory.top).toBe(960);
  });
});
