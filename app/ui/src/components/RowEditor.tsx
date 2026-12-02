import { For, Index, Show, createEffect, createSignal, createUniqueId, on } from "solid-js";
import type { CellValue, ColumnDef, Problem, RowValue, RowsSpec, Warning } from "../lib/api";
import { describedByIds } from "../lib/aria";
import { kindName } from "../lib/fieldKinds";
import { type DraftRow, carriedRow, cellWidth, committable, isReadyAsIs, missingRequired, moveRow, newRow, rowLimit, rowsProblems, setCell } from "../lib/rows";
import type { FieldWrite } from "../state/detail";
import { Button } from "./Button";
import { FieldWarnings } from "./FieldWarnings";
import { RowCell } from "./RowCell";
import { ProblemMessages, RowNotes } from "./RowNotes";
import { RowsHead } from "./RowsHead";

/** Props for {@link RowEditor}. */
export interface RowEditorProps {
  /** Names the table and its controls (`Climbs`, `Climbs row 2 Grade`): the field's label. */
  label: string;
  /** The columns and limits the field declares. */
  spec: RowsSpec;
  /** The stored rows. */
  rows: readonly RowValue[];
  /** Editing is off (the reason, if any, is the caller's to show). */
  disabled?: boolean;
  /** Warnings of the plugin's rules that point at this field: those with a row show under that row, the others under the table. */
  warnings?: readonly Warning[];
  /** Write the whole table. Resolves to what became of it: `invalid` may carry the problems to show under their cells. */
  onChange: (rows: RowValue[]) => Promise<FieldWrite>;
  /** Remove the field's value (the table was emptied). */
  onClear: () => Promise<FieldWrite>;
}

/** A row of the draft with the state the editor keeps beside it. */
interface Handle {
  id: number;
  row: () => RowValue;
  setRow: (row: RowValue) => void;
  touched: () => boolean;
  setTouched: (touched: boolean) => void;
}

/** The key of the typed text a cell refused: draft rows move, so it is the row's id and the column's key. */
const cellKey = (rowId: number, column: string): string => `${rowId}:${column}`;

/** A problem as it is shown: attached to the draft row's id (rows move), not its position. */
interface Shown {
  rowId: number | null;
  column: string | null;
  message: string;
}

/**
 * The editor of a `rows` field (contract 0.2): a table with a column per
 * declared column, a row per row, a control per cell by its kind (see
 * {@link RowCell}), "Add row", a remove button per row and Alt+↑ / Alt+↓ to
 * move the row you are in. The header is {@link RowsHead} and the line under a
 * row that has something to say is {@link RowNotes}; this component keeps the
 * draft and decides what is sent.
 *
 * The value is always written whole, so one edit is one undo step: a cell
 * edit, a removed row or a move sends the table once through `onChange`; the
 * last row removed clears the field through `onClear`. Before anything is
 * sent the table is checked the way the SDK checks it (required and unique
 * columns, cell bounds, the row limit; see `rowsProblems`) and each problem is
 * written in the notes line under its row (`Name: Required.`), which the
 * cell is described by; a table with problems is not sent and stays on screen
 * as it was typed. What the backend or the plugin's own validator refuses
 * comes back as problems with a row and a column and shows the same way; a
 * polite live region summarises the latest refusal.
 *
 * A table with a step-list column (`segments`) is too wide for a narrow pane,
 * so there (a container query on the editor, `.re[data-steps]`) each row
 * stacks: the text cells (their placeholder, unless the column has its own,
 * is the column's label, since the header is hidden) and the row's remove
 * button on the first line, then each other column as a labelled block (the
 * cell's `data-label`). The same
 * elements and names are used in both layouts, and the table roles are set
 * explicitly because a stacked table is no longer laid out as one.
 *
 * A row added with "Add row" starts with the columns' defaults. If those
 * already make a valid row it is part of the value at once; otherwise it is
 * left out of what is sent and of the checks until the user edits one of its
 * cells, and says "Not saved yet: fill in Name." meanwhile, so adding a row
 * does not flash errors. The editor keeps its rows while it is being edited;
 * it follows the stored value (an undo, a reload) when there is nothing
 * unsaved. Of several commits in flight only the latest decides what is shown.
 * Warnings that point at a row show under it while the rows on screen are the
 * stored ones.
 */
