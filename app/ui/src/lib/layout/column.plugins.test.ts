import { describe, expect, it } from "vitest";
import type { Attachment, ItemOccupancy, Occurrence } from "../api";
import type { DateString } from "../dates";
import { MON, TUE, WED, occ } from "../../test/layoutFixtures";
import { type LayoutOptions, layoutColumn as layoutColumnIn, layoutWeek as layoutWeekIn } from "./column";
import { DESIGN_WINDOW } from "./window";

// These tests pin the bands, overhead and conflicts at the edges of the design window (6:00 to 1:00);
// the app's window starts at midnight and is covered by the last describe (D53).
const layoutColumn = (date: DateString, list: readonly Occurrence[], options: LayoutOptions = {}) =>
  layoutColumnIn(date, list, { window: DESIGN_WINDOW, ...options });
const layoutWeek = (days: readonly DateString[], list: readonly Occurrence[], options: LayoutOptions = {}) =>
  layoutWeekIn(days, list, { window: DESIGN_WINDOW, ...options });

const SLEEP = "core-sleep/night";
const isBackground = (typeId: string) => typeId === SLEEP;
const night = (id: string, date: string, planned: [number, number], actual?: [number, number]) => ({
  ...occ(id, date, planned, actual, "Sleep"),
  type_id: SLEEP,
});

function attachment(label: string, start: number, end: number, extra: Partial<Attachment> = {}): Attachment {
  return { plugin: "core-overhead", extension: "core-overhead/steps", label, span: { start, end }, stale: false, ...extra };
}

function entry(
  itemId: string,
  date: string,
  planned: [number, number],
  occupied: [number, number],
  attachments: Attachment[] = [],
): ItemOccupancy {
  return {
    context_id: `${itemId}@${date}`,
    item_id: itemId,
    occurrence_date: null,
    proposal: null,
    date,
    planned: { start: planned[0], end: planned[1] },
    actual: null,
    occupied: { start: occupied[0], end: occupied[1] },
    attachments,
  };
}

const index = (...entries: ItemOccupancy[]) =>
  new Map(entries.map((e) => [`${e.item_id}@${e.date}`, e] as const));

describe("sleep bands", () => {
  it("draws a night through the columns it spans, with the bed rule in the first and the wake rule in the next", () => {
    const list = [night("n", MON, [1410, 1860])];
    const mon = layoutColumn(MON, list, { isBackground });
    const tue = layoutColumn(TUE, list, { isBackground });
    expect(mon.items).toEqual([]);
    expect(mon.bands).toHaveLength(1);
    expect(mon.bands[0]).toMatchObject({ bedRule: true, wakeRule: false, labelMinute: 1410 });
    expect(mon.bands[0]?.plan).toMatchObject({ start: 1410, end: 1500, cutBottom: true });
    expect(tue.bands[0]).toMatchObject({ bedRule: false, wakeRule: true, labelMinute: 420 });
    expect(tue.bands[0]?.plan).toMatchObject({ start: 360, end: 420, cutTop: true });
  });

  it("handles a late bedtime filed under the date with a start at or after 1440", () => {
    const list = [night("n", MON, [1470, 1920])];
    const mon = layoutColumn(MON, list, { isBackground });
    expect(mon.bands[0]?.plan).toMatchObject({ start: 1470, end: 1500 });
    expect(mon.bands[0]).toMatchObject({ bedRule: true, wakeRule: false });
    const tue = layoutColumn(TUE, list, { isBackground });
    expect(tue.bands[0]?.plan).toMatchObject({ start: 360, end: 480 });
    expect(tue.bands[0]).toMatchObject({ bedRule: false, wakeRule: true });
  });

  it("starts the band at the window's end when the bedtime is after it: no band in that column", () => {
    const list = [night("n", MON, [1500, 1900])];
    expect(layoutColumn(MON, list, { isBackground }).bands).toEqual([]);
    expect(layoutColumn(TUE, list, { isBackground }).bands).toHaveLength(1);
  });

  it("places the logged night as a second box over the plan", () => {
    const list = [night("n", MON, [1410, 1860], [1430, 1845])];
    const mon = layoutColumn(MON, list, { isBackground });
    expect(mon.bands[0]?.actual).toMatchObject({ start: 1430, end: 1500 });
    expect(layoutColumn(TUE, list, { isBackground }).bands[0]?.actual).toMatchObject({ start: 360, end: 405 });
  });

  it("is not a card: it takes no lane, and is offered at the edge only for hours no column draws (D52)", () => {
    const list = [night("n", MON, [1410, 1860]), occ("a", MON, [1380, 1440])];
    const mon = layoutColumn(MON, list, { isBackground });
    expect(mon.items).toHaveLength(1);
    expect(mon.items[0]).toMatchObject({ lane: 0, lanes: 1 });
    expect(mon.earlier).toEqual([]);
    const early = layoutColumn(MON, [night("e", MON, [0, 300])], { isBackground });
    expect(early.earlier.map((h) => h.occurrence.item_id)).toEqual(["e"]);
  });

  it("treats every occurrence as a card without the predicate", () => {
    const mon = layoutColumn(MON, [night("n", MON, [1410, 1860])]);
    expect(mon.items).toHaveLength(1);
    expect(mon.bands).toEqual([]);
  });
});

