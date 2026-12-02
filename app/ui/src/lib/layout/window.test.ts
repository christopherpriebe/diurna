import { describe, expect, it } from "vitest";
import { DEFAULT_WINDOW, DESIGN_WINDOW, HOME_MINUTE, gridHeight, minuteToY, yToMinute } from "./window";

const H = DEFAULT_WINDOW.hourPx; // 36

describe("geometry", () => {
  it("covers the whole day plus the first hour of the next: 25 hours, 900px", () => {
    expect(DEFAULT_WINDOW).toEqual({ start: 0, end: 1500, hourPx: 36 });
    expect(gridHeight()).toBe(900);
  });

  it("keeps the hour scale of the design, whose 6:00 to 1:00 part is 684px", () => {
    expect(DESIGN_WINDOW.hourPx).toBe(H);
    expect(gridHeight(DESIGN_WINDOW)).toBe(684);
    expect(HOME_MINUTE).toBe(360);
  });

  it("maps minutes to pixels at 36px per hour from midnight", () => {
    expect(minuteToY(0)).toBe(0);
    expect(minuteToY(360)).toBe(6 * H);
    expect(minuteToY(540)).toBe(9 * H);
    expect(minuteToY(1500)).toBe(900);
    // The design window starts at 6:00, so the same minute is 216px higher.
    expect(minuteToY(540, DESIGN_WINDOW)).toBe(3 * H);
  });

  it("maps pixels back to minutes, clamped to the window", () => {
    expect(yToMinute(minuteToY(823))).toBe(823);
    expect(yToMinute(3 * H, DESIGN_WINDOW)).toBe(540);
    expect(yToMinute(-20)).toBe(0);
    expect(yToMinute(5000)).toBe(1500);
  });

  it("clamps to the window's own start and end, not to midnight", () => {
    expect(yToMinute(-20, DESIGN_WINDOW)).toBe(DESIGN_WINDOW.start);
    expect(yToMinute(-20, DESIGN_WINDOW)).toBe(360);
    expect(yToMinute(5000, DESIGN_WINDOW)).toBe(DESIGN_WINDOW.end);
    expect(yToMinute(0, DESIGN_WINDOW)).toBe(360);
  });

  it("maps the edges of the default window to its first and last minute", () => {
    expect(yToMinute(0)).toBe(0);
    expect(yToMinute(gridHeight())).toBe(1500);
    expect(yToMinute(minuteToY(1440))).toBe(1440); // the next midnight is inside the window
  });
});
