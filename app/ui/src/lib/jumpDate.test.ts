import { describe, expect, it } from "vitest";
import { parseJumpDate } from "./jumpDate";

/** Wednesday 14 Oct 2026, the date the demo and most tests are on. */
const WED = "2026-10-14";

describe("parseJumpDate", () => {
  const cases: [string, string, string | null][] = [
    // today, tomorrow, yesterday
    ["today", WED, "2026-10-14"],
    ["tomorrow", WED, "2026-10-15"],
    ["tmr", WED, "2026-10-15"],
    ["tmrw", WED, "2026-10-15"],
    ["yesterday", WED, "2026-10-13"],
    ["tomorrow", "2026-12-31", "2027-01-01"],
    ["yesterday", "2027-01-01", "2026-12-31"],
    // weekdays: the next such day, today if it is that weekday
    ["thu", WED, "2026-10-15"],
    ["wed", WED, "2026-10-14"],
    ["wednesday", WED, "2026-10-14"],
    ["tue", WED, "2026-10-20"],
    ["tues", WED, "2026-10-20"],
    ["tuesday", WED, "2026-10-20"],
    ["mon", WED, "2026-10-19"],
    ["weds", WED, "2026-10-14"],
    ["thur", WED, "2026-10-15"],
    ["thurs", WED, "2026-10-15"],
    ["fri", WED, "2026-10-16"],
    ["sat", WED, "2026-10-17"],
    ["sunday", WED, "2026-10-18"],
    ["sun", "2026-10-18", "2026-10-18"],
    // next / last
    ["next thu", WED, "2026-10-22"],
    ["next wed", WED, "2026-10-21"],
    ["next monday", WED, "2026-10-26"],
    ["last wed", WED, "2026-10-07"],
    ["last tue", WED, "2026-10-13"],
    ["last friday", WED, "2026-10-09"],
    ["last mon", "2026-10-19", "2026-10-12"],
    ["next mon", "2026-10-19", "2026-10-26"],
    // month and day, either order, with ordinals
    ["dec 3", WED, "2026-12-03"],
    ["3 dec", WED, "2026-12-03"],
    ["december 3", WED, "2026-12-03"],
    ["3 december", WED, "2026-12-03"],
    ["Dec 3rd", WED, "2026-12-03"],
    ["dec 1st", WED, "2026-12-01"],
    ["dec 2nd", WED, "2026-12-02"],
    ["dec 4th", WED, "2026-12-04"],
    ["3rd dec", WED, "2026-12-03"],
    ["sept 9", WED, "2026-09-09"],
    ["sep 9", WED, "2026-09-09"],
    ["jan 1", "2026-12-31", "2026-01-01"], // this year's, not next year's
    ["oct 1", WED, "2026-10-01"], // already past: still this year
    // with a year
    ["dec 3 2027", WED, "2027-12-03"],
    ["3 dec 2027", WED, "2027-12-03"],
    ["dec 3, 2027", WED, "2027-12-03"],
    ["december 3rd, 2027", WED, "2027-12-03"],
    ["3rd December 2025", WED, "2025-12-03"],
    // numeric
    ["12/3", WED, "2026-12-03"],
    ["1/9", WED, "2026-01-09"],
    ["12/3/2027", WED, "2027-12-03"],
    ["2027-01-09", WED, "2027-01-09"],
    ["2026-12-03", WED, "2026-12-03"],
    // case and spaces
    ["  DEC   3  ", WED, "2026-12-03"],
    ["TOMORROW", WED, "2026-10-15"],
    ["Next  Thu", WED, "2026-10-22"],
    // leap days
    ["feb 29", "2028-03-01", "2028-02-29"],
    ["feb 29", WED, null],
    ["feb 29 2028", WED, "2028-02-29"],
    ["2/29/2027", "2028-03-01", null],
    ["2028-02-29", WED, "2028-02-29"],
    // not dates
    ["", WED, null],
    ["   ", WED, null],
    ["feb 30", WED, null],
    ["31 apr", WED, null],
    ["13/1", WED, null],
    ["1/32", WED, null],
    ["0/5", WED, null],
    ["dec 0", WED, null],
    ["2026-13-01", WED, null],
    ["2026-02-30", WED, null],
    ["dec 3 dentist", WED, null],
    ["dentist dec 3", WED, null],
    ["dec", WED, null],
    ["3", WED, null],
    ["next", WED, null],
    ["next dec", WED, null],
    ["next today", WED, null],
    ["last tomorrow", WED, null],
    ["dec 3 20", WED, null],
    ["dec 3 2027 5", WED, null],
    ["dec 3/4", WED, null],
    ["lunch", WED, null],
    ["monkey", WED, null],
    ["1/2/3", WED, null],
    ["12/3/27", WED, "2027-12-03"], // two-digit year (D88 amended)
    ["dec 3rdd", WED, null],
    ["dec 3x", WED, null],
    ["33 dec", WED, null],
  ];
  it.each(cases)("%j on %s is %s", (text, today, expected) => {
    expect(parseJumpDate(text, today)).toBe(expected);
  });
});

