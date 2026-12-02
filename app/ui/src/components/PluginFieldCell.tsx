import { Match, Show, Switch, createSignal, createUniqueId } from "solid-js";
import type { FieldValue, Phase, Warning } from "../lib/api";
import { refCollectionOf, refKeyOf } from "../lib/collections";
import { describedByIds } from "../lib/aria";
import { clearBlocker, type FieldRow, isDayOnlyPlan, phaseValue } from "../lib/fieldSlots";
import { choiceOf, choicesChosen, choicesOf, fieldControl, flagOf, inputModeOf, isLegacy, multiChoicesOf, scaleOf, textInputType, unitOf } from "../lib/fieldKinds";
import { formatValue, inputText, parseFieldInput } from "../lib/fieldInput";
import type { FieldWrite } from "../state/detail";
import { ChoiceChips } from "./ChoiceChips";
import { ChoiceOptions } from "./ChoiceOptions";
import { CommitInput } from "./CommitInput";
import { DayOnlyNote } from "./DayOnlyNote";
import { FieldWarnings } from "./FieldWarnings";
import { LegacyValue } from "./LegacyValue";
import { RefPicker } from "./RefPicker";
import { Segmented } from "./Segmented";

/** Props for {@link PluginFieldCell}. */
export interface PluginFieldCellProps {
  /** The field and its stored values. */
  row: FieldRow;
  /** Which of the row's two cells this is. */
  phase: Phase;
  /** The cell cannot be edited now; `reason` says why (tooltip). */
  locked?: string | null;
  /** The cell has the room of both columns (the field has one phase): a longer choice or a wider scale fits as segments. */
  wide?: boolean;
  /** The scope is `All days`: a plan edit goes to the series, which a day's own value shadows. */
  scopeAll?: boolean;
  /** This cell carries what belongs to the field as a whole, not to a phase: its help text and the warnings that point at it (the grid gives it to the first cell of the row and sets this `false` on the other). Defaults to `true`. */
  primary?: boolean;
  /** The warnings of the plugin's rules that point at this field, shown under the primary cell. */
  warnings?: readonly Warning[];
  /** Write a value; the cell shows the message of an `invalid` answer under itself. */
  onWrite: (row: FieldRow, phase: Phase, value: FieldValue) => Promise<FieldWrite>;
  /** Remove the value, in the current scope or (`day`) this day's own value. */
  onClear: (row: FieldRow, phase: Phase, from: "scope" | "day") => Promise<FieldWrite>;
}

/**
 * One cell of a plugin field in the plan/actual grid: an editable control in
 * an outlined (plan) or solid ink (actual, once it has a value) cell, so an
 * empty field is an empty cell to type into. The control follows the field's
 * kind (see {@link fieldControl}): a number (typed as text, so `6,2` works)
 * with its bounds and unit, or, when it is a bounded whole-number range of at
 * most ten steps (effort 1 to 10), a scale of steps; a choice with few, short
 * options as a segmented control, else as a select; a flag as a checkbox; a
 * duration as `5:40` (it declares no unit, so none is shown); a day, or text.
 * A segmented control or scale that was never set has nothing checked;
 * Delete or Backspace on one unsets it like emptying a text input (in the
 * current scope, with the hint when that would clear nothing). A scale stops at
 * its ends and only shows a stored value that is one of its steps.
 * What is typed is checked by kind before it is sent; a refusal, from here or
 * from the backend, is written under the cell and tied to the control
 * (`aria-describedby`). Emptying a field removes its value in the current
 * scope, where it is stored (see {@link clearBlocker}; when nothing would be
 * cleared a hint says why). A refused or failed write puts a select or
 * checkbox back to the stored value (segments and steps always show the
 * stored one). The actual cell of a field with both
 * phases carries the difference to the plan.
 *
 * The other kinds: `choices` as toggle chips (written in declared order), a
 * time of day as `HH:MM` (`24:00` ends the day), a duration by its precision
 * and unit (`5:40` beside `/km`, `1h 20m`), multi-line text in a text area, a
 * number on a step checked against the step (and a scale for step 1 over at
 * most ten steps). The manifest's placeholder replaces "Not set", and its help
 * text sits under the primary cell. A stored value of another kind than the
 * field declares (an old format) is shown read-only with a Clear button, see
 * {@link LegacyValue}.
 *
 * On a repeating item a plan value that is this day's own says so, see
 * {@link DayOnlyNote}.
 */
