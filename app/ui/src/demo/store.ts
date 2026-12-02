/**
 * The mutable state behind the demo api and its seeding from the sample week.
 * The state is plain data so that a snapshot (for undo) is a `structuredClone`.
 *
 * @module
 */
import type { Entry, Field, Item, Plugin, PluginData, Span, Todo } from "../lib/api";
import type { DateString } from "../lib/dates";
import { localMidnightMs } from "../lib/running";
import { writeBlockOpen, writeField } from "./fieldValues";
import { OVERHEAD_PLUGIN, PRESETS_KEY, type Preset, presetsFromSettings, presetsValue } from "../lib/presets";
import { RUNNING_PLUGIN } from "./ghosts";
import { SEED_ITEMS, SEED_NIGHTS, SEED_NIGHT_FIELDS, SEED_NOTES, SEED_PRACTICE_FIELDS, SEED_PRESETS, SEED_RUN_FIELDS, SEED_TODOS, type OverheadStep, nightDate, seedDate } from "./weekSeed";

/** Type id of a night of sleep, as the sleep plugin declares it. */
export const NIGHT_TYPE_ID = "core-sleep/night";

/** Id of the demo's Geometry Dash plugin, whose practice items carry a table of runs. */
export const GEOMETRY_PLUGIN = "demo-geometry";

/** Id of the Geometry Dash plugin's collection of levels. */
export const GEOMETRY_LEVELS = `${GEOMETRY_PLUGIN}/levels`;

/** How many levels the collection holds at most (its manifest's `max_entries`). */
export const GEOMETRY_MAX_LEVELS = 5000;

/** The levels the demo starts with (keys are stable, like the backend's). */
const SEED_LEVELS: Entry[] = [
  { key: "lvl-bloodbath", fields: [{ key: "name", value: { text: "Bloodbath" } }, { key: "level_id", value: { number: 10565740 } }, { key: "notes", value: { text: "Wave section from 40%." } }] },
  { key: "lvl-deadlocked", fields: [{ key: "name", value: { text: "Deadlocked" } }, { key: "level_id", value: { number: 3979100 } }, { key: "notes", value: { text: "Timing is tight at the end." } }] },
  { key: "lvl-sonic-wave", fields: [{ key: "name", value: { text: "Sonic Wave" } }, { key: "notes", value: { text: "Slow the speed down when practicing." } }] },
];

/** The changes Settings made to the list of plugins. */
export interface PluginRoster {
  /** Plugins installed from a file. */
  added: Plugin[];
  /** Ids of the demo's own plugins that were uninstalled. */
  removed: string[];
  /** Ids of the plugins switched off. */
  off: string[];
}

/** Everything the demo api remembers. */
export interface DemoState {
  /** Stored items and series. */
  items: Item[];
  /** Logged actuals by {@link key}. */
  actuals: Record<string, Span>;
  /** Notes by {@link key}; `id@` is the item or series note. */
  notes: Record<string, string>;
  /** Todos, oldest first. */
  todos: Todo[];
  /** Skipped series days, as {@link key}s. */
  skips: string[];
  /** The blocks the user refused for a todo ("Not in this block"), as `todo|item|date`. */
  fillSkips: string[];
  /** The proposals the user dismissed, as `plugin/key`. */
  dismissed: string[];
  /** Plugin field values by {@link slotKey} (item, day or series level, plugin). */
  fields: Record<string, PluginData>;
  /** Plugin settings that were written, by plugin id. */
  settings: Record<string, Field[]>;
  /** Plugins the user re-enabled ("Retry now"): healthy again. */
  healed: string[];
  /** Plugins installed, uninstalled and switched off in Settings; not part of the calendar, so undo leaves it alone. */
  roster: PluginRoster;
  /** "Split todos longer than" in minutes, `null` for off; an app setting, so undo leaves it alone. */
  splitThreshold: number | null;
  /** The entries of the plugins' collections, by collection id, in the user's order. */
  collections: Record<string, Entry[]>;
  /** Counter for new ids. */
  counter: number;
}

/** The overhead presets in the demo's stored settings. */
export function storedPresets(state: DemoState): Preset[] {
  return presetsFromSettings(state.settings[OVERHEAD_PLUGIN] ?? []);
}

/** The key of an occurrence (`id@date`) or, with `null`, of the item's own note (`id@`). */
export function key(itemId: string, date: DateString | null): string {
  return `${itemId}@${date ?? ""}`;
}

