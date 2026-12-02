/**
 * The design's 2a sample week (Mon Oct 12 to Sun Oct 18, 2026), transcribed
 * from `renderVals()` in `docs/design/DiurnaWeek.dc.html`. The items, their
 * overhead chains (what the overhead plugin would attach) and the nights of
 * sleep.
 *
 * @module
 */
import type { Field } from "../lib/api";
import type { DateString, Minutes } from "../lib/dates";
import { addDays } from "../lib/dates";
import { BLOCK_TYPE_ID } from "../lib/todos";

/** The Monday of the sample week. */
const SAMPLE_MONDAY: DateString = "2026-10-12";

/** One planned item of the sample week, as the design lists it. */
export interface SeedItem {
  /** Stable id. */
  id: string;
  /** Day of the week, Monday is 0. */
  day: number;
  /** Shown on the calendar. */
  title: string;
  /** `core/block` for work you do, `core/event` for things you attend, `demo-running/run` for the runs of the running plugin. */
  type: "core/block" | "core/event" | "demo-running/run" | "demo-geometry/practice";
  /** Planned start and end, minutes from midnight of the day (`end` may pass 1440). */
  plan: readonly [Minutes, Minutes];
  /** What happened, for items in the past. For the `live` item only the start counts: its end is the clock. */
  actual?: readonly [Minutes, Minutes];
  /** The item has a running timer that began at `actual[0]`. */
  live?: boolean;
  /** Overhead before the plan, in time order. */
  before?: readonly OverheadStep[];
  /** Overhead after the plan, in time order. */
  after?: readonly OverheadStep[];
  /** A task block that is open for todos (`core/block`'s `open` flag, at series level). */
  open?: boolean;
  /** The item is a series that repeats weekly from `day` on; the other items are one-offs. */
  weekly?: boolean;
}

/** One step of an overhead chain: its label and length in minutes. */
export type OverheadStep = readonly [label: string, minutes: number];

const GYM_BEFORE: readonly OverheadStep[] = [["Pack bag", 10], ["Commute", 20]];
const GYM_AFTER: readonly OverheadStep[] = [["Shower", 20], ["Commute", 20]];
const RUN_BEFORE: readonly OverheadStep[] = [["Warm-up", 10]];
const RUN_AFTER: readonly OverheadStep[] = [["Shower", 15]];
const commute = (minutes: number): readonly OverheadStep[] => [["Commute", minutes]];

const BLOCK = BLOCK_TYPE_ID;
const EVENT = "core/event";
const RUN = "demo-running/run";
const PRACTICE = "demo-geometry/practice";

/** The overhead presets of the sample: the chains the sample week's gym and run use. */
export const SEED_PRESETS: readonly { name: string; before: readonly OverheadStep[]; after: readonly OverheadStep[] }[] = [
  { name: "gym", before: GYM_BEFORE, after: GYM_AFTER },
  { name: "run", before: RUN_BEFORE, after: RUN_AFTER },
];

/** The values of the running plugin's fields on the sample runs (distance in km, pace in seconds per km). */
export const SEED_RUN_FIELDS: Readonly<Record<string, { plan: readonly Field[]; actual: readonly Field[] }>> = {
  "tue-run": {
    plan: [
      { key: "type", value: { choice: "easy" } },
      { key: "pace", value: { duration: 340 } },
      { key: "distance", value: { number: 6 } },
    ],
    actual: [
      { key: "pace", value: { duration: 332 } },
      { key: "distance", value: { number: 6.2 } },
      { key: "effort", value: { number: 4 } },
    ],
  },
  "thu-tempo": {
    plan: [
      { key: "type", value: { choice: "tempo" } },
      { key: "pace", value: { duration: 305 } },
      { key: "distance", value: { number: 7 } },
    ],
    actual: [],
  },
  "sat-long": {
    plan: [
      { key: "type", value: { choice: "long" } },
      { key: "pace", value: { duration: 360 } },
      { key: "distance", value: { number: 14 } },
    ],
    actual: [],
  },
};

/**
 * The fields of the Geometry Dash practice on Friday, as `plugins/geometry-dash` declares them: the planned level
 * (an entry of the level list) and focus, and the runs logged as a table (the level, start and end percentages, time
 * played; a row with only a level and a time is play time with no run), all of contract 0.2's kinds.
 */
export const SEED_PRACTICE_FIELDS: Readonly<Record<string, { plan: readonly Field[]; actual: readonly Field[] }>> = {
  "fri-gd": {
    plan: [
      { key: "level", value: { ref: "lvl-bloodbath" } },
      { key: "focus", value: { text: "Wave section from 40%.\nTry the slower route." } },
    ],
    actual: [
      {
        key: "runs",
        value: {
          rows: [
            { level: { ref: "lvl-bloodbath" }, start: { number: 0 }, end: { number: 52 }, played: { duration: 1500 } },
            { level: { ref: "lvl-bloodbath" }, start: { number: 40 }, end: { number: 71 }, played: { duration: 2400 } },
            { level: { ref: "lvl-deadlocked" }, start: { number: 0 }, end: { number: 28 } },
            { level: { ref: "lvl-sonic-wave" }, played: { duration: 900 } },
          ],
        },
      },
    ],
  },
};

