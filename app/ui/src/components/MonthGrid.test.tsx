import { fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import type { DayWarning, Occurrence } from "../lib/api";
import type { GridDrop } from "../state/gridEdit";
import { makeOccurrence as occ } from "../test/fixtures";
import { MonthGrid } from "./MonthGrid";

const WED_NOON = new Date(2026, 9, 14, 12, 0, 0); // Wednesday 14 October 2026

function renderMonth(
  occurrences: Occurrence[] = [],
  extra: { selected?: string; clock?: () => Date; narrow?: boolean; selectedKey?: string; isBackground?: (typeId: string) => boolean; warnings?: DayWarning[]; drag?: boolean } = {},
) {
  const handlers = { onSelect: vi.fn(), onOpenDay: vi.fn(), onSelectDay: vi.fn() };
  const onDragItem = vi.fn<(drop: GridDrop) => Promise<unknown> | void>();
  const view = render(() => (
    <MonthGrid
      selected={extra.selected ?? "2026-10-14"}
      occurrences={occurrences}
      clock={extra.clock ?? (() => WED_NOON)}
      narrow={extra.narrow}
      selectedKey={extra.selectedKey}
      isBackground={extra.isBackground}
      warnings={extra.warnings ? (day) => extra.warnings?.filter((w) => w.day === day) ?? [] : undefined}
      onDragItem={extra.drag ? onDragItem : undefined}
      {...handlers}
    />
  ));
  return { ...view, ...handlers, onDragItem };
}

const SLEEP_TYPE_ID = "core-sleep/night";
const isSleep = (typeId: string) => typeId === SLEEP_TYPE_ID;

/** The cell of a day, e.g. `cell("2026-10-13")`. */
const cell = (date: string): HTMLElement => {
  const el = screen.getAllByRole("cell").find((c) => c.getAttribute("data-date") === date);
  if (!el) throw new Error(`no cell for ${date}`);
  return el;
};

describe("<MonthGrid/>", () => {
  it("is a table inside a labelled region", () => {
    renderMonth();
    expect(screen.getByRole("table", { name: "Month" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Month view" })).toBeInTheDocument();
    expect(screen.queryByRole("grid")).toBeNull();
  });

  it("highlights the entry whose id@date is the selected key", () => {
    renderMonth([occ("Gym", "2026-10-13", [1080, 1140]), occ("Gym", "2026-10-15", [1080, 1140])], {
      selectedKey: "Gym@2026-10-15",
    });
    const marked = document.querySelectorAll(".mo-item--selected");
    expect(marked).toHaveLength(1);
    expect(marked[0]).toHaveAttribute("aria-current", "true");
    expect(marked[0]).toHaveAttribute("data-date", "2026-10-15");
  });

  it("keeps an item's button, and its focus, when the occurrences are reloaded as fresh objects", () => {
    const first = () => [occ("a", "2026-10-13", [540, 600], { title: "Deep work" }), occ("b", "2026-10-13", [700, 760], { title: "Gym" })];
    const [occurrences, setOccurrences] = createSignal<Occurrence[]>(first());
    render(() => (
      <MonthGrid selected="2026-10-14" occurrences={occurrences()} clock={() => WED_NOON} onSelect={vi.fn()} onOpenDay={vi.fn()} onSelectDay={vi.fn()} />
    ));
    const button = within(cell("2026-10-13")).getByRole("button", { name: /Gym/ });
    button.focus();
    setOccurrences(first().reverse());
    const again = within(cell("2026-10-13")).getByRole("button", { name: /Gym/ });
    expect(again).toBe(button);
    expect(button).toHaveFocus();
  });

  it("has a Monday-first weekday header", () => {
    renderMonth();
    expect(screen.getAllByRole("columnheader").map((h) => h.textContent)).toEqual([
      "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun",
    ]);
  });

  it("shows October 2026 as five weeks from Sep 28 to Nov 1", () => {
    renderMonth();
    const cells = screen.getAllByRole("cell");
    expect(cells).toHaveLength(35);
    expect(cells[0]).toHaveAttribute("data-date", "2026-09-28");
    expect(cells[34]).toHaveAttribute("data-date", "2026-11-01");
    expect(screen.getAllByRole("row")).toHaveLength(6); // header + 5 weeks
  });

  it("shows six rows for a month that spills over", () => {
    renderMonth([], { selected: "2026-11-10" });
    expect(screen.getAllByRole("cell")).toHaveLength(42);
  });

  it("shows four rows for February 2027", () => {
    renderMonth([], { selected: "2027-02-10" });
    expect(screen.getAllByRole("cell")).toHaveLength(28);
  });

  it("dims the days outside the month", () => {
    const { container } = renderMonth();
    const out = [...container.querySelectorAll(".mo-cell--out")].map((c) => c.getAttribute("data-date"));
    expect(out).toEqual(["2026-09-28", "2026-09-29", "2026-09-30", "2026-11-01"]);
  });

  it("emphasises today and the selected day", () => {
    const { container } = renderMonth([], { selected: "2026-10-20" });
    const today = container.querySelectorAll(".mo-cell--today");
    expect(today).toHaveLength(1);
    expect(today[0]).toHaveAttribute("data-date", "2026-10-14");
    expect(today[0]).toHaveAttribute("aria-current", "date");
    const sel = container.querySelectorAll(".mo-cell--sel");
    expect(sel).toHaveLength(1);
    expect(sel[0]).toHaveAttribute("data-date", "2026-10-20");
    expect(sel[0]).not.toHaveAttribute("aria-selected");
    // Announced through hidden text; the other days say nothing.
    expect(within(sel[0] as HTMLElement).getByText("Selected")).toHaveClass("visually-hidden");
    expect(screen.getAllByText("Selected")).toHaveLength(1);
    expect(today[0]).not.toHaveTextContent("Selected");
  });

  it("does not override a cell's content with a label, so its items are announced", () => {
    renderMonth([occ("a", "2026-10-13", [540, 600], { title: "Deep work" })]);
    const tue = cell("2026-10-13");
    expect(tue).not.toHaveAttribute("aria-label");
    expect(tue).toHaveAccessibleName(expect.stringContaining("Deep work"));
  });

  it("numbers the cells with buttons that open the day", () => {
    const { onOpenDay } = renderMonth();
    const tue = cell("2026-10-13");
    expect(within(tue).getByRole("button", { name: "Open Tuesday, October 13" })).toHaveTextContent("13");
    fireEvent.click(within(tue).getByRole("button", { name: "Open Tuesday, October 13" }));
    expect(onOpenDay).toHaveBeenCalledWith("2026-10-13");
  });

  it("selects the day when the cell itself is clicked, but not when a button in it is", () => {
    const { onSelectDay } = renderMonth([occ("Gym", "2026-10-13", [1080, 1140], { title: "Gym" })]);
    const tue = cell("2026-10-13");
    fireEvent.click(tue);
    expect(onSelectDay).toHaveBeenCalledWith("2026-10-13");
    onSelectDay.mockClear();
    fireEvent.click(within(tue).getByRole("button", { name: /Gym/ }));
    fireEvent.click(within(tue).getByRole("button", { name: /Open/ }));
    expect(onSelectDay).not.toHaveBeenCalled();
  });

  it("lists items by start time with time and title", () => {
    renderMonth([
      occ("b", "2026-10-13", [900, 960], { title: "Review" }),
      occ("a", "2026-10-13", [540, 600], { title: "Deep work" }),
    ]);
    const items = within(cell("2026-10-13")).getAllByRole("button", { name: /planned/ });
    expect(items.map((i) => i.textContent)).toEqual(["9am Deep work", "3pm Review"]);
    expect(items[0]).toHaveAccessibleName("Deep work, Tue 9–10am, planned");
  });

  it("calls onSelect with the item id and date", () => {
    const { onSelect } = renderMonth([occ("a", "2026-10-13", [540, 600], { title: "Deep work" })]);
    fireEvent.click(screen.getByRole("button", { name: /Deep work/ }));
    expect(onSelect).toHaveBeenCalledWith("a", "2026-10-13");
  });

  it("shows three items and an N more button that opens the day", () => {
    const five = [1, 2, 3, 4, 5].map((n) => occ(`i${n}`, "2026-10-13", [n * 60, n * 60 + 30], { title: `Item ${n}` }));
    const { onOpenDay } = renderMonth(five);
    const tue = cell("2026-10-13");
    expect(within(tue).getAllByRole("button", { name: /planned/ })).toHaveLength(3);
    expect(within(tue).queryByRole("button", { name: /Item 4/ })).toBeNull();
    fireEvent.click(within(tue).getByRole("button", { name: "2 more on Tuesday, October 13" }));
    expect(onOpenDay).toHaveBeenCalledWith("2026-10-13");
  });

  it("lists up to eight items per day when narrow", () => {
    const ten = Array.from({ length: 10 }, (_, n) => occ(`i${n}`, "2026-10-13", [n * 60, n * 60 + 30]));
    const { container } = renderMonth(ten, { narrow: true });
    const tue = cell("2026-10-13");
    expect(within(tue).getAllByRole("button", { name: /planned/ })).toHaveLength(8);
    expect(within(tue).getByRole("button", { name: "2 more on Tuesday, October 13" })).toBeInTheDocument();
    expect(container.querySelector(".mo")).toHaveClass("mo--narrow");
  });

  it("is not compact when wide", () => {
    const { container } = renderMonth();
    expect(container.querySelector(".mo")).not.toHaveClass("mo--narrow");
  });

  it("keeps its cells when the selection moves inside the month", () => {
    const [selected, setSelected] = createSignal("2026-10-14");
    render(() => (
      <MonthGrid
        selected={selected()}
        occurrences={[]}
        clock={() => WED_NOON}
        onSelect={() => {}}
        onOpenDay={() => {}}
        onSelectDay={() => {}}
      />
    ));
    const before = cell("2026-10-13");
    setSelected("2026-10-20");
    expect(cell("2026-10-13")).toBe(before);
    expect(cell("2026-10-20")).toHaveTextContent("Selected");
    expect(cell("2026-10-14")).not.toHaveTextContent("Selected");
    setSelected("2026-11-03");
    expect(cell("2026-11-03")).toHaveTextContent("Selected");
    expect(screen.getAllByRole("cell")).toHaveLength(42);
  });

  it("shows no N more button for exactly three items", () => {
    renderMonth([1, 2, 3].map((n) => occ(`i${n}`, "2026-10-13", [n * 60, n * 60 + 30])));
    expect(screen.queryByText(/more/)).toBeNull();
  });

  it("marks done items (actual logged) with a solid dot and plans with an outline", () => {
    const { container } = renderMonth([
      occ("done", "2026-10-15", [540, 600], { title: "Done", actual: { start: 545, end: 610 } }),
      occ("plan", "2026-10-15", [700, 760], { title: "Plan" }),
    ]);
    const done = screen.getByRole("button", { name: /^Done,/ });
    const plan = screen.getByRole("button", { name: /^Plan,/ });
    expect(done).toHaveClass("mo-item--done");
    expect(done).toHaveAccessibleName("Done, Thu 9–10am, planned, actual 9:05–10:10am");
    expect(done.querySelector(".mo-dot")).not.toBeNull();
    expect(plan).not.toHaveClass("mo-item--done");
    expect(container.querySelectorAll(".mo-item--done")).toHaveLength(1);
  });

  it("mutes a plan that ended without an actual, but not a future plan or a done one", () => {
    renderMonth([
      occ("p", "2026-10-13", [540, 600], { title: "Past" }),
      occ("d", "2026-10-13", [540, 600], { title: "Logged", actual: { start: 540, end: 600 } }),
      occ("f", "2026-10-16", [540, 600], { title: "Future" }),
    ]);
    expect(screen.getByRole("button", { name: /^Past,/ })).toHaveClass("mo-item--missed");
    expect(screen.getByRole("button", { name: /^Logged,/ })).not.toHaveClass("mo-item--missed");
    expect(screen.getByRole("button", { name: /^Future,/ })).not.toHaveClass("mo-item--missed");
  });

  it("leaves out background-layer nights and ignores items outside the grid", () => {
    renderMonth(
      [
        occ("s", "2026-10-13", [1380, 1860], { type_id: SLEEP_TYPE_ID, title: "Sleep" }),
        occ("x", "2026-09-27", [540, 600], { title: "Lookback" }),
      ],
      { isBackground: isSleep },
    );
    expect(screen.queryByRole("button", { name: /^Sleep,/ })).toBeNull();
    expect(screen.queryByText(/Lookback/)).toBeNull();
  });

  it("lists a night as a plain item when no plugin says it is a background layer", () => {
    renderMonth([occ("s", "2026-10-13", [1380, 1860], { type_id: SLEEP_TYPE_ID, title: "Sleep" })]);
    expect(within(cell("2026-10-13")).getByRole("button", { name: /^Sleep,/ })).toBeInTheDocument();
  });

  it("shows the sleep logged for the night in the cell it is filed under", () => {
    renderMonth(
      [
        occ("s1", "2026-10-13", [1410, 1860], { type_id: SLEEP_TYPE_ID, title: "Sleep", actual: { start: 1430, end: 1845 } }),
        occ("s2", "2026-10-14", [1410, 1860], { type_id: SLEEP_TYPE_ID, title: "Sleep" }),
      ],
      { isBackground: isSleep },
    );
    expect(within(cell("2026-10-13")).getByTitle("Sleep logged that night")).toHaveTextContent("6h 55m");
    expect(within(cell("2026-10-14")).queryByTitle("Sleep logged that night")).toBeNull();
  });

  it("shows items on days of the neighbouring months", () => {
    renderMonth([occ("n", "2026-11-01", [540, 600], { title: "Next month" })]);
    expect(within(cell("2026-11-01")).getByRole("button", { name: /Next month/ })).toBeInTheDocument();
  });

  describe("day warnings (D49)", () => {
    const warning = (day: string, message: string, severity: DayWarning["severity"] = "warn", stale = false): DayWarning => ({
      plugin: "core-sleep",
      day,
      severity,
      message,
      stale,
    });

    it("marks a day a plugin warns about, and describes its number button by the warnings", () => {
      renderMonth([], { warnings: [warning("2026-10-14", "Three nights under 6 hours.", "conflict")] });
      const c = cell("2026-10-14");
      expect(c.querySelector(".mo-warn--conflict")).not.toBeNull();
      expect(within(c).getByText(/Three nights under 6 hours\./)).toBeInTheDocument();
      expect(within(c).getByRole("button", { name: /^Open / })).toHaveAccessibleDescription(
        "core-sleep: Three nights under 6 hours. (conflict).",
      );
      expect(cell("2026-10-13").querySelector(".mo-warn")).toBeNull();
    });

    it("tones the dot by the worst severity and lists every message", () => {
      renderMonth([], {
        warnings: [warning("2026-10-13", "Up late.", "conflict"), warning("2026-10-13", "Slept little.", "info")],
      });
      const c = cell("2026-10-13");
      expect(c.querySelector(".mo-warn--conflict")).not.toBeNull();
      expect(within(c).getByRole("button", { name: /^Open / })).toHaveAccessibleDescription(
        "core-sleep: Up late. (conflict). core-sleep: Slept little. (info).",
      );
    });

    it("says a stale warning is the last known one", () => {
      renderMonth([], { warnings: [warning("2026-10-12", "Slept little.", "warn", true)] });
      const c = cell("2026-10-12");
      expect(c.querySelector(".mo-warn")).toHaveAttribute("data-stale", "true");
      expect(within(c).getByText(/last known/)).toBeInTheDocument();
    });

    it("shows nothing without warnings", () => {
      renderMonth([], { warnings: [] });
      expect(document.querySelector(".mo-warn")).toBeNull();
      expect(document.querySelector("[aria-describedby]")).toBeNull();
    });
  });

  describe("dragging an item to another day (D123)", () => {
    /** Give every cell a 100 x 100 box on a seven-column grid, so the pointer can be placed over a date. */
    function layOut(): (date: string) => { clientX: number; clientY: number; pointerId: number; button: number; buttons: number } {
      const cells = screen.getAllByRole("cell");
      cells.forEach((el, i) => {
        const left = (i % 7) * 100;
        const top = Math.floor(i / 7) * 100;
        el.getBoundingClientRect = () => ({ left, top, right: left + 100, bottom: top + 100, width: 100, height: 100, x: left, y: top, toJSON: () => ({}) });
      });
      return (date) => {
        const i = cells.findIndex((c) => c.getAttribute("data-date") === date);
        return { clientX: (i % 7) * 100 + 50, clientY: Math.floor(i / 7) * 100 + 50, pointerId: 1, button: 0, buttons: 1 };
      };
    }
    const gym = () => [occ("gym", "2026-10-14", [960, 1020], { title: "Gym" })];
    const chip = () => within(cell("2026-10-14")).getByRole("button", { name: /Gym/ });

    it("drops on another cell with the days between (across rows) and the start kept", () => {
      const { onDragItem } = renderMonth(gym(), { drag: true });
      const at = layOut();
      fireEvent.pointerDown(chip(), at("2026-10-14"));
      fireEvent.pointerMove(chip(), at("2026-10-22"));
      fireEvent.pointerUp(chip(), at("2026-10-22"));
      expect(onDragItem).toHaveBeenCalledOnce();
      expect(onDragItem).toHaveBeenCalledWith({
        itemId: "gym",
        date: "2026-10-14",
        title: "Gym",
        kind: "move",
        plan: { start: 960, duration: 60 },
        outcome: { start: 960, duration: 60, dateShift: 8, changed: true },
      });
    });

    it("also drops on a dimmed cell of the next month", () => {
      const { onDragItem } = renderMonth(gym(), { drag: true });
      const at = layOut();
      fireEvent.pointerDown(chip(), at("2026-10-14"));
      fireEvent.pointerMove(chip(), at("2026-11-01"));
      fireEvent.pointerUp(chip(), at("2026-11-01"));
      expect(onDragItem.mock.calls[0]?.[0].outcome).toMatchObject({ dateShift: 18, start: 960 });
    });

    it("draws the preview while dragging: a faint source chip, the target cell's ring and a solid chip in it that is hidden from the tree", () => {
      renderMonth(gym(), { drag: true });
      const at = layOut();
      fireEvent.pointerDown(chip(), at("2026-10-14"));
      expect(document.querySelector(".mo-drag")).toBeNull();
      fireEvent.pointerMove(chip(), at("2026-10-22"));
      expect(chip()).toHaveClass("mo-item--dragging");
      expect(cell("2026-10-22")).toHaveClass("mo-cell--drop");
      expect(cell("2026-10-14")).not.toHaveClass("mo-cell--drop");
      const ghost = cell("2026-10-22").querySelector(".mo-drag");
      expect(ghost).toHaveAttribute("aria-hidden", "true");
      expect(ghost).toHaveClass("mo-item--selected");
      expect(ghost?.textContent).toContain("4pm");
      expect(ghost?.textContent).toContain("Gym");
      expect(ghost).toBe(cell("2026-10-22").querySelector(".mo-head + *")); // the first line of the list
      expect(document.querySelector(".mo")).toHaveAttribute("data-drag");
      fireEvent.pointerUp(chip(), at("2026-10-22"));
    });

    it("clears the preview when the drop is dealt with, and on Escape", async () => {
      let finish: () => void = () => {};
      const { onDragItem } = renderMonth(gym(), { drag: true });
      onDragItem.mockImplementation(() => new Promise<void>((resolve) => (finish = resolve)));
      const at = layOut();
      fireEvent.pointerDown(chip(), at("2026-10-14"));
      fireEvent.pointerMove(chip(), at("2026-10-22"));
      fireEvent.pointerUp(chip(), at("2026-10-22"));
      expect(cell("2026-10-22")).toHaveClass("mo-cell--drop"); // until the reload has landed
      finish();
      await waitFor(() => expect(document.querySelector(".mo-drag")).toBeNull());
      expect(cell("2026-10-22")).not.toHaveClass("mo-cell--drop");

      fireEvent.pointerDown(chip(), at("2026-10-14"));
      fireEvent.pointerMove(chip(), at("2026-10-15"));
      fireEvent.keyDown(document.body, { key: "Escape" });
      expect(document.querySelector(".mo-drag")).toBeNull();
      fireEvent.pointerUp(chip(), at("2026-10-15"));
      expect(onDragItem).toHaveBeenCalledOnce();
    });

    it("a press that hardly moves is a click: it selects the item and drops nothing", () => {
      const { onDragItem, onSelect } = renderMonth(gym(), { drag: true });
      const at = layOut();
      fireEvent.pointerDown(chip(), at("2026-10-14"));
      fireEvent.pointerUp(chip(), at("2026-10-14"));
      fireEvent.click(chip());
      expect(onDragItem).not.toHaveBeenCalled();
      expect(onSelect).toHaveBeenCalledWith("gym", "2026-10-14");
    });

    it("the click that ends a drag neither selects the item nor the day it was released on", () => {
      const { onSelect, onSelectDay } = renderMonth(gym(), { drag: true });
      const at = layOut();
      fireEvent.pointerDown(chip(), at("2026-10-14"));
      fireEvent.pointerMove(chip(), at("2026-10-15"));
      fireEvent.pointerUp(chip(), at("2026-10-15"));
      fireEvent.click(cell("2026-10-15")); // the browser's click lands on the cell under the pointer
      expect(onSelectDay).not.toHaveBeenCalled();
      expect(onSelect).not.toHaveBeenCalled();
      fireEvent.click(cell("2026-10-15")); // the next click is a click again
      expect(onSelectDay).toHaveBeenCalledWith("2026-10-15");
    });

    it("the click after a drag that ended on the chip's own cell is swallowed by the chip", () => {
      const { onSelect } = renderMonth(gym(), { drag: true });
      const at = layOut();
      fireEvent.pointerDown(chip(), at("2026-10-14"));
      fireEvent.pointerMove(chip(), at("2026-10-15"));
      fireEvent.pointerUp(chip(), at("2026-10-14"));
      fireEvent.click(chip());
      expect(onSelect).not.toHaveBeenCalled();
    });

    it("is off without a handler", () => {
      renderMonth(gym());
      const at = layOut();
      fireEvent.pointerDown(chip(), at("2026-10-14"));
      fireEvent.pointerMove(chip(), at("2026-10-22"));
      expect(document.querySelector(".mo-drag")).toBeNull();
      expect(chip()).not.toHaveClass("mo-item--dragging");
    });

    it("does nothing in a narrow window", () => {
      const { onDragItem } = renderMonth(gym(), { drag: true, narrow: true });
      const at = layOut();
      fireEvent.pointerDown(chip(), at("2026-10-14"));
      fireEvent.pointerMove(chip(), at("2026-10-22"));
      fireEvent.pointerUp(chip(), at("2026-10-22"));
      expect(document.querySelector(".mo-drag")).toBeNull();
      expect(onDragItem).not.toHaveBeenCalled();
    });

    it("hidden items (behind 'N more') are not listed, so there is nothing to drag", () => {
      const five = ["a", "b", "c", "d", "e"].map((id, i) => occ(id, "2026-10-14", [540 + i * 60, 600 + i * 60], { title: `Item ${id}` }));
      renderMonth(five, { drag: true });
      expect(within(cell("2026-10-14")).queryByRole("button", { name: /Item d/ })).toBeNull();
      expect(within(cell("2026-10-14")).getAllByRole("button", { name: /^Item / })).toHaveLength(3);
    });
  });
});
