/**
 * Rows fields (contract 0.2): the pure side of the row editor. A `rows` value
 * is a list of rows, each an object of cells keyed by column. This module
 * checks a table the way the SDK's `FieldDef::check` does (so a bad cell is
 * marked before anything is sent; the backend and the plugin's own validator
 * judge it again), builds and changes rows, and works out which rows of an
 * editor's draft are sent.
 *
 * Like `fieldInput`, the checks are a mirror of the Rust rules and change
 * with them.
 */
import type { CellValue, ColumnDef, FieldDef, Problem, RowValue, RowsSpec } from "./api";
import { refCollectionOf } from "./collections";
import { kindHolds, kindName, numberSpecOf } from "./fieldKinds";
import { valueProblem } from "./fieldInput";
import { byteLength, stepsProblem } from "./steps";

/** Most rows in one table (the SDK's `MAX_ROWS`). */
export const MAX_ROWS = 200;

/** Largest encoded table, in bytes of its JSON form (the SDK's `MAX_VALUE_BYTES`). */
export const MAX_VALUE_BYTES = 64 * 1024;

/** A column as the field it is, for parsing and checking typed text. */
export function columnField(column: ColumnDef): FieldDef {
  return { key: column.key, label: column.label, kind: column.kind, phase: "both", help: column.help ?? null, placeholder: column.placeholder ?? null };
}

/** How much room the cells of a column need, see {@link cellWidth}. */
export type CellWidth = "narrow" | "mid" | "wide" | "text";

/**
 * How much room a column's cells need: `narrow` for a number bounded below a
 * thousand and for a time of day (a percentage, a count, `24:00`), `mid` for
 * a duration (`1h 20m`), `text` for text and `wide` for what a long value can
 * go into (an ID, an unbounded number).
 */
export function cellWidth(kind: ColumnDef["kind"]): CellWidth {
  const number = numberSpecOf(kind);
  if (number) return number.max !== null && Math.abs(number.max) < 1000 && (number.min === null || Math.abs(number.min) < 1000) ? "narrow" : "wide";
  switch (kindName(kind)) {
    case "time":
      return "narrow";
    case "duration":
      return "mid";
    case "text":
      return "text";
    default:
      return "wide";
  }
}

/** Why `value` does not fit `column`, or `null`. */
function cellProblem(column: ColumnDef, value: CellValue): string | null {
  const field = columnField(column);
  if (!kindHolds(column.kind, value)) return `${column.label} has the wrong kind of value.`;
  if ("ref" in value && value.ref === "") return `${column.label} is empty.`;
  if ("segments" in value) return stepsProblem(value.segments);
  return valueProblem(field, value);
}

/** The most rows a field of `spec` takes: its own maximum, and never more than the SDK's {@link MAX_ROWS}. */
export const rowLimit = (spec: RowsSpec): number => Math.min(spec.max_rows ?? MAX_ROWS, MAX_ROWS);

/** The word for a number of rows in a message. */
const rowsWord = (n: number): string => `${n} ${n === 1 ? "row" : "rows"}`;

/**
 * Everything wrong with `rows` as a value of a field of `spec`, as the SDK's
 * `FieldDef::check` finds it but all at once, so each can be marked at its
 * cell: more rows than allowed, a required cell missing, a cell that does not
 * fit its column, a value repeated in a `unique` column (the later row is
 * flagged) and a table over 64 KiB. Cells of columns the field no longer
 * declares are kept and not judged.
 */
export function rowsProblems(spec: RowsSpec, rows: readonly RowValue[]): Problem[] {
  const problems: Problem[] = [];
  const limit = rowLimit(spec);
  if (rows.length > limit) problems.push({ row: null, column: null, field: null, message: `At most ${rowsWord(limit)}.` });
  rows.forEach((row, index) => {
    for (const column of spec.columns) {
      const value = row[column.key];
      if (value === undefined) {
        if (column.required) problems.push({ row: index, column: column.key, field: null, message: "Required." });
        continue;
      }
      const message = cellProblem(column, value);
      if (message !== null) problems.push({ row: index, column: column.key, field: null, message });
    }
  });
  for (const key of spec.unique) {
    const seen = new Set<string>();
    rows.forEach((row, index) => {
      const value = row[key];
      if (value === undefined) return;
      const id = JSON.stringify(value);
      if (seen.has(id)) problems.push({ row: index, column: key, field: null, message: "Already used in another row." });
      seen.add(id);
    });
  }
  if (problems.length === 0 && byteLength(JSON.stringify({ rows })) > MAX_VALUE_BYTES) {
    problems.push({ row: null, column: null, field: null, message: "The table is too large to store (at most 64 KiB)." });
  }
  return problems;
}

