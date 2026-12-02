/**
 * How search hits are written in the palette: {@link searchRow} turns a hit
 * into a row (the highlighted title, the line under it and the note excerpt,
 * as the prototype's `runSearch` does), {@link rowLabel} gives the row's
 * accessible name and {@link groupRows} splits the rows into the runs that get a heading each.
 *
 * @module
 */
import type { ItemHit, Rule, SearchHit, TodoHit } from "./api";
import { type DateString, formatDayShort, formatDayTitle } from "./dates";
import { type Segment, highlightSegments } from "./highlight";
import { formatTimeRange } from "./time";
import { blockLabel } from "./todos";

/** One line of the result list. */
export interface SearchRow {
  /** Whether the hit is an item (or one of its notes) or a todo. */
  kind: "item" | "todo";
  /** The title, or the todo's text, with the match marked. */
  title: Segment[];
  /** The line under the title: when the item is, or where the todo is. */
  sub: string;
  /** The note excerpt with the match marked; `null` when the note does not contain the query. */
  note: Segment[] | null;
  /** Whether the todo is done; always `false` for an item. */
  done: boolean;
}

const RULE_LABELS: Readonly<Record<Rule, string>> = {
  daily: "Every day",
  weekdays: "Weekdays",
  weekly: "Weekly",
};

/**
 * The line under an item hit: `Tue, Oct 13, 2026, 9–11am` for a one-off,
 * `Every day, next Tue, Oct 13, 9–11am` (or `last`) for a series and
 * `Tue, Oct 13, 2026, 9–11am` for a day note.
 */
function itemSub(hit: ItemHit): string {
  const range = formatTimeRange(hit.start_min, hit.start_min + hit.dur_min, hit.date);
  const kind = hit.kind;
  const when =
    kind.type === "series"
      ? `${RULE_LABELS[kind.rule]}, ${kind.upcoming ? "next" : "last"} ${formatDayShort(hit.date)}`
      : formatDayTitle(hit.date);
  return `${when}, ${range}`;
}

/**
 * The line under a todo hit: `Todo, done, in Essay draft, Wed 2pm` or `Todo, in inbox`,
 * with `, under Write report › Draft` for a subtask. The block is the nearest
 * link: the todo's own or the one that covers it.
 */
function todoSub(hit: TodoHit, today: DateString): string {
  const { done } = hit.todo;
  const cover = hit.covered_by;
  const link = hit.todo.link;
  const where = cover
    ? blockLabel(cover.block_title, cover.date, cover.block_start_min, today)
    : link
      ? blockLabel(hit.block_title ?? "", link.date, hit.block_start_min ?? 0, today)
      : "inbox";
  const under = hit.path.length > 0 ? `, under ${hit.path.join(" › ")}` : "";
  return `Todo${done ? ", done" : ""}, in ${where}${under}`;
}

/** Write `hit` as a row of the palette; `today` shortens the labels of this week's blocks. */
export function searchRow(hit: SearchHit, today: DateString): SearchRow {
  if (hit.type === "todo") {
    return {
      kind: "todo",
      title: highlightSegments(hit.todo.text, hit.text_match),
      sub: todoSub(hit, today),
      note: null,
      done: hit.todo.done,
    };
  }
  return {
    kind: "item",
    title: highlightSegments(hit.title, hit.title_match),
    sub: itemSub(hit),
    note: hit.note ? highlightSegments(hit.note.text, hit.note.highlight) : null,
    done: false,
  };
}

/** The accessible name of `row`: what a sighted user reads on it, as plain text. */
export function rowLabel(row: SearchRow): string {
  const plain = (segments: Segment[]) => segments.map((s) => s.text).join("");
  return [plain(row.title), row.sub, row.note ? plain(row.note) : null].filter(Boolean).join(", ");
}

/** A run of rows of one kind, shown under one heading. */
export interface RowGroup {
  kind: SearchRow["kind"];
  /** Index of the first row of the run among all rows. */
  start: number;
  rows: SearchRow[];
}

/** Split `rows` into runs of the same kind, in order (the backend lists items before todos, but this does not rely on it). */
export function groupRows(rows: readonly SearchRow[]): RowGroup[] {
  const groups: RowGroup[] = [];
  rows.forEach((row, index) => {
    const last = groups[groups.length - 1];
    if (last && last.kind === row.kind) last.rows.push(row);
    else groups.push({ kind: row.kind, start: index, rows: [row] });
  });
  return groups;
}