export function PluginFieldCell(props: PluginFieldCellProps) {
  const [error, setError] = createSignal<string | null>(null);
  const [hint, setHint] = createSignal<string | null>(null);
  const id = createUniqueId();
  const errorId = `${id}-error`;
  const originId = `${id}-origin`;
  const helpId = `${id}-help`;
  const warningsId = `${id}-warnings`;
  const def = () => props.row.slot.def;
  const value = () => phaseValue(props.row, props.phase);
  const name = () => `${def().label}, ${props.phase}`;
  const unit = () => unitOf(def().kind);
  const diff = () => (props.phase === "actual" ? props.row.diff : null);
  const kind = () => def().kind;
  const choices = () => choicesOf(kind());
  const options = () => multiChoicesOf(kind());
  const chosen = () => choiceOf(value());
  const control = () => fieldControl(kind(), Boolean(props.wide), value());
  const segmentOptions = () =>
    control() === "segmented"
      ? choices().map((c) => ({ value: c, label: c, title: c }))
      : scaleOf(kind()).map((n) => ({ value: String(n), label: String(n) }));
  /** The stored option or step as the control's value; `""` if there is none. */
  const picked = () => (control() === "scale" ? inputText(value()) : chosen());
  /** Choose an option or step; picking the one already stored writes nothing. */
  const pick = (next: string) => {
    if (next !== picked()) void commit(next);
  };
  const isSegmented = () => control() === "segmented" || control() === "scale";
  const flagged = () => flagOf(value());
  const dayOnly = () => isDayOnlyPlan(props.row, props.phase);
  const placeholder = () => def().placeholder ?? (props.phase === "actual" ? "Not logged" : "Not set");
  /** A stored value of another kind than the declared one: shown as it is, read-only. */
  const legacy = () => isLegacy(kind(), value());
  const help = () => (props.primary !== false ? (def().help ?? null) : null);
  const fieldWarnings = () => (props.primary !== false ? (props.warnings ?? []) : []);

  let select: HTMLSelectElement | undefined;
  let check: HTMLInputElement | undefined;
  /** Put the select and checkbox back to the stored value (they do not follow it by themselves once the user changed them). */
  const reset = () => {
    if (select) select.value = chosen();
    if (check) check.checked = flagged();
  };
  /** Show what came of a write: a refused value's message; anything else leaves the control as stored. */
  const settle = (result: FieldWrite) => {
    setError("invalid" in result ? result.invalid : null);
    if (!("ok" in result)) reset();
  };

  const send = async (next: FieldValue): Promise<void> => settle(await props.onWrite(props.row, props.phase, next));
  const commit = async (raw: string): Promise<void> => {
    const parsed = parseFieldInput(def(), raw);
    setHint(null);
    if (parsed.ok === "empty") {
      setError(null);
      if (value() === null) return;
      const blocker = clearBlocker(props.row, props.phase, Boolean(props.scopeAll));
      if (blocker) {
        setHint(blocker);
        reset();
      } else {
        settle(await props.onClear(props.row, props.phase, "scope"));
      }
    } else if (parsed.ok === false) {
      setError(parsed.message);
      reset();
    } else {
      await send(parsed.value);
    }
  };
  const describedBy = () =>
    describedByIds(error() && errorId, dayOnly() && originId, help() && helpId, fieldWarnings().length > 0 && warningsId);
  /** Clear the legacy value where it is stored, with the hint when that would clear nothing. */
  const clearLegacy = () => void commit("");

  return (
    <div class="pa-field">
      <Show
        when={!legacy()}
        fallback={
          <LegacyValue
            label={def().label}
            text={value() ? formatValue(kind(), value() as FieldValue) : ""}
            locked={props.locked}
            describedBy={describedBy()}
            onClear={clearLegacy}
          />
        }
      >
        <span
          class="pa-cell"
          classList={{
            "pa-plan": props.phase === "plan",
            "pa-actual": props.phase === "actual" && value() !== null,
            "pa-none": props.phase === "actual" && value() === null,
            "pa-locked": Boolean(props.locked),
            "pa-control": isSegmented(),
          }}
          title={props.locked ?? undefined}
        >
          <Switch>
            <Match when={control() === "flag"}>
              <input
                ref={check}
                type="checkbox"
                class="pa-check"
                aria-label={name()}
                aria-describedby={describedBy()}
                disabled={Boolean(props.locked)}
                checked={flagged()}
                onChange={(e) => void send({ flag: e.currentTarget.checked })}
              />
              <span aria-hidden="true">{value() === null ? "—" : flagged() ? "Yes" : "No"}</span>
            </Match>
            <Match when={refCollectionOf(kind())}>
              {(collection) => (
                <RefPicker
                  collection={collection()}
                  value={refKeyOf(value())}
                  name={name()}
                  placeholder={placeholder()}
                  disabled={Boolean(props.locked)}
                  invalid={error() !== null}
                  describedBy={describedBy()}
                  onChange={(key) => (key === null ? void commit("") : void send({ ref: key }))}
                />
              )}
            </Match>
            <Match when={control() === "chips"}>
              <ChoiceChips
                options={options()}
                chosen={choicesChosen(value())}
                label={name()}
                describedBy={describedBy()}
                disabled={Boolean(props.locked)}
                onChange={(chosen) => void send({ choices: chosen })}
              />
            </Match>
            <Match when={isSegmented()}>
              <Segmented
                class="pa-segments"
                variant={control() === "scale" ? "scale" : undefined}
                aria-label={name()}
                aria-describedby={describedBy()}
                disabled={Boolean(props.locked)}
                options={segmentOptions()}
                value={picked()}
                onChange={pick}
                onClear={() => void commit("")}
                wrap={control() !== "scale"}
              />
            </Match>
            <Match when={control() === "select"}>
              <select
                ref={select}
                class="pa-input"
                aria-label={name()}
                aria-describedby={describedBy()}
                disabled={Boolean(props.locked)}
                onChange={(e) => {
                  const option = e.currentTarget.value;
                  if (option !== "") void commit(option);
                }}
              >
                <ChoiceOptions choices={choices()} chosen={chosen()} unsetLabel={value() === null ? placeholder() : null} />
              </select>
            </Match>
            <Match when={true}>
              <CommitInput
                id={id}
                label={name()}
                class="pa-input"
                type={textInputType(kind())}
                inputMode={inputModeOf(kind())}
                describedBy={describedBy()}
                placeholder={placeholder()}
                value={inputText(value(), kind())}
                disabled={Boolean(props.locked)}
                onCommit={commit}
              />
            </Match>
          </Switch>
          <Show when={unit() && (value() !== null || props.phase === "plan")}>
            <span class="pa-unit" aria-hidden="true">
              {unit()}
            </span>
          </Show>
          <Show when={diff()}>
            {(text) => (
              <span class="pa-diff">
                {text()}
                <span class="visually-hidden"> from the plan</span>
              </span>
            )}
          </Show>
        </span>
      </Show>
      <Show when={dayOnly()}>
        <DayOnlyNote
          id={originId}
          label={def().label}
          hasSeriesValue={props.row.seriesPlan !== null}
          scopeAll={Boolean(props.scopeAll)}
          onUseSeries={async () => settle(await props.onClear(props.row, "plan", "day"))}
        />
      </Show>
      <Show when={help()}>
        {(text) => (
          <span class="pa-help" id={helpId}>
            {text()}
          </span>
        )}
      </Show>
      <FieldWarnings id={warningsId} warnings={fieldWarnings()} label={`Warnings about ${def().label}`} />
      <Show when={hint()}>{(text) => <span class="pa-origin" role="status">{text()}</span>}</Show>
      <Show when={error()}>
        {(message) => (
          <span class="pa-error" id={errorId} role="alert">
            {message()}
          </span>
        )}
      </Show>
    </div>
  );
}
