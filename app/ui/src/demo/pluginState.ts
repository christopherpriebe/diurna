/**
 * What the built-in plugins would report for the demo's state: the overhead
 * chains of the sample week as attachments, and the sleep rule's warning for
 * every item whose occupied time cuts into a night. The demo has no plugin
 * host, so this answers `plugin_state` once from the current items; it pushes
 * nothing.
 *
 * @module
 */
import type { Attachment, DayWarning, Field, ItemOccupancy, Occupancy, Occurrence, PluginWarning, Proposal, Warning } from "../lib/api";
import { actualApart, conflictSpans, inFrame, occupiedWithActual, sleepSpan, totalMinutes } from "../lib/conflict";
import { followAttachments } from "../lib/layout/overhead";
import { type DateString, addDays } from "../lib/dates";
import { OVERHEAD_EXTENSION, OVERHEAD_PLUGIN } from "../lib/presets";
import { standingNights } from "../lib/standing";
import { formatDuration } from "../lib/timeInput";
import { mergedFields, stepsOf } from "./fieldValues";
import { expand } from "./occurrences";
import { type DemoState, NIGHT_TYPE_ID } from "./store";
import { RUNNING_PLUGIN, RUN_PREP_EXTENSION, RUN_TYPE_ID, demoGhosts } from "./ghosts";
import { type OverheadStep, SEED_NIGHTS, nightDate } from "./weekSeed";

const SLEEP_PLUGIN = "core-sleep";

/** The attachments of a chain of steps before and after `planned`, in time order. */
function chain(
  planned: { start: number; end: number },
  before: readonly OverheadStep[] = [],
  after: readonly OverheadStep[] = [],
): Attachment[] {
  const step = (label: string, start: number, end: number): Attachment => ({
    plugin: OVERHEAD_PLUGIN,
    extension: OVERHEAD_EXTENSION,
    label,
    span: { start, end },
    stale: false,
  });
  const out: Attachment[] = [];
  let at = planned.start - before.reduce((sum, [, m]) => sum + m, 0);
  for (const [label, minutes] of before) {
    out.push(step(label, at, at + minutes));
    at += minutes;
  }
  at = planned.end;
  for (const [label, minutes] of after) {
    out.push(step(label, at, at + minutes));
    at += minutes;
  }
  return out;
}

/**
 * What the demo running plugin's own extension attaches to a run: warm-up before it and cool-down after it,
 * from the run's `warmup` and `cooldown` plan fields (minutes), the same for a ghost and for a stored run.
 */
function prepAttachments(planned: { start: number; end: number }, plan: readonly Field[]): Attachment[] {
  const minutes = (key: string): number => {
    const value = plan.find((f) => f.key === key)?.value;
    return value && typeof value === "object" && "number" in value ? Math.round(value.number) : 0;
  };
  const part = (label: string, start: number, end: number): Attachment => ({
    plugin: RUNNING_PLUGIN,
    extension: RUN_PREP_EXTENSION,
    label,
    span: { start, end },
    stale: false,
  });
  const out: Attachment[] = [];
  const warmup = minutes("warmup");
  const cooldown = minutes("cooldown");
  if (warmup > 0) out.push(part("Warm-up", planned.start - warmup, planned.start));
  if (cooldown > 0) out.push(part("Cool-down", planned.end, planned.end + cooldown));
  return out;
}

/** The overhead of an occurrence: the steps stored in its overhead fields, and a run's own warm-up and cool-down. */
function attachmentsOf(state: DemoState, occurrence: Occurrence): Attachment[] {
  const steps = (key: string): OverheadStep[] =>
    stepsOf(state, occurrence.item_id, occurrence.date, OVERHEAD_PLUGIN, key).map((s) => [s.label, s.minutes]);
  const own =
    occurrence.type_id === RUN_TYPE_ID
      ? prepAttachments(
          occurrence.planned,
          mergedFields(state, occurrence.item_id, occurrence.date).find((d) => d.plugin === RUNNING_PLUGIN)?.plan ?? [],
        )
      : [];
  // In the order the extensions are asked, as the backend reports them: the overhead plugin's, then the running plugin's.
  return [...chain(occurrence.planned, steps("before"), steps("after")), ...own];
}