/** The sleep quality and wake-ups logged for the nights that are over, by night id. */
export const SEED_NIGHT_FIELDS: Readonly<Record<string, readonly Field[]>> = {
  "night-sun": [{ key: "quality", value: { choice: "ok" } }, { key: "wakeups", value: { number: 2 } }],
  "night-mon": [{ key: "quality", value: { choice: "good" } }, { key: "wakeups", value: { number: 1 } }],
  "night-tue": [{ key: "quality", value: { choice: "poor" } }, { key: "wakeups", value: { number: 3 } }],
};

/** Every item of the sample week, in the design's order. */
export const SEED_ITEMS: readonly SeedItem[] = [
  { id: "mon-deep", day: 0, title: "Deep work", type: BLOCK, plan: [540, 660], actual: [550, 680] },
  { id: "mon-gym", day: 0, title: "Gym", type: BLOCK, plan: [1080, 1140], actual: [1085, 1150], before: GYM_BEFORE, after: GYM_AFTER },
  { id: "tue-run", day: 1, title: "Easy run · 6 km", type: RUN, plan: [450, 495], actual: [455, 500], before: RUN_BEFORE, after: RUN_AFTER },
  { id: "tue-deep", day: 1, title: "Deep work", type: BLOCK, plan: [540, 690], actual: [545, 660] },
  { id: "tue-lunch", day: 1, title: "Lunch with Maya", type: EVENT, plan: [750, 810], actual: [755, 825], before: commute(20), after: commute(20) },
  { id: "tue-review", day: 1, title: "Design review", type: EVENT, plan: [900, 960], actual: [905, 950] },
  { id: "wed-deep", day: 2, title: "Deep work", type: BLOCK, plan: [540, 660], actual: [545, 650] },
  { id: "wed-sam", day: 2, title: "1:1 with Sam", type: EVENT, plan: [780, 810], actual: [780, 815] },
  { id: "wed-essay", day: 2, title: "Essay draft", type: BLOCK, plan: [840, 960], actual: [842, 860], live: true },
  { id: "wed-gym", day: 2, title: "Gym", type: BLOCK, plan: [1080, 1140], before: GYM_BEFORE, after: GYM_AFTER },
  { id: "thu-flight", day: 3, title: "Early flight", type: EVENT, plan: [300, 345] },
  { id: "thu-tempo", day: 3, title: "Tempo run · 7 km", type: RUN, plan: [420, 470], before: RUN_BEFORE, after: RUN_AFTER },
  { id: "thu-dentist", day: 3, title: "Dentist", type: EVENT, plan: [600, 645], before: commute(25), after: commute(25) },
  { id: "thu-deep", day: 3, title: "Deep work", type: BLOCK, plan: [780, 900], open: true, weekly: true },
  { id: "thu-concert", day: 3, title: "Concert", type: EVENT, plan: [1290, 1410], before: commute(30), after: commute(40) },
  { id: "fri-deep", day: 4, title: "Deep work", type: BLOCK, plan: [540, 720], open: true, weekly: true },
  { id: "fri-lunch", day: 4, title: "Team lunch", type: EVENT, plan: [750, 810] },
  { id: "fri-gd", day: 4, title: "GD practice", type: PRACTICE, plan: [1200, 1260] },
  { id: "fri-tokyo", day: 4, title: "Call with Tokyo", type: EVENT, plan: [1410, 1455] },
  { id: "sat-long", day: 5, title: "Long run · 14 km", type: RUN, plan: [540, 630], before: RUN_BEFORE, after: [["Stretch", 15], ["Shower", 15]] },
  { id: "sat-climb", day: 5, title: "Climbing", type: BLOCK, plan: [900, 1020], before: commute(30), after: commute(30) },
  { id: "sat-dinner", day: 5, title: "Dinner at Ana's", type: EVENT, plan: [1200, 1350], after: commute(30) },
  { id: "sun-groceries", day: 6, title: "Groceries", type: EVENT, plan: [660, 720] },
  { id: "sun-review", day: 6, title: "Weekly review", type: BLOCK, plan: [1080, 1110] },
];

/** One night of sleep of the sample week, filed under the date it starts on. */
export interface SeedNight {
  /** Stable id. */
  id: string;
  /** Day of the week the night starts on, Monday is 0; `-1` is the Sunday before. */
  day: number;
  /** Planned bedtime and wake time, minutes from midnight of `day` (the wake time is past 1440; a bedtime may be 1440 or later). */
  plan: readonly [Minutes, Minutes];
  /** Logged bedtime and wake time, for the nights that are over. */
  actual?: readonly [Minutes, Minutes];
}

