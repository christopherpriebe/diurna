import { describe, expect, it } from "vitest";
import type { FieldDef, FieldKind } from "./api";
import { durationSpecOf, fieldControl, isMultiline } from "./fieldKinds";
import { fieldDiff, formatDurationText, formatMinSec, formatSeconds, formatValue, inputText, parseDuration, parseDurationFor, parseFieldInput, valueProblem } from "./fieldInput";

const km: FieldDef["kind"] = { number: { unit: "km", min: 0, max: 100 } };
const def = (key: string, kind: FieldDef["kind"], phase: FieldDef["phase"], label = key): FieldDef => ({ key, label, kind, phase });

describe("fieldDiff and formatting", () => {
  it("writes numbers as a percentage of the plan with a real minus sign", () => {
    expect(fieldDiff(km, { number: 6 }, { number: 5.5 })).toBe("−8%");
    expect(fieldDiff(km, { number: 6 }, { number: 6 })).toBe("0%");
    expect(fieldDiff({ number: { unit: null, min: null, max: null } }, { number: 2 }, { number: 5 })).toBe("+150%");
  });

  it("writes the difference to a plan of zero in the field's own terms", () => {
    expect(fieldDiff(km, { number: 0 }, { number: 2.5 })).toBe("+2.5 km");
    expect(fieldDiff(km, { number: 0 }, { number: 0 })).toBe("0 km");
  });

  it("writes durations in hours, minutes and seconds", () => {
    expect(fieldDiff({ duration: { unit: null, min: null, max: null } }, { duration: 340 }, { duration: 332 })).toBe("−8s");
    expect(fieldDiff({ duration: { unit: null, min: null, max: null } }, { duration: 3000 }, { duration: 3725 })).toBe("+12m 5s");
    expect(fieldDiff({ duration: { unit: null, min: null, max: null } }, { duration: 60 }, { duration: 60 })).toBe("0s");
  });

  it("has no difference without both values or for other kinds", () => {
    expect(fieldDiff(km, { number: 6 }, null)).toBeNull();
    expect(fieldDiff({ text: { multiline: false } }, { text: "a" }, { text: "b" })).toBeNull();
  });

  it("writes seconds compactly", () => {
    expect(formatSeconds(5400)).toBe("1h 30m");
    expect(formatSeconds(0)).toBe("0s");
  });
});

describe("parseDuration", () => {
  it("reads minutes, m:ss, h:mm:ss and spelled-out parts", () => {
    expect(parseDuration("45")).toBe(2700);
    expect(parseDuration("7.5")).toBe(450);
    expect(parseDuration("5:40")).toBe(340);
    expect(parseDuration("1:05:00")).toBe(3900);
    expect(parseDuration("1h 20m")).toBe(4800);
    expect(parseDuration("5m 40s")).toBe(340);
  });

  it("refuses anything else", () => {
    for (const bad of ["", "abc", "5:75", "-3", "1h 2x"]) expect(parseDuration(bad), bad).toBeNull();
  });
});

describe("parseFieldInput", () => {
  const distance = def("distance", km, "both", "Distance");

  it("accepts numbers within the bounds", () => {
    expect(parseFieldInput(distance, " 6,5 ")).toEqual({ ok: true, value: { number: 6.5 } });
  });

  it("explains a number that is not a number or out of bounds", () => {
    expect(parseFieldInput(distance, "far")).toEqual({ ok: false, message: "Distance must be a number." });
    expect(parseFieldInput(distance, "-1")).toEqual({ ok: false, message: "Distance must be at least 0 km." });
    expect(parseFieldInput(distance, "101")).toEqual({ ok: false, message: "Distance must be at most 100 km." });
  });

  it("checks choices against the options", () => {
    const kind = def("kind", { choice: ["easy", "tempo"] }, "plan", "Type");
    expect(parseFieldInput(kind, "easy")).toEqual({ ok: true, value: { choice: "easy" } });
    expect(parseFieldInput(kind, "sprint")).toEqual({ ok: false, message: "Type must be one of easy, tempo." });
  });

  it("reads durations, days and text, and treats blank input as nothing to write", () => {
    expect(parseFieldInput(def("pace", { duration: { unit: null, min: null, max: null } }, "both", "Pace"), "5:40")).toEqual({ ok: true, value: { duration: 340 } });
    expect(parseFieldInput(def("pace", { duration: { unit: null, min: null, max: null } }, "both", "Pace"), "fast")).toMatchObject({ ok: false });
    expect(parseFieldInput(def("d", "day", "plan", "Due"), "2026-10-13")).toEqual({ ok: true, value: { day: "2026-10-13" } });
    expect(parseFieldInput(def("d", "day", "plan", "Due"), "soon")).toMatchObject({ ok: false });
    expect(parseFieldInput(def("t", { text: { multiline: false } }, "plan"), " hi ")).toEqual({ ok: true, value: { text: "hi" } });
    expect(parseFieldInput(distance, "   ")).toEqual({ ok: "empty" });
  });
});

