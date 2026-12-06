import { describe, expect, it } from "vitest";
import { itemHit, todoHit } from "../test/searchHits";
import { makeTodo } from "../test/todoFixtures";
import type { Proposal } from "./api";
import { groupRows, matchProposals, proposalRow, rowLabel, searchRow } from "./searchRows";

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

describe("searchRow, actual", () => {
  it("carries the hit's has_actual for an item and is false for a todo", () => {
    expect(searchRow(itemHit("Gym", { has_actual: true }), TODAY).actual).toBe(true);
    expect(searchRow(itemHit("Gym"), TODAY).actual).toBe(false);
    expect(searchRow(todoHit("Book physio"), TODAY).actual).toBe(false);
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

  it("says that the occurrence has an actual, before the note", () => {
    const hit = itemHit("Gym", { has_actual: true, note: { text: "bring towel", highlight: { start: 6, end: 11 } } });
    expect(rowLabel(searchRow(hit, TODAY))).toBe("Gym, Tue, Oct 13, 2026, 9–10am, actual logged, bring towel");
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

describe("matchProposals (D114)", () => {
  const proposal = (key: string, title: string, extra: Partial<Proposal> = {}): Proposal => ({
    plugin: "running",
    key,
    context_id: `proposal:running:${key}`,
    type_id: "running/run",
    title,
    date: "2026-10-17",
    planned: { start: 540, end: 600 },
    plan: [],
    reason: "because",
    mode: "ghost",
    stale: false,
    ...extra,
  });
  const long = proposal("long", "Long run · 14 km");
  const tempo = proposal("tempo", "Tempo run · 8 km", { date: "2026-10-16", planned: { start: 450, end: 500 } });

  it("finds proposals whose title holds every word of the query, in any case", () => {
    expect(matchProposals([long, tempo], "LONG").map((m) => m.proposal.key)).toEqual(["long"]);
    expect(matchProposals([long, tempo], "run 14").map((m) => m.proposal.key)).toEqual(["long"]);
  });

  it("lists them in time order, not in the order given", () => {
    expect(matchProposals([long, tempo], "run").map((m) => m.proposal.key)).toEqual(["tempo", "long"]);
  });

  it("finds nothing for an empty query or one character, as commands do", () => {
    expect(matchProposals([long], "")).toEqual([]);
    expect(matchProposals([long], "  ")).toEqual([]);
    expect(matchProposals([long], "l")).toEqual([]);
    expect(matchProposals([long], "xyz")).toEqual([]);
  });

  it("marks the match in the title", () => {
    expect(matchProposals([long], "long")[0]?.title).toEqual([
      { text: "Long", match: true },
      { text: " run · 14 km", match: false },
    ]);
  });
});

describe("proposalRow (D114)", () => {
  const long: Proposal = {
    plugin: "running",
    key: "long",
    context_id: "proposal:running:long",
    type_id: "running/run",
    title: "Long run · 14 km",
    date: "2026-10-17",
    planned: { start: 540, end: 660 },
    plan: [],
    reason: "because",
    mode: "ghost",
    stale: false,
  };

  it("writes the weekday and start of a proposal in this week, after the word Proposal", () => {
    const row = proposalRow({ proposal: long, title: [{ text: long.title, match: false }] }, TODAY);
    expect(row.kind).toBe("proposal");
    expect(row.sub).toBe("Proposal · Sat 9am");
    expect(row.actual).toBe(false);
    expect(row.done).toBe(false);
    expect(row.note).toBeNull();
  });

  it("adds the date outside the week of today, and says a stale proposal is stale", () => {
    const later = { ...long, date: "2026-10-24", stale: true };
    expect(proposalRow({ proposal: later, title: [] }, TODAY).sub).toBe("Proposal · stale · Sat Oct 24 9am");
  });

  it("has the word Proposal in its accessible name", () => {
    const row = proposalRow({ proposal: long, title: [{ text: long.title, match: false }] }, TODAY);
    expect(rowLabel(row)).toBe("Long run · 14 km, Proposal · Sat 9am");
  });

  it("is a group of its own among the rows", () => {
    const rows = [searchRow(itemHit("a"), TODAY), proposalRow({ proposal: long, title: [] }, TODAY)];
    expect(groupRows(rows).map((g) => g.kind)).toEqual(["item", "proposal"]);
  });
});
