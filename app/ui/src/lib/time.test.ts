import { describe, expect, it } from "vitest";
import { formatClock24, formatTime, formatTimeRange, parseClock } from "./time";

describe("formatTime", () => {
  it("writes hours and minutes with am/pm", () => {
    expect(formatTime(420)).toBe("7am");
    expect(formatTime(470)).toBe("7:50am");
    expect(formatTime(720)).toBe("12pm");
    expect(formatTime(0)).toBe("12am");
    expect(formatTime(13 * 60 + 5)).toBe("1:05pm");
  });

  it("wraps past midnight and before it", () => {
    expect(formatTime(1440)).toBe("12am");
    expect(formatTime(1455)).toBe("12:15am");
    expect(formatTime(-30)).toBe("11:30pm");
  });

  it("rounds fractions", () => {
    expect(formatTime(420.4)).toBe("7am");
    expect(formatTime(420.6)).toBe("7:01am");
  });
});

describe("formatTimeRange", () => {
  it("drops the first am/pm when both ends share it", () => {
    expect(formatTimeRange(420, 470)).toBe("7–7:50am");
    expect(formatTimeRange(540, 660)).toBe("9–11am");
  });

  it("keeps both when they differ", () => {
    expect(formatTimeRange(660, 780)).toBe("11am–1pm");
    expect(formatTimeRange(1380, 1470)).toBe("11pm–12:30am");
  });
});

describe("times on another day than the item's own", () => {
  it("names the weekday of a time past midnight of the own date", () => {
    expect(formatTime(1560, "2026-10-13")).toBe("2am (Wed)");
    expect(formatTime(120, "2026-10-13")).toBe("2am");
    expect(formatTime(-60, "2026-10-13")).toBe("11pm (Mon)");
  });

  it("writes a span past 1440 with the day of its end, or of both ends", () => {
    expect(formatTimeRange(1380, 1860, "2026-10-12")).toBe("11pm–7am (Tue)");
    expect(formatTimeRange(1560, 2040, "2026-10-12")).toBe("2–10am (Tue)");
    expect(formatTimeRange(1380, 2940, "2026-10-12")).toBe("11pm–1am (Wed)");
    expect(formatTimeRange(1500, 3000, "2026-10-12")).toBe("1am (Tue)–2am (Wed)");
  });

  it("keeps a span within its own day as it was", () => {
    expect(formatTimeRange(540, 660, "2026-10-12")).toBe("9–11am");
  });
});

describe("a range that ends at midnight", () => {
  it("does not name the next day for its end", () => {
    expect(formatTimeRange(1260, 1440, "2026-10-12")).toBe("9pm–12am");
    expect(formatTimeRange(1380, 2880, "2026-10-12")).toBe("11pm–12am (Tue)");
  });
});

describe("the 24-hour clock of a time field", () => {
  it("writes minutes from midnight as HH:MM, with 24:00 for the end of the day", () => {
    expect(formatClock24(0)).toBe("00:00");
    expect(formatClock24(450)).toBe("07:30");
    expect(formatClock24(1380)).toBe("23:00");
    expect(formatClock24(1440)).toBe("24:00");
  });

  it("reads clock times, hours alone and am/pm", () => {
    expect(parseClock("7:30")).toBe(450);
    expect(parseClock("07:30")).toBe(450);
    expect(parseClock("24:00")).toBe(1440);
    expect(parseClock("0:00")).toBe(0);
    expect(parseClock("22")).toBe(1320);
    expect(parseClock("7pm")).toBe(1140);
    expect(parseClock("7:30 am")).toBe(450);
    expect(parseClock("12am")).toBe(0);
    expect(parseClock("12pm")).toBe(720);
  });

  it("refuses anything that is not a time of day", () => {
    for (const bad of ["", "abc", "25:00", "24:30", "7:60", "-1", "13pm"]) expect(parseClock(bad), bad).toBeNull();
  });
});