describe("parseJumpDate: glued month and day (D88 amended)", () => {
  const cases: [string, string, string | null][] = [
    ["dec3", WED, "2026-12-03"],
    ["dec3rd", WED, "2026-12-03"],
    ["Dec3RD", WED, "2026-12-03"],
    ["3dec", WED, "2026-12-03"],
    ["3rddec", WED, "2026-12-03"],
    ["1stjan", WED, "2026-01-01"],
    ["sept9", WED, "2026-09-09"],
    ["december3", WED, "2026-12-03"],
    ["dec3 2027", WED, "2027-12-03"],
    ["3dec 2027", WED, "2027-12-03"],
    ["dec3, 2027", WED, "2027-12-03"],
    ["feb29", "2028-03-01", "2028-02-29"],
    ["feb29", WED, null],
    ["dec32", WED, null],
    ["32dec", WED, null],
    ["dec0", WED, null],
    ["dec3x", WED, null],
    ["dec3rdd", WED, null],
    ["dec3 dentist", WED, null],
    ["dentist3", WED, null],
    ["3rd", WED, null],
    ["3dentist", WED, null],
    ["sun3", WED, null],
  ];
  it.each(cases)("%j on %s is %s", (text, today, expected) => {
    expect(parseJumpDate(text, today)).toBe(expected);
  });
});

describe("parseJumpDate: relative spans (D88 amended)", () => {
  const cases: [string, string, string | null][] = [
    ["in 3 days", WED, "2026-10-17"],
    ["in 1 day", WED, "2026-10-15"],
    ["in 1 days", WED, "2026-10-15"],
    ["IN  3  Days", WED, "2026-10-17"],
    ["in 2 weeks", WED, "2026-10-28"],
    ["in a week", WED, "2026-10-21"],
    ["in an day", WED, null],
    ["in a day", WED, "2026-10-15"],
    ["in 2 months", WED, "2026-12-14"],
    ["in a month", WED, "2026-11-14"],
    ["in 0 days", WED, "2026-10-14"],
    ["0 days ago", WED, "2026-10-14"],
    ["in 0 weeks", WED, "2026-10-14"],
    ["3 days ago", WED, "2026-10-11"],
    ["1 day ago", WED, "2026-10-13"],
    ["2 weeks ago", WED, "2026-09-30"],
    ["a week ago", WED, "2026-10-07"],
    ["2 months ago", WED, "2026-08-14"],
    // rollover: month, year, leap day
    ["in 3 days", "2026-12-30", "2027-01-02"],
    ["3 days ago", "2027-01-02", "2026-12-30"],
    ["in 2 days", "2028-02-27", "2028-02-29"],
    ["in 3 days", "2028-02-27", "2028-03-01"],
    ["in 3 days", "2027-02-27", "2027-03-02"],
    ["in 2 weeks", "2026-12-25", "2027-01-08"],
    // month spans clamp to the shorter month, as `next month` does
    ["in a month", "2026-01-31", "2026-02-28"],
    ["a month ago", "2026-03-31", "2026-02-28"],
    ["in 2 months", "2026-01-31", "2026-03-31"],
    // a shorthand across the year
    ["-1w", "2027-01-03", "2026-12-27"],
    ["in a year", WED, null],
    // next / last week: the Monday (the week view runs Monday to Sunday)
    ["next week", WED, "2026-10-19"],
    ["last week", WED, "2026-10-05"],
    ["next week", "2026-10-18", "2026-10-19"], // from a Sunday
    ["next week", "2026-10-19", "2026-10-26"], // from a Monday
    ["last week", "2026-10-19", "2026-10-12"],
    ["last week", "2026-10-18", "2026-10-05"],
    ["next week", "2026-12-30", "2027-01-04"],
    ["last week", "2027-01-05", "2026-12-28"],
    // next / last month: the same day, clamped, as the month view's arrows
    ["next month", WED, "2026-11-14"],
    ["last month", WED, "2026-09-14"],
    ["next month", "2026-01-31", "2026-02-28"],
    ["next month", "2028-01-31", "2028-02-29"],
    ["next month", "2026-12-31", "2027-01-31"],
    ["last month", "2026-03-31", "2026-02-28"],
    ["last month", "2026-01-15", "2025-12-15"],
    // signed shorthand
    ["+3d", WED, "2026-10-17"],
    ["-3d", WED, "2026-10-11"],
    ["+2w", WED, "2026-10-28"],
    ["-2w", WED, "2026-09-30"],
    ["+0d", WED, "2026-10-14"],
    ["+10D", WED, "2026-10-24"],
    ["+3d", "2026-12-30", "2027-01-02"],
    // not dates
    ["in", WED, null],
    ["days", WED, null],
    ["weeks", WED, null],
    ["ago", WED, null],
    ["week", WED, null],
    ["month", WED, null],
    ["next", WED, null],
    ["last", WED, null],
    ["in 3", WED, null],
    ["in days", WED, null],
    ["in week", WED, null],
    ["in 3 dentist", WED, null],
    ["in 3 days ago", WED, null],
    ["in 3 days dentist", WED, null],
    ["in -3 days", WED, null],
    ["in 3.5 days", WED, null],
    ["in 1000 days", WED, null],
    ["3 days", WED, null],
    ["3 days later", WED, null],
    ["3 ago", WED, null],
    ["days ago", WED, null],
    ["next week dentist", WED, null],
    ["next weeks", WED, null],
    ["next month x", WED, null],
    ["this week", WED, null],
    ["+3", WED, null],
    ["+d", WED, null],
    ["3d", WED, null],
    ["+3x", WED, null],
    ["+ 3d", WED, null],
    ["-w", WED, null],
    ["+1000d", WED, null],
    ["+3d dentist", WED, null],
  ];
  it.each(cases)("%j on %s is %s", (text, today, expected) => {
    expect(parseJumpDate(text, today)).toBe(expected);
  });
});

