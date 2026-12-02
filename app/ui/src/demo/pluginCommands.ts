/**
 * Stubs for the plugin commands of the demo api: the plugins as the backend
 * lists them (their manifests are in `pluginManifests`), their overhead, sleep
 * warnings and occupancy for the sample week (see `pluginState`; the proposal
 * commands are in `proposalCommands`), and fields and settings kept in the demo
 * state (so undo covers them; see `fieldValues`), checked against the manifests
 * for the things the panel's inline errors need: number bounds, choice options,
 * the rows tables and the validators of Geometry Dash runs and overhead presets
 * (settings are checked against their manifest the same way). Enough for
 * screens that list plugins or read and write plugin values to render in a
 * plain browser.
 *
 * @module
 */
import {
  type Api,
  ApiError,
  type CellValue,
  type FieldDef,
  type FieldValue,
  type LogLine,
  type Plugin,
  type PluginsUpdate,
  type Problem,
  type RowValue,
  type UnloadedList,
} from "../lib/api";
import { kindHolds, kindName, multiChoicesOf, rowsSpecOf } from "../lib/fieldKinds";
import { valueProblem } from "../lib/fieldInput";
import { rowsProblems } from "../lib/rows";
import { OVERHEAD_PLUGIN } from "../lib/presets";
import { missingRef } from "./collectionCommands";
import type { DemoContext } from "./context";
import { type DemoState, GEOMETRY_PLUGIN } from "./store";
import { DEMO_PLUGINS, demoPlugins, healthy } from "./pluginManifests";
import { clearField, hasField, mergedFields, seriesFields, upsert, writeField } from "./fieldValues";
import type { PluginFeed } from "./pluginFeed";

type PluginApi = Pick<
  Api,
  | "listPlugins" | "pluginState" | "reEnablePlugin" | "setVisibleWindow"
  | "installPlugin" | "uninstallPlugin" | "setPluginEnabled" | "pluginLogs" | "unloadedPlugins"
  | "pluginFields" | "setPluginField" | "clearPluginField" | "pluginSettings" | "setPluginSetting" | "clearPluginSetting"
>;

/** A time on the demo's day (14 October 2026), local, for the made-up logs. */
const at = (h: number, m: number, s: number) => new Date(2026, 9, 14, h, m, s).getTime();

/** What the made-up paused plugin logged and how its calls failed (the host keeps the last 200 lines). */
const GEOMETRY_LOG: LogLine[] = [
  { seq: 1, level: "info", message: "planning from 4 items", at_ms: at(14, 17, 9), hook: null, paused: false },
  { seq: 2, level: "warn", message: "plan() out of fuel after 50 ms", at_ms: at(14, 17, 10), hook: "plan", paused: false },
  { seq: 3, level: "warn", message: "plan() out of fuel after 50 ms", at_ms: at(14, 18, 2), hook: "plan", paused: false },
  { seq: 4, level: "error", message: "plan() out of fuel after 50 ms", at_ms: at(14, 18, 41), hook: "plan", paused: true },
];

/** The logs of the made-up plugins, by id. */
const DEMO_LOGS: Record<string, LogLine[]> = { "demo-geometry": GEOMETRY_LOG };

/** A made-up file the plugins folder holds but the host could not load. */
const DEMO_UNLOADED: UnloadedList = {
  folder: "/Users/demo/Library/Application Support/app.diurna/plugins",
  files: [{ file: "legacy-timer.wasm", kind: "broken", id: null, reason: "not a valid WASM component: unexpected end-of-file (at offset 0x4)" }],
};

/** The id and name a made-up plugin gets from the name of its file (`/x/hello-world.wasm`: `hello-world`, "Hello world"). */
function pluginFromFile(path: string): Plugin {
  const stem = (path.split(/[\\/]/).pop() ?? "").replace(/\.wasm$/, "");
  const id = stem.toLowerCase().replace(/[^a-z0-9_-]+/g, "-");
  const words = id.replace(/[-_]+/g, " ").trim();
  return {
    ...structuredClone(healthyPlugin),
    id,
    name: words.charAt(0).toUpperCase() + words.slice(1),
  };
}

/** What every installed made-up plugin starts as: no item types or settings, nothing read. */
const healthyPlugin: Plugin = {
  id: "",
  name: "",
  version: "0.1.0",
  builtin: false,
  provides: { item_types: [], extensions: [], settings: [], collections: [], commands: [] },
  hooks: [],
  reads: [],
  reads_collections: [],
  permissions: [],
  health: healthy,
  enabled: true,
  call_micros: null,
};

/** The field `key` of `plugin`, anywhere in its manifest, or an `invalid` error. */
function fieldDef(plugin: Plugin, key: string): FieldDef {
  const all = [
    ...plugin.provides.item_types.flatMap((t) => t.fields),
    ...plugin.provides.extensions.flatMap((e) => e.fields),
  ];
  const def = all.find((f) => f.key === key);
  if (!def) throw new ApiError("invalid", `plugin ${plugin.id} has no field ${key}`);
  return def;
}

