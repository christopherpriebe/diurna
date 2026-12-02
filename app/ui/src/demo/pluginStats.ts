/**
 * The stats the demo's plugins report: the sleep plugin's `Sleep, avg` (logged
 * average against planned) and the running plugin's `Running` (kilometres
 * logged against planned), in the wording the built-in sleep plugin uses.
 * Computed from the demo state for the range on screen, which the host derives
 * from the visible window (`view_of_window`): the week keeps the design's
 * labels, any other range ends them with where it is ("Running, on Wed 14
 * Oct").
 *
 * @module
 */
import type { PluginStats } from "../lib/api";
import { type DateString, addDays, daysBetween, parseDate, weekStart, weekdayShort } from "../lib/dates";
import { standingNights } from "../lib/standing";
import { formatNumber } from "../lib/fieldInput";
import { formatDuration } from "../lib/timeInput";
import { numberOf } from "./fieldValues";
import { RUNNING_PLUGIN, RUN_TYPE_ID } from "./ghosts";
import { expand } from "./occurrences";
import { sleepProposals } from "./pluginState";
import { type DemoState, NIGHT_TYPE_ID } from "./store";

const SLEEP_PLUGIN = "core-sleep";

/** The range on screen, as the host's `View` is. */
export interface DemoView {
  kind: "day" | "week" | "month";
  start: DateString;
  end: DateString;
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"] as const;

/** `view_of_window` of the host: a window of one or two days is a day, three to eight a week, a longer one the calendar month of its middle day. */
export function viewOfWindow(from: DateString, to: DateString): DemoView {
  const days = daysBetween(from, to) + 1;
  if (days <= 2) return { kind: "day", start: from, end: from };
  if (days <= 7) return { kind: "week", start: from, end: to };
  if (days === 8) return { kind: "week", start: from, end: addDays(to, -1) };
  const middle = parseDate(addDays(from, Math.floor(days / 2)));
  const pad = (n: number) => String(n).padStart(2, "0");
  const start = `${middle.year}-${pad(middle.month)}-01`;
  const next = middle.month === 12 ? `${middle.year + 1}-01-01` : `${middle.year}-${pad(middle.month + 1)}-01`;
  return { kind: "month", start, end: addDays(next, -1) };
}

/** `View::phrase` of the SDK: where the range is, to end a label with. */
export function viewPhrase(view: DemoView, today: DateString): string {
  const current = view.start <= today && today <= view.end;
  const { month, day, year } = parseDate(view.start);
  const name = MONTHS[month - 1] ?? "";
  if (view.kind === "day") return current ? "today" : `on ${weekdayShort(view.start)} ${day} ${name}`;
  if (view.kind === "week") return current ? "this week" : `in the week of ${day} ${name}`;
  return current ? "this month" : `in ${name} ${year}`;
}

/** The mean of `values`, or `null` for none. */
const mean = (values: readonly number[]): number | null =>
  values.length === 0 ? null : values.reduce((sum, v) => sum + v, 0) / values.length;

/** The sleep line: `logged / planned`, `— / planned` before a night is logged, or no schedule. */
function sleepStats(state: DemoState, first: DateString, last: DateString, label: string): PluginStats {
  const all = expand(state, first, last);
  const nights = [
    ...all.filter((o) => o.type_id === NIGHT_TYPE_ID),
    ...standingNights(sleepProposals(state), (t) => t === NIGHT_TYPE_ID, all),
  ].filter((o) => o.date >= first && o.date <= last);
  const planned = mean(nights.map((o) => o.planned.end - o.planned.start));
  const logged = mean(nights.flatMap((o) => (o.actual ? [o.actual.end - o.actual.start] : [])));
  let value = "no sleep schedule";
  if (planned !== null) value = `${logged === null ? "—" : formatDuration(logged)} / ${formatDuration(planned)}`;
  return { plugin: SLEEP_PLUGIN, stats: [{ label, value }], stale: false };
}

/** The running line: kilometres logged over kilometres planned, or none without runs. */
function runningStats(state: DemoState, first: DateString, last: DateString, label: string): PluginStats {
  const runs = expand(state, first, last).filter((o) => o.type_id === RUN_TYPE_ID && o.date >= first && o.date <= last);
  const km = (phase: "plan" | "actual") =>
    runs.reduce((sum, o) => sum + (numberOf(state, o.item_id, o.date, RUNNING_PLUGIN, phase, "distance") ?? 0), 0);
  const stats = runs.length === 0 ? [] : [{ label, value: `${formatNumber(km("actual"))} / ${formatNumber(km("plan"))} km` }];
  return { plugin: RUNNING_PLUGIN, stats, stale: false };
}

/** The stats of every demo plugin that has any, for the range on screen (`view`; the week of `today` without one). */
export function demoStats(state: DemoState, today: DateString, view?: DemoView): PluginStats[] {
  const first = weekStart(today);
  const range: DemoView = view ?? { kind: "week", start: first, end: addDays(first, 6) };
  const thisWeek = range.kind === "week" && range.start <= today && today <= range.end;
  const words = viewPhrase(range, today);
  const stats = [
    sleepStats(state, range.start, range.end, thisWeek ? "Sleep, avg" : `Sleep, avg, ${words}`),
    runningStats(state, range.start, range.end, thisWeek ? "Running" : `Running, ${words}`),
  ];
  // A plugin that is switched off is not asked: it has no stats.
  return stats.map((s) => (state.roster.off.includes(s.plugin) ? { ...s, stats: [] } : s));
}
