import { describe, expect, it } from "vitest";
import { type DateString, addDays } from "./dates";
import { readItem } from "../demo/quickLine";
import { dayWord, fillSlot, slotRangeWords, slotTime, slotWords } from "./quickPrefill";

/** Wednesday 14 October 2026, the demo's today. */
const TODAY: DateString = "2026-10-14";

describe("slotTime: a time of day as quick-add reads it", () => {
  it.each([
    [0, "12am"],
    [15, "12:15am"],
    [60, "1am"],
    [689, "11:29am"],
    [720, "12pm"],
    [735, "12:15pm"],
    [900, "3pm"],
    [930, "3:30pm"],
    [1425, "11:45pm"],
  ])("%i minutes is %s", (minute, text) => {
    expect(slotTime(minute)).toBe(text);
  });
});

describe("dayWord: the word quick-add reads as the clicked date", () => {
  it.each([
    ["2026-10-14", "today"],
    ["2026-10-15", "tomorrow"],
    ["2026-10-16", "fri"],
    ["2026-10-17", "sat"],
    ["2026-10-20", "tue"],
    ["2026-10-21", "10/21"],
    ["2026-12-31", "12/31"],
    ["2026-10-13", "10/13"],
    ["2026-10-07", "10/7"],
    ["2026-01-02", "1/2"],
    ["2027-01-05", "2027-01-05"],
    ["2025-12-31", "2025-12-31"],
  ])("%s is %s", (date, word) => {
    expect(dayWord(date, TODAY)).toBe(word);
  });

  it("uses a weekday name only for the next two to six days", () => {
    for (let ahead = 0; ahead < 14; ahead++) {
      const word = dayWord(addDays(TODAY, ahead), TODAY);
      expect(/^[a-z]{3}$/.test(word) && word !== "tmr").toBe(ahead >= 2 && ahead <= 6);
    }
  });
});

describe("slotWords: the day and time of a click", () => {
  it.each([
    ["today, snapped down to the quarter", "2026-10-14", 14 * 60 + 29, "today 2:15pm"],
    ["a quarter exactly stays", "2026-10-14", 14 * 60 + 30, "today 2:30pm"],
    ["tomorrow", "2026-10-15", 930, "tomorrow 3:30pm"],
    ["a weekday in the week", "2026-10-20", 930, "tue 3:30pm"],
    ["a date beyond six days", "2026-10-21", 540, "10/21 9am"],
    ["a date in a past week", "2026-10-06", 600, "10/6 10am"],
    ["midnight", "2026-10-16", 0, "fri 12am"],
    ["12:14 is still 12pm", "2026-10-16", 734, "fri 12pm"],
    ["noon", "2026-10-16", 720, "fri 12pm"],
    ["just after noon", "2026-10-16", 722, "fri 12pm"],
    ["12:15 in the afternoon", "2026-10-16", 735, "fri 12:15pm"],
    ["the last quarter of the day", "2026-10-16", 1439, "fri 11:45pm"],
    ["after midnight is the next date", "2026-10-16", 1440 + 20, "sat 12:15am"],
    ["after midnight on the day before today is today", "2026-10-13", 1440 + 50, "today 12:45am"],
    ["after midnight on today is tomorrow", "2026-10-14", 1440, "tomorrow 12am"],
    ["after midnight on the sixth day ahead reaches the seventh", "2026-10-20", 1440 + 30, "10/21 12:30am"],
    ["after midnight on New Year's Eve is the ISO date of next year", "2026-12-31", 1440 + 45, "2027-01-01 12:45am"],
  ])("%s", (_name, date, minute, words) => {
    expect(slotWords(date, minute, TODAY)).toBe(words);
  });
});

describe("slotWords round trip: quick-add reads the words back as the clicked slot", () => {
  const type = { typeId: "core/event", label: "Event", defaultMinutes: 60, night: false, color: "", pluginName: "" };
  const read = (line: string, today: DateString) =>
    readItem(line, { today, now: 14 * 60 + 20, selected: today, presets: [], type, commands: [] });
  /** Minutes clicked in a column: whole hours, odd minutes, and the hour past midnight. */
  const minutes = [0, 7, 60, 359, 360, 689, 720, 725, 735, 900, 930, 1020, 1439, 1440, 1455, 1499];
  const todays: DateString[] = [TODAY, "2026-12-31", "2028-02-29", "2026-03-01"];

  it("gives back the date and start minute for every day 400 days either side", () => {
    for (const today of todays) {
      for (let offset = -400; offset <= 400; offset++) {
        const date = addDays(today, offset);
        for (const minute of minutes) {
          const words = slotWords(date, minute, today);
          const got = read(`${words} `, today);
          const snapped = Math.floor(minute / 15) * 15;
          const want = { date: addDays(date, Math.floor(snapped / 1440)), start: snapped % 1440 };
          expect({ words, date: got.date, start: got.start_min }).toEqual({ words, date: want.date, start: want.start });
        }
      }
    }
  });

  it("keeps the title typed after the words as the title", () => {
    const got = read(`${slotWords("2026-10-20", 930, TODAY)} Dinner with Sam`, TODAY);
    expect(got).toMatchObject({ title: "Dinner with Sam", date: "2026-10-20", start_min: 930 });
  });
});

