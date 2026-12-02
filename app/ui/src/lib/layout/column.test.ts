import { describe, expect, it } from "vitest";
import type { Occurrence } from "../api";
import type { DateString } from "../dates";
import { type LayoutOptions, layoutColumn as layoutColumnIn, layoutWeek as layoutWeekIn } from "./column";
import { DEFAULT_WINDOW, DESIGN_WINDOW, minuteToY } from "./window";
import { MON, TUE, WED, occ } from "../../test/layoutFixtures";

// Most of these tests pin the clipping and the off-window lists at the edges of the design window (6:00 to 1:00),
// which a window argument still gives; the app's own window starts at midnight and is covered at the end (D53).
const DESIGN: LayoutOptions = { window: DESIGN_WINDOW };
const layoutColumn = (date: DateString, list: readonly Occurrence[], options: LayoutOptions = DESIGN) =>
  layoutColumnIn(date, list, options);
const layoutWeek = (days: readonly DateString[], list: readonly Occurrence[], options: LayoutOptions = DESIGN) =>
  layoutWeekIn(days, list, options);

describe("layoutColumn", () => {
  it("places a plan with no actual", () => {
    const col = layoutColumn(MON, [occ("a", MON, [540, 660])]);
    expect(col.date).toBe(MON);
    expect(col.items).toHaveLength(1);
    const [item] = col.items;
    expect(item?.key).toBe(`a@${MON}`);
    expect(item?.plan).toMatchObject({ top: 108, height: 72 });
    expect(item?.actual).toBeNull();
    expect(item?.carried).toBe(false);
    expect(item).toMatchObject({ lane: 0, lanes: 1 });
  });

  it("only shows occurrences of the column's date", () => {
    const list = [occ("a", MON, [540, 600]), occ("b", TUE, [540, 600])];
    expect(layoutColumn(MON, list).items.map((i) => i.occurrence.item_id)).toEqual(["a"]);
    expect(layoutColumn(TUE, list).items.map((i) => i.occurrence.item_id)).toEqual(["b"]);
  });

  it("places an actual that starts late and overruns, beside the plan", () => {
    const [item] = layoutColumn(MON, [occ("a", MON, [540, 660], [550, 680])]).items;
    expect(item?.plan).toMatchObject({ start: 540, end: 660 });
    expect(item?.actual).toMatchObject({ start: 550, end: 680, top: 114, height: 78 });
  });

  it("places an actual entirely outside the plan", () => {
    const [item] = layoutColumn(MON, [occ("a", MON, [540, 600], [900, 960])]).items;
    expect(item?.plan).toMatchObject({ start: 540, end: 600 });
    expect(item?.actual).toMatchObject({ start: 900, end: 960 });
    // Text stays on the plan, not on the distant fill.
    expect(item?.text.inverted).toBe(false);
    expect(item?.text.padTop).toBe(4);
  });

  it("keeps an item whose plan is outside the window but whose actual is inside", () => {
    const [item] = layoutColumn(MON, [occ("a", MON, [100, 200], [600, 660])]).items;
    expect(item?.plan).toBeNull();
    expect(item?.actual).toMatchObject({ start: 600, end: 660 });
    expect(item?.text.inverted).toBe(true);
  });

  describe("items outside the visible hours", () => {
    it("draws no box but reports them as earlier or later, in time order", () => {
      const col = layoutColumn(MON, [
        occ("wake", MON, [240, 240]),
        occ("flight", MON, [300, 345]),
        occ("late", MON, [1500, 1560]),
      ]);
      expect(col.items).toEqual([]);
      expect(col.earlier.map((h) => h.occurrence.item_id)).toEqual(["wake", "flight"]);
      expect(col.earlier[0]?.key).toBe(`wake@${MON}`);
      expect(col.later.map((h) => h.occurrence.item_id)).toEqual(["late"]);
    });

    it("reports nothing for items that are drawn, even when only cut by the window", () => {
      const col = layoutColumn(MON, [occ("a", MON, [330, 420]), occ("b", MON, [540, 600])]);
      expect(col.items).toHaveLength(2);
      expect(col.earlier).toEqual([]);
      expect(col.later).toEqual([]);
    });

    it("treats a span ending exactly at the window start as earlier", () => {
      expect(layoutColumn(MON, [occ("a", MON, [300, 360])]).earlier.map((h) => h.key)).toEqual([`a@${MON}`]);
      expect(layoutColumn(MON, [occ("z", MON, [360, 360])]).earlier).toEqual([]);
    });

    it("keeps an item drawn when only its actual is inside the window", () => {
      const col = layoutColumn(MON, [occ("a", MON, [100, 200], [600, 660])]);
      expect(col.items).toHaveLength(1);
      expect(col.earlier).toEqual([]);
    });

    it("reports an item earlier only when plan and actual are both before the window", () => {
      const col = layoutColumn(MON, [occ("a", MON, [120, 240], [130, 250])]);
      expect(col.items).toEqual([]);
      expect(col.earlier.map((h) => h.occurrence.item_id)).toEqual(["a"]);
    });

    it("orders by planned start, the time the accessible name shows", () => {
      const col = layoutColumn(MON, [occ("b", MON, [200, 220]), occ("a", MON, [250, 260], [100, 110])]);
      expect(col.earlier.map((h) => h.occurrence.item_id)).toEqual(["b", "a"]);
    });

    it("lists an item only in the column of its own date", () => {
      // Yesterday's small hours and tomorrow's are not this column's to report; their own columns do.
      const week = layoutWeek(
        [MON, TUE],
        [occ("small-hours-yesterday", "2026-10-11", [60, 120]), occ("tue-early", TUE, [120, 180])],
      );
      expect(week.map((c) => c.earlier.map((h) => h.occurrence.item_id))).toEqual([[], ["tue-early"]]);
      expect(week.map((c) => c.later.length)).toEqual([0, 0]);
    });

    it("uses the custom window for both edges", () => {
      const win = { start: 480, end: 720, hourPx: 60 };
      const col = layoutColumn(MON, [occ("e", MON, [300, 360]), occ("l", MON, [900, 960]), occ("in", MON, [540, 600])], {
        window: win,
      });
      expect(col.earlier.map((h) => h.occurrence.item_id)).toEqual(["e"]);
      expect(col.later.map((h) => h.occurrence.item_id)).toEqual(["l"]);
      expect(col.items).toHaveLength(1);
    });
  });

  it("clips an item that starts before the window and flags it", () => {
    const [item] = layoutColumn(MON, [occ("a", MON, [330, 420])]).items;
    expect(item?.plan).toMatchObject({ start: 360, end: 420, top: 0, cutTop: true, cutBottom: false });
  });

  describe("items crossing midnight", () => {
    const sleep = occ("sleep", MON, [1410, 1860]); // 23:30 to 07:00 next day

    it("draws the head in the column of its own date, cut at the bottom", () => {
      const [item] = layoutColumn(MON, [sleep]).items;
      expect(item?.plan).toMatchObject({ start: 1410, end: 1500, top: 630, height: 54, cutBottom: true, cutTop: false });
      expect(item?.carried).toBe(false);
    });

    it("draws the tail in the next column, cut at the top and marked as carried", () => {
      const [item] = layoutColumn(TUE, [sleep]).items;
      expect(item?.plan).toMatchObject({ start: 360, end: 420, top: 0, height: 36, cutTop: true, cutBottom: false });
      expect(item?.carried).toBe(true);
      expect(item?.key).toBe(`sleep@${MON}`);
    });

    it("does not draw it two days later", () => {
      expect(layoutColumn(WED, [sleep]).items).toEqual([]);
    });

    it("does not draw the lookback day as a column of its own", () => {
      // The store returns Sunday's item for a week that starts on Monday.
      const sunday = "2026-10-11";
      const week = layoutWeek([MON, TUE, WED], [occ("sun-late", sunday, [1320, 1440])]);
      expect(week.map((c) => c.items.length)).toEqual([0, 0, 0]);
      // But a tail that reaches into Monday's visible hours is drawn there.
      const tail = layoutWeek([MON], [occ("sun-night", sunday, [1380, 1860])]);
      expect(tail[0]?.items[0]?.plan).toMatchObject({ start: 360, end: 420, cutTop: true });
      expect(tail[0]?.items[0]?.carried).toBe(true);
    });

    it("splits the actual across columns independently of the plan", () => {
      const o = occ("sleep", MON, [1410, 1860], [1440, 1900]);
      const head = layoutColumn(MON, [o]).items[0];
      const tail = layoutColumn(TUE, [o]).items[0];
      expect(head?.actual).toMatchObject({ start: 1440, end: 1500, cutBottom: true });
      expect(tail?.actual).toMatchObject({ start: 360, end: 460, cutTop: true });
    });

    it("shows the early hours of the next date at the bottom of this column", () => {
      const col = layoutColumn(MON, [occ("late-call", TUE, [30, 90])]);
      expect(col.items[0]?.plan).toMatchObject({ start: 1470, end: 1500, top: 666, cutBottom: true });
      expect(col.items[0]?.carried).toBe(false);
      expect(layoutColumn(TUE, [occ("late-call", TUE, [30, 90])]).items).toEqual([]);
    });

    it("handles a plan that began on the evening before its date (negative start)", () => {
      const o = occ("odd", TUE, [-60, 500]);
      expect(layoutColumn(MON, [o]).items[0]?.plan).toMatchObject({ start: 1380, end: 1500, cutBottom: true });
      expect(layoutColumn(TUE, [o]).items[0]?.plan).toMatchObject({ start: 360, end: 500, cutTop: true });
    });
  });

  describe("overlap lanes", () => {
    it("puts two overlapping items side by side", () => {
      const col = layoutColumn(MON, [occ("a", MON, [540, 660]), occ("b", MON, [600, 720])]);
      expect(col.items.map((i) => [i.occurrence.item_id, i.lane, i.lanes])).toEqual([
        ["a", 0, 2],
        ["b", 1, 2],
      ]);
    });

    it("puts three overlapping items in three lanes", () => {
      const col = layoutColumn(MON, [
        occ("c", MON, [580, 640]),
        occ("a", MON, [540, 720]),
        occ("b", MON, [560, 700]),
      ]);
      expect(col.items.map((i) => [i.occurrence.item_id, i.lane, i.lanes])).toEqual([
        ["a", 0, 3],
        ["b", 1, 3],
        ["c", 2, 3],
      ]);
    });

    it("leaves later non-overlapping items at full width", () => {
      const col = layoutColumn(MON, [
        occ("a", MON, [540, 660]),
        occ("b", MON, [600, 720]),
        occ("c", MON, [900, 960]),
      ]);
      expect(col.items.map((i) => i.lanes)).toEqual([2, 2, 1]);
    });

    it("counts the actual when deciding what overlaps", () => {
      // The plans are apart, but a's overrun runs into b's plan.
      const col = layoutColumn(MON, [occ("a", MON, [540, 600], [540, 660]), occ("b", MON, [620, 680])]);
      expect(col.items.map((i) => i.lanes)).toEqual([2, 2]);
    });

    it("gives zero-length and tiny items at the same time separate lanes", () => {
      const zero = layoutColumn(MON, [occ("a", MON, [600, 600]), occ("b", MON, [600, 600])]);
      expect(zero.items.map((i) => [i.lane, i.lanes])).toEqual([
        [0, 2],
        [1, 2],
      ]);
      const tiny = layoutColumn(MON, [occ("a", MON, [600, 605]), occ("b", MON, [603, 608])]);
      expect(tiny.items.map((i) => i.lanes)).toEqual([2, 2]);
    });

    it("separates a tiny item from one that starts inside its minimum height", () => {
      // 14px is about 23 minutes: b starts 10 minutes after a's 5-minute box begins.
      const col = layoutColumn(MON, [occ("a", MON, [600, 605]), occ("b", MON, [610, 660])]);
      expect(col.items.map((i) => i.lanes)).toEqual([2, 2]);
      const apart = layoutColumn(MON, [occ("a", MON, [600, 605]), occ("b", MON, [630, 660])]);
      expect(apart.items.map((i) => i.lanes)).toEqual([1, 1]);
    });

    it("ignores lane clusters across the column boundary", () => {
      // Same minutes on different dates do not compete for lanes.
      const col = layoutColumn(MON, [occ("a", MON, [540, 600]), occ("b", TUE, [540, 600])]);
      expect(col.items).toHaveLength(1);
      expect(col.items[0]?.lanes).toBe(1);
    });
  });

  it("orders items by start", () => {
    const col = layoutColumn(MON, [occ("late", MON, [900, 960]), occ("early", MON, [480, 540])]);
    expect(col.items.map((i) => i.occurrence.item_id)).toEqual(["early", "late"]);
  });

  it("uses a custom window", () => {
    const win = { start: 480, end: 720, hourPx: 60 };
    const [item] = layoutColumn(MON, [occ("a", MON, [540, 600])], { window: win }).items;
    expect(item?.plan).toMatchObject({ top: 60, height: 60 });
    expect(layoutColumn(MON, [occ("b", MON, [900, 960])], { window: win }).items).toEqual([]);
  });
});

