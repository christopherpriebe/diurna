import { describe, expect, it } from "vitest";
import { clipSpan } from "./clip";
import { DEFAULT_WINDOW, DESIGN_WINDOW, MIN_BOX_PX } from "./window";

/** The clipping tests run on the design window (6:00 to 1:00), whose top edge cuts spans; the app's window starts at midnight. */
const W = DESIGN_WINDOW;

describe("clipSpan", () => {
  it("places a span inside the window without cut flags", () => {
    expect(clipSpan({ start: 540, end: 660 }, W)).toEqual({
      start: 540,
      end: 660,
      top: 108,
      height: 72,
      cutTop: false,
      cutBottom: false,
    });
  });

  it("clips at the top and flags it", () => {
    const box = clipSpan({ start: 300, end: 420 }, W);
    expect(box).toMatchObject({ start: 360, end: 420, top: 0, height: 36, cutTop: true, cutBottom: false });
  });

  it("clips at the bottom and flags it", () => {
    const box = clipSpan({ start: 1440, end: 1560 }, W);
    expect(box).toMatchObject({ start: 1440, end: 1500, top: 648, height: 36, cutTop: false, cutBottom: true });
  });

  it("flags both ends of a span that covers the window", () => {
    expect(clipSpan({ start: 0, end: 2000 }, W)).toMatchObject({ top: 0, height: 684, cutTop: true, cutBottom: true });
  });

  it("drops spans outside the window, empty or inverted", () => {
    expect(clipSpan({ start: 0, end: 360 }, W)).toBeNull(); // ends exactly at the window start
    expect(clipSpan({ start: 1500, end: 1560 }, W)).toBeNull();
    expect(clipSpan({ start: 100, end: 200 }, W)).toBeNull();
    expect(clipSpan({ start: 600, end: 500 }, W)).toBeNull();
  });

  it("keeps the exact height unless a minimum is asked for", () => {
    expect(clipSpan({ start: 600, end: 605 }, W)?.height).toBeCloseTo(3);
    expect(clipSpan({ start: 600, end: 605 }, W, MIN_BOX_PX)?.height).toBe(14);
    expect(clipSpan({ start: 540, end: 660 }, W, MIN_BOX_PX)?.height).toBe(72);
  });

  it("gives a zero-length span the minimum height, or none", () => {
    expect(clipSpan({ start: 600, end: 600 }, W)).toMatchObject({ height: 0, cutTop: false });
    expect(clipSpan({ start: 600, end: 600 }, W, MIN_BOX_PX)?.height).toBe(14);
    expect(clipSpan({ start: 100, end: 100 }, W)).toBeNull();
  });

  it("clips nothing before 1:00 the next day on the app's window, which starts at midnight", () => {
    expect(clipSpan({ start: 0, end: 360 })).toMatchObject({ start: 0, top: 0, height: 216, cutTop: false });
    expect(clipSpan({ start: -60, end: 60 }, DEFAULT_WINDOW)).toMatchObject({ start: 0, top: 0, height: 36, cutTop: true });
  });
});
