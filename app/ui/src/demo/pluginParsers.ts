/**
 * The demo's plugin parsers, which mirror the backend's rules (D55, D65,
 * `app/src-tauri/src/api/parsers.rs`). A plugin is asked only when the line
 * starts with one of its slash names. Like the backend, a paused or
 * switched-off plugin is not asked.
 *
 * - **Geometry Dash** (demo-only; `/gd`, `/practice` or its parse keyword
 *   `/level`) reads the rest as a GD session practising that level
 *   (`/level Bloodbath`). The demo plugin is paused until "Retry now" heals
 *   it, and then its commands appear.
 * - **Sleep** (`/sleep`, the built-in `core-sleep`, as `crates/diurna-builtin`
 *   `sleep.rs`): with no time typed it reads one night at the bedtime setting
 *   (the weekend bedtime when the night starts on a Friday or Saturday), as
 *   long as the length typed or else the target setting. A typed time leaves
 *   the core's reading alone.
 *
 * The plugin's command is in `runCommands.ts`.
 *
 * @module
 */
import type { Field, QuickReading } from "../lib/api";
import { entryTitle } from "../lib/collections";
import { type DateString, weekdayIndex } from "../lib/dates";
import { formatTime } from "../lib/time";
import { formatDuration } from "../lib/timeInput";
import { namesTime, typedLength } from "./quickLine";
import { demoPlugins } from "./pluginManifests";
import type { Entry } from "./slashTable";
import { type DemoState, GEOMETRY_LEVELS, GEOMETRY_PLUGIN } from "./store";

/** The id of the sleep plugin. */
const SLEEP_PLUGIN = "core-sleep";

/** Bedtime when the setting is unset: 23:00. */
const DEFAULT_BEDTIME = 1380;

/** Night length when the target is unset or zero: 8 hours, in minutes. */
const DEFAULT_TARGET = 480;

/** Bedtimes before noon are read as after midnight. */
const NOON = 720;

/** Minutes in a day. */
const DAY = 1440;

/** Weekday indexes (Monday is 0) of Friday and Saturday: nights that start on them use the weekend bedtime. */
const WEEKEND_NIGHTS: readonly number[] = [4, 5];

/** The score of every reading the core makes (the backend's `CORE_SCORE`). */
export const CORE_SCORE = 0.5;

/** The score of the demo plugin's reading. */
const PLUGIN_SCORE = 0.9;

/** A reading with the score it is merged by. */
export interface ScoredReading {
  /** Higher scores come first; the core's readings score {@link CORE_SCORE}. */
  score: number;
  /** The reading. */
  reading: QuickReading;
}

/** Whether the plugin `id` (the demo plugin by default) is asked at all: installed, on and not paused. */
export function pluginIsAsked(state: DemoState, id: string = GEOMETRY_PLUGIN): boolean {
  const plugin = demoPlugins(state).find((p) => p.id === id);
  return plugin !== undefined && plugin.enabled && plugin.health.state !== "paused";
}

/**
 * The plugins' readings of a line that starts with `entry`'s command (`rest` is the line after it), given the
 * readings `core` made of it. None unless the entry's plugin has a parser and is asked.
 */
export function pluginReadings(state: DemoState, entry: Entry, rest: string, core: readonly QuickReading[]): ScoredReading[] {
  const first = core[0];
  if (!first || !entry.parse || entry.target.kind !== "type" || !pluginIsAsked(state, entry.target.plugin)) return [];
  if (entry.target.plugin === SLEEP_PLUGIN) return sleepReadings(state, entry.target.typeId, rest, first);
  if (entry.target.plugin === GEOMETRY_PLUGIN) return geometryReadings(state, entry, first);
  return [];
}

/** A time setting of the sleep plugin in minutes since midnight, if it is set. */
function sleepTime(settings: readonly Field[], key: string): number | null {
  const value = settings.find((f) => f.key === key)?.value;
  return value && typeof value === "object" && "time" in value ? value.time : null;
}

