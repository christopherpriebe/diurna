/**
 * The manifests of the demo's plugins, as `list_plugins` returns them: the
 * three built-ins (events and blocks, sleep, overhead) and the two demo-only
 * ones (a running planner, and a Geometry Dash plugin that keeps failing), with
 * their item types, extensions, settings and the `runs` table. The manifests
 * follow the real plugins' (`plugins/running`, `plugins/geometry-dash`,
 * `crates/diurna-builtin`); the commands that serve and check them are in
 * `pluginCommands`.
 *
 * @module
 */
import type { CollectionDef, FieldDef, FieldKind, Plugin } from "../lib/api";
import { GEOMETRY_LEVELS, GEOMETRY_MAX_LEVELS, type DemoState } from "./store";

/** A setting definition, as the backend declares settings (phase `both`). */
const setting = (key: string, label: string, kind: FieldKind): FieldDef => ({ key, label, kind, phase: "both" });

export const healthy = { state: "healthy", error: null, consecutive_failures: 0 } as const;

/** A number kind as the manifest declares it. */
const num = (unit: string | null, min: number | null, max: number | null, step: number | null = null): FieldKind => ({
  number: { unit, min, max, step },
});

/** The days the run days and the long-run day name, Monday first. */
const WEEKDAYS = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] as const;
/** The options of Geometry Dash's `practice_days`, Monday first. */
const WEEKDAY_LABELS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] as const;

/** The `runs` table of the demo's Geometry Dash plugin, as `plugins/geometry-dash` declares it (`rows::def`): the level is an entry of the level list; a row with no end is time on the level. */
const RUNS_KIND: FieldKind = {
  rows: {
    columns: [
      { key: "level", label: "Level", kind: { ref: GEOMETRY_LEVELS }, required: true, help: "A level of your level list. Add one from the picker." },
      { key: "start", label: "From", kind: { number: { unit: "%", min: 0, max: 100, step: null } }, required: false, help: "Where the run started. Empty is 0." },
      { key: "end", label: "To", kind: { number: { unit: "%", min: 0, max: 100, step: null } }, required: false, help: "Leave empty for time on the level with no run." },
      { key: "played", label: "Played", kind: { duration: { unit: null, min: null, max: 86_400, precision: "minutes" } }, required: false, help: "Time spent on this row. A level's time is the sum over its rows." },
    ],
    max_rows: null,
    unique: [],
  },
};

/** The settings of `plugins/running` (`settings.rs`): the run days, then the long-run day, increase, cutback, goal race, warm-up and cool-down. */
const RUNNING_SETTINGS: FieldDef[] = [
  { ...setting("run_days", "Run days", { choices: [...WEEKDAYS] }), help: "Default: tue, thu, sun. The long-run day is always a run day." },
  { ...setting("long_run_day", "Long-run day", { choice: [...WEEKDAYS] }), default: { choice: "sun" } },
  { ...setting("weekly_increase", "Weekly increase", num("%", 0, 50)), default: { number: 10 } },
  { ...setting("cutback_every", "Cutback every N weeks", num(null, 0, 52, 1)), help: "0 for never.", default: { number: 4 } },
  setting("goal_race", "Goal race date", "day"),
  { ...setting("warmup_minutes", "Warm-up on proposed runs", num("min", 0, 120, 1)), default: { number: 10 } },
  { ...setting("cooldown_minutes", "Cool-down on proposed runs", num("min", 0, 120, 1)), default: { number: 5 } },
];

/**
 * The demo's stand-in for a planner (see `ghosts`): not built in, it provides the Run
 * item type its ghost proposals create. Only the demo has it. Its manifest follows
 * `plugins/running` (settings, run fields, the `prep` extension, the history request),
 * under the id `demo-running` so the demo's ids stay apart from a real install's.
 */
