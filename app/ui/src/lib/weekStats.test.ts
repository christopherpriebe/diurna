import { describe, expect, it } from "vitest";
import { makeOccurrence } from "../test/fixtures";
import type { Occurrence } from "./api";
import { statRows, weekStats } from "./weekStats";

const WEEK = "2026-10-12";

const block = (id: string, date: string, planned: [number, number], actual?: [number, number]) =>
  makeOccurrence(id, date, planned, {
    type_id: "core/block",
    actual: actual ? { start: actual[0], end: actual[1] } : null,
  });

describe("weekStats", () => {
  it("counts only occurrences that start inside the week", () => {
    const stats = weekStats(
      [block("lookback", "2026-10-11", [540, 600]), block("in", "2026-10-18", [540, 600]), block("next", "2026-10-19", [540, 600])],
      WEEK,
    );
    expect(stats.blockCount).toBe(1);
    expect(stats.blockPlanned).toBe(60);
  });

  it("sums planned and done time of task blocks only", () => {
    const stats = weekStats(
      [
        block("a", "2026-10-13", [540, 660], [545, 650]),
        block("b", "2026-10-14", [840, 900]),
        makeOccurrence("event", "2026-10-14", [600, 660], { actual: { start: 600, end: 660 } }),
      ],
      WEEK,
    );
    expect(stats).toMatchObject({ blockCount: 2, blockPlanned: 180, blockDone: 105 });
  });

  it("counts a running block with its live span", () => {
    const timer = { itemId: "a", date: "2026-10-13", sinceMs: new Date(2026, 9, 13, 9, 0).getTime() };
    const nowMs = new Date(2026, 9, 13, 9, 30).getTime();
    const stats = weekStats([block("a", "2026-10-13", [540, 660])], WEEK, timer, nowMs);
    expect(stats.blockDone).toBe(30);
  });
});

describe("statRows", () => {
  const rows = (occurrences: Occurrence[]) => statRows(weekStats(occurrences, WEEK));

  it("writes task blocks as done over planned", () => {
    const [blocks] = rows([block("a", "2026-10-13", [540, 840], [540, 855])]);
    expect(blocks).toEqual({
      label: "Task blocks",
      value: "5h 15m / 5h",
      note: "5h 15m done of 5h planned",
    });
  });

  it("says none planned without blocks", () => {
    const [blocks] = rows([]);
    expect(blocks).toMatchObject({ value: "none planned", note: "None planned" });
  });
});

describe("todos in blocks", () => {
  const load = (date: string, linked_done: number, linked_open: number) => ({ date, linked_done, linked_open });

  it("counts done and linked leaves of the week's blocks only", () => {
    const stats = weekStats([], WEEK, null, 0, [load("2026-10-11", 9, 9), load("2026-10-13", 1, 2), load("2026-10-18", 3, 3), load("2026-10-19", 9, 9)]);
    expect(stats).toMatchObject({ todosDone: 4, todosLinked: 9 });
  });

  it("writes the row as done / linked, and leaves it out when nothing is linked", () => {
    const withTodos = weekStats([], WEEK, null, 0, [load("2026-10-13", 4, 5)]);
    expect(statRows(withTodos)[1]).toMatchObject({ label: "Todos in blocks", value: "4 / 9", note: "4 of 9 todos in blocks done" });
    expect(statRows(weekStats([], WEEK)).map((r) => r.label)).toEqual(["Task blocks"]);
  });
});