describe("layoutWeek", () => {
  it("returns one column per day in order", () => {
    const days = [MON, TUE, WED];
    const week = layoutWeek(days, [occ("a", TUE, [540, 600])]);
    expect(week.map((c) => c.date)).toEqual(days);
    expect(week.map((c) => c.items.length)).toEqual([0, 1, 0]);
  });
});

describe("layoutWeek hidden items", () => {
  const draws = (week: ReturnType<typeof layoutWeek>, key: string) =>
    week.filter((c) => c.items.some((i) => i.key === key)).map((c) => c.date);
  const listed = (week: ReturnType<typeof layoutWeek>, key: string) =>
    week.filter((c) => [...c.earlier, ...c.later].some((h) => h.key === key)).map((c) => c.date);

  it("does not list an item that the previous column draws at its bottom", () => {
    const week = layoutWeek([MON, TUE], [occ("x", TUE, [30, 90])]);
    expect(draws(week, `x@${TUE}`)).toEqual([MON]);
    expect(week[1]?.earlier).toEqual([]);
  });

  it("lists it when the previous column is not shown (day view, first column)", () => {
    expect(listed(layoutWeek([TUE], [occ("x", TUE, [30, 90])]), `x@${TUE}`)).toEqual([TUE]);
    expect(listed(layoutWeek([TUE, WED], [occ("x", TUE, [30, 90])]), `x@${TUE}`)).toEqual([TUE]);
  });

  it("lists an item that starts at 1:00 or later, which the previous column cannot draw", () => {
    const week = layoutWeek([MON, TUE], [occ("x", TUE, [60, 120])]);
    expect(draws(week, `x@${TUE}`)).toEqual([]);
    expect(listed(week, `x@${TUE}`)).toEqual([TUE]);
  });

  it("draws or lists every item of a shown date, never both and never neither", () => {
    const spans: [number, number, [number, number]?][] = [
      [0, 0],
      [0, 30],
      [59, 59],
      [59, 61],
      [60, 60],
      [60, 120],
      [359, 359],
      [300, 360],
      [360, 360],
      [359, 361],
      [1439, 1440],
      [1440, 1500],
      [1499, 1499],
      [1500, 1500],
      [1500, 1560],
      [-60, 30],
      [-60, -30],
      [-600, -500],
      [100, 200, [30, 40]],
      [100, 200, [1450, 1470]],
      [100, 200, [600, 660]],
      [1600, 1700, [200, 250]],
      [600, 500],
    ];
    const days = [MON, TUE, WED];
    for (const date of days) {
      for (const [start, end, actual] of spans) {
        const o = occ("x", date, [start, end], actual);
        const key = `x@${date}`;
        const week = layoutWeek(days, [o]);
        const where = `${date} [${start},${end}] ${JSON.stringify(actual)}`;
        expect({ where, drawn: draws(week, key).length > 0, listed: listed(week, key).length > 0 }).toSatisfy(
          (r: { drawn: boolean; listed: boolean }) => r.drawn !== r.listed,
        );
        // The same holds in a one-day view of that date.
        const day = layoutWeek([date], [o]);
        expect({ where, drawn: draws(day, key).length > 0, listed: listed(day, key).length > 0 }).toSatisfy(
          (r: { drawn: boolean; listed: boolean }) => r.drawn !== r.listed,
        );
      }
    }
  });
});