/** The hull of a plan and its attachments. */
function hull(planned: { start: number; end: number }, attachments: readonly Attachment[]): { start: number; end: number } {
  return {
    start: Math.min(planned.start, ...attachments.map((a) => a.span.start)),
    end: Math.max(planned.end, ...attachments.map((a) => a.span.end)),
  };
}

/** The occupancy entry of an occurrence: the hull of its plan and attachments, with its logged actual counted like the host does (an actual apart from the plan takes the attachments with it). */
function occupancyOf(state: DemoState, occurrence: Occurrence): ItemOccupancy {
  const placed = attachmentsOf(state, occurrence);
  const attachments = actualApart(occurrence.planned, occurrence.actual)
    ? followAttachments(occurrence.planned, occurrence.actual, placed)
    : placed;
  return {
    context_id: `${occurrence.item_id}@${occurrence.date}`,
    item_id: occurrence.item_id,
    occurrence_date: occurrence.recurring ? occurrence.date : null,
    proposal: null,
    date: occurrence.date,
    planned: occurrence.planned,
    actual: occurrence.actual,
    occupied: occupiedWithActual(occurrence.planned, attachments.map((a) => a.span), occurrence.actual),
    attachments,
  };
}

/** The occupancy entry of a ghost: the proposer's extension timed it from the proposal's own fields (D39). */
function ghostOccupancy(ghost: Proposal): ItemOccupancy {
  const attachments = prepAttachments(ghost.planned, ghost.plan);
  return {
    context_id: ghost.context_id,
    item_id: null,
    occurrence_date: null,
    proposal: { plugin: ghost.plugin, key: ghost.key },
    date: ghost.date,
    planned: ghost.planned,
    actual: null,
    occupied: hull(ghost.planned, attachments),
    attachments,
  };
}

/** The sleep rule's warning about an entry that cuts into the nights, or `null`. */
function sleepWarning(entry: ItemOccupancy, nights: readonly Occurrence[]): Warning | null {
  const spans = conflictSpans(
    entry.occupied,
    nights.map((n) => inFrame(sleepSpan(n), n.date, entry.date)),
  );
  if (spans.length === 0) return null;
  return {
    plugin: SLEEP_PLUGIN,
    severity: "conflict",
    message: `Cuts into planned sleep by ${formatDuration(totalMinutes(spans))}, overhead included.`,
    stale: false,
    context_id: entry.context_id,
    item_id: entry.item_id,
    occurrence_date: entry.occurrence_date,
    proposal: null,
    field: null,
  };
}

/** Minutes of booked time on a day above which the demo's sleep plugin warns that there is little room to rest. */
export const BOOKED_LIMIT_MINUTES = 8 * 60;

/** The demo's sleep plugin warns about a day whose items (overhead included) take more than {@link BOOKED_LIMIT_MINUTES}. */
function bookedDayWarnings(entries: readonly ItemOccupancy[]): DayWarning[] {
  const byDay = new Map<DateString, number>();
  for (const e of entries) byDay.set(e.date, (byDay.get(e.date) ?? 0) + (e.occupied.end - e.occupied.start));
  return [...byDay]
    .filter(([, minutes]) => minutes > BOOKED_LIMIT_MINUTES)
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([day, minutes]) => ({
      plugin: SLEEP_PLUGIN,
      day,
      severity: "warn" as const,
      message: `Booked for ${formatDuration(minutes)}, overhead included: little room to rest.`,
      stale: false,
    }));
}

/** The sleep target below which the demo's sleep plugin warns about itself, in seconds. */
const TARGET_FLOOR_SECONDS = 6 * 3600;

/** The demo's sleep plugin warns about its own settings when the target is under six hours. */
function pluginWarnings(state: DemoState): PluginWarning[] {
  const target = state.settings[SLEEP_PLUGIN]?.find((f) => f.key === "target")?.value;
  return target && "duration" in target && target.duration < TARGET_FLOOR_SECONDS
    ? [{ plugin: SLEEP_PLUGIN, severity: "info", message: "The sleep target is under 6 hours.", stale: false }]
    : [];
}

