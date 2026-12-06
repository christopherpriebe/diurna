import { Match, Show, Switch, createEffect, createSignal, createUniqueId } from "solid-js";
import type { FieldDef, FieldValue, Problem, RowValue, Segment } from "../lib/api";
import { describedByIds } from "../lib/aria";
import { choiceOf, choicesChosen, choicesOf, flagOf, inputModeOf, isLegacy, multiChoicesOf, rowsIn, rowsSpecOf, stepsIn, textInputType, unitOf } from "../lib/fieldKinds";
import { formatValue, inputText, parseFieldInput } from "../lib/fieldInput";
import { refCollectionOf, refKeyOf } from "../lib/collections";
import { isWideSetting, settingHint } from "../lib/settingsForm";
import type { SettingWrite } from "../state/pluginSettings";
import { Button } from "./Button";
import { ChoiceChips } from "./ChoiceChips";
import { ChoiceOptions } from "./ChoiceOptions";
import { CommitInput } from "./CommitInput";
import { LegacyValue } from "./LegacyValue";
import { OverheadSteps } from "./OverheadSteps";
import { RefPicker } from "./RefPicker";
import { RowEditor } from "./RowEditor";

/** Props for {@link SettingControl}. */
export interface SettingControlProps {
  /** The plugin the setting belongs to. */
  plugin: string;
  /** The setting as the manifest declares it. */
  def: FieldDef;
  /** The stored value; `null` if it was never set (the plugin applies its default). */
  value: FieldValue | null;
  /** Write a value. Resolves to `ok` or to the message (and problems) of a refused write. */
  onWrite: (value: FieldValue) => Promise<SettingWrite>;
  /** Remove the stored value, so the declared default applies again. Resolves to the message of a failure, else `null`. */
  onReset: () => Promise<string | null>;
}

/**
 * One setting of a plugin, labelled, with the control its kind needs: a
 * number (typed as text, so `6,2` works) with its bounds, step and unit, a
 * choice as a select, `choices` as chips, a flag as a checkbox, a duration
 * (`7h 30m`, `5:40 /km`, by its precision), a time of day, a day, a text (a
 * text area when multi-line), a list of steps or a table of rows (the row
 * editor). Text and numbers commit when the field is left or Enter is pressed.
 * What is typed is checked by kind before it is sent; a refusal, from here or
 * from the backend, is written under the control and tied to it
 * (`aria-describedby`), and the control goes back to the stored value.
 *
 * A setting that declares a default shows it ("Default: 7h 30m"), an unset one
 * is drawn as that default (a flag checked, a choice selected, the default as
 * the placeholder) and a stored one has a "Reset to default" button that
 * removes the stored value. The manifest's help text sits under the control
 * and its placeholder replaces "Plugin default". A flag or step list that was
 * never set and has no default shows "Plugin default" (a flag as an
 * indeterminate box) and writes only when the user changes it. A stored value
 * of another kind than the setting declares (an old format) is shown
 * read-only with a Clear button.
 */