/** The bedtime of the night that starts on `date`, in that date's minutes (past 1440 for one after midnight). */
function bedtimeOn(settings: readonly Field[], date: DateString): number {
  const weekend = WEEKEND_NIGHTS.includes(weekdayIndex(date)) ? sleepTime(settings, "weekend-bedtime") : null;
  const bedtime = weekend ?? sleepTime(settings, "bedtime") ?? DEFAULT_BEDTIME;
  return bedtime < NOON ? bedtime + DAY : bedtime;
}

/** The target night length in minutes: the setting, else 8 hours (also when it is zero). */
function sleepTarget(settings: readonly Field[]): number {
  const value = settings.find((f) => f.key === "target")?.value;
  const minutes = value && typeof value === "object" && "duration" in value ? Math.floor(value.duration / 60) : 0;
  return minutes > 0 ? minutes : DEFAULT_TARGET;
}

/** The sleep plugin's reading of `rest` (the line after the command) for the core's `first` reading, given the plugin's `settings`. */
function sleepReadings(state: DemoState, typeId: string, rest: string, first: QuickReading): ScoredReading[] {
  return bedtimeReading(state.settings[SLEEP_PLUGIN] ?? [], typeId, rest, first);
}

/**
 * The sleep plugin's `parse` hook (`Sleep::parse`, held to it by `sleep_parse_cases.json`): with no time typed, one
 * night at the bedtime of the night's date, as long as the typed length or the target. The score is
 * {@link PLUGIN_SCORE}, so Enter adds it rather than the core's 23:00 reading.
 */
export function bedtimeReading(settings: readonly Field[], typeId: string, rest: string, first: QuickReading): ScoredReading[] {
  if (namesTime(rest)) return [];
  const bedtime = bedtimeOn(settings, first.date);
  const typed = typedLength(rest);
  const length = typed ?? sleepTarget(settings);
  // A typed length is not "the target": say so only for the setting's value.
  const summary = `Bedtime ${formatTime(bedtime)}, ${formatDuration(length)}${typed === null ? " target" : ""}`;
  const reading: QuickReading = { ...first, type_id: typeId, start_min: bedtime, dur_min: length, plugin: SLEEP_PLUGIN, plan: [], summary };
  return [{ score: PLUGIN_SCORE, reading }];
}

/**
 * The Geometry Dash plugin's reading; the level is named by the words the core left once dates, times, lengths and
 * repeats were taken out (the title of its first reading).
 */
function geometryReadings(state: DemoState, entry: Entry, first: QuickReading): ScoredReading[] {
  if (entry.target.kind !== "type") return [];
  // With no words the core's title is the type's label: there is no level named.
  const name = first.title === entry.label ? "" : first.title.trim();
  const level = name || "next level";
  // The level is a ref to the level list: a level the list has, by title; otherwise the reading has no level to refer to.
  const found = (state.collections[GEOMETRY_LEVELS] ?? []).find((e) => entryTitle(e, { title: "name" }).toLowerCase() === level.toLowerCase());
  const reading: QuickReading = {
    ...first,
    type_id: entry.target.typeId,
    title: `Practise ${level}`,
    plugin: GEOMETRY_PLUGIN,
    plan: found ? [{ key: "level", value: { ref: found.key } }] : [],
    summary: `GD session: ${found ? entryTitle(found, { title: "name" }) : level}`,
  };
  return [{ score: PLUGIN_SCORE, reading }];
}

/** Core readings (each {@link CORE_SCORE}) and plugin readings in one list, best first; equal scores keep the core's first (the backend's `merge_readings`). */
export function mergeReadings(core: readonly QuickReading[], plugin: readonly ScoredReading[]): QuickReading[] {
  const all: ScoredReading[] = [...core.map((reading) => ({ score: CORE_SCORE, reading })), ...plugin];
  return all
    .map((entry, order) => ({ ...entry, order }))
    .sort((a, b) => b.score - a.score || a.order - b.order)
    .map((e) => e.reading);
}
