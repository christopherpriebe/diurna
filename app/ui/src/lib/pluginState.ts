/**
 * What the UI holds of the plugin system and how a `plugins:update` event (or
 * `plugin_state`) is merged into it, by the rules in the docs of
 * {@link PluginsUpdate} (D28). Pure; `state/plugins` wires it to the backend.
 */
import { occurrenceKey } from "./detailLabel";
import type {
  DayWarning,
  ItemOccupancy,
  Occupancy,
  Plugin,
  PluginWarning,
  PluginStats,
  Proposal,
  PluginsUpdate,
  ProposalDiff,
  StalePlugin,
  StaleTiming,
  Warning,
} from "./api";
import type { DateString } from "./dates";

/** How a severity sorts: the worst first. */
const SEVERITY_RANK = { conflict: 0, warn: 1, info: 2 } as const;

/** `warnings` sorted worst first (a new array; ties keep their order). */
const worstFirst = <T extends { severity: keyof typeof SEVERITY_RANK }>(warnings: readonly T[]): T[] =>
  [...warnings].sort((a, b) => SEVERITY_RANK[a.severity] - SEVERITY_RANK[b.severity]);

/** The plugin state the UI shows. */
export interface PluginState {
  /** The last revision applied; `-1` before the first update. */
  revision: number;
  /** Warnings of every plugin, as of its latest check. */
  warnings: Warning[];
  /** Warnings about days of every plugin, as of its latest check. */
  dayWarnings: DayWarning[];
  /** Warnings about the plugins themselves, as of their latest check. */
  pluginWarnings: PluginWarning[];
  /** Stats lines per plugin, as of its latest summary. */
  stats: PluginStats[];
  /** Plugins with stale output (the complete list). */
  stale: StalePlugin[];
  /** Extensions whose attachments came from their cache (the complete list). */
  staleTiming: StaleTiming[];
  /** The latest occupancy any run read, or `null` before one did. */
  occupancy: Occupancy | null;
  /** The plugin list. */
  plugins: Plugin[];
  /** The proposals on offer, by plugin and key. */
  proposals: Proposal[];
}

/** The state before any update arrived. */
export const EMPTY_PLUGIN_STATE: PluginState = {
  revision: -1,
  warnings: [],
  dayWarnings: [],
  pluginWarnings: [],
  stats: [],
  stale: [],
  staleTiming: [],
  occupancy: null,
  plugins: [],
  proposals: [],
};

/** The outcome of {@link applyUpdate}. */
export interface Applied {
  /** The new state; the same object as before when the update was dropped. */
  state: PluginState;
  /** The update was older than the state: read `plugin_state` to catch up on what it carried. */
  dropped: boolean;
}

/**
 * Merge an update. One older than the last applied revision is dropped (an
 * event can arrive after the response of a later command); otherwise warnings
 * (item, day and plugin) and stats are replaced for the plugins that were checked / planned and kept
 * for the others, `stale`, `stale_timing` and `plugins` are replaced, and the
 * occupancy is replaced unless the run read no window (`null`). The proposal
 * diff is applied to the held proposals; with `full` (the answer of
 * `plugin_state`, which lists every proposal as added) it replaces them.
 */
export function applyUpdate(state: PluginState, update: PluginsUpdate, full = false): Applied {
  if (update.revision < state.revision) return { state, dropped: true };
  const checked = new Set(update.checked);
  const planned = new Set(update.planned);
  // A plugin that was uninstalled leaves no warnings or stats behind, though no update lists it as checked or planned.
  // (The backend always lists at least the built-ins; an empty list is no statement about who is gone. Its proposals
  // go with the full read that follows an uninstall.)
  const listed = new Set(update.plugins.map((p) => p.id));
  const gone = new Set(update.plugins.length === 0 ? [] : state.plugins.map((p) => p.id).filter((id) => !listed.has(id)));
  return {
    dropped: false,
    state: {
      revision: update.revision,
      warnings: [...state.warnings.filter((w) => !checked.has(w.plugin) && !gone.has(w.plugin)), ...update.warnings],
      dayWarnings: [...state.dayWarnings.filter((w) => !checked.has(w.plugin) && !gone.has(w.plugin)), ...update.day_warnings],
      pluginWarnings: [...state.pluginWarnings.filter((w) => !checked.has(w.plugin) && !gone.has(w.plugin)), ...update.plugin_warnings],
      stats: [...state.stats.filter((s) => !planned.has(s.plugin) && !gone.has(s.plugin)), ...update.stats],
      stale: update.stale,
      staleTiming: update.stale_timing,
      occupancy: update.occupancy ?? state.occupancy,
      plugins: update.plugins,
      proposals: applyDiff(full ? [] : state.proposals, update.proposals),
    },
  };
}

