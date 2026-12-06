/**
 * How search hits are written in the palette: {@link searchRow} turns a hit
 * into a row (the highlighted title, the line under it and the note excerpt,
 * as the prototype's `runSearch` does), {@link rowLabel} gives the row's
 * accessible name and {@link groupRows} splits the rows into the runs that get a heading each.
 *
 * @module
 */
import type { ItemHit, Proposal, Rule, SearchHit, TodoHit } from "./api";
import { type DateString, formatDayShort, formatDayTitle, formatMonthDay, weekStart, weekdayShort } from "./dates";
import { type Segment, highlightSegments } from "./highlight";
import { MIN_QUERY_CHARS, commandSegments, words } from "./paletteCommands";
import { compareProposals } from "./proposals";
import { formatTime, formatTimeRange } from "./time";
import { blockLabel } from "./todos";

/** One line of the result list. */
export interface SearchRow {
  /** Whether the row is an item (or one of its notes), a todo or a proposal (D114). */
  kind: "item" | "todo" | "proposal";
  /** The title, or the todo's text, with the match marked. */
  title: Segment[];
  /** The line under the title: when the item is, or where the todo is. */
  sub: string;
  /** The note excerpt with the match marked; `null` when the note does not contain the query. */
  note: Segment[] | null;
  /** Whether the todo is done; always `false` for an item. */
  done: boolean;
  /** Whether an item hit's occurrence has an actual (drawn as a solid glyph); always `false` for a todo. */
  actual: boolean;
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
      actual: false,
    };
  }
  return {
    kind: "item",
    title: highlightSegments(hit.title, hit.title_match),
    sub: itemSub(hit),
    note: hit.note ? highlightSegments(hit.note.text, hit.note.highlight) : null,
    done: false,
    actual: hit.has_actual,
  };
}

/** A proposal the query found, with the match marked in its title. */
export interface ProposalMatch {
  proposal: Proposal;
  /** The title with every word of the query marked. */
  title: Segment[];
}

/**
 * The proposals `query` finds (D114): every word of the query is in the title
 * (anywhere, any case), in time order. Like the plugin commands, a query of
 * fewer than two characters finds nothing, so that Enter on one typed letter
 * does not open a proposal. The caller passes only what the grid would draw as
 * ghosts (`ghostProposals`).
 */
export function matchProposals(proposals: readonly Proposal[], query: string): ProposalMatch[] {
  const wanted = words(query);
  if (wanted.join(" ").length < MIN_QUERY_CHARS) return [];
  return [...proposals]
    .sort(compareProposals)
    .filter((p) => {
      const title = p.title.toLowerCase();
      return wanted.every((w) => title.includes(w));
    })
    .map((proposal) => ({ proposal, title: commandSegments(proposal.title, query) }));
}

/**
 * The row of a proposal (the design's `Proposal · Sat 9am`): the weekday and
 * start, with the date added outside the week of `today`, and `stale` after
 * the word Proposal for a stale one. The grid's dashed outline is its glyph.
 */
export function proposalRow(match: ProposalMatch, today: DateString): SearchRow {
  const { proposal } = match;
  const day = weekStart(proposal.date) === weekStart(today) ? "" : ` ${formatMonthDay(proposal.date)}`;
  const when = `${weekdayShort(proposal.date)}${day} ${formatTime(proposal.planned.start)}`;
  return {
    kind: "proposal",
    title: match.title,
    sub: `Proposal · ${proposal.stale ? "stale · " : ""}${when}`,
    note: null,
    done: false,
    actual: false,
  };
}

/** The accessible name of `row`: what a sighted user reads on it, as plain text, plus "actual logged" for a solid glyph (so it is not colour-only). */
export function rowLabel(row: SearchRow): string {
  const plain = (segments: Segment[]) => segments.map((s) => s.text).join("");
  return [plain(row.title), row.sub, row.actual ? "actual logged" : null, row.note ? plain(row.note) : null].filter(Boolean).join(", ");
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
