import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { wednesdayClock as clock } from "../test/fixtures";
import { createViewState } from "./view";

/** Run `body` with a fresh view state in a reactive root. */
function withView(narrow: () => boolean, body: (view: ReturnType<typeof createViewState>) => void) {
  createRoot((dispose) => {
    body(createViewState(clock, narrow));
    dispose();
  });
}

describe("createViewState", () => {
  it("starts on today's week", () => {
    withView(() => false, (v) => {
      expect(v.mode()).toBe("week");
      expect(v.selected()).toBe("2026-10-14");
      expect(v.title()).toBe("Oct 12 – 18, 2026");
      expect(v.days()).toHaveLength(7);
      expect(v.range()).toEqual({ from: "2026-10-12", to: "2026-10-19" });
    });
  });

  it("steps by the unit of the mode", () => {
    withView(() => false, (v) => {
      v.next();
      expect(v.selected()).toBe("2026-10-21");
      v.setMode("day");
      v.prev();
      expect(v.selected()).toBe("2026-10-20");
      v.setMode("month");
      v.next();
      expect(v.selected()).toBe("2026-11-20");
      expect(v.title()).toBe("November 2026");
    });
  });

  it("keeps the selected date across mode switches", () => {
    withView(() => false, (v) => {
      v.select("2026-10-22");
      v.setMode("month");
      expect(v.selected()).toBe("2026-10-22");
      v.setMode("day");
      expect(v.title()).toBe("Thu, Oct 22, 2026");
      v.setMode("week");
      expect(v.title()).toBe("Oct 19 – 25, 2026");
    });
  });

  it("goes back to today and asks for a scroll", () => {
    withView(() => false, (v) => {
      v.next();
      v.next();
      const before = v.scrollRequest();
      v.goToday();
      expect(v.selected()).toBe("2026-10-14");
      expect(v.scrollRequest()).toBe(before + 1);
    });
  });

  it("keeps the scroll position on a switch of mode or a day opened: no request (D53)", () => {
    withView(() => false, (v) => {
      const start = v.scrollRequest();
      v.setMode("month");
      v.setMode("day");
      v.setMode("week");
      v.openDay("2026-10-20");
      expect(v.scrollRequest()).toBe(start);
    });
  });

  it("holds the grid's scroll position for the views to share", () => {
    withView(() => false, (v) => {
      expect(v.scrollMemory.top).toBeNull();
      v.scrollMemory.top = 300;
      v.setMode("day");
      expect(v.scrollMemory.top).toBe(300);
    });
  });

  it("opens a day in the day view", () => {
    withView(() => false, (v) => {
      v.setMode("month");
      v.openDay("2026-10-30");
      expect(v.mode()).toBe("day");
      expect(v.selected()).toBe("2026-10-30");
    });
  });

  it("keeps the range object while the selection moves inside it", () => {
    withView(() => false, (v) => {
      const first = v.range();
      v.select("2026-10-16");
      expect(v.range()).toBe(first);
      v.select("2026-10-20");
      expect(v.range()).not.toBe(first);
    });
  });

  it("keeps the data range on the week while the day view steps inside it, with the visible range on the day", () => {
    withView(() => false, (v) => {
      v.setMode("day");
      expect(v.range()).toEqual({ from: "2026-10-14", to: "2026-10-15" });
      const week = v.dataRange();
      expect(week).toEqual({ from: "2026-10-12", to: "2026-10-19" });
      v.next();
      expect(v.range()).toEqual({ from: "2026-10-15", to: "2026-10-16" });
      expect(v.dataRange()).toBe(week);
      v.select("2026-10-19");
      expect(v.range()).toEqual({ from: "2026-10-19", to: "2026-10-20" });
      expect(v.dataRange()).toEqual({ from: "2026-10-19", to: "2026-10-26" });
    });
  });

  it("shows the day view instead of the week when narrow, and returns to the chosen mode", () => {
    createRoot((dispose) => {
      const [narrow, setNarrow] = createSignal(true);
      const v = createViewState(clock, narrow);
      expect(v.mode()).toBe("day"); // the initial week
      v.setMode("week");
      expect(v.mode()).toBe("day");
      expect(v.chosenMode()).toBe("week");
      v.next(); // steps by day while narrow
      expect(v.selected()).toBe("2026-10-15");
      setNarrow(false);
      expect(v.mode()).toBe("week");
      dispose();
    });
  });

  it("keeps the month view when narrow", () => {
    createRoot((dispose) => {
      const v = createViewState(clock, () => true);
      v.setMode("month");
      expect(v.mode()).toBe("month");
      v.next();
      expect(v.title()).toBe("November 2026");
      dispose();
    });
  });

  it("asks for a scroll to a minute, again for the same minute", () => {
    withView(() => false, (v) => {
      expect(v.scrollTarget()).toBeNull();
      v.scrollToMinute(540);
      const first = v.scrollTarget();
      expect(first?.minute).toBe(540);
      v.scrollToMinute(540);
      expect(v.scrollTarget()?.minute).toBe(540);
      expect(v.scrollTarget()?.id).not.toBe(first?.id);
    });
  });
});