/** A new row with the columns' defaults filled in (the prefill is the editor's; nothing else supplies defaults). */
export function newRow(spec: RowsSpec): RowValue {
  const row: RowValue = {};
  for (const column of spec.columns) if (column.default) row[column.key] = column.default;
  return row;
}

/**
 * A new row that starts with the entry picks of `above` (the row it is added
 * under): the `ref` cells are copied as defaults, so entering runs on one
 * level is one pick. They are not edits: whether the row is part of the value
 * is decided on {@link newRow} alone, so it is saved only once the user edits
 * a cell.
 */
export function carriedRow(spec: RowsSpec, above: RowValue | undefined): RowValue {
  const row = newRow(spec);
  if (!above) return row;
  for (const column of spec.columns) {
    const cell = above[column.key];
    if (cell !== undefined && refCollectionOf(column.kind) !== null) row[column.key] = cell;
  }
  return setCellsInOrder(spec, row);
}

/** `row` with its cells in the order of the columns. */
function setCellsInOrder(spec: RowsSpec, row: RowValue): RowValue {
  const next: RowValue = {};
  for (const column of spec.columns) {
    const cell = row[column.key];
    if (cell !== undefined) next[column.key] = cell;
  }
  return next;
}

/** The labels of the required columns `row` has no value for. */
export function missingRequired(spec: RowsSpec, row: RowValue): string[] {
  return spec.columns.filter((c) => c.required && row[c.key] === undefined).map((c) => c.label);
}

/**
 * Whether a new row can be part of the value as it is: it has cells (column
 * defaults), nothing required is missing and, next to the rows already in the
 * value (`others`), it repeats no value of a `unique` column, so there is
 * nothing more to type before it is a valid row. Such a row is added to the
 * value at once; any other waits until the user edits one of its cells. A
 * problem of another row does not make it wait.
 */
export function isReadyAsIs(spec: RowsSpec, row: RowValue, others: readonly RowValue[] = []): boolean {
  if (Object.keys(row).length === 0) return false;
  return !rowsProblems(spec, [...others, row]).some((p) => p.row === others.length);
}

/** `row` with the cell of `key` set to `value`, or removed for `null`; cells stay in column order, those of undeclared columns last. The row given is not changed. */
export function setCell(spec: RowsSpec, row: RowValue, key: string, value: CellValue | null): RowValue {
  const next: RowValue = {};
  const cells = { ...row };
  if (value === null) delete cells[key];
  else cells[key] = value;
  for (const column of spec.columns) {
    const cell = cells[column.key];
    if (cell !== undefined) next[column.key] = cell;
  }
  for (const [k, cell] of Object.entries(cells)) if (!(k in next)) next[k] = cell;
  return next;
}

/** `list` with the item at `from` moved to `to`; `null` if `to` is outside the list. */
export function moveRow<T>(list: readonly T[], from: number, to: number): T[] | null {
  if (to < 0 || to >= list.length || from < 0 || from >= list.length) return null;
  const next = [...list];
  const [moved] = next.splice(from, 1);
  next.splice(to, 0, moved as T);
  return next;
}

/** A row of an editor's draft: the row, and whether the user has changed it since it was added. */
export interface DraftRow {
  /** Stable identity, so a row keeps its DOM while the list moves around it. */
  id: number;
  row: RowValue;
  /** The user edited a cell of it. A row added and left alone is not part of the value. */
  touched: boolean;
}

/** The rows of a draft that are part of the value (stored ones and touched ones), and the index each has in the draft. */
export function committable(draft: readonly DraftRow[]): { rows: RowValue[]; at: number[] } {
  const rows: RowValue[] = [];
  const at: number[] = [];
  draft.forEach((entry, index) => {
    if (!entry.touched) return;
    rows.push(entry.row);
    at.push(index);
  });
  return { rows, at };
}
