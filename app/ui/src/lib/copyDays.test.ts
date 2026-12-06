import { describe, expect, it } from "vitest";
import { copiedMessage, copyOffer } from "./copyDays";

/** Wednesday 14 Oct 2026. */
const WED = "2026-10-14";

describe("copyOffer", () => {
  it("offers the selected day in the day view", () => {
    expect(copyOffer("copy to fri", WED, "day", WED)).toEqual({
      from: WED,
      to: "2026-10-16",
      days: 1,
      label: "Copy Wed, Oct 14 to Fri, Oct 16",
      source: "Wed, Oct 14",
      target: "Fri, Oct 16",
    });
  });

  it("offers the selected week in the week view, the target being the week of the date", () => {
    expect(copyOffer("copy to oct 21", WED, "week", WED)).toEqual({
      from: "2026-10-12",
      to: "2026-10-19",
      days: 7,
      label: "Copy the week of Oct 12 to the week of Oct 19",
      source: "the week of Oct 12",
      target: "the week of Oct 19",
    });
  });

  it("offers the week in the month view", () => {
    expect(copyOffer("copy to oct 21", WED, "month", WED)?.days).toBe(7);
  });

  it("follows `day` or `week` in the query over the view", () => {
    expect(copyOffer("copy day to fri", WED, "month", WED)?.days).toBe(1);
    expect(copyOffer("copy day to fri", WED, "week", WED)?.from).toBe(WED);
    expect(copyOffer("copy week to next fri", WED, "day", WED)?.days).toBe(7);
  });

  it("ignores case, extra spaces and commas in the date", () => {
    expect(copyOffer("  Copy   DAY  to   Dec 3 ", WED, "day", WED)?.to).toBe("2026-12-03");
  });

  it("reads a two-digit year in the target and in a range (D88 amended)", () => {
    expect(copyOffer("copy to 12/3/27", WED, "day", WED)?.to).toBe("2027-12-03");
    expect(copyOffer("copy day to dec 3 '27", WED, "week", WED)?.to).toBe("2027-12-03");
    expect(copyOffer("copy to 3 dec, 27", WED, "day", WED)?.to).toBe("2027-12-03");
    expect(copyOffer("copy 12/3/27 - 12/5/27 to 12/10/27", WED, "day", WED)).toMatchObject({ from: "2027-12-03", through: "2027-12-05", to: "2027-12-10" });
    expect(copyOffer("copy to dec 3 27", WED, "day", WED)).toBeNull(); // no apostrophe or comma: not a year
  });

  it("offers nothing for the same day, or the same week", () => {
    expect(copyOffer("copy to wed", WED, "day", WED)).toBeNull();
    expect(copyOffer("copy to sun", WED, "week", WED)).toBeNull();
    expect(copyOffer("copy to last mon", WED, "week", WED)).toBeNull();
  });

  it("offers nothing for text that is not a copy of a date", () => {
    for (const text of ["", "copy", "copy to", "copy to nowhere", "copy to fri please", "copy fri", "recopy to fri", "copy days to fri", "dec 3"]) {
      expect(copyOffer(text, WED, "day", WED), text).toBeNull();
    }
  });
});

describe("copiedMessage", () => {
  const day = copyOffer("copy to fri", WED, "day", WED);
  const week = copyOffer("copy to oct 21", WED, "week", WED);

  it("says how many items went where, with the singular for one", () => {
    expect(copiedMessage(day, 5)).toBe("Copied 5 items to Fri, Oct 16");
    expect(copiedMessage(day, 1)).toBe("Copied 1 item to Fri, Oct 16");
    expect(copiedMessage(week, 3)).toBe("Copied 3 items to the week of Oct 19");
  });

  it("says nothing was there to copy, naming the source", () => {
    expect(copiedMessage(day, 0)).toBe("Nothing to copy on Wed, Oct 14");
    expect(copiedMessage(week, 0)).toBe("Nothing to copy in the week of Oct 12");
  });
});