describe("layoutWeek sleep tab stops", () => {
  it("marks a band second half only when an earlier shown column draws the same night", () => {
    const list = [night("n", MON, [1410, 1860])];
    const week = layoutWeek([MON, TUE], list, { isBackground });
    expect(week.map((c) => c.bands.map((b) => b.secondHalf))).toEqual([[false], [true]]);
    // Day view of the second day: the bed half is not shown, so the wake half is the stop.
    expect(layoutWeek([TUE], list, { isBackground })[0]?.bands[0]?.secondHalf).toBe(false);
  });
});

describe("overhead", () => {
  it("places the attachments from the occupancy above and below the plan", () => {
    const list = [occ("gym", MON, [1080, 1140])];
    const occupancy = index(
      entry("gym", MON, [1080, 1140], [1050, 1180], [attachment("Pack bag", 1050, 1060), attachment("Commute", 1060, 1080), attachment("Shower", 1140, 1160), attachment("Commute", 1160, 1180)]),
    );
    const [item] = layoutColumn(MON, list, { occupancy }).items;
    expect(item?.overhead.map((o) => o.attachment.label)).toEqual(["Pack bag", "Commute", "Shower", "Commute"]);
    expect(item?.overhead[0]?.box).toMatchObject({ start: 1050, end: 1060, height: 6 });
    expect(item?.overhead[3]?.box).toMatchObject({ start: 1160, end: 1180 });
  });

  it("keeps the stale flag of an attachment", () => {
    const occupancy = index(entry("a", MON, [540, 600], [500, 600], [attachment("Commute", 500, 540, { stale: true })]));
    const [item] = layoutColumn(MON, [occ("a", MON, [540, 600])], { occupancy }).items;
    expect(item?.overhead[0]?.attachment.stale).toBe(true);
  });

  it("clips overhead to the window and shifts it into the next column for an item that runs past midnight", () => {
    const occupancy = index(entry("late", MON, [1380, 1440], [1400, 1500], [attachment("Commute", 1440, 1500)]));
    const list = [occ("late", MON, [1380, 1440])];
    expect(layoutColumn(MON, list, { occupancy }).items[0]?.overhead[0]?.box).toMatchObject({ start: 1440, end: 1500 });
    const tue = layoutColumn(TUE, list, { occupancy });
    // Tuesday's column has nothing of the item (its tail ends at 1500, the overhead is on Monday's clock).
    expect(tue.items).toEqual([]);
  });

  it("does not draw overhead without an occupancy entry", () => {
    const [item] = layoutColumn(MON, [occ("a", MON, [540, 600])]).items;
    expect(item?.overhead).toEqual([]);
  });

  it("packs lanes by the occupied span, not just the plan", () => {
    // Two plans that do not touch, but the first one's overhead runs into the second.
    const list = [occ("a", MON, [540, 600]), occ("b", MON, [615, 660])];
    const alone = layoutColumn(MON, list);
    expect(alone.items.map((i) => i.lanes)).toEqual([1, 1]);
    const occupancy = index(entry("a", MON, [540, 600], [540, 630], [attachment("Shower", 600, 630)]));
    const packed = layoutColumn(MON, list, { occupancy });
    expect(packed.items.map((i) => [i.lane, i.lanes])).toEqual([
      [0, 2],
      [1, 2],
    ]);
  });
});