export function RowEditor(props: RowEditorProps) {
  const base = createUniqueId();
  let root: HTMLDivElement | undefined;
  let addButton: HTMLButtonElement | undefined;
  let nextId = 1;
  const handle = (row: RowValue, touched: boolean): Handle => {
    const [value, setValue] = createSignal(row);
    const [isTouched, setIsTouched] = createSignal(touched);
    return { id: nextId++, row: value, setRow: setValue, touched: isTouched, setTouched: setIsTouched };
  };
  const fromStored = (rows: readonly RowValue[]): Handle[] => rows.map((row) => handle(row, true));

  const [draft, setDraft] = createSignal<Handle[]>(fromStored(props.rows));
  const [shown, setShown] = createSignal<Shown[]>([]);
  /** Typed text a cell refused, by `rowId:column`. */
  const [refused, setRefused] = createSignal<Record<string, string>>({});
  const [general, setGeneral] = createSignal<string | null>(null);
  /** The draft holds something that was not saved: a commit is in flight, or the latest was refused or failed. */
  let unsaved = false;
  /** The number of the latest commit; an older one that finishes later changes nothing. */
  let latest = 0;
  /** Writes sent and not answered yet. */
  let inFlight = 0;

  const snapshot = (): DraftRow[] => draft().map((h) => ({ id: h.id, row: h.row(), touched: h.touched() }));
  const sameAsStored = (rows: readonly RowValue[]) => JSON.stringify(rows) === JSON.stringify(props.rows);
  /** Whether the rows on screen are the stored ones (nothing edited, refused or pending). */
  const inSync = () => sameAsStored(committable(snapshot()).rows);

  /** Problems of the value in terms of the draft: the row index of each is mapped through `at` to the id of the draft row; one whose row is gone becomes a table problem. */
  const attach = (problems: readonly Problem[], at: readonly number[], ids: readonly number[]): Shown[] =>
    problems.map((p) => ({
      rowId: p.row === null ? null : (ids[at[p.row] ?? -1] ?? null),
      column: p.column,
      message: p.message,
    }));

  /** Check the draft and, if it is fine and differs from what is stored, send it. */
  const commit = async (): Promise<void> => {
    const mine = ++latest;
    const entries = snapshot();
    const ids = entries.map((e) => e.id);
    const { rows, at } = committable(entries);
    const local = rowsProblems(props.spec, rows);
    setGeneral(null);
    setShown(attach(local, at, ids));
    if (local.length > 0) {
      unsaved = true;
      return;
    }
    // Equal to the stored value is nothing to send, unless an earlier write is still out: it would land after this and undo it.
    if (inFlight === 0 && sameAsStored(rows)) {
      unsaved = false;
      return;
    }
    // Unsaved until the answer says otherwise: the stored value is read again before the answer arrives, and that must not replace what is on screen.
    unsaved = true;
    inFlight += 1;
    const outcome = await (rows.length === 0 ? props.onClear() : props.onChange(rows)).finally(() => {
      inFlight -= 1;
    });
    if (mine !== latest) return;
    if ("ok" in outcome) {
      unsaved = false;
      return;
    }
    if ("invalid" in outcome) {
      const problems = outcome.problems ?? [];
      setShown(attach(problems, at, ids));
      if (problems.length === 0) setGeneral(outcome.invalid);
    }
  };

  // Follow the stored value when nothing unsaved is on screen (an undo, a reload).
  createEffect(
    on(
      () => props.rows,
      (rows) => {
        if (unsaved || inSync()) return;
        setDraft(fromStored(rows));
        setShown([]);
        setRefused({});
        setGeneral(null);
      },
      { defer: true },
    ),
  );

  const limit = () => rowLimit(props.spec);
  const atLimit = () => draft().length >= limit();

  /** Put the focus on the first control of row `n` (counted from 1), or on Add row. */
  const focusRow = (n: number, selector: string) =>
    queueMicrotask(() => root?.querySelector<HTMLElement>(`tbody[data-row="${n}"] ${selector}`)?.focus());
  const add = () => {
    if (atLimit()) return;
    // The row above lends its entry picks (a run on the same level is one pick away); they are not edits, so the row is saved when the user fills it in.
    const row = carriedRow(props.spec, draft().at(-1)?.row());
    const ready = isReadyAsIs(props.spec, newRow(props.spec), committable(snapshot()).rows);
    setDraft([...draft(), handle(row, ready)]);
    focusRow(draft().length, ":is(input, select, textarea, button)");
    if (ready) void commit();
  };
  const remove = (target: Handle) => {
    const at = draft().indexOf(target);
    setDraft(draft().filter((h) => h !== target));
    setShown(shown().filter((p) => p.rowId !== target.id));
    // Keep the focus where the user is: on the row that took this one's place, else the one before it, else Add row.
    if (draft().length > 0) focusRow(Math.min(at, draft().length - 1) + 1, ".re-actions button");
    else queueMicrotask(() => addButton?.focus());
    void commit();
  };
  const change = (target: Handle, key: string, value: CellValue | null) => {
    target.setRow(setCell(props.spec, target.row(), key, value));
    target.setTouched(true);
    void commit();
  };
  const move = (target: Handle, by: -1 | 1, control: HTMLElement) => {
    const at = draft().indexOf(target);
    const moved = moveRow(draft(), at, at + by);
    if (!moved) return;
    setDraft(moved);
    // Moving the row in the DOM drops the focus; put it back on the same control.
    queueMicrotask(() => {
      if (control.isConnected) control.focus();
    });
    void commit();
  };
  const onRowKeyDown = (e: KeyboardEvent, target: Handle) => {
    if (!e.altKey || e.ctrlKey || e.metaKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    e.stopPropagation();
    move(target, e.key === "ArrowUp" ? -1 : 1, e.target as HTMLElement);
  };

  const columns = () => props.spec.columns;
  /** Whether a column holds step lists, which are too wide for a table in a narrow pane: the editor stacks its rows there (see `.re[data-steps]` in `detail.css`). */
  const hasSteps = () => columns().some((c) => kindName(c.kind) === "segments");
  /** The column as its cell is given it. A stacked row has no header over its text cells, so they say what they are in their placeholder unless the column has one. */
  const cellColumn = (column: ColumnDef): ColumnDef =>
    hasSteps() && kindName(column.kind) === "text" && !column.placeholder ? { ...column, placeholder: column.label } : column;
  const cellProblems = (rowId: number, column: string): string[] => {
    const refusal = refused()[cellKey(rowId, column)];
    return [
      ...(refusal ? [refusal] : []),
      ...shown()
        .filter((p) => p.rowId === rowId && p.column === column)
        .map((p) => p.message),
    ];
  };
  const rowProblems = (rowId: number): string[] => shown().filter((p) => p.rowId === rowId && p.column === null).map((p) => p.message);
  const tableProblems = (): string[] => shown().filter((p) => p.rowId === null).map((p) => p.message);
  /** The warnings of the draft row at `index`: a warning's row counts the stored rows, which are the touched ones of the draft, so it is mapped through where those are (`at`). */
  const warningsOf = (index: number): Warning[] => {
    if (!inSync()) return [];
    const { at } = committable(snapshot());
    return (props.warnings ?? []).filter((w) => w.field?.row !== null && w.field?.row !== undefined && at[w.field.row] === index);
  };
  const tableWarnings = (): Warning[] => (props.warnings ?? []).filter((w) => w.field?.row === null || w.field?.row === undefined);
  /** What a new row still needs before it is saved, as a sentence, or `null`. */
  const pending = (row: Handle): string | null => {
    if (row.touched()) return null;
    const missing = missingRequired(props.spec, row.row());
    if (missing.length > 0) return `Not saved yet: fill in ${missing.join(", ")}.`;
    return Object.keys(row.row()).length > 0 ? "Not saved yet: change a cell to add it." : null;
  };
  const refuse = (rowId: number, column: string, message: string | null) => {
    const key = cellKey(rowId, column);
    const { [key]: _gone, ...rest } = refused();
    setRefused(message === null ? rest : { ...rest, [key]: message });
  };

  const cellErrorId = (row: Handle, column: string) => `${base}-${row.id}-${column}-error`;
  const rowErrorId = (row: Handle) => `${base}-${row.id}-row-error`;
  const tableErrorId = `${base}-table-error`;
  const hasNotes = (row: Handle, index: number) =>
    columns().some((c) => cellProblems(row.id, c.key).length > 0) || rowProblems(row.id).length > 0 || warningsOf(index).length > 0 || pending(row) !== null;
  /** The ids a cell is described by: its own problems and its row's. */
  const describedBy = (row: Handle, column: string): string | undefined =>
    describedByIds(cellProblems(row.id, column).length > 0 && cellErrorId(row, column), rowProblems(row.id).length > 0 && rowErrorId(row));

  /** The latest refusal in a sentence, for the live region. */
  const summary = (): string => {
    const index = (id: number | null) => draft().findIndex((h) => h.id === id);
    const parts = [
      ...columns().flatMap((c) => draft().flatMap((h) => cellProblems(h.id, c.key).map((m) => `${c.label}, row ${index(h.id) + 1}: ${m}`))),
      ...draft().flatMap((h) => rowProblems(h.id).map((m) => `Row ${index(h.id) + 1}: ${m}`)),
      ...tableProblems(),
      ...(general() ? [general() as string] : []),
    ];
    return parts.length === 0 ? "" : `${parts.length} ${parts.length === 1 ? "problem" : "problems"} in ${props.label}: ${parts.join("; ")}`;
  };

  return (
    <div class="re" ref={root} data-steps={hasSteps() ? "" : undefined}>
      <Show when={draft().length > 0} fallback={<p class="dp-hint">No rows yet.</p>}>
        <div class="re-scroll">
          <table class="re-table" role="table" aria-label={props.label} aria-describedby={tableProblems().length > 0 ? tableErrorId : undefined}>
            <RowsHead columns={columns()} />
            <For each={draft()}>
              {(row, index) => (
                <tbody class="re-row" role="rowgroup" data-row={index() + 1}>
                  <tr role="row" onKeyDown={(e) => onRowKeyDown(e, row)}>
                    <Index each={columns()}>
                      {(column) => (
                        <td role="cell" data-label={column().label} data-column={column().key} data-kind={kindName(column().kind)} data-width={cellWidth(column().kind)}>
                          <RowCell
                            column={cellColumn(column())}
                            value={row.row()[column().key]}
                            name={`${props.label} row ${index() + 1} ${column().label}`}
                            disabled={props.disabled}
                            invalid={cellProblems(row.id, column().key).length > 0}
                            required={column().required}
                            describedBy={describedBy(row, column().key)}
                            onChange={(value) => change(row, column().key, value)}
                            onRefused={(message) => refuse(row.id, column().key, message)}
                          />
                        </td>
                      )}
                    </Index>
                    <td role="cell" class="re-actions">
                      <Button variant="ghost" size="sm" icon aria-label={`Remove row ${index() + 1}`} disabled={props.disabled} onClick={() => remove(row)}>
                        ×
                      </Button>
                    </td>
                  </tr>
                  <Show when={hasNotes(row, index())}>
                    <RowNotes
                      columns={columns()}
                      rowNumber={index() + 1}
                      cellProblems={(column) => cellProblems(row.id, column)}
                      cellErrorId={(column) => cellErrorId(row, column)}
                      rowProblems={rowProblems(row.id)}
                      rowErrorId={rowErrorId(row)}
                      pending={pending(row)}
                      warnings={warningsOf(index())}
                    />
                  </Show>
                </tbody>
              )}
            </For>
          </table>
        </div>
      </Show>
      <FieldWarnings warnings={tableWarnings()} label={`Warnings about ${props.label}`} />
      <Show when={tableProblems().length > 0}>
        <p class="re-error re-table-error" id={tableErrorId}>
          <ProblemMessages messages={tableProblems()} />
        </p>
      </Show>
      <Show when={general()}>
        {(message) => (
          <p class="dp-error" role="alert">
            {message()}
          </p>
        )}
      </Show>
      <p class="visually-hidden" role="status" aria-live="polite">
        {summary()}
      </p>
      <div class="re-foot">
        <Button ref={addButton} variant="ghost" size="sm" class="oh-add" disabled={props.disabled || atLimit()} onClick={add}>
          Add row
        </Button>
        <Show when={atLimit() && Number.isFinite(limit())}>
          <span class="dp-hint">
            At most {limit()} {limit() === 1 ? "row" : "rows"}.
          </span>
        </Show>
        <Show when={draft().length > 1}>
          <span class="dp-hint">Alt+↑ or Alt+↓ moves the row you are in.</span>
        </Show>
      </div>
    </div>
  );
}
