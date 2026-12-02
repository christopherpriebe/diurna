import { describe, expect, it } from "vitest";
import { makeOccurrence as occ } from "../test/fixtures";
import { cellLimit, itemsByDate, loggedSleep } from "./monthItems";

const SLEEP_TYPE_ID = "core-sleep/night";
const isSleep = (typeId: string) => typeId === SLEEP_TYPE_ID;

describe("itemsByDate", () => {
  const dates = ["2026-10-12", "2026-10-13"];

  it("groups by date and sorts by start", () => {
    const map = itemsByDate(
      [occ("late", "2026-10-13", [900, 960]), occ("early", "2026-10-13", [480, 540]), occ("mon", "2026-10-12", [600, 660])],
      dates,
    );
    expect(map.get("2026-10-13")?.map((o) => o.item_id)).toEqual(["early", "late"]);
    expect(map.get("2026-10-12")?.map((o) => o.item_id)).toEqual(["mon"]);
  });

  it("breaks ties by title", () => {
    const map = itemsByDate([occ("b", "2026-10-12", [60, 90]), occ("a", "2026-10-12", [60, 90])], dates);
    expect(map.get("2026-10-12")?.map((o) => o.item_id)).toEqual(["a", "b"]);
  });

  it("leaves out background-layer items and dates outside the grid", () => {
    const map = itemsByDate(
      [
        occ("sleep", "2026-10-12", [1380, 1860], { type_id: SLEEP_TYPE_ID }),
        occ("before", "2026-10-11", [60, 90]),
        occ("after", "2026-10-14", [60, 90]),
      ],
      dates,
      isSleep,
    );
    expect([...map.values()].flat()).toEqual([]);
    expect([...map.keys()]).toEqual(dates);
  });

  it("keeps every type when nothing is a background layer", () => {
    const map = itemsByDate([occ("sleep", "2026-10-12", [1380, 1860], { type_id: SLEEP_TYPE_ID })], dates);
    expect(map.get("2026-10-12")).toHaveLength(1);
  });
});

describe("cellLimit", () => {
  it("lists three items, or eight in a narrow window", () => {
    expect(cellLimit(false)).toBe(3);
    expect(cellLimit(true)).toBe(8);
  });
});

describe("loggedSleep", () => {
  const night = (id: string, date: string, actual?: [number, number]) =>
    occ(id, date, [1410, 1860], { type_id: SLEEP_TYPE_ID, actual: actual ? { start: actual[0], end: actual[1] } : null });

  it("is the length of the logged actual of the night filed under each date", () => {
    const map = loggedSleep(
      [night("a", "2026-10-12", [1430, 1845]), night("b", "2026-10-13"), night("c", "2026-10-14", [1440, 1920])],
      ["2026-10-12", "2026-10-13", "2026-10-14"],
      isSleep,
    );
    expect([...map]).toEqual([
      ["2026-10-12", 415],
      ["2026-10-14", 480],
    ]);
  });

  it("takes the longest logged night of a date, whatever the order, and keeps a 0 minute one", () => {
    const list = [night("short", "2026-10-12", [1400, 1500]), night("long", "2026-10-12", [1400, 1800]), night("zero", "2026-10-13", [1440, 1440])];
    expect([...loggedSleep(list, ["2026-10-12", "2026-10-13"], isSleep)]).toEqual([
      ["2026-10-12", 400],
      ["2026-10-13", 0],
    ]);
    expect(loggedSleep([...list].reverse(), ["2026-10-12", "2026-10-13"], isSleep).get("2026-10-12")).toBe(400);
  });

  it("ignores other types, dates outside the grid and a second night on a date", () => {
    const map = loggedSleep(
      [
        occ("x", "2026-10-12", [60, 120], { actual: { start: 60, end: 120 } }),
        night("old", "2026-10-11", [1400, 1800]),
        night("first", "2026-10-12", [1400, 1800]),
        night("second", "2026-10-12", [1400, 1500]),
      ],
      ["2026-10-12"],
      isSleep,
    );
    expect([...map]).toEqual([["2026-10-12", 400]]);
  });
});
