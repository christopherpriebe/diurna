import { describe, expect, it } from "vitest";
import { MON, TUE, occ } from "../../test/layoutFixtures";
import { layoutWeek } from "./column";
import {
  EDGE_MAX_STEP_PX,
  EDGE_ZONE_PX,
  anchorMinute,
  anchoredScrollTop,
  edgeScrollDelta,
  initialScrollTop,
  locateOccurrence,
  revealOccurrenceScrollTop,
  revealScrollTop,
  scrollToMinuteTop,
  splitOccurrenceKey,
} from "./scroll";
import { minuteToY } from "./window";

describe("initialScrollTop", () => {
  it("opens on 6:00 when now is not in view", () => {
    expect(initialScrollTop(null)).toBe(216);
  });

  it("opens on now with two and a half hours above it", () => {
    expect(initialScrollTop(14 * 60 + 20)).toBe((14 * 60 + 20) * 0.6 - 90); // y = 516, minus 90
  });

  it("never goes above the top, for a now just after midnight", () => {
    expect(initialScrollTop(30)).toBe(0);
  });
});

describe("revealScrollTop", () => {
  const view = { scrollTop: 300, height: 400 }; // shows 300..700

  it("leaves a span that is in view alone, even when it is closer to the edge than the margin", () => {
    expect(revealScrollTop({ top: 400, bottom: 500 }, view)).toBeNull();
    expect(revealScrollTop({ top: 305, bottom: 340 }, view)).toBeNull();
    expect(revealScrollTop({ top: 650, bottom: 700 }, view)).toBeNull();
  });

  it("applies the margin only when it scrolls", () => {
    expect(revealScrollTop({ top: 290, bottom: 340 }, view, 20)).toBe(270); // cut at the top
    expect(revealScrollTop({ top: 660, bottom: 710 }, view, 20)).toBe(330); // cut at the bottom: 710 + 20 - 400
  });

  it("scrolls up to a span above the view, keeping a margin", () => {
    expect(revealScrollTop({ top: 100, bottom: 160 }, view, 20)).toBe(80);
  });

  it("scrolls down to a span below the view, keeping a margin", () => {
    expect(revealScrollTop({ top: 800, bottom: 860 }, view, 20)).toBe(480); // bottom 860 + 20 - 400
  });

  it("never scrolls above the top of the grid", () => {
    expect(revealScrollTop({ top: 5, bottom: 40 }, view, 20)).toBe(0);
  });

  it("aligns a span taller than the view on its top", () => {
    expect(revealScrollTop({ top: 900, bottom: 1500 }, view, 20)).toBe(880);
  });

  it("does nothing without a viewport height (no layout)", () => {
    expect(revealScrollTop({ top: 800, bottom: 860 }, { scrollTop: 0, height: 0 })).toBeNull();
  });
});

describe("scrollToMinuteTop", () => {
  it("puts the minute 80px below the top, and not above the top of the grid", () => {
    expect(scrollToMinuteTop(600, { scrollTop: 0, height: 0 })).toBe(280); // 10:00 is 360px down
    expect(scrollToMinuteTop(60, { scrollTop: 0, height: 0 })).toBe(0);
  });

  it("stays put for a minute that is well in view, and moves for one that is not", () => {
    const view = { scrollTop: 200, height: 600 };
    expect(scrollToMinuteTop(600, view)).toBeNull();
    expect(scrollToMinuteTop(60, view)).toBe(0);
    expect(scrollToMinuteTop(1300, view)).toBe(1300 * 0.6 - 80);
  });
});

describe("edgeScrollDelta", () => {
  const top = 100;
  const bottom = 700;

  it("is 0 in the middle of the container", () => {
    expect(edgeScrollDelta(400, top, bottom)).toBe(0);
    expect(edgeScrollDelta(top + EDGE_ZONE_PX, top, bottom)).toBe(0);
  });

  it("scrolls up near the top edge and down near the bottom edge, faster the closer", () => {
    expect(edgeScrollDelta(top + 20, top, bottom)).toBeLessThan(0);
    expect(edgeScrollDelta(bottom - 20, top, bottom)).toBeGreaterThan(0);
    expect(Math.abs(edgeScrollDelta(top + 5, top, bottom))).toBeGreaterThan(Math.abs(edgeScrollDelta(top + 30, top, bottom)));
  });

  it("tops out at the maximum step at the edge and beyond it", () => {
    expect(edgeScrollDelta(top, top, bottom)).toBe(-EDGE_MAX_STEP_PX);
    expect(edgeScrollDelta(top - 500, top, bottom)).toBe(-EDGE_MAX_STEP_PX);
    expect(edgeScrollDelta(bottom + 50, top, bottom)).toBe(EDGE_MAX_STEP_PX);
  });

  it("does not scroll a container too short to have a middle", () => {
    expect(edgeScrollDelta(110, 100, 150)).toBe(0);
  });
});