/**
 * The nights of the sample week and the Sunday before it (the store's lookback
 * day): bedtimes and wake times as in the design's sleep bands, 11:30pm to 7am
 * on weekdays and midnight to 8am before the weekend.
 */
export const SEED_NIGHTS: readonly SeedNight[] = [
  { id: "night-sun", day: -1, plan: [1410, 1860], actual: [1425, 1850] },
  { id: "night-mon", day: 0, plan: [1410, 1860], actual: [1430, 1845] },
  { id: "night-tue", day: 1, plan: [1410, 1860], actual: [1420, 1865] },
  { id: "night-wed", day: 2, plan: [1410, 1860] },
  { id: "night-thu", day: 3, plan: [1410, 1860] },
  { id: "night-fri", day: 4, plan: [1440, 1920] },
  { id: "night-sat", day: 5, plan: [1440, 1920] },
  { id: "night-sun2", day: 6, plan: [1410, 1860] },
];

/** The date of a {@link SeedItem}. */
export function seedDate(item: SeedItem): DateString {
  return addDays(SAMPLE_MONDAY, item.day);
}

/** The date a {@link SeedNight} is filed under. */
export function nightDate(night: SeedNight): DateString {
  return addDays(SAMPLE_MONDAY, night.day);
}

/** A todo of the sample, linked to a seeded item by id. */
export interface SeedTodo {
  id: string;
  text: string;
  /** Already completed; default open. */
  done?: boolean;
  /** Id of the {@link SeedItem} the todo hangs on; absent for the inbox. */
  on?: string;
  /** The occurrence it hangs on when that is not the item's own date, for a todo on a later day of a series. */
  onDate?: DateString;
  /** Id of the {@link SeedTodo} this one is a part of; the parent comes first in the list. */
  parent?: string;
  /** Due date, if any. */
  due?: DateString;
  /** Own priority; absent inherits. */
  priority?: "low" | "normal" | "high";
  /** Estimate in minutes. */
  estimate?: number;
}

/** The sidebar's lists: carried over, inbox, scheduled, and a done one for the panel. */
export const SEED_TODOS: readonly SeedTodo[] = [
  // Carried over (Tuesday's block is past); with an estimate it goes back into the pool and gets a new block.
  { id: "t-missed", text: "Finish the second section", on: "tue-deep", estimate: 30 },
  { id: "t-outline", text: "Outline the second section", done: true, on: "tue-deep" },
  { id: "t-sources", text: "Collect three sources", on: "tue-deep" },
  // Two hours with no parts: over the default 90 minute threshold, so it shows "Too long" and Split….
  { id: "t-passport", text: "Renew passport", estimate: 120 },
  { id: "t-ana", text: "Ask Ana what to bring on Saturday", estimate: 15 },
  // No estimate: the fill never places it, and the row says so.
  { id: "t-focus", text: "Block more deep work for next week" },
  { id: "t-physio", text: "Book physio follow-up", estimate: 20 },
  // Longer than any open block (the Deep work blocks are two and three hours): the fill reports it, and the sidebar offers "Add work time".
  { id: "t-offsite", text: "Plan the team offsite", due: "2026-10-20", estimate: 240 },
  { id: "t-essay", text: "Draft the intro paragraph", on: "wed-essay" },
  { id: "t-fri", text: "Send the outline to Maya", on: "fri-deep" },
  // Work already planned into next week's Deep work (the series repeats), which takes most of those blocks' room.
  { id: "t-slides", text: "Prepare the review slides", on: "thu-deep", onDate: "2026-10-22", estimate: 90 },
  { id: "t-agenda", text: "Write the offsite agenda", on: "fri-deep", onDate: "2026-10-23", estimate: 75 },
  // A three-level tree in the inbox, with a due date, a priority and estimates; its parts add up to more than the guess.
  { id: "t-report", text: "Write the quarterly report", due: "2026-10-16", priority: "high", estimate: 180 },
  { id: "t-report-draft", text: "Draft the sections", parent: "t-report", estimate: 120 },
  { id: "t-report-intro", text: "Intro and summary", parent: "t-report-draft", estimate: 45 },
  { id: "t-report-results", text: "Results", parent: "t-report-draft", estimate: 90 },
  { id: "t-report-figures", text: "Collect the figures", parent: "t-report" },
];

/** A note of the sample, on a one-off item. */
export interface SeedNote {
  /** Id of the {@link SeedItem}. */
  on: string;
  /** The note text. */
  body: string;
}

/** Notes shown in the panel and found by search. */
export const SEED_NOTES: readonly SeedNote[] = [
  { on: "tue-deep", body: "Second section of the essay: the argument about attention.\nStopped when Maya's lunch started." },
  { on: "tue-review", body: "Bring the onboarding mockups. Ask about the empty states." },
  { on: "thu-concert", body: "Doors at 8pm. Tickets are in the wallet app." },
  { on: "wed-essay", body: "Finish the intro, then the second section." },
];
