import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";
import type { Occurrence, Proposal } from "../lib/api";
import { weekDays } from "../lib/dates";
import { makeOccurrence as occ } from "../test/fixtures";
import type { PluginView } from "../state/plugins";
import { WeekGrid } from "./WeekGrid";

const DAYS = weekDays("2026-10-12");
const SLEEP = "core-sleep/night";
const NOW = new Date(2026, 9, 14, 14, 20, 0);

const night = (date: string, planned: [number, number], actual?: [number, number]): Occurrence =>
  occ(`n-${date}`, date, planned, {
    type_id: SLEEP,
    title: "Sleep",
    actual: actual ? { start: actual[0], end: actual[1] } : null,
  });

const standing = (date: string, planned: [number, number]): Proposal => ({
  plugin: "core-sleep",
  key: `sleep:${date}`,
  context_id: `proposal:core-sleep:sleep:${date}`,
  type_id: SLEEP,
  title: "Sleep",
  date,
  planned: { start: planned[0], end: planned[1] },
  plan: [],
  reason: "Your usual bedtime",
  mode: "standing",
  stale: false,
});

function view(proposals: Proposal[] = []): PluginView {
  return {
    state: () => {
      throw new Error("not used by the grid");
    },
    occupancy: () => new Map(),
    proposals: () => proposals,
    ghosts: () => new Map(),
    applyResult: () => {},
    refresh: async () => {},
    staleGhosts: () => 0,
    isBackground: (typeId) => typeId === SLEEP,
    warnings: () => [],
    dayWarnings: () => [],
    pluginWarnings: () => [],
  };
}

function renderGrid(occurrences: Occurrence[], proposals: Proposal[] = []) {
  return render(() => (
    <WeekGrid
      days={DAYS}
      selected="2026-10-14"
      onSelectDay={() => {}}
      occurrences={occurrences}
      clock={() => NOW}
      onSelect={() => {}}
      plugins={view(proposals)}
    />
  ));
}

const MON = "Monday, October 12";
const TUE = "Tuesday, October 13";

/** The labels of the plan bands drawn in a column, top to bottom. */
function labels(name: string): string[] {
  const column = screen.getByRole("group", { name });
  return [...column.querySelectorAll("[data-testid=sleep-band] .wk-sleep-label")].map((l) => l.textContent ?? "");
}

/** The labels of the logged fills of a column. */
function loggedLabels(name: string): string[] {
  const column = screen.getByRole("group", { name });
  return [...column.querySelectorAll("[data-testid=sleep-logged] .wk-sleep-label")].map((l) => l.textContent ?? "");
}

/** How many bed rules and wake rules a column draws on its plan bands and logged fills. */
function rules(name: string): { bed: number; wake: number } {
  const column = screen.getByRole("group", { name });
  const count = (selector: string) => column.querySelectorAll(selector).length;
  return {
    bed: count(".wk-sleep--bed, .wk-sleep-logged--bed"),
    wake: count(".wk-sleep--wake, .wk-sleep-logged--wake"),
  };
}

/** The night of a bedtime `start` and eight hours of sleep. */
const span = (start: number): [number, number] => [start, start + 480];

