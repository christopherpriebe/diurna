import { describe, expect, it } from "vitest";
import { durationUntil, formatDuration, fromTimeInput, toTimeInput } from "./timeInput";

describe("toTimeInput", () => {
  it("pads hours and minutes", () => {
    expect(toTimeInput(0)).toBe("00:00");
    expect(toTimeInput(9 * 60 + 5)).toBe("09:05");
    expect(toTimeInput(23 * 60 + 59)).toBe("23:59");
  });

  it("wraps minutes outside one day", () => {
    expect(toTimeInput(1500)).toBe("01:00");
    expect(toTimeInput(1440)).toBe("00:00");
    expect(toTimeInput(-30)).toBe("23:30");
  });
});

describe("fromTimeInput", () => {
  it("reads HH:MM, with or without seconds", () => {
    expect(fromTimeInput("09:05")).toBe(545);
    expect(fromTimeInput("9:05")).toBe(545);
    expect(fromTimeInput("23:59:30")).toBe(1439);
    expect(fromTimeInput("00:00")).toBe(0);
  });

  it("rejects empty and malformed values", () => {
    expect(fromTimeInput("")).toBeNull();
    expect(fromTimeInput("24:00")).toBeNull();
    expect(fromTimeInput("10:60")).toBeNull();
    expect(fromTimeInput("noon")).toBeNull();
  });

  it("round-trips with toTimeInput", () => {
    for (const m of [0, 1, 599, 600, 1439]) expect(fromTimeInput(toTimeInput(m))).toBe(m);
  });
});

describe("durationUntil", () => {
  it("is the plain difference for a later end", () => {
    expect(durationUntil(540, 600)).toBe(60);
  });

  it("wraps an end at or before the start into the next day", () => {
    expect(durationUntil(22 * 60, 60)).toBe(180);
    expect(durationUntil(540, 540)).toBe(1440);
    expect(durationUntil(540, 539)).toBe(1439);
  });
});

describe("formatDuration", () => {
  it("writes hours and minutes compactly", () => {
    expect(formatDuration(45)).toBe("45m");
    expect(formatDuration(120)).toBe("2h");
    expect(formatDuration(90)).toBe("1h 30m");
    expect(formatDuration(0)).toBe("0m");
    expect(formatDuration(-5)).toBe("0m");
  });
});
