import { describe, expect, it } from "vitest";
import { parseSplitThreshold, tooLong } from "./splitThreshold";

describe("tooLong", () => {
  it("is true only above the threshold, and never when it is off", () => {
    expect(tooLong(91, 90)).toBe(true);
    expect(tooLong(90, 90)).toBe(false);
    expect(tooLong(10, 90)).toBe(false);
    expect(tooLong(1440, null)).toBe(false);
  });
});

describe("parseSplitThreshold", () => {
  it("reads minutes, hours and h:mm", () => {
    expect(parseSplitThreshold("90")).toEqual({ minutes: 90 });
    expect(parseSplitThreshold("45m")).toEqual({ minutes: 45 });
    expect(parseSplitThreshold("1h 30m")).toEqual({ minutes: 90 });
    expect(parseSplitThreshold("2h")).toEqual({ minutes: 120 });
    expect(parseSplitThreshold("1:30")).toEqual({ minutes: 90 });
    expect(parseSplitThreshold("8h")).toEqual({ minutes: 480 });
    expect(parseSplitThreshold("15")).toEqual({ minutes: 15 });
  });

  it("explains what it cannot read and what is out of range", () => {
    expect(parseSplitThreshold("soon")).toHaveProperty("error");
    expect(parseSplitThreshold("")).toHaveProperty("error");
    expect(parseSplitThreshold("1h 30m 10s")).toHaveProperty("error");
    expect(parseSplitThreshold("14")).toEqual({ error: "The threshold must be between 15m and 8h." });
    expect(parseSplitThreshold("481")).toEqual({ error: "The threshold must be between 15m and 8h." });
  });
});
