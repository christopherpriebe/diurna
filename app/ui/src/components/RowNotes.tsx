import { For, Index, Show } from "solid-js";
import type { ColumnDef, Warning } from "../lib/api";
import { FieldWarnings } from "./FieldWarnings";

/** Props for {@link ProblemMessages}. */
export interface ProblemMessagesProps {
  /** The messages of one problem, in order. */
  messages: readonly string[];
}

/** The messages of a problem, one after the other. */
export function ProblemMessages(props: ProblemMessagesProps) {
  return <For each={props.messages}>{(message) => <span class="re-message">{message} </span>}</For>;
}

/** Props for {@link RowNotes}. */
export interface RowNotesProps {
  /** The columns the field declares, in order. */
  columns: readonly ColumnDef[];
  /** The row's position, counted from 1: names its warnings. */
  rowNumber: number;
  /** The messages refused for the cell of a column. */
  cellProblems: (column: string) => string[];
  /** The id of the element that lists a column's problems, which the cell is described by. */
  cellErrorId: (column: string) => string;
  /** The messages about the row as a whole. */
  rowProblems: readonly string[];
  /** The id of the element that lists the row's problems. */
  rowErrorId: string;
  /** What the row still needs before it is saved (see `missingRequired`), or `null`. */
  pending: string | null;
  /** The warnings of the plugin's rules that point at this row. */
  warnings: readonly Warning[];
}

/**
 * The notes line under a row of the editor, a table row of its own spanning
 * all columns: the problems of its cells (`Name: Required.`, the column's
 * label left off a message that already starts with it), the problems of the
 * row, what it still needs before it is saved, and the plugin's warnings about
 * it. The cells are described by the ids of the problem lists here.
 */
export function RowNotes(props: RowNotesProps) {
  return (
    <tr class="re-notes" role="row">
      <td role="cell" colSpan={props.columns.length + 1}>
        <ul class="re-problems">
          <Index each={props.columns}>
            {(column) => (
              <Show when={props.cellProblems(column().key).length > 0}>
                <li class="re-error" id={props.cellErrorId(column().key)}>
                  {/* A message that already starts with the column's name ("Grade must be at most 9.") needs no prefix. */}
                  <Show when={!props.cellProblems(column().key).every((m) => m.startsWith(column().label))}>
                    <span class="re-col">{column().label}: </span>
                  </Show>
                  <ProblemMessages messages={props.cellProblems(column().key)} />
                </li>
              </Show>
            )}
          </Index>
          <Show when={props.rowProblems.length > 0}>
            <li class="re-error" id={props.rowErrorId}>
              <ProblemMessages messages={props.rowProblems} />
            </li>
          </Show>
          <Show when={props.pending}>{(text) => <li class="re-pending">{text()}</li>}</Show>
        </ul>
        <FieldWarnings warnings={props.warnings} label={`Warnings about row ${props.rowNumber}`} />
      </td>
    </tr>
  );
}