describe("conflicts", () => {
  const nights = [night("n1", MON, [1410, 1860]), night("n0", "2026-10-11", [1410, 1860])];

  it("hatches the occupied minutes inside the night, overhead included", () => {
    // Concert 9:30pm to 11:30pm and a 40 minute commute after it.
    const occupancy = index(entry("c", MON, [1290, 1410], [1290, 1450], [attachment("Commute", 1410, 1450)]));
    const [item] = layoutColumn(MON, [...nights, occ("c", MON, [1290, 1410])], { occupancy, isBackground }).items;
    expect(item?.conflicts.minutes).toBe(40);
    expect(item?.conflicts.boxes).toHaveLength(1);
    expect(item?.conflicts.boxes[0]).toMatchObject({ start: 1410, end: 1450 });
  });

  it("uses the plan alone when there is no occupancy entry", () => {
    const [item] = layoutColumn(MON, [...nights, occ("c", MON, [1400, 1450])], { isBackground }).items;
    expect(item?.conflicts).toMatchObject({ minutes: 40 });
  });

  it("finds the previous night in the column of an early item", () => {
    const [run] = layoutColumn(TUE, [...nights, occ("run", TUE, [420, 470])], {
      isBackground,
      occupancy: index(entry("run", TUE, [420, 470], [410, 470], [attachment("Warm-up", 410, 420)])),
    }).items;
    expect(run?.conflicts.minutes).toBe(10);
    expect(run?.conflicts.boxes[0]).toMatchObject({ start: 410, end: 420 });
  });

  it("has none for an item clear of sleep", () => {
    const [item] = layoutColumn(MON, [...nights, occ("a", MON, [540, 600])], { isBackground }).items;
    expect(item?.conflicts).toEqual({ boxes: [], minutes: 0 });
  });

  it("draws the stretch in the column it falls in, and counts all of it", () => {
    // Monday 11:00pm to Tuesday 8am overlaps the night on both clocks.
    const list = [...nights, occ("long", MON, [1380, 1920])];
    const week = layoutWeek([MON, TUE], list, { isBackground });
    expect(week[0]?.items[0]?.conflicts.boxes[0]).toMatchObject({ start: 1410, end: 1500 });
    expect(week[1]?.items[0]?.conflicts.boxes[0]).toMatchObject({ start: 360, end: 420 });
    expect(week[1]?.items[0]?.conflicts.minutes).toBe(450);
  });

  it("does not hold a night against itself or another night", () => {
    const week = layoutWeek([MON, TUE, WED], nights, { isBackground });
    expect(week.flatMap((c) => c.items)).toEqual([]);
  });
});

describe("last night's spill before the design window (D52)", () => {
  // Mon's night 23:00 to 05:00: on the design window the Tue column starts at 6:00, so no band is drawn there.
  const early = [night("n", MON, [1380, 1740])];

  it("lists a night that ends before the window in the next column, as earlier", () => {
    const tue = layoutColumn(TUE, early, { isBackground });
    expect(tue.bands).toEqual([]);
    expect(tue.earlier.map((h) => h.key)).toEqual([`n@${MON}`]);
    expect(tue.earlier[0]?.carried).toBe(true);
  });

  it("does not list it in its own column, where the band is drawn", () => {
    expect(layoutColumn(MON, early, { isBackground }).earlier).toEqual([]);
  });

  it("does not list a night whose tail reaches into the window: its band is drawn", () => {
    const list = [night("n", MON, [1380, 1860])];
    const tue = layoutColumn(TUE, list, { isBackground });
    expect(tue.bands).toHaveLength(1);
    expect(tue.earlier).toEqual([]);
  });

  it("lists it for the logged part too: a night planned in the evening but logged only before the window", () => {
    const list = [night("n", MON, [1380, 1740], [1500, 1700])];
    expect(layoutColumn(TUE, list, { isBackground }).earlier).toHaveLength(1);
  });

  it("offers a night once in a week: not in the next column when the night's own column draws it", () => {
    const week = layoutWeek([MON, TUE], early, { isBackground });
    expect(week.map((c) => c.earlier.length)).toEqual([0, 0]);
  });

  it("offers it in the first column of a view that starts after the night's date", () => {
    const week = layoutWeek([TUE, WED], early, { isBackground });
    expect(week.map((c) => c.earlier.map((h) => h.key))).toEqual([[`n@${MON}`], []]);
  });

  it("lists a night filed in the early morning of its own date, which no column draws", () => {
    const list = [night("n", TUE, [60, 300])];
    expect(layoutColumn(TUE, list, { isBackground }).earlier.map((h) => h.key)).toEqual([`n@${TUE}`]);
  });

  it("puts the carried night before the day's own early items", () => {
    const list = [...early, occ("wake", TUE, [300, 330])];
    const tue = layoutColumn(TUE, list, { isBackground });
    expect(tue.earlier.map((h) => h.occurrence.item_id)).toEqual(["n", "wake"]);
  });
});

