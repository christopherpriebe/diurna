import { Match, Switch, createUniqueId } from "solid-js";
import type { CellValue, ColumnDef, Segment } from "../lib/api";
import { choiceOf, choicesChosen, choicesOf, flagOf, inputModeOf, multiChoicesOf, stepsIn, textInputType } from "../lib/fieldKinds";
import { inputText, parseFieldInput } from "../lib/fieldInput";
import { refCollectionOf, refKeyOf } from "../lib/collections";
import { columnField } from "../lib/rows";
import { ChoiceChips } from "./ChoiceChips";
import { ChoiceOptions } from "./ChoiceOptions";
import { CommitInput } from "./CommitInput";
import { OverheadSteps } from "./OverheadSteps";
import { RefPicker } from "./RefPicker";

/** Props for {@link RowCell}. */
export interface RowCellProps {
  /** The column the cell is in. */
  column: ColumnDef;
  /** The cell's value; `undefined` when the row has none. */
  value: CellValue | undefined;
  /** Accessible name of the control, such as `Climbs row 2 Grade`. */
  name: string;
  /** No edit is possible now. */
  disabled?: boolean;
  /** The cell is marked as refused. */
  invalid?: boolean;
  /** The column is required: the control is marked `aria-required`. */
  required?: boolean;
  /** Id of the element that describes the cell (its error). */
  describedBy?: string;
  /** The user changed the cell: its new value, or `null` for an emptied cell. */
  onChange: (value: CellValue | null) => void;
  /** Typed text the column's kind refuses: the message to show under the cell (`null` once the cell is fine again). */
  onRefused: (message: string | null) => void;
}

/** A cell value is a field value without `rows`, so a parsed one fits a cell. */
const asCell = (value: object): CellValue => value as CellValue;

/**
 * The control of one cell of a table row, by the column's kind: a checkbox
 * (`flag`), a select (`choice`), toggle chips (`choices`), the overhead step
 * rows (`segments`), the entry picker of a collection ({@link RefPicker}, for
 * `ref`) or a text field (text, number, duration, time, day; a multi-line
 * text a text area). Typed
 * text is read with the same rules as a field of that kind
 * ({@link parseFieldInput}), so a refusal reads the same in a table as in the
 * grid. The cell only reports changes; the editor decides when to send.
 */
export function RowCell(props: RowCellProps) {
  const id = createUniqueId();
  const kind = () => props.column.kind;
  const field = () => columnField(props.column);
  const commit = (raw: string): void => {
    const parsed = parseFieldInput(field(), raw);
    if (parsed.ok === "empty") {
      props.onRefused(null);
      props.onChange(null);
    } else if (parsed.ok === false) {
      props.onRefused(parsed.message);
    } else {
      props.onRefused(null);
      props.onChange(asCell(parsed.value));
    }
  };
  const placeholder = () => props.column.placeholder ?? undefined;

  return (
    <Switch>
      <Match when={refCollectionOf(kind())}>
        {(collection) => (
          <RefPicker
            collection={collection()}
            value={refKeyOf(props.value)}
            name={props.name}
            placeholder={placeholder()}
            disabled={props.disabled}
            invalid={props.invalid}
            describedBy={props.describedBy}
            onChange={(key) => props.onChange(key === null ? null : { ref: key })}
          />
        )}
      </Match>
      <Match when={kind() === "flag"}>
        <input
          type="checkbox"
          class="pa-check"
          aria-label={props.name}
          aria-describedby={props.describedBy}
          aria-invalid={props.invalid ? "true" : undefined}
          disabled={props.disabled}
          checked={flagOf(props.value ?? null)}
          onChange={(e) => props.onChange({ flag: e.currentTarget.checked })}
        />
      </Match>
      <Match when={choicesOf(kind()).length > 0}>
        <select
          class="select re-input"
          aria-label={props.name}
          aria-describedby={props.describedBy}
          aria-invalid={props.invalid ? "true" : undefined}
          aria-required={props.required ? "true" : undefined}
          disabled={props.disabled}
          onChange={(e) => {
            const picked = e.currentTarget.value;
            props.onChange(picked === "" ? null : { choice: picked });
          }}
        >
          <ChoiceOptions
            choices={choicesOf(kind())}
            chosen={choiceOf(props.value ?? null)}
            unsetLabel={props.value === undefined ? (placeholder() ?? "Choose") : null}
          />
        </select>
      </Match>
      <Match when={multiChoicesOf(kind()).length > 0}>
        <ChoiceChips
          options={multiChoicesOf(kind())}
          chosen={choicesChosen(props.value ?? null)}
          label={props.name}
          describedBy={props.describedBy}
          invalid={props.invalid}
          disabled={props.disabled}
          onChange={(chosen) => props.onChange({ choices: chosen })}
        />
      </Match>
      <Match when={kind() === "segments"}>
        <OverheadSteps
          name={props.name.toLowerCase()}
          addLabel="Add a step"
          steps={stepsIn(props.value)}
          disabled={Boolean(props.disabled)}
          onChange={async (steps: Segment[]) => {
            props.onChange(steps.length > 0 ? { segments: steps } : null);
            return null;
          }}
        />
      </Match>
      <Match when={true}>
        <CommitInput
          id={id}
          label={props.name}
          class="input re-input"
          type={textInputType(kind())}
          inputMode={inputModeOf(kind())}
          describedBy={props.describedBy}
          invalid={props.invalid}
          required={props.required}
          placeholder={placeholder()}
          value={inputText(props.value ?? null, kind())}
          title={inputText(props.value ?? null, kind()) || undefined}
          disabled={props.disabled}
          onCommit={commit}
        />
      </Match>
    </Switch>
  );
}
