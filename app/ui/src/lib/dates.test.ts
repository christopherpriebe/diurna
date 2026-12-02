import { describe, expect, it } from "vitest";
import {
  addDays,
  addMonths,
  dateOf,
  dayHeader,
  daysBetween,
  daysInMonth,
  formatDayShort,
  formatDayTitle,
  formatMonthTitle,
  formatMonthDay,
  formatWeekOf,
  formatWeekRange,
  monthStart,
  isToday,
  longDayLabel,
  minutesFromNow,
  parseDate,
  today,
  weekDays,
  weekStart,
  weekdayIndex,
  weekdayShort,
} from "./dates";

describe("parseDate", () => {
  it("splits a valid date", () => {
    expect(parseDate("2026-10-12")).toEqual({ year: 2026, month: 10, day: 12 });
  });

  it("rejects malformed and impossible dates", () => {
    expect(() => parseDate("2026-1-2")).toThrow(RangeError);
    expect(() => parseDate("2026-02-30")).toThrow(RangeError);
    expect(() => parseDate("tomorrow")).toThrow(RangeError);
  });
});

describe("date arithmetic", () => {
  it("adds days across month and year ends", () => {
    expect(addDays("2026-10-31", 1)).toBe("2026-11-01");
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(addDays("2026-03-01", -1)).toBe("2026-02-28");
    expect(addDays("2028-02-28", 1)).toBe("2028-02-29");
  });

  it("runs in a time zone with daylight saving, so the next test can fail", () => {
    // vite.config.ts sets TZ=Europe/Berlin for the test run.
    expect(new Date(2026, 0, 1).getTimezoneOffset()).not.toBe(new Date(2026, 6, 1).getTimezoneOffset());
    // A local-time implementation would see 23 or 25 hours between these midnights.
    const hours = (new Date(2026, 2, 30).getTime() - new Date(2026, 2, 29).getTime()) / 3_600_000;
    expect(hours).toBe(23);
  });

  it("is not affected by daylight-saving changes", () => {
    expect(addDays("2026-03-28", 2)).toBe("2026-03-30");
    expect(addDays("2026-10-24", 2)).toBe("2026-10-26");
    expect(daysBetween("2026-10-24", "2026-10-26")).toBe(2);
  });

  it("counts days between dates in either direction", () => {
    expect(daysBetween("2026-10-12", "2026-10-18")).toBe(6);
    expect(daysBetween("2026-10-18", "2026-10-12")).toBe(-6);
    expect(daysBetween("2026-10-12", "2026-10-12")).toBe(0);
  });

  it("puts a time of any day on the timeline that starts at midnight of today", () => {
    expect(minutesFromNow("2026-10-14", 600, "2026-10-14")).toBe(600);
    expect(minutesFromNow("2026-10-15", 30, "2026-10-14")).toBe(1470);
    expect(minutesFromNow("2026-10-13", 600, "2026-10-14")).toBe(-840);
  });
});

describe("weeks", () => {
  it("numbers weekdays from Monday", () => {
    expect(weekdayIndex("2026-10-12")).toBe(0); // Monday
    expect(weekdayIndex("2026-10-18")).toBe(6); // Sunday
    expect(weekdayIndex("1969-12-31")).toBe(2); // before the epoch: Wednesday
  });

  it("finds the Monday of any day of the week", () => {
    for (const d of weekDays("2026-10-12")) expect(weekStart(d)).toBe("2026-10-12");
    expect(weekStart("2026-10-11")).toBe("2026-10-05"); // Sunday belongs to the week before
  });

  it("lists seven days from the start", () => {
    expect(weekDays("2026-10-26")).toEqual([
      "2026-10-26",
      "2026-10-27",
      "2026-10-28",
      "2026-10-29",
      "2026-10-30",
      "2026-10-31",
      "2026-11-01",
    ]);
  });
});

describe("formatWeekRange", () => {
  it("collapses the month and year inside a month", () => {
    expect(formatWeekRange("2026-10-12")).toBe("Oct 12 – 18, 2026");
    expect(formatWeekRange("2026-10-15")).toBe("Oct 12 – 18, 2026");
  });

  it("names both months across a month boundary", () => {
    expect(formatWeekRange("2026-10-26")).toBe("Oct 26 – Nov 1, 2026");
  });

  it("names both years across a year boundary", () => {
    expect(formatWeekRange("2026-12-28")).toBe("Dec 28, 2026 – Jan 3, 2027");
    expect(formatWeekRange("2027-01-01")).toBe("Dec 28, 2026 – Jan 3, 2027");
  });
});

describe("day labels", () => {
  it("splits a header into weekday and day number", () => {
    expect(dayHeader("2026-10-12")).toEqual({ weekday: "Mon", day: 12 });
    expect(dayHeader("2026-10-18")).toEqual({ weekday: "Sun", day: 18 });
    expect(weekdayShort("2026-10-13")).toBe("Tue");
  });

  it("spells out a date", () => {
    expect(longDayLabel("2026-10-13")).toBe("Tuesday, October 13");
  });
});

describe("clock", () => {
  const clock = () => new Date(2026, 9, 14, 13, 30, 30);

  it("reads local date and minute of day", () => {
    expect(dateOf(clock())).toBe("2026-10-14");
    expect(today(clock)).toBe("2026-10-14");
  });

  it("detects today", () => {
    expect(isToday("2026-10-14", clock)).toBe(true);
    expect(isToday("2026-10-13", clock)).toBe(false);
  });
});

describe("month helpers", () => {
  it("counts the days of a month", () => {
    expect(daysInMonth("2026-02-10")).toBe(28);
    expect(daysInMonth("2028-02-10")).toBe(29);
    expect(daysInMonth("2026-10-01")).toBe(31);
  });
  it("finds the first of the month", () => {
    expect(monthStart("2026-10-27")).toBe("2026-10-01");
  });
  it("adds months, clamping the day", () => {
    expect(addMonths("2026-01-31", 1)).toBe("2026-02-28");
    expect(addMonths("2026-10-13", 3)).toBe("2027-01-13");
    expect(addMonths("2026-01-15", -2)).toBe("2025-11-15");
    expect(addMonths("2026-10-13", 0)).toBe("2026-10-13");
    expect(addMonths("2026-10-13", 14)).toBe("2027-12-13");
  });
  it("formats day and month titles", () => {
    expect(formatDayTitle("2026-10-13")).toBe("Tue, Oct 13, 2026");
    expect(formatMonthTitle("2026-10-13")).toBe("October 2026");
    expect(formatDayShort("2026-10-13")).toBe("Tue, Oct 13");
  });
});

describe("formatWeekOf", () => {
  it("names the week by its Monday", () => {
    expect(formatWeekOf("2026-10-14")).toBe("Week of Oct 12");
    expect(formatWeekOf("2026-10-18")).toBe("Week of Oct 12");
    expect(formatWeekOf("2026-11-01")).toBe("Week of Oct 26");
  });
});

describe("formatMonthDay", () => {
  it("is the short month and the day", () => {
    expect(formatMonthDay("2026-10-06")).toBe("Oct 6");
    expect(formatMonthDay("2026-12-31")).toBe("Dec 31");
  });
});