/** The demo's stand-in for `core-overhead`'s validator: a preset needs a name, without spaces around it, other than the reserved `todos` and different from the others' without regard to case. */
function presetNameProblems(rows: readonly RowValue[]): Problem[] {
  const seen = new Set<string>();
  return rows.flatMap((row, i): Problem[] => {
    const name = row.name;
    if (!name || !("text" in name)) return [];
    const problem = (message: string): Problem[] => [{ row: i, column: "name", field: null, message }];
    if (name.text.trim() === "") return problem("Give the preset a name.");
    if (name.text.trim() !== name.text) return problem("Remove the spaces around the name.");
    const key = name.text.toLowerCase();
    if (key === "todos") return problem("+todos is reserved: it opens a block for todos. Pick another name.");
    if (seen.has(key)) return problem(`There is already a preset called "${name.text}" (names ignore case).`);
    seen.add(key);
    return [];
  });
}

/** What the demo's stand-ins for the `validate` hooks find wrong with a value of `plugin`, as the real plugins do: a Geometry Dash run that ends before it starts or has a start and no end, an overhead preset with a bad name. */
function pluginValidator(plugin: string, def: FieldDef, value: FieldValue): Problem[] {
  if (plugin === OVERHEAD_PLUGIN && "rows" in value && def.key === "presets") return presetNameProblems(value.rows);
  if (plugin !== GEOMETRY_PLUGIN || !("rows" in value) || def.key !== "runs") return [];
  const number = (cell: CellValue | undefined): number | null => (cell && "number" in cell ? cell.number : null);
  return value.rows.flatMap((row, i): Problem[] => {
    const [from, to] = [number(row.start), number(row.end)];
    if (from !== null && to !== null && to < from) return [{ row: i, column: "end", field: null, message: "A run can't end before it starts." }];
    if (from !== null && to === null) return [{ row: i, column: "end", field: null, message: "Fill in where the run ended, or clear From for time with no run." }];
    return [];
  });
}

/** The error of a refused value: its message in words, with the `problems` that name a row and column. */
function refusal(def: FieldDef, problems: readonly Problem[]): ApiError {
  const words = problems.map((p) => {
    const where = p.row === null ? "" : `, row ${p.row + 1}${p.column ? `, ${p.column}` : ""}`;
    return `${def.key}${where}: ${p.message}`;
  });
  return new ApiError("invalid", words.join("; "), problems);
}

/**
 * Check a value written to field or setting `def` of `plugin` the way the backend does and return the form to store:
 * the kind must be the declared one, bounds and options hold, a table passes the SDK's rows checks and then the plugin's
 * validator, and `choices` are put in declared order.
 */
function acceptValue(state: DemoState, plugin: string, def: FieldDef, value: FieldValue, previous?: FieldValue | null): FieldValue {
  if (!kindHolds(def.kind, value)) {
    throw new ApiError("invalid", `invalid value for \`${def.key}\`: expected a ${kindName(def.kind)} value, found ${Object.keys(value)[0]}`);
  }
  const problem = valueProblem(def, value);
  if (problem) throw new ApiError("invalid", problem);
  const gone = missingRef(state, def, value, previous);
  if (gone) throw gone.row === null ? new ApiError("invalid", `invalid value for \`${def.key}\`: ${gone.message}`) : refusal(def, [gone]);
  const spec = rowsSpecOf(def.kind);
  if (spec && "rows" in value) {
    const found = rowsProblems(spec, value.rows);
    if (found.length > 0) throw refusal(def, found);
    const asked = pluginValidator(plugin, def, value);
    if (asked.length > 0) throw refusal(def, asked);
  }
  const options = multiChoicesOf(def.kind);
  if ("choices" in value && options.length > 0) return { choices: options.filter((o) => value.choices.includes(o)) };
  return value;
}