describe("<WeekGrid/> a bedtime around midnight", () => {
  // 1439 is 11:59pm, 1440 is 12am, 1441 is 12:01am, all in the frame of the evening the night starts.
  const cases: [string, number, string, string][] = [
    ["11:59pm", 1439, "bed 11:59pm", "wake 7:59am"],
    ["12am", 1440, "bed 12am", "wake 8am"],
    ["12:01am", 1441, "bed 12:01am", "wake 8:01am"],
  ];

  describe.each(cases)("%s", (_name, start, bed, wake) => {
    it("a stored night: the bed label in the evening column, the wake label in the next", () => {
      renderGrid([night("2026-10-12", span(start))]);
      expect(labels(MON)).toEqual([bed]);
      expect(labels(TUE)).toEqual([wake]);
      expect(rules(MON)).toEqual({ bed: 1, wake: 0 });
      expect(rules(TUE)).toEqual({ bed: 0, wake: 1 });
    });

    it("a standing proposal", () => {
      renderGrid([], [standing("2026-10-12", span(start))]);
      expect(labels(MON)).toEqual([bed]);
      expect(labels(TUE)).toEqual([wake]);
      expect(rules(MON)).toEqual({ bed: 1, wake: 0 });
      expect(rules(TUE)).toEqual({ bed: 0, wake: 1 });
    });

    it("a night logged at the same times: the logged fill carries one bed rule and one wake rule", () => {
      renderGrid([night("2026-10-12", span(start), span(start))]);
      expect(labels(MON)).toEqual([]);
      expect(labels(TUE)).toEqual([]);
      expect(loggedLabels(MON)).toEqual([bed]);
      expect(loggedLabels(TUE)).toEqual([wake]);
      expect(rules(MON)).toEqual({ bed: 1, wake: 0 });
      expect(rules(TUE)).toEqual({ bed: 0, wake: 1 });
    });
  });

  it("a plan at 11pm logged from exactly 12am: the real bedtime is the evening column's, the wake time the next", () => {
    renderGrid([night("2026-10-12", span(1380), span(1440))]);
    expect(loggedLabels(MON)).toEqual(["bed 12am"]);
    expect(loggedLabels(TUE)).toEqual(["wake 8am"]);
    expect(rules(MON)).toEqual({ bed: 1, wake: 0 });
    expect(rules(TUE)).toEqual({ bed: 0, wake: 1 });
  });

  it("a night filed under the morning it starts on (12am Tuesday as 0..480 dated the 13th) keeps its bedtime in the evening column", () => {
    // Editing a night's start to 12am once stored it like this; the evening column owns the bedtime all the same.
    renderGrid([night("2026-10-13", span(0))]);
    expect(labels(MON)).toEqual(["bed 12am"]);
    expect(labels(TUE)).toEqual(["wake 8am"]);
    expect(rules(MON)).toEqual({ bed: 1, wake: 0 });
    expect(rules(TUE)).toEqual({ bed: 0, wake: 1 });
  });

  it("the same for a standing proposal and for a logged night", () => {
    const { unmount } = renderGrid([], [standing("2026-10-13", span(0))]);
    expect(labels(MON)).toEqual(["bed 12am"]);
    expect(labels(TUE)).toEqual(["wake 8am"]);
    unmount();
    renderGrid([night("2026-10-13", span(0), span(0))]);
    expect(loggedLabels(MON)).toEqual(["bed 12am"]);
    expect(loggedLabels(TUE)).toEqual(["wake 8am"]);
    expect(rules(TUE)).toEqual({ bed: 0, wake: 1 });
  });

  it("a bedtime past the hour after midnight is labelled in the column it falls in (2am Tuesday filed under Monday)", () => {
    renderGrid([night("2026-10-12", span(1560))]);
    expect(labels(MON)).toEqual([]);
    expect(labels(TUE)).toEqual(["bed 2am"]);
    expect(rules(TUE)).toEqual({ bed: 1, wake: 1 });
  });

  it("a night dated the day after the last column at 12am has its bedtime at the bottom of the last column", () => {
    // Sunday the 18th is the last column; the night dated Monday the 19th at 0..480 begins at its bottom.
    renderGrid([night("2026-10-19", span(0))]);
    expect(labels("Sunday, October 18")).toEqual(["bed 12am"]);
    expect(rules("Sunday, October 18")).toEqual({ bed: 1, wake: 0 });
    expect(labels(MON)).toEqual([]);
  });

  it("a night dated the day before the first column with a 2am bedtime is labelled in the first column", () => {
    renderGrid([night("2026-10-11", span(1560))]);
    expect(labels(MON)).toEqual(["bed 2am"]);
    expect(rules(MON)).toEqual({ bed: 1, wake: 1 });
  });

  it("a night dated the first day at 12am shows only its wake time in the first column", () => {
    // Its bedtime is the previous column's, which is not shown.
    renderGrid([night("2026-10-12", span(0))]);
    expect(labels(MON)).toEqual(["wake 8am"]);
    expect(rules(MON)).toEqual({ bed: 0, wake: 1 });
  });

  it("a logged night whose plan is in another column still draws its logged bedtime", () => {
    // Planned 2am to 10am Tuesday (filed under Monday), logged from 11pm Monday: Monday has the logged fill and its bed rule.
    renderGrid([night("2026-10-12", [1560, 2040], [1380, 1860])]);
    expect(loggedLabels(MON)).toEqual(["bed 11pm"]);
    expect(rules(MON)).toEqual({ bed: 1, wake: 0 });
    expect(loggedLabels(TUE)).toEqual(["wake 7am"]);
    expect(rules(TUE)).toEqual({ bed: 0, wake: 1 });
  });

  it("a logged-only column is not continued: its band starts at the real bedtime", () => {
    // Planned 2am Tuesday (filed under Monday), logged from 11pm Monday: Monday draws only the logged fill, and the logged bedtime is its own.
    renderGrid([night("2026-10-12", [1560, 2040], [1380, 1860])]);
    const band = screen.getByRole("group", { name: MON }).querySelector("[data-testid=sleep-band]");
    expect(band?.getAttribute("aria-label")).not.toMatch(/, continued$/);
  });
});
