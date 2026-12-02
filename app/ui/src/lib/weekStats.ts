/**
 * The core's own "This week" numbers of the sidebar: task-block time done
 * against planned, computed from the week's occurrences. Pure; the row is
 * written in the design's compact form (`5h 15m / 9h`) with the prototype's
 * sentence kept as a longer note. The other rows (sleep, running...) are the
 * plugins' stats (see `pluginStats`).
 */
import { tallyTotals } from "./blockTally";
import type { BlockLoad, Occurrence } from "./api";
import { type DateString, type Minutes, addDays } from "./dates";
import { type RunningTimer, withRunning } from "./running";
import { BLOCK_TYPE_ID } from "./todos";
import { formatDuration } from "./timeInput";

/** The numbers behind the sidebar's week stats. */
export interface WeekStats {
  /** Number of task blocks planned this week. */
  blockCount: number;
  /** Total planned minutes of the task blocks. */
  blockPlanned: Minutes;
  /** Total minutes the task blocks actually took (a running timer counts up to now). */
  blockDone: Minutes;
  /** Done leaves of the todos linked to the week's task blocks. */
  todosDone: number;
  /** Leaves linked to the week's task blocks, done or open. */
  todosLinked: number;
}

/** Length in minutes of a span. */
const length = (span: { start: Minutes; end: Minutes }): Minutes => span.end - span.start;

/**
 * The week starting `weekStart` (a Monday) in numbers. Only occurrences that
 * start on one of its seven days count, so the store's lookback day and the
 * day after the week are ignored. A running timer on a task block counts
 * with its live span up to `nowMs`. `loads` are the block loads (D59); those
 * of the week's days give the todos done and linked.
 */
export function weekStats(
  occurrences: readonly Occurrence[],
  weekStart: DateString,
  running: RunningTimer | null = null,
  nowMs = 0,
  loads: readonly Pick<BlockLoad, "date" | "linked_open" | "linked_done">[] = [],
): WeekStats {
  const last = addDays(weekStart, 6);
  const week = occurrences.filter((o) => o.date >= weekStart && o.date <= last);

  const blocks = withRunning(
    week.filter((o) => o.type_id === BLOCK_TYPE_ID),
    running,
    nowMs,
  );
  const todos = tallyTotals(loads.filter((l) => l.date >= weekStart && l.date <= last));
  return {
    blockCount: blocks.length,
    blockPlanned: blocks.reduce((sum, o) => sum + length(o.planned), 0),
    blockDone: blocks.reduce((sum, o) => sum + (o.actual ? length(o.actual) : 0), 0),
    todosDone: todos.done,
    todosLinked: todos.linked,
  };
}

/** One line of the stats: a label, the compact value and the longer sentence for assistive technology and the tooltip. */
export interface StatRow {
  /** What is measured, e.g. `Task blocks` or a plugin's `Sleep, avg`. */
  label: string;
  /** The figure as the design writes it, e.g. `6h 58m / 7h 30m`. */
  value: string;
  /** The same in words, as the prototype put it; `null` when the value says it all. */
  note: string | null;
  /** The plugin whose stats this row is, as the tooltip names it; absent for the core's own rows. */
  source?: string;
  /** The plugin could not update it: this is its last good value. */
  stale?: boolean;
}

/**
 * The core's rows of the "This week" list: task blocks read `done / planned`,
 * or `none planned`; "Todos in blocks" reads `done / linked` and is left out
 * when nothing is linked to the week's blocks.
 */
export function statRows(stats: WeekStats): StatRow[] {
  return stats.todosLinked > 0 ? [blocksRow(stats), todosRow(stats)] : [blocksRow(stats)];
}

/** The todo line: leaves done of the leaves linked to the week's blocks. */
function todosRow(stats: WeekStats): StatRow {
  const { todosDone: done, todosLinked: linked } = stats;
  return {
    label: "Todos in blocks",
    value: `${done} / ${linked}`,
    note: `${done} of ${linked} ${linked === 1 ? "todo" : "todos"} in blocks done`,
  };
}

/** The task-block line: `done / planned` or none planned. */
function blocksRow(stats: WeekStats): StatRow {
  const label = "Task blocks";
  if (stats.blockCount === 0) return { label, value: "none planned", note: "None planned" };
  const done = formatDuration(stats.blockDone);
  const planned = formatDuration(stats.blockPlanned);
  return { label, value: `${done} / ${planned}`, note: `${done} done of ${planned} planned` };
}