describe("copyOffer for a range of days (D124)", () => {
  const range = (text: string, mode: "day" | "week" | "month" = "week") => copyOffer(text, WED, mode, WED);

  it("reads a weekday range in the shown week and `next mon` as the target", () => {
    expect(range("copy mon-wed to next mon")).toEqual({
      from: "2026-10-12",
      through: "2026-10-14",
      to: "2026-10-26",
      days: null,
      label: "Copy Mon, Oct 12 – Wed, Oct 14 to Mon, Oct 26",
      source: "Mon, Oct 12 – Wed, Oct 14",
      target: "Mon, Oct 26 – Wed, Oct 28",
    });
  });

  it("reads the weekdays against the selected week, not today's", () => {
    expect(copyOffer("copy mon-wed to next mon", WED, "week", "2026-11-04")).toMatchObject({ from: "2026-11-02", through: "2026-11-04" });
  });

  it("reads a bare weekday target as the first such day after the range, in whatever week is shown", () => {
    // Next week's view (Oct 19 to 25), today the 14th: `thu` is the Thursday after Wednesday the 21st, not this week's.
    expect(copyOffer("copy mon-wed to thu", WED, "week", "2026-10-21")).toMatchObject({ from: "2026-10-19", through: "2026-10-21", to: "2026-10-22" });
    expect(range("copy mon-wed to thu")).toMatchObject({ from: "2026-10-12", through: "2026-10-14", to: "2026-10-15" });
    // The range's own last weekday is not "after" it: the next one is a week on.
    expect(range("copy mon-wed to wed")).toMatchObject({ to: "2026-10-21" });
    // Anything but a bare weekday is still read against today.
    expect(copyOffer("copy mon-wed to next thu", WED, "week", "2026-10-21")).toMatchObject({ to: "2026-10-22" });
    expect(copyOffer("copy mon-wed to oct 15", WED, "week", "2026-10-21")).toMatchObject({ to: "2026-10-15" });
  });

  it("takes an em dash as a separator too", () => {
    for (const text of ["copy oct 12—14 to oct 19", "copy oct 12 — oct 14 to oct 19", "copy mon—wed to oct 19"]) {
      expect(range(text), text).toMatchObject({ from: "2026-10-12", through: "2026-10-14", to: "2026-10-19" });
    }
  });

  it("does not depend on the view", () => {
    for (const mode of ["day", "week", "month"] as const) {
      expect(range("copy oct 12-14 to oct 19", mode)).toMatchObject({ from: "2026-10-12", through: "2026-10-14", to: "2026-10-19" });
    }
  });

  it("reads `oct 12-14` with a bare day for the end, in the month of the start", () => {
    expect(range("copy oct 12-14 to oct 19")).toMatchObject({
      from: "2026-10-12",
      through: "2026-10-14",
      to: "2026-10-19",
      label: "Copy Mon, Oct 12 – Wed, Oct 14 to Mon, Oct 19",
      target: "Mon, Oct 19 – Wed, Oct 21",
    });
    expect(range("copy oct 30-2nd to nov 10")).toBeNull();
    expect(range("copy oct 30-31 to nov 10")).toMatchObject({ from: "2026-10-30", through: "2026-10-31" });
  });

  it("takes -, an en dash, through and thru with spacing free, and reads the end from the start", () => {
    for (const text of [
      "copy oct 12 - oct 14 to oct 19",
      "copy oct 12–oct 14 to oct 19",
      "copy oct 12 – 14 to oct 19",
      "copy oct 12 thru 14 to oct 19",
      "copy oct 12 through oct 14 to oct 19",
      "COPY  Oct 12  THROUGH  14   TO  Oct 19",
      "copy mon through wed to oct 19",
    ]) {
      expect(range(text), text).toMatchObject({ from: "2026-10-12", through: "2026-10-14", to: "2026-10-19" });
    }
    // The end's weekday is the next one on or after the start.
    expect(range("copy oct 14 - mon to oct 26")).toMatchObject({ from: "2026-10-14", through: "2026-10-19" });
  });

  it("reads ISO dates, which contain the dash", () => {
    for (const text of [
      "copy 2026-10-12 - 2026-10-14 to 2026-10-19",
      "copy 2026-10-12-2026-10-14 to 2026-10-19",
      "copy 2026-10-12 thru 2026-10-14 to 2026-10-19",
    ]) {
      expect(range(text), text).toMatchObject({ from: "2026-10-12", through: "2026-10-14", to: "2026-10-19" });
    }
  });

  it("offers nothing for an overlapping target, onto itself or a target before that overlaps", () => {
    expect(range("copy oct 12-14 to oct 13")).toBeNull();
    expect(range("copy oct 12-14 to oct 12")).toBeNull();
    expect(range("copy oct 12-14 to oct 11")).toBeNull();
    // Right after, and right before, is fine.
    expect(range("copy oct 12-14 to oct 15")).not.toBeNull();
    expect(range("copy oct 12-14 to oct 9")).not.toBeNull();
  });

  it("offers nothing for one day, a reversed range or more than 31 days", () => {
    expect(range("copy oct 12-12 to oct 19")).toBeNull();
    expect(range("copy oct 14-12 to oct 19")).toBeNull();
    expect(range("copy oct 12 - nov 12 to dec 1")).toBeNull();
    expect(range("copy oct 12 - nov 11 to dec 1")).toMatchObject({ from: "2026-10-12", through: "2026-11-11" });
  });

  it("needs the year for a range that crosses New Year's Day", () => {
    expect(range("copy dec 30 - jan 2 to feb 1")).toBeNull();
    expect(range("copy dec 30 - jan 2 2027 to feb 1 2027")).toMatchObject({ from: "2026-12-30", through: "2027-01-02", to: "2027-02-01" });
  });

  it("offers nothing for text that is not a range", () => {
    for (const text of ["copy mon- to oct 19", "copy -wed to oct 19", "copy mon-wed", "copy mon-wed to", "copy mon-wed to nowhere", "copy 12-14 to oct 19", "copy oct 12-14 to oct 19 please"]) {
      expect(range(text), text).toBeNull();
    }
  });

  it("leaves the day and week forms as they were", () => {
    expect(range("copy to fri", "day")).toMatchObject({ days: 1, from: WED, to: "2026-10-16" });
    expect(range("copy day to fri")?.through).toBeUndefined();
  });
});

describe("copiedMessage for a range", () => {
  const offer = copyOffer("copy oct 12-14 to oct 19", WED, "week", WED);

  it("names the target range, and the source when nothing was there", () => {
    expect(copiedMessage(offer, 5)).toBe("Copied 5 items to Mon, Oct 19 – Wed, Oct 21");
    expect(copiedMessage(offer, 1)).toBe("Copied 1 item to Mon, Oct 19 – Wed, Oct 21");
    expect(copiedMessage(offer, 0)).toBe("Nothing to copy in Mon, Oct 12 – Wed, Oct 14");
  });
});
