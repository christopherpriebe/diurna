/**
 * What the proposal screens show, worked out from the plugin state (pure):
 * which ghosts are on screen and in what order `G` steps through them, which
 * are stale, the numbers of the strip under the toolbar, and the fields of a
 * proposal's card.
 *
 * A *ghost* is a suggestion the user accepts, edits or dismisses; a *standing*
 * proposal is drawn like a plan and only becomes an item when its actual is
 * logged or it is edited (D22). Only ghosts are counted and stepped through.
 */
import {
  type FieldDef,
  type FieldValue,
  type HealthState,
  type ItemOccupancy,
  type Plugin,
  type Proposal,
  type ProposalRef,
  appliesTo,
} from "./api";
import { type DateString, type Minutes, parseDate, weekdayShort } from "./dates";
import { occurrenceKey } from "./detailLabel";
import { formatMinSec } from "./fieldInput";
import type { PluginState } from "./pluginState";
import { formatTime } from "./time";
import type { ViewMode } from "./view";

/** The key of a proposal in the lookups below: plugin and proposal key. */
export function refKey(ref: ProposalRef): string {
  return `${ref.plugin}\u0000${ref.key}`;
}

/** Time order: by day, then start, then plugin and key so the order is stable. */
export function compareProposals(a: Proposal, b: Proposal): number {
  return (
    a.date.localeCompare(b.date) ||
    a.planned.start - b.planned.start ||
    a.plugin.localeCompare(b.plugin) ||
    a.key.localeCompare(b.key)
  );
}

/** The `id` of the proposal card, which the ghost it belongs to points at with `aria-controls`. */
export const CARD_ID = "proposal-card";

/** The ghosts among `proposals`: the suggestions the grid draws as dashed boxes. Standing proposals and those of a background type (a night of sleep) are left out. */
export function ghostProposals(
  proposals: readonly Proposal[],
  isBackground: (typeId: string) => boolean = () => false,
): Proposal[] {
  return proposals.filter((p) => p.mode === "ghost" && !isBackground(p.type_id));
}

/**
 * The ghosts dated on one of `days`, in time order. Ghosts of a background
 * type (a night of sleep) are left out: the grid does not draw them.
 */
export function visibleGhosts(
  proposals: readonly Proposal[],
  days: readonly DateString[],
  isBackground: (typeId: string) => boolean = () => false,
): Proposal[] {
  const shown = new Set(days);
  return ghostProposals(proposals, isBackground)
    .filter((p) => shown.has(p.date))
    .sort(compareProposals);
}

/**
 * The range the strip's counts are for: `this week`, `today` or, for another
 * day than `today`, `on Fri 16`.
 */
export function rangeWords(mode: ViewMode, selected: DateString, today: DateString): string {
  if (mode === "week") return "this week";
  if (mode === "month") return "this month";
  return selected === today ? "today" : `on ${weekdayShort(selected)} ${parseDate(selected).day}`;
}

/**
 * The proposal `G` (`dir` 1) or `⇧G` (`dir` -1) moves to from `current`: the
 * next one in `list`, wrapping around; the first (or, backwards, the last) when
 * nothing is focused or the focused one is not in the list. `null` for an empty list.
 */
export function stepFocus(list: readonly Proposal[], current: ProposalRef | null, dir: 1 | -1): Proposal | null {
  if (list.length === 0) return null;
  const at = current ? list.findIndex((p) => refKey(p) === refKey(current)) : -1;
  if (at < 0) return (dir === 1 ? list[0] : list[list.length - 1]) ?? null;
  return list[(at + dir + list.length) % list.length] ?? null;
}

/**
 * Whether a proposal is stale: the host flagged it (the plugin failed since it
 * proposed it), or the plugin's `plan` hook has stale output. A plugin whose
 * only stale output is a rule check or a summary still has fresh proposals.
 */
export function isStale(p: Proposal, state: Pick<PluginState, "stale">): boolean {
  return p.stale || state.stale.some((s) => s.plugin === p.plugin && s.hooks.includes("plan"));
}

/** What the card says about a proposal's overhead. */
export interface OverheadSummary {
  /** When to leave or start getting ready (the start of the chain before the plan), or `null` without overhead before. */
  leave: Minutes | null;
  /** The chain in time order, `Warm-up 10m, Shower 15m`, or `null` without overhead. */
  chain: string | null;
}

/** The overhead the plugins computed for a proposal (its occupancy entry), for the card. */
export function overheadSummary(entry: ItemOccupancy | undefined, planned: { start: Minutes }): OverheadSummary {
  const parts = [...(entry?.attachments ?? [])].sort((a, b) => a.span.start - b.span.start);
  if (parts.length === 0) return { leave: null, chain: null };
  const before = parts.filter((a) => a.span.start < planned.start);
  return {
    leave: before.length > 0 ? Math.min(...before.map((a) => a.span.start)) : null,
    chain: parts.map((a) => `${a.label} ${a.span.end - a.span.start}m`).join(", "),
  };
}

/** The `leave 8:50` of the card's when-line (the design leaves the am/pm off), or `null`. */
export function leaveText(summary: OverheadSummary): string | null {
  return summary.leave === null ? null : `leave ${formatTime(summary.leave).replace(/(am|pm)$/, "")}`;
}

/** How a proposal is drawn and described on the grid. */
export interface GhostInfo {
  proposal: Proposal;
  /** Name of the proposing plugin. */
  pluginName: string;
  /** The proposal is stale; drawn fainter, with {@link GhostInfo.note}. */
  stale: boolean;
  /** `Stale · plugin paused` for a stale proposal, else `null`. */
  note: string | null;
}