describe("locateOccurrence", () => {
  const week = layoutWeek([MON, TUE], [occ("a", MON, [600, 660]), occ("x", TUE, [30, 90])]);

  it("finds the box of an occurrence", () => {
    expect(locateOccurrence(week, "a", MON)).toEqual({ own: { top: 360, bottom: 396 }, all: [{ top: 360, bottom: 396 }] });
  });

  it("returns every copy, with the one in the column of the occurrence's own date as `own`", () => {
    // The first hour of Tuesday is drawn at the bottom of Monday's column as well.
    expect(locateOccurrence(week, "x", TUE)).toEqual({
      own: { top: 18, bottom: 54 },
      all: [
        { top: 882, bottom: 900 },
        { top: 18, bottom: 54 },
      ],
    });
  });

  it("is null for an occurrence no column draws", () => {
    expect(locateOccurrence(week, "a", TUE)).toBeNull();
  });
});

describe("splitOccurrenceKey", () => {
  it("splits at the date", () => {
    expect(splitOccurrenceKey("a@2026-10-12")).toEqual({ itemId: "a", date: "2026-10-12" });
    expect(splitOccurrenceKey("nope")).toBeNull();
  });
});

describe("revealOccurrenceScrollTop", () => {
  const view = { scrollTop: 600, height: 600 }; // shows 600..1200
  const copies = { own: { top: 18, bottom: 36 }, all: [{ top: 882, bottom: 900 }, { top: 18, bottom: 36 }] };

  it("does nothing when any copy is in view", () => {
    expect(revealOccurrenceScrollTop(copies, view)).toBeNull();
  });

  it("reveals the copy of its own date when none is in view", () => {
    expect(revealOccurrenceScrollTop(copies, { scrollTop: 100, height: 600 })).toBe(0);
  });

  it("counts a copy that is only partly in view as not in view", () => {
    expect(revealOccurrenceScrollTop({ own: { top: 590, bottom: 620 }, all: [{ top: 590, bottom: 620 }] }, view)).toBe(566);
  });
});

describe("zoom_anchoring", () => {
  const from = { start: 0, end: 1500, hourPx: 36 };
  const to = { start: 0, end: 1500, hourPx: 72 };

  it("anchors on the first candidate that is in view, else on the minute at the top of the viewport", () => {
    const view = { scrollTop: 360, height: 400 }; // 10:00 to 21:07 at 36px
    expect(anchorMinute(view, from, [null, 12 * 60, 15 * 60])).toBe(12 * 60);
    expect(anchorMinute(view, from, [5 * 60, 23 * 60])).toBe(10 * 60);
    expect(anchorMinute(view, from, [])).toBe(10 * 60);
  });

  it("anchors on the top minute when there is no viewport height (nothing is laid out)", () => {
    expect(anchorMinute({ scrollTop: 72, height: 0 }, from, [60])).toBe(120);
  });

  it("keeps the anchor at the same distance from the top of the viewport", () => {
    const view = { scrollTop: 360, height: 400 };
    // 12:00 sits 72px below the top at 36px per hour; at 72px per hour it must still be 72px below the top.
    const top = anchoredScrollTop(12 * 60, view, from, to);
    expect(minuteToY(12 * 60, to) - top).toBe(72);
  });

  it("keeps the hour at the top when zooming out too, and never goes negative", () => {
    // 15:00 is at 1080px and 80px below the top at 72px per hour; at 36px per hour it is at 540px, so the top moves to 460px.
    expect(anchoredScrollTop(15 * 60, { scrollTop: 1000, height: 400 }, to, from)).toBe(460);
    expect(anchoredScrollTop(0, { scrollTop: 0, height: 400 }, from, to)).toBe(0);
    expect(anchoredScrollTop(2 * 60, { scrollTop: 0, height: 400 }, from, { ...to, start: 5 * 60 })).toBe(0);
  });

  it("follows a change of the first drawn hour", () => {
    const view = { scrollTop: 360, height: 400 };
    const later = { ...from, start: 7 * 60 };
    const top = anchoredScrollTop(12 * 60, view, from, later);
    expect(minuteToY(12 * 60, later) - top).toBe(minuteToY(12 * 60, from) - 360);
  });
});
