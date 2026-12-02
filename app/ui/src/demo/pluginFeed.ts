/**
 * The demo's stand-in for the plugin host's push channel: a revisioned
 * `plugins:update` stream. It publishes a new update (with a proposal diff)
 * whenever the visible window changes or an item write happens, so overhead
 * and sleep follow moves and week navigation like the real thing.
 *
 * @module
 */
import type { PluginsUpdate, Proposal } from "../lib/api";
import type { PluginEvents } from "../state/plugins";
import type { DemoContext } from "./context";
import { DEMO_PLUGINS, demoPlugins } from "./pluginManifests";
import { DEFAULT_WINDOW, demoProposals, pluginOutputs } from "./pluginState";
import { demoStats, viewOfWindow } from "./pluginStats";

/** The demo's plugin state and its event stream. */
export interface PluginFeed {
  /** The whole current state as one update (`plugin_state`). */
  state: () => PluginsUpdate;
  /** Publish the changes made so far at once, instead of in the next microtask, and answer with what a command returns: the new revision and the proposal diff. */
  settle: () => { revision: number; diff: PluginsUpdate["proposals"] };
  /** Set the visible window and publish. */
  setWindow: (from: string, to: string) => void;
  /** Subscription for the app (`AppProps.pluginEvents`). */
  events: PluginEvents;
}

const proposalId = (p: { plugin: string; key: string }) => `${p.plugin}/${p.key}`;
const sameProposal = (a: Proposal, b: Proposal) => JSON.stringify(a) === JSON.stringify(b);

/** What changed from the proposals `before` to those `after`, in the shape of a `plugins:update`. */
function diffProposals(before: readonly Proposal[], after: readonly Proposal[]): PluginsUpdate["proposals"] {
  const old = new Map(before.map((p) => [proposalId(p), p]));
  const now = new Set(after.map(proposalId));
  return {
    added: after.filter((p) => !old.has(proposalId(p))),
    updated: after.filter((p) => {
      const prior = old.get(proposalId(p));
      return prior !== undefined && !sameProposal(prior, p);
    }),
    removed: before.filter((p) => !now.has(proposalId(p))).map(({ plugin, key }) => ({ plugin, key })),
  };
}

/** Create the feed over the items of `ctx`; it publishes after every change of them. */
export function createPluginFeed(ctx: DemoContext): PluginFeed {
  const handlers = new Set<(update: PluginsUpdate) => void>();
  let window = DEFAULT_WINDOW;
  let revision = 1;
  let proposals = demoProposals(ctx.state);

  const snapshot = (diff: PluginsUpdate["proposals"]): PluginsUpdate => {
    const { occupancy, warnings, dayWarnings, pluginWarnings } = pluginOutputs(ctx.state, window.from, window.to);
    return {
      revision,
      proposals: diff,
      planned: DEMO_PLUGINS.map((p) => p.id),
      checked: DEMO_PLUGINS.map((p) => p.id),
      warnings,
      day_warnings: dayWarnings,
      plugin_warnings: pluginWarnings,
      stats: demoStats(ctx.state, ctx.today(), viewOfWindow(window.from, window.to)),
      stale: [],
      stale_timing: [],
      occupancy,
      plugins: demoPlugins(ctx.state),
    };
  };

  let scheduled = false;
  /** Compute the next update from the current items and push it to the listeners. */
  const commit = () => {
    scheduled = false;
    const next = demoProposals(ctx.state);
    const diff = diffProposals(proposals, next);
    proposals = next;
    revision += 1;
    const update = snapshot(diff);
    handlers.forEach((h) => h(update));
    return { revision, diff };
  };
  const publish = () => {
    if (scheduled) return;
    scheduled = true;
    // A command that settled meanwhile has published already (and cleared the flag).
    queueMicrotask(() => scheduled && commit());
  };
  ctx.onChange(publish);

  return {
    state: () => snapshot({ added: proposals, updated: [], removed: [] }),
    settle: commit,
    setWindow: (from, to) => {
      window = { from, to };
      publish();
    },
    events: async (handler) => {
      handlers.add(handler);
      return () => void handlers.delete(handler);
    },
  };
}
