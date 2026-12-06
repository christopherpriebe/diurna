/** Proposals and plugins for the tests of the palette's proposal rows (D114): a running plugin that proposes runs, and a sleep plugin with a standing night. */
import type { Plugin, PluginsUpdate, Proposal } from "../lib/api";
import { emptyPluginsUpdate } from "./fakeApi";

/** The item type of a night of sleep, which is a background type. */
export const NIGHT = "core-sleep/night";

/** A plugin of `id` and `name` that provides the run type (or, for the sleep plugin, the night). */
export const plugin = (id: string, name: string, extra: Partial<Plugin> = {}): Plugin => ({
  id,
  name,
  version: "0.1.0",
  builtin: false,
  provides: {
    item_types:
      id === "running"
        ? [{ id: "running/run", label: "Run", color: "#000", layer: "block", default_minutes: 45, fields: [] }]
        : [{ id: NIGHT, label: "Sleep", color: "#000", layer: "background", default_minutes: 480, fields: [] }],
    extensions: [],
    collections: [],
    commands: [],
    settings: [],
  },
  hooks: [],
  reads: [],
  reads_collections: [],
  permissions: [],
  enabled: true,
  health: { state: "healthy", error: null, consecutive_failures: 0 },
  call_micros: null,
  ...extra,
});

/** A ghost run of the running plugin. */
export const ghost = (key: string, title: string, date: string, start: number, extra: Partial<Proposal> = {}): Proposal => ({
  plugin: "running",
  key,
  context_id: `proposal:running:${key}`,
  type_id: "running/run",
  title,
  date,
  planned: { start, end: start + 90 },
  plan: [],
  reason: `Reason for ${key}`,
  mode: "ghost",
  stale: false,
  ...extra,
});

/** A standing night of the sleep plugin on `date`. */
export const standingNight = (date: string): Proposal => ({
  plugin: "core-sleep",
  key: `sleep:${date}`,
  context_id: `proposal:core-sleep:sleep:${date}`,
  type_id: NIGHT,
  title: "Long sleep",
  date,
  planned: { start: 1410, end: 1860 },
  plan: [],
  reason: "Your usual bedtime",
  mode: "standing",
  stale: false,
});

/** A `plugin_state` answer that lists `proposals` and both plugins. */
export const pluginsWith = (proposals: Proposal[], plugins: Plugin[] = [plugin("running", "Running"), plugin("core-sleep", "Sleep")]): PluginsUpdate =>
  emptyPluginsUpdate({ revision: 1, plugins, proposals: { added: proposals, updated: [], removed: [] } });
