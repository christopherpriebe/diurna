import { describe, expect, it } from "vitest";
import { fileNight, fileNightOf, isEarlyMorning, laterNightLabel, logsToPreviousNight, nightStart, previousNightSpan } from "./nights";

describe("isEarlyMorning", () => {
  it("is the time before noon, as D26's bedtime rule", () => {
    expect(isEarlyMorning(0)).toBe(true);
    expect(isEarlyMorning(719)).toBe(true);
    expect(isEarlyMorning(720)).toBe(false);
    expect(isEarlyMorning(1380)).toBe(false);
  });

  it("is false for a time already past midnight of the frame", () => {
    expect(isEarlyMorning(1560)).toBe(false);
    expect(isEarlyMorning(-60)).toBe(false);
  });
});

describe("fileNight", () => {
  it("files a night that starts in the early morning under the previous date, past 1440", () => {
    expect(fileNight("2026-10-13", 120)).toEqual({ date: "2026-10-12", start: 1560 });
    expect(fileNight("2026-10-01", 0)).toEqual({ date: "2026-09-30", start: 1440 });
  });

  it("leaves an evening start, and a start that is already past midnight, alone", () => {
    expect(fileNight("2026-10-13", 1380)).toEqual({ date: "2026-10-13", start: 1380 });
    expect(fileNight("2026-10-12", 1560)).toEqual({ date: "2026-10-12", start: 1560 });
    expect(fileNight("2026-10-13", 720)).toEqual({ date: "2026-10-13", start: 720 });
  });
});

describe("logsToPreviousNight", () => {
  const tonight = { date: "2026-10-13", plannedStart: 1380 };

  it("is true for an early-morning start typed on tonight's night", () => {
    expect(logsToPreviousNight(tonight, 120, "2026-10-13")).toBe(true);
    expect(logsToPreviousNight({ ...tonight, plannedStart: 1470 }, 120, "2026-10-13")).toBe(true);
  });

  it("is false for an evening start, or a night that is not tonight's", () => {
    expect(logsToPreviousNight(tonight, 1400, "2026-10-13")).toBe(false);
    expect(logsToPreviousNight(tonight, 120, "2026-10-14")).toBe(false);
    expect(logsToPreviousNight(tonight, 120, "2026-10-12")).toBe(false);
  });

  it("is false for a night that was planned in the morning itself", () => {
    expect(logsToPreviousNight({ date: "2026-10-13", plannedStart: 120 }, 150, "2026-10-13")).toBe(false);
  });
});

describe("previousNightSpan", () => {
  it("puts the typed start on the morning after the previous night's date, whatever the plan", () => {
    // 11:30 typed for a night planned at 22:00: nearest-frame snapping would have said the same day.
    expect(previousNightSpan(690, 750)).toEqual({ start: 2130, end: 2190 });
    expect(previousNightSpan(120, 570)).toEqual({ start: 1560, end: 2010 });
  });

  it("ends after the start, wrapping to the next day", () => {
    expect(previousNightSpan(660, 60)).toEqual({ start: 2100, end: 2940 });
  });
});

describe("laterNightLabel", () => {
  it("says what the start would be: the time on the day after the night's date", () => {
    expect(laterNightLabel("2026-10-13", 1560, "logged")).toBe("Last night is logged; this would be 2am Wed");
    expect(laterNightLabel("2026-10-13", 690, "logged")).toBe("Last night is logged; this would be 11:30am Tue");
  });

  it("says that last night is being timed when its timer is why it is closed", () => {
    expect(laterNightLabel("2026-10-13", 1560, "timed")).toBe("Last night is being timed; this would be 2am Wed");
  });
});

describe("fileNightOf", () => {
  it("files a one-off, a daily and a weekly night", () => {
    for (const recur of [null, undefined, "daily", "weekly"] as const) {
      expect(fileNightOf("2026-10-13", 120, recur)).toEqual({ date: "2026-10-12", start: 1560 });
    }
  });

  it("keeps a weekdays night where it is: a day back would move Mon to Fri to Tue to Sat", () => {
    expect(fileNightOf("2026-10-13", 120, "weekdays")).toEqual({ date: "2026-10-13", start: 120 });
  });
});

describe("nightStart", () => {
  it("reads a time before noon as after midnight for a night dated by its evening, and leaves any other time", () => {
    expect([0, 90, 719].map((t) => nightStart(t, 1380))).toEqual([1440, 1530, 2159]);
    expect([720, 1380, 1439].map((t) => nightStart(t, 1380))).toEqual([720, 1380, 1439]);
    // Stored past 1440 (12:30am as 1470) is in the evening frame too.
    expect(nightStart(45, 1470)).toBe(1485);
  });

  it("keeps a time in the morning frame for a night stored there", () => {
    // A Weekdays night at 0:30, or a night stored 0..480: 0:30 to 0:45 stays 45.
    expect([0, 45, 719].map((t) => nightStart(t, 30))).toEqual([0, 45, 719]);
    expect(nightStart(45, 0)).toBe(45);
    expect(nightStart(1380, 30)).toBe(1380);
  });
});
