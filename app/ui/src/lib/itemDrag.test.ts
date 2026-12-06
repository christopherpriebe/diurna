import { describe, expect, it } from "vitest";
import { DEFAULT_WINDOW, DESIGN_WINDOW } from "./layout";
import {
  DRAG_THRESHOLD_PX,
  columnIndexAt,
  draggedDuration,
  draggedTopEdge,
  draggedSlot,
  draggedStart,
  dragOutcome,
  pastThreshold,
  snapToQuarter,
} from "./itemDrag";

/** Pixels per hour of the default grid: 15 minutes are 9px. */
const H = 36;

describe("pastThreshold", () => {
  it("counts a press that moved less than 4px as a click", () => {
    expect(DRAG_THRESHOLD_PX).toBe(4);
    expect(pastThreshold(0, 0)).toBe(false);
    expect(pastThreshold(3, 0)).toBe(false);
    expect(pastThreshold(2, -2)).toBe(false);
  });

  it("counts a move of 4px or more in any direction as a drag", () => {
    expect(pastThreshold(0, 4)).toBe(true);
    expect(pastThreshold(-4, 0)).toBe(true);
    expect(pastThreshold(3, 3)).toBe(true);
  });
});

describe("snapToQuarter", () => {
  it("rounds to the nearest quarter of an hour", () => {
    expect(snapToQuarter(540)).toBe(540);
    expect(snapToQuarter(546)).toBe(540);
    expect(snapToQuarter(548)).toBe(555);
    expect(snapToQuarter(-8)).toBe(-15);
  });
});

describe("draggedStart", () => {
  const plan = { start: 540, duration: 120 };

  it("turns pixels into minutes at the grid's scale and snaps the start to a quarter hour", () => {
    expect(draggedStart(plan, 9, H)).toBe(555);
    expect(draggedStart(plan, 18, H)).toBe(570);
    expect(draggedStart(plan, 13, H)).toBe(555); // 21.7 min -> 9:21.7 -> 9:15
    expect(draggedStart(plan, -9, H)).toBe(525);
  });

  it("follows the zoom: at 64px an hour a pixel is less time", () => {
    expect(draggedStart(plan, 16, 64)).toBe(555);
    expect(draggedStart(plan, 64, 64)).toBe(600);
  });

  it("snaps an off-grid start to the grid rather than keeping its odd minutes", () => {
    expect(draggedStart({ start: 547, duration: 60 }, 9, H)).toBe(555);
  });

  it("keeps the start where it was for a move too small to reach the next quarter", () => {
    expect(draggedStart(plan, 3, H)).toBe(540);
  });

  it("never takes the start across midnight, as the keys do", () => {
    expect(draggedStart({ start: 30, duration: 60 }, -200, H)).toBe(0);
    expect(draggedStart({ start: 1380, duration: 30 }, 300, H)).toBe(1425); // 23:59 is the keys' limit; a drag stops on the grid
    expect(draggedStart({ start: 1439, duration: 30 }, 50, H)).toBe(1439);
  });

  it("keeps an early-morning start (filed under the evening before) from 24:00 on", () => {
    expect(draggedStart({ start: 1470, duration: 60 }, -300, H)).toBe(1440);
    expect(draggedStart({ start: 1470, duration: 60 }, 18, H)).toBe(1500);
  });

  it("keeps the end within the store's limit", () => {
    expect(draggedStart({ start: 1380, duration: 1440 }, 500, H)).toBeLessThan(1440);
  });

  it("keeps an off-quarter start for a movement of less than half a step, so a sideways drag changes nothing", () => {
    const odd = { start: 550, duration: 60 };
    expect(draggedStart(odd, 0, H)).toBe(550);
    expect(draggedStart(odd, 4, H)).toBe(550); // 6.7 minutes
    expect(draggedStart(odd, -4, H)).toBe(550);
    expect(draggedStart(odd, 5, H)).toBe(555); // 8.3 minutes: past half a step, so it snaps to the grid as before
    expect(dragOutcome("move", odd, 0, H, 0)).toMatchObject({ start: 550, changed: false });
    expect(dragOutcome("move", odd, 0, H, 1)).toMatchObject({ start: 550, changed: true });
  });

  describe("inside the drawn hours", () => {
    const win = { start: 360, end: 1320 }; // 6:00 to 22:00

    it("stops at the first drawn minute and at the last drawn quarter hour", () => {
      expect(draggedStart(plan, -2000, H, win)).toBe(360);
      expect(draggedStart(plan, 2000, H, win)).toBe(1305);
    });

    it("does not change a move that stays inside", () => {
      expect(draggedStart(plan, 18, H, win)).toBe(570);
      expect(draggedStart(plan, 18, H, DEFAULT_WINDOW)).toBe(570);
    });

    it("lets an item that already starts outside stay, or move towards the window", () => {
      expect(draggedStart({ start: 300, duration: 60 }, -100, H, win)).toBe(300);
      expect(draggedStart({ start: 300, duration: 60 }, 18, H, win)).toBe(330);
      expect(draggedStart({ start: 1400, duration: 30 }, 100, H, win)).toBe(1400);
    });

    it("stops an early-morning start (24:00 and later) at the last drawn quarter", () => {
      expect(draggedStart({ start: 1470, duration: 60 }, 18, H, DEFAULT_WINDOW)).toBe(1485);
    });
  });
});