const isNight = (typeId: string) => typeId === NIGHT_TYPE_ID;

/**
 * The sleep plugin's standing proposals: a night for every date of the sample
 * week that has not been logged (the logged ones are stored items), unless a
 * stored night already covers it.
 */
export function sleepProposals(state: DemoState): Proposal[] {
  // A plugin that is switched off proposes nothing.
  if (state.roster.off.includes(SLEEP_PLUGIN)) return [];
  const stored = expand(state, "2026-10-01", "2026-12-31");
  const candidates: Proposal[] = SEED_NIGHTS.filter((n) => !n.actual).map((n) => ({
    plugin: SLEEP_PLUGIN,
    key: `sleep:${nightDate(n)}`,
    context_id: `proposal:${SLEEP_PLUGIN}:sleep:${nightDate(n)}`,
    type_id: NIGHT_TYPE_ID,
    title: "Sleep",
    date: nightDate(n),
    planned: { start: n.plan[0], end: n.plan[1] },
    plan: [],
    reason: "Your usual bedtime",
    mode: "standing",
    stale: false,
  }));
  const kept = new Set(standingNights(candidates, isNight, stored).map((o) => o.item_id));
  // A night that was accepted (it is a stored item now, whatever it was edited to) or dismissed is not on offer again.
  const taken = (p: Proposal) => state.dismissed.includes(`${p.plugin}/${p.key}`) || state.items.some((i) => i.source === p.key);
  return candidates.filter((p) => kept.has(p.context_id) && !taken(p));
}

/** Every proposal on offer in the demo: the sleep plugin's standing nights and the demo running plugin's ghosts. */
export function demoProposals(state: DemoState): Proposal[] {
  return [...sleepProposals(state), ...demoGhosts(state)];
}

/** Drops the attachments of the plugins that are switched off from an occupancy entry. */
function withoutSwitchedOff(entry: ItemOccupancy, off: readonly string[]): ItemOccupancy {
  if (off.length === 0) return entry;
  const attachments = entry.attachments.filter((a) => !off.includes(a.plugin));
  return { ...entry, attachments, occupied: occupiedWithActual(entry.planned, attachments.map((a) => a.span), entry.actual) };
}

/** The occupancy of every item of `from..=to` and the warnings the sleep rule draws from it (stored and standing nights alike). */
export function pluginOutputs(
  state: DemoState,
  from: DateString,
  to: DateString,
): { occupancy: Occupancy; warnings: Warning[]; dayWarnings: DayWarning[]; pluginWarnings: PluginWarning[] } {
  const off = state.roster.off;
  const all = expand(state, from, to);
  const nights = [
    ...all.filter((o) => o.type_id === NIGHT_TYPE_ID),
    ...standingNights(sleepProposals(state), isNight, all),
  ];
  const entries = all
    .filter((o) => o.type_id !== NIGHT_TYPE_ID && o.date >= from && o.date <= to)
    .map((o) => withoutSwitchedOff(occupancyOf(state, o), off));
  // Like the backend: the window's days, and the day before if the ghost's occupied time runs past midnight into it.
  const dayBefore = addDays(from, -1);
  const ghosts = demoGhosts(state)
    .map((g) => withoutSwitchedOff(ghostOccupancy(g), off))
    .filter((e) => (e.date >= from && e.date <= to) || (e.date === dayBefore && e.occupied.end > 1440));
  // The sleep plugin's warnings go with the plugin when it is switched off.
  const sleepOff = off.includes(SLEEP_PLUGIN);
  return {
    occupancy: { from, to, items: [...entries, ...ghosts] },
    warnings: sleepOff ? [] : entries.flatMap((e) => sleepWarning(e, nights) ?? []),
    dayWarnings: sleepOff ? [] : bookedDayWarnings(entries),
    pluginWarnings: sleepOff ? [] : pluginWarnings(state),
  };
}

/** The window the sample week's plugin state is computed for until the app reports another: the week and the day after it. */
export const DEFAULT_WINDOW = { from: "2026-10-12", to: addDays("2026-10-18", 1) };
