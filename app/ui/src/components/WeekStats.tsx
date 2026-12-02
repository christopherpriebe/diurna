import { For, Show, createUniqueId } from "solid-js";
import { type DateString, formatDayShort, formatMonthTitle, formatWeekOf, parseDate, weekStart } from "../lib/dates";
import { rangePhrase, withoutRange } from "../lib/pluginStats";
import type { ViewMode } from "../lib/view";
import { type StatRow, type WeekStats as WeekStatsData, statRows } from "../lib/weekStats";

/** Props for {@link WeekStats}. */
export interface WeekStatsProps {
  /** The core's numbers to show (task blocks). */
  stats: WeekStatsData;
  /** The plugins' rows (`pluginStatRows`), shown above the core's. */
  pluginRows?: readonly StatRow[];
  /** Any date of the week the numbers are for. */
  week: DateString;
  /** Today, to tell the current week from another. */
  today: DateString;
  /** The view on screen; the plugins' rows summarise its range. Defaults to the week. */
  mode?: ViewMode;
  /** The selected day, which names the range of a day or month view. */
  selected?: DateString;
}

/** The heading of the plugins' rows in a day or month view: `Today`, `Tue, Oct 13`, `This month`, `November 2026`. */
function rangeHeading(mode: ViewMode, selected: DateString, today: DateString): string {
  if (mode === "day") return selected === today ? "Today" : formatDayShort(selected);
  const here = parseDate(selected);
  const now = parseDate(today);
  return here.year === now.year && here.month === now.month ? "This month" : formatMonthTitle(selected);
}

/**
 * The sidebar's "This week" block (design: `Sleep, avg  6h 58m / 7h 30m`,
 * `Running  6 / 27 km`, `Task blocks  ...`): the plugins' stats as they worded
 * them, then the core's task-block row, each with its sentence as tooltip (and
 * for assistive technology where the value alone does not say it), and the key
 * to the grid's two fills. A stale plugin line is faint and says so. The
 * heading names the week (`Week of Oct 19`) unless it is the current one. The
 * plugins' rows are for the range on screen (the backend passes the visible
 * window to `summarize`, contract 0.2): in the week view they share the block
 * with the week's task blocks, in a day or month view they get a block of
 * their own under the heading of their range, so they are never read as the
 * week's.
 */
export function WeekStats(props: WeekStatsProps) {
  const headingId = createUniqueId();
  const rangeId = createUniqueId();
  const isCurrent = () => weekStart(props.week) === weekStart(props.today);
  const mode = () => props.mode ?? "week";
  /** The plugins' rows under the heading of their range, which says what the label need not repeat (`Sleep, avg, this month` under `This month`). */
  const pluginRows = () => withoutRange(props.pluginRows ?? [], rangePhrase(mode(), props.selected ?? props.today, props.today));
  /** In a day or month view the plugins' rows leave the week's block for one of their own. */
  const apart = () => mode() !== "week" && pluginRows().length > 0;
  const weekRows = () => (apart() ? [] : pluginRows());
  const rows = (list: readonly StatRow[]) => (
    <For each={list}>
      {(row) => (
        <>
          <dt>{row.label}</dt>
          <dd title={row.note ?? row.source} data-stale={row.stale ? "true" : undefined}>
            <span class="sb-stat-value">{row.value}</span>
            {row.note && <span class="visually-hidden">. {row.note}</span>}
          </dd>
        </>
      )}
    </For>
  );
  return (
    <>
      <Show when={apart()}>
        <section class="sb-stats" aria-labelledby={rangeId}>
          <h2 id={rangeId} class="sb-label">
            {rangeHeading(mode(), props.selected ?? props.today, props.today)}
          </h2>
          <dl class="sb-stat-grid">{rows(pluginRows())}</dl>
        </section>
      </Show>
      <section class="sb-stats" aria-labelledby={headingId}>
        <h2 id={headingId} class="sb-label">
          {isCurrent() ? "This week" : formatWeekOf(props.week)}
        </h2>
        <dl class="sb-stat-grid">{rows([...weekRows(), ...statRows(props.stats)])}</dl>
        <ul class="sb-key" aria-label="Key">
          <li>
            <span class="sb-sw sb-sw-plan" aria-hidden="true" />
            Planned time
          </li>
          <li>
            <span class="sb-sw sb-sw-actual" aria-hidden="true" />
            What actually happened
          </li>
          <li>
            <span class="sb-sw sb-sw-overhead" aria-hidden="true" />
            Overhead (commute, shower…)
          </li>
        </ul>
      </section>
    </>
  );
}
