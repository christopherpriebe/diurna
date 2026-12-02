import { describe, expect, it } from "vitest";
import type { Occurrence } from "./api";
import { makeOccurrence } from "../test/fixtures";
import { itemLabel } from "./itemLabel";

const base: Occurrence = makeOccurrence("a", "2026-10-13", [540, 660], { title: "Deep work" });

describe("itemLabel", () => {
  it("names title, day, planned range", () => {
    expect(itemLabel(base)).toBe("Deep work, Tue 9–11am, planned");
  });

  it("adds the actual when logged", () => {
    expect(itemLabel({ ...base, actual: { start: 545, end: 680 } })).toBe(
      "Deep work, Tue 9–11am, planned, actual 9:05–11:20am",
    );
  });

  it("marks a tail in a later column", () => {
    const sleep = { ...base, title: "Sleep", planned: { start: 1410, end: 1860 } };
    expect(itemLabel(sleep, true)).toBe("Sleep, Tue 11:30pm–7am (Wed), planned, continued");
  });

  it("ends with the elapsed time of a running item", () => {
    expect(itemLabel({ ...base, actual: { start: 545, end: 620 } }, false, "1h 15m")).toBe(
      "Deep work, Tue 9–11am, planned, actual 9:05–10:20am, live 1h 15m",
    );
  });
});