describe("last night's spill on the whole-day window (D53)", () => {
  const spill = [night("n", MON, [1380, 1740])]; // 23:00 to 05:00
  const column = (date: DateString, list: readonly Occurrence[]) => layoutColumnIn(date, list, { isBackground });

  it("draws the spill as a band from the top of the next column, so it is selectable like any night", () => {
    const tue = column(TUE, spill);
    expect(tue.bands).toHaveLength(1);
    expect(tue.bands[0]).toMatchObject({ key: `n@${MON}`, wakeRule: true, bedRule: false });
    expect(tue.bands[0]?.plan).toMatchObject({ start: 0, end: 300, top: 0, height: 180, cutTop: true });
    expect(tue.earlier).toEqual([]);
  });

  it("lists nothing earlier for a night filed in the early morning of its own date: its band is drawn", () => {
    const list = [night("n", TUE, [60, 300])];
    const tue = column(TUE, list);
    expect(tue.bands.map((b) => b.key)).toEqual([`n@${TUE}`]);
    expect(tue.earlier).toEqual([]);
  });

  it("draws a logged part before 6:00 as the darker fill", () => {
    const list = [night("n", MON, [1380, 1740], [1500, 1700])];
    expect(column(TUE, list).bands[0]?.actual).toMatchObject({ start: 60, end: 260 });
  });

  it("is a tab stop in the first shown column only: the day view of Tuesday has it, a week from Monday has it on Monday", () => {
    const week = layoutWeekIn([MON, TUE], spill, { isBackground });
    expect(week.map((c) => c.bands.map((b) => b.secondHalf))).toEqual([[false], [true]]);
    expect(layoutWeekIn([TUE], spill, { isBackground })[0]?.bands[0]?.secondHalf).toBe(false);
  });

  it("holds an early run against last night's spill", () => {
    const tue = column(TUE, [...spill, occ("run", TUE, [270, 330])]);
    expect(tue.items[0]?.conflicts.minutes).toBe(30);
  });
});

describe("a day that ends before bedtime (D94)", () => {
  const SHORT_DAY = { start: 420, end: 1320, hourPx: 36 };

  it("offers a night that starts after the window end as later in its own column", () => {
    const week = layoutWeekIn([MON], [night("n", MON, [1380, 1860])], { window: SHORT_DAY, isBackground });
    expect(week[0]?.bands).toEqual([]);
    expect(week[0]?.later.map((h) => h.key)).toEqual(["n@" + MON]);
  });

  it("leaves it unlisted, here and in the next column, where a shown column draws it", () => {
    const week = layoutWeekIn([MON, TUE], [night("n", MON, [1200, 1860])], { window: SHORT_DAY, isBackground });
    expect(week[0]?.bands).toHaveLength(1);
    expect(week[0]?.later).toEqual([]);
    expect(week[1]?.earlier).toEqual([]); // drawn on Monday: listed nowhere
  });

  it("does not offer a night of another date as later, nor one that starts inside the window", () => {
    expect(layoutColumnIn(TUE, [night("n", MON, [1380, 1860])], { window: SHORT_DAY, isBackground }).later).toEqual([]);
    expect(layoutColumnIn(MON, [night("m", MON, [1260, 1860])], { window: SHORT_DAY, isBackground }).later).toEqual([]);
  });
});