/**
 * Merge the result of `acceptProposal`, `editProposal` or `dismissProposal`:
 * its diff is applied unless the state is already newer (an event that
 * arrived first carried a later revision, so the proposal is long gone and
 * the diff would only bring back what that event removed). The revision moves
 * up to the result's.
 */
export function applyResult(state: PluginState, diff: ProposalDiff, revision: number): PluginState {
  if (revision < state.revision) return state;
  return { ...state, revision, proposals: applyDiff(state.proposals, diff) };
}

const proposalKey = (p: { plugin: string; key: string }) => `${p.plugin}\u0000${p.key}`;

/** The proposals after a diff: removed ones go, added and updated ones replace or join by plugin and key. */
export function applyDiff(proposals: readonly Proposal[], diff: ProposalDiff): Proposal[] {
  const removed = new Set(diff.removed.map(proposalKey));
  const byKey = new Map(proposals.filter((p) => !removed.has(proposalKey(p))).map((p) => [proposalKey(p), p]));
  for (const p of [...diff.added, ...diff.updated]) if (!removed.has(proposalKey(p))) byKey.set(proposalKey(p), p);
  return [...byKey.values()];
}

/** A range of dates, inclusive. */
export interface DateWindow {
  from: DateString;
  to: DateString;
}

/**
 * The occupancy to draw for the days on screen, as a lookup by occurrence key
 * (`itemId@date`). It must cover the window: a run that started before the
 * window changed commits the old window, and until the next run replaces it
 * its attachments are not the ones to show. A proposal (no stored id) is keyed
 * by its context id (`proposal:<plugin>:<key>@date`), as the occurrence the
 * grid makes of it is.
 */
export function occupancyFor(
  occupancy: Occupancy | null,
  shown: DateWindow,
): ReadonlyMap<string, ItemOccupancy> {
  const out = new Map<string, ItemOccupancy>();
  if (!occupancy || occupancy.from > shown.from || occupancy.to < shown.to) return out;
  for (const entry of occupancy.items) {
    const id = entry.item_id ?? entry.context_id;
    out.set(occurrenceKey(id, entry.occurrence_date ?? entry.date), entry);
  }
  return out;
}

/**
 * The warnings about an occurrence: those that name its item and either no
 * occurrence (a one-off) or this date, worst first.
 */
export function warningsFor(warnings: readonly Warning[], itemId: string, date: DateString): Warning[] {
  return worstFirst(warnings.filter((w) => w.item_id === itemId && (w.occurrence_date === null || w.occurrence_date === date)));
}

/** The warnings about `day`, worst first. */
export function dayWarningsFor(warnings: readonly DayWarning[], day: DateString): DayWarning[] {
  return worstFirst(warnings.filter((w) => w.day === day));
}

/** The warnings about the plugin `plugin`, worst first. */
export function pluginWarningsFor(warnings: readonly PluginWarning[], plugin: string): PluginWarning[] {
  return worstFirst(warnings.filter((w) => w.plugin === plugin));
}

/** The ids of the item types drawn on the background layer (sleep), from the plugin list. */
export function backgroundTypes(plugins: readonly Plugin[]): ReadonlySet<string> {
  return new Set(
    plugins.flatMap((p) => p.provides.item_types.filter((t) => t.layer === "background").map((t) => t.id)),
  );
}
