/**
 * The demo's plugin commands, which mirror the backend's rules (D55, D56,
 * `crates/diurna-api/src/commands.rs`) for the demo-only Geometry Dash plugin,
 * with the command of `plugins/geometry-dash`: "Make this the current level"
 * (on a session: sets `current_level` to its last level).
 * Like the backend, a paused or switched-off plugin is not asked.
 *
 * The token of a preview is the context's change counter, so a run after any
 * change asks again (`rerun`).
 *
 * The plugin's parser is in `pluginParsers.ts`.
 *
 * @module
 */
import { type Api, ApiError, type CommandPreview, type CommandRun, type CommandTarget } from "../lib/api";
import { entryTitle, refKeyOf } from "../lib/collections";
import type { DemoContext } from "./context";
import { mergedFields, upsert } from "./fieldValues";
import { demoPlugins } from "./pluginManifests";
import { pluginIsAsked } from "./pluginParsers";
import { type DemoState, GEOMETRY_LEVELS, GEOMETRY_PLUGIN } from "./store";

type RunCommandApi = Pick<Api, "previewCommand" | "runCommand">;

/** The title of the level list's entry `key`, or "Missing level". */
function levelName(state: DemoState, key: string): string {
  const entry = (state.collections[GEOMETRY_LEVELS] ?? []).find((e) => e.key === key);
  return entry ? entryTitle(entry, { title: "name" }) : "Missing level";
}

/** What "Make this the current level" would do for the session `target`: the entry (the session's last run's level, else its planned level) and the words. */
function prepareSetCurrent(state: DemoState, target: CommandTarget | null): { summary: string; key: string } {
  const day = target?.date ?? null;
  const id = target?.item_id ?? null;
  if (id === null || day === null) throw new ApiError("invalid", "the command `Make this the current level` needs an item");
  const data = mergedFields(state, id, day).find((d) => d.plugin === GEOMETRY_PLUGIN);
  const runs = data?.actual.find((f) => f.key === "runs")?.value;
  const last = runs && "rows" in runs ? runs.rows.at(-1)?.level : undefined;
  const planned = data?.plan.find((f) => f.key === "level")?.value;
  const key = refKeyOf(last) ?? refKeyOf(planned);
  if (key === null) throw new ApiError("invalid", "Select a GD session with a level first.");
  return { summary: `Make ${levelName(state, key)} the current level`, key };
}

/** Refuses a command the backend would refuse: an unknown plugin or command, or a plugin that is off or paused. */
function checkAsked(state: DemoState, plugin: string, command: string): void {
  const found = demoPlugins(state).find((p) => p.id === plugin);
  if (!found) throw new ApiError("not_found", `no plugin \`${plugin}\` is registered`);
  if (!found.provides.commands.some((c) => c.id === command)) {
    throw new ApiError("not_found", `plugin \`${plugin}\` has no command \`${command}\``);
  }
  if (plugin !== GEOMETRY_PLUGIN || !pluginIsAsked(state)) {
    throw new ApiError("invalid", `plugin \`${plugin}\` is off, paused or has no commands`);
  }
}

/** The `previewCommand` and `runCommand` of the demo api. */
export function runCommands(ctx: DemoContext): RunCommandApi {
  const { state } = ctx;
  const token = () => String(ctx.version());
  return {
    previewCommand: async (plugin, command, target): Promise<CommandPreview> => {
      checkAsked(state, plugin, command);
      const { summary } = prepareSetCurrent(state, target);
      return { summary, details: [], edits: 1, token: token() };
    },
    runCommand: async (plugin, command, target, seen): Promise<CommandRun> => {
      checkAsked(state, plugin, command);
      const rerun = seen !== token();
      const { summary, key } = prepareSetCurrent(state, target);
      ctx.record("Make this the current level");
      state.settings[GEOMETRY_PLUGIN] = upsert(state.settings[GEOMETRY_PLUGIN] ?? [], "current_level", { ref: key });
      return { summary, details: [], edits: 1, rerun, undo_step: null };
    },
  };
}