describe("parseJumpDate: ISO week numbers (D88 amended)", () => {
  // 2026 starts on a Thursday: week 1 is Mon 29 Dec 2025 to Sun 4 Jan 2026, and it has 53 weeks.
  const cases: [string, string, string | null][] = [
    ["w49", WED, "2026-11-30"],
    ["W49", WED, "2026-11-30"],
    ["week 49", WED, "2026-11-30"],
    ["wk 49", WED, "2026-11-30"],
    ["wk49", WED, "2026-11-30"],
    ["week49", WED, "2026-11-30"],
    ["w 49", WED, "2026-11-30"],
    ["w01", WED, "2025-12-29"], // ISO week 1 can begin in the previous year
    ["w1", WED, "2025-12-29"],
    ["w2", WED, "2026-01-05"],
    ["w53", WED, "2026-12-28"], // 2026 has 53 weeks
    ["w52", WED, "2026-12-21"],
    ["w53", "2027-03-01", null], // 2027 has 52
    ["w52", "2027-03-01", "2027-12-27"],
    ["w1", "2027-03-01", "2027-01-04"],
    ["w1", "2028-03-01", "2028-01-03"],
    ["w52", "2028-03-01", "2028-12-25"],
    ["w53", "2028-03-01", null], // leap year starting on a Saturday: 52
    ["w53", "2020-06-01", "2020-12-28"], // leap year starting on a Wednesday: 53
    ["w1", "2020-06-01", "2019-12-30"],
    ["w49", "2026-01-01", "2026-11-30"], // the year is the calendar year of today
    ["w49", "2026-12-31", "2026-11-30"], // even when that week is past
    ["w1", "2027-01-01", "2027-01-04"],
    ["w54", WED, null],
    ["w99", WED, null],
    ["w0", WED, null],
    ["w00", WED, null],
    ["week 0", WED, null],
    ["week 54", WED, null],
    ["w", WED, null],
    ["wk", WED, null],
    ["week", WED, null],
    ["week w", WED, null],
    ["week 4 9", WED, null],
    ["w49x", WED, null],
    ["w490", WED, null],
    ["w-1", WED, null],
    ["w4.9", WED, null],
    ["wednesday 49", WED, null],
    ["week 49 dentist", WED, null],
    ["week 49 2027", WED, null],
    ["49", WED, null],
  ];
  it.each(cases)("%j on %s is %s", (text, today, expected) => {
    expect(parseJumpDate(text, today)).toBe(expected);
  });
});

describe("parseJumpDate: two-digit years (D88 amended)", () => {
  const cases: [string, string | null][] = [
    // the slash form
    ["12/3/27", "2027-12-03"],
    ["1/9/05", "2005-01-09"],
    ["2/29/28", "2028-02-29"],
    ["2/29/27", null], // a real date only
    // month names, with an apostrophe or a comma before the year
    ["dec 3 '27", "2027-12-03"],
    ["dec 3 \u201927", "2027-12-03"], // a typographic apostrophe
    ["dec 3'27", "2027-12-03"],
    ["dec 3, 27", "2027-12-03"],
    ["dec 3,27", "2027-12-03"],
    ["december 3rd, 27", "2027-12-03"],
    ["3 dec '27", "2027-12-03"],
    ["3 dec, 27", "2027-12-03"],
    ["3rd December '27", "2027-12-03"],
    ["dec3 '27", "2027-12-03"],
    ["3dec, 27", "2027-12-03"],
    ["feb 29 '28", "2028-02-29"],
    ["feb 29 '27", null],
    // not dates: a bare two digits, one digit, or text around it
    ["dec 3 20", null],
    ["dec 3 27", null],
    ["3 dec 27", null],
    ["12/3/2", null],
    ["12/3/202", null],
    ["dec 3 '2", null],
    ["dec 3, 2", null],
    ["dec 3 '202", null],
    ["dec 3 '2027", null],
    ["dec '27", null],
    ["'27", null],
    ["dec 3 dentist '27", null],
    ["in 3 days, 27", null],
    ["dec 32 '27", null],
  ];
  it.each(cases)("%j is %s", (text, expected) => {
    expect(parseJumpDate(text, WED)).toBe(expected);
  });
});