const findPlugin = (state: Pick<PluginState, "plugins">, id: string): Plugin | undefined =>
  state.plugins.find((p) => p.id === id);

/** `Stale`, with the health of the plugin when it is not healthy: `Stale · plugin paused`. */
function staleNote(health: HealthState | undefined): string {
  return health && health !== "healthy" ? `Stale · plugin ${health}` : "Stale";
}

/** How the grid draws each proposal, by `occurrenceKey(context_id, date)`. */
export function ghostInfos(proposals: readonly Proposal[], state: PluginState): Map<string, GhostInfo> {
  const out = new Map<string, GhostInfo>();
  for (const proposal of proposals) {
    const plugin = findPlugin(state, proposal.plugin);
    const stale = isStale(proposal, state);
    out.set(occurrenceKey(proposal.context_id, proposal.date), {
      proposal,
      pluginName: plugin?.name ?? proposal.plugin,
      stale,
      note: stale ? staleNote(plugin?.health.state) : null,
    });
  }
  return out;
}

/** One plugin's line of the strip: `Running proposes 2 runs this week`. */
export interface StripEntry {
  plugin: string;
  /** The plugin's name. */
  name: string;
  count: number;
  /** What is counted, in the right number: `runs`, `run` or `proposals`. */
  noun: string;
}

/** The stale proposals of one plugin, for the strip's right-hand side. */
export interface StaleEntry {
  plugin: string;
  count: number;
  /** The plugin's health when it is not healthy (`paused`, `degraded`), else `null`. */
  health: HealthState | null;
}

/** What the strip says about the ghosts on screen. */
export interface StripSummary {
  entries: StripEntry[];
  stale: StaleEntry[];
}

/** The noun for `count` proposals of one plugin: the item type's label when they all have the same one. */
function nounFor(plugin: Plugin | undefined, proposals: readonly Proposal[]): string {
  const types = new Set(proposals.map((p) => p.type_id));
  const typeId = types.size === 1 ? [...types][0] : undefined;
  const label = plugin?.provides.item_types.find((t) => t.id === typeId)?.label.toLowerCase();
  const one = proposals.length === 1;
  if (!label) return one ? "proposal" : "proposals";
  return one ? label : `${label}s`;
}

/** The strip's numbers for the ghosts on screen, per plugin in order of first appearance. */
export function stripSummary(ghosts: readonly Proposal[], state: PluginState): StripSummary {
  const byPlugin = new Map<string, Proposal[]>();
  for (const p of ghosts) byPlugin.set(p.plugin, [...(byPlugin.get(p.plugin) ?? []), p]);
  const entries: StripEntry[] = [];
  const stale: StaleEntry[] = [];
  for (const [id, list] of byPlugin) {
    const plugin = findPlugin(state, id);
    entries.push({ plugin: id, name: plugin?.name ?? id, count: list.length, noun: nounFor(plugin, list) });
    const count = list.filter((p) => isStale(p, state)).length;
    const health = plugin?.health.state;
    if (count > 0) stale.push({ plugin: id, count, health: health && health !== "healthy" ? health : null });
  }
  return { entries, stale };
}

/** A labelled value of a proposal's card. */
export interface FieldRow {
  key: string;
  label: string;
  value: string;
}

/** A field value as the card writes it (a number with its unit, a duration as `6:10`, segments as `Warm-up 10m, Shower 15m`). */
export function formatFieldValue(value: FieldValue, def?: FieldDef): string {
  if ("number" in value) {
    const unit = def && typeof def.kind === "object" && "number" in def.kind ? def.kind.number.unit : null;
    return unit ? `${value.number} ${unit}` : String(value.number);
  }
  if ("text" in value) return value.text;
  if ("duration" in value) return formatMinSec(value.duration);
  if ("choice" in value) return value.choice;
  if ("flag" in value) return value.flag ? "Yes" : "No";
  if ("day" in value) return value.day;
  if ("segments" in value) return value.segments.map((s) => `${s.label} ${s.minutes}m`).join(", ");
  if ("choices" in value) return value.choices.join(", ");
  if ("time" in value) return `${String(Math.floor(value.time / 60)).padStart(2, "0")}:${String(value.time % 60).padStart(2, "0")}`;
  if ("ref" in value) return value.ref;
  return `${value.rows.length} rows`;
}

/** The field definitions that can describe a plan value of `p`: its type's own and the plugin's extensions that apply to the type. */
function planDefs(p: Proposal, plugin: Plugin | undefined): FieldDef[] {
  if (!plugin) return [];
  const own = plugin.provides.item_types.find((t) => t.id === p.type_id)?.fields ?? [];
  const extended = plugin.provides.extensions
    .filter((e) => appliesTo(e, p.type_id))
    .flatMap((e) => e.fields);
  return [...own, ...extended].filter((d) => d.phase !== "actual");
}

/**
 * The plan fields the card shows: those of the proposal's data, labelled by
 * the plugin's field definitions (the key stands in for an unknown field), in
 * the order the plugin declares them, unknown ones last.
 */
export function proposalFields(p: Proposal, plugin: Plugin | undefined): FieldRow[] {
  const defs = planDefs(p, plugin);
  const rank = (key: string) => {
    const at = defs.findIndex((d) => d.key === key);
    return at < 0 ? defs.length : at;
  };
  return [...p.plan]
    .sort((a, b) => rank(a.key) - rank(b.key))
    .map((f) => {
      const def = defs.find((d) => d.key === f.key);
      const label = def?.label ?? f.key;
      return { key: f.key, label, value: formatFieldValue(f.value, def) };
    });
}