describe("draggedDuration", () => {
  const plan = { start: 540, duration: 120 };

  it("moves the end by the snapped pixels and keeps the start", () => {
    expect(draggedDuration(plan, 9, H)).toBe(135);
    expect(draggedDuration(plan, -18, H)).toBe(90);
    expect(draggedDuration(plan, 0, H)).toBe(120);
  });

  it("snaps the end, not the length, to the quarter hour", () => {
    expect(draggedDuration({ start: 547, duration: 60 }, 9, H)).toBe(68); // end 10:07 + 15 -> 10:22 -> 10:15
  });

  it("stops at 15 minutes", () => {
    expect(draggedDuration(plan, -500, H)).toBe(15);
    expect(draggedDuration({ start: 540, duration: 30 }, -200, H)).toBe(15);
  });

  it("does not grow an item that is already shorter than the minimum", () => {
    expect(draggedDuration({ start: 540, duration: 10 }, -20, H)).toBe(10);
  });

  it("keeps the end inside the drawn hours", () => {
    const win = { start: 360, end: 1320 };
    expect(draggedDuration({ start: 1200, duration: 60 }, 2000, H, win)).toBe(120); // the end stops at 22:00
    expect(draggedDuration({ start: 1200, duration: 60 }, 18, H, win)).toBe(90);
    expect(draggedDuration({ start: 1200, duration: 180 }, 200, H, win)).toBe(180); // an end already past them stays
  });

  it("lets the end cross midnight up to the end of the next day", () => {
    expect(draggedDuration({ start: 1380, duration: 30 }, 90, H)).toBe(180);
    expect(draggedDuration({ start: 1380, duration: 30 }, 10_000, H)).toBe(1440);
  });
});

