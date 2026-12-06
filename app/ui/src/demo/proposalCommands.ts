/**
 * The proposal commands of the demo api: accepting, editing and dismissing the
 * proposals of `demoProposals`. Accepting stores an item with the proposal's
 * key as its `source` (which also takes the proposal off the offer), logging
 * the actual in the same undo step. Every command answers with the revision
 * and diff the feed settled on, as the real host does (D28).
 *
 * @module
 */
import { type Api, ApiError, type Item, type Proposal, type Span } from "../lib/api";
import { missingRef } from "./collectionCommands";
import type { DemoContext } from "./context";
import { writeField } from "./fieldValues";
import { applyEdit } from "./itemCommands";
import type { PluginFeed } from "./pluginFeed";
import { demoPlugins } from "./pluginManifests";
import { demoProposals } from "./pluginState";
import { key } from "./store";

type ProposalApi = Pick<Api, "listProposals" | "acceptProposal" | "dismissProposal" | "editProposal">;

/** The proposal commands over `ctx`; `feed` supplies the revision and diff each command answers with. */
export function proposalCommands(ctx: DemoContext, feed: PluginFeed): ProposalApi {
  const { state } = ctx;

  /** The proposal on offer, or a `not_found` error. */
  const find = (plugin: string, proposalKey: string): Proposal => {
    const found = demoProposals(state).find((p) => p.plugin === plugin && p.key === proposalKey);
    if (!found) throw new ApiError("not_found", `plugin ${plugin} has no proposal ${proposalKey} on offer`);
    return found;
  };

  /** Store the item the proposal becomes, with `actual` logged if given. */
  const accept = (p: Proposal, actual: Span | null, label: string): Item => {
    // An entry a plan field refers to may be gone since the plan, as the backend rechecks.
    const owner = demoPlugins(state).find((plugin) => plugin.id === p.plugin);
    const declared = owner?.provides.item_types.find((t) => t.id === p.type_id)?.fields ?? [];
    for (const f of p.plan) {
      const def = declared.find((d) => d.key === f.key);
      if (def && missingRef(state, def, f.value)) throw new ApiError("invalid", `invalid value for \`${f.key}\`: this entry no longer exists`);
    }
    ctx.record(`${label} "${p.title}"`);
    const item: Item = {
      id: ctx.newId("item"),
      type_id: p.type_id,
      title: p.title,
      date: p.date,
      start_min: p.planned.start,
      dur_min: p.planned.end - p.planned.start,
      recur: null,
      until: null,
      source: p.key,
      running: null,
      detached_from: null,
    };
    state.items.push(item);
    if (actual) state.actuals[key(item.id, item.date)] = { ...actual };
    for (const f of p.plan) writeField(state, item.id, null, p.plugin, f.key, "plan", f.value);
    return item;
  };

  return {
    listProposals: async () => structuredClone(demoProposals(state)),
    acceptProposal: async (plugin, proposalKey, actual) => {
      const item = accept(find(plugin, proposalKey), actual, "Accepted");
      return { item_id: item.id, ...feed.settle(), undo_step: null };
    },
    editProposal: async (plugin, proposalKey, edit, actual) => {
      const p = find(plugin, proposalKey);
      const item = accept(p, actual, "Accepted with edits");
      applyEdit(item, edit);
      return { item_id: item.id, ...feed.settle(), undo_step: null };
    },
    dismissProposal: async (plugin, proposalKey) => {
      // A switched-off plugin has nothing on offer, but a screen may not have heard yet: say it is gone, and record nothing (as the backend).
      if (demoPlugins(state).some((p) => p.id === plugin && !p.enabled)) {
        const { revision, diff } = feed.settle();
        return { revision, diff: { ...diff, removed: [...diff.removed, { plugin, key: proposalKey }] }, undo_step: null };
      }
      const p = find(plugin, proposalKey);
      ctx.record(`Dismissed "${p.title}"`);
      state.dismissed.push(`${p.plugin}/${p.key}`);
      return { ...feed.settle(), undo_step: null };
    },
  };
}