describe("limits like the SDK's field check", () => {
  it("refuses text over 4096 bytes and durations over a u32 of seconds", () => {
    const text = def("t", { text: { multiline: false } }, "plan", "Topic");
    expect(parseFieldInput(text, "é".repeat(2048)).ok).toBe(true);
    expect(parseFieldInput(text, "é".repeat(2049))).toMatchObject({ ok: false });
    const pace = def("p", { duration: { unit: null, min: null, max: null } }, "plan", "Pace");
    expect(parseFieldInput(pace, "4294967295s")).toEqual({ ok: true, value: { duration: 4294967295 } });
    expect(parseFieldInput(pace, "4294967296s")).toMatchObject({ ok: false, message: "Pace is too long." });
  });
});

describe("duration display", () => {
  it("writes a duration under an hour as m:ss and longer ones spelled out", () => {
    expect(formatMinSec(340)).toBe("5:40");
    expect(formatMinSec(45)).toBe("0:45");
    expect(formatMinSec(0)).toBe("0:00");
    expect(formatMinSec(605)).toBe("10:05");
    expect(formatMinSec(3599)).toBe("59:59");
    expect(formatMinSec(3900)).toBe("1h 5m");
  });

  it("starts an edit of a duration with the same text, which parses back to the stored value", () => {
    for (const seconds of [340, 45, 3900, 7325]) {
      expect(parseDuration(inputText({ duration: seconds }))).toBe(seconds);
    }
    expect(inputText({ duration: 340 })).toBe("5:40");
  });
});

const fieldOf = (kind: FieldKind, label = "K"): FieldDef => ({ key: "k", label, kind, phase: "both" });
const pace: FieldKind = { duration: { unit: "/km", min: 120, max: 1200, precision: "seconds" } };
const played: FieldKind = { duration: { unit: null, min: null, max: 36_000, precision: "minutes" } };

describe("durations in seconds precision", () => {
  it("writes `5:40` and shows the unit after it", () => {
    expect(formatDurationText(340, pace)).toBe("5:40 /km");
    expect(inputText({ duration: 340 }, pace)).toBe("5:40");
    expect(formatDurationText(3900, { duration: { unit: null, min: null, max: null, precision: "seconds" } })).toBe("1h 5m");
  });

  it("reads `5:40 /km` with or without its unit", () => {
    const spec = durationSpecOf(pace);
    if (!spec) throw new Error("no spec");
    expect(parseDurationFor("5:40 /km", spec)).toBe(340);
    expect(parseDurationFor("5:40/km", spec)).toBe(340);
    expect(parseDurationFor("5:40", spec)).toBe(340);
    expect(parseDurationFor("fast", spec)).toBeNull();
  });

  it("checks the bounds and says them the way the field writes durations", () => {
    expect(parseFieldInput(fieldOf(pace, "Pace"), "5:40 /km")).toEqual({ ok: true, value: { duration: 340 } });
    expect(parseFieldInput(fieldOf(pace, "Pace"), "1:30")).toEqual({ ok: false, message: "Pace must be at least 2:00 /km." });
    expect(parseFieldInput(fieldOf(pace, "Pace"), "25:00")).toEqual({ ok: false, message: "Pace must be at most 20:00 /km." });
  });
});

describe("durations in minutes precision", () => {
  it("writes `45m` and `1h 20m`", () => {
    expect(formatDurationText(2700, played)).toBe("45m");
    expect(formatDurationText(4800, played)).toBe("1h 20m");
    expect(formatDurationText(7200, played)).toBe("2h");
    expect(formatDurationText(0, played)).toBe("0m");
    expect(inputText({ duration: 4800 }, played)).toBe("1h 20m");
  });

  it("reads minutes, `45m`, `1h 20m` and h:mm, and refuses seconds", () => {
    expect(parseFieldInput(fieldOf(played, "Played"), "45m")).toEqual({ ok: true, value: { duration: 2700 } });
    expect(parseFieldInput(fieldOf(played, "Played"), "45")).toEqual({ ok: true, value: { duration: 2700 } });
    expect(parseFieldInput(fieldOf(played, "Played"), "1h 20m")).toEqual({ ok: true, value: { duration: 4800 } });
    expect(parseFieldInput(fieldOf(played, "Played"), "1:20")).toEqual({ ok: true, value: { duration: 4800 } });
    expect(parseFieldInput(fieldOf(played, "Played"), "90s")).toEqual({ ok: false, message: "Played takes whole minutes, like 45m or 1h 20m." });
    expect(parseFieldInput(fieldOf(played, "Played"), "11h")).toEqual({ ok: false, message: "Played must be at most 10h." });
  });

  it("round-trips what it writes", () => {
    const spec = durationSpecOf(played);
    if (!spec) throw new Error("no spec");
    for (const seconds of [0, 60, 2700, 4800, 7200, 9000]) {
      expect(parseDurationFor(inputText({ duration: seconds }, played), spec)).toBe(seconds);
    }
  });

  it("defaults a duration to seconds precision and is null for other kinds", () => {
    expect(durationSpecOf({ duration: { unit: null, min: null, max: null } })).toEqual({ unit: null, min: null, max: null, precision: "seconds" });
    expect(durationSpecOf("flag")).toBeNull();
  });
});