export function SettingControl(props: SettingControlProps) {
  const id = createUniqueId();
  const errorId = `${id}-error`;
  const hintId = `${id}-hint`;
  const noteId = `${id}-default`;
  const helpId = `${id}-help`;
  const [error, setError] = createSignal<string | null>(null);
  const [problems, setProblems] = createSignal<readonly Problem[]>([]);
  const kind = () => props.def.kind;
  const choices = () => choicesOf(kind());
  const options = () => multiChoicesOf(kind());
  const hint = () => settingHint(props.def);
  const unit = () => unitOf(kind());
  const rowsSpec = () => rowsSpecOf(kind());
  /** What the plugin sees: the stored value, else the declared default. */
  const shown = () => props.value ?? props.def.default ?? null;
  const defaultText = () => (props.def.default ? formatValue(kind(), props.def.default) : null);
  const legacy = () => isLegacy(kind(), props.value);
  /** The controls that are no single input and so are named by their own `aria-label`, not by a `<label for>`. */
  const ownName = () => !legacy() && (kind() === "segments" || rowsSpec() !== null || options().length > 0 || refCollectionOf(kind()) !== null);
  // A flag or a step list with no value and no default has nothing to show: it says so instead of looking off or empty.
  const unsetNote = () => shown() === null && (kind() === "flag" || kind() === "segments");
  const describedBy = () => describedByIds(error() && errorId, hint() && hintId, unsetNote() && noteId, props.def.help && helpId);
  const chosen = () => choiceOf(shown());
  const flagged = () => flagOf(shown());
  let select: HTMLSelectElement | undefined;
  let check: HTMLInputElement | undefined;

  /** Show what came of a write: its message and problems, or nothing. */
  const settle = (result: SettingWrite) => {
    setError("invalid" in result ? result.invalid : null);
    setProblems("invalid" in result ? (result.problems ?? []) : []);
  };
  /** Send a value; a refusal is shown and the select or checkbox goes back to the stored value. */
  const send = async (value: FieldValue): Promise<SettingWrite> => {
    const result = await props.onWrite(value);
    settle(result);
    if ("invalid" in result) {
      if (select) select.value = chosen();
      if (check) {
        check.checked = flagged();
        check.indeterminate = shown() === null;
      }
    }
    return result;
  };
  createEffect(() => {
    if (check) check.indeterminate = shown() === null;
  });
  const reset = async (): Promise<string | null> => {
    const message = await props.onReset();
    setError(message);
    setProblems([]);
    return message;
  };
  const commit = async (raw: string): Promise<void> => {
    const parsed = parseFieldInput(props.def, raw);
    if (parsed.ok === "empty") {
      // A setting cannot be emptied by typing; Reset to default does that.
      setError(props.value === null ? null : `${props.def.label} cannot be empty.`);
    } else if (parsed.ok === false) setError(parsed.message);
    else await send(parsed.value);
  };
  const saveSteps = async (steps: Segment[]): Promise<string | null> => {
    const result = await send({ segments: steps });
    return "invalid" in result ? result.invalid : null;
  };
  /** Write a whole table; the problems of a refusal are the editor's to show under their cells. */
  const writeRows = async (rows: RowValue[]): Promise<SettingWrite> => {
    const result = await props.onWrite({ rows });
    settle(result);
    return result;
  };
  /** The table was emptied. With a declared default an empty table is a value of its own (clearing would bring the default rows back); without, it is Reset. */
  const clearRows = async (): Promise<SettingWrite> => {
    if (props.def.default) return writeRows([]);
    const message = await reset();
    return message === null ? { ok: true } : { invalid: message };
  };
  const inputType = () => textInputType(kind());
  const placeholder = () => props.def.placeholder ?? (props.def.default ? inputText(props.def.default, kind()) : "Plugin default");

  return (
    <div class="st-setting" classList={{ "st-wide": isWideSetting(props.def) }}>
      <div class="st-setting-head">
        <Switch>
          <Match when={kind() === "flag" && !legacy()}>
            <label class="choice st-flag">
              <input
                ref={check}
                type="checkbox"
                aria-describedby={describedBy()}
                checked={flagged()}
                onChange={(e) => void send({ flag: e.currentTarget.checked })}
              />
              <span>{props.def.label}</span>
            </label>
          </Match>
          <Match when={ownName()}>
            <span class="st-label" aria-hidden="true">
              {props.def.label}
            </span>
          </Match>
          <Match when={true}>
            <label class="st-label" for={id}>
              {props.def.label}
            </label>
          </Match>
        </Switch>
        <Show when={unsetNote()}>
          <span class="st-hint" id={noteId}>
            Plugin default
          </span>
        </Show>
      </div>
      <div class="st-setting-body">
        <Show
          when={!legacy()}
          fallback={
            <LegacyValue
              label={props.def.label}
              text={props.value ? formatValue(kind(), props.value) : ""}
              describedBy={describedBy()}
              onClear={() => void reset()}
            />
          }
        >
          <Switch>
            <Match when={kind() === "segments"}>
              <OverheadSteps
                name={props.def.label.toLowerCase()}
                addLabel="Add a step"
                steps={stepsIn(shown())}
                disabled={false}
                onChange={saveSteps}
              />
            </Match>
            <Match when={rowsSpec()}>
              {(spec) => (
                <RowEditor
                  label={props.def.label}
                  spec={spec()}
                  rows={rowsIn(shown())}
                  onChange={writeRows}
                  onClear={clearRows}
                />
              )}
            </Match>
            <Match when={refCollectionOf(kind())}>
              {(collection) => (
                <RefPicker
                  collection={collection()}
                  value={refKeyOf(shown())}
                  name={props.def.label}
                  placeholder={props.def.placeholder ?? (props.def.default ? "Plugin default" : "None")}
                  describedBy={describedBy()}
                  invalid={error() !== null}
                  onChange={(key) => (key === null ? void reset() : void send({ ref: key }))}
                />
              )}
            </Match>
            <Match when={options().length > 0}>
              <ChoiceChips
                options={options()}
                chosen={choicesChosen(shown())}
                label={props.def.label}
                describedBy={describedBy()}
                onChange={(next) => void send({ choices: next })}
              />
            </Match>
            <Match when={choices().length > 0}>
              <select
                id={id}
                ref={select}
                class="select"
                aria-describedby={describedBy()}
                onChange={(e) => {
                  const picked = e.currentTarget.value;
                  if (picked !== "") void send({ choice: picked });
                }}
              >
                <ChoiceOptions choices={choices()} chosen={chosen()} unsetLabel={shown() === null ? "Plugin default" : null} />
              </select>
            </Match>
            <Match when={kind() !== "flag"}>
              <span class="st-input">
                <CommitInput
                  id={id}
                  type={inputType()}
                  class={inputType() === "textarea" ? "textarea" : "input"}
                  inputMode={inputModeOf(kind())}
                  describedBy={describedBy()}
                  placeholder={placeholder()}
                  value={inputText(props.value, kind())}
                  onCommit={commit}
                />
                <Show when={unit()}>
                  <span class="st-unit" aria-hidden="true">
                    {unit()}
                  </span>
                </Show>
              </span>
            </Match>
          </Switch>
        </Show>
        <Show when={hint()}>
          <span class="st-hint" id={hintId}>
            {hint()}
          </span>
        </Show>
        <Show when={props.def.help}>
          {(help) => (
            <span class="st-hint" id={helpId}>
              {help()}
            </span>
          )}
        </Show>
        <Show when={defaultText() !== null || props.value !== null}>
          <span class="st-meta">
            <Show when={defaultText()}>{(text) => <span class="st-hint">Default: {text()}</span>}</Show>
            <Show when={props.value !== null && !legacy() && (rowsSpec() === null || props.def.default)}>
              <Button
                variant="ghost"
                size="sm"
                class="st-reset"
                aria-label={props.def.default ? `Reset ${props.def.label} to default` : `Clear ${props.def.label}`}
                onClick={() => void reset()}
              >
                {props.def.default ? "Reset to default" : "Clear"}
              </Button>
            </Show>
          </span>
        </Show>
        <Show when={error() && (problems().length === 0 || legacy()) && (rowsSpec() === null || legacy())}>
          <span class="st-error" id={errorId} role="alert">
            {error()}
          </span>
        </Show>
      </div>
    </div>
  );
}
