import { describe, expect, it } from "vitest";
import { MIN_DURATION, STEP, movedMessage, nudgedStart, resizedDuration, resizedMessage, resizedToMessage } from "./nudge";

describe("nudgedStart", () => {
  it("moves by the step either way", () => {
    expect(nudgedStart(540, 60, STEP)).toBe(555);
    expect(nudgedStart(540, 60, -STEP)).toBe(525);
  });

  it("stops at midnight, the start of the day and the last minute of it", () => {
    expect(nudgedStart(5, 60, -STEP)).toBe(0);
    expect(nudgedStart(0, 60, -STEP)).toBe(0);
    expect(nudgedStart(1430, 30, STEP)).toBe(1439);
    expect(nudgedStart(1439, 30, STEP)).toBe(1439);
  });

  it("keeps an early-morning start (filed under the evening before) on its side of midnight", () => {
    expect(nudgedStart(1470, 60, STEP)).toBe(1485);
    expect(nudgedStart(1445, 60, -STEP)).toBe(1440);
    expect(nudgedStart(1440, 60, -STEP)).toBe(1440);
    expect(nudgedStart(2870, 5, STEP)).toBe(2875);
  });

  it("never lets the end pass the end of the next day", () => {
    expect(nudgedStart(1430, 1440, STEP)).toBe(1439);
    expect(nudgedStart(2000, 880, STEP)).toBe(2000);
  });
});

describe("resizedDuration", () => {
  it("changes by the step", () => {
    expect(resizedDuration(540, 60, STEP)).toBe(75);
    expect(resizedDuration(540, 60, -STEP)).toBe(45);
  });

  it("keeps the minimum", () => {
    expect(MIN_DURATION).toBe(15);
    expect(resizedDuration(540, 20, -STEP)).toBe(15);
    expect(resizedDuration(540, 15, -STEP)).toBe(15);
    expect(resizedDuration(540, 10, -STEP)).toBe(10);
  });

  it("stops at a day long and at the end of the next day", () => {
    expect(resizedDuration(0, 1440, STEP)).toBe(1440);
    expect(resizedDuration(1430, 1000, STEP)).toBe(1015);
    expect(resizedDuration(2870, 10, STEP)).toBe(10);
    expect(resizedDuration(2860, 10, STEP)).toBe(20);
  });
});

describe("messages", () => {
  it("says the new time of a move, with the weekday when the day changed", () => {
    expect(movedMessage("Deep work", 555)).toBe("Moved Deep work to 9:15am");
    expect(movedMessage("Deep work", 555, "2026-10-15")).toBe("Moved Deep work to Thu 9:15am");
  });

  it("names the date of a far move (a week or more), with its weekday and no year", () => {
    expect(movedMessage("Gym", 960, "2026-10-22", true)).toBe("Moved Gym to Thu, Oct 22 4pm");
    expect(movedMessage("Gym", 960, "2026-10-22", false)).toBe("Moved Gym to Thu 4pm");
    expect(movedMessage("Gym", 960, undefined, true)).toBe("Moved Gym to 4pm");
  });

  it("says the new length of a resize", () => {
    expect(resizedMessage("Deep work", 135)).toBe("Resized Deep work to 2h 15m");
  });

  it("says the new times of a resize from the top, whose start moved", () => {
    expect(resizedToMessage("Deep work", 555, 660)).toBe("Resized Deep work to 9:15–11am");
    expect(resizedToMessage("Late", 1410, 1500)).toBe("Resized Late to 11:30pm–1am");
    expect(resizedToMessage("Late", 1410, 1500, "2026-10-13")).toBe("Resized Late to 11:30pm–1am (Wed)");
  });
});