describe("draggedTopEdge", () => {
  const plan = { start: 540, duration: 120 }; // 9:00 to 11:00, the end is 660

  it("moves the start by the snapped pixels and keeps the end where it is", () => {
    expect(draggedTopEdge(plan, -9, H)).toEqual({ start: 525, duration: 135 });
    expect(draggedTopEdge(plan, 9, H)).toEqual({ start: 555, duration: 105 });
    expect(draggedTopEdge(plan, 13, H)).toEqual({ start: 555, duration: 105 }); // 21.7 minutes -> 9:21.7 -> 9:15
    expect(draggedTopEdge(plan, 0, H)).toEqual(plan);
    for (const dy of [-70, -13, 4, 22, 300]) {
      const edge = draggedTopEdge(plan, dy, H);
      expect(edge.start + edge.duration).toBe(660);
    }
  });

  it("follows the zoom: at 64px an hour, 16px are 15 minutes", () => {
    expect(draggedTopEdge(plan, 16, 64)).toEqual({ start: 555, duration: 105 });
  });

  it("snaps the start to the grid, but keeps an off-quarter start for a movement under half a step", () => {
    const odd = { start: 550, duration: 60 };
    expect(draggedTopEdge(odd, 4, H)).toEqual(odd); // 6.7 minutes
    expect(draggedTopEdge(odd, -4, H)).toEqual(odd);
    expect(draggedTopEdge(odd, 5, H)).toEqual({ start: 555, duration: 55 }); // 8.3 minutes: snaps
    expect(draggedTopEdge(odd, -5, H)).toEqual({ start: 540, duration: 70 });
  });

  it("stops 15 minutes before the end", () => {
    expect(draggedTopEdge(plan, 500, H)).toEqual({ start: 645, duration: 15 });
    expect(draggedTopEdge({ start: 540, duration: 30 }, 200, H)).toEqual({ start: 555, duration: 15 });
  });

  it("stops on the quarter hour when the end is off the grid", () => {
    expect(draggedTopEdge({ start: 540, duration: 70 }, 500, H)).toEqual({ start: 585, duration: 25 }); // end 10:10
  });

  it("does not grow an item that is already shorter than the minimum by moving its start down", () => {
    const short = { start: 540, duration: 10 };
    expect(draggedTopEdge(short, 20, H)).toEqual(short);
    expect(draggedTopEdge(short, -9, H)).toEqual({ start: 525, duration: 25 });
  });

  it("never takes the start across midnight", () => {
    expect(draggedTopEdge({ start: 30, duration: 60 }, -200, H)).toEqual({ start: 0, duration: 90 });
    expect(draggedTopEdge({ start: 0, duration: 60 }, -50, H)).toEqual({ start: 0, duration: 60 });
  });

  it("keeps an early-morning start (filed under the evening before) from 24:00 on", () => {
    expect(draggedTopEdge({ start: 1470, duration: 60 }, -300, H)).toEqual({ start: 1440, duration: 90 });
    expect(draggedTopEdge({ start: 1470, duration: 60 }, 18, H)).toEqual({ start: 1500, duration: 30 });
  });

  it("never makes the item longer than a day", () => {
    expect(draggedTopEdge({ start: 600, duration: 1020 }, -2000, H)).toEqual({ start: 180, duration: 1440 });
    expect(draggedTopEdge({ start: 600, duration: 1000 }, -2000, H)).toEqual({ start: 165, duration: 1435 }); // end 26:40: the quarter after
  });

  describe("inside the drawn hours", () => {
    const win = { start: 360, end: 1320 }; // 6:00 to 22:00

    it("stops at the first drawn minute", () => {
      expect(draggedTopEdge(plan, -2000, H, win)).toEqual({ start: 360, duration: 300 });
    });

    it("does not change a drag that stays inside", () => {
      expect(draggedTopEdge(plan, -18, H, win)).toEqual({ start: 510, duration: 150 });
      expect(draggedTopEdge(plan, -18, H, DEFAULT_WINDOW)).toEqual({ start: 510, duration: 150 });
    });

    it("lets a start that is already above them stay, or move towards them", () => {
      expect(draggedTopEdge({ start: 300, duration: 120 }, -100, H, win)).toEqual({ start: 300, duration: 120 });
      expect(draggedTopEdge({ start: 300, duration: 120 }, 18, H, win)).toEqual({ start: 330, duration: 90 });
    });

    it("stops a start at the last drawn quarter hour, though the end is later", () => {
      expect(draggedTopEdge({ start: 1200, duration: 300 }, 2000, H, win)).toEqual({ start: 1305, duration: 195 });
    });
  });
});

describe("dragOutcome", () => {
  const plan = { start: 540, duration: 120 };

  it("moves: a new start, the same length, and the days the pointer crossed", () => {
    expect(dragOutcome("move", plan, 9, H, 2)).toEqual({ start: 555, duration: 120, dateShift: 2, changed: true });
  });

  it("is unchanged when the pointer came back to the original place", () => {
    expect(dragOutcome("move", plan, 2, H, 0).changed).toBe(false);
    expect(dragOutcome("move", plan, 0, H, 0).changed).toBe(false);
  });

  it("is a change when only the day differs", () => {
    expect(dragOutcome("move", plan, 0, H, -1)).toEqual({ start: 540, duration: 120, dateShift: -1, changed: true });
  });

  it("resizes: the same start and day, a new length", () => {
    expect(dragOutcome("resize", plan, 18, H, 3)).toEqual({ start: 540, duration: 150, dateShift: 0, changed: true });
    expect(dragOutcome("resize", plan, 2, H, 0).changed).toBe(false);
  });

  it("resizes from the top: a new start and length, the end and day as they were", () => {
    expect(dragOutcome("resize-start", plan, -18, H, 3)).toEqual({ start: 510, duration: 150, dateShift: 0, changed: true });
    expect(dragOutcome("resize-start", plan, 2, H, 0).changed).toBe(false);
    expect(dragOutcome("resize-start", { start: 540, duration: 15 }, 100, H, 0).changed).toBe(false);
  });

  it("is unchanged when a resize stopped at the minimum of an item already at it", () => {
    expect(dragOutcome("resize", { start: 540, duration: 15 }, -100, H, 0).changed).toBe(false);
  });
});

