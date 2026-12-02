/**
 * The plugins' lines of the sidebar's "This week" block (`Sleep, avg  6h 58m / 7h 30m`,
 * `Running  6 / 27 km`): each plugin's `stats` as the plugin worded them, in
 * the order of the plugin list. Pure.
 */
import type { Plugin, PluginStats } from "./api";
import { type DateString, addDays, daysInMonth, monthShort, monthStart, parseDate, weekStart, weekdayShort } from "./dates";
import type { ViewMode } from "./view";
import type { StatRow } from "./weekStats";

/**
 * The range on screen in words, as the SDK's `View::phrase` says it: `today`,
 * `on Tue 13 Oct`, `this week`, `in the week of 12 Oct`, `this month`,
 * `in Nov 2026`. The range is the selected day, its week (Monday to Sunday) or
 * its calendar month, like the view the backend gives the plugins.
 */
export function rangePhrase(mode: ViewMode, selected: DateString, today: DateString): string {
  const start = mode === "day" ? selected : mode === "week" ? weekStart(selected) : monthStart(selected);
  const end = mode === "day" ? selected : mode === "week" ? addDays(start, 6) : addDays(start, daysInMonth(selected) - 1);
  const current = start <= today && today <= end;
  const { day, year } = parseDate(start);
  const name = monthShort(start);
  if (mode === "day") return current ? "today" : `on ${weekdayShort(start)} ${day} ${name}`;
  if (mode === "week") return current ? "this week" : `in the week of ${day} ${name}`;
  return current ? "this month" : `in ${name} ${year}`;
}

/**
 * `rows` without the range phrase at the end of a label ("Sleep, avg, this
 * month" becomes "Sleep, avg"): the rows sit under a heading that names the
 * range, so the label need not say it again. A label that ends with another
 * phrase is left alone.
 */
export function withoutRange(rows: readonly StatRow[], phrase: string): StatRow[] {
  const tail = `, ${phrase}`;
  return rows.map((row) => (row.label.endsWith(tail) ? { ...row, label: row.label.slice(0, -tail.length) } : row));
}

/**
 * The rows for `stats`, plugins in the order of `plugins` (plugins that are
 * not listed last), each plugin's lines in its own order. A plugin whose
 * latest summary failed keeps its last lines, marked stale.
 */
export function pluginStatRows(stats: readonly PluginStats[], plugins: readonly Plugin[]): StatRow[] {
  const order = (id: string) => {
    const at = plugins.findIndex((p) => p.id === id);
    return at < 0 ? plugins.length : at;
  };
  const name = (id: string) => plugins.find((p) => p.id === id)?.name ?? id;
  return stats
    .map((entry, i) => ({ entry, i }))
    .sort((a, b) => order(a.entry.plugin) - order(b.entry.plugin) || a.i - b.i)
    .flatMap(({ entry }) =>
      entry.stats.map(
        (line): StatRow => ({
          label: line.label,
          value: line.value,
          note: entry.stale ? `Last known value; ${name(entry.plugin)} could not update it` : null,
          source: name(entry.plugin),
          ...(entry.stale ? { stale: true } : {}),
        }),
      ),
    );
}