describe("fillSlot: the click and what is already in the line", () => {
  it("fills an empty line and ends with a space", () => {
    const { text, prefill } = fillSlot("", null, "tue 3pm");
    expect(text).toBe("tue 3pm ");
    expect(prefill).toEqual({ at: 0, text: "tue 3pm " });
  });

  it("replaces the earlier pre-fill", () => {
    const first = fillSlot("", null, "tue 3pm");
    const second = fillSlot(first.text, first.prefill, "wed 9am");
    expect(second.text).toBe("wed 9am ");
  });

  it("keeps a title typed after the earlier pre-fill", () => {
    const first = fillSlot("", null, "tue 3pm");
    const second = fillSlot(`${first.text}Dinner`, first.prefill, "wed 9am");
    expect(second.text).toBe("wed 9am Dinner");
  });

  it("puts the words after text the user typed, one space between", () => {
    expect(fillSlot("Dinner", null, "tue 3pm").text).toBe("Dinner tue 3pm ");
    expect(fillSlot("Dinner ", null, "tue 3pm").text).toBe("Dinner tue 3pm ");
  });

  it("replaces a pre-fill that was put after typed text, and keeps the text before and after it", () => {
    const first = fillSlot("Dinner", null, "tue 3pm");
    const second = fillSlot(`${first.text}1h`, first.prefill, "wed 9am");
    expect(second.text).toBe("Dinner wed 9am 1h");
  });

  it("does not replace a pre-fill the user has edited", () => {
    const first = fillSlot("", null, "tue 3pm");
    expect(fillSlot("tue 4pm ", first.prefill, "wed 9am").text).toBe("tue 4pm wed 9am ");
  });

  it("does not look for a pre-fill in a line that was cleared", () => {
    const first = fillSlot("", null, "tue 3pm");
    expect(fillSlot("", first.prefill, "wed 9am").text).toBe("wed 9am ");
  });
});

describe("slotRangeWords: the day and the time range of a drag", () => {
  it.each([
    ["an afternoon range", "2026-10-16", 900, 990, "fri 3pm-4:30pm"],
    ["a quarter hour", "2026-10-14", 555, 570, "today 9:15am-9:30am"],
    ["across noon", "2026-10-20", 690, 780, "tue 11:30am-1pm"],
    ["from midnight", "2026-10-15", 0, 60, "tomorrow 12am-1am"],
    ["to midnight", "2026-10-16", 1380, 1440, "fri 11pm-12am"],
    ["across midnight into the next day's first hour", "2026-10-16", 1410, 1470, "fri 11:30pm-12:30am"],
    ["inside the next day's first hour, which is the next date", "2026-10-16", 1455, 1485, "sat 12:15am-12:45am"],
    ["a date beyond six days", "2026-10-21", 540, 600, "10/21 9am-10am"],
    ["another year", "2027-01-05", 540, 600, "2027-01-05 9am-10am"],
    ["a whole day", "2026-10-16", 0, 1440, "fri 12am-12am"],
  ])("%s", (_name, date, start, end, words) => {
    expect(slotRangeWords(date, start, end, TODAY)).toBe(words);
  });
});

describe("slotRangeWords round trip: quick-add reads the words back as the dragged range", () => {
  const type = { typeId: "core/event", label: "Event", defaultMinutes: 60, night: false, color: "", pluginName: "" };
  const read = (line: string, today: DateString) =>
    readItem(line, { today, now: 14 * 60 + 20, selected: today, presets: [], type, commands: [] });
  const todays: DateString[] = [TODAY, "2026-12-31", "2028-02-29", "2026-03-01"];
  /** Starts (whole quarters, the next day's first hour included) and lengths a drag can give. */
  const starts = [0, 345, 735, 1005, 1410, 1440, 1485];
  const lengths = [15, 60, 90, 735, 1440];

  it("gives back the date, start and length for every day 400 days either side", () => {
    for (const today of todays) {
      for (let offset = -400; offset <= 400; offset++) {
        const date = addDays(today, offset);
        for (const start of starts) {
          for (const length of lengths) {
            if (start + length > 1500) continue; // the grid ends at 1:00 the next day
            const words = slotRangeWords(date, start, start + length, today);
            const got = read(`${words} `, today);
            const want = { date: addDays(date, Math.floor(start / 1440)), start: start % 1440, length };
            expect({ words, date: got.date, start: got.start_min, length: got.dur_min }).toEqual({ words, ...{ date: want.date, start: want.start, length } });
          }
        }
      }
    }
  });

  it("keeps the title typed after the range as the title", () => {
    const got = read(`${slotRangeWords("2026-10-20", 930, 1020, TODAY)} Dinner with Sam`, TODAY);
    expect(got).toMatchObject({ title: "Dinner with Sam", date: "2026-10-20", start_min: 930, dur_min: 90 });
  });

  it("is read by a /block line as the block's range, so a type can be put in front", () => {
    const block = { ...type, typeId: "core/block", label: "Block" };
    const got = readItem(`${slotRangeWords("2026-10-20", 540, 660, TODAY)} Essay`, { today: TODAY, now: 860, selected: TODAY, presets: [], type: block, commands: [] });
    expect(got).toMatchObject({ type_id: "core/block", title: "Essay", date: "2026-10-20", start_min: 540, dur_min: 120 });
  });
});

describe("fillSlot with a range", () => {
  it("replaces an earlier click's words by a range, and a range by a click's words", () => {
    const click = fillSlot("", null, slotWords("2026-10-16", 540, TODAY));
    const range = fillSlot(click.text, click.prefill, slotRangeWords("2026-10-17", 900, 990, TODAY));
    expect(range.text).toBe("sat 3pm-4:30pm ");
    const again = fillSlot(`${range.text}Dentist`, range.prefill, slotWords("2026-10-16", 540, TODAY));
    expect(again.text).toBe("fri 9am Dentist");
  });
});
