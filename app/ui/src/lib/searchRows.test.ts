import { describe, expect, it } from "vitest";
import { itemHit, todoHit } from "../test/searchHits";
import { makeTodo } from "../test/todoFixtures";
import { groupRows, rowLabel, searchRow } from "./searchRows";

const TODAY = "2026-10-14";

describe("searchRow, items", () => {
  it("writes a one-off with its day, year and time range", () => {
    const row = searchRow(itemHit("Deep work", { start_min: 540, dur_min: 120, title_match: { start: 5, end: 9 } }), TODAY);
    expect(row.kind).toBe("item");
    expect(row.sub).toBe("Tue, Oct 13, 2026, 9–11am");
    expect(row.title).toEqual([
      { text: "Deep ", match: false },
      { text: "work", match: true },
    ]);
    expect(row.note).toBeNull();
  });

  it("writes an upcoming series with its rule and next occurrence", () => {
    const hit = itemHit("Run", { kind: { type: "series", rule: "daily", upcoming: true }, date: "2026-10-13" });
    expect(searchRow(hit, TODAY).sub).toBe("Every day, next Tue, Oct 13, 9–10am");
  });

  it("writes a finished series with its last occurrence", () => {
    const weekdays = itemHit("Run", { kind: { type: "series", rule: "weekdays", upcoming: false } });
    expect(searchRow(weekdays, TODAY).sub).toBe("Weekdays, last Tue, Oct 13, 9–10am");
    const weekly = itemHit("Run", { kind: { type: "series", rule: "weekly", upcoming: true } });
    expect(searchRow(weekly, TODAY).sub).toBe("Weekly, next Tue, Oct 13, 9–10am");
  });

  it("writes a day note like a one-off, on the day of the note", () => {
    const hit = itemHit("Run", { kind: { type: "day_note" }, date: "2026-10-15", start_min: 1380, dur_min: 90 });
    expect(searchRow(hit, TODAY).sub).toBe("Thu, Oct 15, 2026, 11pm–12:30am (Fri)");
  });

  it("highlights the note excerpt", () => {
    const hit = itemHit("Run", { note: { text: "…bring 🏃 water", highlight: { start: 9, end: 14 } } });
    expect(searchRow(hit, TODAY).note).toEqual([
      { text: "…bring 🏃 ", match: false },
      { text: "water", match: true },
    ]);
  });
});

describe("searchRow, todos", () => {
  it("writes an inbox todo", () => {
    const row = searchRow(todoHit("Book physio", { text_match: { start: 5, end: 11 } }), TODAY);
    expect(row.kind).toBe("todo");
    expect(row.sub).toBe("Todo, in inbox");
    expect(row.done).toBe(false);
    expect(row.title).toEqual([
      { text: "Book ", match: false },
      { text: "physio", match: true },
    ]);
  });

  it("writes a done todo that is linked to a block of this week", () => {
    const hit = todoHit("intro", {
      todo: makeTodo("intro", { text: "Essay: intro pass", done: true, link: { item_id: "essay", date: "2026-10-14" } }),
      block_title: "Essay draft",
      block_start_min: 840,
    });
    const row = searchRow(hit, TODAY);
    expect(row.sub).toBe("Todo, done, in Essay draft, Wed 2pm");
    expect(row.done).toBe(true);
  });

  it("names the date of a block outside the week", () => {
    const hit = todoHit("slides", {
      todo: makeTodo("slides", { text: "Slides", link: { item_id: "later", date: "2026-10-22" } }),
      block_title: "Review",
      block_start_min: 540,
    });
    expect(searchRow(hit, TODAY).sub).toBe("Todo, in Review, Thu Oct 22 9am");
  });
});

describe("rowLabel", () => {
  it("joins the plain title, the line under it and the note", () => {
    const hit = itemHit("Gym", { note: { text: "bring towel", highlight: { start: 6, end: 11 } } });
    expect(rowLabel(searchRow(hit, TODAY))).toBe("Gym, Tue, Oct 13, 2026, 9–10am, bring towel");
  });

  it("leaves out a missing note", () => {
    expect(rowLabel(searchRow(todoHit("Book physio"), TODAY))).toBe("Book physio, Todo, in inbox");
  });
});

describe("groupRows", () => {
  const rows = ["a", "b"].map((id) => searchRow(itemHit(id), TODAY)).concat(
    ["c"].map((id) => searchRow(todoHit(id), TODAY)),
    ["d"].map((id) => searchRow(itemHit(id), TODAY)),
  );

  it("splits the rows into runs of one kind, remembering where each run starts", () => {
    const groups = groupRows(rows);
    expect(groups.map((g) => [g.kind, g.start, g.rows.length])).toEqual([
      ["item", 0, 2],
      ["todo", 2, 1],
      ["item", 3, 1],
    ]);
  });

  it("gives no groups for no rows", () => {
    expect(groupRows([])).toEqual([]);
  });
});