describe("columnIndexAt", () => {
  const columns = [
    { left: 0, right: 100 },
    { left: 100, right: 200 },
    { left: 200, right: 300 },
  ];

  it("finds the column under the pointer", () => {
    expect(columnIndexAt(columns, 50, 0)).toBe(0);
    expect(columnIndexAt(columns, 100, 0)).toBe(1);
    expect(columnIndexAt(columns, 299, 0)).toBe(2);
  });

  it("takes the nearest column for a pointer beyond the first or last", () => {
    expect(columnIndexAt(columns, -50, 1)).toBe(0);
    expect(columnIndexAt(columns, 900, 1)).toBe(2);
  });

  it("stays in the column it started in when there is no layout to read", () => {
    expect(columnIndexAt([], 10, 0)).toBe(0);
    expect(columnIndexAt([{ left: 0, right: 0 }, { left: 0, right: 0 }], 10, 1)).toBe(1);
  });
});

describe("draggedSlot: the range a drag on an empty slot selects", () => {
  const range = (anchor: number, dy: number, win = DEFAULT_WINDOW) => draggedSlot(anchor, dy, H, win);

  it("is the quarter hour at the press when the pointer has not moved: never shorter than 15 minutes", () => {
    expect(range(15 * 60 + 7, 0)).toEqual({ start: 900, end: 915 });
    expect(range(15 * 60, 0)).toEqual({ start: 900, end: 915 });
    expect(range(15 * 60 + 10, 0)).toEqual({ start: 915, end: 930 }); // the nearest quarter, as a drag of an item snaps (D101)
  });

  it("runs from the press's quarter to the pointer's, both rounded to the nearest", () => {
    // 3:07pm pressed, 75 minutes lower is 4:22pm.
    expect(range(15 * 60 + 7, (75 / 60) * H)).toEqual({ start: 900, end: 975 });
    expect(range(15 * 60, 2 * H)).toEqual({ start: 900, end: 1020 }); // an exact two hours
    expect(range(15 * 60 + 7, 5)).toEqual({ start: 900, end: 915 }); // 5px is 8 minutes
  });

  it("works upward: the start is the lower of the two, and the minimum grows the other way", () => {
    expect(range(15 * 60 + 7, -(75 / 60) * H)).toEqual({ start: 825, end: 900 });
    expect(range(15 * 60 + 7, -5)).toEqual({ start: 885, end: 900 });
    expect(range(15 * 60, -H)).toEqual({ start: 840, end: 900 });
  });

  it("stays inside the drawn hours at both ends, and keeps 15 minutes at the edge", () => {
    expect(range(30, -100 * H)).toEqual({ start: 0, end: 30 });
    expect(range(1450, 100 * H)).toEqual({ start: 1455, end: 1500 });
    expect(range(400, -100 * H, DESIGN_WINDOW)).toEqual({ start: 360, end: 405 });
    expect(range(1490, 100 * H, DESIGN_WINDOW)).toEqual({ start: 1485, end: 1500 });
    expect(range(1499, 0)).toEqual({ start: 1485, end: 1500 });
    expect(range(361, 0, DESIGN_WINDOW)).toEqual({ start: 360, end: 375 });
  });

  it("is never longer than a day, from the end the pointer is not at", () => {
    expect(range(0, 100 * H)).toEqual({ start: 0, end: 1440 });
    expect(range(1499, -100 * H)).toEqual({ start: 60, end: 1500 });
  });

  it("follows the zoom: the same distance in pixels is fewer minutes at a taller hour", () => {
    expect(draggedSlot(540, 64, 64, DEFAULT_WINDOW)).toEqual({ start: 540, end: 600 }); // an hour of pixels
    expect(draggedSlot(540, 28, 28, DEFAULT_WINDOW)).toEqual({ start: 540, end: 600 });
    expect(draggedSlot(540, 36, 36, DEFAULT_WINDOW)).toEqual({ start: 540, end: 600 });
  });

  it("gives whole quarters, at least 15 minutes and at most a day, inside the window, for any press and distance", () => {
    for (let anchor = 0; anchor <= 1500; anchor += 7) {
      for (const dy of [-4000, -400, -37, -5, 0, 3, 11, 90, 800, 4000]) {
        const { start, end } = range(anchor, dy);
        const ok = start % 15 === 0 && end % 15 === 0 && end - start >= 15 && end - start <= 1440 && start >= 0 && end <= 1500;
        expect({ anchor, dy, ok }).toEqual({ anchor, dy, ok: true });
      }
    }
  });
});