/** The plugin commands over the demo state; `pluginState` and `setVisibleWindow` go through `feed`, which follows the items of the demo. */
export function pluginCommands(ctx: DemoContext, feed: PluginFeed): PluginApi {
  const { state } = ctx;
  /** The plugin with `id`, or a `not_found` error. */
  const requirePlugin = (id: string): Plugin => {
    const plugin = demoPlugins(state).find((p) => p.id === id);
    if (!plugin) throw new ApiError("not_found", `no plugin ${id}`);
    return plugin;
  };

  return {
    listPlugins: async () => demoPlugins(state),
    pluginState: async (): Promise<PluginsUpdate> => feed.state(),
    reEnablePlugin: async (id) => {
      requirePlugin(id);
      if (!state.healed.includes(id)) state.healed.push(id);
    },
    // Managing plugins is not an edit of the calendar: no undo step, and an undo leaves the roster alone.
    installPlugin: async (path) => {
      if (!/^([\\/]|[A-Za-z]:[\\\\/])/.test(path)) throw new ApiError("invalid", `${JSON.stringify(path)} is not an absolute path`);
      if (!path.endsWith(".wasm")) throw new ApiError("invalid", "not a valid plugin: not a valid WASM component: expected a .wasm file");
      const made = pluginFromFile(path);
      const before = demoPlugins(state).find((p) => p.id === made.id);
      if (before?.builtin) throw new ApiError("invalid", `\`${made.id}\` is a built-in plugin and can't be replaced`);
      if (before) state.roster.added = state.roster.added.filter((p) => p.id !== made.id);
      state.roster.added.push(made);
      state.roster.removed = state.roster.removed.filter((id) => id !== made.id);
      feed.settle();
      return { plugin: demoPlugins(state).find((p) => p.id === made.id) ?? made, replaced: before?.version ?? null };
    },
    uninstallPlugin: async (id) => {
      const plugin = requirePlugin(id);
      if (plugin.builtin) throw new ApiError("invalid", `\`${id}\` is a built-in plugin and can't be uninstalled`);
      state.roster.added = state.roster.added.filter((p) => p.id !== id);
      if (DEMO_PLUGINS.some((p) => p.id === id)) state.roster.removed.push(id);
      state.roster.off = state.roster.off.filter((off) => off !== id);
      feed.settle();
    },
    setPluginEnabled: async (id, enabled) => {
      requirePlugin(id);
      state.roster.off = state.roster.off.filter((off) => off !== id);
      if (!enabled) state.roster.off.push(id);
      feed.settle();
    },
    pluginLogs: async (id) => {
      requirePlugin(id);
      return structuredClone(DEMO_LOGS[id] ?? []);
    },
    unloadedPlugins: async () => structuredClone(DEMO_UNLOADED),
    setVisibleWindow: async (from, to) => feed.setWindow(from, to),
    // Per plugin, the series-level values (written with a `null` date) with the day's values over them, like the backend.
    pluginFields: async (itemId, date) => (date === null ? seriesFields(state, itemId) : mergedFields(state, itemId, date)),
    setPluginField: async ({ item_id: itemId, date, plugin: id, key, phase }, value) => {
      const plugin = requirePlugin(id);
      const item = ctx.item(itemId);
      const def = fieldDef(plugin, key);
      const held = (date === null ? seriesFields(state, itemId) : mergedFields(state, itemId, date)).find((d) => d.plugin === id);
      const previous = (phase === "actual" ? held?.actual : held?.plan)?.find((f) => f.key === key)?.value;
      const accepted = acceptValue(state, id, def, value, previous);
      // An actual belongs to a day: on a series it would read as logged on every occurrence.
      if (date === null && phase === "actual" && item.recur !== null) {
        throw new ApiError("invalid", `an actual value of series ${itemId} needs a day`);
      }
      ctx.record(`Changed ${def.label.toLowerCase()} of "${item.title}"`);
      writeField(state, itemId, date, id, key, phase, accepted);
    },
    clearPluginField: async ({ item_id: itemId, date, plugin: id, key, phase }) => {
      const plugin = requirePlugin(id);
      const item = ctx.item(itemId);
      const def = fieldDef(plugin, key);
      const oneOff = item.recur === null ? item.date : null;
      // Clearing what is not stored changes nothing and leaves no undo step, like the store.
      if (!hasField(state, itemId, date, oneOff, id, key, phase)) return;
      ctx.record(`Cleared ${def.label.toLowerCase()} of "${item.title}"`);
      clearField(state, itemId, date, oneOff, id, key, phase);
    },
    pluginSettings: async (id) => {
      requirePlugin(id);
      return structuredClone(state.settings[id] ?? []);
    },
    setPluginSetting: async (id, key, value) => {
      const def = requirePlugin(id).provides.settings.find((d) => d.key === key);
      if (!def) throw new ApiError("invalid", `plugin ${id} has no setting ${key}`);
      const accepted = acceptValue(state, id, def, value, (state.settings[id] ?? []).find((f) => f.key === key)?.value);
      ctx.record(`Changed the ${key} setting of ${id}`);
      state.settings[id] = upsert(state.settings[id] ?? [], key, accepted);
    },
    clearPluginSetting: async (id, key) => {
      const def = requirePlugin(id).provides.settings.find((d) => d.key === key);
      if (!def) throw new ApiError("invalid", `plugin ${id} has no setting ${key}`);
      // Clearing what is not stored changes nothing and leaves no undo step, like the store.
      if (!(state.settings[id] ?? []).some((f) => f.key === key)) return;
      ctx.record(`Reset the ${key} setting of ${id}`);
      state.settings[id] = (state.settings[id] ?? []).filter((f) => f.key !== key);
    },
  };
}