describe("time of day", () => {
  it("is a typed field with its own messages", () => {
    const bedtime = fieldOf("time", "Bedtime");
    expect(parseFieldInput(bedtime, "23:00")).toEqual({ ok: true, value: { time: 1380 } });
    expect(parseFieldInput(bedtime, "24:00")).toEqual({ ok: true, value: { time: 1440 } });
    expect(parseFieldInput(bedtime, "later")).toEqual({ ok: false, message: "Bedtime: use a time like 23:00." });
    expect(inputText({ time: 1380 })).toBe("23:00");
    expect(valueProblem(bedtime, { time: 1441 })).toBe("Bedtime must be a time of day, 0:00 to 24:00.");
  });
});

describe("number steps", () => {
  const half = fieldOf({ number: { unit: "h", min: 0, max: 12, step: 0.5 } }, "Target");

  it("accepts the values on the grid from the minimum and refuses the others", () => {
    expect(parseFieldInput(half, "7.5")).toEqual({ ok: true, value: { number: 7.5 } });
    expect(parseFieldInput(half, "7.25")).toEqual({ ok: false, message: "Target must be a multiple of 0.5 h." });
    const offset = fieldOf({ number: { unit: null, min: 1, max: 10, step: 3 } }, "N");
    expect(valueProblem(offset, { number: 4 })).toBeNull();
    expect(valueProblem(offset, { number: 5 })).toBe("N must be a multiple of 3 counted from 1.");
  });

  it("tolerates float noise within 1e-9", () => {
    const tenth = fieldOf({ number: { unit: null, min: 0, max: 1, step: 0.1 } }, "T");
    expect(valueProblem(tenth, { number: 0.30000000000000004 })).toBeNull();
  });
});

describe("text", () => {
  it("is multi-line when the manifest says so, and keeps its line breaks", () => {
    expect(isMultiline({ text: { multiline: true } })).toBe(true);
    expect(isMultiline({ text: { multiline: false } })).toBe(false);
    expect(isMultiline("flag")).toBe(false);
    const notes = fieldOf({ text: { multiline: true } }, "Notes");
    expect(fieldControl(notes.kind, true)).toBe("textarea");
    expect(parseFieldInput(notes, "a\nb\n")).toEqual({ ok: true, value: { text: "a\nb" } });
  });
});

describe("a reference", () => {
  it("is plain text until collections arrive, and cannot be empty", () => {
    const ref = fieldOf({ ref: "levels" }, "Level");
    expect(parseFieldInput(ref, "abc")).toEqual({ ok: true, value: { ref: "abc" } });
    expect(parseFieldInput(ref, "  ")).toEqual({ ok: "empty" });
    expect(inputText({ ref: "abc" })).toBe("abc");
  });
});

describe("formatValue", () => {
  it("writes any value for a read-only view, with the unit", () => {
    expect(formatValue({ number: { unit: "km", min: null, max: null } }, { number: 8.5 })).toBe("8.5 km");
    expect(formatValue(pace, { duration: 340 })).toBe("5:40 /km");
    expect(formatValue("time", { time: 1440 })).toBe("24:00");
    expect(formatValue("flag", { flag: true })).toBe("Yes");
    expect(formatValue("flag", { flag: false })).toBe("No");
    expect(formatValue("day", { day: "2026-10-13" })).toBe("2026-10-13");
    expect(formatValue("segments", { segments: [{ label: "Shower", minutes: 10 }, { label: "Walk", minutes: 5 }] })).toBe("Shower 10m, Walk 5m");
    expect(formatValue("segments", { segments: [] })).toBe("None");
    expect(formatValue({ text: { multiline: false } }, { text: "line one\nline two" })).toBe("line one\nline two");
    expect(formatValue({ rows: { columns: [], max_rows: null, unique: [] } }, { rows: [{}, {}] })).toBe("2 rows");
    expect(formatValue({ rows: { columns: [], max_rows: null, unique: [] } }, { rows: [{}] })).toBe("1 row");
  });

  it("writes a value whatever the declared kind is (a legacy value)", () => {
    expect(formatValue("time", { text: "22:00 Sunday" })).toBe("22:00 Sunday");
    expect(formatValue({ choice: ["a"] }, { duration: 79_200 })).toBe("22h");
    expect(formatValue("flag", { number: 3 })).toBe("3");
  });
});
