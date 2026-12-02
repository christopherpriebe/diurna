/**
 * An in-memory {@link Api} for previewing the interface in a plain browser
 * (`npm run dev`, then `/?demo`): the design's 2a sample week, every command
 * working on memory, with undo. It is development tooling and is never part
 * of a production build (see `index.tsx`); it must not import test code.
 *
 * The api is assembled from small modules that share one `DemoContext`
 * (`context`: state, clock, undo history):
 *
 * - `store` and `weekSeed`: the state and the sample week it starts as;
 * - `occurrences`, `todoLists`, `search`, `parse`: pure reads over the state (`parse` is routed by
 *   `slash`, the slash commands built from the manifests, over `slashTable`, a twin of the core's);
 * - `itemCommands`, `logCommands`, `todoCommands`, `fillCommands` (over `fillPlan`
 *   and `fill`, a twin of the core fill): the commands, grouped like
 *   the real store's modules; `pluginCommands` stubs the plugin commands
 *   (the built-in plugins, the sample week's overhead and sleep warnings
 *   through `pluginState`), `proposalCommands` accepts, edits and dismisses
 *   the proposals on offer (standing nights, and the ghost runs of `ghosts`,
 *   a demo-only "Running" plugin); `collectionCommands` keeps the entries of
 *   the plugins' collections (the demo Geometry Dash plugin's levels);
 * - `appCommands`: the theme and the backup, with made-up paths;
 * - `clock` and `boot`: the fixed "now" and the entry `index.tsx` loads.
 *
 * @module
 */
import type { Api } from "../lib/api";
import type { Clock } from "../lib/dates";
import { demoClock } from "./clock";
import { createContext } from "./context";
import { appCommands } from "./appCommands";
import { collectionCommands } from "./collectionCommands";
import { fileIfNight } from "./filing";
import { fillCommands } from "./fillCommands";
import { itemCommands } from "./itemCommands";
import { logCommands } from "./logCommands";
import { parseReadings } from "./parse";
import { mergeReadings, pluginReadings } from "./pluginParsers";
import { pluginCommands } from "./pluginCommands";
import { proposalCommands } from "./proposalCommands";
import { runCommands } from "./runCommands";
import { type PluginFeed, createPluginFeed } from "./pluginFeed";
import { search } from "./search";
import { demoSlash, slashCommandList } from "./slash";
import { resolve } from "./slashTable";
import { seedState, storedPresets } from "./store";
import { todoCommands } from "./todoCommands";

/**
 * Create the demo api, seeded with the sample week. `clock` decides what
 * "today" is for the todo lists, search and timers; it defaults to the fixed
 * demo clock (Wednesday 14 October 2026, 2:20pm).
 */
export function createDemoApi(clock: Clock = demoClock): Api {
  return createDemo(clock).api;
}

/** The demo api together with the plugin event stream the app listens to. */
export function createDemo(clock: Clock = demoClock): { api: Api; pluginEvents: PluginFeed["events"] } {
  const ctx = createContext(seedState(), clock);
  const feed = createPluginFeed(ctx);
  const items = itemCommands(ctx);
  const todos = todoCommands(ctx);
  const api: Api = {
    ...items,
    ...logCommands(ctx),
    ...todos,
    ...fillCommands(ctx),
    ...pluginCommands(ctx, feed),
    ...proposalCommands(ctx, feed),
    ...collectionCommands(ctx),
    ...runCommands(ctx),
    ...appCommands(),
    search: async (query) => search(ctx.state, query, ctx.today()),
    undo: async () => {
      const label = ctx.undo();
      return label === null ? null : { id: 0, label };
    },
    nextUndoLabel: async () => ctx.nextUndoLabel(),
    quickAdd: async (reading) => (reading.todo ? todos.addTaskLine(reading.title, null, null) : items.quickAdd(reading)),
    parseReadings: async (input, selectedDate) => {
      const slash = demoSlash(ctx.state);
      const core = parseReadings(input, selectedDate, storedPresets(ctx.state).map((p) => p.name), ctx.moment(), slash);
      // Only a line that starts with a plugin's command asks its parser (D65).
      const resolved = resolve(slash.table, input.trim());
      const asked = resolved.kind === "command" ? pluginReadings(ctx.state, resolved.entry, resolved.rest, core) : [];
      return mergeReadings(core, asked.map((r) => ({ ...r, reading: fileIfNight(r.reading) })));
    },
    slashCommands: async () => slashCommandList(demoSlash(ctx.state)),
  };
  return { api, pluginEvents: feed.events };
}
