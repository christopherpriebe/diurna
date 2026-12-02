/**
 * The demo's slash commands (D65), built from its plugin manifests the way the
 * backend builds them from the real ones (`PluginHost::slash_set`): one command
 * per item type of every plugin that is on and not paused, the built-ins
 * always, and the parse keywords of the plugins that have a `parse` hook as
 * further names.
 *
 * @module
 */
import type { Plugin, SlashCommand } from "../lib/api";
import { demoPlugins } from "./pluginManifests";
import { CORE_PLUGIN, type Entry, type PluginKeywords, type Table, type TypeInfo, buildTable } from "./slashTable";
import type { DemoState } from "./store";

/** What the quick-add parser needs of an item type (the backend's `QuickType`). */
export interface DemoQuickType {
  /** The full type id, such as `core-sleep/night`. */
  typeId: string;
  /** The label, which is the title when a line has no words. */
  label: string;
  /** Length when the line names none, in minutes. */
  defaultMinutes: number;
  /** The type's layer is the background layer: it defaults to a 23:00 start and reads bare hours pm first. */
  night: boolean;
  /** The manifest colour. */
  color: string;
  /** The name of the plugin that provides it. */
  pluginName: string;
}

/** The table, and what the parser and the command list know of each type. */
export interface DemoSlash {
  /** The commands. */
  table: Table;
  /** The types of the plugins that are on and not paused, by full id. */
  types: ReadonlyMap<string, DemoQuickType>;
}

/** The parse keywords of the demo plugins that have a `parse` hook (the manifest does not list them). */
const DEMO_KEYWORDS: Readonly<Record<string, readonly string[]>> = {
  "demo-geometry": ["level"],
};

/** Whether a plugin takes part in the table: always `core`, else on and not paused. */
const isActive = (plugin: Plugin): boolean => plugin.id === CORE_PLUGIN || (plugin.enabled && plugin.health.state !== "paused");

/** The slash table and the type data for the demo's current plugins. */
export function demoSlash(state: Pick<DemoState, "healed" | "roster">): DemoSlash {
  const plugins = demoPlugins(state).filter(isActive);
  const types: TypeInfo[] = [];
  const known = new Map<string, DemoQuickType>();
  for (const plugin of plugins) {
    for (const type of plugin.provides.item_types) {
      types.push({ id: type.id, label: type.label, plugin: plugin.id });
      known.set(type.id, {
        typeId: type.id,
        label: type.label,
        defaultMinutes: type.default_minutes,
        night: type.layer === "background",
        color: type.color,
        pluginName: plugin.name,
      });
    }
  }
  const keywords: PluginKeywords[] = plugins
    .filter((p) => p.hooks.includes("parse"))
    .map((p) => ({ plugin: p.id, keywords: DEMO_KEYWORDS[p.id] ?? [], parse: true }));
  return { table: buildTable(types, keywords), types: known };
}

/** The `slash_commands` answer for `slash`: the table's entries with their descriptions and colours. */
export function slashCommandList({ table, types }: DemoSlash): SlashCommand[] {
  return table.entries.map((entry: Entry): SlashCommand => {
    if (entry.target.kind === "todo") {
      return { name: entry.name, aliases: entry.aliases, kind: "todo", type_id: null, plugin: null, label: entry.label, description: "Add a todo: due fri !high 45m", color: null };
    }
    const { typeId, plugin } = entry.target;
    const data = types.get(typeId);
    const builtin = plugin === CORE_PLUGIN;
    return {
      name: entry.name,
      aliases: [...entry.aliases, ...entry.keywords],
      kind: "type",
      type_id: typeId,
      plugin: builtin ? null : plugin,
      label: entry.label,
      description: data && !builtin ? `New ${entry.label} · ${data.pluginName}` : `New ${entry.label}`,
      color: data?.color || null,
    };
  });
}