const DEMO_RUNNING: Plugin = {
  id: "demo-running",
  name: "Running",
  version: "0.1.0",
  builtin: false,
  provides: {
    item_types: [
      {
        id: "demo-running/run",
        label: "Run",
        color: "#0C8F6E",
        layer: "block",
        default_minutes: 45,
        fields: [
          { key: "type", label: "Type", kind: { choice: ["easy", "tempo", "intervals", "long"] }, phase: "plan" },
          { key: "distance", label: "Distance", kind: num("km", 0, null), phase: "both" },
          { key: "pace", label: "Pace", kind: { duration: { unit: "/km", min: null, max: null, precision: "seconds" } }, phase: "both" },
          { key: "effort", label: "Effort", kind: num(null, 1, 10, 1), phase: "actual" },
        ],
      },
    ],
    extensions: [
      {
        id: "demo-running/prep",
        applies_to: ["demo-running/run"],
        fields: [
          { key: "warmup", label: "Warmup", kind: num("min", 0, 120, 1), phase: "plan" },
          { key: "cooldown", label: "Cooldown", kind: num("min", 0, 120, 1), phase: "plan" },
        ],
      },
    ],
    collections: [], commands: [], settings: RUNNING_SETTINGS,
  },
  hooks: ["timing", "plan", "check", "summarize"],
  reads: ["demo-running/run", "core-sleep/night", "core/event", "core/block"],
  reads_collections: [],
  permissions: [],
  health: healthy,
  enabled: true,
  call_micros: 4_000,
};

/** The settings of `plugins/geometry-dash` (`settings::defs`): the practice days and window declare no default (the plugin uses its own while they are unset). */
const GEOMETRY_SETTINGS: FieldDef[] = [
  {
    ...setting("practice_days", "Practice days", { choices: [...WEEKDAY_LABELS] }),
    help: "When unset the plugin practices on Tue, Thu, Sat. Choosing no day counts as unset.",
  },
  { ...setting("sessions_per_week", "Sessions per week", num(null, 1, 7, 1)), default: { number: 3 } },
  { ...setting("session_minutes", "Session length", num("min", 15, 180, 1)), default: { number: 45 } },
  { ...setting("current_level", "Current level", { ref: GEOMETRY_LEVELS }), help: "The level you are practicing. Default: the level of your latest session." },
  {
    ...setting("window_start", "Practice from", "time"),
    help: "Sessions are placed from this time. When unset: 16:00.",
  },
  {
    ...setting("window_end", "Practice until", "time"),
    help: "Sessions end by this time. When unset: 22:00.",
  },
  { ...setting("wind_down_minutes", "Quiet time before bedtime", num("min", 0, 240, 1)), default: { number: 60 } },
  { ...setting("max_in_a_row", "Warn after this many practice days in a row", num(null, 1, 7, 1)), default: { number: 3 } },
];

/** The `levels` collection of the demo's Geometry Dash plugin, as `plugins/geometry-dash` declares it (`collection::def`): a name (the title), a level ID (unique) and notes. */
const GEOMETRY_LEVELS_DEF: CollectionDef = {
  id: GEOMETRY_LEVELS,
  label: "Levels",
  fields: [
    { key: "name", label: "Name", kind: { text: { multiline: false } }, phase: "both" },
    { key: "level_id", label: "Level ID", kind: { number: { unit: null, min: 1, max: 1e12, step: 1 } }, phase: "both", help: "The ID shown in the game" },
    { key: "notes", label: "Notes", kind: { text: { multiline: true } }, phase: "both" },
  ],
  title: "name",
  unique: ["level_id"],
  max_entries: GEOMETRY_MAX_LEVELS,
};

/**
 * The demo's stand-in for a plugin that keeps failing: paused after three
 * failures in a row, so Settings → Plugins shows the degraded row (2e).
 * "Retry now" heals it.
 */
const DEMO_GEOMETRY: Plugin = {
  id: "demo-geometry",
  name: "Geometry Dash",
  version: "0.2.0",
  builtin: false,
  provides: {
    item_types: [
      {
        id: "demo-geometry/practice",
        label: "GD session",
        color: "#7048e8",
        layer: "block",
        default_minutes: 45,
        fields: [
          { key: "level", label: "Level", kind: { ref: GEOMETRY_LEVELS }, phase: "plan", help: "The level to practice, from your level list." },
          { key: "focus", label: "Focus", kind: { text: { multiline: true } }, phase: "plan" },
          {
            key: "runs",
            label: "Runs",
            kind: RUNS_KIND,
            phase: "actual",
            help: "One row per run, from where it started to where it ended. 0 to 100 completes the level. A row with only a level and a time is play time with no run.",
          },
        ],
      },
    ],
    extensions: [],
    settings: GEOMETRY_SETTINGS,
    collections: [GEOMETRY_LEVELS_DEF],
    commands: [
      { id: "set_current_level", label: "Make this the current level", keywords: ["level", "current", "practice"], target: "item" },
    ],
  },
  hooks: ["plan", "check", "summarize", "parse", "command", "validate"],
  reads: ["demo-geometry/practice", "core-sleep/night", "core/event", "core/block"],
  reads_collections: [],
  permissions: [],
  health: { state: "paused", error: "plan() out of fuel after 50 ms", consecutive_failures: 3 },
  enabled: true,
  call_micros: null,
};