/** Store the overhead steps of a seeded item as the overhead plugin's plan fields (series level). */
function seedOverhead(
  state: DemoState,
  itemId: string,
  before: readonly OverheadStep[] = [],
  after: readonly OverheadStep[] = [],
): void {
  const segments = (steps: readonly OverheadStep[]) => ({ segments: steps.map(([label, minutes]) => ({ label, minutes })) });
  if (before.length > 0) writeField(state, itemId, null, OVERHEAD_PLUGIN, "before", "plan", segments(before));
  if (after.length > 0) writeField(state, itemId, null, OVERHEAD_PLUGIN, "after", "plan", segments(after));
}

/** The state the preview starts with: the 2a sample week with its actuals, running timer, todos and notes. */
export function seedState(): DemoState {
  const state: DemoState = { items: [], actuals: {}, notes: {}, todos: [], skips: [], fillSkips: [], dismissed: [], fields: {}, settings: {}, healed: [], roster: { added: [], removed: [], off: [] }, splitThreshold: 90, collections: { [GEOMETRY_LEVELS]: structuredClone(SEED_LEVELS) }, counter: 0 };
  const byId = new Map(SEED_ITEMS.map((s) => [s.id, s]));
  for (const seed of SEED_ITEMS) {
    const date = seedDate(seed);
    state.items.push({
      id: seed.id,
      type_id: seed.type,
      title: seed.title,
      date,
      start_min: seed.plan[0],
      dur_min: seed.plan[1] - seed.plan[0],
      recur: seed.weekly ? "weekly" : null,
      until: null,
      source: null,
      running: seed.live && seed.actual
        ? { date, since_ms: localMidnightMs(date) + seed.actual[0] * 60_000 }
        : null,
      detached_from: null,
    });
    if (seed.actual && !seed.live) state.actuals[key(seed.id, date)] = { start: seed.actual[0], end: seed.actual[1] };
    seedOverhead(state, seed.id, seed.before, seed.after);
    if (seed.open) writeBlockOpen(state, seed.id);
    for (const phase of ["plan", "actual"] as const) {
      for (const f of SEED_PRACTICE_FIELDS[seed.id]?.[phase] ?? []) writeField(state, seed.id, null, GEOMETRY_PLUGIN, f.key, phase, f.value);
    }
    const run = SEED_RUN_FIELDS[seed.id];
    for (const phase of ["plan", "actual"] as const) {
      for (const f of run?.[phase] ?? []) writeField(state, seed.id, null, RUNNING_PLUGIN, f.key, phase, f.value);
    }
  }
  // Only the nights that were logged are stored items; the sleep plugin proposes the others (see `pluginState`).
  for (const night of SEED_NIGHTS.filter((n) => n.actual)) {
    const date = nightDate(night);
    state.items.push({
      id: night.id,
      type_id: NIGHT_TYPE_ID,
      title: "Sleep",
      date,
      start_min: night.plan[0],
      dur_min: night.plan[1] - night.plan[0],
      recur: null,
      until: null,
      source: null,
      running: null,
      detached_from: null,
    });
    if (night.actual) state.actuals[key(night.id, date)] = { start: night.actual[0], end: night.actual[1] };
    for (const f of SEED_NIGHT_FIELDS[night.id] ?? []) writeField(state, night.id, null, "core-sleep", f.key, "actual", f.value);
  }
  const presets = SEED_PRESETS.map((p) => ({
    name: p.name,
    before: p.before.map(([label, minutes]) => ({ label, minutes })),
    after: p.after.map(([label, minutes]) => ({ label, minutes })),
  }));
  state.settings[OVERHEAD_PLUGIN] = [{ key: PRESETS_KEY, value: presetsValue(presets) }];
  for (const note of SEED_NOTES) {
    const seed = byId.get(note.on);
    if (seed) state.notes[key(seed.id, null)] = note.body; // a one-off's note is the item's own
  }
  for (const todo of SEED_TODOS) {
    const seed = todo.on ? byId.get(todo.on) : undefined;
    state.todos.push({
      id: todo.id,
      text: todo.text,
      done: todo.done ?? false,
      link: seed ? { item_id: seed.id, date: todo.onDate ?? seedDate(seed) } : null,
      parent_id: todo.parent ?? null,
      due: todo.due ?? null,
      priority: todo.priority ?? null,
      estimate_min: todo.estimate ?? null,
      done_at: null,
    });
  }
  return state;
}