describe("the whole-day window (D53)", () => {
  const full = (date: DateString, list: readonly Occurrence[]) => layoutColumnIn(date, list);

  it("is the default and draws the small hours that the design window listed as earlier", () => {
    const col = layoutColumnIn(MON, [occ("wake", MON, [240, 300]), occ("flight", MON, [300, 345])]);
    expect(col.items.map((i) => i.occurrence.item_id)).toEqual(["wake", "flight"]);
    expect(col.items[0]?.plan).toMatchObject({ top: minuteToY(240, DEFAULT_WINDOW), height: 36, cutTop: false });
    expect(col.earlier).toEqual([]);
    expect(col.later).toEqual([]);
  });

  it("draws an item at midnight from the top of the column", () => {
    const [item] = full(MON, [occ("a", MON, [0, 60])]).items;
    expect(item?.plan).toMatchObject({ top: 0, height: 36, cutTop: false });
  });

  it("draws the tail of an evening item from the top of the next column, cut only at the day before", () => {
    const [item] = full(TUE, [occ("late", MON, [1380, 1500])]).items;
    expect(item?.plan).toMatchObject({ start: 0, end: 60, top: 0, height: 36, cutTop: true });
    expect(item?.carried).toBe(true);
  });

  it("still lists what starts at or after the end of the window, which nothing draws", () => {
    const col = full(MON, [occ("late", MON, [1500, 1560])]);
    expect(col.items).toEqual([]);
    expect(col.later.map((h) => h.occurrence.item_id)).toEqual(["late"]);
  });

  it("draws an item of the first hour of the next date both at the bottom of this column and at the top of its own", () => {
    const week = layoutWeekIn([MON, TUE], [occ("x", TUE, [30, 90])]);
    expect(week.map((c) => c.items.length)).toEqual([1, 1]);
    expect(week[0]?.items[0]?.plan).toMatchObject({ start: 1470, end: 1500, cutBottom: true });
    expect(week[1]?.items[0]?.plan).toMatchObject({ start: 30, end: 90, top: 18 });
    expect(week.map((c) => c.earlier.length)).toEqual([0, 0]);
  });

  it("marks the copy of the next day's first hour at the bottom as ahead, and no other box", () => {
    const week = layoutWeekIn([MON, TUE, WED], [occ("x", TUE, [30, 90]), occ("night", MON, [1380, 1500])]);
    expect(week.map((c) => c.items.map((i) => [i.key, i.ahead]))).toEqual([
      [[`night@${MON}`, false], [`x@${TUE}`, true]],
      [[`night@${MON}`, false], [`x@${TUE}`, false]],
      [],
    ]);
  });

  it("marks no copy as ahead when the column of its own date is not shown", () => {
    // The day view of Monday, and a week that ends on Sunday: the bottom copy is the only one.
    expect(layoutWeekIn([MON], [occ("x", TUE, [30, 90])])[0]?.items.map((i) => i.ahead)).toEqual([false]);
    expect(layoutWeekIn([MON, WED], [occ("x", TUE, [30, 90])]).map((c) => c.items.map((i) => i.ahead))).toEqual([[false], []]);
  });


  it("draws or lists every item of a shown date, never both and never neither", () => {
    const days = [MON, TUE, WED];
    const spans: [number, number][] = [[0, 0], [0, 30], [59, 61], [359, 361], [1439, 1440], [1440, 1500], [1499, 1499], [1500, 1500], [1500, 1560], [-60, 30], [-600, -500], [600, 500]];
    for (const date of days) {
      for (const [start, end] of spans) {
        const week = layoutWeekIn(days, [occ("x", date, [start, end])]);
        const key = `x@${date}`;
        const drawn = week.some((c) => c.items.some((i) => i.key === key));
        const listed = week.some((c) => [...c.earlier, ...c.later].some((h) => h.key === key));
        expect({ span: [start, end], drawn: drawn !== listed }).toEqual({ span: [start, end], drawn: true });
      }
    }
  });
});