/** The columns of the overhead presets setting, as `core-overhead` declares them. */
const PRESETS_KIND: FieldKind = {
  rows: {
    columns: [
      { key: "name", label: "Name", kind: { text: { multiline: false } }, required: true, help: "Type +name in quick add to use it. Names are not case-sensitive." },
      { key: "before", label: "Before", kind: "segments", required: false },
      { key: "after", label: "After", kind: "segments", required: false },
    ],
    max_rows: null,
    unique: ["name"],
  },
};

/** Whether an item type is a night: its layer is the background layer, as the app reads it (D52). */
export function isBackgroundType(typeId: string): boolean {
  return DEMO_PLUGINS.some((p) => p.provides.item_types.some((t) => t.id === typeId && t.layer === "background"));
}

/** The plugins, as `list_plugins` returns them: the built-in ones and the demo-only runner. */
export const DEMO_PLUGINS: Plugin[] = [
  {
    id: "core",
    name: "Events and blocks",
    version: "0.1.0",
    builtin: true,
    provides: {
      item_types: [
        { id: "core/event", label: "Event", color: "#3553F0", layer: "block", default_minutes: 60, fields: [] },
        {
          id: "core/block", label: "Task block", color: "#0C8F6E", layer: "block", default_minutes: 90,
          fields: [
            { key: "open", label: "Open for todos", kind: "flag", phase: "plan", help: "Diurna may fill this block with todos that have an estimate" },
          ],
        },
      ],
      extensions: [],
      collections: [], commands: [], settings: [],
    },
    hooks: [],
    reads: [],
    reads_collections: [],
    permissions: [],
    health: healthy,
    enabled: true,
    call_micros: 1000,
  },
  {
    id: "core-sleep",
    name: "Sleep",
    version: "0.1.0",
    builtin: true,
    provides: {
      item_types: [
        {
          id: "core-sleep/night",
          label: "Sleep",
          color: "#5A48C4",
          layer: "background",
          default_minutes: 480,
          fields: [
            { key: "quality", label: "Quality", kind: { choice: ["poor", "ok", "good"] }, phase: "actual" },
            { key: "wakeups", label: "Wakeups", kind: { number: { unit: null, min: 0, max: null, step: 1 } }, phase: "actual" },
          ],
        },
      ],
      extensions: [],
      collections: [], commands: [], settings: [
        { ...setting("bedtime", "Bedtime", "time"), default: { time: 1380 } },
        { ...setting("target", "Target", { duration: { unit: null, min: null, max: 86_400, precision: "minutes" } }), default: { duration: 28_800 } },
        setting("weekend-bedtime", "Weekend bedtime", "time"),
      ],
    },
    hooks: ["plan", "check", "summarize", "parse"],
    reads: ["core-sleep/night"],
    reads_collections: [],
    permissions: [],
    health: healthy,
    enabled: true,
    call_micros: 3000,
  },
  {
    id: "core-overhead",
    name: "Overhead",
    version: "0.1.0",
    builtin: true,
    provides: {
      item_types: [],
      extensions: [
        {
          id: "core-overhead/steps",
          applies_to: ["*"],
          fields: [
            { key: "before", label: "Before", kind: "segments", phase: "plan" },
            { key: "after", label: "After", kind: "segments", phase: "plan" },
          ],
        },
      ],
      collections: [], commands: [], settings: [setting("presets", "Presets", PRESETS_KIND)],
    },
    hooks: ["timing", "validate"],
    reads: [],
    reads_collections: [],
    permissions: [],
    health: healthy,
    enabled: true,
    call_micros: 1000,
  },
  DEMO_GEOMETRY,
  DEMO_RUNNING,
];

/** The plugins as `list_plugins` returns them now: the ones the user re-enabled are healthy again, installed ones are added, uninstalled ones gone, and the ones switched off say so. */
export function demoPlugins(state: Pick<DemoState, "healed" | "roster">): Plugin[] {
  const { roster } = state;
  return [...structuredClone(DEMO_PLUGINS).filter((p) => !roster.removed.includes(p.id)), ...structuredClone(roster.added)].map((p) => ({
    ...p,
    health: state.healed.includes(p.id) ? healthy : p.health,
    enabled: !roster.off.includes(p.id),
  }));
}
